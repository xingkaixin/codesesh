use super::has_table;
use crate::{
    agents::{
        claudecode::common::{finish_messages, message, text, text_part, title},
        jsonl::parse_timestamp_str,
        pi::{self, PrunedUsage},
        tool_calls,
    },
    model::*,
    pricing::Pricing,
};
use anyhow::Result;
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

const CONVERSATIONS_TABLE: &str = "pi.harness.durable:conversations";
const ENTRIES_TABLE: &str = "pi.harness.durable:entries";

const INPUT_ENTRY: &str = "pi.harness.input";
const USER_ENTRY: &str = "pi.user";
const ASSISTANT_ENTRY: &str = "pi.assistant";
const TOOL_RESULT_ENTRY: &str = "pi.tool-result";
const COMPACTION_ENTRY: &str = "pi.compaction";
const RESET_ENTRY: &str = "pi.reset";
const SYSTEM_ENTRY: &str = "pi.system";
const CHAT_ENTRY: &str = "pi.sessions.chat";
const REQUEST_ENTRY: &str = "pi.things.request";
const REPLY_ENTRY: &str = "pi.things.reply";
const WIDGET_SEND_ENTRY: &str = "pi.html-widgets.send";
const WIDGET_SEND_TOOL: &str = "pi__html_widgets__send";
const WIDGET_TOOL_PREFIX: &str = "pi__html_widgets__widget__";
const WORKSPACE_OPEN_TOOL: &str = "pi__things__workspace__open";
const CODEMODE_TOOL: &str = "codemode";
const SUBAGENT_TOOL_PREFIX: &str = "pi__subagents__tools__";

// packages/durable/src/harness/compaction.ts wraps compaction summaries for the model.
const SUMMARY_PREFIX: &str = "The conversation history before this point was compacted into the following summary:\n\n<summary>\n";
const SUMMARY_SUFFIX: &str = "\n</summary>";

#[derive(Clone, Debug)]
pub(super) struct ConversationMeta {
    pub id: i64,
    pub parent_conversation_id: Option<i64>,
    pub parent_at: Option<i64>,
    pub owner_conversation_id: i64,
}

#[derive(Clone, Debug, Default)]
pub(super) struct SubagentLinks {
    pub session_id: String,
    pub current_conversation: i64,
    pub name_to_conv: HashMap<String, String>,
}

impl SubagentLinks {
    pub fn child_id(&self, conv_key: &str) -> Option<String> {
        let conv_id = conv_key.trim().parse::<i64>().ok()?;
        (conv_id > 0 && conv_id != self.current_conversation)
            .then(|| format!("{}.{conv_id}", self.session_id))
    }

    pub fn resolve_tool(
        &self,
        tool_name: &str,
        args: Option<&Value>,
        subject: Option<&Value>,
        details: Option<&Value>,
    ) -> Option<String> {
        let action = tool_name.strip_prefix(SUBAGENT_TOOL_PREFIX)?;
        if !matches!(action, "spawn" | "send" | "answer" | "update" | "stop") {
            return None;
        }
        let arg_name = args
            .and_then(|v| v.get("name").or_else(|| v.get("to")))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty() && *name != "main");
        let conv_key = conversation_field(subject)
            .or_else(|| conversation_field(details))
            .or_else(|| {
                arg_name
                    .and_then(|name| self.name_to_conv.get(name))
                    .map(String::as_str)
            })?;
        self.child_id(conv_key)
    }
}

pub(super) struct CatalogContext<'a> {
    pub things: &'a HashMap<String, String>,
    pub session_widgets: &'a [String],
    pub widget_versions: &'a HashMap<String, Vec<(i64, String)>>,
}

impl CatalogContext<'_> {
    fn thing_name(&self, id: &str) -> Option<&str> {
        self.things
            .get(id.trim())
            .map(String::as_str)
            .filter(|name| !name.is_empty())
    }

    fn widget_by_name(&self, name: &str) -> Option<&str> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let mut matched: Option<&str> = None;
        for id in self.session_widgets {
            if self.things.get(id).map(String::as_str) == Some(name) {
                if matched.is_some() {
                    return None;
                }
                matched = Some(id.as_str());
            }
        }
        matched
    }

    fn widget_version_html(&self, widget_id: &str, version: Option<i64>) -> Option<(i64, &str)> {
        let versions = self.widget_versions.get(widget_id)?;
        let (ver, html) = match version {
            Some(target) => versions.iter().find(|(v, _)| *v == target)?,
            None => versions.last()?,
        };
        Some((*ver, html.as_str()))
    }
}

