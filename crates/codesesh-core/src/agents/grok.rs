use super::jsonl::CachedSources;
use super::{ParsedSession, claudecode::common::InvalidSession, tool_calls};
use crate::{model::*, pricing::Pricing, projects::path_identity};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

mod helpers;
mod transcript;
use helpers::*;
#[cfg(test)]
use transcript::transcript;
use transcript::{Transcript, parse_transcript};

struct ParsedGrokSession {
    session: ParsedSession,
    spawned_children: Vec<(String, String)>,
    is_subagent: bool,
}

fn grok_reference(session_id: String) -> SessionReference {
    SessionReference {
        source_node_id: crate::model::local_source_node_id(),
        agent_name: "grok".into(),
        session_id,
    }
}

fn set_parent_reference(session: &mut ParsedSession, parent_id: String) {
    if session.head.reference.session_id == parent_id {
        return;
    }
    let parent = grok_reference(parent_id);
    session.head.parent_reference = Some(parent.clone());
    session.detail.head.parent_reference = Some(parent);
}

fn apply_spawned_links(
    parsed: &mut [ParsedGrokSession],
    child_to_parent: &BTreeMap<String, String>,
) {
    for item in parsed {
        if item.session.head.parent_reference.is_none()
            && let Some(parent_id) = child_to_parent.get(&item.session.head.reference.session_id)
        {
            set_parent_reference(&mut item.session, parent_id.clone());
        }
    }
}

fn scan_updates_for_spawns(
    updates_path: &Path,
    remaining: &mut HashSet<String>,
    found: &mut BTreeMap<String, String>,
) {
    let summary_path = updates_path.with_file_name("summary.json");
    let Ok(summary_meta) = fs::metadata(&summary_path) else {
        return;
    };
    if !summary_meta.is_file() {
        return;
    }
    let Ok(metadata) = fs::metadata(updates_path) else {
        return;
    };
    if !metadata.is_file() {
        return;
    }
    let Ok(file) = fs::File::open(updates_path) else {
        return;
    };
    let mut lines = super::jsonl::JsonLines::new(file);
    let mut spawn_lines = Vec::new();
    let mut has_rewind = false;
    while let Ok(Some(line)) = lines.next_line() {
        if line.contains("subagent_spawned") {
            spawn_lines.push(line.to_owned());
        }
        if line.contains("rewind_marker") {
            has_rewind = true;
        }
    }
    if spawn_lines.is_empty() {
        return;
    }
    let summary_id = || -> Option<String> {
        let bytes = fs::read(&summary_path).ok()?;
        let summary: Value = serde_json::from_str(&String::from_utf8_lossy(&bytes)).ok()?;
        string(&summary["info"]["id"])
    };
    let mut fallback_parent: Option<Option<String>> = None;
    let mut record_spawn = |value: &Value| -> bool {
        let Some(e) = unpack(value, 0.0) else {
            return false;
        };
        if e.method != XAI || e.update["sessionUpdate"] != "subagent_spawned" {
            return false;
        }
        let Some(child_id) = string(&e.update["child_session_id"]) else {
            return false;
        };
        if !remaining.contains(&child_id) {
            return false;
        }
        let parent_id = string(&e.update["parent_session_id"])
            .filter(|parent| parent != &child_id)
            .or_else(|| {
                fallback_parent
                    .get_or_insert_with(summary_id)
                    .clone()
                    .filter(|parent| parent != &child_id)
            });
        if let Some(parent_id) = parent_id {
            remaining.remove(&child_id);
            found.insert(child_id, parent_id);
        }
        remaining.is_empty()
    };
    if has_rewind {
        let Ok(iter) = super::jsonl::records(updates_path, || false) else {
            return;
        };
        let records: Vec<Value> = iter
            .filter_map(Result::ok)
            .filter(Value::is_object)
            .collect();
        for index in canonical(&records, 0.0) {
            if record_spawn(&records[index]) {
                return;
            }
        }
    } else {
        for line in &spawn_lines {
            if let Ok(value) = serde_json::from_str::<Value>(line)
                && value.is_object()
                && record_spawn(&value)
            {
                return;
            }
        }
    }
}

fn find_spawn_parents(
    base: &Path,
    preferred_dirs: &BTreeSet<PathBuf>,
    unresolved: &HashSet<String>,
    skip_summaries: &HashSet<PathBuf>,
) -> BTreeMap<String, String> {
    let mut remaining = unresolved.clone();
    let mut found = BTreeMap::new();
    let mut checked = HashSet::new();
    for dir in preferred_dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let updates = entry.path().join("updates.jsonl");
            if !checked.insert(updates.clone())
                || skip_summaries.contains(&updates.with_file_name("summary.json"))
            {
                continue;
            }
            scan_updates_for_spawns(&updates, &mut remaining, &mut found);
            if remaining.is_empty() {
                return found;
            }
        }
    }
    if base.is_dir() {
        for entry in walkdir::WalkDir::new(base).into_iter().flatten() {
            if !entry.file_type().is_file() || entry.file_name() != "updates.jsonl" {
                continue;
            }
            let updates = entry.into_path();
            if !checked.insert(updates.clone())
                || skip_summaries.contains(&updates.with_file_name("summary.json"))
            {
                continue;
            }
            scan_updates_for_spawns(&updates, &mut remaining, &mut found);
            if remaining.is_empty() {
                break;
            }
        }
    }
    found
}

#[cfg(test)]
pub fn scan(root: &Path, pricing: &Pricing) -> anyhow::Result<Vec<ParsedSession>> {
    scan_cached(root, pricing, &CachedSources::default())
}

