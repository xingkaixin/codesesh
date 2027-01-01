use super::{ParsedSession, claudecode::common::*, jsonl::timestamp, tool_calls};
use crate::{model::*, pricing::Pricing};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::{self, File},
    path::{Path, PathBuf},
};

pub fn scan(root: &Path, data_root: &Path, pricing: &Pricing) -> Result<Vec<ParsedSession>> {
    let mut paths = Vec::new();
    if root.try_exists()? {
        for entry in walkdir::WalkDir::new(root).max_depth(2).follow_links(false) {
            let entry = entry.context("enumerating Droid sources")?;
            if entry.file_type().is_file()
                && entry.path().extension().is_some_and(|ext| ext == "jsonl")
            {
                paths.push(entry.into_path());
            }
        }
    }
    let models = custom_models(data_root);
    let mut sessions = Vec::new();
    for path in paths {
        match parse(&path, &models, pricing) {
            Err(error) if error.is::<InvalidSession>() => continue,
            result => sessions.extend(result?),
        }
    }
    Ok(sessions)
}

pub fn scan_paths(
    data_root: &Path,
    pricing: &Pricing,
    paths: &[PathBuf],
) -> Result<Vec<ParsedSession>> {
    let models = custom_models(data_root);
    let mut sessions = Vec::new();
    for path in paths.iter().collect::<BTreeSet<_>>() {
        if path.try_exists()? {
            sessions.extend(parse(path, &models, pricing)?);
        }
    }
    Ok(sessions)
}

fn custom_models(data_root: &Path) -> HashMap<String, String> {
    let settings = read_json(&data_root.join("settings.json"));
    settings["customModels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            Some((
                entry["id"].as_str()?.into(),
                entry["model"].as_str()?.into(),
            ))
        })
        .collect()
}

fn read_json(path: &Path) -> Value {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or(Value::Null)
}

fn resolve_model(raw: &str, custom_models: &HashMap<String, String>) -> Option<String> {
    let id = raw.trim();
    if id.is_empty() {
        return None;
    }
    Some(
        custom_models
            .get(id)
            .cloned()
            .unwrap_or_else(|| id.strip_prefix("custom:").unwrap_or(id).into()),
    )
}

fn model(value: &Value, custom_models: &HashMap<String, String>) -> Option<String> {
    resolve_model(value.as_str()?, custom_models)
}

fn first_str<'a>(record: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .filter_map(|key| record[*key].as_str().map(str::trim))
        .find(|value| !value.is_empty())
}

fn is_droid_header(record: &Value) -> bool {
    match record["type"].as_str() {
        Some("session_start") => true,
        Some("system") => first_str(record, &["session_id", "sessionId"]).is_some(),
        _ => false,
    }
}

fn explicit_error_flag(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        Value::String(text) => matches!(text.trim().to_ascii_lowercase().as_str(), "true" | "1"),
        _ => false,
    }
}

fn nonzero_exit_code(value: &Value) -> bool {
    if let Some(code) = value.as_i64() {
        return code != 0;
    }
    if let Some(code) = value.as_u64() {
        return code != 0;
    }
    if let Some(code) = value.as_f64() {
        return code.is_finite()
            && code.fract() == 0.0
            && code != 0.0
            && code.abs() <= 9_007_199_254_740_991.0;
    }
    false
}

fn tool_result_is_error(record: &Value) -> bool {
    let nested = record.get("value").or_else(|| record.get("content"));
    let flag = record
        .get("isError")
        .or_else(|| record.get("is_error"))
        .or_else(|| nested.and_then(|v| v.get("isError").or_else(|| v.get("is_error"))));
    if flag.is_some_and(explicit_error_flag) {
        return true;
    }
    let exit_code = nested
        .and_then(|v| v.get("exitCode").or_else(|| v.get("exit_code")))
        .or_else(|| record.get("exitCode").or_else(|| record.get("exit_code")));
    exit_code.is_some_and(nonzero_exit_code)
}

