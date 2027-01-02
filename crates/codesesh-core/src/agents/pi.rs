use super::{ParsedSession, claudecode::common::*, jsonl::timestamp, tool_calls};
use crate::{model::*, pricing::Pricing};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::File,
    io::{BufReader, Seek, SeekFrom},
    path::Path,
};
use walkdir::WalkDir;

pub fn scan(root: &Path, pricing: &Pricing) -> Result<Vec<ParsedSession>> {
    scan_as(root, "pi", pricing)
}

pub(super) fn scan_as(root: &Path, agent: &str, pricing: &Pricing) -> Result<Vec<ParsedSession>> {
    let nested = root.join("agent/sessions");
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
    let mut sessions = Vec::new();
    for entry in WalkDir::new(root).follow_links(false) {
        let entry = entry.context("enumerating Pi sources")?;
        if !entry.file_type().is_file() || entry.path().extension().is_none_or(|e| e != "jsonl") {
            continue;
        }
        let result = match parse_as(entry.path(), agent, pricing, root) {
            Err(error) if error.is::<InvalidSession>() => continue,
            result => result?,
        };
        if let Some(detail) = result {
            sessions.push(ParsedSession {
                source: entry.into_path(),
                head: detail.head.clone(),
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

pub fn scan_changed(
    root: &Path,
    pricing: &Pricing,
    changed_paths: &[std::path::PathBuf],
    previous: &[crate::agents::SessionRecord],
) -> Result<super::ScanDelta> {
    scan_changed_as(root, "pi", pricing, changed_paths, previous)
}

pub(super) fn scan_changed_as(
    root: &Path,
    agent: &str,
    pricing: &Pricing,
    changed_paths: &[std::path::PathBuf],
    previous: &[crate::agents::SessionRecord],
) -> Result<super::ScanDelta> {
    let nested = root.join("agent/sessions");
    let root = if nested.is_dir() {
        nested.as_path()
    } else {
        root
    };
    let sources = changed_sources(root, changed_paths, previous)?;
    let mut upserts = Vec::new();
    let mut removed = Vec::new();
    for source in sources {
        let old: Vec<_> = previous.iter().filter(|old| old.source == source).collect();
        let parsed = match std::fs::metadata(&source) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
            Ok(_) => match parse_as(&source, agent, pricing, root) {
                Err(error) if error.is::<InvalidSession>() && old.is_empty() => None,
                result => result?,
            },
        };
        for old in old {
            if parsed
                .as_ref()
                .is_none_or(|detail| detail.head.reference != old.head.reference)
            {
                removed.push(old.head.reference.clone());
            }
        }
        if let Some(detail) = parsed {
            upserts.push(ParsedSession {
                source,
                head: detail.head.clone(),
                detail,
            });
        }
    }
    Ok(super::ScanDelta {
        upserts,
        removed,
        complete: false,
    })
}

fn time(entry: &Value) -> f64 {
    entry["timestamp"]
        .as_str()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|n| n.is_finite())
        .unwrap_or_else(|| timestamp(entry))
}

fn coerced_number(value: &Value) -> Option<f64> {
    match value {
        Value::Null => Some(0.0),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::Number(n) => n.as_f64(),
        Value::String(s) if s.trim().is_empty() => Some(0.0),
        Value::String(s) => s.trim().parse().ok(),
        Value::Array(a) => coerced_number(&Value::String(
            a.iter().map(text).collect::<Vec<_>>().join(","),
        )),
        _ => None,
    }
}

fn content(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(|v| match v["type"].as_str() {
                Some("text") => Some(text(&v["text"])),
                Some("image") => Some("[image]".into()),
                _ => None,
            })
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn text_parts(value: &Value, time: f64) -> Vec<MessagePart> {
    text_part(&content(value), time).into_iter().collect()
}

fn image_part(item: &Value, time: f64) -> Option<MessagePart> {
    let has_data = item["data"]
        .as_str()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    let mut mime = item["mimeType"]
        .as_str()
        .or_else(|| item["mime_type"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let raw_url = item["url"]
        .as_str()
        .or_else(|| item["uri"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let (url, had_inline_url) = match raw_url {
        Some(raw) => match crate::inline_images::parse_inline_image_data_uri(raw) {
            Some(inferred) => {
                if mime.is_none() {
                    mime = Some(inferred.to_ascii_lowercase());
                }
                (None, true)
            }
            None => (Some(raw.to_owned()), false),
        },
        None => (None, false),
    };
    if ((has_data || had_inline_url) && mime.is_some()) || url.is_some() {
        Some(MessagePart::Image {
            url,
            data: None,
            mime_type: mime,
            time_created: Some(time),
        })
    } else {
        None
    }
}

pub(super) fn content_parts(value: &Value, time: f64) -> Vec<MessagePart> {
    match value {
        Value::String(s) => text_part(s, time).into_iter().collect(),
        Value::Array(items) => {
            let mut parts = Vec::new();
            let mut buffered = Vec::<String>::new();
            let flush = |buffered: &mut Vec<String>, parts: &mut Vec<MessagePart>| {
                if !buffered.is_empty() {
                    let joined = buffered.join("\n");
                    buffered.clear();
                    parts.extend(text_part(&joined, time));
                }
            };
            for item in items {
                match item["type"].as_str() {
                    Some("text") => {
                        let value = text(&item["text"]);
                        if !value.is_empty() {
                            buffered.push(value);
                        }
                    }
                    Some("image") => {
                        flush(&mut buffered, &mut parts);
                        parts.extend(image_part(item, time));
                    }
                    _ => {}
                }
            }
            flush(&mut buffered, &mut parts);
            parts
        }
        _ => Vec::new(),
    }
}

fn effective_content<'a>(original: &'a Value, replacement: Option<&'a Value>) -> &'a Value {
    match replacement {
        Some(value) if !value.is_null() => value.get("content").unwrap_or(value),
        _ => original,
    }
}

pub(super) fn parse_codemode_args(raw: &str) -> Value {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return json!({});
    }
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        return value;
    }
    if let Some(partial) = parse_truncated_json_object(trimmed) {
        return Value::Object(partial);
    }
    Value::String(raw.to_owned())
}

// details.calls truncates long JSON args strings; recover complete leading fields (such as path)
// when nestedCalls omitted arguments over its byte cap.
fn parse_truncated_json_object(raw: &str) -> Option<serde_json::Map<String, Value>> {
    let mut rest = raw.strip_prefix('{')?.trim_start();
    let mut map = serde_json::Map::new();
    while !rest.is_empty() && !rest.starts_with('}') {
        let mut key_de = serde_json::Deserializer::from_str(rest).into_iter::<String>();
        let Ok(key) = key_de.next()? else {
            break;
        };
        rest = rest[key_de.byte_offset()..].trim_start();
        let Some(after_colon) = rest.strip_prefix(':') else {
            break;
        };
        rest = after_colon.trim_start();
        let mut val_de = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
        let Ok(val) = val_de.next()? else {
            break;
        };
        let tail = rest[val_de.byte_offset()..].trim_start();
        let complete = matches!(val, Value::String(_) | Value::Array(_) | Value::Object(_))
            || tail.starts_with(',')
            || tail.starts_with('}');
        if !complete {
            break;
        }
        map.insert(key, val);
        if let Some(after_comma) = tail.strip_prefix(',') {
            rest = after_comma.trim_start();
        } else {
            break;
        }
    }
    (!map.is_empty()).then_some(map)
}

fn nested_tool_part(
    nested: Option<&Value>,
    detail: Option<&Value>,
    parent_call_id: &str,
    index: usize,
    ts: f64,
) -> Option<MessagePart> {
    let field = |key: &str| {
        nested
            .and_then(|v| v.get(key))
            .filter(|v| !v.is_null())
            .or_else(|| detail.and_then(|v| v.get(key)).filter(|v| !v.is_null()))
    };
    let tool = field("name").and_then(Value::as_str).unwrap_or("").trim();
    if tool.is_empty() {
        return None;
    }
    let call_id = field("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            (!parent_call_id.is_empty()).then(|| format!("{parent_call_id}/{}", index + 1))
        });
    let input = if let Some(args) = field("arguments") {
        args.clone()
    } else if let Some(args) = field("args") {
        match args {
            Value::String(s) => parse_codemode_args(s),
            other => other.clone(),
        }
    } else {
        json!({})
    };
    let error = field("error")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| Value::String(s.to_owned()));
    let status = match field("status").and_then(Value::as_str) {
        Some("ok" | "completed") => ToolPartStatus::Completed,
        Some("error" | "failed") => ToolPartStatus::Error,
        Some("unfinished" | "cancelled" | "unknown") => ToolPartStatus::Unknown,
        _ if error.is_some() => ToolPartStatus::Error,
        _ => ToolPartStatus::Completed,
    };
    let mut metadata = serde_json::Map::new();
    for key in ["durationMs", "cost", "argumentsBytes"] {
        if let Some(value) = field(key) {
            metadata.insert(key.into(), value.clone());
        }
    }
    Some(MessagePart::Tool {
        title: Some(format!("Tool: {tool}")),
        tool: tool.to_owned(),
        call_id,
        time_created: Some(ts),
        state: Box::new(ToolState {
            status,
            input: Some(input),
            output: None,
            error,
            metadata: (!metadata.is_empty()).then_some(Value::Object(metadata)),
        }),
    })
}

fn nested_tool_parts(
    raw: &Value,
    parent_tool: &str,
    parent_call_id: &str,
    ts: f64,
) -> Vec<MessagePart> {
    let nested_calls = raw["nestedCalls"]["calls"].as_array();
    let is_codemode = parent_tool.eq_ignore_ascii_case("codemode")
        || raw["toolName"]
            .as_str()
            .is_some_and(|name| name.trim().eq_ignore_ascii_case("codemode"));
    let detail_calls = is_codemode
        .then(|| raw["details"]["calls"].as_array())
        .flatten();
    if nested_calls.is_none_or(Vec::is_empty) && detail_calls.is_none_or(Vec::is_empty) {
        return Vec::new();
    }
    let nested_slice = nested_calls.map(Vec::as_slice).unwrap_or(&[]);
    let mut nested_by_id = HashMap::<&str, usize>::new();
    for (idx, item) in nested_slice.iter().enumerate() {
        if let Some(id) = item["id"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            nested_by_id.entry(id).or_insert(idx);
        }
    }
    let mut consumed = vec![false; nested_slice.len()];
    let mut parts = Vec::new();
    if let Some(details) = detail_calls {
        for (idx, detail) in details.iter().enumerate() {
            let detail_id = detail["id"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let nested_idx = match detail_id {
                Some(id) => nested_by_id.get(id).copied().filter(|&n| !consumed[n]),
                None => (idx < nested_slice.len()
                    && !consumed[idx]
                    && nested_slice[idx]["name"].as_str() == detail["name"].as_str())
                .then_some(idx),
            };
            let nested = nested_idx.map(|n| {
                consumed[n] = true;
                &nested_slice[n]
            });
            if let Some(part) =
                nested_tool_part(nested, Some(detail), parent_call_id, parts.len(), ts)
            {
                parts.push(part);
            }
        }
    }
    for (idx, nested) in nested_slice.iter().enumerate() {
        if consumed[idx] {
            continue;
        }
        if let Some(part) = nested_tool_part(Some(nested), None, parent_call_id, parts.len(), ts) {
            parts.push(part);
        }
    }
    parts
}

pub(super) fn assistant_parts(value: &Value, time: f64, is_pi: bool) -> Vec<MessagePart> {
    if is_pi && let Some(s) = value.as_str() {
        return text_part(s, time).into_iter().collect();
    }
    let mut parts = Vec::new();
    for item in value.as_array().into_iter().flatten() {
        match item["type"].as_str() {
            Some("text") => parts.extend(text_part(&text(&item["text"]), time)),
            Some("thinking") => {
                let text = clean(&text(&item["thinking"]));
                if !text.is_empty() {
                    parts.push(MessagePart::Reasoning {
                        text,
                        time_created: Some(time),
                    });
                }
            }
            Some("toolCall") => {
                let tool = text(&item["name"]).trim().to_owned();
                let tool = if tool.is_empty() { "tool".into() } else { tool };
                let id = text(&item["id"]).trim().to_owned();
                parts.push(MessagePart::Tool {
                    title: Some(format!("Tool: {tool}")),
                    tool,
                    call_id: (!id.is_empty()).then_some(id),
                    time_created: Some(time),
                    state: Box::new(ToolState {
                        status: ToolPartStatus::Running,
                        input: Some(
                            item.get("arguments")
                                .filter(|v| !v.is_null())
                                .cloned()
                                .unwrap_or(json!({})),
                        ),
                        output: None,
                        error: None,
                        metadata: None,
                    }),
                });
            }
            Some("image") if is_pi => parts.extend(image_part(item, time)),
            _ => {}
        }
    }
    parts
}

pub(super) struct AssistantUsage {
    pub(super) tokens: Option<MessageTokens>,
    pub(super) cost: Option<f64>,
    pub(super) cost_source: Option<CostSource>,
    pub(super) cost_inputs: Vec<crate::pricing::CostInput>,
    pub(super) model_tokens: f64,
}

#[derive(Default)]
pub(super) struct PrunedUsage {
    input: f64,
    output: f64,
    cache_read: f64,
    cache_create: f64,
    cost: f64,
    estimated: bool,
    cost_inputs: Vec<crate::pricing::CostInput>,
}

impl PrunedUsage {
    fn record(&mut self, usage: AssistantUsage) {
        if let Some(tokens) = usage.tokens {
            self.input += tokens.input.unwrap_or(0.0);
            self.output += tokens.output.unwrap_or(0.0) + tokens.reasoning.unwrap_or(0.0);
            self.cache_read += tokens.cache_read.unwrap_or(0.0);
            self.cache_create += tokens.cache_create.unwrap_or(0.0);
        }
        self.cost += usage.cost.unwrap_or(0.0);
        self.estimated |= usage.cost_source == Some(CostSource::Estimated);
        self.cost_inputs.extend(usage.cost_inputs);
    }

    pub(super) fn record_assistant(
        &mut self,
        raw: &Value,
        pricing: &Pricing,
        models: &mut BTreeMap<String, f64>,
    ) {
        let model = raw["model"].as_str().map(|s| s.trim().to_owned());
        let usage = assistant_usage(raw, model.as_deref(), pricing, true);
        if usage.model_tokens > 0.0
            && let Some(model) = model.filter(|s| !s.is_empty())
        {
            *models.entry(model).or_default() += usage.model_tokens;
        }
        self.record(usage);
    }
}

pub(super) fn assistant_usage(
    raw: &Value,
    model: Option<&str>,
    pricing: &Pricing,
    is_pi: bool,
) -> AssistantUsage {
    let u = &raw["usage"];
    let finite = |key: &str| u[key].as_f64().filter(|v| v.is_finite()).unwrap_or(0.0);
    let number = |key: &str| {
        if is_pi {
            u[key]
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(0.0)
        } else {
            u[key].as_f64().unwrap_or(0.0)
        }
    };
    let (input, output, read, write) = (
        if is_pi {
            finite("input")
        } else {
            number("input")
        },
        number("output"),
        number("cacheRead"),
        number("cacheWrite"),
    );
    let reasoning = if is_pi { number("reasoning") } else { 0.0 };
    // Pi's usage.output already includes usage.reasoning; split them so pricing
    // and receipt totals (which sum output + reasoning) do not double-count.
    let visible_output = if is_pi {
        (output - reasoning).max(0.0)
    } else {
        output
    };
    // Pi can record negative uncached input when cached tokens exceed prompt tokens;
    // combine before clamping so total input matches source totalTokens.
    let total_input = if is_pi {
        (input + read + write).max(0.0)
    } else {
        input + read + write
    };
    let tokens = MessageTokens {
        input: Some(total_input),
        output: Some(visible_output),
        reasoning: (reasoning > 0.0).then_some(reasoning),
        cache_read: (read != 0.0).then_some(read),
        cache_create: (write != 0.0).then_some(write),
        cache_create_1h: None,
    };
    let total_from_provider = u["cost"]["totalFromProvider"].as_bool();
    let has_usage = if is_pi {
        total_input > 0.0 || visible_output > 0.0 || reasoning > 0.0 || read > 0.0 || write > 0.0
    } else {
        ["input", "output", "cacheRead", "cacheWrite"]
            .iter()
            .any(|key| u[key].as_f64().is_some())
    };
    let total_value = &u["cost"]["total"];
    let recorded = match total_from_provider {
        // Pi 1.5.0+ marks local catalog estimates with totalFromProvider=false;
        // ignore them so CodeSesh pricing, user overrides, and cached repricing apply.
        Some(false) => None,
        Some(true) => total_value
            .as_f64()
            .or_else(|| total_value.as_str().and_then(|s| s.trim().parse().ok()))
            .filter(|v| v.is_finite() && (*v > 0.0 || (*v == 0.0 && has_usage))),
        None => coerced_number(total_value).filter(|v| v.is_finite() && *v != 0.0),
    };
    let mut cost_inputs = Vec::new();
    let cost = recorded.or_else(|| {
        if !has_usage {
            return None;
        }
        pricing.estimate_tracked(model, &tokens, 0.0, &mut cost_inputs)
    });
    let cost_source = if let Some(value) = recorded {
        (value > 0.0 || total_from_provider == Some(true)).then_some(CostSource::Recorded)
    } else {
        cost.map(|_| CostSource::Estimated)
    };
    let model_tokens = if is_pi {
        u["totalTokens"]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(total_input + visible_output + reasoning)
    } else {
        u["totalTokens"].as_f64().unwrap_or(total_input + output)
    };
    AssistantUsage {
        tokens: has_usage.then_some(tokens),
        cost,
        cost_source,
        cost_inputs,
        model_tokens,
    }
}

fn subagent_parent_stem(path: &Path) -> Option<&Path> {
    let run = path.parent()?;
    let index = run.file_name()?.to_str()?.strip_prefix("run-")?;
    if path.file_name()? != "session.jsonl"
        || index.is_empty()
        || !index.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    run.parent()?.parent()
}

fn session_id(path: &Path, header: &Value, agent: &str) -> String {
    let header_id = text(&header["id"]).trim().to_owned();
    if !header_id.is_empty() && (agent == "omp" || subagent_parent_stem(path).is_some()) {
        return header_id;
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    stem.split_once('_')
        .map(|(_, id)| id)
        .filter(|id| !id.is_empty())
        .unwrap_or(&stem)
        .to_owned()
}

pub(crate) fn fingerprint_parts(path: &Path, root: &Path) -> Result<(String, String)> {
    use sha2::{Digest, Sha256};

    let mut lines = super::jsonl::JsonLines::new(File::open(path)?);
    let mut own_linkable_id = String::new();
    let mut parent_id = String::new();
    let mut first = true;
    while let Some(line) = lines.next_line()? {
        let is_first = first;
        first = false;
        if is_first
            && let Ok(header) = serde_json::from_str::<Value>(line)
            && header["type"] == "session"
            && let Some(id) = header["id"].as_str().map(str::trim)
            && !id.is_empty()
            && session_id(path, &header, "pi") == id
        {
            own_linkable_id = id.to_owned();
        }
        if line.trim().is_empty() {
            continue;
        }
        let Ok(header) = serde_json::from_str::<Value>(line) else {
            break;
        };
        if header.is_object() && header["type"] == "session" {
            parent_id = parent_reference(&header, path, root)
                .map(|parent| parent.session_id)
                .unwrap_or_default();
        }
        break;
    }
    let own_hash = crate::hash::hex(&Sha256::digest(own_linkable_id.as_bytes()));
    Ok((parent_id, own_hash))
}

#[cfg(test)]
pub(crate) fn parent_fingerprint(path: &Path, root: &Path) -> Result<String> {
    Ok(fingerprint_parts(path, root)?.0)
}

fn parent_reference(header: &Value, path: &Path, root: &Path) -> Option<SessionReference> {
    let inferred;
    let parent = if header["parentSession"].is_null() {
        inferred = {
            let mut name = subagent_parent_stem(path)?.as_os_str().to_owned();
            name.push(".jsonl");
            name
        };
        Path::new(&inferred)
    } else {
        Path::new(header["parentSession"].as_str()?)
    };
    if !parent.is_absolute()
        || parent
            .extension()
            .is_none_or(|extension| extension != "jsonl")
    {
        return None;
    }
    let parent = parent.canonicalize().ok()?;
    if !parent.starts_with(root.canonicalize().ok()?) {
        return None;
    }
    let mut lines = super::jsonl::JsonLines::new(File::open(&parent).ok()?);
    let header: Value = serde_json::from_str(lines.next_line().ok()??).ok()?;
    let id = header["id"].as_str()?.trim();
    // Only link native header IDs that the existing Pi source identity can resolve.
    if header["type"] != "session" || id.is_empty() || session_id(&parent, &header, "pi") != id {
        return None;
    }
    Some(SessionReference {
        source_node_id: crate::model::local_source_node_id(),
        agent_name: "pi".into(),
        session_id: id.into(),
    })
}

fn parse_as(
    path: &Path,
    agent: &str,
    pricing: &Pricing,
    root: &Path,
) -> Result<Option<SessionDetail>> {
    let is_pi = agent == "pi";
    let file = File::open(path).with_context(|| format!("reading {}", path.display()))?;
    let mut header = None;
    let mut slot_title = None;
    let mut saw_omp_title = false;
    struct Entry {
        id: Option<String>,
        parent: Option<String>,
        offset: u64,
        context_edit: Option<(String, Value)>,
    }
    let mut entries = Vec::<Entry>::new();
    let mut offset = 0;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut line = String::new();
    loop {
        if line.capacity() > 1024 * 1024 {
            line = String::new();
        } else {
            line.clear();
        }
        let read = super::jsonl::read_line(&mut reader, &mut line)?;
        if read == 0 {
            break;
        }
        let start = offset;
        offset += read as u64;
        if header.is_none() && line.trim().is_empty() {
            continue;
        }
        let Ok(record) = serde_json::from_str::<Value>(&line) else {
            if header.is_none() {
                return Err(InvalidSession("missing Pi session header").into());
            }
            continue;
        };
        if !record.is_object() {
            if header.is_none() {
                return Err(InvalidSession("missing Pi session header").into());
            }
            continue;
        }
        if header.is_none() {
            if record["type"] == "session" {
                header = Some(record);
                continue;
            }
            // OMP may prepend a single title slot record before its session header.
            if !is_pi && !saw_omp_title && record["type"] == "title" {
                saw_omp_title = true;
                slot_title = title(&text(&record["title"]));
                continue;
            }
            return Err(InvalidSession("missing Pi session header").into());
        }
        if record["type"] == "session" {
            continue;
        } else if record["type"] == "title" {
            slot_title = title(&text(&record["title"]));
        } else {
            let context_edit = (is_pi && record["type"] == "context_edit")
                .then(|| {
                    let target = record["targetId"].as_str()?.trim();
                    let replacement = record.get("replacement")?.clone();
                    (!target.is_empty()).then(|| (target.to_owned(), replacement))
                })
                .flatten();
            entries.push(Entry {
                id: record["id"].as_str().map(str::to_owned),
                parent: record["parentId"].as_str().map(str::to_owned),
                offset: start,
                context_edit,
            });
        }
    }
    let Some(header) = header else {
        return Err(InvalidSession("missing Pi session header").into());
    };
    let by_id: HashMap<&str, usize> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| e.id.as_deref().filter(|s| !s.is_empty()).map(|s| (s, i)))
        .collect();
    let mut current = entries.iter().rposition(|e| e.id.is_some());
    let mut seen = HashSet::new();
    let mut branch = Vec::new();
    while let Some(index) = current {
        let entry = &entries[index];
        let id = entry.id.as_deref().unwrap_or("");
        if id.is_empty() || !seen.insert(id) {
            break;
        }
        branch.push(index);
        current = entry
            .parent
            .as_deref()
            .and_then(|id| by_id.get(id))
            .copied();
    }
    if branch.is_empty() {
        return Err(InvalidSession("empty Pi session tree").into());
    }
    branch.reverse();
    let mut context_edits = HashMap::<&str, &Value>::new();
    for &index in &branch {
        if let Some((target, replacement)) = &entries[index].context_edit {
            context_edits.insert(target.as_str(), replacement);
        }
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let id = session_id(path, &header, agent);
    let cwd = text(&header["cwd"]).trim().to_owned();
    let cwd = if cwd.is_empty() {
        stem.to_string()
    } else {
        cwd
    };
    let created = match time(&header) {
        0.0 => mtime(path)?,
        n => n,
    };
    let mut updated = created;
    let mut explicit_title = None;
    let mut prompt_title = None;
    let mut messages = Vec::<Message>::new();
    let mut models = BTreeMap::<String, f64>::new();
    let mut pruned = PrunedUsage::default();
    let mut tools = tool_calls::ToolCalls::new();
    let parts_for = |value: &Value, ts: f64| {
        if is_pi {
            content_parts(value, ts)
        } else {
            text_parts(value, ts)
        }
    };
    let mut reader = BufReader::with_capacity(64 * 1024, File::open(path)?);
    let mut line = String::new();
    let mut position = 0;
    for index in branch {
        if position != entries[index].offset {
            reader.seek(SeekFrom::Start(entries[index].offset))?;
            position = entries[index].offset;
        }
        if line.capacity() > 1024 * 1024 {
            line = String::new();
        } else {
            line.clear();
        }
        position += super::jsonl::read_line(&mut reader, &mut line)? as u64;
        let entry: Value = serde_json::from_str(&line)?;
        if entry["id"].as_str() != entries[index].id.as_deref()
            || entry["parentId"].as_str() != entries[index].parent.as_deref()
        {
            return Err(InvalidSession("Pi source changed while reading").into());
        }
        let ts = time(&entry);
        updated = updated.max(ts);
        let id = entry["id"].as_str().unwrap_or("").to_owned();
        let kind = entry["type"].as_str().unwrap_or("");
        let raw = &entry["message"];
        let replacement = context_edits.get(id.as_str()).copied();
        if replacement.is_some_and(Value::is_null) {
            if kind == "message" && raw["role"] == "assistant" {
                pruned.record_assistant(raw, pricing, &mut models);
            }
            continue;
        }
        if entry["type"] == "session_info"
            && let Some(value) = title(&text(&entry["name"]))
        {
            explicit_title = Some(value);
        }
        if prompt_title.is_none() && kind == "message" && raw["role"] == "user" {
            prompt_title = title(&content(effective_content(&raw["content"], replacement)));
        }
        let mut msg = if kind == "message" {
            match raw["role"].as_str().unwrap_or("") {
                "user" => message(
                    id,
                    Role::User,
                    ts,
                    parts_for(effective_content(&raw["content"], replacement), ts),
                ),
                "custom" if raw["display"] == true => {
                    let mut m = message(
                        id,
                        Role::User,
                        ts,
                        parts_for(effective_content(&raw["content"], replacement), ts),
                    );
                    m.automated = Some(true);
                    m
                }
                "assistant" => {
                    let mut parts =
                        assistant_parts(effective_content(&raw["content"], replacement), ts, is_pi);
                    if is_pi && replacement.is_none() && raw["stopReason"] == "error" {
                        parts.extend(text_part(&text(&raw["errorMessage"]), ts));
                    }
                    if parts.is_empty() {
                        if is_pi {
                            pruned.record_assistant(raw, pricing, &mut models);
                        }
                        continue;
                    }
                    let mut m = message(id, Role::Assistant, ts, parts);
                    m.agent = Some(agent.into());
                    m.model = raw["model"].as_str().map(|s| s.trim().into());
                    m.provider = raw["provider"].as_str().map(str::to_owned);
                    let usage = assistant_usage(raw, m.model.as_deref(), pricing, is_pi);
                    m.tokens = usage.tokens;
                    m.cost = usage.cost;
                    m.cost_source = usage.cost_source;
                    m.cost_inputs = usage.cost_inputs;
                    if usage.model_tokens > 0.0
                        && let Some(model) = m.model.as_ref().filter(|s| !s.is_empty())
                    {
                        *models.entry(model.clone()).or_default() += usage.model_tokens;
                    }
                    m
                }
                "toolResult" => {
                    let call_id = text(&raw["toolCallId"]).trim().to_owned();
                    if let Some((msg_idx, part_idx)) = tools.get(&call_id).copied() {
                        let mut parent_tool = None;
                        if let Some(MessagePart::Tool { tool, state, .. }) = messages
                            .get_mut(msg_idx)
                            .and_then(|message| message.parts.get_mut(part_idx))
                            && state.status == ToolPartStatus::Running
                        {
                            let is_error = raw["isError"] == true;
                            let status = if is_error {
                                ToolPartStatus::Error
                            } else {
                                ToolPartStatus::Completed
                            };
                            let result_content = effective_content(&raw["content"], replacement);
                            let output_parts = parts_for(result_content, ts);
                            let output_empty = output_parts.is_empty();
                            state.output = Some(serde_json::to_value(output_parts)?);
                            if is_pi && is_error {
                                state.error = raw
                                    .get("error")
                                    .or_else(|| raw.get("errorMessage"))
                                    .or_else(|| {
                                        output_empty.then(|| raw["details"].get("error")).flatten()
                                    })
                                    .filter(|v| {
                                        !v.is_null()
                                            && v.as_str().is_none_or(|s| !s.trim().is_empty())
                                    })
                                    .cloned();
                            }
                            state.status = status;
                            state.metadata = raw.get("details").cloned();
                            parent_tool = is_pi.then(|| tool.clone());
                        }
                        if let Some(parent_tool) = parent_tool {
                            let expanded = nested_tool_parts(raw, &parent_tool, &call_id, ts);
                            if !expanded.is_empty() {
                                let added = expanded.len();
                                messages[msg_idx]
                                    .parts
                                    .splice((part_idx + 1)..(part_idx + 1), expanded);
                                // Keep later call_id indices in this message aligned after splicing.
                                for (m, p) in tools.values_mut() {
                                    if *m == msg_idx && *p > part_idx {
                                        *p += added;
                                    }
                                }
                            }
                        }
                    }
                    continue;
                }
                "bashExecution" => {
                    let output = text(&raw["output"]);
                    let is_error = coerced_number(&raw["exitCode"]).unwrap_or(f64::NAN) != 0.0
                        || raw["cancelled"] == true;
                    let metadata: serde_json::Map<String, Value> =
                        ["exitCode", "cancelled", "truncated", "fullOutputPath"]
                            .into_iter()
                            .filter_map(|k| raw.get(k).map(|v| (k.into(), v.clone())))
                            .collect();
                    message(
                        id,
                        Role::Tool,
                        ts,
                        vec![MessagePart::Tool {
                            tool: "bash".into(),
                            title: Some("Tool: bash".into()),
                            call_id: None,
                            time_created: Some(ts),
                            state: Box::new(ToolState {
                                status: if is_error {
                                    ToolPartStatus::Error
                                } else {
                                    ToolPartStatus::Completed
                                },
                                input: Some(json!({"command": text(&raw["command"])})),
                                output: Some(if output.is_empty() {
                                    json!([])
                                } else {
                                    json!([{ "type":"text", "text":output, "time_created":ts }])
                                }),
                                error: None,
                                metadata: Some(Value::Object(metadata)),
                            }),
                        }],
                    )
                }
                "branchSummary" | "compactionSummary" => {
                    let mut m = message(
                        id,
                        Role::Assistant,
                        ts,
                        text_part(text(&raw["summary"]).trim(), ts)
                            .into_iter()
                            .collect(),
                    );
                    m.agent = Some(agent.into());
                    m
                }
                _ => continue,
            }
        } else if matches!(kind, "compaction" | "branch_summary" | "custom_message") {
            if kind == "custom_message" && entry["display"] != true {
                continue;
            }
            let custom = kind == "custom_message";
            let parts = if custom {
                parts_for(effective_content(&entry["content"], replacement), ts)
            } else {
                text_part(&text(&entry["summary"]), ts)
                    .into_iter()
                    .collect()
            };
            let mut m = message(
                id,
                if custom { Role::User } else { Role::Assistant },
                ts,
                parts,
            );
            m.agent = (!custom).then(|| agent.into());
            m.automated = custom.then_some(true);
            m
        } else {
            continue;
        };
        if msg.parts.is_empty() {
            continue;
        }
        for (p, part) in msg.parts.iter().enumerate() {
            if let MessagePart::Tool {
                call_id: Some(id), ..
            } = part
            {
                let at = (messages.len(), p);
                tool_calls::register(&mut tools, &mut messages, id, at);
            }
        }
        msg.time_completed = None;
        if msg.cost == Some(0.0) && msg.cost_source.is_none() {
            msg.cost = None;
        }
        messages.push(msg);
    }
    finish_messages(&mut messages);
    if messages.is_empty() {
        return Ok(None);
    }
    let title = explicit_title
        .or(slot_title)
        .or_else(|| title(&text(&header["title"])))
        .or(prompt_title)
        .or_else(|| {
            title(
                &Path::new(&cwd)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy(),
            )
        })
        .unwrap_or_else(|| "Untitled Session".into());
    let mut detail = detail(
        SessionReference {
            source_node_id: crate::model::local_source_node_id(),
            agent_name: agent.into(),
            session_id: id,
        },
        cwd,
        title,
        created,
        updated,
        messages,
        models,
    );
    if is_pi {
        apply_pi_stats(&mut detail, pruned);
    }
    if agent == "omp" {
        detail.head.parent_reference = super::omp::parent(path);
    } else if agent == "pi" {
        detail.head.parent_reference = parent_reference(&header, path, root);
    }
    Ok(Some(detail))
}

pub(super) fn apply_pi_stats(detail: &mut SessionDetail, pruned: PrunedUsage) {
    // common::stats sums only MessageTokens.output; add reasoning back so session
    // total_output_tokens matches Pi's total output and analytics attribution reconciles.
    let reasoning_tokens: f64 = detail
        .messages
        .iter()
        .filter_map(|message| message.tokens.as_ref()?.reasoning)
        .sum();
    detail.head.stats.total_input_tokens += pruned.input;
    detail.head.stats.total_output_tokens += reasoning_tokens + pruned.output;
    let cache_read = detail.head.stats.total_cache_read_tokens.unwrap_or(0.0) + pruned.cache_read;
    detail.head.stats.total_cache_read_tokens = (cache_read != 0.0).then_some(cache_read);
    let cache_create =
        detail.head.stats.total_cache_create_tokens.unwrap_or(0.0) + pruned.cache_create;
    detail.head.stats.total_cache_create_tokens = (cache_create != 0.0).then_some(cache_create);
    detail.head.stats.total_cost += pruned.cost;
    detail.head.stats.cost_inputs.extend(pruned.cost_inputs);
    if pruned.estimated {
        detail.head.stats.cost_source = Some(CostSource::Estimated);
    } else if detail.head.stats.cost_source.is_none() && detail.head.stats.total_cost > 0.0 {
        detail.head.stats.cost_source = Some(CostSource::Recorded);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_usage_stays_unknown_with_paid_and_free_overrides() {
        let root = tempfile::tempdir().unwrap();
        let records = [
            json!({"type":"session","id":"missing-usage","cwd":"/tmp/project","timestamp":1000}),
            json!({"type":"message","id":"missing","parentId":null,"timestamp":1001,"message":{"role":"assistant","model":"acme/alias","content":[{"type":"text","text":"No usage reported"}]}}),
            json!({"type":"message","id":"measured","parentId":"missing","timestamp":1002,"message":{"role":"assistant","model":"acme/alias","content":[{"type":"text","text":"Measured usage"}],"usage":{"input":1000000,"output":0}}}),
        ];
        std::fs::write(
            root.path().join("session.jsonl"),
            records
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        let controller = crate::pricing::PricingController::load(root.path());
        for rates in [
            None,
            Some(crate::wire::PricingRatePerMillion {
                input: 0.0,
                output: 0.0,
                cache_read: 0.0,
                cache_write: 0.0,
            }),
        ] {
            let free = rates.is_some();
            let pricing = controller
                .replace_overrides(vec![crate::state::ModelPriceOverrideRecord {
                    model_key: "acme/alias".into(),
                    display_model: "acme/alias".into(),
                    kind: if free {
                        crate::wire::PricingOverrideKind::Manual
                    } else {
                        crate::wire::PricingOverrideKind::Remap
                    },
                    target_model: (!free).then(|| "gpt-5.4".into()),
                    rates,
                    acknowledged_official_hash: None,
                    acknowledged_official_json: None,
                    created_at: 1,
                    updated_at: 1,
                }])
                .unwrap()
                .pricing;
            for agent in ["pi", "omp"] {
                let sessions = scan_as(root.path(), agent, &pricing).unwrap();
                let messages = &sessions[0].detail.messages;
                assert_eq!(messages[0].tokens, None);
                assert_eq!(messages[0].cost, None);
                assert_eq!(messages[0].cost_source, None);
                assert_eq!(messages[1].cost, Some(if free { 0.0 } else { 2.5 }));
                assert_eq!(messages[1].cost_source, Some(CostSource::Estimated));
            }
        }
    }

    #[test]
    fn resolves_native_parent_headers_only_within_the_discovered_root() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let write_session = |path: &Path, id: &str, parent: Option<&Path>| {
            let records = [
                json!({"type":"session","version":3,"id":id,"cwd":"/tmp/project","timestamp":1000,"parentSession":parent}),
                json!({"type":"message","id":"u","parentId":null,"message":{"role":"user","content":"Review parser"}}),
            ];
            std::fs::write(
                path,
                records
                    .iter()
                    .map(Value::to_string)
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
            .unwrap();
        };
        let parent = root.path().join("2026-11-01_parent.jsonl");
        write_session(&parent, "parent", None);
        let child = root.path().join("2026-11-02_fork.jsonl");
        write_session(&child, "fork", Some(&parent));
        let pricing = Pricing::bundled();
        let sessions = scan(root.path(), &pricing).unwrap();
        let child_session = sessions.iter().find(|s| s.source == child).unwrap();
        let parent_session = sessions.iter().find(|s| s.source == parent).unwrap();
        assert_eq!(
            child_session.head.parent_reference.as_ref(),
            Some(&parent_session.head.reference)
        );
        assert!(
            child_session
                .detail
                .messages
                .iter()
                .all(|message| message.subagent_id.is_none())
        );

        let missing = root.path().join("2026-11-01_missing.jsonl");
        let external = outside.path().join("2026-11-01_external.jsonl");
        write_session(&external, "external", None);
        let mismatched = root.path().join("2026-11-01_filename.jsonl");
        write_session(&mismatched, "native-header-id", None);
        for parent in [&missing, &external, &mismatched] {
            write_session(&child, "fork", Some(parent));
            let changed =
                scan_changed(root.path(), &pricing, std::slice::from_ref(&child), &[]).unwrap();
            assert!(changed.upserts[0].head.parent_reference.is_none());
        }
    }

    #[test]
    fn subagent_session_files_use_header_id_and_resolve_parent_links() {
        let root = tempfile::tempdir().unwrap();
        let workspace = root.path().join("--Users-example-project--");
        std::fs::create_dir_all(&workspace).unwrap();
        let write_session = |path: &Path, id: &str, parent: Option<&Path>| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let records = [
                json!({"type":"session","version":3,"id":id,"cwd":"/tmp/project","timestamp":1000,"parentSession":parent}),
                json!({"type":"message","id":"u","parentId":null,"message":{"role":"user","content":"Subagent task"}}),
            ];
            std::fs::write(
                path,
                records
                    .iter()
                    .map(Value::to_string)
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
            .unwrap();
        };

        let parent = workspace.join("2026-11-01T10-00-00-000Z_parent-uuid.jsonl");
        write_session(&parent, "parent-uuid", None);
        let sub_a =
            workspace.join("2026-11-01T10-00-00-000Z_parent-uuid/sub-a/run-0/session.jsonl");
        write_session(&sub_a, "01a18503-sub-a", Some(&parent));
        let sub_b =
            workspace.join("2026-11-01T10-00-00-000Z_parent-uuid/sub-b/run-0/session.jsonl");
        write_session(&sub_b, "02b29614-sub-b", None);
        let nested = workspace.join(
            "2026-11-01T10-00-00-000Z_parent-uuid/sub-a/run-0/session/nested/run-0/session.jsonl",
        );
        write_session(&nested, "03c3a725-nested", None);
        let custom = workspace.join("reports.jsonl");
        write_session(&custom, "custom-id", None);
        let standard = workspace.join("2026-11-01T11-00-00-000Z_stem-id.jsonl");
        write_session(&standard, "different-header-id", None);

        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let by_source: HashMap<&Path, &ParsedSession> = sessions
            .iter()
            .map(|session| (session.source.as_path(), session))
            .collect();

        assert_eq!(sessions.len(), 6);
        assert_eq!(
            by_source[custom.as_path()].head.reference.session_id,
            "reports"
        );
        assert_eq!(
            by_source[parent.as_path()].head.reference.session_id,
            "parent-uuid"
        );
        assert_eq!(
            by_source[sub_a.as_path()].head.reference.session_id,
            "01a18503-sub-a"
        );
        assert_eq!(
            by_source[sub_b.as_path()].head.reference.session_id,
            "02b29614-sub-b"
        );
        assert_eq!(
            by_source[nested.as_path()].head.reference.session_id,
            "03c3a725-nested"
        );
        assert_eq!(
            by_source[standard.as_path()].head.reference.session_id,
            "stem-id"
        );
        assert_eq!(
            by_source[sub_a.as_path()].head.parent_reference.as_ref(),
            Some(&by_source[parent.as_path()].head.reference)
        );
        assert_eq!(
            by_source[sub_b.as_path()].head.parent_reference.as_ref(),
            Some(&by_source[parent.as_path()].head.reference)
        );
        assert_eq!(
            by_source[nested.as_path()].head.parent_reference.as_ref(),
            Some(&by_source[sub_a.as_path()].head.reference)
        );
    }

    #[test]
    fn incremental_update_only_reads_changed_transcript_and_reports_deletion() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("session.jsonl");
        let records = [
            json!({"type":"session","cwd":"/tmp/project","timestamp":1000}),
            json!({"type":"message","id":"u","parentId":null,"message":{"role":"user","content":"Before"}}),
        ];
        std::fs::write(
            &path,
            records
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        let pricing = Pricing::bundled();
        let previous = scan(root.path(), &pricing).unwrap();
        let mut records = records.to_vec();
        records.push(json!({"type":"custom_message","id":"notice","parentId":"u","display":true,"content":"After"}));
        std::fs::write(
            &path,
            records
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        std::fs::create_dir(root.path().join("unrelated.jsonl")).unwrap();
        let artifact = root
            .path()
            .join("subagent-artifacts/run_delegate_transcript.jsonl");
        std::fs::create_dir(artifact.parent().unwrap()).unwrap();
        std::fs::write(
            &artifact,
            json!({"version":1,"recordType":"message","role":"user","text":"Delegate"}).to_string(),
        )
        .unwrap();
        let changed = scan_changed(
            root.path(),
            &pricing,
            &[path.clone(), artifact],
            &previous
                .iter()
                .map(crate::agents::SessionRecord::from)
                .collect::<Vec<_>>(),
        )
        .unwrap();
        assert_eq!(changed.upserts.len(), 1);
        assert_eq!(changed.upserts[0].detail.messages.len(), 2);
        assert!(changed.removed.is_empty());
        std::fs::write(&path, "broken").unwrap();
        assert!(
            scan_changed(
                root.path(),
                &pricing,
                std::slice::from_ref(&path),
                &previous
                    .iter()
                    .map(crate::agents::SessionRecord::from)
                    .collect::<Vec<_>>()
            )
            .is_err()
        );
        std::fs::remove_file(&path).unwrap();
        let deleted = scan_changed(
            root.path(),
            &pricing,
            &[path],
            &previous
                .iter()
                .map(crate::agents::SessionRecord::from)
                .collect::<Vec<_>>(),
        )
        .unwrap();
        assert_eq!(deleted.removed, vec![previous[0].head.reference.clone()]);
        assert!(deleted.upserts.is_empty());
    }
    #[test]
    fn matches_frozen_node_adapter_fixture() {
        let root = tempfile::tempdir().unwrap();
        let records: Vec<Value> =
            serde_json::from_str(include_str!("pi/fixtures/records.json")).unwrap();
        std::fs::write(
            root.path().join("2026-04-20_session.jsonl"),
            records
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
        assert_reference(
            &sessions[0].head,
            &sessions[0].detail,
            include_str!("pi/fixtures/expected.json"),
        );
    }

    fn write_jsonl(path: &Path, records: &[Value]) {
        std::fs::write(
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
    fn applies_context_edit_deletions_and_replacements_on_active_branch() {
        let root = tempfile::tempdir().unwrap();
        let records = [
            json!({"type":"session","id":"ce","cwd":"/tmp/project","timestamp":1000}),
            json!({"type":"message","id":"u1","parentId":null,"timestamp":1001,"message":{"role":"user","content":"Original prompt"}}),
            // Abandoned branch edit should not affect active branch.
            json!({"type":"context_edit","id":"abandoned-edit","parentId":"u1","timestamp":1002,"targetId":"u1","replacement":null}),
            // Aborted partial assistant turn with hanging tool and zero usage.
            json!({
                "type":"message","id":"partial","parentId":"u1","timestamp":1003,
                "message":{
                    "role":"assistant","model":"gemini-4-neon","stopReason":"error",
                    "usage":{"input":0,"output":0,"cacheRead":0,"cacheWrite":0,"totalTokens":0,"cost":{"total":0}},
                    "content":[{"type":"toolCall","id":"hanging","name":"edit","arguments":{"path":"a.rs"}}]
                }
            }),
            json!({"type":"context_edit","id":"prune","parentId":"partial","timestamp":1004,"targetId":"partial","replacement":null}),
            json!({
                "type":"message","id":"pruned-billed","parentId":"prune","timestamp":1004.5,
                "message":{
                    "role":"assistant","model":"gemini-3.8-flash","stopReason":"error",
                    "usage":{
                        "input":-100,"output":200,"cacheRead":1400,"cacheWrite":0,
                        "reasoning":200,"totalTokens":1500,"cost":{"total":0.012}
                    },
                    "content":[{"type":"thinking","thinking":"abandoned thought"}]
                }
            }),
            json!({"type":"context_edit","id":"prune-billed","parentId":"pruned-billed","timestamp":1004.6,"targetId":"pruned-billed","replacement":null}),
            json!({
                "type":"message","id":"a1","parentId":"prune-billed","timestamp":1005,
                "message":{
                    "role":"assistant","model":"gpt-5.4",
                    "content":[{"type":"toolCall","id":"c1","name":"read","arguments":{"path":"a.rs"}}]
                }
            }),
            json!({
                "type":"message","id":"r1","parentId":"a1","timestamp":1006,
                "message":{"role":"toolResult","toolCallId":"c1","toolName":"read","content":[{"type":"text","text":"secret output"}],"isError":false}
            }),
            json!({
                "type":"message","id":"a2","parentId":"r1","timestamp":1007,
                "message":{"role":"assistant","model":"gpt-5.4","content":[{"type":"text","text":"draft"}]}
            }),
            json!({"type":"custom_message","id":"cm1","parentId":"a2","timestamp":1008,"display":true,"content":"raw notice"}),
            // Multiple edits to the same target: latest on the active branch wins.
            json!({"type":"context_edit","id":"e-u1","parentId":"cm1","timestamp":1009,"targetId":"u1","replacement":"Edited prompt"}),
            json!({"type":"context_edit","id":"e-r1","parentId":"e-u1","timestamp":1010,"targetId":"r1","replacement":"[redacted]"}),
            json!({"type":"context_edit","id":"e-a2-1","parentId":"e-r1","timestamp":1011,"targetId":"a2","replacement":"first rewrite"}),
            json!({"type":"context_edit","id":"e-a2-2","parentId":"e-a2-1","timestamp":1012,"targetId":"a2","replacement":"final rewrite"}),
            json!({"type":"context_edit","id":"e-cm1","parentId":"e-a2-2","timestamp":1013,"targetId":"cm1","replacement":{"content":"edited notice"}}),
        ];
        write_jsonl(&root.path().join("session.jsonl"), &records);

        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let detail = &sessions[0].detail;
        assert_eq!(detail.head.title, "Edited prompt");
        assert!(detail.head.stats.cost_inputs.is_empty());
        assert_eq!(detail.head.stats.total_input_tokens, 1300.0);
        assert_eq!(detail.head.stats.total_output_tokens, 200.0);
        assert_eq!(detail.head.stats.total_cache_read_tokens, Some(1400.0));
        assert_eq!(detail.head.stats.total_cost, 0.012);
        assert_eq!(detail.head.stats.cost_source, Some(CostSource::Recorded));
        assert_eq!(
            detail.head.model_usage.as_ref().unwrap()["gemini-3.8-flash"],
            1500.0
        );
        assert!(
            !detail
                .head
                .model_usage
                .as_ref()
                .unwrap()
                .contains_key("gemini-4-neon")
        );
        let ids: Vec<&str> = detail.messages.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["u1", "a1", "a2", "cm1"]);
        assert!(matches!(
            &detail.messages[0].parts[0],
            MessagePart::Text { text, .. } if text == "Edited prompt"
        ));
        let MessagePart::Tool { state, .. } = &detail.messages[1].parts[0] else {
            panic!("expected read tool part");
        };
        assert_eq!(state.status, ToolPartStatus::Completed);
        assert_eq!(state.output.as_ref().unwrap()[0]["text"], "[redacted]");
        assert!(matches!(
            &detail.messages[2].parts[0],
            MessagePart::Text { text, .. } if text == "final rewrite"
        ));
        assert!(matches!(
            &detail.messages[3].parts[0],
            MessagePart::Text { text, .. } if text == "edited notice"
        ));
    }

    #[test]
    fn splits_reasoning_from_output_without_double_counting_tokens_or_cost() {
        let root = tempfile::tempdir().unwrap();
        let records = [
            json!({"type":"session","id":"reasoning","cwd":"/tmp/project","timestamp":1000}),
            json!({"type":"message","id":"u","parentId":null,"timestamp":1001,"message":{"role":"user","content":"Explain"}}),
            json!({
                "type":"message","id":"a","parentId":"u","timestamp":1002,
                "message":{
                    "role":"assistant","provider":"openai","model":"gpt-5.4",
                    "usage":{
                        "input":17546,"output":226,"cacheRead":0,"cacheWrite":0,
                        "reasoning":78,"totalTokens":17772,
                        "cost":{"input":0,"output":0,"cacheRead":0,"cacheWrite":0,"total":0}
                    },
                    "content":[{"type":"text","text":"Done"}]
                }
            }),
        ];
        write_jsonl(&root.path().join("session.jsonl"), &records);

        let pricing = Pricing::bundled();
        let sessions = scan(root.path(), &pricing).unwrap();
        crate::pricing::assert_cached_repricing(|p| scan(root.path(), p).unwrap());

        let detail = &sessions[0].detail;
        let tokens = detail.messages[1].tokens.as_ref().unwrap();
        assert_eq!(tokens.input, Some(17546.0));
        assert_eq!(tokens.output, Some(148.0));
        assert_eq!(tokens.reasoning, Some(78.0));
        assert_eq!(detail.head.stats.total_input_tokens, 17546.0);
        assert_eq!(detail.head.stats.total_output_tokens, 226.0);
        assert_eq!(
            detail.head.model_usage.as_ref().unwrap()["gpt-5.4"],
            17772.0
        );

        let unsplit = MessageTokens {
            input: Some(17546.0),
            output: Some(226.0),
            reasoning: None,
            cache_read: None,
            cache_create: None,
            cache_create_1h: None,
        };
        assert_eq!(
            detail.messages[1].cost,
            pricing.estimate(Some("gpt-5.4"), &unsplit, 0.0)
        );
        assert_eq!(detail.messages[1].cost_source, Some(CostSource::Estimated));
    }

    #[test]
    fn preserves_image_blocks_in_user_and_tool_result_messages() {
        let root = tempfile::tempdir().unwrap();
        let records = [
            json!({"type":"session","id":"images","cwd":"/tmp/project","timestamp":1000}),
            json!({
                "type":"message","id":"u1","parentId":null,"timestamp":1001,
                "message":{
                    "role":"user",
                    "content":[
                        {"type":"text","text":"Inspect screenshot"},
                        {"type":"image","data":"iVBORw0KGgo=","mimeType":"image/png"},
                        {"type":"image","data":"","mimeType":"image/png"},
                        {"type":"image","url":"file:///tmp/ref.webp","mime_type":"image/webp"}
                    ]
                }
            }),
            json!({
                "type":"message","id":"a1","parentId":"u1","timestamp":1002,
                "message":{
                    "role":"assistant","model":"gpt-5.4",
                    "content":[{"type":"toolCall","id":"shot","name":"screenshot","arguments":{}}]
                }
            }),
            json!({
                "type":"message","id":"r1","parentId":"a1","timestamp":1003,
                "message":{
                    "role":"toolResult","toolCallId":"shot","toolName":"screenshot","isError":false,
                    "content":[
                        {"type":"text","text":"Captured viewport"},
                        {"type":"image","data":"AAABBB==","mimeType":"image/png"}
                    ]
                }
            }),
        ];
        write_jsonl(&root.path().join("session.jsonl"), &records);

        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let detail = &sessions[0].detail;
        assert_eq!(detail.head.title, "Inspect screenshot");
        assert_eq!(detail.messages[0].parts.len(), 3);
        assert_eq!(
            detail.messages[0].parts[1],
            MessagePart::Image {
                url: None,
                data: None,
                mime_type: Some("image/png".into()),
                time_created: Some(1001.0),
            }
        );
        assert_eq!(
            detail.messages[0].parts[2],
            MessagePart::Image {
                url: Some("file:///tmp/ref.webp".into()),
                data: None,
                mime_type: Some("image/webp".into()),
                time_created: Some(1001.0),
            }
        );

        let MessagePart::Tool { state, .. } = &detail.messages[1].parts[0] else {
            panic!("expected tool part");
        };
        let output = state.output.as_ref().unwrap().as_array().unwrap();
        assert_eq!(output.len(), 2);
        assert_eq!(output[0]["type"], "text");
        assert_eq!(output[0]["text"], "Captured viewport");
        assert_eq!(output[1]["type"], "image");
        assert!(output[1].get("data").is_none());
        assert_eq!(output[1]["mime_type"], "image/png");
    }

    #[test]
    fn expands_codemode_nested_calls_and_tracks_file_activity() {
        let root = tempfile::tempdir().unwrap();
        let records = [
            json!({"type":"session","id":"cm","cwd":"/tmp/project","timestamp":1000}),
            json!({"type":"message","id":"u","parentId":null,"timestamp":1001,"message":{"role":"user","content":"Update docs"}}),
            json!({
                "type":"message","id":"a","parentId":"u","timestamp":1002,
                "message":{
                    "role":"assistant","model":"gpt-5.4",
                    "content":[
                        {"type":"toolCall","id":"cm1","name":"codemode","arguments":{"code":"await tools.read({ path: 'AGENTS.md' })"}},
                        {"type":"toolCall","id":"sib1","name":"read","arguments":{"path":"Cargo.toml"}}
                    ]
                }
            }),
            json!({
                "type":"message","id":"r-cm","parentId":"a","timestamp":1003,
                "message":{
                    "role":"toolResult","toolCallId":"cm1","toolName":"codemode","isError":false,
                    "content":[
                        {"type":"text","text":"Script completed\nWall time 0.1 seconds\nOutput:\n"},
                        {"type":"text","text":"{\"ok\":true}"}
                    ],
                    "details":{
                        "calls":[
                            {"id":"cm1/1","name":"read","args":"{\"path\":\"AGENTS.md\"}","status":"ok","durationMs":4.2},
                            {"id":"cm1/2","name":"write","args":"{\"path\":\"docs/report.md\",\"content\":\"very long truncated...","status":"ok","durationMs":2.1},
                            {"id":"cm1/3","name":"edit","args":"{\"path\":\"src/lib.rs\"}","status":"error","durationMs":1.0,"error":"oldText not found"},
                            {"id":"cm1/models.classify/1","name":"models.classify","args":"typesafe/jev-latest","status":"ok","durationMs":20.0,"cost":0.0001}
                        ]
                    },
                    "nestedCalls":{
                        "complete":true,
                        "calls":[
                            {"id":"cm1/1","name":"read","status":"ok","arguments":{"path":"AGENTS.md"},"durationMs":4},
                            {"id":"cm1/2","name":"write","status":"ok","argumentsBytes":32000,"durationMs":2},
                            {"id":"cm1/3","name":"edit","status":"error","arguments":{"path":"src/lib.rs","edits":[{"oldText":"a","newText":"b"}]},"durationMs":1,"error":"oldText not found"}
                        ]
                    }
                }
            }),
            json!({
                "type":"message","id":"r-sib","parentId":"r-cm","timestamp":1004,
                "message":{
                    "role":"toolResult","toolCallId":"sib1","toolName":"read","isError":false,
                    "content":[{"type":"text","text":"[workspace]"}]
                }
            }),
        ];
        write_jsonl(&root.path().join("session.jsonl"), &records);

        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let detail = &sessions[0].detail;
        let parts = &detail.messages[1].parts;
        assert_eq!(parts.len(), 6);

        let MessagePart::Tool { tool, state, .. } = &parts[0] else {
            panic!("expected codemode part");
        };
        assert_eq!(tool, "codemode");
        assert_eq!(state.status, ToolPartStatus::Completed);
        assert_eq!(
            state.output.as_ref().unwrap()[0]["text"],
            "Script completed\nWall time 0.1 seconds\nOutput:\n\n{\"ok\":true}"
        );

        let MessagePart::Tool { tool, state, .. } = &parts[1] else {
            panic!("expected read child part");
        };
        assert_eq!(tool, "read");
        assert_eq!(state.input, Some(json!({"path": "AGENTS.md"})));
        assert_eq!(state.output, None);

        let MessagePart::Tool { tool, state, .. } = &parts[2] else {
            panic!("expected write child part");
        };
        assert_eq!(tool, "write");
        assert_eq!(state.input, Some(json!({"path": "docs/report.md"})));
        assert_eq!(state.metadata.as_ref().unwrap()["argumentsBytes"], 32000);

        let MessagePart::Tool { tool, state, .. } = &parts[3] else {
            panic!("expected edit child part");
        };
        assert_eq!(tool, "edit");
        assert_eq!(state.status, ToolPartStatus::Error);
        assert_eq!(state.error, Some(json!("oldText not found")));

        let MessagePart::Tool { tool, state, .. } = &parts[4] else {
            panic!("expected models.classify child part");
        };
        assert_eq!(tool, "models.classify");
        assert_eq!(state.input, Some(json!("typesafe/jev-latest")));

        // Sibling call after spliced codemode children must still settle with its own result.
        let MessagePart::Tool { tool, state, .. } = &parts[5] else {
            panic!("expected sibling read part");
        };
        assert_eq!(tool, "read");
        assert_eq!(state.status, ToolPartStatus::Completed);
        assert_eq!(state.output.as_ref().unwrap()[0]["text"], "[workspace]");

        let activities: Vec<(&str, &str)> = detail
            .file_activity
            .iter()
            .map(|a| (a.kind.as_str(), a.path.as_str()))
            .collect();
        assert!(activities.contains(&("read", "AGENTS.md")));
        assert!(activities.contains(&("write", "docs/report.md")));
        assert!(activities.contains(&("edit", "src/lib.rs")));
        assert!(activities.contains(&("read", "Cargo.toml")));
    }

    #[test]
    fn emits_unpruned_error_assistant_messages_without_unmatched_zero_usage() {
        let root = tempfile::tempdir().unwrap();
        let records = [
            json!({"type":"session","id":"err","cwd":"/tmp/project","timestamp":1000}),
            json!({"type":"message","id":"u","parentId":null,"timestamp":1001,"message":{"role":"user","content":"Run task"}}),
            json!({
                "type":"message","id":"pruned-err","parentId":"u","timestamp":1002,
                "message":{
                    "role":"assistant","model":"gemini-4-neon","stopReason":"error",
                    "errorMessage":"transient error",
                    "usage":{"input":0,"output":0,"cacheRead":0,"cacheWrite":0,"totalTokens":0,"cost":{"total":0}},
                    "content":[]
                }
            }),
            json!({"type":"context_edit","id":"ce","parentId":"pruned-err","timestamp":1003,"targetId":"pruned-err","replacement":null}),
            json!({
                "type":"message","id":"terminal-err","parentId":"ce","timestamp":1004,
                "message":{
                    "role":"assistant","model":"gemini-4-neon","stopReason":"error",
                    "errorMessage":"429 Rate limit exceeded",
                    "usage":{"input":0,"output":0,"cacheRead":0,"cacheWrite":0,"totalTokens":0,"cost":{"total":0}},
                    "content":[]
                }
            }),
            json!({
                "type":"message","id":"partial-err","parentId":"terminal-err","timestamp":1005,
                "message":{
                    "role":"assistant","model":"gpt-5.4","stopReason":"error",
                    "errorMessage":"Provider stopped with: MALFORMED_FUNCTION_CALL",
                    "usage":{"input":100,"output":50,"cacheRead":0,"cacheWrite":0,"reasoning":20,"totalTokens":150,"cost":{"total":0}},
                    "content":[
                        {"type":"thinking","thinking":"Checking command"},
                        {"type":"text","text":"Partial reply before failure"}
                    ]
                }
            }),
        ];
        write_jsonl(&root.path().join("session.jsonl"), &records);

        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let detail = &sessions[0].detail;
        let ids: Vec<&str> = detail.messages.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["u", "terminal-err", "partial-err"]);
        assert!(matches!(
            &detail.messages[1].parts[0],
            MessagePart::Text { text, .. } if text == "429 Rate limit exceeded"
        ));
        assert_eq!(detail.messages[1].tokens, None);
        assert_eq!(detail.messages[1].cost, None);
        assert_eq!(detail.messages[1].cost_source, None);
        assert!(detail.messages[1].cost_inputs.is_empty());
        assert_eq!(detail.messages[2].parts.len(), 3);
        assert!(matches!(
            &detail.messages[2].parts[0],
            MessagePart::Reasoning { text, .. } if text == "Checking command"
        ));
        assert!(matches!(
            &detail.messages[2].parts[1],
            MessagePart::Text { text, .. } if text == "Partial reply before failure"
        ));
        assert!(matches!(
            &detail.messages[2].parts[2],
            MessagePart::Text { text, .. } if text == "Provider stopped with: MALFORMED_FUNCTION_CALL"
        ));
        assert_eq!(detail.head.stats.cost_inputs.len(), 1);
        assert_eq!(
            detail.head.stats.cost_inputs[0].model.as_deref(),
            Some("gpt-5.4")
        );
    }

    #[test]
    fn respects_total_from_provider_cost_provenance_and_repricing() {
        let root = tempfile::tempdir().unwrap();
        let records = [
            json!({"type":"session","version":3,"id":"prov","cwd":"/tmp/project","timestamp":1000}),
            json!({"type":"message","id":"u","parentId":null,"timestamp":1001,"message":{"role":"user","content":"Check cost provenance"}}),
            json!({
                "type":"message","id":"provider-billed","parentId":"u","timestamp":1002,
                "message":{
                    "role":"assistant","provider":"openrouter","model":"gpt-5.4",
                    "usage":{
                        "input":1000,"output":200,"cacheRead":0,"cacheWrite":0,"totalTokens":1200,
                        "cost":{"total":0.42,"totalFromProvider":true}
                    },
                    "content":[{"type":"text","text":"Provider reported cost"}]
                }
            }),
            json!({
                "type":"message","id":"provider-zero","parentId":"provider-billed","timestamp":1003,
                "message":{
                    "role":"assistant","provider":"openrouter","model":"gpt-5.4",
                    "usage":{
                        "input":1000,"output":200,"cacheRead":0,"cacheWrite":0,"totalTokens":1200,
                        "cost":{"total":0,"totalFromProvider":true}
                    },
                    "content":[{"type":"text","text":"Provider reported zero cost"}]
                }
            }),
            json!({
                "type":"message","id":"local-known","parentId":"provider-zero","timestamp":1004,
                "message":{
                    "role":"assistant","provider":"openai","model":"gpt-5.4",
                    "usage":{
                        "input":1000000,"output":0,"cacheRead":0,"cacheWrite":0,"totalTokens":1000000,
                        "cost":{"total":9.99,"totalFromProvider":false}
                    },
                    "content":[{"type":"text","text":"Pi local catalog estimate"}]
                }
            }),
            json!({
                "type":"message","id":"local-unknown","parentId":"local-known","timestamp":1005,
                "message":{
                    "role":"assistant","provider":"custom","model":"acme/unlisted-pi-model",
                    "usage":{
                        "input":1000000,"output":0,"cacheRead":0,"cacheWrite":0,"totalTokens":1000000,
                        "cost":{"total":1.23,"totalFromProvider":false}
                    },
                    "content":[{"type":"text","text":"Unknown model local estimate"}]
                }
            }),
            json!({
                "type":"message","id":"legacy-recorded","parentId":"local-unknown","timestamp":1006,
                "message":{
                    "role":"assistant","provider":"anthropic","model":"claude-sonnet-4-5",
                    "usage":{
                        "input":1000,"output":200,"cacheRead":0,"cacheWrite":0,"totalTokens":1200,
                        "cost":{"total":0.15}
                    },
                    "content":[{"type":"text","text":"Legacy Pi cost"}]
                }
            }),
        ];
        write_jsonl(&root.path().join("session.jsonl"), &records);

        let pricing = Pricing::bundled();
        let sessions = scan(root.path(), &pricing).unwrap();
        crate::pricing::assert_cached_repricing(|p| scan(root.path(), p).unwrap());

        let messages = &sessions[0].detail.messages;
        assert_eq!(messages[1].id, "provider-billed");
        assert_eq!(messages[1].cost, Some(0.42));
        assert_eq!(messages[1].cost_source, Some(CostSource::Recorded));
        assert!(messages[1].cost_inputs.is_empty());

        assert_eq!(messages[2].id, "provider-zero");
        assert_eq!(messages[2].cost, Some(0.0));
        assert_eq!(messages[2].cost_source, Some(CostSource::Recorded));
        assert!(messages[2].cost_inputs.is_empty());

        let expected_known = pricing
            .estimate(Some("gpt-5.4"), messages[3].tokens.as_ref().unwrap(), 0.0)
            .unwrap();
        assert_eq!(messages[3].id, "local-known");
        assert_eq!(messages[3].cost, Some(expected_known));
        assert_eq!(messages[3].cost_source, Some(CostSource::Estimated));
        assert_eq!(messages[3].cost_inputs.len(), 1);
        assert!(pricing.message_cost_breakdown(&messages[3]).is_some());

        assert_eq!(messages[4].id, "local-unknown");
        assert_eq!(messages[4].cost, None);
        assert_eq!(messages[4].cost_source, None);
        assert_eq!(messages[4].cost_inputs.len(), 1);
        assert_eq!(messages[4].cost_inputs[0].cost, None);
        assert_eq!(
            messages[4].cost_inputs[0].model.as_deref(),
            Some("acme/unlisted-pi-model")
        );

        assert_eq!(messages[5].id, "legacy-recorded");
        assert_eq!(messages[5].cost, Some(0.15));
        assert_eq!(messages[5].cost_source, Some(CostSource::Recorded));
        assert!(messages[5].cost_inputs.is_empty());
    }

    #[test]
    fn rejects_non_session_leading_records_as_invalid_session() {
        let root = tempfile::tempdir().unwrap();
        let pricing = Pricing::bundled();
        let parent = root.path().join("2026-11-01_parent.jsonl");
        write_jsonl(
            &parent,
            &[
                json!({"type":"session","version":3,"id":"parent","cwd":"/tmp/project","timestamp":1000}),
                json!({"type":"message","id":"u","parentId":null,"timestamp":1001,"message":{"role":"user","content":"Parent"}}),
            ],
        );

        let subagent_transcript = root.path().join("run_child_transcript.jsonl");
        write_jsonl(
            &subagent_transcript,
            &[
                json!({"version":1,"recordType":"message","source":"subagent","runId":"r1","agent":"worker","text":"Started"}),
                json!({"type":"session","version":3,"id":"nested","cwd":"/tmp/project","timestamp":1000,"parentSession":parent}),
                json!({"type":"message","id":"m1","parentId":null,"timestamp":1001,"message":{"role":"user","content":"Embedded session line"}}),
            ],
        );
        let err = parse_as(&subagent_transcript, "pi", &pricing, root.path()).unwrap_err();
        assert!(err.is::<InvalidSession>());
        assert_eq!(
            parent_fingerprint(&subagent_transcript, root.path()).unwrap(),
            ""
        );
        let omp_err = parse_as(&subagent_transcript, "omp", &pricing, root.path()).unwrap_err();
        assert!(omp_err.is::<InvalidSession>());

        let broken_lead = root.path().join("broken-lead.jsonl");
        std::fs::write(
            &broken_lead,
            format!(
                "not json\n{}\n{}\n",
                json!({"type":"session","id":"later","cwd":"/tmp/project","timestamp":1000}),
                json!({"type":"message","id":"m1","parentId":null,"timestamp":1001,"message":{"role":"user","content":"Later"}}),
            ),
        )
        .unwrap();
        let err = parse_as(&broken_lead, "pi", &pricing, root.path()).unwrap_err();
        assert!(err.is::<InvalidSession>());

        let title_first = root.path().join("title-first.jsonl");
        write_jsonl(
            &title_first,
            &[
                json!({"type":"title","v":1,"title":"OMP slot title"}),
                json!({"type":"session","version":3,"id":"omp-session","cwd":"/tmp/project","timestamp":1000}),
                json!({"type":"message","id":"m1","parentId":null,"timestamp":1001,"message":{"role":"user","content":"Hello"}}),
            ],
        );
        let pi_err = parse_as(&title_first, "pi", &pricing, root.path()).unwrap_err();
        assert!(pi_err.is::<InvalidSession>());
        let omp_session = parse_as(&title_first, "omp", &pricing, root.path())
            .unwrap()
            .unwrap();
        assert_eq!(omp_session.head.title, "OMP slot title");

        let sessions = scan(root.path(), &pricing).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].source, parent);
    }
}