pub(super) fn scan_cached(
    root: &Path,
    pricing: &Pricing,
    cached_sources: &CachedSources<'_>,
) -> anyhow::Result<Vec<ParsedSession>> {
    let sessions = root.join("sessions");
    let base = if sessions.is_dir() {
        sessions.as_path()
    } else {
        root
    };
    let mut parsed = Vec::new();
    if !base.exists() {
        return Ok(Vec::new());
    }
    for entry in walkdir::WalkDir::new(base) {
        let entry = entry?;
        if !entry.file_type().is_file() || entry.file_name() != "summary.json" {
            continue;
        }
        let path = entry.path();
        let cached = cached_sources.paths.contains(path);
        match parse_source(path, pricing, |id| {
            cached_sources.reject_invalid(id, cached)
        }) {
            Ok(Some(item)) => parsed.push(item),
            Ok(None) if cached => return Err(InvalidSession("incomplete Grok session").into()),
            Ok(None) => {}
            Err(error) if !cached && error.is::<InvalidSession>() => {}
            Err(error) => return Err(error),
        }
    }
    parsed.sort_by(|a, b| {
        b.session
            .detail
            .head
            .time_updated
            .total_cmp(&a.session.detail.head.time_updated)
            .then_with(|| {
                a.session
                    .detail
                    .head
                    .reference
                    .session_id
                    .cmp(&b.session.detail.head.reference.session_id)
            })
    });
    let mut child_to_parent = BTreeMap::new();
    for item in &parsed {
        for (child_id, parent_id) in &item.spawned_children {
            child_to_parent
                .entry(child_id.clone())
                .or_insert_with(|| parent_id.clone());
        }
    }
    apply_spawned_links(&mut parsed, &child_to_parent);
    Ok(parsed.into_iter().map(|item| item.session).collect())
}

#[cfg(test)]
pub fn scan_paths(
    _root: &Path,
    pricing: &Pricing,
    sources: &[PathBuf],
) -> anyhow::Result<Vec<ParsedSession>> {
    let mut parsed = Vec::new();
    for source in sources.iter().collect::<BTreeSet<_>>() {
        match parse_source(source, pricing, |_| false) {
            Ok(Some(item)) => parsed.push(item),
            Ok(None) => {}
            Err(error) if error.is::<InvalidSession>() => {}
            Err(error) => return Err(error),
        }
    }
    let mut child_to_parent = BTreeMap::new();
    for item in &parsed {
        for (child_id, parent_id) in &item.spawned_children {
            child_to_parent
                .entry(child_id.clone())
                .or_insert_with(|| parent_id.clone());
        }
    }
    apply_spawned_links(&mut parsed, &child_to_parent);
    Ok(parsed.into_iter().map(|item| item.session).collect())
}

pub fn scan_changed(
    root: &Path,
    pricing: &Pricing,
    changed_paths: &[PathBuf],
    previous: &[crate::agents::SessionRecord],
) -> anyhow::Result<super::ScanDelta> {
    scan_changed_with_baseline(root, pricing, changed_paths, previous, None)
}

pub(crate) type BaselineIndex =
    HashMap<SessionReference, (Option<SessionReference>, Option<PathBuf>)>;

