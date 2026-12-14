use super::{
    clean, clean_in_place, content, exec, message, patch, rollout, tool_events, usage::Usage,
};
use crate::{
    agents::{file_activity, jsonl::timestamp, tool_calls},
    model::*,
    pricing::Pricing,
    projects::path_identity,
};
use anyhow::Result;
use regex::Regex;
use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value, value::RawValue};
use std::{borrow::Cow, collections::HashMap, fmt, path::Path, sync::LazyLock};

#[derive(Clone)]
pub(super) struct Parser {
    id: String,
    directory: String,
    recorded_git_remotes: Vec<String>,
    created: f64,
    parent: Option<String>,
    updated: f64,
    messages: Vec<Message>,
    model: Option<String>,
    service_tier: Option<String>,
    usage: Usage,
    head_usage: Usage,
    head_model: Option<String>,
    message_count: usize,
    message_title: Option<String>,
    replayed_title: Option<String>,
    forked: bool,
    subagent_history_start: Option<usize>,
    current: Option<usize>,
    pending_plan: Option<(String, f64)>,
    latest_text: Option<usize>,
    tools: HashMap<String, (usize, usize)>,
    tool_events: tool_events::ToolEvents,
    has_record: bool,
    next_index: usize,
}

impl Parser {
    pub(super) fn new(path: &Path, physical: &Path, first_line: &str) -> Result<Option<Self>> {
        let Ok(first) = serde_json::from_str::<Value>(first_line) else {
            return Ok(None);
        };
        let logical = rollout::logical_path(path);
        let filename = logical.file_stem().unwrap_or_default().to_string_lossy();
        let pieces = filename.split('-').collect::<Vec<_>>();
        let id = pieces[pieces.len().saturating_sub(5)..].join("-");
        let created = timestamp(&first).max(timestamp(&first["payload"]));
        let created = if created > 0.0 {
            created
        } else {
            crate::time::file_mtime_ms(physical)?
        };
        let recorded_git_remotes = if first["type"] == "session_meta" {
            // Forked rollouts replay parent session_meta later, and MetaPayload ignores payload.git.
            first["payload"]["git"]["repository_url"]
                .as_str()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|value| vec![value.to_owned()])
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        Ok(Some(Self {
            id,
            directory: first["payload"]["cwd"].as_str().unwrap_or("").to_owned(),
            recorded_git_remotes,
            created,
            parent: (first["payload"]["thread_source"] == "subagent")
                .then(|| first["payload"]["parent_thread_id"].as_str())
                .flatten()
                .map(str::to_owned),
            updated: created,
            messages: Vec::new(),
            model: None,
            service_tier: None,
            usage: Usage::new(&first["payload"]),
            head_usage: Usage::new(&first["payload"]),
            head_model: None,
            message_count: 0,
            message_title: None,
            replayed_title: None,
            forked: first["payload"]["forked_from_id"]
                .as_str()
                .is_some_and(|id| !id.is_empty()),
            subagent_history_start: first["payload"]["subagent_history_start_ordinal"]
                .as_u64()
                .and_then(|ordinal| usize::try_from(ordinal).ok()),
            current: None,
            pending_plan: None,
            latest_text: None,
            tools: HashMap::new(),
            tool_events: Default::default(),
            has_record: false,
            next_index: 0,
        }))
    }

