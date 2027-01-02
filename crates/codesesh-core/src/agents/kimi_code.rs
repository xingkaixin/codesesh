use super::jsonl::CachedSources;
use super::jsonl::records;
use super::{ParsedSession, claudecode::common::InvalidSession, kimi::helpers::*};
use crate::{model::*, pricing::Pricing};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
};

#[cfg(test)]
pub fn scan(root: &Path, pricing: &Pricing) -> anyhow::Result<Vec<ParsedSession>> {
    scan_cached(root, pricing, &CachedSources::default())
}

pub(super) fn scan_cached(
    root: &Path,
    pricing: &Pricing,
    cached_sources: &CachedSources<'_>,
) -> anyhow::Result<Vec<ParsedSession>> {
    let sessions = if root.join("sessions").is_dir() {
        root.join("sessions")
    } else {
        root.to_owned()
    };
    scan_directories(&sessions, directories(&sessions)?, pricing, cached_sources)
}

pub fn scan_changed(
    root: &Path,
    pricing: &Pricing,
    changed_paths: &[PathBuf],
    previous: &[crate::agents::SessionRecord],
) -> anyhow::Result<super::ScanDelta> {
    let sessions = if root.join("sessions").is_dir() {
        root.join("sessions")
    } else {
        root.to_owned()
    };
    let cached_sources = CachedSources {
        paths: previous
            .iter()
            .map(|record| record.source.as_path())
            .collect(),
        damaged: None,
    };
    match affected_session_dirs(&sessions, changed_paths)? {
        Some(dirs) => {
            let upserts = scan_directories(&sessions, dirs.clone(), pricing, &cached_sources)?;
            let retained: HashSet<_> = upserts.iter().map(|s| &s.head.reference).collect();
            let removed = previous
                .iter()
                .filter(|session| {
                    dirs.iter().any(|dir| session.source.starts_with(dir))
                        && !retained.contains(&session.head.reference)
                })
                .map(|session| session.head.reference.clone())
                .collect();
            Ok(super::ScanDelta {
                upserts,
                removed,
                complete: false,
            })
        }
        None => {
            let upserts =
                scan_directories(&sessions, directories(&sessions)?, pricing, &cached_sources)?;
            let retained: HashSet<_> = upserts.iter().map(|s| &s.head.reference).collect();
            let removed = previous
                .iter()
                .filter(|session| !retained.contains(&session.head.reference))
                .map(|session| session.head.reference.clone())
                .collect();
            Ok(super::ScanDelta {
                upserts,
                removed,
                complete: false,
            })
        }
    }
}

#[cfg(test)]
pub fn scan_paths(
    root: &Path,
    pricing: &Pricing,
    changed_paths: &[PathBuf],
) -> anyhow::Result<Vec<ParsedSession>> {
    let sessions = if root.join("sessions").is_dir() {
        root.join("sessions")
    } else {
        root.to_owned()
    };
    match affected_session_dirs(&sessions, changed_paths)? {
        Some(paths) => scan_directories(&sessions, paths, pricing, &CachedSources::default()),
        None => scan(root, pricing),
    }
}

pub(crate) fn is_agent_wire_path(session: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(session) else {
        return false;
    };
    let mut components = relative.components();
    matches!(
        (
            components.next(),
            components.next(),
            components.next(),
            components.next(),
        ),
        (
            Some(std::path::Component::Normal(agents)),
            Some(std::path::Component::Normal(_)),
            Some(std::path::Component::Normal(file)),
            None,
        ) if agents == "agents" && file == "wire.jsonl"
    )
}

pub(crate) fn agent_wires(session: &Path) -> std::io::Result<Vec<(String, PathBuf)>> {
    let entries = match std::fs::read_dir(session.join("agents")) {
        Ok(entries) => entries,
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(Vec::new());
        }
        Err(error) => return Err(error),
    };
    let mut wires = Vec::new();
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let wire = entry.path().join("wire.jsonl");
        if wire.try_exists()? {
            let agent_id = entry.file_name().to_string_lossy().into_owned();
            wires.push((agent_id, wire));
        }
    }
    wires.sort_by(|(a, _), (b, _)| (a != "main").cmp(&(b != "main")).then_with(|| a.cmp(b)));
    Ok(wires)
}

