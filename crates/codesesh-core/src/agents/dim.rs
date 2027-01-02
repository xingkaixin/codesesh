use super::{
    ParsedSession,
    deepchat::common::{clean, clean_part, finish, message, title},
    message_text::{
        clean_value_in_place, strip_t3_title, strip_t3_wrappers, title as normalized_title,
    },
    open_readonly_sqlite, tool_calls,
};
use crate::{model::*, pricing::Pricing};
use anyhow::{Context, Result};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    ffi::OsStr,
    path::{Path, PathBuf},
};

const DIM_RUNTIME_MARKERS: &[&str] = &[
    "dim-agent-approval",
    "dim-agent-approval-ended",
    "dim-agent-message",
    "dim-agent-report",
    "dim-branch-activity",
    "dim-branch-ended",
    "dim-branch-idle",
    "dim-branch-line",
    "dim-branch-lines",
    "dim-branch-message",
    "dim-branch-parent",
    "dim-digest",
    "dim-event",
    "dim-event-guide",
    "dim-goal",
    "dim-hooks",
    "dim-notification",
    "dim-rule",
    "dim-scheduler",
    "dim-shell-input",
    "dim-skill",
    "dim-state",
    "dim-summary",
    "dim-thread",
    "dim-workflow",
];

const RELEVANT_EVENT_KINDS_SQL: &str = "\
    'input/message', 'turn/start', 'turn/end', \
    'step/model-start', 'model/call', 'step/thinking', 'step/text', \
    'step/model-content', 'step/tool-use', 'step/tool-call', \
    'step/tool-result', 'step/provider-tool', 'step/model-output-end', \
    'model/usage', 'stop/interrupt'";

/// Resolves all candidate `dimcode.sqlite` paths for a Dim source root.
///
/// - When `DIMCODE_HOME` is explicitly set, `scan_path` points directly to `<home>/rust/dimcode.sqlite`.
/// - By default, `scan_path` is `~/.dimcode` and we discover all three Rust channel homes:
///   `~/.dimcode` (stable/beta), `~/.dimcode-alpha` (alpha), and `~/.dimcode-nightly` (nightly).
/// - Any other directory root (e.g. an isolated fixture dir) resolves `<root>/rust/dimcode.sqlite`.
pub(crate) fn database_paths(root: &Path) -> Vec<PathBuf> {
    if root.file_name() == Some(OsStr::new("dimcode.sqlite")) {
        return vec![root.to_path_buf()];
    }
    if root.file_name() == Some(OsStr::new(".dimcode"))
        && let Some(home) = root.parent()
    {
        return [
            home.join(".dimcode/rust/dimcode.sqlite"),
            home.join(".dimcode-alpha/rust/dimcode.sqlite"),
            home.join(".dimcode-nightly/rust/dimcode.sqlite"),
        ]
        .into_iter()
        .collect();
    }
    vec![root.join("rust/dimcode.sqlite")]
}

fn existing_database_paths(root: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for candidate in database_paths(root) {
        if candidate.try_exists()? {
            paths.push(candidate);
        }
    }
    Ok(paths)
}

fn table_exists(db: &Connection, name: &str) -> Result<bool> {
    let exists: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        [name],
        |row| row.get(0),
    )?;
    Ok(exists)
}

fn is_dim_runtime_context(index: usize, text: &str) -> bool {
    if index == 0 {
        return false;
    }
    let Some(open) = text.strip_prefix('<') else {
        return false;
    };
    DIM_RUNTIME_MARKERS.iter().any(|marker| {
        open.strip_prefix(marker)
            .is_some_and(|rest| rest.starts_with('>') || rest.starts_with(char::is_whitespace))
    })
}

fn clean_dim_auto_title(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let stripped = strip_t3_wrappers(trimmed);
    // Dim truncates auto-generated titles to ~80 chars, which can cut an ACP T3 wrapper mid-tag.
    let without_truncated_tail = match stripped
        .find("<t3_code_instructions")
        .into_iter()
        .chain(stripped.find("<runtime_info"))
        .min()
    {
        Some(index) => &stripped[..index],
        None => stripped.as_str(),
    };
    let without_open_request = without_truncated_tail
        .trim()
        .strip_prefix("<user_request>")
        .unwrap_or(without_truncated_tail);
    let without_close_request = without_open_request
        .trim()
        .strip_suffix("</user_request>")
        .unwrap_or(without_open_request);
    strip_t3_title(without_close_request).and_then(|value| normalized_title(&value))
}

fn clean_user_text(raw: &str) -> String {
    clean(&strip_t3_wrappers(raw))
}

fn nonnegative(value: &Value) -> f64 {
    value
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .unwrap_or(0.0)
}

fn optional_positive(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite() && *n > 0.0)
}

fn load_provider_names(db: &Connection) -> Result<HashMap<String, String>> {
    let mut names = HashMap::new();
    if !table_exists(db, "providers")? {
        return Ok(names);
    }
    let mut stmt = db.prepare("SELECT provider_id, record FROM providers")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (provider_id, record) = row?;
        if let Ok(parsed) = serde_json::from_str::<Value>(&record)
            && let Some(display) = parsed["displayName"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            names.insert(provider_id, display.to_owned());
        }
    }
    Ok(names)
}

