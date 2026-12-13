pub(super) mod common;
mod incremental;
mod transcript;
use super::{ParsedSession, jsonl::timestamp};
use crate::{
    model::*,
    pricing::{Pricing, priced_model},
};
use anyhow::{Context, Result};
use common::*;
#[cfg(test)]
pub use incremental::scan_changed;
pub use incremental::{Checkpoints, scan_changed_as};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File},
    path::{Path, PathBuf},
};
use transcript::Transcript;
use walkdir::WalkDir;

struct Child {
    id: String,
    parent: Option<String>,
    title: Option<String>,
    tool_id: Option<String>,
    project: PathBuf,
}

/// The session's `subagents` directory for `<session>/subagents/*.jsonl` and for workflow agents
/// in `<session>/subagents/workflows/<run>/agent-*.jsonl`, whose runs also keep a `journal.jsonl`.
pub fn subagents_dir(path: &Path) -> Option<&Path> {
    let dir = path.parent()?;
    if dir.file_name()? == "subagents" {
        return Some(dir);
    }
    let workflows = dir.parent()?;
    let subagents = workflows.parent()?;
    (workflows.file_name()? == "workflows"
        && subagents.file_name()? == "subagents"
        && path.file_name()?.to_string_lossy().starts_with("agent-"))
    .then_some(subagents)
}

pub(crate) fn session_id(path: &Path) -> String {
    child(path).map(|child| child.id).unwrap_or_else(|| {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    })
}

fn child(path: &Path) -> Option<Child> {
    let parent = subagents_dir(path)?.parent()?;
    let project = parent.parent()?.to_owned();
    let stem = path.file_stem()?.to_string_lossy();
    let metadata: Value = fs::read(path.with_file_name(format!("{stem}.meta.json")))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null);
    let field = |key: &str| {
        metadata[key]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let id =
        field("agentId").unwrap_or_else(|| stem.strip_prefix("agent-").unwrap_or(&stem).into());
    if id.is_empty() {
        return None;
    }
    Some(Child {
        id,
        parent: field("parentAgentId")
            .or_else(|| parent.file_name().map(|s| s.to_string_lossy().into_owned())),
        title: field("name").or_else(|| field("description")),
        tool_id: field("toolUseId"),
        project,
    })
}

#[cfg(test)]
pub fn scan(root: &Path, pricing: &Pricing) -> Result<Vec<ParsedSession>> {
    scan_as(root, "claudecode", pricing)
}

