use crate::{model::*, projects::path_identity};
use serde_json::Value;
use std::{borrow::Cow, collections::BTreeMap, path::Path};

pub fn text_cow(value: &Value) -> Cow<'_, str> {
    match value {
        Value::Null => Cow::Borrowed(""),
        Value::String(s) => Cow::Borrowed(s.as_str()),
        Value::Object(_) => Cow::Borrowed("[object Object]"),
        Value::Array(a) => Cow::Owned(a.iter().map(text).collect::<Vec<_>>().join(",")),
        _ => Cow::Owned(value.to_string()),
    }
}

pub fn text(value: &Value) -> String {
    text_cow(value).into_owned()
}

use super::super::message_text::clean_value_in_place as clean_value;
pub(in crate::agents) use super::super::message_text::{clean, clean_in_place, title};

pub fn message(id: String, role: Role, time: f64, parts: Vec<MessagePart>) -> Message {
    Message {
        cost_inputs: Vec::new(),
        cost_breakdown: None,
        id,
        role,
        agent: None,
        time_created: time,
        time_completed: None,
        mode: None,
        model: None,
        provider: None,
        tokens: None,
        cost: Some(0.0),
        cost_source: None,
        parts,
        subagent_id: None,
        nickname: None,
        automated: None,
    }
}

fn non_negative_number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|v| v.is_finite() && *v >= 0.0)
}

#[derive(Clone, Debug)]
pub struct AdvisorUsage {
    pub model: Option<String>,
    pub speed: Option<String>,
    pub tokens: MessageTokens,
}

pub fn usage_tokens(usage: &Value) -> MessageTokens {
    let n = |value: &Value| non_negative_number(value).unwrap_or(0.0);
    let read = n(&usage["cache_read_input_tokens"]);
    let create_5m = non_negative_number(&usage["cache_creation"]["ephemeral_5m_input_tokens"]);
    let create_1h = non_negative_number(&usage["cache_creation"]["ephemeral_1h_input_tokens"]);
    let create = non_negative_number(&usage["cache_creation_input_tokens"])
        .unwrap_or_else(|| create_5m.unwrap_or(0.0) + create_1h.unwrap_or(0.0));
    let create_1h = create_1h.unwrap_or(0.0);
    MessageTokens {
        input: Some(n(&usage["input_tokens"]) + read + create),
        output: Some(n(&usage["output_tokens"])),
        cache_read: Some(read),
        cache_create: Some(create),
        cache_create_1h: (create_1h > 0.0).then_some(create_1h),
        reasoning: None,
    }
}

