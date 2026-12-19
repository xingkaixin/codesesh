mod checkpoints;
mod exec;
mod parser;
mod patch;
pub(crate) mod rollout;
mod tool_events;
mod usage;

use super::{ParsedSession, parallel};
use crate::{model::*, pricing::Pricing};
use anyhow::Result;
pub use checkpoints::Checkpoints;
use parser::Parser;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    path::{Path, PathBuf},
};
use usage::Usage;
use walkdir::WalkDir;

fn parse_batch_with_checkpoints(
    paths: Vec<PathBuf>,
    titles: &HashMap<String, String>,
    pricing: &Pricing,
    checkpoints: &mut Checkpoints,
) -> Result<Vec<(PathBuf, bool, Option<SessionDetail>)>> {
    let workers = parallel::worker_count(paths.len());
    if workers <= 1 {
        let mut results = Vec::with_capacity(paths.len());
        for path in paths {
            let exists = rollout::physical_path(&path)?.is_some();
            let detail = if exists {
                checkpoints.parse(&path, titles, pricing)?
            } else {
                None
            };
            results.push((path, exists, detail));
        }
        return Ok(results);
    }
    let mut results = Vec::with_capacity(paths.len());
    let mut seen_models = HashSet::new();
    // Process in bounded waves so evicted checkpoints are reclaimed instead of accumulating across the batch.
    let wave_size = (workers * 2).max(1);
    for chunk in paths.chunks(wave_size) {
        let jobs: Vec<_> = chunk
            .iter()
            .map(|path| {
                let logical = rollout::logical_path(path);
                let prev = checkpoints.take(&logical);
                (path.clone(), logical, prev)
            })
            .collect();
        let wave_results = parallel::run_ordered(
            jobs,
            workers,
            pricing,
            &mut seen_models,
            "codex batch worker panicked",
            |(path, logical, prev)| {
                let (exists, detail, next_cp) = match rollout::physical_path(&path) {
                    Ok(Some(_)) => Checkpoints::parse_one(&path, prev, titles, pricing)
                        .map(|(detail, next_cp)| (true, detail, next_cp))?,
                    Ok(None) => (false, None, None),
                    Err(error) => return Err(error.into()),
                };
                Ok((path, logical, exists, detail, next_cp))
            },
        )?;
        for (path, logical, exists, detail, next_cp) in wave_results {
            if let Some(cp) = next_cp {
                checkpoints.push(logical, cp);
            }
            results.push((path, exists, detail));
        }
    }
    Ok(results)
}

fn read_titles(root: &Path, strict: bool) -> Result<HashMap<String, String>> {
    let mut titles = HashMap::new();
    let Ok(file) = File::open(root.join("session_index.jsonl")) else {
        return Ok(titles);
    };
    let mut lines = super::jsonl::JsonLines::new(file);
    loop {
        let line = if strict {
            lines.next_line()?
        } else {
            match lines.next_line() {
                Ok(line) => line,
                Err(_) => break,
            }
        };
        let Some(line) = line else {
            break;
        };
        if let Some((id, title)) = parser::parse_title_entry(line) {
            titles.insert(id, title);
        }
    }
    Ok(titles)
}