fn resolve_provider(provider_id: &str, providers: &HashMap<String, String>) -> Option<String> {
    let trimmed = provider_id.trim();
    if trimmed.is_empty() {
        return None;
    }
    providers
        .get(trimmed)
        .cloned()
        .or_else(|| Some(trimmed.to_owned()))
}

struct SessionRow {
    session_id: String,
    config: String,
    created_at_ms: f64,
    leader_session_id: Option<String>,
    title: Option<String>,
    title_source: Option<String>,
    updated_at_ms: Option<f64>,
    cwd: Option<String>,
}

fn load_session_rows(
    db: &Connection,
    selected: Option<&HashSet<String>>,
) -> Result<Vec<SessionRow>> {
    let has_meta = table_exists(db, "session_metadata")?;
    let has_catalog = table_exists(db, "session_catalog")?;
    let sql = format!(
        "SELECT s.session_id, s.config, s.created_at_ms, s.leader_session_id, \
                {meta_cols}, {catalog_cols} \
         FROM agent_sessions s \
         {meta_join} \
         {catalog_join} \
         ORDER BY s.session_id",
        meta_cols = if has_meta {
            "m.title, m.title_source"
        } else {
            "NULL AS title, NULL AS title_source"
        },
        catalog_cols = if has_catalog {
            "c.updated_at_ms, c.cwd"
        } else {
            "NULL AS updated_at_ms, NULL AS cwd"
        },
        meta_join = if has_meta {
            "LEFT JOIN session_metadata m ON m.session_id = s.session_id"
        } else {
            ""
        },
        catalog_join = if has_catalog {
            "LEFT JOIN session_catalog c ON c.session_id = s.session_id"
        } else {
            ""
        },
    );
    let mut stmt = db.prepare(&sql)?;
    let mut rows = Vec::new();
    let mut mapped = stmt.query([])?;
    while let Some(row) = mapped.next()? {
        let session_id: String = row.get(0)?;
        if selected.is_some_and(|ids| !ids.contains(&session_id)) {
            continue;
        }
        rows.push(SessionRow {
            session_id,
            config: row.get(1)?,
            created_at_ms: row.get::<_, i64>(2)? as f64,
            leader_session_id: row.get(3)?,
            title: row.get(4)?,
            title_source: row.get(5)?,
            updated_at_ms: row.get::<_, Option<i64>>(6)?.map(|ms| ms as f64),
            cwd: row.get(7)?,
        });
    }
    Ok(rows)
}

fn primary_branches(
    db: &Connection,
    selected: Option<&HashSet<String>>,
) -> Result<HashMap<String, String>> {
    let mut branches = HashMap::new();
    if !table_exists(db, "timeline_branches")? {
        return Ok(branches);
    }
    let mut stmt = db.prepare(
        "SELECT session_id, branch_id FROM timeline_branches \
         ORDER BY session_id, CASE WHEN branch_id = 'main' THEN 0 ELSE 1 END, branch_id",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let session_id: String = row.get(0)?;
        if selected.is_some_and(|ids| !ids.contains(&session_id)) {
            continue;
        }
        let branch_id: String = row.get(1)?;
        branches.entry(session_id).or_insert(branch_id);
    }
    Ok(branches)
}

fn decode_row_events(body: &str) -> Vec<Value> {
    let Ok(parsed) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    match parsed["encoding"].as_str() {
        Some("event") => parsed
            .get("record")
            .and_then(|record| record.get("event"))
            .cloned()
            .into_iter()
            .collect(),
        Some("output") => parsed["records"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|record| record.get("event").cloned())
            .collect(),
        _ => Vec::new(),
    }
}