pub(super) fn pi_tool_display_title(tool: &str) -> String {
    match tool {
        WIDGET_SEND_TOOL => return "widget · send".into(),
        "pi__html_widgets__widget__state" => return "widget · read state".into(),
        "pi__html_widgets__widget__change_state" => return "widget · state".into(),
        _ => {}
    }
    if let Some(action) = tool.strip_prefix(WIDGET_TOOL_PREFIX) {
        return format!("widget · {}", action.replace('_', " "));
    }
    if let Some(action) = tool.strip_prefix(SUBAGENT_TOOL_PREFIX) {
        return format!("subagent · {}", action.replace('_', " "));
    }
    if let Some(action) = tool.strip_prefix("pi__things__workspace__") {
        return format!("workspace · {}", action.replace('_', " "));
    }
    if let Some(action) = tool.strip_prefix("pi__docs__tools__") {
        return format!("docs · {}", action.replace('_', " "));
    }
    if let Some(action) = tool.strip_prefix("pi__control__plugins__") {
        return format!("plugins · {}", action.replace('_', " "));
    }
    if let Some(rest) = tool.strip_prefix("pi__") {
        let segments: Vec<&str> = rest.split("__").filter(|s| !s.is_empty()).collect();
        if let (Some(first), Some(last)) = (segments.first(), segments.last())
            && segments.len() >= 2
        {
            return format!("{} · {}", first.replace('_', " "), last.replace('_', " "));
        }
    }
    tool.to_owned()
}

pub(super) struct ParsedTranscript {
    pub messages: Vec<Message>,
    pub models: BTreeMap<String, f64>,
    pub pruned: PrunedUsage,
    pub first_prompt: Option<String>,
    pub first_time: Option<i64>,
    pub last_time: Option<i64>,
}

pub(super) fn load_conversations(db: &Connection) -> Result<HashMap<i64, ConversationMeta>> {
    if !has_table(db, CONVERSATIONS_TABLE)? {
        return Ok(HashMap::new());
    }
    let sql = format!(
        "SELECT id, owner_conversation_id, record FROM \"{CONVERSATIONS_TABLE}\" ORDER BY id"
    );
    let mut stmt = db.prepare(&sql)?;
    let mut rows = stmt.query([])?;
    let mut out = HashMap::new();
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let owner_conversation_id: i64 = row.get(1)?;
        let raw: String = row.get(2)?;
        let record: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
        let parent = &record["parent"];
        out.insert(
            id,
            ConversationMeta {
                id,
                parent_conversation_id: parent["conversationId"].as_i64(),
                parent_at: parent["at"].as_i64(),
                owner_conversation_id,
            },
        );
    }
    Ok(out)
}

pub(super) fn load_entries(
    db: &Connection,
    conversation_id: i64,
    include_ancestors: bool,
    conversations: &HashMap<i64, ConversationMeta>,
) -> Result<Vec<(i64, Value)>> {
    if !has_table(db, ENTRIES_TABLE)? {
        return Ok(Vec::new());
    }
    let segments = if include_ancestors {
        let mut chain = Vec::new();
        let mut cur = conversation_id;
        let mut upper: Option<i64> = None;
        let mut seen = HashSet::new();
        while seen.insert(cur) {
            chain.push((cur, upper));
            let Some(meta) = conversations.get(&cur) else {
                break;
            };
            let (Some(parent_id), Some(at)) = (meta.parent_conversation_id, meta.parent_at) else {
                break;
            };
            upper = Some(upper.map_or(at, |prev| prev.min(at)));
            cur = parent_id;
        }
        chain.reverse();
        chain
    } else {
        vec![(conversation_id, None)]
    };

    let sql_all = format!(
        "SELECT id, record FROM \"{ENTRIES_TABLE}\" WHERE conversation_id = ? ORDER BY id ASC"
    );
    let sql_bounded = format!(
        "SELECT id, record FROM \"{ENTRIES_TABLE}\" WHERE conversation_id = ? AND id <= ? ORDER BY id ASC"
    );
    let mut stmt_all = db.prepare(&sql_all)?;
    let mut stmt_bounded = db.prepare(&sql_bounded)?;
    let mut entries = Vec::new();

    for (seg_conv, seg_upper) in segments {
        let mut rows = match seg_upper {
            Some(upper) => stmt_bounded.query(params![seg_conv, upper])?,
            None => stmt_all.query(params![seg_conv])?,
        };
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let raw: String = row.get(1)?;
            let record: Value = serde_json::from_str(&raw)?;
            entries.push((id, record));
        }
    }
    Ok(entries)
}