#[derive(Clone, Copy, Default)]
struct TokenTotals {
    input: f64,
    output: f64,
    reasoning: f64,
    cache_read: f64,
    cache_create: f64,
}

impl TokenTotals {
    fn total(&self) -> f64 {
        self.input + self.output
    }

    fn is_positive(&self) -> bool {
        self.total() > 0.0
    }

    fn add(&mut self, other: Self) {
        self.input += other.input;
        self.output += other.output;
        self.reasoning += other.reasoning;
        self.cache_read += other.cache_read;
        self.cache_create += other.cache_create;
    }

    fn to_message_tokens(self) -> MessageTokens {
        let reasoning = self.reasoning.min(self.output);
        MessageTokens {
            input: Some(self.input),
            output: Some((self.output - reasoning).max(0.0)),
            reasoning: (reasoning > 0.0).then_some(reasoning),
            cache_read: (self.cache_read > 0.0).then_some(self.cache_read),
            cache_create: (self.cache_create > 0.0).then_some(self.cache_create),
            ..Default::default()
        }
    }
}

fn token_totals(usage: &Value) -> TokenTotals {
    let count = |key: &str| {
        usage[key]
            .as_f64()
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(0.0)
    };
    let read = count("cacheReadTokens");
    let create = count("cacheCreationTokens");
    let input = count("inputTokens") + read + create;
    let output = count("outputTokens");
    // Droid counts thinking inside outputTokens: OpenAI reasoning, Gemini thoughts, or an estimate.
    let reasoning = count("thinkingTokens").min(output);
    TokenTotals {
        input,
        output,
        reasoning,
        cache_read: read,
        cache_create: create,
    }
}