pub fn scan(root: &Path, pricing: &Pricing) -> Result<Vec<ParsedSession>> {
    let titles = read_titles(root, false)?;
    let paths = rollout::paths(root)?;
    let workers = parallel::worker_count(paths.len());
    let mut sessions = Vec::new();
    if workers <= 1 {
        for path in paths {
            if let Some(detail) = parse(&path, &titles, pricing)? {
                sessions.push(ParsedSession {
                    source: path,
                    head: detail.head.clone(),
                    detail,
                });
            }
        }
    } else {
        let titles_ref = &titles;
        let mut seen_models = HashSet::new();
        let parsed = parallel::run_ordered(
            paths,
            workers,
            pricing,
            &mut seen_models,
            "codex scan worker panicked",
            |path| {
                let detail = parse(&path, titles_ref, pricing)?;
                Ok(detail.map(|detail| ParsedSession {
                    source: path,
                    head: detail.head.clone(),
                    detail,
                }))
            },
        )?;
        sessions.extend(parsed.into_iter().flatten());
    }
    merge_children(&mut sessions, pricing, None, &[], None)?;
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

pub fn scan_changed(
    root: &Path,
    pricing: &Pricing,
    paths: &[PathBuf],
    previous: &[crate::agents::SessionRecord],
    checkpoints: &mut Checkpoints,
) -> Result<super::ScanDelta> {
    if paths.iter().any(|path| {
        path.file_name()
            .is_some_and(|name| name == "session_index.jsonl")
            || path == root
    }) {
        let upserts = scan(root, pricing)?;
        for old in previous {
            if rollout::physical_path(&old.source)?.is_some()
                && !upserts.iter().any(|session| session.source == old.source)
            {
                anyhow::bail!("Codex source is incomplete: {}", old.source.display());
            }
        }
        let ids: std::collections::HashSet<_> = upserts
            .iter()
            .map(|session| session.head.reference.clone())
            .collect();
        let removed = previous
            .iter()
            .filter(|session| !ids.contains(&session.head.reference))
            .map(|session| session.head.reference.clone())
            .collect();
        return Ok(super::ScanDelta {
            upserts,
            removed,
            complete: true,
        });
    }
    let mut files = std::collections::HashSet::<PathBuf>::new();
    for path in paths {
        if path.is_dir() {
            for entry in WalkDir::new(path) {
                let entry = entry?;
                if entry.file_type().is_file() && rollout::is_rollout(entry.path()) {
                    files.insert(rollout::logical_path(entry.path()));
                }
            }
        } else if rollout::is_rollout(path) {
            files.insert(rollout::logical_path(path));
        }
    }
    for session in previous {
        if paths.iter().any(|path| session.source.starts_with(path)) {
            files.insert(session.source.clone());
        }
    }
    let titles = read_titles(root, true)?;
    let mut affected = std::collections::HashSet::<String>::new();
    for session in previous
        .iter()
        .filter(|session| files.contains(&session.source))
    {
        affected.insert(session.head.reference.session_id.clone());
        if let Some(parent) = &session.head.parent_reference {
            affected.insert(parent.session_id.clone());
        }
    }
    let mut changed = Vec::new();
    let mut sorted_files: Vec<PathBuf> = files.iter().cloned().collect();
    sorted_files.sort();
    for (file, exists, detail) in
        parse_batch_with_checkpoints(sorted_files, &titles, pricing, checkpoints)?
    {
        if exists && let Some(detail) = detail {
            affected.insert(detail.head.reference.session_id.clone());
            if let Some(parent) = &detail.head.parent_reference {
                affected.insert(parent.session_id.clone());
            }
            changed.push(ParsedSession {
                source: file,
                head: detail.head.clone(),
                detail,
            });
        } else if exists && previous.iter().any(|session| session.source == file) {
            anyhow::bail!("Codex source is incomplete: {}", file.display());
        }
    }
    let related_sources: Vec<PathBuf> = previous
        .iter()
        .filter(|session| {
            affected.contains(&session.head.reference.session_id)
                && !files.contains(&session.source)
        })
        .map(|session| session.source.clone())
        .collect();
    for (source, exists, detail) in
        parse_batch_with_checkpoints(related_sources, &titles, pricing, checkpoints)?
    {
        if exists {
            if let Some(detail) = detail {
                changed.push(ParsedSession {
                    source,
                    head: detail.head.clone(),
                    detail,
                });
            } else {
                anyhow::bail!("Codex source is incomplete: {}", source.display());
            }
        }
    }
    let mut all = changed;
    merge_children(
        &mut all,
        pricing,
        Some(&affected),
        previous,
        Some(&mut checkpoints.children),
    )?;
    let upserts: Vec<_> = all
        .into_iter()
        .filter(|session| affected.contains(&session.head.reference.session_id))
        .collect();
    let current: std::collections::HashSet<_> = upserts
        .iter()
        .map(|session| session.head.reference.clone())
        .collect();
    let removed = previous
        .iter()
        .filter(|session| {
            affected.contains(&session.head.reference.session_id)
                && !current.contains(&session.head.reference)
        })
        .map(|session| session.head.reference.clone())
        .collect();
    Ok(super::ScanDelta {
        upserts,
        removed,
        complete: false,
    })
}

fn merge_children(
    sessions: &mut [ParsedSession],
    pricing: &Pricing,
    selected: Option<&std::collections::HashSet<String>>,
    previous: &[crate::agents::SessionRecord],
    mut cache: Option<&mut HashMap<PathBuf, ChildSummary>>,
) -> Result<()> {
    let mut children = HashMap::<String, Vec<(SessionStats, Option<Message>)>>::new();
    let current: std::collections::HashSet<_> =
        sessions.iter().map(|s| &s.head.reference).collect();
    let records = sessions
        .iter()
        .map(|s| (&s.head, s.source.as_path()))
        .chain(
            previous
                .iter()
                .filter(|s| {
                    !current.contains(&s.head.reference)
                        && selected.is_none_or(|ids| !ids.contains(&s.head.reference.session_id))
                })
                .map(|s| (&s.head, s.source.as_path())),
        );
    let mut pending_children = Vec::new();
    for (head, source) in records {
        if let Some(parent) = &head.parent_reference
            && selected.is_none_or(|ids| ids.contains(&parent.session_id))
        {
            pending_children.push((parent.session_id.clone(), head, source));
        }
    }
    if let Some(cache) = cache.as_deref_mut() {
        for (parent_id, head, source) in pending_children {
            let summary = cached_child_summary(cache, head, source, pricing)?;
            children.entry(parent_id).or_default().push(summary);
        }
    } else {
        let workers = parallel::worker_count(pending_children.len());
        if workers <= 1 {
            for (parent_id, head, source) in pending_children {
                let summary = child_summary(head, source, pricing)?;
                children.entry(parent_id).or_default().push(summary);
            }
        } else {
            let mut seen_models = HashSet::new();
            let summaries = parallel::run_ordered(
                pending_children,
                workers,
                pricing,
                &mut seen_models,
                "codex child summary worker panicked",
                |(parent_id, head, source)| {
                    let summary = child_summary(head, source, pricing)?;
                    Ok((parent_id, summary))
                },
            )?;
            for (parent_id, summary) in summaries {
                children.entry(parent_id).or_default().push(summary);
            }
        }
    }
    if let Some(cache) = cache {
        let known: std::collections::HashSet<_> = sessions
            .iter()
            .map(|session| &session.source)
            .chain(previous.iter().map(|session| &session.source))
            .collect();
        cache.retain(|source, _| known.contains(source));
    }
    for session in sessions {
        if selected.is_some_and(|ids| !ids.contains(&session.head.reference.session_id)) {
            continue;
        }
        let Some(summaries) = children.get_mut(&session.head.reference.session_id) else {
            continue;
        };
        summaries.sort_by(|(_, a), (_, b)| {
            a.as_ref()
                .map(|m| m.time_created)
                .unwrap_or(0.0)
                .total_cmp(&b.as_ref().map(|m| m.time_created).unwrap_or(0.0))
        });
        for (stats, message) in summaries.iter() {
            session.detail.head.stats.total_input_tokens += stats.total_input_tokens;
            session.detail.head.stats.total_output_tokens += stats.total_output_tokens;
            session.detail.head.stats.total_cost += stats.total_cost;
            session
                .detail
                .head
                .stats
                .cost_inputs
                .extend(stats.cost_inputs.iter().cloned());
            if let Some(count) = stats.total_cache_read_tokens.filter(|count| *count != 0.0) {
                *session
                    .detail
                    .head
                    .stats
                    .total_cache_read_tokens
                    .get_or_insert(0.0) += count;
            }
            if let Some(message) = message {
                let text = message.parts.iter().find_map(|part| match part {
                    MessagePart::Text { text, .. } => Some(text),
                    _ => None,
                });
                let exists = session.detail.messages.iter().any(|visible| {
                    let same_text = text.is_some()
                        && visible.parts.iter().any(|part| {
                            matches!(part, MessagePart::Text { text: existing, .. } if Some(existing) == text)
                        });
                    let same_id =
                        message.subagent_id.is_some() && message.subagent_id == visible.subagent_id;
                    let different_id = message.subagent_id.is_some()
                        && visible.subagent_id.is_some()
                        && message.subagent_id != visible.subagent_id;
                    let same_nickname =
                        message.nickname.is_some() && message.nickname == visible.nickname;
                    if visible.automated == Some(true) {
                        same_text && (same_id || (!different_id && same_nickname))
                    } else {
                        same_id || (!different_id && same_nickname && same_text)
                    }
                });
                if !exists {
                    session.detail.messages.push(message.clone());
                }
            }
        }
        session
            .detail
            .messages
            .sort_by(|a, b| a.time_created.total_cmp(&b.time_created));
        session.detail.head.stats.message_count = session.detail.messages.len();
    }
    Ok(())
}

struct ChildSummary {
    physical: PathBuf,
    len: u64,
    modified: std::time::SystemTime,
    generation: u64,
    summary: (SessionStats, Option<Message>),
}

// A parent refresh re-summarizes every child; unchanged children would be read in full each time.
fn cached_child_summary(
    cache: &mut HashMap<PathBuf, ChildSummary>,
    head: &SessionHead,
    source: &Path,
    pricing: &Pricing,
) -> Result<(SessionStats, Option<Message>)> {
    let physical = rollout::physical_path(source)?.unwrap_or_else(|| rollout::logical_path(source));
    let metadata = std::fs::metadata(&physical)?;
    let modified = metadata.modified()?;
    if let Some(entry) = cache.get(source)
        && entry.physical == physical
        && entry.len == metadata.len()
        && entry.modified == modified
        && entry.generation == pricing.generation()
    {
        return Ok(entry.summary.clone());
    }
    let summary = child_summary(head, source, pricing)?;
    cache.insert(
        source.to_owned(),
        ChildSummary {
            physical,
            len: metadata.len(),
            modified,
            generation: pricing.generation(),
            summary: summary.clone(),
        },
    );
    Ok(summary)
}

fn child_summary(
    head: &SessionHead,
    source: &Path,
    pricing: &Pricing,
) -> Result<(SessionStats, Option<Message>)> {
    let mut usage = Usage::default();
    let mut model = None;
    let mut service_tier = None;
    let mut nickname = None;
    let mut meta_seen = false;
    let mut latest = None;
    let mut final_output = None;
    let (reader, physical) = rollout::open(source)?;
    let fallback = crate::time::file_mtime_ms(&physical)?;
    let mut lines = super::jsonl::JsonLines::new(reader);
    while let Some(line) = lines.next_line()? {
        let Some(record) = parser::parse_child_summary_line(line) else {
            continue;
        };
        match record {
            parser::ChildSummaryLine::SessionMeta {
                model: next_model,
                agent_nickname,
                id,
                forked,
            } => {
                if let Some(value) = next_model
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                {
                    model = Some(value.trim().to_owned());
                }
                // A forked rollout replays its parent's session_meta later in the file.
                if !meta_seen {
                    meta_seen = true;
                    nickname = agent_nickname.map(std::borrow::Cow::into_owned);
                    usage = Usage::from_meta(id.as_deref(), forked);
                }
            }
            parser::ChildSummaryLine::TurnContext {
                model: next_model,
                turn_id,
            } => {
                if let Some(value) = next_model
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                {
                    model = Some(value.trim().to_owned());
                }
                usage.turn_id(turn_id.as_deref());
            }
            parser::ChildSummaryLine::ThreadSettings {
                service_tier: next_tier,
                model: next_model,
            } => {
                if let Some(tier) = next_tier {
                    service_tier = Some(tier.into_owned());
                }
                if let Some(value) = next_model
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                {
                    model = Some(value.trim().to_owned());
                }
            }
            parser::ChildSummaryLine::TokenCount { total, last } => usage.consume_counts(
                total,
                last,
                model.as_deref(),
                service_tier.as_deref(),
                pricing,
                &mut [],
            ),
            parser::ChildSummaryLine::TokenUsageRecord(payload) => usage.record(&payload),
            parser::ChildSummaryLine::Compacted { response_id } => usage.compacted_id(
                response_id.as_deref(),
                model.as_deref(),
                service_tier.as_deref(),
                pricing,
                &mut [],
            ),
            parser::ChildSummaryLine::AssistantMessage {
                record_time,
                record_phase,
                payload,
            } => {
                let text = clean(&content(&payload, true));
                if text.is_empty() {
                    continue;
                }
                let time = if record_time != 0.0 {
                    record_time
                } else {
                    let payload_time = super::jsonl::timestamp(&payload);
                    if payload_time != 0.0 {
                        payload_time
                    } else {
                        fallback
                    }
                };
                let mut output = message(
                    Role::Assistant,
                    MessagePart::Text {
                        text,
                        time_created: Some(time),
                    },
                    time,
                    None,
                );
                output.id = payload["id"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("codex-subagent-{}", head.reference.session_id));
                output.subagent_id = Some(head.reference.session_id.clone());
                output.nickname = nickname.clone();
                if record_phase.as_deref() == Some("final_answer")
                    || payload["phase"] == "final_answer"
                {
                    final_output = Some(output.clone());
                }
                latest = Some(output);
            }
        }
    }
    Ok((usage.stats(0), final_output.or(latest)))
}

fn trim_trailing_lines_len(s: &str) -> usize {
    let bytes = s.as_bytes();
    let mut end = bytes.len();
    while end > 0 && bytes[end - 1] == b'\n' {
        end -= 1;
        if end > 0 && bytes[end - 1] == b'\r' {
            end -= 1;
        }
    }
    end
}

fn has_trailing_line_space(s: &str) -> bool {
    let bytes = s.as_bytes();
    let len = bytes.len();
    if len == 0 {
        return false;
    }
    let mut eof = len;
    if bytes[eof - 1] == b'\r' {
        eof -= 1;
    }
    if eof > 0 && matches!(bytes[eof - 1], b' ' | b'\t') {
        return true;
    }
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' && i > 0 {
            let mut prev = i - 1;
            if bytes[prev] == b'\r' {
                if prev == 0 {
                    continue;
                }
                prev -= 1;
            }
            if matches!(bytes[prev], b' ' | b'\t') {
                return true;
            }
        }
    }
    false
}