struct TranscriptState<'a> {
    links: &'a SubagentLinks,
    catalog: &'a CatalogContext<'a>,
    messages: Vec<Message>,
    tools: tool_calls::ToolCalls,
    msg_subagents: HashMap<usize, HashSet<String>>,
    widget_write_counts: HashMap<String, i64>,
}

pub(super) fn parse_transcript(
    entries: &[(i64, Value)],
    links: &SubagentLinks,
    catalog: &CatalogContext<'_>,
    pricing: &Pricing,
) -> Result<ParsedTranscript> {
    let mut state = TranscriptState {
        links,
        catalog,
        messages: Vec::new(),
        tools: tool_calls::ToolCalls::new(),
        msg_subagents: HashMap::new(),
        widget_write_counts: HashMap::new(),
    };
    let mut models = BTreeMap::<String, f64>::new();
    let mut pruned = PrunedUsage::default();
    let mut first_prompt: Option<String> = None;
    let mut first_time: Option<i64> = None;
    let mut last_time: Option<i64> = None;

    for (entry_id, record) in entries {
        let kind = record["kind"].as_str().unwrap_or("");
        let time = entry_timestamp(record, kind);
        if time > 0 {
            first_time = Some(first_time.map_or(time, |prev| prev.min(time)));
            last_time = Some(last_time.map_or(time, |prev| prev.max(time)));
        }
        let ts = time as f64;

        match kind {
            SYSTEM_ENTRY | REQUEST_ENTRY => {}
            INPUT_ENTRY => {
                if let Some(msg) = decode_harness_input(*entry_id, record, ts, links) {
                    if first_prompt.is_none()
                        && matches!(
                            record["data"]["author"]["kind"].as_str().unwrap_or(""),
                            "person" | "conversation" | ""
                        )
                    {
                        first_prompt = message_title(&msg);
                    }
                    state.messages.push(msg);
                }
            }
            USER_ENTRY => {
                let Some(source) = first_model_message(record) else {
                    continue;
                };
                let parts = pi::content_parts(&source["content"], ts);
                if parts.is_empty() {
                    continue;
                }
                let mut msg = message(entry_id.to_string(), Role::User, ts, parts);
                msg.cost = None;
                if first_prompt.is_none() {
                    first_prompt = message_title(&msg);
                }
                state.messages.push(msg);
            }
            CHAT_ENTRY => {
                let said = record["data"]["said"].as_str().unwrap_or("");
                let parts: Vec<_> = text_part(said, ts).into_iter().collect();
                if parts.is_empty() {
                    continue;
                }
                let mut msg = message(entry_id.to_string(), Role::User, ts, parts);
                msg.cost = None;
                if first_prompt.is_none() {
                    first_prompt = message_title(&msg);
                }
                state.messages.push(msg);
            }
            COMPACTION_ENTRY => {
                if let Some(summary) = compaction_text(record)
                    && let Some(part) = text_part(&summary, ts)
                {
                    let mut msg = message(entry_id.to_string(), Role::Assistant, ts, vec![part]);
                    msg.agent = Some("pi-roam".into());
                    msg.mode = Some("compaction".into());
                    msg.cost = None;
                    state.messages.push(msg);
                }
            }
            RESET_ENTRY => {
                if let Some(note) = model_plain_text(record)
                    && let Some(part) = text_part(&note, ts)
                {
                    let mut msg = message(entry_id.to_string(), Role::Assistant, ts, vec![part]);
                    msg.agent = Some("pi-roam".into());
                    msg.mode = Some("branch_summary".into());
                    msg.cost = None;
                    state.messages.push(msg);
                }
            }
            ASSISTANT_ENTRY => {
                let Some(source) = first_model_message(record) else {
                    continue;
                };
                let mut parts = pi::assistant_parts(&source["content"], ts, true);
                for part in &mut parts {
                    if let MessagePart::Tool {
                        tool,
                        title: part_title,
                        state: tool_state,
                        ..
                    } = part
                    {
                        *part_title = Some(format!("Tool: {}", pi_tool_display_title(tool)));
                        enrich_pi_tool_metadata(
                            tool,
                            tool_state.input.as_ref(),
                            None,
                            &[],
                            state.catalog,
                            &mut state.widget_write_counts,
                            &mut tool_state.metadata,
                        );
                    }
                }
                if source["stopReason"] == "error"
                    && let Some(err_text) = source["errorMessage"].as_str()
                {
                    parts.extend(text_part(err_text, ts));
                }
                if parts.is_empty() {
                    pruned.record_assistant(source, pricing, &mut models);
                    continue;
                }
                let msg_idx = state.messages.len();
                for part in &parts {
                    if let MessagePart::Tool {
                        tool,
                        state: tool_state,
                        ..
                    } = part
                        && let Some(child_id) =
                            links.resolve_tool(tool, tool_state.input.as_ref(), None, None)
                    {
                        state
                            .msg_subagents
                            .entry(msg_idx)
                            .or_default()
                            .insert(child_id);
                    }
                }
                let mut msg = message(entry_id.to_string(), Role::Assistant, ts, parts);
                msg.agent = Some("pi-roam".into());
                msg.model = source["model"]
                    .as_str()
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty());
                msg.provider = source["provider"].as_str().map(str::to_owned);
                let usage = pi::assistant_usage(source, msg.model.as_deref(), pricing, true);
                msg.tokens = usage.tokens;
                msg.cost = usage.cost;
                msg.cost_source = usage.cost_source;
                msg.cost_inputs = usage.cost_inputs;
                if usage.model_tokens > 0.0
                    && let Some(model) = msg.model.as_ref()
                {
                    *models.entry(model.clone()).or_default() += usage.model_tokens;
                }
                if msg.cost == Some(0.0) && msg.cost_source.is_none() {
                    msg.cost = None;
                }
                for (part_idx, part) in msg.parts.iter().enumerate() {
                    if let MessagePart::Tool {
                        call_id: Some(id), ..
                    } = part
                    {
                        tool_calls::register(
                            &mut state.tools,
                            &mut state.messages,
                            id,
                            (msg_idx, part_idx),
                        );
                    }
                }
                state.messages.push(msg);
            }
            TOOL_RESULT_ENTRY => {
                apply_tool_result(*entry_id, record, ts, &mut state)?;
            }
            WIDGET_SEND_ENTRY => {
                if let Some(msg) = decode_widget_send(*entry_id, record, ts, catalog) {
                    state.messages.push(msg);
                } else if let Some(msg) = decode_other_entry(*entry_id, kind, record, ts) {
                    state.messages.push(msg);
                }
            }
            _ => {
                if let Some(msg) = decode_other_entry(*entry_id, kind, record, ts) {
                    if first_prompt.is_none()
                        && msg.role == Role::User
                        && msg.automated != Some(true)
                    {
                        first_prompt = message_title(&msg);
                    }
                    state.messages.push(msg);
                }
            }
        }
    }

    for (msg_idx, children) in state.msg_subagents {
        if children.len() == 1
            && let Some(msg) = state.messages.get_mut(msg_idx)
            && msg.role == Role::Assistant
            && msg.subagent_id.is_none()
        {
            msg.subagent_id = children.into_iter().next();
        }
    }

    finish_messages(&mut state.messages);
    Ok(ParsedTranscript {
        messages: state.messages,
        models,
        pruned,
        first_prompt,
        first_time,
        last_time,
    })
}

