use super::{ClaudeRecord, ToolUseResultMeta, common::*, output_parts, user_parts};
use crate::agents::tool_calls;
use crate::{
    model::*,
    pricing::{Pricing, priced_model},
};
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Clone)]
pub(super) struct Transcript {
    agent: String,
    pub(super) messages: Vec<Message>,
    current: Option<usize>,
    latest_text: Option<usize>,
    tools: HashMap<String, (usize, usize)>,
    uuid_tools: HashMap<String, Vec<String>>,
    requests: HashMap<String, usize>,
    part_flags: HashMap<usize, (bool, bool)>,
}
impl Transcript {
    pub(super) fn new(agent: &str) -> Self {
        Self {
            agent: agent.into(),
            messages: Vec::new(),
            current: None,
            latest_text: None,
            tools: HashMap::new(),
            uuid_tools: HashMap::new(),
            requests: HashMap::new(),
            part_flags: HashMap::new(),
        }
    }
    fn begin(&mut self) {
        self.current = None;
        self.latest_text = None;
    }
    fn assistant(
        &mut self,
        part: MessagePart,
        id: &str,
        time: f64,
        model: Option<&str>,
        subagent: Option<&String>,
    ) -> usize {
        let is_tool = matches!(part, MessagePart::Tool { .. });
        let is_text = matches!(part, MessagePart::Text { .. });
        let target = if is_tool {
            self.latest_text.or(self.current)
        } else {
            self.current.filter(|i| {
                let (has_text, has_tool) = self.part_flags.get(i).copied().unwrap_or_default();
                !has_tool && (is_text || !has_text)
            })
        };
        let index = target.unwrap_or_else(|| {
            let mut m = message(id.into(), Role::Assistant, time, Vec::new());
            m.agent = Some(self.agent.clone());
            m.model = model.map(str::to_owned);
            if is_tool {
                m.mode = Some("tool".into());
            }
            self.messages.push(m);
            self.messages.len() - 1
        });
        let m = &mut self.messages[index];
        if m.id.is_empty() {
            m.id = id.into();
        }
        if m.model.is_none() {
            m.model = model.map(str::to_owned);
        }
        if let Some(subagent) = subagent {
            m.subagent_id = Some(subagent.clone());
        }
        let duplicate = match (&part, m.parts.last()) {
            (MessagePart::Text { text: a, .. }, Some(MessagePart::Text { text: b, .. }))
            | (
                MessagePart::Reasoning { text: a, .. },
                Some(MessagePart::Reasoning { text: b, .. }),
            ) => a == b,
            _ => false,
        };
        if !duplicate {
            let call = match &part {
                MessagePart::Tool {
                    call_id: Some(id), ..
                } if !id.is_empty() => Some((id.clone(), (index, m.parts.len()))),
                _ => None,
            };
            m.parts.push(part);
            if let Some((id, at)) = call {
                tool_calls::register(&mut self.tools, &mut self.messages, &id, at);
            }
            let flags = self.part_flags.entry(index).or_default();
            flags.0 |= is_text;
            flags.1 |= is_tool;
        }
        self.current = Some(index);
        if is_text {
            self.latest_text = Some(index);
        }
        index
    }
    fn backfill(
        &mut self,
        id: &str,
        output: Vec<MessagePart>,
        updates: &ToolUseResultMeta,
        is_error: bool,
    ) -> Result<(), Vec<MessagePart>> {
        if !self.tools.contains_key(id) {
            return Err(output);
        }
        let Some(state) = tool_calls::pending(&self.tools, &mut self.messages, id) else {
            return Ok(());
        };
        let status = if is_error || updates.failed {
            ToolPartStatus::Error
        } else {
            ToolPartStatus::Completed
        };
        state.output = Some(serde_json::to_value(output).unwrap());
        state.status = status;
        if let Some(name) = &updates.command_name {
            state.metadata = Some(json!({"commandName": name}));
        }
        Ok(())
    }
    fn fallback(&mut self, id: &str, time: f64, parts: Vec<MessagePart>) {
        if !parts.is_empty() {
            self.messages
                .push(message(id.into(), Role::Tool, time, parts));
        }
    }
    pub(super) fn convert(
        &mut self,
        mut record: ClaudeRecord<'_>,
        children: &HashMap<String, String>,
        pricing: &Pricing,
    ) {
        let time = record.timestamp;
        let id = record.uuid.as_ref();
        match record.kind.as_deref() {
            Some("assistant") => {
                let raw = &mut record.message;
                let model = raw["model"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let model_ref = model.as_deref();
                let key = record
                    .request_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| id.trim());
                let has_usage = raw["usage"].is_object() && !key.is_empty();
                let mut usage_index = if has_usage {
                    self.requests.get(key).copied()
                } else {
                    None
                };
                if has_usage && usage_index.is_none() {
                    self.begin();
                }
                let mut calls = Vec::new();
                if let Some(items) = raw.get_mut("content").and_then(Value::as_array_mut) {
                    for part in items.iter_mut() {
                        let converted = match part["type"].as_str() {
                            Some("text") => text_part(&text_cow(&part["text"]), time),
                            Some("thinking") => {
                                let text = clean(&text_cow(&part["thinking"]));
                                (!text.is_empty()).then_some(MessagePart::Reasoning {
                                    text,
                                    time_created: Some(time),
                                })
                            }
                            Some("tool_use") => {
                                let tool = text(&part["name"]);
                                let call = text(&part["id"]);
                                if !call.trim().is_empty() {
                                    calls.push(call.trim().to_owned());
                                }
                                let input = part
                                    .get_mut("input")
                                    .map(Value::take)
                                    .filter(|v| !v.is_null())
                                    .unwrap_or_else(|| json!({}));
                                Some(MessagePart::Tool {
                                    title: Some(format!("Tool: {tool}")),
                                    tool,
                                    call_id: Some(call),
                                    time_created: Some(time),
                                    state: Box::new(ToolState {
                                        status: ToolPartStatus::Running,
                                        input: Some(input),
                                        output: Some(Value::Null),
                                        error: None,
                                        metadata: None,
                                    }),
                                })
                            }
                            _ => None,
                        };
                        if let Some(part) = converted {
                            let subagent = if let MessagePart::Tool {
                                call_id: Some(id), ..
                            } = &part
                            {
                                children.get(id.trim())
                            } else {
                                None
                            };
                            let i = self.assistant(part, id, time, model_ref, subagent);
                            usage_index.get_or_insert(i);
                        }
                    }
                }
                if !calls.is_empty() {
                    self.uuid_tools.insert(id.to_owned(), calls);
                }
                if has_usage {
                    let i = usage_index.unwrap_or_else(|| {
                        let mut m = message(id.to_owned(), Role::Assistant, time, Vec::new());
                        m.agent = Some(self.agent.clone());
                        m.model = model.clone();
                        self.messages.push(m);
                        self.current = Some(self.messages.len() - 1);
                        self.messages.len() - 1
                    });
                    self.requests.insert(key.into(), i);
                    let primary_tokens = usage_tokens(&raw["usage"]);
                    let advisors = advisor_usages(&raw["usage"]);
                    let mut total_tokens = primary_tokens.clone();
                    let m = &mut self.messages[i];
                    m.model = model;
                    m.cost_inputs.clear();
                    let mut total_cost = 0.0;
                    let mut any_estimated = false;
                    if !is_synthetic_model(m.model.as_deref()) && has_usage_tokens(&primary_tokens)
                    {
                        let priced =
                            priced_model(m.model.as_deref(), raw["usage"]["speed"].as_str());
                        if let Some(cost) = pricing.estimate_tracked(
                            priced.as_deref(),
                            &primary_tokens,
                            0.0,
                            &mut m.cost_inputs,
                        ) {
                            total_cost += cost;
                            any_estimated = true;
                        }
                    }
                    for advisor in &advisors {
                        add_usage_tokens(&mut total_tokens, &advisor.tokens);
                        if !is_synthetic_model(advisor.model.as_deref())
                            && has_usage_tokens(&advisor.tokens)
                        {
                            let priced =
                                priced_model(advisor.model.as_deref(), advisor.speed.as_deref());
                            if let Some(cost) = pricing.estimate_tracked(
                                priced.as_deref(),
                                &advisor.tokens,
                                0.0,
                                &mut m.cost_inputs,
                            ) {
                                total_cost += cost;
                                any_estimated = true;
                            }
                        }
                    }
                    m.cost = Some(total_cost);
                    m.cost_source = any_estimated.then_some(CostSource::Estimated);
                    m.tokens = Some(total_tokens);
                    m.time_completed = Some(time);
                }
            }
            Some("user") => {
                let content = &record.message["content"];
                let visible = user_parts(content, time);
                if let Some(items) = content.as_array() {
                    let source = record.source_tool_assistant_uuid.trim();
                    for item in items.iter().filter(|i| i["type"] == "tool_result") {
                        let direct = text_cow(&item["tool_use_id"]);
                        let direct = direct.trim();
                        let resolved: std::borrow::Cow<'_, str> = if !direct.is_empty() {
                            std::borrow::Cow::Borrowed(direct)
                        } else {
                            self.uuid_tools
                                .get(source)
                                .filter(|ids| ids.len() == 1)
                                .map(|ids| std::borrow::Cow::Owned(ids[0].clone()))
                                .unwrap_or(std::borrow::Cow::Borrowed(""))
                        };
                        let output = output_parts(&item["content"], time);
                        if let Err(output) = self.backfill(
                            &resolved,
                            output,
                            &record.tool_use_result,
                            item["is_error"] == true,
                        ) {
                            self.fallback(id, time, output);
                        }
                    }
                }
                if !visible.is_empty() {
                    self.messages
                        .push(message(id.to_owned(), Role::User, time, visible));
                }
                self.begin();
            }
            Some("tool_result") => {
                self.fallback(id, time, output_parts(&record.message["content"], time));
                self.begin();
            }
            _ => {}
        }
    }
}