fn strip_trailing_line_spaces_and_lines(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (index, line) in s.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if let Some(body) = line.strip_suffix('\r') {
            out.push_str(body.trim_end_matches([' ', '\t']));
            out.push('\r');
        } else {
            out.push_str(line.trim_end_matches([' ', '\t']));
        }
    }
    let end = trim_trailing_lines_len(&out);
    out.truncate(end);
    out
}

pub(super) fn clean_in_place(text: &mut String) {
    if text.as_bytes().contains(&b'<') {
        *text = super::message_text::strip_tags(text);
    }
    if !has_trailing_line_space(text) {
        let end = trim_trailing_lines_len(text);
        text.truncate(end);
        return;
    }
    *text = strip_trailing_line_spaces_and_lines(text);
}

fn clean(text: &str) -> String {
    if text.as_bytes().contains(&b'<') {
        let mut stripped = super::message_text::strip_tags(text);
        if !has_trailing_line_space(&stripped) {
            let end = trim_trailing_lines_len(&stripped);
            stripped.truncate(end);
            return stripped;
        }
        return strip_trailing_line_spaces_and_lines(&stripped);
    }
    if !has_trailing_line_space(text) {
        return text[..trim_trailing_lines_len(text)].to_owned();
    }
    strip_trailing_line_spaces_and_lines(text)
}