pub fn advisor_usages(usage: &Value) -> Vec<AdvisorUsage> {
    let outer_speed = usage["speed"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(iterations) = usage["iterations"].as_array() else {
        return Vec::new();
    };
    iterations
        .iter()
        .filter(|item| item["type"] == "advisor_message")
        .map(|item| {
            let model = item["model"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let speed = item["speed"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or(outer_speed)
                .map(str::to_owned);
            AdvisorUsage {
                model,
                speed,
                tokens: usage_tokens(item),
            }
        })
        .collect()
}

pub fn add_usage_tokens(target: &mut MessageTokens, extra: &MessageTokens) {
    let sum = |a: Option<f64>, b: Option<f64>| match (a, b) {
        (Some(a), Some(b)) => Some(a + b),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    target.input = sum(target.input, extra.input);
    target.output = sum(target.output, extra.output);
    target.cache_read = sum(target.cache_read, extra.cache_read);
    target.cache_create = sum(target.cache_create, extra.cache_create);
    target.cache_create_1h = sum(target.cache_create_1h, extra.cache_create_1h);
    target.reasoning = sum(target.reasoning, extra.reasoning);
}

pub fn is_synthetic_model(model: Option<&str>) -> bool {
    model == Some("<synthetic>")
}

pub fn has_usage_tokens(tokens: &MessageTokens) -> bool {
    [
        tokens.input,
        tokens.output,
        tokens.cache_read,
        tokens.cache_create,
        tokens.cache_create_1h,
        tokens.reasoning,
    ]
    .into_iter()
    .flatten()
    .any(|value| value > 0.0)
}

pub fn text_part(value: &str, time: f64) -> Option<MessagePart> {
    let text = clean(value);
    (!text.is_empty()).then_some(MessagePart::Text {
        text,
        time_created: Some(time),
    })
}

pub fn finish_messages(messages: &mut Vec<Message>) {
    for message in messages.iter_mut() {
        message.parts.retain_mut(|part| match part {
            MessagePart::Text { text, .. }
            | MessagePart::Reasoning { text, .. }
            | MessagePart::Plan { text, .. } => {
                clean_in_place(text);
                !text.is_empty()
            }
            MessagePart::Tool { title, state, .. } => {
                if let Some(t) = title.as_mut() {
                    clean_in_place(t);
                    if t.is_empty() {
                        *title = None;
                    }
                }
                for v in [
                    &mut state.input,
                    &mut state.output,
                    &mut state.error,
                    &mut state.metadata,
                ]
                .into_iter()
                .flatten()
                {
                    clean_value(v);
                }
                true
            }
            _ => true,
        });
    }
    messages.retain(|m| {
        !m.parts.is_empty()
            || m.cost.unwrap_or(0.0) > 0.0
            || m.tokens.as_ref().is_some_and(|t| {
                [t.input, t.output, t.reasoning, t.cache_read, t.cache_create]
                    .into_iter()
                    .flatten()
                    .any(|v| v > 0.0)
            })
    });
}

pub fn stats(messages: &[Message]) -> SessionStats {
    let mut stats = SessionStats {
        message_count: messages.len(),
        ..Default::default()
    };
    let (mut read, mut create) = (0.0, 0.0);
    let mut estimated = false;
    for m in messages {
        if let Some(t) = &m.tokens {
            stats.total_input_tokens += t.input.unwrap_or(0.0);
            stats.total_output_tokens += t.output.unwrap_or(0.0);
            read += t.cache_read.unwrap_or(0.0);
            create += t.cache_create.unwrap_or(0.0);
        }
        stats.total_cost += m.cost.unwrap_or(0.0);
        stats.cost_inputs.extend(m.cost_inputs.iter().cloned());
        estimated |= m.cost_source == Some(CostSource::Estimated);
    }
    stats.total_cache_read_tokens = (read != 0.0).then_some(read);
    stats.total_cache_create_tokens = (create != 0.0).then_some(create);
    stats.cost_source = if estimated {
        Some(CostSource::Estimated)
    } else if stats.total_cost > 0.0 {
        Some(CostSource::Recorded)
    } else {
        None
    };
    stats
}

pub fn detail(
    reference: SessionReference,
    directory: String,
    title: String,
    created: f64,
    updated: f64,
    messages: Vec<Message>,
    models: BTreeMap<String, f64>,
) -> SessionDetail {
    let (project_identity, signature) = path_identity(&directory);
    let head = SessionHead {
        version: None,
        summary_files: None,
        reference,
        title,
        directory,
        display_title: None,
        parent_reference: None,
        project_identity,
        recorded_git_remotes: Vec::new(),
        project_identity_resolver_revision: Some("project-identity-v2".into()),
        project_identity_input_signature: Some(signature),
        time_created: created,
        time_updated: updated,
        stats: stats(&messages),
        model_usage: (!models.is_empty()).then_some(models),
        smart_tags: Vec::new(),
        smart_tags_source_updated_at: Some(updated),
        smart_tags_classifier_revision: Some("smart-tags-v1".into()),
    };
    let file_activity = super::super::file_activity::summarize(&head, &messages);
    SessionDetail {
        head,
        messages,
        detail_freshness: crate::model::DetailFreshness::Fresh,
        message_cursor: None,
        message_update: None,
        file_activity,
    }
}

pub fn mtime(path: &Path) -> anyhow::Result<f64> {
    Ok(crate::time::file_mtime_ms(path)?)
}

#[cfg(test)]
pub fn assert_reference(head: &SessionHead, detail: &SessionDetail, expected: &str) {
    let expected: Value = serde_json::from_str(expected).unwrap();
    for (actual, key) in [(head, "head"), (&detail.head, "detail")] {
        let wanted = &expected[key];
        assert_eq!(
            actual.reference,
            serde_json::from_value(wanted["reference"].clone()).unwrap()
        );
        assert_eq!(actual.title, wanted["title"].as_str().unwrap());
        assert_eq!(actual.directory, wanted["directory"].as_str().unwrap());
        assert_eq!(
            actual.time_created,
            wanted["time_created"].as_f64().unwrap()
        );
        assert_eq!(
            actual.time_updated,
            wanted["time_updated"].as_f64().unwrap()
        );
        assert_eq!(
            serde_json::to_value(&actual.stats).unwrap(),
            serde_json::to_value(
                serde_json::from_value::<SessionStats>(wanted["stats"].clone()).unwrap()
            )
            .unwrap()
        );
    }
    assert_eq!(
        head.model_usage,
        serde_json::from_value(expected["head"]["model_usage"].clone()).unwrap()
    );
    let messages: Vec<Message> =
        serde_json::from_value(expected["detail"]["messages"].clone()).unwrap();
    fn json_numbers(value: &mut Value) {
        match value {
            Value::Number(number) => {
                *number = serde_json::Number::from_f64(number.as_f64().unwrap()).unwrap()
            }
            Value::Array(values) => values.iter_mut().for_each(json_numbers),
            Value::Object(values) => values.values_mut().for_each(json_numbers),
            _ => {}
        }
    }
    let mut actual = serde_json::to_value(&detail.messages).unwrap();
    let mut expected = serde_json::to_value(messages).unwrap();
    json_numbers(&mut actual);
    json_numbers(&mut expected);
    assert_eq!(actual, expected);
}

#[derive(Debug)]
pub struct InvalidSession(pub &'static str);
impl std::fmt::Display for InvalidSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for InvalidSession {}

pub fn changed_sources(
    root: &Path,
    changed: &[std::path::PathBuf],
    previous: &[crate::agents::SessionRecord],
) -> anyhow::Result<std::collections::BTreeSet<std::path::PathBuf>> {
    let mut selected = std::collections::BTreeSet::new();
    for path in changed {
        if !path.starts_with(root) && !root.starts_with(path) {
            continue;
        }
        let path = if root.starts_with(path) {
            root
        } else {
            path.as_path()
        };
        for old in previous.iter().filter(|old| old.source.starts_with(path)) {
            selected.insert(old.source.clone());
        }
        match std::fs::metadata(path) {
            Ok(meta) if meta.is_dir() => {
                for entry in walkdir::WalkDir::new(path).follow_links(false) {
                    let entry = entry?;
                    if entry.file_type().is_file()
                        && entry.path().extension().is_some_and(|e| e == "jsonl")
                    {
                        selected.insert(entry.into_path());
                    }
                }
            }
            Ok(_) if path.extension().is_some_and(|e| e == "jsonl") => {
                selected.insert(path.to_owned());
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if path.extension().is_some_and(|e| e == "jsonl") {
                    selected.insert(path.to_owned());
                }
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(selected)
}