pub(crate) fn scan_changed_with_baseline(
    root: &Path,
    pricing: &Pricing,
    changed_paths: &[PathBuf],
    previous: &[crate::agents::SessionRecord],
    baseline: Option<&BaselineIndex>,
) -> anyhow::Result<super::ScanDelta> {
    let sessions = root.join("sessions");
    let base = if sessions.is_dir() {
        sessions.as_path()
    } else {
        root
    };
    let mut sources = BTreeSet::new();
    for path in changed_paths {
        for session in previous {
            if path.starts_with(session.source.parent().unwrap_or(&session.source))
                || session.source.starts_with(path)
            {
                sources.insert(session.source.clone());
            }
        }
        let walk_target = if base.starts_with(path) {
            base.exists().then_some(base)
        } else if path.is_dir() {
            Some(path.as_path())
        } else {
            None
        };
        if let Some(dir) = walk_target {
            for entry in walkdir::WalkDir::new(dir) {
                let entry = entry?;
                if entry.file_type().is_file() && entry.file_name() == "summary.json" {
                    sources.insert(entry.into_path());
                }
            }
        } else if let Some(parent) = path.parent() {
            let source = parent.join("summary.json");
            if source.try_exists()? || path.file_name().is_some_and(|name| name == "summary.json") {
                sources.insert(source);
            }
        }
    }
    let previous_by_id: HashMap<&str, &crate::agents::SessionRecord> = previous
        .iter()
        .map(|session| (session.head.reference.session_id.as_str(), session))
        .collect();
    let mut parsed = Vec::new();
    let mut removed = Vec::new();
    let mut parsed_ids = HashSet::new();
    let mut parsed_sources = HashSet::new();
    let mut child_to_parent = BTreeMap::new();
    for source in sources {
        let old: Vec<_> = previous
            .iter()
            .filter(|session| session.source == source)
            .collect();
        let item = match parse_source(&source, pricing, |_| !old.is_empty()) {
            Ok(Some(item)) => Some(item),
            Ok(None) => {
                if !old.is_empty() && source.try_exists()? {
                    return Err(InvalidSession("incomplete Grok session").into());
                }
                None
            }
            Err(error) if error.is::<InvalidSession>() && old.is_empty() => None,
            Err(error) => return Err(error),
        };
        for old in old {
            if item
                .as_ref()
                .is_none_or(|item| item.session.head.reference != old.head.reference)
            {
                removed.push(old.head.reference.clone());
            }
        }
        if let Some(item) = item {
            for (child_id, parent_id) in &item.spawned_children {
                child_to_parent
                    .entry(child_id.clone())
                    .or_insert_with(|| parent_id.clone());
            }
            parsed_ids.insert(item.session.head.reference.session_id.clone());
            parsed_sources.insert(source);
            parsed.push(item);
        }
    }
    let removed_ids: HashSet<&str> = removed
        .iter()
        .map(|reference| reference.session_id.as_str())
        .collect();
    let existing_child = |child_id: &str| -> Option<(Option<&str>, &Path)> {
        if let Some(prev_child) = previous_by_id.get(child_id) {
            return Some((
                prev_child
                    .head
                    .parent_reference
                    .as_ref()
                    .map(|r| r.session_id.as_str()),
                prev_child.source.as_path(),
            ));
        }
        let reference = grok_reference(child_id.to_owned());
        baseline
            .and_then(|map| map.get(&reference))
            .and_then(|(parent, source)| {
                Some((
                    parent.as_ref().map(|r| r.session_id.as_str()),
                    source.as_deref()?,
                ))
            })
    };
    let mut pending_sources = Vec::new();
    for (child_id, parent_id) in &child_to_parent {
        if !parsed_ids.contains(child_id)
            && let Some((prev_parent, prev_source)) = existing_child(child_id)
            && prev_parent != Some(parent_id.as_str())
        {
            pending_sources.push(prev_source.to_path_buf());
        }
    }
    for prev_child in previous {
        if let Some(prev_parent) = &prev_child.head.parent_reference
            && (parsed_ids.contains(&prev_parent.session_id)
                || removed_ids.contains(prev_parent.session_id.as_str()))
            && !parsed_ids.contains(&prev_child.head.reference.session_id)
            && !removed_ids.contains(prev_child.head.reference.session_id.as_str())
            && child_to_parent.get(&prev_child.head.reference.session_id)
                != Some(&prev_parent.session_id)
        {
            pending_sources.push(prev_child.source.clone());
        }
    }
    while let Some(extra_source) = pending_sources.pop() {
        if !parsed_sources.insert(extra_source.clone()) {
            continue;
        }
        match parse_source(&extra_source, pricing, |_| true) {
            Ok(Some(item)) => {
                for (child_id, parent_id) in &item.spawned_children {
                    child_to_parent
                        .entry(child_id.clone())
                        .or_insert_with(|| parent_id.clone());
                    if !parsed_ids.contains(child_id)
                        && let Some((prev_parent, prev_source)) = existing_child(child_id)
                        && prev_parent != Some(parent_id.as_str())
                    {
                        pending_sources.push(prev_source.to_path_buf());
                    }
                }
                parsed_ids.insert(item.session.head.reference.session_id.clone());
                parsed.push(item);
            }
            Ok(None) => {
                if extra_source.try_exists()? {
                    return Err(InvalidSession("incomplete Grok session").into());
                }
            }
            Err(error) => return Err(error),
        }
    }
    apply_spawned_links(&mut parsed, &child_to_parent);
    for item in &mut parsed {
        if item.session.head.parent_reference.is_none()
            && let Some(prev) = previous_by_id.get(item.session.head.reference.session_id.as_str())
            && let Some(prev_parent) = &prev.head.parent_reference
            && !parsed_ids.contains(&prev_parent.session_id)
            && !removed_ids.contains(prev_parent.session_id.as_str())
        {
            set_parent_reference(&mut item.session, prev_parent.session_id.clone());
        }
    }
    let unresolved: HashSet<String> = parsed
        .iter()
        .filter(|item| item.is_subagent && item.session.head.parent_reference.is_none())
        .map(|item| item.session.head.reference.session_id.clone())
        .collect();
    if !unresolved.is_empty() {
        let preferred_dirs: BTreeSet<PathBuf> = parsed
            .iter()
            .filter(|item| item.is_subagent && item.session.head.parent_reference.is_none())
            .filter_map(|item| item.session.source.parent().and_then(Path::parent))
            .filter(|dir| dir.starts_with(base))
            .map(Path::to_path_buf)
            .collect();
        let found = find_spawn_parents(base, &preferred_dirs, &unresolved, &parsed_sources);
        apply_spawned_links(&mut parsed, &found);
    }
    Ok(super::ScanDelta {
        upserts: parsed.into_iter().map(|item| item.session).collect(),
        removed,
        complete: false,
    })
}