fn content(payload: &Value, assistant: bool) -> String {
    match &payload["content"] {
        Value::Array(items) => items
            .iter()
            .filter_map(|item| {
                if assistant && item["type"] != "output_text" {
                    return None;
                }
                item["text"].as_str().or_else(|| item.as_str())
            })
            .collect::<Vec<_>>()
            .join(if assistant { "\n" } else { " " }),
        Value::String(text) if !assistant => text.clone(),
        _ => String::new(),
    }
}

pub fn parse(
    path: &Path,
    titles: &HashMap<String, String>,
    pricing: &Pricing,
) -> Result<Option<SessionDetail>> {
    let (reader, physical) = rollout::open(path)?;
    let mut lines = super::jsonl::JsonLines::new(reader);
    let Some(line) = lines.next_line()? else {
        return Ok(None);
    };
    let Some(mut parser) = Parser::new(path, &physical, line)? else {
        return Ok(None);
    };
    parser.feed(line, pricing);
    while let Some(line) = lines.next_line()? {
        parser.feed(line, pricing);
    }
    Ok(parser.finish(titles))
}

fn message(role: Role, part: MessagePart, time: f64, model: Option<String>) -> Message {
    let agent = (role == Role::Assistant).then(|| "codex".into());
    Message {
        cost_inputs: Vec::new(),
        cost_breakdown: None,
        id: String::new(),
        role,
        agent,
        time_created: time,
        time_completed: None,
        mode: None,
        model,
        provider: None,
        tokens: None,
        cost: Some(0.0),
        cost_source: None,
        parts: vec![part],
        subagent_id: None,
        nickname: None,
        automated: None,
    }
}

#[cfg(test)]
mod tests;