pub(super) fn scan_as(root: &Path, agent: &str, pricing: &Pricing) -> Result<Vec<ParsedSession>> {
    let nested = root.join("projects");
    let root = if nested.is_dir() {
        nested.as_path()
    } else {
        root
    };
    match std::fs::metadata(root) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => anyhow::bail!("Agent source root is not a directory: {}", root.display()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    }
    let mut paths = Vec::new();
    let mut children = HashMap::new();
    let mut tool_children = HashMap::new();
    for entry in WalkDir::new(root).follow_links(false) {
        let entry = entry.context("enumerating Claude sources")?;
        if !entry.file_type().is_file() || entry.path().extension().is_none_or(|e| e != "jsonl") {
            continue;
        }
        let child = child(entry.path());
        if child.is_none() && entry.depth() != 2 {
            continue;
        }
        if let Some(child) = child {
            if let Some(tool) = &child.tool_id {
                tool_children.insert(tool.clone(), child.id.clone());
            }
            children.insert(entry.path().to_owned(), child);
        }
        paths.push(entry.into_path());
    }
    paths.sort();
    let mut indexes = HashMap::<PathBuf, Value>::new();
    let mut sessions = Vec::new();
    for path in paths {
        let context = children.get(&path);
        let project = context
            .map(|c| c.project.as_path())
            .unwrap_or_else(|| path.parent().unwrap());
        let index = indexes.entry(project.to_owned()).or_insert_with(|| {
            fs::read(project.join("sessions-index.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or(Value::Null)
        });
        let result = match parse(
            &path,
            agent,
            context,
            project,
            index,
            &tool_children,
            pricing,
        ) {
            Err(error) if error.is::<InvalidSession>() => continue,
            result => result?,
        };
        if let Some((head, detail)) = result {
            sessions.push(ParsedSession {
                source: path,
                head,
                detail,
            });
        }
    }
    sessions.sort_by(|a, b| {
        b.detail
            .head
            .time_updated
            .total_cmp(&a.detail.head.time_updated)
            .then_with(|| {
                a.detail
                    .head
                    .reference
                    .session_id
                    .cmp(&b.detail.head.reference.session_id)
            })
    });
    Ok(sessions)
}

fn internal(record: &Value) -> bool {
    record["isMeta"] == true
        || matches!(
            record["type"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_lowercase()
                .replace(['_', '-'], " ")
                .as_str(),
            "progress" | "file history snapshot" | "queue operation" | "last prompt"
        )
}

fn user_parts(value: &Value, ts: f64) -> Vec<MessagePart> {
    match value {
        Value::String(s) => text_part(&super::message_text::strip_t3_wrappers(s), ts)
            .into_iter()
            .collect(),
        Value::Array(a) => a
            .iter()
            .filter(|v| v["type"] != "tool_result")
            .filter_map(|v| {
                let raw = if v.is_string() {
                    text(v)
                } else {
                    text(&v["text"])
                };
                text_part(&super::message_text::strip_t3_wrappers(&raw), ts)
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn output_parts(value: &Value, ts: f64) -> Vec<MessagePart> {
    match value {
        Value::Null => Vec::new(),
        Value::Array(a) => a
            .iter()
            .filter_map(|v| {
                if v["type"] == "image" && !v["source"].is_null() {
                    let data = v["source"]["data"].as_str().unwrap_or("");
                    let mime = v["source"]["media_type"].as_str().unwrap_or("");
                    return (!data.is_empty() && mime.starts_with("image/")).then_some(
                        MessagePart::Image {
                            url: None,
                            data: Some(data.into()),
                            mime_type: Some(mime.into()),
                            time_created: Some(ts),
                        },
                    );
                }
                if v.is_object() {
                    text_part(
                        &text(
                            v.get("text")
                                .filter(|v| !v.is_null())
                                .unwrap_or(&v["content"]),
                        ),
                        ts,
                    )
                } else if v.is_string() {
                    text_part(&text(v), ts)
                } else {
                    None
                }
            })
            .collect(),
        _ => text_part(&text(value), ts).into_iter().collect(),
    }
}

fn parse(
    path: &Path,
    agent: &str,
    child: Option<&Child>,
    project: &Path,
    index: &Value,
    children: &HashMap<String, String>,
    pricing: &Pricing,
) -> Result<Option<(SessionHead, SessionDetail)>> {
    let file = File::open(path).with_context(|| format!("reading {}", path.display()))?;
    let mut parser = Parser::new(agent);
    let mut lines = super::jsonl::JsonLines::new(file);
    while let Some(line) = lines.next_line()? {
        parser.feed(line, children, pricing)?;
    }
    parser.finish(path, child, project, index, pricing)
}

/// Line-by-line state of one transcript, so an appended transcript can resume where it stopped.
#[derive(Clone)]
struct Parser {
    agent: String,
    transcript: Transcript,
    first_time: f64,
    latest_time: f64,
    cwd: Option<String>,
    custom_title: Option<String>,
    ai_title: Option<String>,
    prompt_title: Option<String>,
    visible_count: usize,
    usage_by_request: HashMap<String, (Option<String>, MessageTokens)>,
    usage_order: Vec<String>,
    fast_requests: HashSet<String>,
    line_index: usize,
}

impl Parser {
    fn new(agent: &str) -> Self {
        Self {
            agent: agent.into(),
            // Claude Code keeps its original message label so cached search text stays valid.
            transcript: Transcript::new(if agent == "claudecode" {
                "claude"
            } else {
                agent
            }),
            first_time: 0.0,
            latest_time: 0.0,
            cwd: None,
            custom_title: None,
            ai_title: None,
            prompt_title: None,
            visible_count: 0,
            usage_by_request: HashMap::new(),
            usage_order: Vec::new(),
            fast_requests: HashSet::new(),
            line_index: 0,
        }
    }

    fn feed(
        &mut self,
        line: &str,
        children: &HashMap<String, String>,
        pricing: &Pricing,
    ) -> Result<()> {
        if line.trim().is_empty() {
            return Ok(());
        }
        let record_index = self.line_index;
        self.line_index += 1;
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            if record_index == 0 {
                return Err(InvalidSession("malformed first Claude record").into());
            }
            return Ok(());
        };
        if record_index == 0 {
            self.first_time = timestamp(&record);
        }
        if internal(&record) {
            return Ok(());
        }
        match record["type"].as_str() {
            Some("custom-title") => {
                if let Some(value) = title(&text(&record["customTitle"])) {
                    self.custom_title = Some(value);
                }
                return Ok(());
            }
            Some("ai-title") => {
                if let Some(value) = title(&text(&record["aiTitle"])) {
                    self.ai_title = Some(value);
                }
                return Ok(());
            }
            _ => {}
        }
        self.latest_time = self.latest_time.max(timestamp(&record));
        if self.cwd.is_none() {
            self.cwd = record["cwd"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
        }
        let raw = &record["message"];
        let user_title = if raw["role"] == "user" {
            let value = &raw["content"];
            if let Some(items) = value.as_array() {
                title(&super::message_text::strip_t3_wrappers(
                    &items
                        .iter()
                        .filter(|v| v.is_object() && v.get("text").is_some())
                        .map(|v| text(&v["text"]))
                        .collect::<Vec<_>>()
                        .join(" "),
                ))
            } else if value.is_string() {
                title(&super::message_text::strip_t3_wrappers(&text(value)))
            } else {
                None
            }
        } else {
            None
        };
        if raw["role"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty() && (s != "user" || user_title.is_some()))
        {
            self.visible_count += 1;
        }
        if self.prompt_title.is_none() && record_index < 20 {
            self.prompt_title = user_title;
        }
        if raw["role"] == "assistant" && raw["usage"].is_object() {
            let key = record["requestId"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    record["uuid"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                });
            if let Some(key) = key {
                if !self.usage_by_request.contains_key(key) {
                    self.usage_order.push(key.into());
                }
                self.usage_by_request.insert(
                    key.into(),
                    (
                        raw["model"]
                            .as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                        usage_tokens(&raw["usage"]),
                    ),
                );
                if raw["usage"]["speed"] == "fast" {
                    self.fast_requests.insert(key.into());
                }
            }
        }
        self.transcript.convert(&record, children, pricing);
        Ok(())
    }

    fn finish(
        self,
        path: &Path,
        child: Option<&Child>,
        project: &Path,
        index: &Value,
        pricing: &Pricing,
    ) -> Result<Option<(SessionHead, SessionDetail)>> {
        if self.line_index == 0 {
            return Err(InvalidSession("empty Claude session").into());
        }
        if self.visible_count == 0 {
            return Ok(None);
        }
        let id = child.map(|c| c.id.clone()).unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
        let explicit = child
            .and_then(|c| c.title.as_deref())
            .map(str::to_owned)
            .or_else(|| {
                index["entries"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|e| e["sessionId"] == id)
                    .and_then(|e| e.get("summary"))
                    .filter(|v| !v.is_null() && **v != false && **v != "")
                    .map(text)
            });
        let created = match self.first_time {
            0.0 => mtime(path)?,
            t => t,
        };
        let updated = created.max(self.latest_time);
        let directory = self
            .cwd
            .unwrap_or_else(|| project.to_string_lossy().into_owned());
        let title = self
            .custom_title
            .or(self.ai_title)
            .or_else(|| explicit.as_deref().and_then(title))
            .or(self.prompt_title)
            .or_else(|| {
                title(
                    &Path::new(&directory)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy(),
                )
            })
            .or_else(|| title(&project.file_name().unwrap_or_default().to_string_lossy()))
            .unwrap_or_else(|| "Untitled Session".into());
        let mut head_stats = SessionStats {
            message_count: self.visible_count,
            total_cache_read_tokens: Some(0.0),
            total_cache_create_tokens: Some(0.0),
            ..Default::default()
        };
        let mut models = BTreeMap::<String, f64>::new();
        let mut head_estimated = false;
        for key in self.usage_order {
            let (model, tokens) = &self.usage_by_request[&key];
            head_stats.total_input_tokens += tokens.input.unwrap_or(0.0);
            head_stats.total_output_tokens += tokens.output.unwrap_or(0.0);
            *head_stats.total_cache_read_tokens.as_mut().unwrap() +=
                tokens.cache_read.unwrap_or(0.0);
            *head_stats.total_cache_create_tokens.as_mut().unwrap() +=
                tokens.cache_create.unwrap_or(0.0);
            if !is_synthetic_model(model.as_deref()) && has_usage_tokens(tokens) {
                let speed = self.fast_requests.contains(&key).then_some("fast");
                if let Some(cost) = pricing.estimate_tracked(
                    priced_model(model.as_deref(), speed).as_deref(),
                    tokens,
                    0.0,
                    &mut head_stats.cost_inputs,
                ) {
                    head_stats.total_cost += cost;
                    head_estimated = true;
                }
                if let Some(model) = model {
                    *models.entry(model.clone()).or_default() +=
                        tokens.input.unwrap_or(0.0) + tokens.output.unwrap_or(0.0);
                }
            }
        }
        let mut messages = self.transcript.messages;
        finish_messages(&mut messages);
        let mut detail = detail(
            SessionReference {
                source_node_id: crate::model::local_source_node_id(),
                agent_name: self.agent.clone(),
                session_id: id,
            },
            directory,
            title,
            created,
            updated,
            messages,
            models,
        );
        detail.head.parent_reference =
            child
                .and_then(|c| c.parent.as_ref())
                .map(|id| SessionReference {
                    source_node_id: crate::model::local_source_node_id(),
                    agent_name: self.agent.clone(),
                    session_id: id.clone(),
                });
        head_stats.cost_source = head_estimated.then_some(CostSource::Estimated);
        let mut head = detail.head.clone();
        head.stats = head_stats;
        Ok(Some((head, detail)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn write(path: &Path, records: &[Value]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            path,
            records
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
    }
    #[test]
    fn incremental_metadata_rename_relinks_parent_and_removes_previous_identity() {
        let root = tempfile::tempdir().unwrap();
        let parent = root.path().join("project/parent.jsonl");
        let child = root
            .path()
            .join("project/parent/subagents/agent-worker.jsonl");
        let meta = child.with_extension("meta.json");
        write(
            &parent,
            &[
                json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"call","name":"Agent","input":{}}]}}),
            ],
        );
        write(
            &child,
            &[json!({"type":"user","message":{"role":"user","content":"Work"}})],
        );
        fs::write(
            &meta,
            json!({"agentId":"old-worker","toolUseId":"call"}).to_string(),
        )
        .unwrap();
        let pricing = Pricing::bundled();
        let previous = scan(root.path(), &pricing).unwrap();
        fs::write(
            &meta,
            json!({"agentId":"new-worker","toolUseId":"call","name":"Renamed"}).to_string(),
        )
        .unwrap();
        fs::create_dir_all(root.path().join("unrelated/session.jsonl")).unwrap();
        let mut checkpoints = Checkpoints::default();
        let delta = scan_changed(
            root.path(),
            &pricing,
            &[meta],
            &previous
                .iter()
                .map(crate::agents::SessionRecord::from)
                .collect::<Vec<_>>(),
            &mut checkpoints,
        )
        .unwrap();
        assert!(!delta.complete);
        assert_eq!(delta.upserts.len(), 2);
        assert_eq!(delta.removed.len(), 1);
        assert_eq!(delta.removed[0].session_id, "old-worker");
        let parent = delta
            .upserts
            .iter()
            .find(|s| s.head.reference.session_id == "parent")
            .unwrap();
        assert_eq!(
            parent.detail.messages[0].subagent_id.as_deref(),
            Some("new-worker")
        );
        fs::remove_file(&child).unwrap();
        let delta = scan_changed(
            root.path(),
            &pricing,
            &[child],
            &delta
                .upserts
                .iter()
                .map(crate::agents::SessionRecord::from)
                .collect::<Vec<_>>(),
            &mut checkpoints,
        )
        .unwrap();
        assert_eq!(delta.removed[0].session_id, "new-worker");
        assert_eq!(delta.upserts[0].detail.messages[0].subagent_id, None);
    }
    #[test]
    fn rejects_malformed_opening_record_but_skips_later_corruption() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("project/session.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let user = json!({"type":"user","timestamp":"2026-04-20T10:00:00+08:00","message":{"role":"user","content":"Visible"}}).to_string();
        fs::write(&path, format!("invalid\n{user}")).unwrap();
        assert!(scan(root.path(), &Pricing::bundled()).unwrap().is_empty());
        fs::write(&path, format!("{user}\ninvalid")).unwrap();
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].head.time_created, 1776650400000.0);
        assert_eq!(sessions[0].detail.messages.len(), 1);
    }
    #[test]
    fn late_custom_title_outranks_ai_title_and_prompt() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("project/session.jsonl");
        let mut records = vec![json!({"type":"user","message":{"role":"user","content":"Prompt"}})];
        records.extend(vec![json!({"type":"progress"}); 20]);
        records.push(json!({"type":"ai-title","aiTitle":"Generated","sessionId":"session"}));
        write(&path, &records);
        let title = || {
            scan(root.path(), &Pricing::bundled()).unwrap()[0]
                .head
                .title
                .clone()
        };
        assert_eq!(title(), "Generated");
        records.extend([
            json!({"type":"custom-title","customTitle":"Old name","sessionId":"session"}),
            json!({"type":"custom-title","customTitle":"New name","sessionId":"session"}),
            json!({"type":"ai-title","aiTitle":"Regenerated","sessionId":"session"}),
        ]);
        write(&path, &records);
        assert_eq!(title(), "New name");
    }
    #[test]
    fn matches_frozen_node_adapter_fixture() {
        let root = tempfile::tempdir().unwrap();
        let records: Vec<Value> =
            serde_json::from_str(include_str!("claudecode/fixtures/records.json")).unwrap();
        write(&root.path().join("project/session.jsonl"), &records);
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
        assert_reference(
            &sessions[0].head,
            &sessions[0].detail,
            include_str!("claudecode/fixtures/expected.json"),
        );
    }
    #[test]
    fn checkpoints_resume_appends_and_match_full_parses() {
        use std::io::Write;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("project/session.jsonl");
        let project = path.parent().unwrap().to_owned();
        fs::create_dir_all(&project).unwrap();
        let records = [
            json!({"type":"summary","summary":"Earlier work"}),
            json!({"type":"user","uuid":"u","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Inspect files"}}),
            json!({"type":"assistant","uuid":"a","requestId":"r","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":100,"output_tokens":2},"content":[{"type":"text","text":"Checking"},{"type":"tool_use","id":"call","name":"Read","input":{"file_path":"a.rs"}}]}}),
            json!({"type":"progress","timestamp":"2026-04-20T10:00:02Z"}),
            json!({"type":"assistant","uuid":"b","requestId":"r","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":100,"output_tokens":10},"content":[]}}),
            json!({"type":"user","uuid":"c","sourceToolAssistantUUID":"a","toolUseResult":{"success":false,"commandName":"read"},"message":{"role":"user","content":[{"type":"tool_result","content":"Failed"}]}}),
            json!({"type":"assistant","uuid":"d","requestId":"s","timestamp":"2026-04-20T10:00:06Z","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":5,"output_tokens":1},"content":[{"type":"text","text":"Done"}]}}),
        ];
        let pricing = Pricing::bundled();
        let children = HashMap::new();
        let mut checkpoints = Checkpoints::default();
        let compare = |checkpoints: &mut Checkpoints| {
            let encode = |result: Result<Option<(SessionHead, SessionDetail)>>| {
                result
                    .map(|parsed| serde_json::to_value(parsed).unwrap())
                    .map_err(|error| error.to_string())
            };
            assert_eq!(
                encode(checkpoints.parse(
                    &path,
                    "claudecode",
                    None,
                    &project,
                    &Value::Null,
                    &children,
                    &pricing
                )),
                encode(parse(
                    &path,
                    "claudecode",
                    None,
                    &project,
                    &Value::Null,
                    &children,
                    &pricing
                ))
            );
        };
        let mut file = File::create(&path).unwrap();
        compare(&mut checkpoints);
        for record in &records {
            let line = format!("{record}\n");
            let (head, rest) = line.split_at(line.len() / 2);
            for chunk in [head, rest] {
                file.write_all(chunk.as_bytes()).unwrap();
                file.flush().unwrap();
                compare(&mut checkpoints);
            }
        }
        fs::write(&path, format!("{}\n{}\n", records[1], records[6])).unwrap();
        compare(&mut checkpoints);
    }

    #[test]
    fn checkpoints_resume_lines_containing_invalid_utf8() {
        use std::io::Write;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("project/session.jsonl");
        let project = path.parent().unwrap().to_owned();
        fs::create_dir_all(&project).unwrap();
        let pricing = Pricing::bundled();
        let children = HashMap::new();
        let mut checkpoints = Checkpoints::default();

        // 57 raw bytes (< 64-byte tail window), 107 bytes after U+FFFD replacement.
        let mut first_line = b"{\"type\":\"summary\",\"summary\":\"".to_vec();
        first_line.extend([0xff; 25]);
        first_line.extend_from_slice(b"\"}\n");
        let mut file = File::create(&path).unwrap();
        file.write_all(&first_line).unwrap();
        file.flush().unwrap();
        assert!(
            checkpoints
                .parse(
                    &path,
                    "claudecode",
                    None,
                    &project,
                    &Value::Null,
                    &children,
                    &pricing
                )
                .unwrap()
                .is_none()
        );

        let mut user_line =
            b"{\"type\":\"user\",\"uuid\":\"u\",\"cwd\":\"/tmp/project\",\"timestamp\":\"2026-04-20T10:00:00Z\",\"message\":{\"role\":\"user\",\"content\":\"Hello "
                .to_vec();
        user_line.extend([0xff; 12]);
        user_line.extend_from_slice(b"\"}}\n");
        file.write_all(&user_line).unwrap();
        file.flush().unwrap();

        let resumed = checkpoints
            .parse(
                &path,
                "claudecode",
                None,
                &project,
                &Value::Null,
                &children,
                &pricing,
            )
            .unwrap();
        let full = parse(
            &path,
            "claudecode",
            None,
            &project,
            &Value::Null,
            &children,
            &pricing,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&resumed).unwrap(),
            serde_json::to_value(&full).unwrap()
        );

        writeln!(
            file,
            "{}",
            json!({"type":"assistant","uuid":"a","requestId":"r","timestamp":"2026-04-20T10:00:02Z","message":{"role":"assistant","model":"claude-sonnet-4-5","content":[{"type":"text","text":"Done"}]}})
        )
        .unwrap();
        file.flush().unwrap();
        let resumed_after_tail = checkpoints
            .parse(
                &path,
                "claudecode",
                None,
                &project,
                &Value::Null,
                &children,
                &pricing,
            )
            .unwrap();
        let full_after_tail = parse(
            &path,
            "claudecode",
            None,
            &project,
            &Value::Null,
            &children,
            &pricing,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&resumed_after_tail).unwrap(),
            serde_json::to_value(&full_after_tail).unwrap()
        );
    }
    #[test]
    fn deduplicates_request_usage_and_backfills_tool_results() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("project/session.jsonl");
        write(
            &path,
            &[
                json!({"type":"user","uuid":"u","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Inspect files"}}),
                json!({"type":"assistant","uuid":"a","requestId":"r","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":100,"output_tokens":2},"content":[{"type":"text","text":"Checking"},{"type":"tool_use","id":"call","name":"Read","input":{"file_path":"a.rs"}}]}}),
                json!({"type":"assistant","uuid":"b","requestId":"r","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":100,"output_tokens":10},"content":[]}}),
                json!({"type":"user","uuid":"c","sourceToolAssistantUUID":"a","toolUseResult":{"success":false,"commandName":"read"},"message":{"role":"user","content":[{"type":"tool_result","content":"Failed"}]}}),
            ],
        );
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let d = &sessions[0].detail;
        assert_eq!(d.messages.len(), 2);
        assert_eq!(d.head.stats.total_input_tokens, 100.0);
        assert_eq!(d.head.stats.total_output_tokens, 10.0);
        let MessagePart::Tool { state, .. } = &d.messages[1].parts[1] else {
            panic!()
        };
        assert_eq!(state.status, crate::model::ToolPartStatus::Error);
        assert_eq!(state.output.as_ref().unwrap()[0]["text"], "Failed");
    }
    #[test]
    fn first_tool_result_settles_the_call_even_when_empty() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("project/session.jsonl");
        write(
            &path,
            &[
                json!({"type":"user","uuid":"u","cwd":"/tmp/project","message":{"role":"user","content":"Inspect files"}}),
                json!({"type":"assistant","uuid":"a","message":{"role":"assistant","content":[{"type":"tool_use","id":"read","name":"Read","input":{}},{"type":"tool_use","id":"touch","name":"Bash","input":{}}]}}),
                json!({"type":"user","uuid":"r1","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"read","content":"first"}]}}),
                json!({"type":"user","uuid":"r2","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"read","content":"replayed"}]}}),
                json!({"type":"user","uuid":"r3","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"touch","content":""}]}}),
            ],
        );
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let [
            MessagePart::Tool { state: read, .. },
            MessagePart::Tool { state: touch, .. },
        ] = sessions[0].detail.messages[1].parts.as_slice()
        else {
            panic!()
        };
        assert_eq!(
            read.output,
            Some(json!([{"type":"text","text":"first","time_created":0.0}]))
        );
        assert_eq!(touch.status, crate::model::ToolPartStatus::Completed);
    }
    #[test]
    fn one_hour_cache_writes_cost_twice_input() {
        let root = tempfile::tempdir().unwrap();
        write(
            &root.path().join("project/session.jsonl"),
            &[
                json!({"type":"user","uuid":"u","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Inspect files"}}),
                json!({"type":"assistant","uuid":"a","requestId":"r","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":10,"output_tokens":5,"cache_creation_input_tokens":400,"cache_creation":{"ephemeral_5m_input_tokens":100,"ephemeral_1h_input_tokens":300}},"content":[{"type":"text","text":"Checking"}]}}),
            ],
        );
        let pricing = Pricing::bundled();
        let price = pricing.resolve("claude-sonnet-4-5").unwrap();
        let expected = 10.0 * price.input_cost_per_token
            + 5.0 * price.output_cost_per_token
            + 100.0 * price.cache_create_cost_per_token
            + 300.0 * 2.0 * price.input_cost_per_token;
        let sessions = scan(root.path(), &pricing).unwrap();
        let message = &sessions[0].detail.messages[1];
        assert_eq!(
            message.tokens.as_ref().unwrap().cache_create_1h,
            Some(300.0)
        );
        assert!((message.cost.unwrap() - expected).abs() < 1e-8);
        assert!((sessions[0].head.stats.total_cost - expected).abs() < 1e-8);
        crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
    }
    #[test]
    fn fast_requests_use_the_fast_mode_multiplier() {
        let root = tempfile::tempdir().unwrap();
        write(
            &root.path().join("project/session.jsonl"),
            &[
                json!({"type":"user","uuid":"u","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Inspect files"}}),
                json!({"type":"assistant","uuid":"a","requestId":"r","message":{"role":"assistant","model":"claude-opus-4-6","usage":{"input_tokens":100,"output_tokens":10,"speed":"fast"},"content":[{"type":"text","text":"Checking"}]}}),
            ],
        );
        let pricing = Pricing::bundled();
        let tokens = serde_json::from_value(json!({"input":100,"output":10})).unwrap();
        let standard = pricing
            .estimate(Some("claude-opus-4-6"), &tokens, 0.0)
            .unwrap();
        let sessions = scan(root.path(), &pricing).unwrap();
        assert!((sessions[0].detail.messages[1].cost.unwrap() - standard * 6.0).abs() < 1e-8);
        assert!((sessions[0].head.stats.total_cost - standard * 6.0).abs() < 1e-8);
        assert_eq!(
            sessions[0].detail.messages[1].model.as_deref(),
            Some("claude-opus-4-6")
        );
        crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
    }
    #[test]
    fn child_metadata_links_parent_call_and_nested_session() {
        let root = tempfile::tempdir().unwrap();
        write(
            &root.path().join("project/parent.jsonl"),
            &[
                json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"call","name":"Agent","input":{}}]}}),
            ],
        );
        let child = root
            .path()
            .join("project/parent/subagents/agent-worker.jsonl");
        write(
            &child,
            &[json!({"type":"user","message":{"role":"user","content":"Work"}})],
        );
        fs::write(child.with_extension("meta.json"), json!({"agentId":"worker","parentAgentId":"nested","name":"Worker title","toolUseId":"call"}).to_string()).unwrap();
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let parent = sessions
            .iter()
            .find(|s| s.detail.head.reference.session_id == "parent")
            .unwrap();
        let child = sessions
            .iter()
            .find(|s| s.detail.head.reference.session_id == "worker")
            .unwrap();
        assert_eq!(
            parent.detail.messages[0].subagent_id.as_deref(),
            Some("worker")
        );
        assert_eq!(
            child
                .detail
                .head
                .parent_reference
                .as_ref()
                .unwrap()
                .session_id,
            "nested"
        );
        assert_eq!(child.detail.head.title, "Worker title");
    }

    #[test]
    fn strips_t3_wrappers_from_user_prompts_and_preserves_assistant_text() {
        let root = tempfile::tempdir().unwrap();
        let reply = "Preserve `<t3_code_instructions>...</t3_code_instructions>` in replies";
        write(
            &root.path().join("project/session.jsonl"),
            &[
                json!({"type":"user","uuid":"u","cwd":"/tmp/project","message":{"role":"user","content":"<t3_code_instructions>\nMode\n</t3_code_instructions>\n\n<user_request>\nCheck Claude prompt\n</user_request><runtime_info>info</runtime_info>"}}),
                json!({"type":"assistant","uuid":"a","requestId":"r","message":{"role":"assistant","model":"claude-sonnet-4-5","content":[{"type":"text","text":reply}]}}),
            ],
        );
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        assert_eq!(sessions[0].head.title, "Check Claude prompt");
        assert!(matches!(
            &sessions[0].detail.messages[0].parts[0],
            MessagePart::Text { text, .. } if text == "Check Claude prompt"
        ));
        assert!(matches!(
            &sessions[0].detail.messages[1].parts[0],
            MessagePart::Text { text, .. } if text == reply
        ));
    }

    #[test]
    fn skips_pricing_and_model_usage_for_synthetic_and_zero_token_records() {
        let root = tempfile::tempdir().unwrap();
        write(
            &root.path().join("project/mixed.jsonl"),
            &[
                json!({"type":"user","uuid":"u1","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Run check"}}),
                json!({"type":"assistant","uuid":"a1","requestId":"r1","timestamp":"2026-04-20T10:00:01Z","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":100,"output_tokens":20},"content":[{"type":"text","text":"Done"}]}}),
                json!({"type":"assistant","uuid":"a2","requestId":"r2","timestamp":"2026-04-20T10:00:02Z","message":{"role":"assistant","model":"<synthetic>","usage":{"input_tokens":0,"output_tokens":0,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},"content":[{"type":"text","text":"No response requested."}]}}),
                json!({"type":"assistant","uuid":"a3","requestId":"r3","timestamp":"2026-04-20T10:00:03Z","message":{"role":"assistant","model":"unknown-zero-model","usage":{"input_tokens":0,"output_tokens":0},"content":[{"type":"text","text":"Empty usage"}]}}),
            ],
        );
        write(
            &root.path().join("project/only-synthetic.jsonl"),
            &[
                json!({"type":"user","uuid":"u1","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Cancel"}}),
                json!({"type":"assistant","uuid":"a1","requestId":"r1","timestamp":"2026-04-20T10:00:01Z","message":{"role":"assistant","model":"<synthetic>","usage":{"input_tokens":0,"output_tokens":0},"content":[{"type":"text","text":"Interrupted"}]}}),
            ],
        );
        let pricing = Pricing::bundled();
        let sessions = scan(root.path(), &pricing).unwrap();
        let mixed = sessions
            .iter()
            .find(|s| s.head.reference.session_id == "mixed")
            .unwrap();
        assert_eq!(mixed.head.stats.cost_inputs.len(), 1);
        assert!(mixed.head.stats.cost_inputs[0].cost.is_some());
        assert_eq!(mixed.detail.head.stats.cost_inputs.len(), 1);
        assert!(mixed.detail.messages[2].cost_inputs.is_empty());
        assert_eq!(mixed.detail.messages[2].cost_source, None);
        assert!(mixed.detail.messages[3].cost_inputs.is_empty());
        assert_eq!(
            mixed
                .head
                .model_usage
                .as_ref()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            vec!["claude-sonnet-4-5"]
        );

        let only = sessions
            .iter()
            .find(|s| s.head.reference.session_id == "only-synthetic")
            .unwrap();
        assert!(only.head.stats.cost_inputs.is_empty());
        assert_eq!(only.head.stats.cost_source, None);
        assert_eq!(only.head.model_usage, None);

        crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
    }
}