fn scan_directories(
    sessions: &Path,
    paths: Vec<PathBuf>,
    pricing: &Pricing,
    cached_sources: &CachedSources<'_>,
) -> anyhow::Result<Vec<ParsedSession>> {
    let mut workdirs = HashMap::new();
    for record in records(
        &sessions
            .parent()
            .unwrap_or(sessions)
            .join("session_index.jsonl"),
        || false,
    )? {
        let record = record?;
        if let (Some(path), Some(cwd)) = (record["sessionDir"].as_str(), record["workDir"].as_str())
        {
            let path = std::path::absolute(path)?;
            workdirs.insert(path, cwd.to_owned());
        }
    }
    let mut result = vec![];
    for path in paths {
        let cached = cached_sources.paths.contains(path.as_path());
        let id = path.file_name().unwrap().to_string_lossy().into_owned();
        let state_path = path.join("state.json");
        let state_exists = state_path.try_exists()?;
        let wires = agent_wires(&path)?;
        if !state_exists || wires.is_empty() {
            if cached && (state_exists || !wires.is_empty()) {
                return Err(InvalidSession("incomplete Kimi-Code session").into());
            }
            continue;
        }
        let content = std::fs::read(&state_path)?;
        let state = match serde_json::from_slice::<Value>(&content) {
            Ok(value) if value.is_object() => value,
            Ok(_) | Err(_) if !cached => continue,
            Ok(_) => return Err(InvalidSession("invalid Kimi-Code session state").into()),
            Err(error) => {
                return Err(anyhow::Error::new(error)
                    .context(InvalidSession("malformed Kimi-Code session state")));
            }
        };
        let session_created = timestamp(&state["createdAt"])
            .or_else(|| timestamp(&state["created_at"]))
            .unwrap_or(mtime(&state_path)?);
        let session_updated = timestamp(&state["updatedAt"])
            .or_else(|| timestamp(&state["updated_at"]))
            .unwrap_or(session_created);
        let directory = string(&state["workDir"])
            .or_else(|| string(&state["cwd"]))
            .or_else(|| string(&state["custom"]["cwd"]))
            .or_else(|| workdirs.get(&std::path::absolute(&path).ok()?).cloned())
            .unwrap_or_default();
        let mut emitted = false;
        for (agent_id, wire_path) in wires {
            if let Some(session) = parse_wire(
                &path,
                &id,
                &agent_id,
                &wire_path,
                &state,
                session_created,
                session_updated,
                &directory,
                pricing,
                cached,
                cached_sources,
            )? {
                emitted = true;
                result.push(session);
            }
        }
        if !emitted && cached {
            return Err(InvalidSession("incomplete Kimi-Code session").into());
        }
    }
    Ok(result)
}