fn extract_tool_content(content: &Value) -> Value {
    match content {
        Value::String(text) => Value::String(clean(text)),
        Value::Array(blocks) => {
            let mut out = Vec::with_capacity(blocks.len());
            let mut all_text = true;
            for block in blocks {
                match block["type"].as_str() {
                    Some("text") => {
                        let text = clean(block["text"].as_str().unwrap_or(""));
                        if !text.is_empty() {
                            out.push(json!({ "type": "text", "text": text }));
                        }
                    }
                    Some("image") => {
                        all_text = false;
                        let source = &block["source"];
                        let mut img = Map::new();
                        img.insert("type".into(), json!("image"));
                        if let Some(mime) = source["mediaType"].as_str() {
                            img.insert("mimeType".into(), json!(mime));
                        }
                        if let Some(url) = source["url"].as_str() {
                            img.insert("url".into(), json!(url));
                        }
                        out.push(Value::Object(img));
                    }
                    _ => {
                        all_text = false;
                        let mut cloned = block.clone();
                        clean_value_in_place(&mut cloned);
                        out.push(cloned);
                    }
                }
            }
            if all_text {
                let joined = out
                    .iter()
                    .filter_map(|item| item["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                Value::String(joined)
            } else {
                Value::Array(out)
            }
        }
        other => {
            let mut cloned = other.clone();
            clean_value_in_place(&mut cloned);
            cloned
        }
    }
}

fn build_tool_metadata(result: &Value) -> Option<Value> {
    let mut meta = match result.get("structuredContent") {
        Some(Value::Object(map)) => map.clone(),
        Some(other) if !other.is_null() => {
            let mut map = Map::new();
            map.insert("structuredContent".into(), other.clone());
            map
        }
        _ => Map::new(),
    };
    if let Some(effects) = result.get("effects").filter(|v| !v.is_null()) {
        meta.entry("effects".to_owned())
            .or_insert_with(|| effects.clone());
    }
    if let Some(bg) = result.get("backgroundTask").filter(|v| !v.is_null()) {
        meta.entry("backgroundTask".to_owned())
            .or_insert_with(|| bg.clone());
    }
    if meta.is_empty() {
        return None;
    }
    let mut value = Value::Object(meta);
    clean_value_in_place(&mut value);
    Some(value)
}

fn make_tool_part(id: &str, name: &str, input: &Value, time: f64) -> MessagePart {
    let tool_name = name.trim();
    let tool_name = if tool_name.is_empty() {
        "tool"
    } else {
        tool_name
    };
    let mut cleaned_input = if input.is_null() {
        json!({})
    } else {
        input.clone()
    };
    clean_value_in_place(&mut cleaned_input);
    let tool_title = cleaned_input
        .get("title")
        .and_then(Value::as_str)
        .map(clean)
        .filter(|s| !s.is_empty());
    MessagePart::Tool {
        tool: tool_name.to_owned(),
        call_id: (!id.is_empty()).then(|| id.to_owned()),
        title: tool_title,
        time_created: Some(time),
        state: Box::new(ToolState {
            status: ToolPartStatus::Running,
            input: Some(cleaned_input),
            output: None,
            error: None,
            metadata: None,
        }),
    }
}

struct AssistantBuilder {
    index: usize,
    has_streamed_text: bool,
    has_streamed_thinking: bool,
    seen_call_ids: HashSet<String>,
    subagent_ids: BTreeSet<String>,
}

fn append_reasoning(message: &mut Message, delta: &str, time: f64) {
    if delta.is_empty() {
        return;
    }
    if let Some(MessagePart::Reasoning { text, .. }) = message.parts.last_mut() {
        text.push_str(delta);
    } else {
        message.parts.push(MessagePart::Reasoning {
            text: delta.to_owned(),
            time_created: Some(time),
        });
    }
}

fn append_text(message: &mut Message, delta: &str, time: f64) {
    if delta.is_empty() {
        return;
    }
    if let Some(MessagePart::Text { text, .. }) = message.parts.last_mut() {
        text.push_str(delta);
    } else {
        message.parts.push(MessagePart::Text {
            text: delta.to_owned(),
            time_created: Some(time),
        });
    }
}

fn project_session(
    row: &SessionRow,
    events: &[Value],
    providers: &HashMap<String, String>,
    db_path: &Path,
    pricing: &Pricing,
) -> Option<ParsedSession> {
    let config: Value = serde_json::from_str(&row.config).unwrap_or(Value::Null);
    let default_model = config["model"]["modelId"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let default_provider = config["model"]["providerId"]
        .as_str()
        .and_then(|id| resolve_provider(id, providers));
    let directory = row
        .cwd
        .as_deref()
        .or_else(|| config["cwd"].as_str())
        .unwrap_or("")
        .to_owned();

    let mut messages: Vec<Message> = Vec::new();
    let mut requests: HashMap<String, AssistantBuilder> = HashMap::new();
    let mut calls = tool_calls::ToolCalls::new();
    let mut stats = SessionStats::default();
    let mut model_usage: BTreeMap<String, f64> = BTreeMap::new();
    let mut updated = row.updated_at_ms.unwrap_or(0.0).max(row.created_at_ms);
    let mut first_user_text: Option<String> = None;

    let ensure_assistant = |request_id: &str,
                            event_id: &str,
                            time: f64,
                            messages: &mut Vec<Message>,
                            requests: &mut HashMap<String, AssistantBuilder>|
     -> usize {
        if let Some(existing) = requests.get(request_id) {
            return existing.index;
        }
        let msg_id = if !request_id.is_empty() {
            format!("req:{request_id}")
        } else if !event_id.is_empty() {
            event_id.to_owned()
        } else {
            format!("assistant:{}", messages.len())
        };
        let mut msg = message(msg_id, Role::Assistant, time, Vec::new());
        msg.agent = Some("Dim".into());
        msg.model = default_model.clone();
        msg.provider = default_provider.clone();
        let index = messages.len();
        messages.push(msg);
        requests.insert(
            request_id.to_owned(),
            AssistantBuilder {
                index,
                has_streamed_text: false,
                has_streamed_thinking: false,
                seen_call_ids: HashSet::new(),
                subagent_ids: BTreeSet::new(),
            },
        );
        index
    };

    for event in events {
        let ev_type = event["type"].as_str().unwrap_or("");
        let ev_name = event["name"].as_str().unwrap_or("");
        let ev_id = event["id"].as_str().unwrap_or("");
        let time = event["create_at"].as_f64().unwrap_or(row.created_at_ms);
        updated = updated.max(time);
        let data = &event["data"];

        match (ev_type, ev_name) {
            ("input", "message") => {
                let Some(user) = data.get("user").filter(|v| v.is_object()) else {
                    continue;
                };
                let mut parts = Vec::new();
                for (index, block) in user["content"].as_array().into_iter().flatten().enumerate() {
                    match block["type"].as_str() {
                        Some("text") => {
                            let raw = block["text"].as_str().unwrap_or("");
                            if is_dim_runtime_context(index, raw) {
                                continue;
                            }
                            let cleaned = clean_user_text(raw);
                            if !cleaned.is_empty() {
                                if first_user_text.is_none() {
                                    first_user_text = Some(cleaned.clone());
                                }
                                parts.push(MessagePart::Text {
                                    text: cleaned,
                                    time_created: Some(time),
                                });
                            }
                        }
                        Some("attachment") => {
                            let raw = block["text"].as_str().unwrap_or("");
                            let cleaned = clean(raw);
                            let text = if !cleaned.is_empty() {
                                cleaned
                            } else if let Some(name) =
                                block["name"].as_str().filter(|s| !s.is_empty())
                            {
                                let mime = block["mediaType"]
                                    .as_str()
                                    .filter(|s| !s.is_empty())
                                    .map(|m| format!(" ({m})"))
                                    .unwrap_or_default();
                                format!("Attachment: {name}{mime}")
                            } else {
                                continue;
                            };
                            if first_user_text.is_none() {
                                first_user_text = Some(text.clone());
                            }
                            parts.push(MessagePart::Text {
                                text,
                                time_created: Some(time),
                            });
                        }
                        Some("image") => {
                            let source = &block["source"];
                            parts.push(MessagePart::Image {
                                url: source["url"]
                                    .as_str()
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_owned),
                                data: None,
                                mime_type: source["mediaType"]
                                    .as_str()
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_owned),
                                time_created: Some(time),
                            });
                        }
                        _ => {}
                    }
                }
                if !parts.is_empty() {
                    let msg_id = if !ev_id.is_empty() {
                        ev_id.to_owned()
                    } else {
                        format!("user:{}", messages.len())
                    };
                    messages.push(message(msg_id, Role::User, time, parts));
                }
            }
            ("step", "model-start") => {
                if let Some(request_id) = data["request_id"].as_str().filter(|s| !s.is_empty()) {
                    ensure_assistant(request_id, ev_id, time, &mut messages, &mut requests);
                }
            }
            ("model", "call") => {
                let Some(request_id) = data["request_id"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                let index = ensure_assistant(request_id, ev_id, time, &mut messages, &mut requests);
                let msg = &mut messages[index];
                if let Some(model_id) = data["request"]["modelId"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    msg.model = Some(model_id.to_owned());
                }
                if let Some(provider_id) = data["request"]["providerId"].as_str() {
                    msg.provider = resolve_provider(provider_id, providers);
                }
            }
            ("step", "thinking") => {
                let Some(request_id) = data["request_id"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                let delta = data["delta"].as_str().unwrap_or("");
                if delta.is_empty() {
                    continue;
                }
                let index = ensure_assistant(request_id, ev_id, time, &mut messages, &mut requests);
                append_reasoning(&mut messages[index], delta, time);
                if let Some(builder) = requests.get_mut(request_id) {
                    builder.has_streamed_thinking = true;
                }
            }
            ("step", "text") => {
                let Some(request_id) = data["request_id"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                let delta = data["delta"].as_str().unwrap_or("");
                if delta.is_empty() {
                    continue;
                }
                let index = ensure_assistant(request_id, ev_id, time, &mut messages, &mut requests);
                append_text(&mut messages[index], delta, time);
                if let Some(builder) = requests.get_mut(request_id) {
                    builder.has_streamed_text = true;
                }
            }
            ("step", "tool-use") => {
                let Some(request_id) = data["request_id"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                let call = &data["call"];
                let call_id = call["id"].as_str().unwrap_or("");
                let name = call["name"].as_str().unwrap_or("");
                if name.trim().is_empty() {
                    continue;
                }
                let index = ensure_assistant(request_id, ev_id, time, &mut messages, &mut requests);
                let builder = requests.get_mut(request_id).unwrap();
                if !call_id.is_empty() && !builder.seen_call_ids.insert(call_id.to_owned()) {
                    continue;
                }
                let part_index = messages[index].parts.len();
                messages[index]
                    .parts
                    .push(make_tool_part(call_id, name, &call["input"], time));
                if !call_id.is_empty() {
                    tool_calls::register(&mut calls, &mut messages, call_id, (index, part_index));
                }
            }
            ("step", "tool-call") => {
                let Some(request_id) = data["request_id"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                let index = ensure_assistant(request_id, ev_id, time, &mut messages, &mut requests);
                for call in data["calls"].as_array().into_iter().flatten() {
                    let call_id = call["id"].as_str().unwrap_or("");
                    let name = call["name"].as_str().unwrap_or("");
                    if name.trim().is_empty() {
                        continue;
                    }
                    let builder = requests.get_mut(request_id).unwrap();
                    if !call_id.is_empty() && !builder.seen_call_ids.insert(call_id.to_owned()) {
                        continue;
                    }
                    let part_index = messages[index].parts.len();
                    messages[index]
                        .parts
                        .push(make_tool_part(call_id, name, &call["input"], time));
                    if !call_id.is_empty() {
                        tool_calls::register(
                            &mut calls,
                            &mut messages,
                            call_id,
                            (index, part_index),
                        );
                    }
                }
            }
            ("step", "model-content") => {
                let Some(request_id) = data["request_id"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                let index = ensure_assistant(request_id, ev_id, time, &mut messages, &mut requests);
                let (has_text, has_thinking) = {
                    let builder = &requests[request_id];
                    (builder.has_streamed_text, builder.has_streamed_thinking)
                };
                for block in data["content"].as_array().into_iter().flatten() {
                    match block["type"].as_str() {
                        Some("thinking") if !has_thinking => {
                            let thought = block["thinking"].as_str().unwrap_or("");
                            if !thought.trim().is_empty() {
                                append_reasoning(&mut messages[index], thought, time);
                            }
                        }
                        Some("text") if !has_text => {
                            let text = block["text"].as_str().unwrap_or("");
                            if !text.trim().is_empty() {
                                append_text(&mut messages[index], text, time);
                            }
                        }
                        Some("tool_use") => {
                            let call_id = block["id"].as_str().unwrap_or("");
                            let name = block["name"].as_str().unwrap_or("");
                            if name.trim().is_empty() {
                                continue;
                            }
                            let builder = requests.get_mut(request_id).unwrap();
                            if !call_id.is_empty()
                                && !builder.seen_call_ids.insert(call_id.to_owned())
                            {
                                continue;
                            }
                            let part_index = messages[index].parts.len();
                            messages[index].parts.push(make_tool_part(
                                call_id,
                                name,
                                &block["input"],
                                time,
                            ));
                            if !call_id.is_empty() {
                                tool_calls::register(
                                    &mut calls,
                                    &mut messages,
                                    call_id,
                                    (index, part_index),
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
            ("step", "provider-tool") => {
                let Some(request_id) = data["request_id"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                let call = &data["call"];
                let call_id = call["id"].as_str().unwrap_or("");
                let name = call["name"].as_str().unwrap_or("provider_tool");
                let index = ensure_assistant(request_id, ev_id, time, &mut messages, &mut requests);
                let mut part = make_tool_part(call_id, name, &call["input"], time);
                if let MessagePart::Tool { state, .. } = &mut part {
                    let is_error = call["isError"].as_bool() == Some(true);
                    let output = call.get("output").map(extract_tool_content);
                    state.status = if is_error {
                        ToolPartStatus::Error
                    } else {
                        ToolPartStatus::Completed
                    };
                    if is_error {
                        state.error = output;
                    } else {
                        state.output = output;
                    }
                }
                messages[index].parts.push(part);
            }
            ("step", "tool-result") => {
                let request_id = data["request_id"].as_str().unwrap_or("");
                for item in data["results"].as_array().into_iter().flatten() {
                    let Some(call_id) = item["call_id"].as_str().filter(|s| !s.is_empty()) else {
                        continue;
                    };
                    let result = &item["result"];
                    let is_error = result["isError"].as_bool() == Some(true);
                    let output = extract_tool_content(&result["content"]);
                    let metadata = build_tool_metadata(result);
                    let mut matched_agent_tool = false;
                    if let Some(&at) = calls.get(call_id)
                        && let Some(MessagePart::Tool { tool, .. }) =
                            messages.get(at.0).and_then(|m| m.parts.get(at.1))
                    {
                        matched_agent_tool = tool.eq_ignore_ascii_case("agent");
                    }
                    let child_session = matched_agent_tool
                        .then(|| {
                            metadata
                                .as_ref()
                                .and_then(|meta| {
                                    meta.get("sessionId")
                                        .or_else(|| meta.get("memberSessionId"))
                                        .and_then(Value::as_str)
                                })
                                .map(str::trim)
                                .filter(|s| !s.is_empty() && *s != row.session_id)
                                .map(str::to_owned)
                        })
                        .flatten();
                    if let Some(state) = tool_calls::pending(&calls, &mut messages, call_id) {
                        state.status = if is_error {
                            ToolPartStatus::Error
                        } else {
                            ToolPartStatus::Completed
                        };
                        if is_error {
                            state.error = Some(output);
                        } else {
                            state.output = Some(output);
                        }
                        state.metadata = metadata;
                    }
                    if let Some(child_id) = child_session
                        && let Some(builder) = requests.get_mut(request_id)
                    {
                        builder.subagent_ids.insert(child_id);
                    }
                }
            }
            ("model", "usage") => {
                let Some(request_id) = data["request_id"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                let usage = &data["usage"];
                if !usage.is_object() {
                    continue;
                }
                let index = ensure_assistant(request_id, ev_id, time, &mut messages, &mut requests);
                let prompt = nonnegative(&usage["promptTokens"]);
                let completion = nonnegative(&usage["completionTokens"]);
                let cache_read = optional_positive(&usage["cacheReadTokens"]);
                let cache_write = optional_positive(&usage["cacheWriteTokens"]);
                let reasoning = optional_positive(&usage["reasoningTokens"]);
                let total = usage["totalTokens"]
                    .as_f64()
                    .filter(|n| n.is_finite() && *n >= 0.0)
                    .unwrap_or(prompt + completion);
                if prompt == 0.0 && completion == 0.0 && total == 0.0 {
                    continue;
                }
                // Dim's Aimux reports completionTokens inclusive of reasoningTokens, while
                // CodeSesh's pricing bills `output` and `reasoning` additively.
                let non_reasoning_output = (completion - reasoning.unwrap_or(0.0)).max(0.0);
                let tokens = MessageTokens {
                    input: Some(prompt),
                    output: Some(non_reasoning_output),
                    reasoning,
                    cache_read,
                    cache_create: cache_write,
                    cache_create_1h: None,
                };
                let model = messages[index].model.clone();
                let usd_recorded = usage["currency"]
                    .as_str()
                    .is_none_or(|c| c.eq_ignore_ascii_case("USD"))
                    .then(|| optional_positive(&usage["cost"]))
                    .flatten();
                let mut cost_inputs = Vec::new();
                let (cost, cost_source) = if let Some(recorded) = usd_recorded {
                    (Some(recorded), Some(CostSource::Recorded))
                } else {
                    let estimated =
                        pricing.estimate_tracked(model.as_deref(), &tokens, 0.0, &mut cost_inputs);
                    (estimated, estimated.map(|_| CostSource::Estimated))
                };

                stats.total_input_tokens += prompt;
                stats.total_output_tokens += completion;
                stats.total_tokens = Some(stats.total_tokens.unwrap_or(0.0) + total);
                if let Some(read) = cache_read {
                    stats.total_cache_read_tokens =
                        Some(stats.total_cache_read_tokens.unwrap_or(0.0) + read);
                }
                if let Some(write) = cache_write {
                    stats.total_cache_create_tokens =
                        Some(stats.total_cache_create_tokens.unwrap_or(0.0) + write);
                }
                if let Some(amount) = cost {
                    stats.total_cost += amount;
                }
                if cost_source == Some(CostSource::Estimated) || stats.cost_source.is_none() {
                    stats.cost_source = cost_source.clone();
                }
                stats.cost_inputs.extend(cost_inputs.iter().cloned());
                if let Some(model) = &model
                    && (prompt + completion) > 0.0
                {
                    *model_usage.entry(model.clone()).or_insert(0.0) += prompt + completion;
                }

                let msg = &mut messages[index];
                msg.tokens = Some(tokens);
                msg.cost = cost;
                msg.cost_source = cost_source;
                msg.cost_inputs.extend(cost_inputs);
            }
            ("step", "model-output-end") => {
                let Some(request_id) = data["request_id"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                if let Some(builder) = requests.get(request_id) {
                    let msg = &mut messages[builder.index];
                    msg.time_completed = Some(time);
                    if data["status"].as_str() == Some("failed")
                        && msg.parts.is_empty()
                        && let Some(error) =
                            data["error"].as_str().map(clean).filter(|s| !s.is_empty())
                    {
                        msg.parts.push(MessagePart::Text {
                            text: error,
                            time_created: Some(time),
                        });
                    }
                }
            }
            ("stop", "interrupt") => {
                for message in &mut messages {
                    for part in &mut message.parts {
                        if let MessagePart::Tool { state, .. } = part
                            && state.status == ToolPartStatus::Running
                        {
                            state.status = ToolPartStatus::Unknown;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    for builder in requests.values() {
        if builder.subagent_ids.len() == 1 {
            messages[builder.index].subagent_id = builder.subagent_ids.iter().next().cloned();
        }
    }

    for msg in &mut messages {
        msg.parts = std::mem::take(&mut msg.parts)
            .into_iter()
            .filter_map(clean_part)
            .collect();
    }
    messages.retain(|msg| !msg.parts.is_empty() || msg.tokens.is_some());
    if messages.is_empty() {
        return None;
    }

    stats.message_count = messages.len();
    let dir_fallback = Path::new(directory.trim_end_matches(['/', '\\']))
        .file_name()
        .and_then(|name| name.to_str());
    let resolved_title = match (row.title.as_deref(), row.title_source.as_deref()) {
        (Some(raw), Some("manual")) => {
            title(&[Some(raw), first_user_text.as_deref(), dir_fallback])
        }
        (Some(raw), _) => {
            let cleaned_auto = clean_dim_auto_title(raw);
            let prefer_first_user =
                raw.contains("<user_request>") || raw.contains("<t3_code_instructions>");
            if prefer_first_user {
                title(&[
                    first_user_text.as_deref(),
                    cleaned_auto.as_deref(),
                    dir_fallback,
                ])
            } else {
                title(&[
                    cleaned_auto.as_deref(),
                    first_user_text.as_deref(),
                    dir_fallback,
                ])
            }
        }
        (None, _) => title(&[first_user_text.as_deref(), dir_fallback]),
    };

    let parent = row
        .leader_session_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty() && *id != row.session_id)
        .map(str::to_owned);

    Some(finish(
        db_path,
        "dim",
        row.session_id.clone(),
        resolved_title,
        directory,
        row.created_at_ms,
        updated,
        parent,
        stats,
        (!model_usage.is_empty()).then_some(model_usage),
        messages,
    ))
}

fn scan_db(
    db_path: &Path,
    pricing: &Pricing,
    selected: Option<&HashSet<String>>,
) -> Result<Vec<ParsedSession>> {
    let db = open_readonly_sqlite(db_path)
        .with_context(|| format!("opening Dim database {}", db_path.display()))?;
    db.execute_batch("BEGIN")?;
    if !table_exists(&db, "agent_sessions")? || !table_exists(&db, "timeline_events")? {
        return Ok(Vec::new());
    }
    let session_rows = load_session_rows(&db, selected)?;
    if session_rows.is_empty() {
        return Ok(Vec::new());
    }
    let providers = load_provider_names(&db)?;
    let branches = primary_branches(&db, selected)?;
    let mut events_by_session: HashMap<String, Vec<Value>> = HashMap::new();
    let sql = format!(
        "SELECT session_id, branch_id, body FROM timeline_events \
         WHERE kind IN ({RELEVANT_EVENT_KINDS_SQL}) \
         ORDER BY session_id, sequence"
    );
    let mut stmt = db.prepare(&sql)?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let session_id: String = row.get(0)?;
        if selected.is_some_and(|ids| !ids.contains(&session_id)) {
            continue;
        }
        let branch_id: String = row.get(1)?;
        let expected_branch = branches
            .get(&session_id)
            .map(String::as_str)
            .unwrap_or("main");
        if branch_id != expected_branch {
            continue;
        }
        let body: String = row.get(2)?;
        events_by_session
            .entry(session_id)
            .or_default()
            .extend(decode_row_events(&body));
    }
    let mut parsed = Vec::new();
    for session_row in &session_rows {
        let events = events_by_session
            .remove(&session_row.session_id)
            .unwrap_or_default();
        if let Some(session) = project_session(session_row, &events, &providers, db_path, pricing) {
            parsed.push(session);
        }
    }
    Ok(parsed)
}

fn fingerprint_db(
    db_path: &Path,
    selected: Option<&HashSet<String>>,
) -> Result<HashMap<String, (f64, String)>> {
    let db = open_readonly_sqlite(db_path)
        .with_context(|| format!("opening Dim database {}", db_path.display()))?;
    db.execute_batch("BEGIN")?;
    if !table_exists(&db, "agent_sessions")? || !table_exists(&db, "timeline_events")? {
        return Ok(HashMap::new());
    }
    let has_meta = table_exists(&db, "session_metadata")?;
    let has_catalog = table_exists(&db, "session_catalog")?;
    let sql = format!(
        "SELECT s.session_id, s.config, s.created_at_ms, COALESCE(s.leader_session_id, ''), \
                {meta_cols}, {catalog_cols}, \
                COALESCE(e.event_count, 0), COALESCE(e.max_seq, 0), \
                COALESCE(e.max_last_seq, 0), COALESCE(e.max_batch_end, 0), \
                COALESCE(e.body_bytes, 0) \
         FROM agent_sessions s \
         {meta_join} \
         {catalog_join} \
         LEFT JOIN ( \
             SELECT session_id, COUNT(*) AS event_count, MAX(sequence) AS max_seq, \
                    MAX(last_sequence) AS max_last_seq, MAX(batch_end) AS max_batch_end, \
                    SUM(LENGTH(body)) AS body_bytes \
             FROM timeline_events \
             WHERE kind IN ({RELEVANT_EVENT_KINDS_SQL}) \
             GROUP BY session_id \
         ) e ON e.session_id = s.session_id",
        meta_cols = if has_meta {
            "COALESCE(m.revision, 0), COALESCE(m.title, ''), COALESCE(m.title_source, '')"
        } else {
            "0, '', ''"
        },
        catalog_cols = if has_catalog {
            "COALESCE(c.updated_at_ms, s.created_at_ms), COALESCE(c.cwd, '')"
        } else {
            "s.created_at_ms, ''"
        },
        meta_join = if has_meta {
            "LEFT JOIN session_metadata m ON m.session_id = s.session_id"
        } else {
            ""
        },
        catalog_join = if has_catalog {
            "LEFT JOIN session_catalog c ON c.session_id = s.session_id"
        } else {
            ""
        },
    );
    let mut stmt = db.prepare(&sql)?;
    let mut out = HashMap::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let session_id: String = row.get(0)?;
        if selected.is_some_and(|ids| !ids.contains(&session_id)) {
            continue;
        }
        let event_count: i64 = row.get(9)?;
        if event_count <= 0 {
            continue;
        }
        let config: String = row.get(1)?;
        let created_at_ms: i64 = row.get(2)?;
        let leader: String = row.get(3)?;
        let meta_rev: i64 = row.get(4)?;
        let meta_title: String = row.get(5)?;
        let meta_src: String = row.get(6)?;
        let updated_at_ms: i64 = row.get(7)?;
        let cwd: String = row.get(8)?;
        let max_seq: i64 = row.get(10)?;
        let max_last_seq: i64 = row.get(11)?;
        let max_batch_end: i64 = row.get(12)?;
        let body_bytes: i64 = row.get(13)?;

        let mut hasher = Sha256::new();
        for field in [
            db_path.to_string_lossy().as_ref(),
            &session_id,
            &config,
            &leader,
            &meta_title,
            &meta_src,
            &cwd,
        ] {
            hasher.update((field.len() as u64).to_le_bytes());
            hasher.update(field.as_bytes());
        }
        for number in [
            created_at_ms,
            meta_rev,
            updated_at_ms,
            event_count,
            max_seq,
            max_last_seq,
            max_batch_end,
            body_bytes,
        ] {
            hasher.update(number.to_le_bytes());
        }
        let activity = (updated_at_ms.max(created_at_ms)) as f64;
        out.insert(session_id, (activity, crate::hash::hex(&hasher.finalize())));
    }
    Ok(out)
}

fn scan_impl(
    root: &Path,
    pricing: &Pricing,
    selected: Option<&HashSet<String>>,
) -> Result<Vec<ParsedSession>> {
    let mut by_id: HashMap<String, ParsedSession> = HashMap::new();
    for db_path in existing_database_paths(root)? {
        for session in scan_db(&db_path, pricing, selected)? {
            let id = session.head.reference.session_id.clone();
            let replace = match by_id.get(&id) {
                None => true,
                Some(existing) => {
                    session.head.time_updated > existing.head.time_updated
                        || (session.head.time_updated == existing.head.time_updated
                            && session.source < existing.source)
                }
            };
            if replace {
                by_id.insert(id, session);
            }
        }
    }
    let mut sessions: Vec<_> = by_id.into_values().collect();
    sessions.sort_by(|a, b| {
        b.detail
            .head
            .time_updated
            .total_cmp(&a.detail.head.time_updated)
            .then_with(|| {
                crate::locale::compare(
                    &a.detail.head.reference.session_id,
                    &b.detail.head.reference.session_id,
                )
            })
    });
    Ok(sessions)
}

pub fn scan(root: &Path, pricing: &Pricing) -> Result<Vec<ParsedSession>> {
    scan_impl(root, pricing, None)
}

pub fn scan_selected(
    root: &Path,
    pricing: &Pricing,
    selected: &HashSet<String>,
) -> Result<Vec<ParsedSession>> {
    scan_impl(root, pricing, Some(selected))
}

pub fn fingerprints(root: &Path) -> Result<HashMap<String, String>> {
    fingerprints_selected(root, None)
}

fn fingerprints_selected(
    root: &Path,
    selected: Option<&HashSet<String>>,
) -> Result<HashMap<String, String>> {
    let mut by_id: HashMap<String, (f64, String)> = HashMap::new();
    for db_path in existing_database_paths(root)? {
        for (id, (activity, hash)) in fingerprint_db(&db_path, selected)? {
            let replace = match by_id.get(&id) {
                None => true,
                Some((prev_activity, _)) => activity > *prev_activity,
            };
            if replace {
                by_id.insert(id, (activity, hash));
            }
        }
    }
    Ok(by_id
        .into_iter()
        .map(|(id, (_, hash))| (id, hash))
        .collect())
}

pub fn scan_page(
    root: &Path,
    pricing: &Pricing,
    selected: &HashSet<String>,
) -> Result<(Vec<ParsedSession>, HashMap<String, String>)> {
    let fingerprints = fingerprints_selected(root, Some(selected))?;
    let sessions = scan_selected(root, pricing, selected)?;
    Ok((sessions, fingerprints))
}

pub fn enumerate_session_keys(root: &Path) -> Result<Vec<(String, f64)>> {
    let mut by_id: HashMap<String, f64> = HashMap::new();
    for db_path in existing_database_paths(root)? {
        for (id, (activity, _)) in fingerprint_db(&db_path, None)? {
            let entry = by_id.entry(id).or_insert(activity);
            if activity > *entry {
                *entry = activity;
            }
        }
    }
    let mut keys: Vec<_> = by_id.into_iter().collect();
    keys.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| crate::locale::compare(&a.0, &b.0))
    });
    Ok(keys)
}

#[cfg(test)]
mod tests;