fn output(value: &Value, time: f64) -> Vec<MessagePart> {
    match value {
        Value::String(value) => text_part(value, time).into_iter().collect(),
        Value::Array(items) => items
            .iter()
            .filter_map(|item| {
                let raw = item
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| text(&item["text"]));
                text_part(&raw, time)
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn output_value(value: &Value, time: f64) -> Result<Value> {
    match value {
        Value::String(_) | Value::Array(_) => Ok(serde_json::to_value(output(value, time))?),
        Value::Object(_) => Ok(value.clone()),
        Value::Null => Ok(json!([])),
        other => Ok(serde_json::to_value(
            text_part(&other.to_string(), time)
                .into_iter()
                .collect::<Vec<_>>(),
        )?),
    }
}

fn settle_tool_result(
    tools: &tool_calls::ToolCalls,
    messages: &mut [Message],
    call_id: &str,
    is_error: bool,
    payload: &Value,
    time: f64,
) -> Result<()> {
    if let Some(state) = tool_calls::pending(tools, messages, call_id) {
        state.output = Some(output_value(payload, time)?);
        state.status = if is_error {
            ToolPartStatus::Error
        } else {
            ToolPartStatus::Completed
        };
    }
    Ok(())
}

fn parse(
    path: &Path,
    custom_models: &HashMap<String, String>,
    pricing: &Pricing,
) -> Result<Option<ParsedSession>> {
    let file = File::open(path).with_context(|| format!("reading {}", path.display()))?;
    let mut lines = super::jsonl::JsonLines::new(file);
    let start = lines
        .next_line()?
        .and_then(|line| serde_json::from_str::<Value>(line).ok())
        .filter(is_droid_header)
        .ok_or(InvalidSession("missing Droid session header"))?;
    let id = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut messages = Vec::<Message>::new();
    let mut tools = tool_calls::ToolCalls::new();
    let mut turn_figures = BTreeMap::<Option<String>, TokenTotals>::new();
    while let Some(line) = lines.next_line()? {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        match record["type"].as_str() {
            Some("agent_turn_figures") => {
                // Ignore figures.childTokenUsage so subagent transcripts are never double-counted.
                let token_usage = &record["figures"]["tokenUsage"];
                let mut by_model_positive = false;
                if let Some(by_model) = token_usage["byModel"].as_object() {
                    for (raw_model, entry) in by_model {
                        if !entry.is_object() {
                            continue;
                        }
                        let totals = token_totals(entry);
                        if totals.is_positive() {
                            let key = resolve_model(raw_model, custom_models);
                            turn_figures.entry(key).or_default().add(totals);
                            by_model_positive = true;
                        }
                    }
                }
                if !by_model_positive {
                    let totals = token_totals(token_usage);
                    if totals.is_positive() {
                        turn_figures.entry(None).or_default().add(totals);
                    }
                }
            }
            Some("tool_call" | "toolCall") => {
                let Some(tool) = first_str(&record, &["toolName", "tool_name", "name"]) else {
                    continue;
                };
                let call = first_str(&record, &["toolCallId", "tool_call_id", "toolCallID", "id"])
                    .unwrap_or_default()
                    .to_owned();
                let time = timestamp(&record);
                let input = record
                    .get("parameters")
                    .or_else(|| record.get("input"))
                    .or_else(|| record.get("arguments"))
                    .filter(|value| !value.is_null())
                    .cloned()
                    .unwrap_or(json!({}));
                let part = MessagePart::Tool {
                    title: Some(format!("Tool: {tool}")),
                    tool: tool.to_owned(),
                    call_id: (!call.is_empty()).then_some(call.clone()),
                    time_created: Some(time),
                    state: Box::new(ToolState {
                        status: ToolPartStatus::Running,
                        input: Some(input),
                        output: None,
                        error: None,
                        metadata: None,
                    }),
                };
                let at = if let Some(last) =
                    messages.last_mut().filter(|m| m.role == Role::Assistant)
                {
                    let part_idx = last.parts.len();
                    last.parts.push(part);
                    (messages.len() - 1, part_idx)
                } else {
                    let msg_idx = messages.len();
                    let mut msg = message(text(&record["id"]), Role::Assistant, time, vec![part]);
                    msg.cost = None;
                    msg.agent = Some("droid".into());
                    messages.push(msg);
                    (msg_idx, 0)
                };
                if !call.is_empty() {
                    tool_calls::register(&mut tools, &mut messages, &call, at);
                }
            }
            Some("tool_result" | "toolResult") => {
                let Some(call_id) = first_str(
                    &record,
                    &[
                        "toolCallId",
                        "tool_call_id",
                        "toolCallID",
                        "tool_use_id",
                        "id",
                    ],
                ) else {
                    continue;
                };
                let time = timestamp(&record);
                let payload = record
                    .get("value")
                    .or_else(|| record.get("content"))
                    .or_else(|| record.get("output"))
                    .unwrap_or(&Value::Null);
                settle_tool_result(
                    &tools,
                    &mut messages,
                    call_id,
                    tool_result_is_error(&record),
                    payload,
                    time,
                )?;
            }
            Some("message") => {
                let raw = if record["message"].is_object() {
                    &record["message"]
                } else {
                    &record
                };
                if raw["visibility"] == "llm_only" {
                    continue;
                }
                let Some(role_name) = raw["role"]
                    .as_str()
                    .map(|role| role.trim().to_ascii_lowercase())
                else {
                    continue;
                };
                let time = timestamp(&record);
                let content = raw
                    .get("content")
                    .filter(|value| !value.is_null())
                    .unwrap_or(&raw["text"]);
                let blocks = content.as_array().map(Vec::as_slice).unwrap_or_default();
                if matches!(role_name.as_str(), "toolresult" | "tool_result" | "tool") {
                    let mut settled_block = false;
                    for block in blocks {
                        if matches!(block["type"].as_str(), Some("tool_result" | "toolResult")) {
                            let call_id = first_str(
                                block,
                                &["tool_use_id", "toolCallId", "tool_call_id", "toolCallID"],
                            )
                            .unwrap_or_default();
                            let payload = block
                                .get("content")
                                .or_else(|| block.get("value"))
                                .unwrap_or(&Value::Null);
                            settle_tool_result(
                                &tools,
                                &mut messages,
                                call_id,
                                tool_result_is_error(block),
                                payload,
                                time,
                            )?;
                            settled_block = true;
                        }
                    }
                    if !settled_block
                        && let Some(call_id) = first_str(
                            raw,
                            &["tool_use_id", "toolCallId", "tool_call_id", "toolCallID"],
                        )
                        .or_else(|| {
                            first_str(
                                &record,
                                &["tool_use_id", "toolCallId", "tool_call_id", "toolCallID"],
                            )
                        })
                    {
                        let payload = raw
                            .get("content")
                            .or_else(|| raw.get("value"))
                            .or_else(|| raw.get("output"))
                            .or_else(|| raw.get("text"))
                            .unwrap_or(&Value::Null);
                        settle_tool_result(
                            &tools,
                            &mut messages,
                            call_id,
                            tool_result_is_error(raw) || tool_result_is_error(&record),
                            payload,
                            time,
                        )?;
                    }
                    continue;
                }
                if matches!(role_name.as_str(), "system" | "developer") {
                    continue;
                }
                let mut parts: Vec<_> = content
                    .as_str()
                    .and_then(|value| text_part(value, time))
                    .into_iter()
                    .collect();
                let role = match role_name.as_str() {
                    "assistant" => {
                        for block in blocks {
                            match block["type"].as_str() {
                                Some("text") => {
                                    parts.extend(text_part(&text(&block["text"]), time))
                                }
                                Some("thinking" | "reasoning") => {
                                    let thinking = block
                                        .get("thinking")
                                        .filter(|value| !value.is_null())
                                        .unwrap_or(&block["text"]);
                                    let text = clean(&text(thinking));
                                    if !text.is_empty() {
                                        parts.push(MessagePart::Reasoning {
                                            text,
                                            time_created: Some(time),
                                        });
                                    }
                                }
                                Some("tool_use" | "toolCall" | "tool_call") => {
                                    let tool = first_str(block, &["name", "toolName", "tool_name"])
                                        .map(str::to_owned)
                                        .unwrap_or_else(|| text(&block["name"]));
                                    let call = first_str(
                                        block,
                                        &["id", "toolCallId", "tool_call_id", "toolCallID"],
                                    )
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| text(&block["id"]));
                                    let at = (messages.len(), parts.len());
                                    if !call.is_empty() {
                                        tool_calls::register(&mut tools, &mut messages, &call, at);
                                    }
                                    parts.push(MessagePart::Tool {
                                        title: Some(format!("Tool: {tool}")),
                                        tool,
                                        call_id: (!call.is_empty()).then_some(call),
                                        time_created: Some(time),
                                        state: Box::new(ToolState {
                                            status: ToolPartStatus::Running,
                                            input: Some(
                                                block
                                                    .get("input")
                                                    .or_else(|| block.get("arguments"))
                                                    .or_else(|| block.get("parameters"))
                                                    .filter(|value| !value.is_null())
                                                    .cloned()
                                                    .unwrap_or(json!({})),
                                            ),
                                            output: None,
                                            error: None,
                                            metadata: None,
                                        }),
                                    });
                                }
                                _ => {}
                            }
                        }
                        Role::Assistant
                    }
                    "user" => {
                        for block in blocks {
                            match block["type"].as_str() {
                                Some("text") => {
                                    parts.extend(text_part(&text(&block["text"]), time))
                                }
                                Some("tool_result" | "toolResult") => {
                                    let id = first_str(
                                        block,
                                        &[
                                            "tool_use_id",
                                            "toolCallId",
                                            "tool_call_id",
                                            "toolCallID",
                                        ],
                                    )
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| text(&block["tool_use_id"]));
                                    let payload = block
                                        .get("content")
                                        .or_else(|| block.get("value"))
                                        .unwrap_or(&Value::Null);
                                    settle_tool_result(
                                        &tools,
                                        &mut messages,
                                        &id,
                                        tool_result_is_error(block),
                                        payload,
                                        time,
                                    )?;
                                }
                                _ => {}
                            }
                        }
                        Role::User
                    }
                    _ => continue,
                };
                if parts.is_empty() {
                    continue;
                }
                let mut message = message(text(&record["id"]), role, time, parts);
                message.cost = None;
                if message.role == Role::Assistant {
                    message.agent = Some("droid".into());
                }
                messages.push(message);
            }
            _ => {}
        }
    }
    finish_messages(&mut messages);
    if messages.is_empty() {
        return Ok(None);
    }

    let settings = read_json(&path.with_extension("settings.json"));
    let settings_usage = token_totals(&settings["tokenUsage"]);
    let settings_model = model(&settings["model"], custom_models);
    // Prefer verified session totals in .settings.json when present to avoid double-counting.
    let usage_by_model = if settings_usage.is_positive() {
        BTreeMap::from([(settings_model, settings_usage)])
    } else {
        let mut merged = BTreeMap::<Option<String>, TokenTotals>::new();
        for (model_name, totals) in turn_figures {
            let key = model_name.or_else(|| settings_model.clone());
            merged.entry(key).or_default().add(totals);
        }
        merged
    };

    let mut total = TokenTotals::default();
    let mut stats = SessionStats {
        message_count: messages.len(),
        ..Default::default()
    };
    let mut models = BTreeMap::new();
    let mut any_estimated = false;
    for (model_name, totals) in usage_by_model {
        if !totals.is_positive() {
            continue;
        }
        total.add(totals);
        let tokens = totals.to_message_tokens();
        if let Some(estimated) = pricing.estimate_aggregate_tracked(
            model_name.as_deref(),
            &tokens,
            0.0,
            &mut stats.cost_inputs,
        ) {
            stats.total_cost += estimated;
            any_estimated = true;
        }
        if let Some(model_name) = model_name {
            *models.entry(model_name).or_default() += totals.total();
        }
    }
    stats.total_input_tokens = total.input;
    stats.total_output_tokens = total.output;
    stats.total_cache_read_tokens = (total.cache_read > 0.0).then_some(total.cache_read);
    stats.total_cache_create_tokens = (total.cache_create > 0.0).then_some(total.cache_create);
    stats.cost_source = any_estimated.then_some(CostSource::Estimated);

    let directory = first_str(
        &start,
        &["lastCwd", "cwd", "workingDirectory", "working_directory"],
    )
    .unwrap_or_default()
    .to_owned();
    let session_title = first_str(&start, &["sessionTitle", "title"])
        .filter(|value| *value != "New Session")
        .and_then(title)
        .or_else(|| {
            messages
                .iter()
                .filter(|message| message.role == Role::User)
                .flat_map(|message| &message.parts)
                .find_map(|part| match part {
                    MessagePart::Text { text, .. } => title(text),
                    _ => None,
                })
        })
        .or_else(|| title(&Path::new(&directory).file_name()?.to_string_lossy()))
        .unwrap_or_else(|| "Untitled Session".into());
    let parent = first_str(&start, &["callingSessionId", "parent"])
        .filter(|parent| *parent != id)
        .map(|parent| SessionReference {
            source_node_id: crate::model::local_source_node_id(),
            agent_name: "droid".into(),
            session_id: parent.into(),
        });
    let created = messages[0].time_created;
    let updated = messages.last().unwrap().time_created.max(created);
    let mut detail = detail(
        SessionReference {
            source_node_id: crate::model::local_source_node_id(),
            agent_name: "droid".into(),
            session_id: id,
        },
        directory,
        session_title,
        created,
        updated,
        messages,
        models,
    );
    detail.head.stats = stats;
    detail.head.parent_reference = parent;
    Ok(Some(ParsedSession {
        source: path.to_owned(),
        head: detail.head.clone(),
        detail,
    }))
}

#[cfg(test)]
mod tests;