fn first_model_message(record: &Value) -> Option<&Value> {
    record["model"]
        .as_array()?
        .first()
        .filter(|v| v.is_object())
}

fn timestamp_ms(value: &Value) -> Option<i64> {
    if let Some(ms) = value.as_i64() {
        return (ms > 0).then_some(ms);
    }
    if let Some(ms) = value.as_f64().filter(|v| v.is_finite() && *v > 0.0) {
        return Some(ms as i64);
    }
    let ms = parse_timestamp_str(value.as_str()?);
    (ms > 0.0).then_some(ms as i64)
}

fn entry_timestamp(record: &Value, kind: &str) -> i64 {
    if kind == CHAT_ENTRY
        && let Some(ms) = timestamp_ms(&record["data"]["sentAt"])
    {
        return ms;
    }
    first_model_message(record)
        .and_then(|msg| timestamp_ms(&msg["timestamp"]))
        .unwrap_or(0)
}

// pi.harness.input prepends `<sender/>` (plus an optional chat digest block when `data.chat`
// is present) and appends mention expansion blocks totaling `sum(mention.blocks)`. Keep image
// blocks inside mention expansions so attached screenshots remain attached to the user turn.
fn said_parts(content: &Value, data: &Value) -> Value {
    let Some(items) = content.as_array() else {
        return content.clone();
    };
    let start = usize::from(data.get("chat").is_some_and(Value::is_object)) + 1;
    let expansions: usize = data["mentions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|mention| mention["blocks"].as_u64())
        .filter_map(|blocks| usize::try_from(blocks).ok())
        .sum();
    let end = items.len().saturating_sub(expansions);
    let mut kept = if start < end {
        items[start..end].to_vec()
    } else {
        Vec::new()
    };
    if end < items.len() {
        for item in &items[end..] {
            if item["type"] == "image" {
                kept.push(item.clone());
            }
        }
    }
    Value::Array(kept)
}

fn decode_harness_input(
    entry_id: i64,
    record: &Value,
    ts: f64,
    links: &SubagentLinks,
) -> Option<Message> {
    let source = first_model_message(record)?;
    let data = &record["data"];
    let content = said_parts(&source["content"], data);
    let parts = pi::content_parts(&content, ts);
    if parts.is_empty() {
        return None;
    }
    let mut msg = message(entry_id.to_string(), Role::User, ts, parts);
    msg.cost = None;

    let author = &data["author"];
    if author.is_object() {
        let author_kind = author["kind"].as_str().unwrap_or("");
        if author_kind == "subagent" {
            let conv_key = text(&author["conversation"]);
            msg.subagent_id = links.child_id(conv_key.trim());
            let name = author["name"].as_str().map(str::trim).unwrap_or("");
            if !name.is_empty() {
                msg.nickname = Some(name.to_owned());
            }
            msg.automated = Some(true);
        } else if !matches!(author_kind, "person" | "conversation" | "") {
            msg.automated = Some(true);
        }
    }
    Some(msg)
}

fn apply_tool_result(
    entry_id: i64,
    record: &Value,
    ts: f64,
    state: &mut TranscriptState<'_>,
) -> Result<()> {
    let Some(source) = first_model_message(record) else {
        return Ok(());
    };
    let tool_name = source["toolName"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("tool");
    let call_id = source["toolCallId"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| entry_id.to_string());

    let diagnostics = record["data"]["diagnostics"].as_array();
    let has_diagnostics = diagnostics.is_some_and(|items| !items.is_empty());
    // Durable appends rendered diagnostics as the last content item of pi.tool-result.
    let raw_content = &source["content"];
    let sliced_content;
    let effective_content = if has_diagnostics
        && let Some(items) = raw_content.as_array()
        && !items.is_empty()
    {
        sliced_content = Value::Array(items[..items.len() - 1].to_vec());
        &sliced_content
    } else {
        raw_content
    };
    let output_parts = pi::content_parts(effective_content, ts);
    let output_empty = output_parts.is_empty();
    let output = serde_json::to_value(output_parts)?;

    let last_diag_code = diagnostics
        .and_then(|items| items.last())
        .and_then(|item| item["code"].as_str());
    let (status, is_error) = match last_diag_code {
        Some("interrupted") => (ToolPartStatus::Error, true),
        Some("aborted" | "abandoned") => (ToolPartStatus::Unknown, false),
        _ if source["isError"] == true => (ToolPartStatus::Error, true),
        _ => (ToolPartStatus::Completed, false),
    };

    let error_value = if is_error {
        let diag_error = diagnostics.and_then(|items| {
            let joined = items
                .iter()
                .filter(|item| item["severity"] == "error")
                .filter_map(|item| item["message"].as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            (!joined.is_empty()).then_some(Value::String(joined))
        });
        source
            .get("error")
            .or_else(|| source.get("errorMessage"))
            .or_else(|| {
                output_empty
                    .then(|| source["details"].get("error"))
                    .flatten()
            })
            .filter(|value| !value.is_null() && value.as_str().is_none_or(|s| !s.trim().is_empty()))
            .cloned()
            .or(diag_error)
    } else {
        None
    };

    if let Some(&(msg_idx, part_idx)) = state.tools.get(&call_id) {
        let mut parent_tool = None;
        if let Some(MessagePart::Tool {
            tool,
            state: tool_state,
            ..
        }) = state
            .messages
            .get_mut(msg_idx)
            .and_then(|msg| msg.parts.get_mut(part_idx))
            && tool_state.status == ToolPartStatus::Running
        {
            tool_state.output = Some(output);
            tool_state.status = status;
            if let Some(error) = error_value {
                tool_state.error = Some(error);
            }
            if let Some(details) = source.get("details").filter(|v| !v.is_null()) {
                tool_state.metadata = Some(details.clone());
            }
            if let Some(child_id) = state.links.resolve_tool(
                tool,
                tool_state.input.as_ref(),
                None,
                source.get("details"),
            ) {
                state
                    .msg_subagents
                    .entry(msg_idx)
                    .or_default()
                    .insert(child_id);
            }
            parent_tool = Some(tool.clone());
        }
        if let Some(parent_tool) = parent_tool {
            let (expanded, child_ids) = expand_codemode_calls(
                source,
                &parent_tool,
                &call_id,
                ts,
                state.links,
                state.catalog,
                &mut state.widget_write_counts,
            );
            for child_id in child_ids {
                state
                    .msg_subagents
                    .entry(msg_idx)
                    .or_default()
                    .insert(child_id);
            }
            if !expanded.is_empty() {
                let added = expanded.len();
                let insert_at = part_idx + 1;
                state.messages[msg_idx]
                    .parts
                    .splice(insert_at..insert_at, expanded);
                for (other_msg, other_part) in state.tools.values_mut() {
                    if *other_msg == msg_idx && *other_part > part_idx {
                        *other_part += added;
                    }
                }
            }
        }
        return Ok(());
    }

    let mut metadata = source.get("details").filter(|v| !v.is_null()).cloned();
    enrich_pi_tool_metadata(
        tool_name,
        None,
        None,
        &[],
        state.catalog,
        &mut state.widget_write_counts,
        &mut metadata,
    );
    let mut msg = message(
        entry_id.to_string(),
        Role::Tool,
        ts,
        vec![MessagePart::Tool {
            tool: tool_name.to_owned(),
            title: Some(format!("Tool: {}", pi_tool_display_title(tool_name))),
            call_id: Some(call_id),
            time_created: Some(ts),
            state: Box::new(ToolState {
                status,
                input: Some(json!({})),
                output: Some(output),
                error: error_value,
                metadata,
            }),
        }],
    );
    msg.cost = None;
    msg.subagent_id = state
        .links
        .resolve_tool(tool_name, None, None, source.get("details"));
    state.messages.push(msg);
    Ok(())
}

fn expand_codemode_calls(
    source: &Value,
    parent_tool: &str,
    parent_call_id: &str,
    ts: f64,
    links: &SubagentLinks,
    catalog: &CatalogContext<'_>,
    widget_write_counts: &mut HashMap<String, i64>,
) -> (Vec<MessagePart>, Vec<String>) {
    let is_codemode = parent_tool.eq_ignore_ascii_case(CODEMODE_TOOL)
        || source["toolName"]
            .as_str()
            .is_some_and(|name| name.trim().eq_ignore_ascii_case(CODEMODE_TOOL));
    if !is_codemode {
        return (Vec::new(), Vec::new());
    }
    let Some(detail_calls) = source["details"]["calls"].as_array() else {
        return (Vec::new(), Vec::new());
    };
    let parsed_args: Vec<Value> = detail_calls
        .iter()
        .map(|detail| match detail.get("args") {
            Some(Value::String(raw)) => pi::parse_codemode_args(raw),
            Some(other) if !other.is_null() => other.clone(),
            _ => json!({}),
        })
        .collect();
    let sibling_things: Vec<String> = detail_calls
        .iter()
        .zip(&parsed_args)
        .filter_map(|(detail, args)| {
            detail["subject"]["thing"]
                .as_str()
                .or_else(|| args["widget"].as_str())
                .or_else(|| args["thing"].as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .collect();
    let mut parts = Vec::with_capacity(detail_calls.len());
    let mut child_ids = Vec::new();
    for (idx, (detail, arguments)) in detail_calls.iter().zip(parsed_args).enumerate() {
        let name = detail["name"].as_str().map(str::trim).unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let call_id = match detail.get("id") {
            Some(Value::String(id)) if !id.trim().is_empty() => id.trim().to_owned(),
            Some(Value::Number(id)) => {
                if parent_call_id.is_empty() {
                    format!("c{id}")
                } else {
                    format!("{parent_call_id}/c{id}")
                }
            }
            _ => {
                if parent_call_id.is_empty() {
                    format!("codemode/{}", idx + 1)
                } else {
                    format!("{parent_call_id}/{}", idx + 1)
                }
            }
        };
        let error = detail
            .get("error")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| Value::String(s.to_owned()));
        let status = match detail.get("status").and_then(Value::as_str) {
            Some("ok" | "completed") => ToolPartStatus::Completed,
            Some("error" | "failed") => ToolPartStatus::Error,
            Some("cancelled" | "running" | "unfinished" | "unknown") => ToolPartStatus::Unknown,
            _ if error.is_some() => ToolPartStatus::Error,
            _ => ToolPartStatus::Completed,
        };
        let mut metadata = Map::new();
        for key in ["durationMs", "subject"] {
            if let Some(value) = detail.get(key).filter(|v| !v.is_null()) {
                metadata.insert(key.into(), value.clone());
            }
        }
        let mut metadata_opt = (!metadata.is_empty()).then_some(Value::Object(metadata));
        enrich_pi_tool_metadata(
            name,
            Some(&arguments),
            detail.get("subject"),
            &sibling_things,
            catalog,
            widget_write_counts,
            &mut metadata_opt,
        );
        if let Some(child_id) =
            links.resolve_tool(name, Some(&arguments), detail.get("subject"), None)
        {
            child_ids.push(child_id);
        }
        parts.push(MessagePart::Tool {
            tool: name.to_owned(),
            title: Some(format!("Tool: {}", pi_tool_display_title(name))),
            call_id: Some(call_id),
            time_created: Some(ts),
            state: Box::new(ToolState {
                status,
                input: Some(arguments),
                output: None,
                error,
                metadata: metadata_opt,
            }),
        });
    }
    (parts, child_ids)
}

fn insert_metadata(metadata: &mut Option<Value>, key: &str, value: Value) {
    let map = match metadata {
        Some(Value::Object(map)) => map,
        slot => {
            *slot = Some(Value::Object(Map::new()));
            match slot.as_mut() {
                Some(Value::Object(map)) => map,
                _ => unreachable!(),
            }
        }
    };
    map.entry(key.to_owned()).or_insert(value);
}

fn enrich_pi_tool_metadata(
    tool: &str,
    args: Option<&Value>,
    subject: Option<&Value>,
    sibling_things: &[String],
    catalog: &CatalogContext<'_>,
    widget_write_counts: &mut HashMap<String, i64>,
    metadata: &mut Option<Value>,
) {
    if let Some(action) = tool.strip_prefix(WIDGET_TOOL_PREFIX) {
        let arg_name = args
            .and_then(|v| v["name"].as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let widget_id = args
            .and_then(|v| v["widget"].as_str())
            .or_else(|| subject.and_then(|v| v["thing"].as_str()))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                (action == "make")
                    .then(|| {
                        sibling_things
                            .iter()
                            .find(|id| {
                                catalog.widget_versions.contains_key(id.as_str())
                                    || arg_name.is_some_and(|n| catalog.thing_name(id) == Some(n))
                            })
                            .map(String::as_str)
                            .or_else(|| arg_name.and_then(|name| catalog.widget_by_name(name)))
                    })
                    .flatten()
            });
        let widget_name = arg_name
            .or_else(|| widget_id.and_then(|id| catalog.thing_name(id)))
            .map(str::to_owned);
        if let Some(id) = widget_id {
            insert_metadata(metadata, "widgetId", Value::String(id.to_owned()));
        }
        if let Some(name) = widget_name {
            insert_metadata(metadata, "widgetName", Value::String(name));
        }
        if matches!(action, "make" | "write" | "edit")
            && let Some(id) = widget_id
        {
            let target_version = match action {
                "make" => {
                    widget_write_counts.insert(id.to_owned(), 1);
                    Some(1)
                }
                _ => {
                    let count = widget_write_counts.entry(id.to_owned()).or_insert(1);
                    *count += 1;
                    Some(*count)
                }
            };
            let existing_html_len = args.and_then(|v| v["html"].as_str()).map_or(0, str::len);
            if let Some((ver, html)) = catalog
                .widget_version_html(id, target_version)
                .or_else(|| catalog.widget_version_html(id, None))
            {
                insert_metadata(metadata, "version", json!(ver));
                if existing_html_len < html.len() {
                    insert_metadata(metadata, "html", Value::String(html.to_owned()));
                }
            }
        }
        return;
    }

    if tool == WORKSPACE_OPEN_TOOL
        && let Some(thing_id) = args
            .and_then(|v| v["thing"].as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        && let Some(name) = catalog.thing_name(thing_id)
    {
        insert_metadata(metadata, "thingName", Value::String(name.to_owned()));
    }
}

fn decode_widget_send(
    entry_id: i64,
    record: &Value,
    ts: f64,
    catalog: &CatalogContext<'_>,
) -> Option<Message> {
    let data = &record["data"];
    let drawn = &data["drawn"];
    if !drawn.is_object() {
        return None;
    }
    let widget = drawn["widget"].as_str().map(str::trim).unwrap_or("");
    let name = drawn["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            (!widget.is_empty())
                .then(|| catalog.thing_name(widget))
                .flatten()
        })
        .unwrap_or("Widget");
    let version = drawn["version"].as_i64().filter(|v| *v > 0);
    let raw_json = drawn["json"].as_str().map(str::trim).unwrap_or("");
    let payload = if raw_json.is_empty() {
        Value::Null
    } else {
        serde_json::from_str::<Value>(raw_json)
            .unwrap_or_else(|_| Value::String(raw_json.to_owned()))
    };
    let mut input = Map::new();
    if !widget.is_empty() {
        input.insert("widget".into(), Value::String(widget.to_owned()));
    }
    input.insert("name".into(), Value::String(name.to_owned()));
    if let Some(version) = version {
        input.insert("version".into(), json!(version));
    }
    let mut msg = message(
        entry_id.to_string(),
        Role::User,
        ts,
        vec![MessagePart::Tool {
            tool: WIDGET_SEND_TOOL.into(),
            title: Some(format!("Tool: {}", pi_tool_display_title(WIDGET_SEND_TOOL))),
            call_id: None,
            time_created: Some(ts),
            state: Box::new(ToolState {
                status: ToolPartStatus::Completed,
                input: Some(Value::Object(input)),
                output: (!payload.is_null()).then_some(payload),
                error: None,
                metadata: None,
            }),
        }],
    );
    msg.mode = Some("widget".into());
    msg.cost = None;
    if data["author"]["kind"].as_str() != Some("person") {
        msg.automated = Some(true);
    }
    Some(msg)
}

fn decode_other_entry(entry_id: i64, kind: &str, record: &Value, ts: f64) -> Option<Message> {
    let data = &record["data"];
    if data["harness"] == "drawn" {
        let source = first_model_message(record)?;
        let content = match source["content"].as_array() {
            Some(items) if items.len() > 1 => Value::Array(items[1..].to_vec()),
            _ => source["content"].clone(),
        };
        let parts = pi::content_parts(&content, ts);
        if parts.is_empty() {
            return None;
        }
        let mut msg = message(entry_id.to_string(), Role::User, ts, parts);
        msg.cost = None;
        if data["author"]["kind"].as_str() != Some("person") {
            msg.automated = Some(true);
        }
        return Some(msg);
    }
    if kind == REPLY_ENTRY
        && let Some(answer) = data["answer"]["text"]
            .as_str()
            .map(str::trim)
            .filter(|v| !v.is_empty())
        && let Some(part) = text_part(answer, ts)
    {
        let mut msg = message(entry_id.to_string(), Role::User, ts, vec![part]);
        msg.cost = None;
        msg.automated = Some(true);
        return Some(msg);
    }
    let source = first_model_message(record)?;
    let parts = pi::content_parts(&source["content"], ts);
    if parts.is_empty() {
        return None;
    }
    let mut msg = message(entry_id.to_string(), Role::User, ts, parts);
    msg.cost = None;
    msg.automated = Some(true);
    Some(msg)
}

fn compaction_text(record: &Value) -> Option<String> {
    let raw = model_plain_text(record)?;
    let unwrapped = raw
        .strip_prefix(SUMMARY_PREFIX)
        .and_then(|rest| rest.strip_suffix(SUMMARY_SUFFIX))
        .unwrap_or(&raw)
        .trim();
    (!unwrapped.is_empty()).then(|| unwrapped.to_owned())
}

fn model_plain_text(record: &Value) -> Option<String> {
    let source = first_model_message(record)?;
    let text = match &source["content"] {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .filter(|item| item["type"] == "text")
            .filter_map(|item| item["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n\n"),
        _ => return None,
    };
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn conversation_field(value: Option<&Value>) -> Option<&str> {
    value?
        .get("conversation")?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn message_title(message: &Message) -> Option<String> {
    message.parts.iter().find_map(|part| match part {
        MessagePart::Text { text, .. } => title(text),
        _ => None,
    })
}