fn parse_source(
    path: &Path,
    pricing: &Pricing,
    reject_invalid: impl Fn(&str) -> bool,
) -> anyhow::Result<Option<ParsedGrokSession>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let summary: Value =
        serde_json::from_str(&String::from_utf8_lossy(&bytes)).map_err(|error| {
            anyhow::Error::new(error).context(InvalidSession("malformed Grok summary.json"))
        })?;
    let Some(id) = string(&summary["info"]["id"]) else {
        return Err(InvalidSession("missing Grok session id").into());
    };
    let Some(directory) = string(&summary["info"]["cwd"]) else {
        return Err(InvalidSession("missing Grok session cwd").into());
    };
    let mtime = crate::time::file_mtime_ms(path)?;
    let created = iso(&summary["created_at"]).unwrap_or(mtime);
    let updated = iso(&summary["last_active_at"])
        .or_else(|| iso(&summary["updated_at"]))
        .unwrap_or(created);
    let updates = path.with_file_name("updates.jsonl");
    let records = super::jsonl::records(&updates, || reject_invalid(&id))?
        .filter(|record| record.as_ref().map_or(true, Value::is_object))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let surviving = canonical(&records, created);
    let message_count = head_message_count(&records, &surviving, created);
    if message_count == 0 {
        return Ok(None);
    }
    let Transcript {
        messages,
        spawned_children,
    } = parse_transcript(
        &records,
        &surviving,
        &id,
        created,
        string(&summary["current_model_id"]),
        pricing,
    );
    let mut stats = SessionStats {
        message_count,
        total_tokens: Some(0.0),
        ..Default::default()
    };
    let mut models = BTreeMap::new();
    let mut unknown = false;
    let mut estimated = false;
    let mut cache_read = 0.0;
    let mut cache_create = 0.0;
    for &index in &surviving {
        let Some(e) = unpack(&records[index], created) else {
            continue;
        };
        if e.method != XAI || e.update["sessionUpdate"] != "turn_completed" {
            continue;
        }
        let Some(u) = usage(e.update, pricing) else {
            continue;
        };
        stats.total_input_tokens = add(stats.total_input_tokens, u.tokens.input.unwrap_or(0.0));
        stats.total_output_tokens = add(stats.total_output_tokens, u.tokens.output.unwrap_or(0.0));
        stats.total_tokens = Some(add(stats.total_tokens.unwrap_or(0.0), u.total));
        cache_read = add(cache_read, u.tokens.cache_read.unwrap_or(0.0));
        cache_create = add(cache_create, u.tokens.cache_create.unwrap_or(0.0));
        stats.total_cost += u.cost.unwrap_or(0.0);
        unknown |= u.cost.is_none() && u.total > 0.0;
        estimated |= u.cost_source == Some(CostSource::Estimated);
        stats.cost_inputs.extend(u.cost_inputs);
        for (m, n) in u.models {
            let total = models.entry(m).or_insert(0.0);
            *total = add(*total, n)
        }
    }
    stats.total_cache_read_tokens = positive(cache_read);
    stats.total_cache_create_tokens = positive(cache_create);
    stats.cost_source =
        ((stats.total_cost > 0.0 || estimated) && !unknown).then_some(if estimated {
            CostSource::Estimated
        } else {
            CostSource::Recorded
        });
    let first = messages
        .iter()
        .filter(|m| m.role == Role::User)
        .flat_map(|m| &m.parts)
        .find_map(|p| match p {
            MessagePart::Text { text, .. } => title(text),
            _ => None,
        });
    let title = string(&summary["generated_title"])
        .and_then(|s| super::message_text::strip_t3_title(&s))
        .and_then(|s| title(&s))
        .or_else(|| {
            string(&summary["session_summary"])
                .and_then(|s| super::message_text::strip_t3_title(&s))
                .and_then(|s| title(&s))
        })
        .or(first)
        .or_else(|| {
            Path::new(&directory)
                .file_name()
                .and_then(|s| s.to_str())
                .and_then(title)
        })
        .unwrap_or("Untitled Session".into());
    let recorded_git_remotes = summary["git_remotes"]
        .as_array()
        .map(|remotes| {
            remotes
                .iter()
                .filter_map(|value| value.as_str())
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let (project_identity, signature) = path_identity(&directory);
    let is_subagent = string(&summary["session_kind"]).as_deref() == Some("subagent");
    let parent = string(&summary["parent_session_id"])
        .filter(|p| p != &id)
        .map(grok_reference);
    let head = SessionHead {
        version: None,
        summary_files: None,
        reference: grok_reference(id),
        title,
        directory,
        display_title: None,
        parent_reference: parent,
        project_identity,
        recorded_git_remotes,
        project_identity_resolver_revision: Some("project-identity-v2".into()),
        project_identity_input_signature: Some(signature),
        time_created: created,
        time_updated: updated,
        stats,
        model_usage: (!models.is_empty()).then_some(models),
        smart_tags: Vec::new(),
        smart_tags_source_updated_at: Some(updated),
        smart_tags_classifier_revision: Some("smart-tags-v1".into()),
    };
    let file_activity = super::file_activity::summarize(&head, &messages);
    let mut detail_head = head.clone();
    detail_head.stats.message_count = messages.len();
    Ok(Some(ParsedGrokSession {
        session: ParsedSession {
            head,
            source: path.into(),
            detail: SessionDetail {
                head: detail_head,
                messages,
                detail_freshness: crate::model::DetailFreshness::Fresh,
                message_cursor: None,
                message_update: None,
                file_activity,
            },
        },
        spawned_children,
        is_subagent,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changed_sources_do_not_parse_unrelated_logs() {
        let root = tempfile::tempdir().unwrap();
        let selected = root.path().join("selected");
        let unrelated = root.path().join("unrelated");
        for directory in [&selected, &unrelated] {
            fs::create_dir_all(directory).unwrap();
            fs::write(directory.join("summary.json"),json!({"info":{"id":directory.file_name().unwrap().to_str().unwrap(),"cwd":"/tmp/project"},"created_at":"2026-09-01T00:00:00Z"}).to_string()).unwrap();
        }
        fs::write(
            selected.join("updates.jsonl"),
            update(
                1,
                "p",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"First"}}),
            )
            .to_string(),
        )
        .unwrap();
        fs::create_dir(unrelated.join("updates.jsonl")).unwrap();
        let pricing = Pricing::bundled();
        let source = selected.join("summary.json");
        let first = scan_paths(root.path(), &pricing, &[source.clone(), source.clone()]).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].head.title, "First");
        fs::write(
            selected.join("updates.jsonl"),
            update(
                2,
                "p",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Changed"}}),
            )
            .to_string(),
        )
        .unwrap();
        let changed = scan_paths(root.path(), &pricing, std::slice::from_ref(&source)).unwrap();
        assert_eq!(changed[0].head.title, "Changed");
        fs::remove_file(source.clone()).unwrap();
        assert!(
            scan_paths(root.path(), &pricing, &[source])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn estimates_turns_without_recorded_ticks() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("sessions/project/s");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("summary.json"),
            json!({"info":{"id":"s","cwd":"/tmp/project"},"created_at":"2026-09-01T00:00:00Z"})
                .to_string(),
        )
        .unwrap();
        let usage = json!({"inputTokens":1000,"outputTokens":50,"cachedReadTokens":400,"reasoningTokens":20,"totalTokens":1050});
        let mut turn = usage.clone();
        turn["modelUsage"] = json!({"grok-test": usage});
        let records = [
            update(
                1,
                "p",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Hi"}}),
            ),
            update(
                2,
                "p",
                "agent_message_chunk",
                json!({"content":{"type":"text","text":"Hello"}}),
            ),
            update(3, "p", "turn_completed", json!({"usage": turn})),
        ];
        fs::write(
            dir.join("updates.jsonl"),
            records.map(|r| r.to_string()).join("\n"),
        )
        .unwrap();
        let home = tempfile::tempdir().unwrap();
        let controller = crate::pricing::PricingController::load(home.path());
        controller
            .stage_remote(&json!({"xai":{"models":{"grok-test":{"cost":{"input":2,"output":6,"cache_read":0.5}}}}}))
            .unwrap();
        controller.publish_pending().unwrap();
        let pricing = controller.snapshot().unwrap().pricing;
        let expected = pricing
            .estimate(
                Some("grok-test"),
                &MessageTokens {
                    input: Some(1000.0),
                    output: Some(50.0),
                    cache_read: Some(400.0),
                    ..Default::default()
                },
                0.0,
            )
            .unwrap();
        let session = &scan(root.path(), &pricing).unwrap()[0];
        let answer = &session.detail.messages[1];
        assert_eq!(
            (answer.cost, answer.cost_source.clone()),
            (Some(expected), Some(CostSource::Estimated))
        );
        assert_eq!(
            (
                session.head.stats.total_cost,
                session.head.stats.cost_source.clone()
            ),
            (expected, Some(CostSource::Estimated))
        );
        crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
    }

    fn update(time: i64, prompt: &str, kind: &str, fields: Value) -> Value {
        let mut u = fields;
        u["sessionUpdate"] = kind.into();
        json!({"method":if matches!(kind,"rewind_marker"|"turn_completed"|"subagent_spawned"){XAI}else{"session/update"},"params":{"update":u,"_meta":{"agentTimestampMs":time,"promptId":prompt,"eventId":format!("event-{time}")}}})
    }
    #[test]
    fn rewinds_remove_discarded_messages() {
        let records = vec![
            update(
                1,
                "p0",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Keep"},"_meta":{"promptIndex":0}}),
            ),
            update(
                2,
                "p0",
                "agent_message_chunk",
                json!({"content":{"type":"text","text":"Answer"}}),
            ),
            update(
                3,
                "p1",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Discard"},"_meta":{"promptIndex":1}}),
            ),
            update(
                4,
                "p1",
                "agent_message_chunk",
                json!({"content":{"type":"text","text":"Discard answer"}}),
            ),
            update(5, "p1", "rewind_marker", json!({"target_prompt_index":1})),
            update(
                6,
                "p2",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Replace"},"_meta":{"promptIndex":1}}),
            ),
        ];
        let messages = transcript(&records, "s", 0.0, None, &Pricing::bundled());
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[2].id, "event-6");
        assert!(matches!(&messages[2].parts[0],MessagePart::Text{text,..} if text=="Replace"));
    }
    #[test]
    fn groups_streams_resolves_tools_and_replaces_plan() {
        let records = vec![
            update(
                1,
                "p",
                "agent_thought_chunk",
                json!({"content":{"type":"text","text":"Think"}}),
            ),
            update(
                2,
                "p",
                "agent_thought_chunk",
                json!({"content":{"type":"text","text":"ing"}}),
            ),
            update(
                3,
                "p",
                "tool_call",
                json!({"toolCallId":"c","title":"read_file","rawInput":{"path":"README.md"}}),
            ),
            update(
                4,
                "p",
                "tool_call_update",
                json!({"toolCallId":"c","status":"failed","content":[{"type":"content","content":{"type":"text","text":"failed"}}]}),
            ),
            update(
                4,
                "p",
                "tool_call_update",
                json!({"toolCallId":"c","status":"in_progress"}),
            ),
            update(
                5,
                "p",
                "plan",
                json!({"entries":[{"content":"Read","status":"pending"}]}),
            ),
            update(
                6,
                "p",
                "plan",
                json!({"entries":[{"content":"Read","status":"completed"}]}),
            ),
            update(
                7,
                "p",
                "turn_completed",
                json!({"usage":{"inputTokens":10,"outputTokens":2,"costUsdTicks":10000000}}),
            ),
        ];
        let messages = transcript(&records, "s", 0.0, Some("grok".into()), &Pricing::bundled());
        assert_eq!(messages.len(), 1);
        let m = &messages[0];
        assert_eq!(m.parts.len(), 3);
        assert_eq!(m.cost, Some(0.001));
        assert!(matches!(&m.parts[0],MessagePart::Reasoning{text,..} if text=="Thinking"));
        assert!(
            matches!(&m.parts[1],MessagePart::Tool{state,..} if state.status==crate::model::ToolPartStatus::Error&&state.error==Some(json!("failed")))
        );
        assert!(
            matches!(&m.parts[2],MessagePart::Plan{approval_status,..} if *approval_status==crate::model::PlanApprovalStatus::Pending)
        );
    }

    #[test]
    fn extracts_git_remotes_from_summary_json() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("sessions/g1");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("summary.json"),
            json!({
                "info": {"id": "g1", "cwd": "/deleted/worktree"},
                "git_remotes": [
                    "git@github.com:xingkaixin/codesesh.git",
                    "https://github.com/other/repo.git"
                ],
                "created_at": "2026-09-01T00:00:00Z"
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            dir.join("updates.jsonl"),
            update(
                1,
                "p",
                "user_message_chunk",
                json!({"content": {"type": "text", "text": "Check remote"}}),
            )
            .to_string(),
        )
        .unwrap();
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(
            sessions[0].head.recorded_git_remotes,
            vec![
                "git@github.com:xingkaixin/codesesh.git",
                "https://github.com/other/repo.git"
            ]
        );
    }

    #[test]
    fn corrupt_or_in_flight_cached_session_errors_instead_of_removing() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("sessions/g1");
        fs::create_dir_all(&dir).unwrap();
        let summary_path = dir.join("summary.json");
        let updates_path = dir.join("updates.jsonl");
        let summary =
            json!({"info":{"id":"g1","cwd":"/tmp/project"},"created_at":"2026-09-01T00:00:00Z"})
                .to_string();
        let updates = update(
            1,
            "p",
            "user_message_chunk",
            json!({"content":{"type":"text","text":"Keep cached"}}),
        )
        .to_string();
        fs::write(&summary_path, &summary).unwrap();
        fs::write(&updates_path, &updates).unwrap();

        let pricing = Pricing::bundled();
        let previous: Vec<_> = scan(root.path(), &pricing)
            .unwrap()
            .iter()
            .map(crate::agents::SessionRecord::from)
            .collect();
        assert_eq!(previous.len(), 1);

        fs::write(&summary_path, "{\"info\":").unwrap();
        assert!(
            scan_changed(
                root.path(),
                &pricing,
                std::slice::from_ref(&summary_path),
                &previous
            )
            .is_err()
        );

        fs::write(&summary_path, &summary).unwrap();
        fs::write(&updates_path, format!("{updates}\n{{broken\n")).unwrap();
        assert!(
            scan_changed(
                root.path(),
                &pricing,
                std::slice::from_ref(&updates_path),
                &previous
            )
            .is_err()
        );

        fs::remove_file(&summary_path).unwrap();
        let deleted = scan_changed(root.path(), &pricing, &[summary_path], &previous).unwrap();
        assert!(deleted.upserts.is_empty());
        assert_eq!(deleted.removed, vec![previous[0].head.reference.clone()]);
    }

    #[test]
    fn links_parallel_subagents_in_full_and_incremental_scans() {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join("sessions/project-a");
        let write_session = |id: &str, extra_summary: Value, lines: &[Value]| {
            let dir = project.join(id);
            fs::create_dir_all(&dir).unwrap();
            let mut summary = json!({
                "info": {"id": id, "cwd": "/tmp/project"},
                "created_at": "2026-11-28T10:41:22.953809Z"
            });
            if let Some(obj) = extra_summary.as_object() {
                for (k, v) in obj {
                    summary[k] = v.clone();
                }
            }
            fs::write(dir.join("summary.json"), summary.to_string()).unwrap();
            fs::write(
                dir.join("updates.jsonl"),
                lines
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
            .unwrap();
            dir.join("summary.json")
        };

        let parent_lines = vec![
            update(
                1,
                "p1",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Research repo"}}),
            ),
            update(
                2,
                "p1",
                "agent_message_chunk",
                json!({"content":{"type":"text","text":"Spawning helpers"}}),
            ),
            update(
                3,
                "p1",
                "subagent_spawned",
                json!({"parent_session_id":"parent","child_session_id":"child-1","subagent_type":"general-purpose"}),
            ),
            update(
                4,
                "p1",
                "subagent_spawned",
                json!({"parent_session_id":"parent","child_session_id":"child-2","subagent_type":"general-purpose"}),
            ),
            update(
                5,
                "p2",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Follow up"}}),
            ),
            update(
                6,
                "p2",
                "agent_message_chunk",
                json!({"content":{"type":"text","text":"Single helper"}}),
            ),
            update(
                7,
                "p2",
                "subagent_spawned",
                json!({"parent_session_id":"parent","child_session_id":"child-solo","subagent_type":"general-purpose"}),
            ),
        ];
        let parent_summary = write_session("parent", json!({}), &parent_lines);
        let child_1_summary = write_session(
            "child-1",
            json!({"session_kind": "subagent"}),
            &[update(
                10,
                "c1",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Task 1"}}),
            )],
        );
        let child_2_summary = write_session(
            "child-2",
            json!({"session_kind": "subagent"}),
            &[update(
                11,
                "c2",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Task 2"}}),
            )],
        );
        write_session(
            "child-solo",
            json!({"session_kind": "subagent"}),
            &[update(
                12,
                "cs",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Solo task"}}),
            )],
        );

        let pricing = Pricing::bundled();
        let all = scan(root.path(), &pricing).unwrap();
        assert_eq!(all.len(), 4);
        let by_id: HashMap<&str, &ParsedSession> = all
            .iter()
            .map(|s| (s.head.reference.session_id.as_str(), s))
            .collect();
        let parent = by_id["parent"];
        assert!(parent.head.parent_reference.is_none());
        // Parallel spawn turn leaves message.subagent_id unset; single spawn turn links directly.
        assert_eq!(parent.detail.messages[1].subagent_id, None);
        assert_eq!(
            parent.detail.messages[3].subagent_id.as_deref(),
            Some("child-solo")
        );
        for cid in ["child-1", "child-2", "child-solo"] {
            assert_eq!(
                by_id[cid]
                    .head
                    .parent_reference
                    .as_ref()
                    .map(|r| r.session_id.as_str()),
                Some("parent")
            );
            assert_eq!(
                by_id[cid]
                    .detail
                    .head
                    .parent_reference
                    .as_ref()
                    .map(|r| r.session_id.as_str()),
                Some("parent")
            );
        }

        // Incremental Case 1: parent already in `previous`, child appears alone in `scan_changed`.
        let prev_parent = vec![crate::agents::SessionRecord::from(parent)];
        let child_only = scan_changed(
            root.path(),
            &pricing,
            &[child_1_summary.clone(), child_2_summary.clone()],
            &prev_parent,
        )
        .unwrap();
        assert_eq!(child_only.upserts.len(), 2);
        for child in &child_only.upserts {
            assert_eq!(
                child
                    .head
                    .parent_reference
                    .as_ref()
                    .map(|r| r.session_id.as_str()),
                Some("parent")
            );
            assert_eq!(
                child
                    .detail
                    .head
                    .parent_reference
                    .as_ref()
                    .map(|r| r.session_id.as_str()),
                Some("parent")
            );
        }

        // Incremental Case 2: child already in `previous` without parent, then parent spawns it.
        let child_3_summary = write_session(
            "child-3",
            json!({"session_kind": "subagent"}),
            &[update(
                13,
                "c3",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Late linked task"}}),
            )],
        );
        let initial_child_3 = scan_changed(
            root.path(),
            &pricing,
            std::slice::from_ref(&child_3_summary),
            &prev_parent,
        )
        .unwrap();
        assert_eq!(initial_child_3.upserts.len(), 1);
        assert!(initial_child_3.upserts[0].head.parent_reference.is_none());

        let mut previous: Vec<_> = all
            .iter()
            .map(crate::agents::SessionRecord::from)
            .chain(
                initial_child_3
                    .upserts
                    .iter()
                    .map(crate::agents::SessionRecord::from),
            )
            .collect();
        let mut updated_parent_lines = parent_lines;
        updated_parent_lines.push(update(
            14,
            "p2",
            "subagent_spawned",
            json!({"parent_session_id":"parent","child_session_id":"child-3","subagent_type":"general-purpose"}),
        ));
        write_session("parent", json!({}), &updated_parent_lines);
        let parent_update = scan_changed(
            root.path(),
            &pricing,
            &[parent_summary.with_file_name("updates.jsonl")],
            &previous,
        )
        .unwrap();
        let child_3 = parent_update
            .upserts
            .iter()
            .find(|s| s.head.reference.session_id == "child-3")
            .expect("child-3 should be re-upserted with parent_reference");
        assert_eq!(
            child_3
                .head
                .parent_reference
                .as_ref()
                .map(|r| r.session_id.as_str()),
            Some("parent")
        );

        // Incremental Case 3: linked child updates its own log and keeps `parent_reference`.
        previous.retain(|s| s.head.reference.session_id != "child-3");
        previous.push(crate::agents::SessionRecord::from(child_3));
        fs::write(
            child_3_summary.with_file_name("updates.jsonl"),
            [
                update(
                    13,
                    "c3",
                    "user_message_chunk",
                    json!({"content":{"type":"text","text":"Late linked task"}}),
                ),
                update(
                    15,
                    "c3",
                    "agent_message_chunk",
                    json!({"content":{"type":"text","text":"Done"}}),
                ),
            ]
            .map(|r| r.to_string())
            .join("\n"),
        )
        .unwrap();
        let child_append = scan_changed(
            root.path(),
            &pricing,
            &[child_3_summary.with_file_name("updates.jsonl")],
            &previous,
        )
        .unwrap();
        assert_eq!(child_append.upserts.len(), 1);
        assert_eq!(
            child_append.upserts[0]
                .head
                .parent_reference
                .as_ref()
                .map(|r| r.session_id.as_str()),
            Some("parent")
        );
    }

    #[test]
    fn normalizes_backend_search_tools_and_updates_title() {
        let records = vec![
            update(
                1,
                "p",
                "tool_call",
                json!({
                    "toolCallId": "x1",
                    "title": "X search:",
                    "kind": "search",
                    "status": "in_progress",
                    "rawInput": {"variant": "XSearch", "backend": true},
                    "_meta": {"backend": true}
                }),
            ),
            update(
                2,
                "p",
                "tool_call_update",
                json!({
                    "toolCallId": "x1",
                    "title": "X search:",
                    "status": "completed",
                    "rawOutput": {"name": "x_keyword_search", "input": "{\"query\":\"codesesh\"}"}
                }),
            ),
            update(
                3,
                "p",
                "tool_call",
                json!({
                    "toolCallId": "w1",
                    "title": "Web search:",
                    "kind": "search",
                    "status": "in_progress",
                    "rawInput": {"variant": "WebSearch", "backend": true},
                    "_meta": {"backend": true}
                }),
            ),
            update(
                4,
                "p",
                "tool_call_update",
                json!({
                    "toolCallId": "w1",
                    "title": "Web search: rust async",
                    "status": "completed",
                    "rawOutput": {"action": {"type": "search", "query": "rust async"}}
                }),
            ),
            update(
                5,
                "p",
                "tool_call",
                json!({
                    "toolCallId": "c1",
                    "title": "Code search:",
                    "status": "in_progress",
                    "rawInput": {"backend": true}
                }),
            ),
            update(
                6,
                "p",
                "tool_call",
                json!({
                    "toolCallId": "r1",
                    "title": "read_file",
                    "rawInput": {"target_file": "/repo/README.md"},
                    "_meta": {"x.ai/tool": {"name": "read_file", "kind": "read"}}
                }),
            ),
            update(
                7,
                "p",
                "tool_call_update",
                json!({
                    "toolCallId": "r1",
                    "title": "Read `/repo/README.md`",
                    "status": "completed"
                }),
            ),
        ];

        let messages = transcript(&records, "s", 0.0, None, &Pricing::bundled());
        assert_eq!(messages.len(), 1);
        let tools: Vec<(&str, Option<&str>)> = messages[0]
            .parts
            .iter()
            .map(|part| match part {
                MessagePart::Tool { tool, title, .. } => (tool.as_str(), title.as_deref()),
                _ => panic!("expected tool part"),
            })
            .collect();
        assert_eq!(
            tools,
            vec![
                ("x_search", Some("x search")),
                ("web_search", Some("Web search: rust async")),
                ("code_search", Some("code_search")),
                ("read_file", Some("read")),
            ]
        );
    }

    #[test]
    fn rewinds_exclude_discarded_turns_from_head_stats() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("sessions/project/rewound");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("summary.json"),
            json!({
                "info": {"id": "rewound", "cwd": "/tmp/project"},
                "created_at": "2026-09-01T00:00:00Z"
            })
            .to_string(),
        )
        .unwrap();
        let records = [
            update(
                1,
                "p0",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Keep"},"_meta":{"promptIndex":0}}),
            ),
            update(
                2,
                "p0",
                "agent_message_chunk",
                json!({"content":{"type":"text","text":"Answer 0"}}),
            ),
            update(
                3,
                "p0",
                "turn_completed",
                json!({"usage":{"inputTokens":100,"outputTokens":20,"totalTokens":120,"costUsdTicks":10000000,"modelUsage":{"grok-keep":{"totalTokens":120}}}}),
            ),
            update(
                4,
                "p1",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Discard"},"_meta":{"promptIndex":1}}),
            ),
            update(
                5,
                "p1",
                "agent_message_chunk",
                json!({"content":{"type":"text","text":"Discard answer"}}),
            ),
            update(
                6,
                "p1",
                "turn_completed",
                json!({"usage":{"inputTokens":5000,"outputTokens":500,"totalTokens":5500,"costUsdTicks":5000000000_i64,"modelUsage":{"grok-discarded":{"totalTokens":5500}}}}),
            ),
            update(7, "p1", "rewind_marker", json!({"target_prompt_index":1})),
            update(
                8,
                "p2",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"Replace"},"_meta":{"promptIndex":1}}),
            ),
            update(
                9,
                "p2",
                "agent_message_chunk",
                json!({"content":{"type":"text","text":"Answer 2"}}),
            ),
            update(
                10,
                "p2",
                "turn_completed",
                json!({"usage":{"inputTokens":200,"outputTokens":30,"totalTokens":230,"costUsdTicks":20000000,"modelUsage":{"grok-keep":{"totalTokens":230}}}}),
            ),
        ];
        fs::write(
            dir.join("updates.jsonl"),
            records.map(|r| r.to_string()).join("\n"),
        )
        .unwrap();

        let session = &scan(root.path(), &Pricing::bundled()).unwrap()[0];
        assert_eq!(session.head.stats.total_input_tokens, 300.0);
        assert_eq!(session.head.stats.total_output_tokens, 50.0);
        assert_eq!(session.head.stats.total_tokens, Some(350.0));
        assert!((session.head.stats.total_cost - 0.003).abs() < 1e-12);
        assert_eq!(
            session.head.model_usage,
            Some(BTreeMap::from([("grok-keep".into(), 350.0)]))
        );
        let msg_cost: f64 = session.detail.messages.iter().filter_map(|m| m.cost).sum();
        assert!((msg_cost - session.head.stats.total_cost).abs() < 1e-12);
    }

    #[test]
    fn uses_timestamp_us_when_agent_timestamp_ms_is_absent() {
        let with_agent_ms = json!({
            "method": "session/update",
            "timestamp": 1795862669,
            "timestamp_us": 1795862669999999_i64,
            "params": {
                "update": {"sessionUpdate": "user_message_chunk"},
                "_meta": {"agentTimestampMs": 1795862669123_i64}
            }
        });
        assert_eq!(unpack(&with_agent_ms, 0.0).unwrap().time, 1795862669123.0);

        let with_us_only = json!({
            "method": "session/update",
            "timestamp": 1795862669,
            "timestamp_us": 1795862669416517_i64,
            "params": {
                "update": {"sessionUpdate": "user_message_chunk"}
            }
        });
        assert_eq!(unpack(&with_us_only, 0.0).unwrap().time, 1795862669416.0);

        let with_sec_only = json!({
            "method": "session/update",
            "timestamp": 1795862669,
            "params": {
                "update": {"sessionUpdate": "user_message_chunk"}
            }
        });
        assert_eq!(unpack(&with_sec_only, 0.0).unwrap().time, 1795862669000.0);
    }

    #[test]
    fn strips_t3_wrappers_from_user_prompts_and_leaked_summary_title() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("sessions/g-t3");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("summary.json"),
            json!({
                "info": {"id": "g-t3", "cwd": "/tmp/project"},
                "generated_title": "<t3_code_instructions> ## T3 Code interaction mode: Default",
                "session_summary": "<t3_code_instructions> ## T3 Code interaction mode: Default",
                "created_at": "2026-09-01T00:00:00Z"
            })
            .to_string(),
        )
        .unwrap();
        let assistant_reply =
            "Keep <t3_code_instructions>example</t3_code_instructions> in replies";
        let records = [
            update(
                1,
                "p",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"<t3_code_instructions>\nMode\n</t3_code_instructions>\n\n<user_request>\nCheck release status\n</user_request>"},"_meta":{"promptIndex":0}}),
            ),
            update(
                2,
                "p",
                "user_message_chunk",
                json!({"content":{"type":"text","text":"<runtime_info>Running in T3 Code</runtime_info>"},"_meta":{"promptIndex":0}}),
            ),
            update(
                3,
                "p",
                "agent_message_chunk",
                json!({"content":{"type":"text","text":assistant_reply}}),
            ),
        ];
        fs::write(
            dir.join("updates.jsonl"),
            records.map(|r| r.to_string()).join("\n"),
        )
        .unwrap();
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].head.title, "Check release status");
        assert!(matches!(
            &sessions[0].detail.messages[0].parts[0],
            MessagePart::Text { text, .. } if text == "Check release status"
        ));
        assert!(matches!(
            &sessions[0].detail.messages[1].parts[0],
            MessagePart::Text { text, .. } if text == assistant_reply
        ));
    }
}