#[allow(clippy::too_many_arguments)]
fn parse_wire(
    session_dir: &Path,
    dir_id: &str,
    agent_id: &str,
    wire_path: &Path,
    state: &Value,
    session_created: f64,
    session_updated: f64,
    directory: &str,
    pricing: &Pricing,
    cached: bool,
    cached_sources: &CachedSources<'_>,
) -> anyhow::Result<Option<ParsedSession>> {
    let is_main = agent_id == "main";
    let session_id = if is_main {
        dir_id.to_owned()
    } else {
        format!("{dir_id}:{agent_id}")
    };
    let mut builder = Builder::default();
    let mut ignored = HashSet::new();
    let mut model = None::<String>;
    let mut provider = None::<String>;
    let mut first = None;
    let mut stats = SessionStats::default();
    let mut model_usage = BTreeMap::new();
    let mut read = 0.;
    let mut create = 0.;
    let mut first_ts = None::<f64>;
    let mut last_ts = None::<f64>;
    for (seq, r) in records(wire_path, || {
        cached_sources.reject_invalid(&session_id, cached)
    })?
    .enumerate()
    {
        let r = r?;
        let ts = timestamp(&r["time"]).unwrap_or(0.);
        if let Some(t) = timestamp(&r["time"])
            .or_else(|| {
                (r["type"] == "metadata")
                    .then(|| timestamp(&r["created_at"]))
                    .flatten()
            })
            .filter(|t| *t > 0.)
        {
            first_ts = Some(first_ts.map_or(t, |cur| cur.min(t)));
            last_ts = Some(last_ts.map_or(t, |cur| cur.max(t)));
        }
        let msg_id = format!("wire-{}", seq + 1);
        match r["type"].as_str().unwrap_or("") {
            "llm.request" => {
                model = string(&r["model"]).or(model);
                provider = string(&r["provider"]).or(provider);
            }
            "config.update" => model = string(&r["modelAlias"]).or(model),
            "usage.record" => {
                if !r["usage"].is_object() {
                    continue;
                }
                let u = &r["usage"];
                let cache_read = number(&u["inputCacheRead"]);
                let cache_create = number(&u["inputCacheCreation"]);
                let input = number(&u["inputOther"]) + cache_read + cache_create;
                let output = number(&u["output"]);
                let m = string(&r["model"]).or_else(|| model.clone());
                let tokens = MessageTokens {
                    input: Some(input),
                    output: Some(output),
                    cache_read: Some(cache_read),
                    cache_create: Some(cache_create),
                    cache_create_1h: None,
                    reasoning: None,
                };
                let cost =
                    pricing.estimate_tracked(m.as_deref(), &tokens, 0., &mut stats.cost_inputs);
                stats.total_input_tokens += input;
                stats.total_output_tokens += output;
                stats.total_cost += cost.unwrap_or(0.);
                read += cache_read;
                create += cache_create;
                if let Some(m) = &m {
                    *model_usage.entry(m.clone()).or_insert(0.) += input + output;
                }
                builder.usage(
                    tokens,
                    m.as_deref(),
                    cost,
                    stats.cost_inputs.last().unwrap().clone(),
                );
            }
            "context.append_message" => {
                let m = &r["message"];
                let role = m["role"].as_str().unwrap_or("");
                let automated = role == "user" && m["origin"]["kind"].as_str() == Some("injection");
                if role == "user" && !automated && first.is_none() {
                    first = title(&content_text(&m["content"], false));
                }
                if role == "tool" {
                    let call = m["toolCallId"].as_str().unwrap_or("").trim();
                    if ignored.contains(call) {
                        continue;
                    }
                    let parts = output_parts(&m["content"], ts);
                    let status = if content_text(&m["content"], false)
                        .trim_start()
                        .starts_with("<system>ERROR:")
                    {
                        ToolPartStatus::Error
                    } else {
                        ToolPartStatus::Completed
                    };
                    if !call.is_empty() && builder.resolve(call, parts.clone(), status, None) {
                        continue;
                    }
                    if !parts.is_empty() {
                        builder.append(msg_id, Role::Tool, ts, parts, None, None, None);
                    }
                    continue;
                }
                if role != "user" && role != "assistant" {
                    continue;
                }
                let mut parts = content_parts(&m["content"], ts);
                if role == "assistant"
                    && let Some(calls) = m["toolCalls"].as_array()
                {
                    for call in calls {
                        let f = call
                            .get("function")
                            .filter(|v| v.is_object())
                            .unwrap_or(call);
                        let name = f["name"].as_str().unwrap_or("").trim();
                        let call_id = call["id"].as_str().unwrap_or("").trim();
                        if name.is_empty() || call_id.is_empty() {
                            continue;
                        }
                        if name == "SetTodoList" {
                            ignored.insert(call_id.to_owned());
                            continue;
                        }
                        parts.push(tool(
                            name,
                            call_id,
                            args(
                                f.get("arguments")
                                    .filter(|v| !v.is_null())
                                    .or_else(|| call.get("arguments")),
                            ),
                            ts,
                            true,
                        ));
                    }
                }
                if !parts.is_empty() {
                    let assistant = role == "assistant";
                    builder.append(
                        msg_id,
                        if assistant {
                            Role::Assistant
                        } else {
                            Role::User
                        },
                        ts,
                        parts,
                        assistant.then_some("kimi-code"),
                        if assistant { model.as_deref() } else { None },
                        if assistant { provider.as_deref() } else { None },
                    );
                    if automated && let Some(message) = builder.messages.last_mut() {
                        message.automated = Some(true);
                    }
                }
            }
            "context.append_loop_event" => {
                let e = &r["event"];
                match e["type"].as_str().unwrap_or("") {
                    "step.begin" => builder.current = None,
                    "content.part" => {
                        for part in content_parts(&e["part"], ts) {
                            if matches!(part, MessagePart::Image { .. })
                                && let Some(current) = builder.current
                            {
                                builder.messages[current].parts.push(part);
                                continue;
                            }
                            builder.part(
                                msg_id.clone(),
                                ts,
                                part,
                                "kimi-code",
                                model.as_deref(),
                                provider.as_deref(),
                            );
                        }
                    }
                    "tool.call" => {
                        let name = e["name"].as_str().unwrap_or("").trim();
                        let call = e["toolCallId"].as_str().unwrap_or("").trim();
                        if name.is_empty() || call.is_empty() {
                            continue;
                        }
                        if name == "SetTodoList" {
                            ignored.insert(call.to_owned());
                            continue;
                        }
                        builder.part(
                            msg_id,
                            ts,
                            tool(name, call, e.get("args").cloned(), ts, true),
                            "kimi-code",
                            model.as_deref(),
                            provider.as_deref(),
                        );
                    }
                    "tool.result" => {
                        let call = e["toolCallId"].as_str().unwrap_or("").trim();
                        if call.is_empty() || ignored.contains(call) {
                            continue;
                        }
                        let result = &e["result"];
                        let parts = output_parts(&result["output"], ts);
                        if builder.resolve(
                            call,
                            parts.clone(),
                            if result["isError"] == true {
                                ToolPartStatus::Error
                            } else {
                                ToolPartStatus::Completed
                            },
                            string(&result["note"]).filter(|s| !s.is_empty()),
                        ) {
                            continue;
                        }
                        if !parts.is_empty() {
                            builder.append(msg_id, Role::Tool, ts, parts, None, None, None);
                        }
                    }
                    _ => {}
                }
            }
            "context.apply_compaction" => {
                let parts = text(r["summary"].as_str().unwrap_or(""), ts);
                if !parts.is_empty() {
                    builder.append(msg_id, Role::User, ts, parts, None, None, None);
                }
            }
            _ => {}
        }
    }
    if builder.messages.is_empty() {
        if cached && is_main {
            return Err(InvalidSession("incomplete Kimi-Code session").into());
        }
        return Ok(None);
    }
    let wire_mtime = mtime(wire_path)?;
    let (created, updated) = if is_main {
        (session_created, session_updated.max(wire_mtime))
    } else {
        let agent_meta = &state["agents"][agent_id];
        let created = timestamp(&agent_meta["createdAt"])
            .or_else(|| timestamp(&agent_meta["created_at"]))
            .or(first_ts)
            .unwrap_or(session_created);
        let updated = timestamp(&agent_meta["updatedAt"])
            .or_else(|| timestamp(&agent_meta["updated_at"]))
            .or(last_ts)
            .unwrap_or(created)
            .max(last_ts.unwrap_or(0.))
            .max(wire_mtime)
            .max(created);
        (created, updated)
    };
    stats.total_tokens = Some(stats.total_input_tokens + stats.total_output_tokens);
    stats.total_cache_read_tokens = (read > 0.).then_some(read);
    stats.total_cache_create_tokens = (create > 0.).then_some(create);
    let session_title = if is_main {
        string(&state["title"])
            .and_then(|value| title(&value))
            .or_else(|| string(&state["customTitle"]).and_then(|value| title(&value)))
    } else {
        let agent_meta = &state["agents"][agent_id];
        string(&agent_meta["title"])
            .and_then(|value| title(&value))
            .or_else(|| string(&agent_meta["name"]).and_then(|value| title(&value)))
    }
    .or(first)
    .unwrap_or_else(|| "Untitled Session".into());
    let parent_reference = if is_main {
        state["forkedFrom"]
            .as_str()
            .map(str::trim)
            .filter(|parent| !parent.is_empty() && *parent != dir_id)
            .map(|parent| SessionReference {
                source_node_id: local_source_node_id(),
                agent_name: "kimi-code".into(),
                session_id: parent.to_owned(),
            })
    } else {
        Some(SessionReference {
            source_node_id: local_source_node_id(),
            agent_name: "kimi-code".into(),
            session_id: dir_id.to_owned(),
        })
    };
    let mut detail = finish(
        "kimi-code",
        session_id,
        directory.to_owned(),
        session_title,
        created,
        updated,
        stats,
        builder.messages,
        (!model_usage.is_empty()).then_some(model_usage),
    );
    detail.head.parent_reference = parent_reference;
    let head = detail.head.clone();
    detail.head.model_usage = None;
    Ok(Some(ParsedSession {
        head,
        source: session_dir.to_owned(),
        detail,
    }))
}
fn content_parts(content: &Value, ts: f64) -> Vec<MessagePart> {
    let values = content
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(std::slice::from_ref(content));
    let mut parts = vec![];
    for value in values {
        if let Some(s) = value.as_str() {
            parts.extend(text(s, ts));
            continue;
        }
        match value["type"].as_str().unwrap_or("") {
            "text" => parts.extend(text(value["text"].as_str().unwrap_or(""), ts)),
            "think" => {
                let s = clean(value["think"].as_str().unwrap_or(""));
                if !s.is_empty() {
                    parts.push(MessagePart::Reasoning {
                        text: s,
                        time_created: Some(ts),
                    });
                }
            }
            "plan" => {
                let s = clean(value["text"].as_str().unwrap_or(""));
                if !s.is_empty() {
                    parts.push(MessagePart::Plan {
                        text: s,
                        time_created: Some(ts),
                        approval_status: match value["approved"].as_bool() {
                            Some(true) => PlanApprovalStatus::Success,
                            Some(false) => PlanApprovalStatus::Fail,
                            None => PlanApprovalStatus::Pending,
                        },
                    });
                }
            }
            "image" => {
                let source = &value["source"];
                let raw_url = string(&value["url"])
                    .or_else(|| string(&value["imageUrl"]["url"]))
                    .or_else(|| {
                        (source["kind"] == "url")
                            .then(|| string(&source["url"]))
                            .flatten()
                    });
                let has_data = string(&value["data"])
                    .or_else(|| {
                        (source["kind"] == "base64")
                            .then(|| string(&source["data"]))
                            .flatten()
                    })
                    .is_some_and(|s| !s.is_empty());
                let mut mime = string(&value["mime_type"])
                    .or_else(|| string(&value["media_type"]))
                    .or_else(|| {
                        (source["kind"] == "base64")
                            .then(|| string(&source["media_type"]))
                            .flatten()
                    });
                let (url, had_inline_url) = match raw_url {
                    Some(raw) if !raw.is_empty() => {
                        match crate::inline_images::parse_inline_image_data_uri(&raw) {
                            Some(inferred) => {
                                if mime.is_none() {
                                    mime = Some(inferred.to_ascii_lowercase());
                                }
                                (None, true)
                            }
                            None => (Some(raw), false),
                        }
                    }
                    _ => (None, false),
                };
                if url.is_some() || has_data || had_inline_url {
                    parts.push(MessagePart::Image {
                        url,
                        data: None,
                        mime_type: Some(mime.unwrap_or_else(|| "application/octet-stream".into())),
                        time_created: Some(ts),
                    });
                }
            }
            "image_url" => {
                let raw_url = string(&value["imageUrl"]["url"]).or_else(|| string(&value["url"]));
                if let Some(raw) = raw_url.filter(|s| !s.is_empty()) {
                    let (url, mime_type) =
                        match crate::inline_images::parse_inline_image_data_uri(&raw) {
                            Some(inferred) => (None, Some(inferred.to_ascii_lowercase())),
                            None => (Some(raw), None),
                        };
                    parts.push(MessagePart::Image {
                        url,
                        data: None,
                        mime_type,
                        time_created: Some(ts),
                    });
                }
            }
            _ => {}
        }
    }
    parts
}
fn output_parts(v: &Value, ts: f64) -> Vec<MessagePart> {
    if v.is_array() || v.is_string() || v["type"] == "text" {
        content_parts(v, ts)
    } else if v.is_null() {
        vec![]
    } else {
        text(&serde_json::to_string_pretty(v).unwrap(), ts)
    }
}