    pub(super) fn feed(&mut self, line: &str, pricing: &Pricing) {
        let Self {
            updated,
            messages,
            model,
            service_tier,
            usage,
            head_usage,
            head_model,
            message_count,
            message_title,
            replayed_title,
            forked,
            subagent_history_start,
            current,
            pending_plan,
            latest_text,
            tools,
            tool_events,
            has_record,
            next_index,
            ..
        } = self;
        let line_index = *next_index;
        *next_index += 1;
        let Ok(record) = serde_json::from_str::<CodexLine<'_>>(line) else {
            return;
        };
        let CodexLine::Object {
            kind,
            time: record_time,
            payload,
        } = record
        else {
            *has_record = true;
            return;
        };
        let kind = kind.as_deref().unwrap_or("");
        if is_internal_kind(kind) {
            return;
        }
        match payload {
            ParsedPayload::Meta(meta) => {
                if meta.kind.as_deref().is_some_and(is_internal_kind) {
                    return;
                }
                *has_record = true;
                match kind {
                    "session_meta" | "turn_context" => {
                        if let Some(name) = meta.model.as_deref().filter(|s| !s.trim().is_empty()) {
                            *model = Some(name.trim().to_owned());
                            *head_model = model.clone();
                        }
                        if kind == "turn_context" {
                            usage.turn_id(meta.turn_id.as_deref());
                            head_usage.turn_id(meta.turn_id.as_deref());
                        }
                    }
                    "compacted" => {
                        let tier = service_tier.as_deref();
                        usage.compacted_id(
                            meta.compaction_response_id.as_deref(),
                            model.as_deref(),
                            tier,
                            pricing,
                            messages,
                        );
                        head_usage.compacted_id(
                            meta.compaction_response_id.as_deref(),
                            head_model.as_deref(),
                            tier,
                            pricing,
                            &mut [],
                        );
                    }
                    _ => {}
                }
            }
            ParsedPayload::Event(event) => {
                let payload_kind = event.kind.as_deref().unwrap_or("");
                if is_internal_kind(payload_kind) {
                    return;
                }
                *has_record = true;
                let time = record_time.max(event.time);
                if matches!(
                    payload_kind,
                    "task_started"
                        | "task_complete"
                        | "turn_aborted"
                        | "token_count"
                        | "item_completed"
                        | "user_message"
                        | "agent_message"
                        | "agent_reasoning"
                ) {
                    *updated = updated.max(time);
                }
                match payload_kind {
                    "thread_settings_applied" => {
                        if let Some(tier) = event.service_tier {
                            *service_tier = Some(tier.into_owned());
                        }
                        if let Some(name) = event.model.as_deref().filter(|s| !s.trim().is_empty())
                        {
                            *model = Some(name.trim().to_owned());
                            *head_model = model.clone();
                        }
                    }
                    "token_count" => {
                        let tier = service_tier.as_deref();
                        usage.consume_counts(
                            event.token_total,
                            event.token_last,
                            model.as_deref(),
                            tier,
                            pricing,
                            messages,
                        );
                        head_usage.consume_counts(
                            event.token_total,
                            event.token_last,
                            head_model.as_deref(),
                            tier,
                            pricing,
                            &mut [],
                        );
                    }
                    "item_completed" => {
                        if let Some(item) = event.item
                            && let Some(part) = tool_events.complete(&item, messages, tools, time)
                        {
                            let position =
                                tool_part(messages, latest_text.or(*current), part, time, model);
                            *current = Some(position.0);
                        }
                    }
                    _ => {}
                }
            }
            ParsedPayload::TokenUsage(payload) => {
                if payload["type"].as_str().is_some_and(is_internal_kind) {
                    return;
                }
                *has_record = true;
                let time = record_time.max(timestamp(&payload));
                *updated = updated.max(time);
                usage.record(&payload);
                head_usage.record(&payload);
            }
            ParsedPayload::Response(mut payload) => {
                if payload["type"].as_str().is_some_and(is_internal_kind) {
                    return;
                }
                *has_record = true;
                let time = record_time.max(timestamp(&payload));
                let payload_type = payload["type"].as_str().unwrap_or("");
                let activity = match payload_type {
                    "message" => matches!(payload["role"].as_str(), Some("user" | "assistant")),
                    "agent_message"
                    | "reasoning"
                    | "function_call"
                    | "function_call_output"
                    | "custom_tool_call"
                    | "custom_tool_call_output" => true,
                    _ => false,
                };
                if activity {
                    *updated = updated.max(time);
                }
                if matches!(
                    payload_type,
                    "message" | "function_call" | "function_call_output"
                ) {
                    *message_count += 1;
                }
                if let Some(name) = payload["info"]
                    .get("model")
                    .unwrap_or(&payload["model"])
                    .as_str()
                    .filter(|name| !name.trim().is_empty())
                {
                    *head_model = Some(name.trim().into());
                }
                let replaying_history = usage.is_replaying()
                    || subagent_history_start.is_some_and(|start| line_index < start);
                match payload_type {
                    "message" => {
                        let role = payload["role"].as_str().unwrap_or("");
                        if !matches!(role, "user" | "assistant") {
                            return;
                        }
                        let full_text = content(&payload, role == "assistant");
                        let full_text = if role == "user" {
                            tool_events::record_question_reply(&full_text, messages, tools)
                                .unwrap_or(full_text)
                        } else {
                            full_text
                        };
                        let text = if role == "assistant" {
                            if full_text.contains("<proposed_plan>") {
                                static PLAN: LazyLock<Regex> = LazyLock::new(|| {
                                    Regex::new(r"(?s)<proposed_plan>\s*(.*?)\s*</proposed_plan>")
                                        .unwrap()
                                });
                                if let Some(captures) = PLAN.captures(&full_text) {
                                    *pending_plan = Some((captures[1].trim().into(), time));
                                }
                                clean(&PLAN.replace(&full_text, ""))
                            } else {
                                clean(&full_text)
                            }
                        } else {
                            clean(&full_text)
                        };
                        if text.trim().is_empty() || (role == "user" && developer_message(&text)) {
                            return;
                        }
                        if role == "user"
                            && !text.trim_start().starts_with("PLEASE IMPLEMENT THIS PLAN")
                            && text.contains("<subagent_notification>")
                        {
                            static NOTIFICATION: LazyLock<Regex> = LazyLock::new(|| {
                                Regex::new(
                                    r"(?s)<subagent_notification>\s*(.*?)\s*</subagent_notification>",
                                )
                                .unwrap()
                            });
                            if let Some(captures) = NOTIFICATION.captures(&text)
                                && let Ok(Value::Object(notification)) =
                                    serde_json::from_str::<Value>(&captures[1])
                            {
                                let nickname = notification
                                    .get("nickname")
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                let completed = notification
                                    .get("completed")
                                    .and_then(Value::as_str)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| format!("Subagent {nickname} completed"));
                                let mut notification_message = message(
                                    Role::Assistant,
                                    MessagePart::Text {
                                        text: completed,
                                        time_created: Some(time),
                                    },
                                    time,
                                    None,
                                );
                                notification_message.subagent_id = notification
                                    .get("agent_id")
                                    .and_then(Value::as_str)
                                    .filter(|id| !id.is_empty())
                                    .map(str::to_owned);
                                notification_message.nickname =
                                    (!nickname.is_empty()).then(|| nickname.to_owned());
                                messages.push(notification_message);
                                *current = None;
                                *latest_text = None;
                                return;
                            }
                        }
                        if role == "user" {
                            if replaying_history {
                                if line_index < 20 && replayed_title.is_none() {
                                    *replayed_title = title(&text);
                                }
                            } else if (*forked || line_index < 20) && message_title.is_none() {
                                *message_title = title(&text);
                            }
                        }
                        let implements =
                            text.trim_start().starts_with("PLEASE IMPLEMENT THIS PLAN");
                        let part = MessagePart::Text {
                            text,
                            time_created: Some(time),
                        };
                        if role == "user" {
                            if let Some(plan) = pending_plan.take() {
                                let status = if implements {
                                    PlanApprovalStatus::Success
                                } else {
                                    PlanApprovalStatus::Pending
                                };
                                attach_plan(messages, *current, plan, status, model.clone());
                            }
                            tool_events.clear_turn();
                            messages.push(message(Role::User, part, time, None));
                            *current = None;
                            *latest_text = None;
                        } else {
                            let target = assistant_part(
                                messages,
                                *current,
                                *latest_text,
                                part,
                                time,
                                model.clone(),
                            );
                            *current = Some(target);
                            *latest_text = Some(target);
                        }
                    }
                    "agent_message" => {
                        let Some(text) = extract_agent_message_text(&payload) else {
                            return;
                        };
                        let author = payload["author"].as_str().unwrap_or("").trim();
                        if *forked && !replaying_history && message_title.is_none() {
                            *message_title = title(&text);
                        }
                        let mut agent_msg = message(
                            Role::Assistant,
                            MessagePart::Text {
                                text,
                                time_created: Some(time),
                            },
                            time,
                            None,
                        );
                        agent_msg.automated = Some(true);
                        agent_msg.nickname = agent_nickname(author);
                        agent_msg.subagent_id = tool_events.subagent_id(author);
                        messages.push(agent_msg);
                        *current = None;
                        *latest_text = None;
                    }
                    "reasoning" => {
                        *pending_plan = None;
                        let text = payload["summary"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|item| item["type"] == "summary_text")
                            .filter_map(|item| item["text"].as_str())
                            .filter(|text| !text.trim().is_empty())
                            .collect::<Vec<_>>()
                            .join("\n");
                        let text = clean(&text);
                        if !text.trim().is_empty() {
                            *current = Some(assistant_part(
                                messages,
                                *current,
                                *latest_text,
                                MessagePart::Reasoning {
                                    text,
                                    time_created: Some(time),
                                },
                                time,
                                model.clone(),
                            ));
                            *latest_text = None;
                        }
                    }
                    "function_call" | "custom_tool_call" => {
                        *pending_plan = None;
                        let is_custom = payload_type == "custom_tool_call";
                        let name = payload["name"].as_str().unwrap_or("").trim().to_owned();
                        if name.is_empty() {
                            return;
                        }
                        let call_id = payload["call_id"].as_str().unwrap_or("").trim().to_owned();
                        let is_exec = name == "exec" && is_custom;
                        let decoded = if is_exec {
                            exec::decode(&payload["input"])
                        } else {
                            Vec::new()
                        };
                        let has_decoded = !decoded.is_empty();
                        let output_target = exec::output_target(&decoded);
                        let calls = if decoded.is_empty() {
                            let namespace = payload["namespace"]
                                .as_str()
                                .unwrap_or("")
                                .trim()
                                .to_owned();
                            let input = if is_custom {
                                if name == "apply_patch" {
                                    patch::parse(&payload["input"])
                                } else {
                                    payload["input"].take()
                                }
                            } else if let Some(parsed) = payload["arguments"]
                                .as_str()
                                .and_then(|text| serde_json::from_str(text).ok())
                            {
                                parsed
                            } else {
                                payload["arguments"].take()
                            };
                            vec![(name, namespace, input, call_id.clone())]
                        } else {
                            decoded
                                .into_iter()
                                .enumerate()
                                .map(|(index, call)| {
                                    let (name, namespace) = exec::split_tool_name(&call.name);
                                    let input = if name == "apply_patch" {
                                        patch::parse(&Value::String(
                                            exec::patch_text(&call.args).into(),
                                        ))
                                    } else {
                                        call.args
                                    };
                                    (
                                        name.to_owned(),
                                        namespace.unwrap_or("").to_owned(),
                                        input,
                                        if Some(index) == output_target {
                                            call_id.clone()
                                        } else {
                                            format!("{call_id}#{index}")
                                        },
                                    )
                                })
                                .collect()
                        };
                        let mut positions = Vec::with_capacity(calls.len());
                        for (name, namespace, input, call_id) in calls {
                            if !is_custom
                                && name == "wait"
                                && namespace.is_empty()
                                && let Some(cell_id) = wait_cell_id(&input)
                            {
                                tool_events.register_wait(&call_id, cell_id);
                            }
                            let (tool, metadata) = tool_identity(&name, &namespace);
                            let part = MessagePart::Tool {
                                title: Some(format!("Tool: {tool}")),
                                tool,
                                call_id: Some(call_id.clone()),
                                state: Box::new(ToolState {
                                    status: ToolPartStatus::Running,
                                    input: Some(clean_value(input)),
                                    output: Some(Value::Null),
                                    error: None,
                                    metadata,
                                }),
                                time_created: Some(time),
                            };
                            let position =
                                tool_part(messages, latest_text.or(*current), part, time, model);
                            tool_events.register(&namespace, &name, position);
                            tool_calls::register(tools, messages, &call_id, position);
                            positions.push(position);
                            *current = Some(position.0);
                        }
                        if is_exec && let Some(&first_pos) = positions.first() {
                            if has_decoded {
                                tool_events.start_exec(call_id, first_pos.0, None, positions);
                            } else {
                                tool_events.start_exec(
                                    call_id,
                                    first_pos.0,
                                    Some(first_pos.1),
                                    Vec::new(),
                                );
                            }
                        }
                    }
                    "web_search_call" | "tool_search_call" | "image_generation_call" => {
                        *pending_plan = None;
                        let call_id = payload["call_id"].as_str().map(str::to_owned);
                        let (tool, input) = match payload_type {
                            "web_search_call" => ("web_search", payload["action"].take()),
                            "tool_search_call" => ("tool_search", payload["arguments"].take()),
                            _ => (
                                "image_generation",
                                serde_json::json!({"revised_prompt": payload["revised_prompt"].take()}),
                            ),
                        };
                        let part = MessagePart::Tool {
                            title: Some(format!("Tool: {tool}")),
                            tool: tool.into(),
                            call_id: call_id.clone(),
                            state: Box::new(ToolState {
                                // Only tool search records its result in a later item.
                                status: if tool == "tool_search" {
                                    ToolPartStatus::Running
                                } else {
                                    ToolPartStatus::Completed
                                },
                                input: Some(clean_value(input)),
                                output: Some(Value::Null),
                                error: None,
                                metadata: None,
                            }),
                            time_created: Some(time),
                        };
                        let position =
                            tool_part(messages, latest_text.or(*current), part, time, model);
                        if let Some(call_id) = call_id {
                            tool_calls::register(tools, messages, &call_id, position);
                        }
                        *current = Some(position.0);
                    }
                    "tool_search_output" => {
                        let found = payload["tools"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|tool| {
                                let name = tool["name"].as_str().unwrap_or("");
                                let nested = tool["tools"]
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .filter_map(|tool| tool["name"].as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                if nested.is_empty() {
                                    name.to_owned()
                                } else {
                                    format!("{name}: {nested}")
                                }
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        if let Some(state) = tool_calls::pending(
                            tools,
                            messages,
                            payload["call_id"].as_str().unwrap_or(""),
                        ) {
                            state.output = Some(
                                serde_json::json!([{ "type": "text", "text": found, "time_created": time }]),
                            );
                            state.status = ToolPartStatus::Completed;
                        }
                    }
                    "function_call_output" | "custom_tool_call_output" => {
                        let is_custom = payload_type == "custom_tool_call_output";
                        let call_id = payload["call_id"].as_str().unwrap_or("").to_owned();
                        if is_custom {
                            let (output, status) = exec::output(&payload["output"], time);
                            let output = clean_value(output);
                            let cell_id = exec::running_cell_id(&payload["output"]);
                            tool_events.finish_exec(&call_id, &output, status, cell_id, messages);
                            if let Some(state) = tool_calls::pending(tools, messages, &call_id) {
                                state.error =
                                    (status == ToolPartStatus::Error).then(|| output.clone());
                                state.output = Some(output);
                                state.status = status;
                            } else if let Some(&(msg_idx, part_idx)) = tools.get(&call_id)
                                && let Some(MessagePart::Tool { tool, state, .. }) = messages
                                    .get_mut(msg_idx)
                                    .and_then(|m| m.parts.get_mut(part_idx))
                                && tool == "view_image"
                                && state.output.as_ref().is_none_or(Value::is_null)
                                && output.as_array().is_some_and(|items| !items.is_empty())
                            {
                                state.output = Some(output.clone());
                                if status == ToolPartStatus::Error {
                                    state.status = ToolPartStatus::Error;
                                    state.error = Some(output);
                                }
                            }
                            if status != ToolPartStatus::Running {
                                settle_exec_calls(tools, messages, &call_id, status);
                            }
                            return;
                        }
                        if let Some(cell_id) = tool_events.take_wait_cell(&call_id) {
                            let (output, script_status) = exec::output(&payload["output"], time);
                            let output = clean_value(output);
                            let wait_status = if script_status == ToolPartStatus::Error {
                                ToolPartStatus::Error
                            } else {
                                ToolPartStatus::Completed
                            };
                            if let Some(state) = tool_calls::pending(tools, messages, &call_id) {
                                state.error =
                                    (wait_status == ToolPartStatus::Error).then(|| output.clone());
                                state.output = Some(output.clone());
                                state.status = wait_status;
                            }
                            if script_status == ToolPartStatus::Running {
                                tool_events.note_wait_yield(&cell_id, &output, messages);
                            } else {
                                tool_events.settle_cell(
                                    &cell_id,
                                    script_status,
                                    &output,
                                    messages,
                                    tools,
                                );
                            }
                            return;
                        }
                        if payload["output"].as_array().is_some_and(|items| {
                            items.iter().any(|item| item["type"] == "input_image")
                        }) {
                            let (output, status) = exec::output(&payload["output"], time);
                            let output = clean_value(output);
                            if let Some(state) = tool_calls::pending(tools, messages, &call_id) {
                                state.error =
                                    (status == ToolPartStatus::Error).then(|| output.clone());
                                state.output = Some(output);
                                state.status = status;
                            } else if let Some(&(msg_idx, part_idx)) = tools.get(&call_id)
                                && let Some(MessagePart::Tool { tool, state, .. }) = messages
                                    .get_mut(msg_idx)
                                    .and_then(|m| m.parts.get_mut(part_idx))
                                && tool == "view_image"
                                && state.output.as_ref().is_none_or(Value::is_null)
                                && output.as_array().is_some_and(|items| !items.is_empty())
                            {
                                state.output = Some(output);
                            }
                            return;
                        }
                        let raw_output = match payload["output"].take() {
                            Value::String(s) => s,
                            Value::Array(items) => items
                                .iter()
                                .filter_map(|item| item.as_str().or_else(|| item["text"].as_str()))
                                .collect::<Vec<_>>()
                                .join(""),
                            _ => String::new(),
                        };
                        let output = if raw_output.starts_with("Script ") {
                            static ENVELOPE: LazyLock<Regex> = LazyLock::new(|| {
                                Regex::new(
                                    r"^Script (?:completed|failed)\nWall time [^\n]*\nOutput:\n?",
                                )
                                .unwrap()
                            });
                            clean(&ENVELOPE.replace(&raw_output, ""))
                        } else {
                            clean(&raw_output)
                        };
                        let is_error = function_call_output_is_error(&raw_output, &output);
                        if let Some(state) = tool_calls::pending(tools, messages, &call_id) {
                            if !output.is_empty() {
                                let rendered = serde_json::json!([{ "type": "text", "text": output, "time_created": time }]);
                                if is_error {
                                    state.error = Some(rendered.clone());
                                }
                                state.output = Some(rendered);
                            } else if is_error {
                                state.error = Some(Value::String("Tool call failed".into()));
                            }
                            state.status = if is_error {
                                ToolPartStatus::Error
                            } else {
                                ToolPartStatus::Completed
                            };
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    pub(super) fn snapshot(&self, titles: &HashMap<String, String>) -> Option<SessionDetail> {
        if !self.has_record {
            return None;
        }
        finish_session(
            self.id.clone(),
            self.directory.clone(),
            self.recorded_git_remotes.clone(),
            self.created,
            self.parent.clone(),
            self.updated,
            self.messages.clone(),
            self.head_usage.stats(self.message_count),
            self.head_usage.models_cloned(),
            self.message_title.clone(),
            self.replayed_title.clone(),
            self.current,
            self.pending_plan.clone(),
            self.model.clone(),
            titles,
        )
    }

    pub(super) fn finish(self, titles: &HashMap<String, String>) -> Option<SessionDetail> {
        if !self.has_record {
            return None;
        }
        let Self {
            id,
            directory,
            recorded_git_remotes,
            created,
            parent,
            updated,
            messages,
            head_usage,
            message_count,
            message_title,
            replayed_title,
            current,
            pending_plan,
            model,
            ..
        } = self;
        let stats = head_usage.stats(message_count);
        let models = head_usage.models();
        finish_session(
            id,
            directory,
            recorded_git_remotes,
            created,
            parent,
            updated,
            messages,
            stats,
            models,
            message_title,
            replayed_title,
            current,
            pending_plan,
            model,
            titles,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn finish_session(
    id: String,
    directory: String,
    recorded_git_remotes: Vec<String>,
    created: f64,
    parent: Option<String>,
    updated: f64,
    mut messages: Vec<Message>,
    stats: SessionStats,
    model_usage: Option<std::collections::BTreeMap<String, f64>>,
    message_title: Option<String>,
    replayed_title: Option<String>,
    current: Option<usize>,
    pending_plan: Option<(String, f64)>,
    model: Option<String>,
    titles: &HashMap<String, String>,
) -> Option<SessionDetail> {
    if let Some(plan) = pending_plan {
        attach_plan(
            &mut messages,
            current,
            plan,
            PlanApprovalStatus::Pending,
            model,
        );
    }
    for (index, message) in messages.iter_mut().enumerate() {
        message.id = format!("{id}:{index}");
    }
    let (project_identity, signature) = path_identity(&directory);
    let fallback = Path::new(&directory)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let title = titles
        .get(&id)
        .and_then(|text| title(text))
        .or(message_title)
        .or(replayed_title)
        .or_else(|| fallback.and_then(|text| title(&text)))
        .unwrap_or_else(|| "Untitled Session".into());
    let head = SessionHead {
        version: None,
        summary_files: None,
        reference: SessionReference {
            source_node_id: crate::model::local_source_node_id(),
            agent_name: "codex".into(),
            session_id: id,
        },
        title,
        directory,
        display_title: None,
        parent_reference: parent.map(|id| SessionReference {
            source_node_id: crate::model::local_source_node_id(),
            agent_name: "codex".into(),
            session_id: id,
        }),
        project_identity,
        recorded_git_remotes,
        project_identity_resolver_revision: Some("project-identity-v2".into()),
        project_identity_input_signature: Some(signature),
        time_created: created,
        time_updated: updated,
        stats,
        model_usage,
        smart_tags: Vec::new(),
        smart_tags_source_updated_at: Some(updated),
        smart_tags_classifier_revision: Some("smart-tags-v1".into()),
    };
    let file_activity = file_activity::summarize(&head, &messages);
    Some(SessionDetail {
        head,
        messages,
        detail_freshness: crate::model::DetailFreshness::Fresh,
        message_cursor: None,
        message_update: None,
        file_activity,
    })
}

// Calls decoded from an exec script share its single output, so they end with it.
fn settle_exec_calls(
    tools: &tool_calls::ToolCalls,
    messages: &mut [Message],
    call_id: &str,
    status: ToolPartStatus,
) {
    let prefix = format!("{call_id}#");
    for id in tools.keys().filter(|id| id.starts_with(&prefix)) {
        if let Some(state) = tool_calls::pending(tools, messages, id) {
            state.status = if status == ToolPartStatus::Completed {
                status
            } else {
                ToolPartStatus::Unknown
            };
        }
    }
}

fn eq_normalized_kind(trimmed: &str, target: &[u8]) -> bool {
    let bytes = trimmed.as_bytes();
    if bytes.len() != target.len() {
        return false;
    }
    bytes.iter().zip(target).all(|(&b, &t)| {
        let normalized = match b {
            b'_' | b'-' => b' ',
            _ => b.to_ascii_lowercase(),
        };
        normalized == t
    })
}

fn is_internal_kind(kind: &str) -> bool {
    let trimmed = kind.trim();
    if !trimmed.is_ascii() {
        return matches!(
            trimmed.to_lowercase().replace(['_', '-'], " ").as_str(),
            "progress" | "file history snapshot" | "queue operation" | "last prompt"
        );
    }
    match trimmed.len() {
        8 => eq_normalized_kind(trimmed, b"progress"),
        11 => eq_normalized_kind(trimmed, b"last prompt"),
        15 => eq_normalized_kind(trimmed, b"queue operation"),
        21 => eq_normalized_kind(trimmed, b"file history snapshot"),
        _ => false,
    }
}

fn contains_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

fn developer_message(text: &str) -> bool {
    if !text.is_ascii() {
        let lower = text.to_lowercase();
        return [
            "agents.md instructions for",
            "<instructions>",
            "<environment_context>",
            "<permissions instructions>",
            "<collaboration_mode>",
        ]
        .iter()
        .any(|marker| lower.contains(marker));
    }
    let bytes = text.as_bytes();
    if contains_ascii_ci(bytes, b"agents.md instructions for") {
        return true;
    }
    if !bytes.contains(&b'<') {
        return false;
    }
    [
        b"<instructions>".as_slice(),
        b"<environment_context>",
        b"<permissions instructions>",
        b"<collaboration_mode>",
    ]
    .iter()
    .any(|marker| contains_ascii_ci(bytes, marker))
}

pub(super) fn title(text: &str) -> Option<String> {
    let cleaned = clean(text);
    let line = cleaned.lines().find(|line| !line.trim().is_empty())?;
    let words = line.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(
        String::from_utf16_lossy(&words.encode_utf16().take(100).collect::<Vec<_>>())
            .trim()
            .to_owned(),
    )
}

#[derive(Default)]
struct OptStr<'a>(Option<Cow<'a, str>>);

impl<'de: 'a, 'a> serde::Deserialize<'de> for OptStr<'a> {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StrVisitor;
        impl<'de> Visitor<'de> for StrVisitor {
            type Value = OptStr<'de>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("any JSON value")
            }
            fn visit_borrowed_str<E: de::Error>(self, v: &'de str) -> Result<Self::Value, E> {
                Ok(OptStr(Some(Cow::Borrowed(v))))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(OptStr(Some(Cow::Owned(v.to_owned()))))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(OptStr(Some(Cow::Owned(v))))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(OptStr(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(OptStr(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(OptStr(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(OptStr(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(OptStr(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(OptStr(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(OptStr(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(OptStr(None))
            }
        }
        deserializer.deserialize_any(StrVisitor)
    }
}

fn parse_timestamp_str(value: &str) -> f64 {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return 0.0;
    }
    if !trimmed.contains(' ')
        && let Ok(date) = chrono::DateTime::parse_from_rfc3339(trimmed)
    {
        return date.timestamp_millis() as f64;
    }
    let mut owned = trimmed.replacen(' ', "T", 1);
    static SUFFIX: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)(?:Z|[+-]\d{2}:?\d{2})$").unwrap());
    if !SUFFIX.is_match(&owned) {
        owned.push('Z');
    }
    chrono::DateTime::parse_from_rfc3339(&owned)
        .or_else(|_| chrono::DateTime::parse_from_str(&owned, "%Y-%m-%dT%H:%M:%S%.f%z"))
        .map(|date| date.timestamp_millis() as f64)
        .unwrap_or(0.0)
}

#[derive(Default)]
struct RawTime(f64);

impl<'de> serde::Deserialize<'de> for RawTime {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TimeVisitor;
        impl<'de> Visitor<'de> for TimeVisitor {
            type Value = RawTime;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("timestamp number or string")
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                Ok(RawTime(if v.is_finite() { v } else { 0.0 }))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(RawTime(v as f64))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(RawTime(v as f64))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(RawTime(parse_timestamp_str(v)))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(RawTime(0.0))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(RawTime(0.0))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(RawTime(0.0))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(RawTime(0.0))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(RawTime(0.0))
            }
        }
        deserializer.deserialize_any(TimeVisitor)
    }
}

#[derive(Default)]
struct OptCount(Option<f64>);

impl<'de> serde::Deserialize<'de> for OptCount {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct CountVisitor;
        impl<'de> Visitor<'de> for CountVisitor {
            type Value = OptCount;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("token count")
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                Ok(OptCount(v.is_finite().then_some(v)))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(OptCount(Some(v as f64)))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(OptCount(Some(v as f64)))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(OptCount(v.parse::<f64>().ok().filter(|v| v.is_finite())))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(OptCount(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(OptCount(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(OptCount(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(OptCount(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(OptCount(None))
            }
        }
        deserializer.deserialize_any(CountVisitor)
    }
}

struct UsageBucket(Option<(f64, [f64; 4])>);

impl<'de> serde::Deserialize<'de> for UsageBucket {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct BucketVisitor;
        impl<'de> Visitor<'de> for BucketVisitor {
            type Value = UsageBucket;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("token usage object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut total = 0.0;
                let mut input = 0.0;
                let mut output = 0.0;
                let mut reasoning = 0.0;
                let mut cached_input: Option<f64> = None;
                let mut cache_read = 0.0;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "total_tokens" => total = map.next_value::<OptCount>()?.0.unwrap_or(0.0),
                        "input_tokens" => input = map.next_value::<OptCount>()?.0.unwrap_or(0.0),
                        "output_tokens" => output = map.next_value::<OptCount>()?.0.unwrap_or(0.0),
                        "reasoning_output_tokens" => {
                            reasoning = map.next_value::<OptCount>()?.0.unwrap_or(0.0);
                        }
                        "cached_input_tokens" => {
                            cached_input = Some(map.next_value::<OptCount>()?.0.unwrap_or(0.0));
                        }
                        "cache_read_input_tokens" => {
                            cache_read = map.next_value::<OptCount>()?.0.unwrap_or(0.0);
                        }
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(UsageBucket(Some((
                    total,
                    [input, output, reasoning, cached_input.unwrap_or(cache_read)],
                ))))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(UsageBucket(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(UsageBucket(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(UsageBucket(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(UsageBucket(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(UsageBucket(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(UsageBucket(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(UsageBucket(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(UsageBucket(None))
            }
        }
        deserializer.deserialize_any(BucketVisitor)
    }
}

#[derive(Default)]
struct TokenInfo {
    total: Option<(f64, [f64; 4])>,
    last: Option<[f64; 4]>,
}

impl<'de> serde::Deserialize<'de> for TokenInfo {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct InfoVisitor;
        impl<'de> Visitor<'de> for InfoVisitor {
            type Value = TokenInfo;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("token_count info object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut info = TokenInfo::default();
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "total_token_usage" => info.total = map.next_value::<UsageBucket>()?.0,
                        "last_token_usage" => {
                            info.last =
                                map.next_value::<UsageBucket>()?.0.map(|(_, counts)| counts);
                        }
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(info)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(TokenInfo::default())
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(TokenInfo::default())
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(TokenInfo::default())
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(TokenInfo::default())
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(TokenInfo::default())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(TokenInfo::default())
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(TokenInfo::default())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(TokenInfo::default())
            }
        }
        deserializer.deserialize_any(InfoVisitor)
    }
}

#[derive(Default)]
struct ThreadSettings<'a> {
    service_tier: Option<Cow<'a, str>>,
    model: Option<Cow<'a, str>>,
}

impl<'de> serde::Deserialize<'de> for ThreadSettings<'de> {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct SettingsVisitor;
        impl<'de> Visitor<'de> for SettingsVisitor {
            type Value = ThreadSettings<'de>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("thread_settings object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut settings = ThreadSettings::default();
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "service_tier" => {
                            settings.service_tier = map.next_value::<OptStr<'de>>()?.0
                        }
                        "model" => settings.model = map.next_value::<OptStr<'de>>()?.0,
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(settings)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(ThreadSettings::default())
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(ThreadSettings::default())
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(ThreadSettings::default())
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(ThreadSettings::default())
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(ThreadSettings::default())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(ThreadSettings::default())
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(ThreadSettings::default())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(ThreadSettings::default())
            }
        }
        deserializer.deserialize_any(SettingsVisitor)
    }
}

#[derive(Default)]
struct MetaPayload<'a> {
    kind: Option<Cow<'a, str>>,
    model: Option<Cow<'a, str>>,
    turn_id: Option<Cow<'a, str>>,
    compaction_response_id: Option<Cow<'a, str>>,
    agent_nickname: Option<Cow<'a, str>>,
    id: Option<Cow<'a, str>>,
    forked: bool,
}

impl<'de> serde::Deserialize<'de> for MetaPayload<'de> {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MetaVisitor;
        impl<'de> Visitor<'de> for MetaVisitor {
            type Value = MetaPayload<'de>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("codex metadata payload")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut payload = MetaPayload::default();
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "type" => payload.kind = map.next_value::<OptStr<'de>>()?.0,
                        "model" => payload.model = map.next_value::<OptStr<'de>>()?.0,
                        "turn_id" => payload.turn_id = map.next_value::<OptStr<'de>>()?.0,
                        "compaction_response_id" => {
                            payload.compaction_response_id = map.next_value::<OptStr<'de>>()?.0;
                        }
                        "agent_nickname" => {
                            payload.agent_nickname = map.next_value::<OptStr<'de>>()?.0;
                        }
                        "id" => payload.id = map.next_value::<OptStr<'de>>()?.0,
                        "forked_from_id" => {
                            payload.forked = map
                                .next_value::<OptStr<'de>>()?
                                .0
                                .as_deref()
                                .is_some_and(|id| !id.is_empty());
                        }
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(payload)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(MetaPayload::default())
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(MetaPayload::default())
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(MetaPayload::default())
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(MetaPayload::default())
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(MetaPayload::default())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(MetaPayload::default())
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(MetaPayload::default())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(MetaPayload::default())
            }
        }
        deserializer.deserialize_any(MetaVisitor)
    }
}

fn is_tool_completion_item(raw: &RawValue) -> bool {
    #[derive(serde::Deserialize)]
    struct ItemType<'a> {
        #[serde(default, rename = "type", borrow)]
        kind: OptStr<'a>,
    }
    serde_json::from_str::<ItemType<'_>>(raw.get()).is_ok_and(|item| {
        matches!(
            item.kind.0.as_deref(),
            Some(
                "CommandExecution"
                    | "FileChange"
                    | "McpToolCall"
                    | "ImageView"
                    | "Extension"
                    | "SubAgentActivity"
                    | "CollabAgentToolCall"
            )
        )
    })
}

#[derive(Default)]
struct EventPayload<'a> {
    kind: Option<Cow<'a, str>>,
    time: f64,
    service_tier: Option<Cow<'a, str>>,
    model: Option<Cow<'a, str>>,
    token_total: Option<(f64, [f64; 4])>,
    token_last: Option<[f64; 4]>,
    item: Option<Value>,
}

impl<'de> serde::Deserialize<'de> for EventPayload<'de> {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct EventVisitor;
        impl<'de> Visitor<'de> for EventVisitor {
            type Value = EventPayload<'de>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("event_msg payload")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut event = EventPayload::default();
                let mut raw_item: Option<&'de RawValue> = None;
                let mut raw_info: Option<&'de RawValue> = None;
                let mut raw_settings: Option<&'de RawValue> = None;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "type" => event.kind = map.next_value::<OptStr<'de>>()?.0,
                        "timestamp" => event.time = map.next_value::<RawTime>()?.0,
                        "thread_settings" => match event.kind.as_deref() {
                            Some("thread_settings_applied") => {
                                let settings = map.next_value::<ThreadSettings<'de>>()?;
                                event.service_tier = settings.service_tier;
                                event.model = settings.model;
                            }
                            None => raw_settings = Some(map.next_value::<&'de RawValue>()?),
                            Some(_) => {
                                map.next_value::<IgnoredAny>()?;
                            }
                        },
                        "info" => match event.kind.as_deref() {
                            Some("token_count") => {
                                let info = map.next_value::<TokenInfo>()?;
                                event.token_total = info.total;
                                event.token_last = info.last;
                            }
                            None => raw_info = Some(map.next_value::<&'de RawValue>()?),
                            Some(_) => {
                                map.next_value::<IgnoredAny>()?;
                            }
                        },
                        "item" => match event.kind.as_deref() {
                            Some("item_completed") | None => {
                                raw_item = Some(map.next_value::<&'de RawValue>()?);
                            }
                            Some(_) => {
                                map.next_value::<IgnoredAny>()?;
                            }
                        },
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                match event.kind.as_deref() {
                    Some("thread_settings_applied") => {
                        if let Some(raw) = raw_settings
                            && let Ok(settings) =
                                serde_json::from_str::<ThreadSettings<'de>>(raw.get())
                        {
                            event.service_tier = settings.service_tier;
                            event.model = settings.model;
                        }
                    }
                    Some("token_count") => {
                        if let Some(raw) = raw_info
                            && let Ok(info) = serde_json::from_str::<TokenInfo>(raw.get())
                        {
                            event.token_total = info.total;
                            event.token_last = info.last;
                        }
                    }
                    Some("item_completed") => {
                        if let Some(raw) = raw_item
                            && is_tool_completion_item(raw)
                        {
                            event.item = serde_json::from_str::<Value>(raw.get()).ok();
                        }
                    }
                    _ => {}
                }
                Ok(event)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(EventPayload::default())
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(EventPayload::default())
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(EventPayload::default())
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(EventPayload::default())
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(EventPayload::default())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(EventPayload::default())
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(EventPayload::default())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(EventPayload::default())
            }
        }
        deserializer.deserialize_any(EventVisitor)
    }
}

/// Deserializes a `response_item` payload into a `Value` in one pass while skipping
/// fields CodeSesh never reads (`encrypted_content` and non-user/assistant message bodies).
struct ResponsePayload(Value);

impl<'de> serde::Deserialize<'de> for ResponsePayload {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ResponseVisitor;
        impl<'de> Visitor<'de> for ResponseVisitor {
            type Value = ResponsePayload;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("response_item payload")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut object = Map::new();
                let mut is_message = false;
                let mut skipped_role = false;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    if key == "encrypted_content"
                        || (key == "content" && is_message && skipped_role)
                    {
                        map.next_value::<IgnoredAny>()?;
                        continue;
                    }
                    let value = map.next_value::<Value>()?;
                    if key == "type" {
                        is_message = value.as_str() == Some("message");
                    } else if key == "role" {
                        skipped_role = value
                            .as_str()
                            .is_some_and(|role| role != "user" && role != "assistant");
                    }
                    object.insert(key.into_owned(), value);
                }
                Ok(ResponsePayload(Value::Object(object)))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(ResponsePayload(Value::Null))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(ResponsePayload(Value::Null))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(ResponsePayload(Value::Null))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(ResponsePayload(Value::Null))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(ResponsePayload(Value::Null))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(ResponsePayload(Value::Null))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(ResponsePayload(Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(ResponsePayload(Value::Null))
            }
        }
        deserializer.deserialize_any(ResponseVisitor)
    }
}

enum ParsedPayload<'a> {
    Meta(MetaPayload<'a>),
    Event(EventPayload<'a>),
    TokenUsage(Value),
    Response(Value),
}

// Kept unboxed on the stack because one value is created per JSONL line.
#[allow(clippy::large_enum_variant)]
enum CodexLine<'a> {
    NonObject,
    Object {
        kind: Option<Cow<'a, str>>,
        time: f64,
        payload: ParsedPayload<'a>,
    },
}

impl<'de> serde::Deserialize<'de> for CodexLine<'de> {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct LineVisitor;
        impl<'de> Visitor<'de> for LineVisitor {
            type Value = CodexLine<'de>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("codex JSONL record")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut kind: Option<Cow<'de, str>> = None;
                let mut time = 0.0;
                let mut payload: Option<ParsedPayload<'de>> = None;
                let mut deferred: Option<&'de RawValue> = None;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "type" => kind = map.next_value::<OptStr<'de>>()?.0,
                        "timestamp" => time = map.next_value::<RawTime>()?.0,
                        "payload" => match kind.as_deref() {
                            Some(k) if is_internal_kind(k) => {
                                map.next_value::<IgnoredAny>()?;
                                payload = Some(ParsedPayload::Meta(MetaPayload::default()));
                            }
                            Some("response_item") => {
                                payload = Some(ParsedPayload::Response(
                                    map.next_value::<ResponsePayload>()?.0,
                                ));
                            }
                            Some("token_usage_record") => {
                                payload =
                                    Some(ParsedPayload::TokenUsage(map.next_value::<Value>()?));
                            }
                            Some("event_msg") => {
                                payload = Some(ParsedPayload::Event(
                                    map.next_value::<EventPayload<'de>>()?,
                                ));
                            }
                            Some(_) => {
                                payload = Some(ParsedPayload::Meta(
                                    map.next_value::<MetaPayload<'de>>()?,
                                ));
                            }
                            None => deferred = Some(map.next_value::<&'de RawValue>()?),
                        },
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                let payload = if let Some(payload) = payload {
                    payload
                } else if let Some(raw) = deferred {
                    match kind.as_deref() {
                        Some(k) if is_internal_kind(k) => {
                            ParsedPayload::Meta(MetaPayload::default())
                        }
                        Some("response_item") => ParsedPayload::Response(
                            serde_json::from_str::<ResponsePayload>(raw.get())
                                .map_err(de::Error::custom)?
                                .0,
                        ),
                        Some("token_usage_record") => ParsedPayload::TokenUsage(
                            serde_json::from_str::<Value>(raw.get()).map_err(de::Error::custom)?,
                        ),
                        Some("event_msg") => ParsedPayload::Event(
                            serde_json::from_str::<EventPayload<'de>>(raw.get())
                                .map_err(de::Error::custom)?,
                        ),
                        _ => ParsedPayload::Meta(
                            serde_json::from_str::<MetaPayload<'de>>(raw.get())
                                .map_err(de::Error::custom)?,
                        ),
                    }
                } else {
                    match kind.as_deref() {
                        Some("event_msg") => ParsedPayload::Event(EventPayload::default()),
                        Some("token_usage_record") => ParsedPayload::TokenUsage(Value::Null),
                        Some("response_item") => ParsedPayload::Response(Value::Null),
                        _ => ParsedPayload::Meta(MetaPayload::default()),
                    }
                };
                Ok(CodexLine::Object {
                    kind,
                    time,
                    payload,
                })
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(CodexLine::NonObject)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(CodexLine::NonObject)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(CodexLine::NonObject)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(CodexLine::NonObject)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(CodexLine::NonObject)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CodexLine::NonObject)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(CodexLine::NonObject)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(CodexLine::NonObject)
            }
        }
        deserializer.deserialize_any(LineVisitor)
    }
}

pub(super) fn parse_title_entry(line: &str) -> Option<(String, String)> {
    #[derive(serde::Deserialize)]
    struct Entry<'a> {
        #[serde(default, borrow)]
        id: OptStr<'a>,
        #[serde(default, borrow)]
        thread_name: OptStr<'a>,
    }
    let entry = serde_json::from_str::<Entry<'_>>(line).ok()?;
    Some((entry.id.0?.into_owned(), entry.thread_name.0?.into_owned()))
}

pub(super) enum ChildSummaryLine<'a> {
    SessionMeta {
        model: Option<Cow<'a, str>>,
        agent_nickname: Option<Cow<'a, str>>,
        id: Option<Cow<'a, str>>,
        forked: bool,
    },
    TurnContext {
        model: Option<Cow<'a, str>>,
        turn_id: Option<Cow<'a, str>>,
    },
    ThreadSettings {
        service_tier: Option<Cow<'a, str>>,
        model: Option<Cow<'a, str>>,
    },
    TokenCount {
        total: Option<(f64, [f64; 4])>,
        last: Option<[f64; 4]>,
    },
    TokenUsageRecord(Value),
    Compacted {
        response_id: Option<Cow<'a, str>>,
    },
    AssistantMessage {
        record_time: f64,
        record_phase: Option<Cow<'a, str>>,
        payload: Value,
    },
}

struct AssistantOnlyPayload(Option<Value>);

impl<'de> serde::Deserialize<'de> for AssistantOnlyPayload {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct AssistantVisitor;
        impl<'de> Visitor<'de> for AssistantVisitor {
            type Value = AssistantOnlyPayload;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("child response_item payload")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut object = Map::new();
                let mut skip = false;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    if skip {
                        map.next_value::<IgnoredAny>()?;
                        continue;
                    }
                    match key.as_ref() {
                        "type" => {
                            let val = map.next_value::<OptStr<'de>>()?.0;
                            if val.as_deref() != Some("message") {
                                skip = true;
                            } else {
                                object.insert("type".to_owned(), Value::String("message".into()));
                            }
                        }
                        "role" => {
                            let val = map.next_value::<OptStr<'de>>()?.0;
                            if val.as_deref() != Some("assistant") {
                                skip = true;
                            } else {
                                object.insert("role".to_owned(), Value::String("assistant".into()));
                            }
                        }
                        "content" | "timestamp" | "id" | "phase" => {
                            object.insert(key.into_owned(), map.next_value::<Value>()?);
                        }
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                if skip
                    || object.get("type").and_then(Value::as_str) != Some("message")
                    || object.get("role").and_then(Value::as_str) != Some("assistant")
                {
                    return Ok(AssistantOnlyPayload(None));
                }
                Ok(AssistantOnlyPayload(Some(Value::Object(object))))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(AssistantOnlyPayload(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(AssistantOnlyPayload(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(AssistantOnlyPayload(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(AssistantOnlyPayload(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(AssistantOnlyPayload(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(AssistantOnlyPayload(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(AssistantOnlyPayload(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(AssistantOnlyPayload(None))
            }
        }
        deserializer.deserialize_any(AssistantVisitor)
    }
}

pub(super) fn parse_child_summary_line(line: &str) -> Option<ChildSummaryLine<'_>> {
    struct ChildSeed;
    impl<'de> DeserializeSeed<'de> for ChildSeed {
        type Value = Option<ChildSummaryLine<'de>>;
        fn deserialize<D: de::Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> Result<Self::Value, D::Error> {
            struct ChildVisitor;
            impl<'de> Visitor<'de> for ChildVisitor {
                type Value = Option<ChildSummaryLine<'de>>;
                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("codex child rollout line")
                }
                fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                    let mut kind: Option<Cow<'de, str>> = None;
                    let mut time = 0.0;
                    let mut phase: Option<Cow<'de, str>> = None;
                    let mut result: Option<ChildSummaryLine<'de>> = None;
                    let mut deferred: Option<&'de RawValue> = None;
                    while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                        match key.as_ref() {
                            "type" => kind = map.next_value::<OptStr<'de>>()?.0,
                            "timestamp" => time = map.next_value::<RawTime>()?.0,
                            "phase" => phase = map.next_value::<OptStr<'de>>()?.0,
                            "payload" => match kind.as_deref() {
                                Some("session_meta") => {
                                    let meta = map.next_value::<MetaPayload<'de>>()?;
                                    result = Some(ChildSummaryLine::SessionMeta {
                                        model: meta.model,
                                        agent_nickname: meta.agent_nickname,
                                        id: meta.id,
                                        forked: meta.forked,
                                    });
                                }
                                Some("turn_context") => {
                                    let meta = map.next_value::<MetaPayload<'de>>()?;
                                    result = Some(ChildSummaryLine::TurnContext {
                                        model: meta.model,
                                        turn_id: meta.turn_id,
                                    });
                                }
                                Some("event_msg") => {
                                    let event = map.next_value::<EventPayload<'de>>()?;
                                    match event.kind.as_deref() {
                                        Some("thread_settings_applied") => {
                                            result = Some(ChildSummaryLine::ThreadSettings {
                                                service_tier: event.service_tier,
                                                model: event.model,
                                            });
                                        }
                                        Some("token_count") => {
                                            result = Some(ChildSummaryLine::TokenCount {
                                                total: event.token_total,
                                                last: event.token_last,
                                            });
                                        }
                                        _ => {}
                                    }
                                }
                                Some("token_usage_record") => {
                                    result = Some(ChildSummaryLine::TokenUsageRecord(
                                        map.next_value::<Value>()?,
                                    ));
                                }
                                Some("compacted") => {
                                    let meta = map.next_value::<MetaPayload<'de>>()?;
                                    result = Some(ChildSummaryLine::Compacted {
                                        response_id: meta.compaction_response_id,
                                    });
                                }
                                Some("response_item") => {
                                    if let Some(payload) =
                                        map.next_value::<AssistantOnlyPayload>()?.0
                                    {
                                        result = Some(ChildSummaryLine::AssistantMessage {
                                            record_time: 0.0,
                                            record_phase: None,
                                            payload,
                                        });
                                    }
                                }
                                Some(_) => {
                                    map.next_value::<IgnoredAny>()?;
                                }
                                None => deferred = Some(map.next_value::<&'de RawValue>()?),
                            },
                            _ => {
                                map.next_value::<IgnoredAny>()?;
                            }
                        }
                    }
                    if result.is_none()
                        && let Some(raw) = deferred
                    {
                        match kind.as_deref() {
                            Some("session_meta") => {
                                let meta = serde_json::from_str::<MetaPayload<'de>>(raw.get())
                                    .map_err(de::Error::custom)?;
                                result = Some(ChildSummaryLine::SessionMeta {
                                    model: meta.model,
                                    agent_nickname: meta.agent_nickname,
                                    id: meta.id,
                                    forked: meta.forked,
                                });
                            }
                            Some("turn_context") => {
                                let meta = serde_json::from_str::<MetaPayload<'de>>(raw.get())
                                    .map_err(de::Error::custom)?;
                                result = Some(ChildSummaryLine::TurnContext {
                                    model: meta.model,
                                    turn_id: meta.turn_id,
                                });
                            }
                            Some("event_msg") => {
                                let event = serde_json::from_str::<EventPayload<'de>>(raw.get())
                                    .map_err(de::Error::custom)?;
                                match event.kind.as_deref() {
                                    Some("thread_settings_applied") => {
                                        result = Some(ChildSummaryLine::ThreadSettings {
                                            service_tier: event.service_tier,
                                            model: event.model,
                                        });
                                    }
                                    Some("token_count") => {
                                        result = Some(ChildSummaryLine::TokenCount {
                                            total: event.token_total,
                                            last: event.token_last,
                                        });
                                    }
                                    _ => {}
                                }
                            }
                            Some("token_usage_record") => {
                                let payload = serde_json::from_str::<Value>(raw.get())
                                    .map_err(de::Error::custom)?;
                                result = Some(ChildSummaryLine::TokenUsageRecord(payload));
                            }
                            Some("compacted") => {
                                let meta = serde_json::from_str::<MetaPayload<'de>>(raw.get())
                                    .map_err(de::Error::custom)?;
                                result = Some(ChildSummaryLine::Compacted {
                                    response_id: meta.compaction_response_id,
                                });
                            }
                            Some("response_item") => {
                                if let Some(payload) =
                                    serde_json::from_str::<AssistantOnlyPayload>(raw.get())
                                        .map_err(de::Error::custom)?
                                        .0
                                {
                                    result = Some(ChildSummaryLine::AssistantMessage {
                                        record_time: 0.0,
                                        record_phase: None,
                                        payload,
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                    if let Some(ChildSummaryLine::AssistantMessage {
                        record_time,
                        record_phase,
                        ..
                    }) = &mut result
                    {
                        *record_time = time;
                        *record_phase = phase;
                    }
                    Ok(result)
                }
                fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                    Ok(None)
                }
                fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                    Ok(None)
                }
                fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                    Ok(None)
                }
                fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                    Ok(None)
                }
                fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                    Ok(None)
                }
                fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                    Ok(None)
                }
                fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                    Ok(None)
                }
                fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                    while seq.next_element::<IgnoredAny>()?.is_some() {}
                    Ok(None)
                }
            }
            deserializer.deserialize_any(ChildVisitor)
        }
    }
    let mut deserializer = serde_json::Deserializer::from_str(line);
    let value = ChildSeed.deserialize(&mut deserializer).ok()?;
    deserializer.end().ok()?;
    value
}

fn attach_plan(
    messages: &mut Vec<Message>,
    current: Option<usize>,
    (text, time): (String, f64),
    approval_status: PlanApprovalStatus,
    model: Option<String>,
) {
    let plan = MessagePart::Plan {
        text,
        approval_status,
        time_created: Some(time),
    };
    match current {
        Some(index) => messages[index].parts.push(plan),
        None => messages.push(message(Role::Assistant, plan, time, model)),
    }
}

fn assistant_part(
    messages: &mut Vec<Message>,
    current: Option<usize>,
    latest_text: Option<usize>,
    part: MessagePart,
    time: f64,
    model: Option<String>,
) -> usize {
    let target = current.filter(|index| {
        let has_tool = messages[*index].mode.as_deref() == Some("tool");
        let has_text = latest_text == Some(*index);
        !has_tool && (matches!(part, MessagePart::Text { .. }) || !has_text)
    });
    if let Some(index) = target {
        messages[index].parts.push(part);
        if messages[index].model.is_none() {
            messages[index].model = model;
        }
        index
    } else {
        messages.push(message(Role::Assistant, part, time, model));
        messages.len() - 1
    }
}

fn tool_part(
    messages: &mut Vec<Message>,
    target: Option<usize>,
    part: MessagePart,
    time: f64,
    model: &Option<String>,
) -> (usize, usize) {
    let index = if let Some(target) = target {
        messages[target].parts.push(part);
        target
    } else {
        messages.push(message(Role::Assistant, part, time, model.clone()));
        messages.len() - 1
    };
    messages[index].mode = Some("tool".into());
    if messages[index].model.is_none() {
        messages[index].model = model.clone();
    }
    (index, messages[index].parts.len() - 1)
}

fn tool_identity(name: &str, namespace: &str) -> (String, Option<Value>) {
    let mapped = match name {
        "exec_command" => Some("bash"),
        "apply_patch" | "patch" => Some("patch"),
        "spawn_agent" | "subagent" => Some("subagent"),
        _ => None,
    };
    if let Some(tool) = mapped {
        (tool.to_owned(), None)
    } else if namespace.is_empty() {
        (name.to_owned(), None)
    } else {
        let suffix = namespace.rsplit("__").next().unwrap_or(namespace);
        let normalized = name.trim_start_matches(['_', '.']);
        let normalized = if normalized.is_empty() {
            name
        } else {
            normalized
        };
        (
            if suffix.is_empty() {
                normalized.to_owned()
            } else {
                format!("{suffix}.{normalized}")
            },
            Some(serde_json::json!({"name":name,"namespace":namespace})),
        )
    }
}

fn clean_value_in_place(value: &mut Value) {
    match value {
        Value::String(text) => clean_in_place(text),
        Value::Array(values) => values.iter_mut().for_each(clean_value_in_place),
        Value::Object(values) => values.values_mut().for_each(clean_value_in_place),
        _ => {}
    }
}

pub(super) fn clean_value(mut value: Value) -> Value {
    clean_value_in_place(&mut value);
    value
}

fn wait_cell_id(input: &Value) -> Option<String> {
    match &input["cell_id"] {
        Value::String(id) if !id.trim().is_empty() => Some(id.trim().to_owned()),
        Value::Number(id) => Some(id.to_string()),
        _ => None,
    }
}

fn extract_agent_message_text(payload: &Value) -> Option<String> {
    let raw = match &payload["content"] {
        Value::Array(items) => items
            .iter()
            .filter_map(|item| {
                if let Some(text) = item.as_str() {
                    return Some(text);
                }
                if matches!(
                    item["type"].as_str(),
                    Some("input_text" | "output_text" | "text")
                ) {
                    return item["text"].as_str();
                }
                None
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Value::String(text) => text.clone(),
        _ => return None,
    };
    let trimmed = raw.trim_start();
    let body = if trimmed.starts_with("Message Type:") {
        if let Some((_, after)) = trimmed.split_once("\nPayload:") {
            after
        } else if let Some((_, after)) = trimmed.split_once("\r\nPayload:") {
            after
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    let cleaned = clean(body).trim().to_owned();
    (!cleaned.is_empty()).then_some(cleaned)
}

fn agent_nickname(author: &str) -> Option<String> {
    author
        .split('/')
        .rev()
        .map(str::trim)
        .find(|segment| !segment.is_empty())
        .map(str::to_owned)
}

fn function_call_output_is_error(raw: &str, cleaned: &str) -> bool {
    let raw_trimmed = raw.trim_start();
    if raw_trimmed.starts_with("Script failed\n") || raw_trimmed == "Script failed" {
        return true;
    }
    let mut header_lines = raw_trimmed.lines();
    let first = header_lines.next().unwrap_or("");
    let is_exec_header = first.starts_with("Chunk ID:")
        || (first.starts_with("Command:")
            && header_lines
                .next()
                .is_some_and(|line| line.starts_with("Chunk ID:")));
    if is_exec_header {
        for line in raw_trimmed.lines() {
            if line == "Output:" || line.starts_with("Output:") {
                break;
            }
            if let Some(rest) = line.strip_prefix("Process exited with code ")
                && let Ok(code) = rest.trim().parse::<i64>()
            {
                return code != 0;
            }
        }
        return false;
    }
    let cleaned_trimmed = cleaned.trim_start();
    let stripped = if cleaned_trimmed.starts_with("Wall time:") {
        static WALL_TIME: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^Wall time:[^\n]*\nOutput:\n?").unwrap());
        WALL_TIME.replace(cleaned_trimmed, "")
    } else {
        Cow::Borrowed(cleaned_trimmed)
    };
    let body = stripped.trim();
    if body.is_empty() {
        return false;
    }
    if body.starts_with('{')
        && let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(body)
    {
        if obj.get("isError") == Some(&Value::Bool(true)) {
            return true;
        }
        if obj.get("error").is_some_and(|value| {
            !value.is_null() && value != &Value::Bool(false) && value.as_str() != Some("")
        }) {
            return true;
        }
    }
    let bytes = body.as_bytes();
    bytes
        .get(..6)
        .is_some_and(|head| head.eq_ignore_ascii_case(b"error:"))
        || bytes
            .get(..31)
            .is_some_and(|head| head.eq_ignore_ascii_case(b"apply_patch verification failed"))
        || bytes
            .get(..21)
            .is_some_and(|head| head.eq_ignore_ascii_case(b"tool execution failed"))
}
