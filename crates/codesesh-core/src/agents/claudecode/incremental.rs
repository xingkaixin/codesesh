use super::{Child, Parser, child, common::changed_sources, parse, subagents_dir, worker_count};
use crate::{
    agents::{ParsedSession, ScanDelta},
    pricing::Pricing,
};
use anyhow::{Context, Result};
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs::{self, File},
    io::{BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

#[cfg(not(test))]
const CHECKPOINT_MIN_BYTES: u64 = 1024 * 1024;
#[cfg(test)]
const CHECKPOINT_MIN_BYTES: u64 = 1;
const CHECKPOINT_LIMIT: usize = 6;
const CHECKPOINT_TAIL_BYTES: usize = 64;

/// Parser state for the few large transcripts still being written.
#[derive(Default)]
pub struct Checkpoints(Vec<(PathBuf, Checkpoint)>);

struct Checkpoint {
    offset: u64,
    tail: Vec<u8>,
    generation: u64,
    children: HashMap<String, String>,
    parser: Parser,
}

type ParsedClaudeResult = Result<(
    Option<(crate::model::SessionHead, crate::model::SessionDetail)>,
    Option<Checkpoint>,
)>;

impl Checkpoints {
    fn take(&mut self, path: &Path) -> Option<Checkpoint> {
        self.0
            .iter()
            .position(|(key, _)| key == path)
            .map(|index| self.0.remove(index).1)
    }

    fn push(&mut self, path: PathBuf, checkpoint: Checkpoint) {
        self.0.push((path, checkpoint));
        if self.0.len() > CHECKPOINT_LIMIT {
            self.0.remove(0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn parse_one(
        path: &Path,
        previous: Option<Checkpoint>,
        agent: &str,
        child: Option<&Child>,
        project: &Path,
        index: &Value,
        children: &HashMap<String, String>,
        pricing: &Pricing,
    ) -> ParsedClaudeResult {
        let mut file = File::open(path).with_context(|| format!("reading {}", path.display()))?;
        let metadata = file.metadata()?;
        let len = metadata.len();
        if len < CHECKPOINT_MIN_BYTES || !crate::agents::jsonl::recently_written(&metadata) {
            return Ok((
                parse(path, agent, child, project, index, children, pricing)?,
                None,
            ));
        }
        // Subagent links are resolved while lines are converted, so a changed map needs a full pass.
        let mut resumed = None;
        if let Some(checkpoint) = previous
            && checkpoint.generation == pricing.generation()
            && checkpoint.children == *children
            && checkpoint.offset <= len
            && let Some(tail_start) = checkpoint.offset.checked_sub(checkpoint.tail.len() as u64)
        {
            let mut tail = vec![0; checkpoint.tail.len()];
            file.seek(SeekFrom::Start(tail_start))?;
            file.read_exact(&mut tail)?;
            if tail == checkpoint.tail {
                resumed = Some(checkpoint);
            }
        }
        let (mut parser, mut offset, mut tail) = match resumed {
            Some(checkpoint) => (checkpoint.parser, checkpoint.offset, checkpoint.tail),
            None => (Parser::new(agent), 0, Vec::new()),
        };
        file.seek(SeekFrom::Start(offset))?;
        let mut reader = BufReader::with_capacity(64 * 1024, file);
        let mut line = String::new();
        let mut partial = None;
        loop {
            line.clear();
            let read = crate::agents::jsonl::read_line_with_tail(
                &mut reader,
                &mut line,
                &mut tail,
                CHECKPOINT_TAIL_BYTES,
            )?;
            if read == 0 {
                break;
            }
            // Claude may still be writing the last line; resume before it.
            if !line.ends_with('\n') {
                partial = Some(std::mem::take(&mut line));
                break;
            }
            parser.feed(&line, children, pricing)?;
            offset += read as u64;
        }
        let result = if let Some(line) = &partial {
            let mut current = parser.clone();
            current.feed(line, children, pricing)?;
            current.finish(path, child, project, index, pricing)?
        } else {
            parser.snapshot(path, child, project, index, pricing)?
        };
        Ok((
            result,
            Some(Checkpoint {
                offset,
                tail,
                generation: pricing.generation(),
                children: children.clone(),
                parser,
            }),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn parse(
        &mut self,
        path: &Path,
        agent: &str,
        child: Option<&Child>,
        project: &Path,
        index: &Value,
        children: &HashMap<String, String>,
        pricing: &Pricing,
    ) -> Result<Option<(crate::model::SessionHead, crate::model::SessionDetail)>> {
        let previous = self.take(path);
        let (result, next) = Self::parse_one(
            path, previous, agent, child, project, index, children, pricing,
        )?;
        if let Some(checkpoint) = next {
            self.push(path.to_owned(), checkpoint);
        }
        Ok(result)
    }

    /// A transcript that stops being written raises no further change, so scans release it here.
    pub fn release_idle(&mut self) {
        self.0.retain(|(path, _)| {
            fs::metadata(path)
                .is_ok_and(|metadata| crate::agents::jsonl::recently_written(&metadata))
        });
    }
}

#[cfg(test)]
pub fn scan_changed(
    root: &Path,
    pricing: &Pricing,
    changed_paths: &[PathBuf],
    previous: &[crate::agents::SessionRecord],
    checkpoints: &mut Checkpoints,
) -> Result<ScanDelta> {
    scan_changed_as(
        root,
        "claudecode",
        pricing,
        changed_paths,
        previous,
        checkpoints,
    )
}

pub fn scan_changed_as(
    root: &Path,
    agent: &str,
    pricing: &Pricing,
    changed_paths: &[PathBuf],
    previous: &[crate::agents::SessionRecord],
    checkpoints: &mut Checkpoints,
) -> Result<ScanDelta> {
    let nested = root.join("projects");
    let root = if nested.is_dir() {
        nested.as_path()
    } else {
        root
    };
    let mut changed = changed_paths.to_vec();
    for path in changed_paths.iter().filter(|p| p.starts_with(root)) {
        if path.file_name().is_some_and(|n| n == "sessions-index.json") {
            if let Some(project) = path.parent() {
                changed.push(project.to_owned());
            }
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".meta.json"))
        {
            let stem = path.file_name().unwrap().to_string_lossy();
            changed.push(
                path.with_file_name(format!("{}.jsonl", stem.trim_end_matches(".meta.json"))),
            );
        }
    }
    let mut sources = changed_sources(root, &changed, previous)?;
    sources.retain(|path| {
        path.parent().and_then(Path::parent) == Some(root) || subagents_dir(path).is_some()
    });
    let previous_by_source: HashMap<_, _> =
        previous.iter().map(|s| (s.source.as_path(), s)).collect();
    let previous_by_id: HashMap<_, _> = previous
        .iter()
        .map(|s| (s.head.reference.session_id.as_str(), s))
        .collect();
    let mut contexts = HashMap::<PathBuf, Child>::new();
    let mut tool_children = HashMap::new();
    let mut containers = BTreeSet::new();
    for source in &sources {
        if subagents_dir(source).is_some() {
            containers.insert(source.parent().unwrap().to_owned());
        } else if let (Some(project), Some(id)) = (source.parent(), source.file_stem()) {
            containers.insert(project.join(id).join("subagents"));
        }
    }
    for container in &containers {
        let entries = match fs::read_dir(container) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        for entry in entries {
            let entry = entry?;
            if !entry.file_type()?.is_file()
                || entry.path().extension().is_none_or(|e| e != "jsonl")
            {
                continue;
            }
            if let Some(context) = child(&entry.path()) {
                if let Some(tool) = &context.tool_id {
                    tool_children.insert(tool.clone(), context.id.clone());
                }
                contexts.insert(entry.path(), context);
            }
        }
    }
    let current_by_id: HashMap<_, _> = contexts
        .iter()
        .map(|(path, child)| (child.id.as_str(), path))
        .collect();
    let mut associated = Vec::new();
    for source in &sources {
        let is_child = source
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|n| n == "subagents");
        if !is_child {
            continue;
        }
        let old_parent = previous_by_source
            .get(source.as_path())
            .and_then(|s| s.head.parent_reference.as_ref())
            .map(|r| r.session_id.as_str());
        let new_parent = contexts.get(source).and_then(|c| c.parent.as_deref());
        for id in [old_parent, new_parent].into_iter().flatten() {
            if let Some(path) = current_by_id.get(id) {
                associated.push((*path).clone());
            } else if let Some(old) = previous_by_id.get(id) {
                associated.push(old.source.clone());
            }
        }
        if let Some(parent_dir) = source.parent().and_then(Path::parent)
            && let (Some(project), Some(parent_id)) = (parent_dir.parent(), parent_dir.file_name())
        {
            associated.push(project.join(format!("{}.jsonl", parent_id.to_string_lossy())));
        }
    }
    sources.extend(associated);
    let sources: Vec<PathBuf> = sources.into_iter().collect();
    let mut indexes = HashMap::<PathBuf, Value>::new();
    for source in &sources {
        let project = contexts
            .get(source)
            .map(|c| c.project.as_path())
            .unwrap_or_else(|| source.parent().unwrap());
        indexes.entry(project.to_owned()).or_insert_with(|| {
            fs::read(project.join("sessions-index.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or(Value::Null)
        });
    }
    let mut upserts = Vec::new();
    let mut removed = HashSet::new();
    let workers = worker_count(sources.len());
    if workers <= 1 {
        for source in sources {
            let old = previous_by_source.get(source.as_path());
            let parsed = match fs::metadata(&source) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => return Err(error.into()),
                Ok(_) => {
                    let context = contexts.get(&source);
                    let project = context
                        .map(|c| c.project.as_path())
                        .unwrap_or_else(|| source.parent().unwrap());
                    let index = &indexes[project];
                    checkpoints.parse(
                        &source,
                        agent,
                        context,
                        project,
                        index,
                        &tool_children,
                        pricing,
                    )?
                }
            };
            if let Some(old) = old
                && parsed
                    .as_ref()
                    .is_none_or(|(head, _)| head.reference != old.head.reference)
            {
                removed.insert(old.head.reference.clone());
            }
            if let Some((head, detail)) = parsed {
                upserts.push(ParsedSession {
                    source,
                    head,
                    detail,
                });
            }
        }
    } else {
        let contexts_ref = &contexts;
        let indexes_ref = &indexes;
        let tool_children_ref = &tool_children;
        let mut seen_models = HashSet::new();
        // Process in bounded waves so evicted checkpoints are reclaimed instead of accumulating across the batch.
        let wave_size = (workers * 2).max(1);
        for chunk in sources.chunks(wave_size) {
            let jobs: Vec<_> = chunk
                .iter()
                .map(|source| {
                    let prev = checkpoints.take(source);
                    (source.clone(), prev)
                })
                .collect();
            let chunk_len = jobs.len();
            let queue = Mutex::new(jobs.into_iter().enumerate());
            let failed = AtomicBool::new(false);
            let wave_workers = workers.min(chunk_len);
            let worker_outputs: Vec<_> = std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(wave_workers);
                for _ in 0..wave_workers {
                    handles.push(scope.spawn(|| {
                        crate::pricing::capture_dependencies(|| {
                            let mut local = Vec::new();
                            while !failed.load(Ordering::Relaxed) {
                                let next = {
                                    let mut guard = queue.lock().unwrap();
                                    guard.next()
                                };
                                let Some((pos, (source, prev))) = next else {
                                    break;
                                };
                                let result: ParsedClaudeResult = match fs::metadata(&source) {
                                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                                        Ok((None, None))
                                    }
                                    Err(error) => Err(error.into()),
                                    Ok(_) => {
                                        let context = contexts_ref.get(&source);
                                        let project = context
                                            .map(|c| c.project.as_path())
                                            .unwrap_or_else(|| source.parent().unwrap());
                                        let index = &indexes_ref[project];
                                        Checkpoints::parse_one(
                                            &source,
                                            prev,
                                            agent,
                                            context,
                                            project,
                                            index,
                                            tool_children_ref,
                                            pricing,
                                        )
                                    }
                                };
                                if result.is_err() {
                                    failed.store(true, Ordering::Relaxed);
                                }
                                local.push((pos, source, result));
                            }
                            local
                        })
                    }));
                }
                handles
                    .into_iter()
                    .map(|handle| {
                        handle
                            .join()
                            .expect("claude incremental scan worker panicked")
                    })
                    .collect()
            });
            let mut ordered: Vec<Option<(PathBuf, ParsedClaudeResult)>> =
                (0..chunk_len).map(|_| None).collect();
            for (local, dependencies) in worker_outputs {
                for model in dependencies.into_keys() {
                    if seen_models.insert(model.clone()) {
                        let _ = pricing.resolve(&model);
                    }
                }
                for (pos, source, result) in local {
                    ordered[pos] = Some((source, result));
                }
            }
            for slot in ordered.into_iter().flatten() {
                let (source, result) = slot;
                let (parsed, next_cp) = result?;
                if let Some(cp) = next_cp {
                    checkpoints.push(source.clone(), cp);
                }
                let old = previous_by_source.get(source.as_path());
                if let Some(old) = old
                    && parsed
                        .as_ref()
                        .is_none_or(|(head, _)| head.reference != old.head.reference)
                {
                    removed.insert(old.head.reference.clone());
                }
                if let Some((head, detail)) = parsed {
                    upserts.push(ParsedSession {
                        source,
                        head,
                        detail,
                    });
                }
            }
        }
    }
    let mut removed: Vec<_> = removed.into_iter().collect();
    removed.sort_by(|a, b| a.session_id.cmp(&b.session_id));
    Ok(ScanDelta {
        upserts,
        removed,
        complete: false,
    })
}