pub fn affected_session_dirs(
    sessions: &Path,
    changed_paths: &[PathBuf],
) -> anyhow::Result<Option<Vec<PathBuf>>> {
    affected_directories(
        sessions,
        changed_paths,
        &[sessions
            .parent()
            .unwrap_or(sessions)
            .join("session_index.jsonl")],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compatibility_results_recognize_system_errors_and_preserve_output() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("sessions/hash/session");
        std::fs::create_dir_all(path.join("agents/main")).unwrap();
        std::fs::write(path.join("state.json"), "{}").unwrap();
        let cases = [
            (
                "ReadFile",
                json!({"path": "src/missing.rs"}),
                "<system>ERROR: `src/missing.rs` does not exist.</system>",
                ToolPartStatus::Error,
            ),
            (
                "Shell",
                json!({"command": "cargo check"}),
                "<system>ERROR: Command killed by timeout (60s)</system>",
                ToolPartStatus::Error,
            ),
            (
                "StrReplaceFile",
                json!({"path": "src/main.rs", "edit": {"old": "before", "new": "after"}}),
                "<system>ERROR: No replacements were made</system>",
                ToolPartStatus::Error,
            ),
            (
                "Shell",
                json!({"command": "cat example.txt"}),
                "Example containing ERROR: without a system error prefix",
                ToolPartStatus::Completed,
            ),
        ];
        let mut records = Vec::new();
        for (i, (name, input, output, _)) in cases.iter().enumerate() {
            let call_id = format!("{name}:{i}");
            records.push(json!({"type": "context.append_message", "message": {
                "role": "assistant", "content": [],
                "toolCalls": [{"id": call_id, "function": {"name": name, "arguments": input.to_string()}}]
            }}));
            records.push(json!({"type": "context.append_message", "message": {
                "role": "tool", "toolCallId": call_id,
                "content": [{"type": "text", "text": output}]
            }}));
        }
        std::fs::write(
            path.join("agents/main/wire.jsonl"),
            records
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();

        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let states = sessions[0]
            .detail
            .messages
            .iter()
            .flat_map(|m| &m.parts)
            .filter_map(|part| match part {
                MessagePart::Tool { state, .. } => Some(state),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(states.len(), cases.len());
        for (state, (_, _, output, status)) in states.into_iter().zip(cases) {
            assert_eq!(state.status, status);
            assert_eq!(state.output.as_ref().unwrap()[0]["text"], output);
        }
    }

    #[test]
    fn matches_node_1_0_12_adapter_golden() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("sessions/hash/session");
        std::fs::create_dir_all(path.join("agents/main")).unwrap();
        std::fs::write(
            path.join("state.json"),
            r#"{"createdAt":1000,"workDir":"/tmp/project"}"#,
        )
        .unwrap();
        let records: Vec<Value> =
            serde_json::from_str(include_str!("kimi/fixtures/kimi-code-input.json")).unwrap();
        let wire = path.join("agents/main/wire.jsonl");
        std::fs::write(
            &wire,
            records
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        let modified = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1000);
        std::fs::File::options()
            .write(true)
            .open(wire)
            .unwrap()
            .set_times(std::fs::FileTimes::new().set_modified(modified))
            .unwrap();
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
        assert_node_golden(
            &sessions[0],
            include_str!("kimi/fixtures/kimi-code-expected.json"),
        );
    }
    #[test]
    fn incremental_scan_ignores_unrelated_sources_and_detects_deletion() {
        let root = tempfile::tempdir().unwrap();
        for id in ["a", "b"] {
            let path = root.path().join("sessions/hash").join(id);
            std::fs::create_dir_all(path.join("agents/main")).unwrap();
            std::fs::write(path.join("state.json"), "{}").unwrap();
            std::fs::write(
                path.join("agents/main/wire.jsonl"),
                r#"{"type":"context.append_message","message":{"role":"user","content":"hello"}}"#,
            )
            .unwrap();
        }
        let changed = root.path().join("sessions/hash/a/agents/main/wire.jsonl");
        let unrelated = root.path().join("sessions/hash/b/agents/main/wire.jsonl");
        std::fs::remove_file(&unrelated).unwrap();
        std::fs::create_dir(&unrelated).unwrap();
        let sessions = scan_paths(
            root.path(),
            &Pricing::bundled(),
            &[changed.clone(), changed.clone()],
        )
        .unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].head.reference.session_id, "a");
        std::fs::remove_dir_all(root.path().join("sessions/hash/a")).unwrap();
        assert!(
            scan_paths(root.path(), &Pricing::bundled(), &[changed])
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn malformed_state_and_empty_sessions_are_skipped() {
        let root = tempfile::tempdir().unwrap();
        for (id, state) in [("invalid", "not json"), ("empty", "{}")] {
            let path = root.path().join("sessions/hash").join(id);
            std::fs::create_dir_all(path.join("agents/main")).unwrap();
            std::fs::write(path.join("state.json"), state).unwrap();
            std::fs::write(
                path.join("agents/main/wire.jsonl"),
                "bad record\n{\"type\":\"llm.request\"}",
            )
            .unwrap();
        }
        assert!(scan(root.path(), &Pricing::bundled()).unwrap().is_empty());
    }

    #[test]
    fn corrupt_or_in_flight_cached_session_errors_instead_of_removing() {
        let root = tempfile::tempdir().unwrap();
        let sessions_dir = root.path().join("sessions");
        let path = sessions_dir.join("hash/s1");
        std::fs::create_dir_all(path.join("agents/main")).unwrap();
        let state_path = path.join("state.json");
        let wire_path = path.join("agents/main/wire.jsonl");
        std::fs::write(&state_path, "{}").unwrap();
        std::fs::write(
            &wire_path,
            r#"{"type":"context.append_message","message":{"role":"user","content":"hello"}}"#,
        )
        .unwrap();

        let pricing = Pricing::bundled();
        let previous: Vec<_> = scan(&sessions_dir, &pricing)
            .unwrap()
            .iter()
            .map(crate::agents::SessionRecord::from)
            .collect();
        assert_eq!(previous.len(), 1);

        std::fs::write(&state_path, "{\"truncated\":").unwrap();
        assert!(
            scan_changed(
                &sessions_dir,
                &pricing,
                std::slice::from_ref(&state_path),
                &previous
            )
            .is_err()
        );

        std::fs::write(&state_path, "{}").unwrap();
        std::fs::write(&wire_path, "{\"truncated\":").unwrap();
        assert!(
            scan_changed(
                &sessions_dir,
                &pricing,
                std::slice::from_ref(&wire_path),
                &previous
            )
            .is_err()
        );

        std::fs::remove_dir_all(&path).unwrap();
        let deleted = scan_changed(&sessions_dir, &pricing, &[state_path], &previous).unwrap();
        assert!(deleted.upserts.is_empty());
        assert_eq!(deleted.removed, vec![previous[0].head.reference.clone()]);
    }

    #[test]
    fn injected_user_messages_are_marked_automated_and_skipped_for_title() {
        let root = tempfile::tempdir().unwrap();
        let write_session = |id: &str, records: &[Value]| {
            let path = root.path().join("sessions/hash").join(id);
            std::fs::create_dir_all(path.join("agents/main")).unwrap();
            std::fs::write(path.join("state.json"), "{}").unwrap();
            std::fs::write(
                path.join("agents/main/wire.jsonl"),
                records
                    .iter()
                    .map(Value::to_string)
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
            .unwrap();
        };
        write_session(
            "with-prompt",
            &[
                json!({
                    "type": "context.append_message",
                    "time": 1000,
                    "message": {
                        "role": "user",
                        "origin": {"kind": "injection", "variant": "date_change"},
                        "content": [{"type": "text", "text": "Current date: 2026-11-05"}]
                    }
                }),
                json!({
                    "type": "context.append_message",
                    "time": 2000,
                    "message": {
                        "role": "user",
                        "content": "Fix subagent discovery"
                    }
                }),
            ],
        );
        write_session(
            "only-injected",
            &[
                json!({
                    "type": "context.append_message",
                    "time": 1000,
                    "message": {
                        "role": "user",
                        "origin": {"kind": "injection", "variant": "permission_mode"},
                        "content": "Permission mode: default"
                    }
                }),
                json!({
                    "type": "context.append_message",
                    "time": 2000,
                    "message": {
                        "role": "assistant",
                        "content": "Ready"
                    }
                }),
            ],
        );

        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let by_id: HashMap<_, _> = sessions
            .iter()
            .map(|session| (session.head.reference.session_id.as_str(), session))
            .collect();

        let with_prompt = by_id["with-prompt"];
        assert_eq!(with_prompt.head.title, "Fix subagent discovery");
        assert_eq!(with_prompt.detail.messages.len(), 2);
        assert_eq!(with_prompt.detail.messages[0].automated, Some(true));
        assert_eq!(with_prompt.detail.messages[1].automated, None);

        let only_injected = by_id["only-injected"];
        assert_eq!(only_injected.head.title, "Untitled Session");
        assert_eq!(only_injected.detail.messages[0].automated, Some(true));
        assert_eq!(only_injected.detail.messages[1].automated, None);
    }

    #[test]
    fn forked_from_sets_parent_reference_and_ignores_self_reference() {
        let root = tempfile::tempdir().unwrap();
        for (id, state) in [
            ("child", json!({"forkedFrom": "  parent-1  "})),
            ("self-ref", json!({"forkedFrom": "self-ref"})),
            ("blank", json!({"forkedFrom": "   "})),
        ] {
            let path = root.path().join("sessions/hash").join(id);
            std::fs::create_dir_all(path.join("agents/main")).unwrap();
            std::fs::write(path.join("state.json"), state.to_string()).unwrap();
            std::fs::write(
                path.join("agents/main/wire.jsonl"),
                r#"{"type":"context.append_message","message":{"role":"user","content":"hello"}}"#,
            )
            .unwrap();
        }

        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let by_id: HashMap<_, _> = sessions
            .iter()
            .map(|session| (session.head.reference.session_id.as_str(), session))
            .collect();

        let expected_parent = Some(SessionReference {
            source_node_id: local_source_node_id(),
            agent_name: "kimi-code".into(),
            session_id: "parent-1".into(),
        });
        assert_eq!(by_id["child"].head.parent_reference, expected_parent);
        assert_eq!(by_id["child"].detail.head.parent_reference, expected_parent);
        assert_eq!(by_id["self-ref"].head.parent_reference, None);
        assert_eq!(by_id["blank"].head.parent_reference, None);
    }

    #[test]
    fn subagent_wires_emit_children_and_scan_changed_tracks_lifecycle() {
        let root = tempfile::tempdir().unwrap();
        let sessions_dir = root.path().join("sessions");
        let dir = sessions_dir.join("hash/s1");
        std::fs::create_dir_all(dir.join("agents/main")).unwrap();
        std::fs::create_dir_all(dir.join("agents/agent-a")).unwrap();
        std::fs::create_dir_all(dir.join("agents/agent-b")).unwrap();
        std::fs::create_dir_all(dir.join("agents/agent-c")).unwrap();
        std::fs::write(
            dir.join("state.json"),
            json!({
                "createdAt": 1000,
                "workDir": "/tmp/project",
                "forkedFrom": "root-0",
                "agents": {
                    "agent-a": {"name": "Code Explorer"},
                    "agent-b": {"title": "Review Plan"}
                }
            })
            .to_string(),
        )
        .unwrap();
        let write_wire = |agent: &str, lines: &[Value]| {
            let wire = dir.join("agents").join(agent).join("wire.jsonl");
            std::fs::create_dir_all(wire.parent().unwrap()).unwrap();
            std::fs::write(
                &wire,
                lines
                    .iter()
                    .map(Value::to_string)
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
            .unwrap();
            wire
        };
        write_wire(
            "main",
            &[
                json!({"type": "context.append_message", "time": 1000, "message": {"role": "user", "content": "Main task"}}),
            ],
        );
        let wire_a = write_wire(
            "agent-a",
            &[
                json!({"type": "context.append_message", "time": 1100, "message": {"role": "user", "content": "Explore files"}}),
            ],
        );
        let wire_b = write_wire(
            "agent-b",
            &[
                json!({"type": "context.append_message", "time": 1200, "message": {"role": "user", "content": "Review code"}}),
            ],
        );
        write_wire(
            "agent-c",
            &[
                json!({"type": "context.append_message", "time": 1300, "message": {"role": "user", "origin": {"kind": "injection"}, "content": "Reminder"}}),
                json!({"type": "context.append_message", "time": 1400, "message": {"role": "user", "content": "Fallback title"}}),
            ],
        );

        let pricing = Pricing::bundled();
        let initial = scan(&sessions_dir, &pricing).unwrap();
        let ids: Vec<_> = initial
            .iter()
            .map(|session| session.head.reference.session_id.as_str())
            .collect();
        assert_eq!(ids, ["s1", "s1:agent-a", "s1:agent-b", "s1:agent-c"]);
        assert_eq!(
            initial[0]
                .head
                .parent_reference
                .as_ref()
                .map(|r| r.session_id.as_str()),
            Some("root-0")
        );
        for child in &initial[1..] {
            assert_eq!(
                child.head.parent_reference.as_ref(),
                Some(&initial[0].head.reference)
            );
            assert_eq!(child.source, dir);
        }
        assert_eq!(initial[0].head.title, "Main task");
        assert_eq!(initial[1].head.title, "Code Explorer");
        assert_eq!(initial[2].head.title, "Review Plan");
        assert_eq!(initial[3].head.title, "Fallback title");

        let mut previous: Vec<_> = initial
            .iter()
            .map(crate::agents::SessionRecord::from)
            .collect();

        write_wire(
            "agent-a",
            &[
                json!({"type": "context.append_message", "time": 1100, "message": {"role": "user", "content": "Explore files"}}),
                json!({"type": "context.append_message", "time": 1500, "message": {"role": "assistant", "content": "Found 3 matches"}}),
            ],
        );
        let edited = scan_changed(&sessions_dir, &pricing, &[wire_a], &previous).unwrap();
        assert!(edited.removed.is_empty());
        let updated_a = edited
            .upserts
            .iter()
            .find(|s| s.head.reference.session_id == "s1:agent-a")
            .unwrap();
        assert_eq!(updated_a.detail.messages.len(), 2);

        let wire_d = write_wire(
            "agent-d",
            &[
                json!({"type": "context.append_message", "time": 1600, "message": {"role": "user", "content": "Check tests"}}),
            ],
        );
        let added = scan_changed(&sessions_dir, &pricing, &[wire_d], &previous).unwrap();
        assert!(added.removed.is_empty());
        assert!(
            added
                .upserts
                .iter()
                .any(|s| s.head.reference.session_id == "s1:agent-d")
        );
        previous = added
            .upserts
            .iter()
            .map(crate::agents::SessionRecord::from)
            .collect();

        std::fs::remove_file(&wire_b).unwrap();
        let deleted = scan_changed(&sessions_dir, &pricing, &[wire_b], &previous).unwrap();
        assert_eq!(
            deleted
                .removed
                .iter()
                .map(|r| r.session_id.as_str())
                .collect::<Vec<_>>(),
            ["s1:agent-b"]
        );
        assert_eq!(
            deleted
                .upserts
                .iter()
                .map(|s| s.head.reference.session_id.as_str())
                .collect::<Vec<_>>(),
            ["s1", "s1:agent-a", "s1:agent-c", "s1:agent-d"]
        );
    }
}
