pub(super) mod common;
mod incremental;
mod transcript;
use super::{
    ParsedSession,
    jsonl::{OptStr, RawTime},
    parallel,
};
use crate::{
    model::*,
    pricing::{Pricing, priced_model},
};
use anyhow::{Context, Result};
use common::*;
#[cfg(test)]
pub use incremental::scan_changed;
pub use incremental::{Checkpoints, scan_changed_as};
use serde::de::{self, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::{Value, value::RawValue};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet},
    fmt,
    fs::{self, File},
    path::{Path, PathBuf},
};
use transcript::Transcript;
use walkdir::WalkDir;

struct Child {
    id: String,
    parent: Option<String>,
    title: Option<String>,
    tool_id: Option<String>,
    project: PathBuf,
}

pub(crate) fn is_journal_file(path: &Path) -> bool {
    path.file_name() == Some(std::ffi::OsStr::new("journal.jsonl"))
}

/// The session's `subagents` directory for `<session>/subagents/*.jsonl` and for workflow agents
/// in `<session>/subagents/workflows/<run>/agent-*.jsonl`, whose runs also keep a `journal.jsonl`.
pub fn subagents_dir(path: &Path) -> Option<&Path> {
    if is_journal_file(path) {
        return None;
    }
    let dir = path.parent()?;
    if dir.file_name()? == "subagents" {
        return Some(dir);
    }
    let workflows = dir.parent()?;
    let subagents = workflows.parent()?;
    (workflows.file_name()? == "workflows"
        && subagents.file_name()? == "subagents"
        && path.file_name()?.to_string_lossy().starts_with("agent-"))
    .then_some(subagents)
}

pub(crate) fn desktop_sidecar_path(path: &Path) -> Option<PathBuf> {
    if subagents_dir(path).is_some() {
        return None;
    }
    let project = path.parent()?;
    let projects = project.parent()?;
    if projects.file_name() != Some(std::ffi::OsStr::new("projects")) {
        return None;
    }
    let dot_claude = projects.parent()?;
    if dot_claude.file_name() != Some(std::ffi::OsStr::new(".claude")) {
        return None;
    }
    let local_dir = dot_claude.parent()?;
    let local_name = local_dir.file_name()?.to_str()?;
    if !local_name.starts_with("local_") {
        return None;
    }
    Some(local_dir.with_file_name(format!("{local_name}.json")))
}

pub(crate) fn desktop_sidecar_title(path: &Path) -> Option<String> {
    let sidecar = desktop_sidecar_path(path)?;
    let local_name = sidecar.file_stem()?.to_str()?;
    let stem = path.file_stem()?.to_str()?;
    let value: Value = fs::read(&sidecar)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())?;
    if value["sessionId"].as_str() != Some(local_name)
        || value["cliSessionId"].as_str() != Some(stem)
    {
        return None;
    }
    value["title"].as_str().and_then(title)
}

pub(crate) fn session_id(path: &Path) -> String {
    child(path).map(|child| child.id).unwrap_or_else(|| {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    })
}

fn child(path: &Path) -> Option<Child> {
    let parent = subagents_dir(path)?.parent()?;
    let project = parent.parent()?.to_owned();
    let stem = path.file_stem()?.to_string_lossy();
    let metadata: Value = fs::read(path.with_file_name(format!("{stem}.meta.json")))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null);
    let field = |key: &str| {
        metadata[key]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let id =
        field("agentId").unwrap_or_else(|| stem.strip_prefix("agent-").unwrap_or(&stem).into());
    if id.is_empty() {
        return None;
    }
    Some(Child {
        id,
        parent: field("parentAgentId")
            .or_else(|| parent.file_name().map(|s| s.to_string_lossy().into_owned())),
        title: field("name").or_else(|| field("description")),
        tool_id: field("toolUseId"),
        project,
    })
}

#[cfg(test)]
pub fn scan(root: &Path, pricing: &Pricing) -> Result<Vec<ParsedSession>> {
    scan_as(root, "claudecode", pricing)
}

pub(super) fn scan_as(root: &Path, agent: &str, pricing: &Pricing) -> Result<Vec<ParsedSession>> {
    let nested = root.join("projects");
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
    let mut paths = Vec::new();
    let mut children = HashMap::new();
    let mut tool_children = HashMap::new();
    for entry in WalkDir::new(root).follow_links(false) {
        let entry = entry.context("enumerating Claude sources")?;
        if !entry.file_type().is_file()
            || entry.path().extension().is_none_or(|e| e != "jsonl")
            || is_journal_file(entry.path())
        {
            continue;
        }
        let child = child(entry.path());
        if child.is_none() && entry.depth() != 2 {
            continue;
        }
        if let Some(child) = child {
            if let Some(tool) = &child.tool_id {
                tool_children.insert(tool.clone(), child.id.clone());
            }
            children.insert(entry.path().to_owned(), child);
        }
        paths.push(entry.into_path());
    }
    paths.sort();
    let mut indexes = HashMap::<PathBuf, Value>::new();
    for path in &paths {
        let project = children
            .get(path)
            .map(|c| c.project.as_path())
            .unwrap_or_else(|| path.parent().unwrap());
        indexes.entry(project.to_owned()).or_insert_with(|| {
            fs::read(project.join("sessions-index.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or(Value::Null)
        });
    }
    let workers = parallel::worker_count(paths.len());
    let mut sessions = Vec::new();
    if workers <= 1 {
        for path in paths {
            let context = children.get(&path);
            let project = context
                .map(|c| c.project.as_path())
                .unwrap_or_else(|| path.parent().unwrap());
            let index = &indexes[project];
            let result = match parse(
                &path,
                agent,
                context,
                project,
                index,
                &tool_children,
                pricing,
            ) {
                Err(error) if error.is::<InvalidSession>() => continue,
                result => result?,
            };
            if let Some((head, detail)) = result {
                sessions.push(ParsedSession {
                    source: path,
                    head,
                    detail,
                });
            }
        }
    } else {
        let children_ref = &children;
        let indexes_ref = &indexes;
        let tool_children_ref = &tool_children;
        let mut seen_models = HashSet::new();
        let parsed = parallel::run_ordered(
            paths,
            workers,
            pricing,
            &mut seen_models,
            "claude scan worker panicked",
            |path| {
                let context = children_ref.get(&path);
                let project = context
                    .map(|c| c.project.as_path())
                    .unwrap_or_else(|| path.parent().unwrap());
                let index = &indexes_ref[project];
                let parsed = match parse(
                    &path,
                    agent,
                    context,
                    project,
                    index,
                    tool_children_ref,
                    pricing,
                ) {
                    Err(error) if error.is::<InvalidSession>() => Ok(None),
                    result => result,
                }?;
                Ok(parsed.map(|(head, detail)| ParsedSession {
                    source: path,
                    head,
                    detail,
                }))
            },
        )?;
        sessions.extend(parsed.into_iter().flatten());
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

#[derive(Default)]
pub(super) struct ToolUseResultMeta {
    pub(super) failed: bool,
    pub(super) command_name: Option<Value>,
}

pub(super) struct ClaudeRecord<'a> {
    pub(super) kind: Option<Cow<'a, str>>,
    pub(super) timestamp: f64,
    pub(super) uuid: Cow<'a, str>,
    pub(super) request_id: Option<Cow<'a, str>>,
    pub(super) source_tool_assistant_uuid: Cow<'a, str>,
    pub(super) tool_use_result: ToolUseResultMeta,
    pub(super) message: Value,
}

#[derive(Default)]
struct OptText<'a> {
    text: Cow<'a, str>,
    is_str: bool,
}

impl<'de> serde::Deserialize<'de> for OptText<'de> {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TextVisitor;
        impl<'de> Visitor<'de> for TextVisitor {
            type Value = OptText<'de>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("JSON text value")
            }
            fn visit_borrowed_str<E: de::Error>(self, v: &'de str) -> Result<Self::Value, E> {
                Ok(OptText {
                    text: Cow::Borrowed(v),
                    is_str: true,
                })
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(OptText {
                    text: Cow::Owned(v.to_owned()),
                    is_str: true,
                })
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(OptText {
                    text: Cow::Owned(v),
                    is_str: true,
                })
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(OptText::default())
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(OptText::default())
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(OptText {
                    text: Cow::Borrowed(if v { "true" } else { "false" }),
                    is_str: false,
                })
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(OptText {
                    text: Cow::Owned(v.to_string()),
                    is_str: false,
                })
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(OptText {
                    text: Cow::Owned(v.to_string()),
                    is_str: false,
                })
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                Ok(OptText {
                    text: Cow::Owned(Value::from(v).to_string()),
                    is_str: false,
                })
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(OptText {
                    text: Cow::Borrowed("[object Object]"),
                    is_str: false,
                })
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element::<OptText<'de>>()? {
                    items.push(item.text);
                }
                Ok(OptText {
                    text: Cow::Owned(items.join(",")),
                    is_str: false,
                })
            }
        }
        deserializer.deserialize_any(TextVisitor)
    }
}

#[derive(Default)]
struct LenientBool<const EXPECTED: bool>(bool);

impl<'de, const EXPECTED: bool> serde::Deserialize<'de> for LenientBool<EXPECTED> {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct BoolVisitor<const EXPECTED: bool>;
        impl<'de, const EXPECTED: bool> Visitor<'de> for BoolVisitor<EXPECTED> {
            type Value = LenientBool<EXPECTED>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                if EXPECTED {
                    f.write_str("bool check")
                } else {
                    f.write_str("bool false check")
                }
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(LenientBool(v == EXPECTED))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(LenientBool(false))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(LenientBool(false))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(LenientBool(false))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(LenientBool(false))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(LenientBool(false))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(LenientBool(false))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(LenientBool(false))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(LenientBool(false))
            }
        }
        deserializer.deserialize_any(BoolVisitor::<EXPECTED>)
    }
}

type IsTrue = LenientBool<true>;
type IsFalse = LenientBool<false>;

impl<'de> serde::Deserialize<'de> for ToolUseResultMeta {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MetaVisitor;
        impl<'de> Visitor<'de> for MetaVisitor {
            type Value = ToolUseResultMeta;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("toolUseResult metadata")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut meta = ToolUseResultMeta::default();
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "success" => meta.failed = map.next_value::<IsFalse>()?.0,
                        "commandName" => {
                            let val = map.next_value::<Value>()?;
                            if !val.is_null() && val != false && val != "" {
                                meta.command_name = Some(val);
                            }
                        }
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(meta)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(ToolUseResultMeta::default())
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(ToolUseResultMeta::default())
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(ToolUseResultMeta::default())
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(ToolUseResultMeta::default())
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(ToolUseResultMeta::default())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(ToolUseResultMeta::default())
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(ToolUseResultMeta::default())
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(ToolUseResultMeta::default())
            }
        }
        deserializer.deserialize_any(MetaVisitor)
    }
}

// Kept unboxed on the stack because one value is created per JSONL line.
#[allow(clippy::large_enum_variant)]
enum ParsedClaudeLine<'a> {
    NonObject,
    Internal {
        timestamp: f64,
    },
    CustomTitle {
        timestamp: f64,
        title: Cow<'a, str>,
    },
    AiTitle {
        timestamp: f64,
        title: Cow<'a, str>,
    },
    Record {
        cwd: Option<Cow<'a, str>>,
        uuid_is_str: bool,
        record: ClaudeRecord<'a>,
    },
}

impl<'de> serde::Deserialize<'de> for ParsedClaudeLine<'de> {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct LineVisitor;
        impl<'de> Visitor<'de> for LineVisitor {
            type Value = ParsedClaudeLine<'de>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("claude JSONL record")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut is_meta = false;
                let mut kind: Option<Cow<'de, str>> = None;
                let mut timestamp = 0.0;
                let mut custom_title: Option<Cow<'de, str>> = None;
                let mut ai_title: Option<Cow<'de, str>> = None;
                let mut cwd: Option<Cow<'de, str>> = None;
                let mut uuid = OptText::default();
                let mut request_id: Option<Cow<'de, str>> = None;
                let mut source_tool_assistant_uuid = Cow::Borrowed("");
                let mut tool_use_result = ToolUseResultMeta::default();
                let mut message: Option<Value> = None;
                let mut deferred_message: Option<&'de RawValue> = None;
                let mut known_skip = false;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "isMeta" => {
                            is_meta = map.next_value::<IsTrue>()?.0;
                            if is_meta {
                                known_skip = true;
                            }
                        }
                        "type" => {
                            kind = map.next_value::<OptStr<'de>>()?.0;
                            if kind.as_deref().is_some_and(|k| {
                                is_internal_kind(k) || matches!(k, "custom-title" | "ai-title")
                            }) {
                                known_skip = true;
                            }
                        }
                        "timestamp" => timestamp = map.next_value::<RawTime>()?.0,
                        "customTitle" => {
                            custom_title = Some(map.next_value::<OptText<'de>>()?.text)
                        }
                        "aiTitle" => ai_title = Some(map.next_value::<OptText<'de>>()?.text),
                        _ if known_skip => {
                            map.next_value::<IgnoredAny>()?;
                        }
                        "cwd" => cwd = map.next_value::<OptStr<'de>>()?.0,
                        "uuid" => uuid = map.next_value::<OptText<'de>>()?,
                        "requestId" => request_id = map.next_value::<OptStr<'de>>()?.0,
                        "sourceToolAssistantUUID" => {
                            source_tool_assistant_uuid = map.next_value::<OptText<'de>>()?.text;
                        }
                        "toolUseResult" => {
                            tool_use_result = map.next_value::<ToolUseResultMeta>()?;
                        }
                        "message" => {
                            if kind.is_some() {
                                message = Some(map.next_value::<Value>()?);
                            } else {
                                deferred_message = Some(map.next_value::<&'de RawValue>()?);
                            }
                        }
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                if is_meta || kind.as_deref().is_some_and(is_internal_kind) {
                    return Ok(ParsedClaudeLine::Internal { timestamp });
                }
                match kind.as_deref() {
                    Some("custom-title") => {
                        return Ok(ParsedClaudeLine::CustomTitle {
                            timestamp,
                            title: custom_title.unwrap_or(Cow::Borrowed("")),
                        });
                    }
                    Some("ai-title") => {
                        return Ok(ParsedClaudeLine::AiTitle {
                            timestamp,
                            title: ai_title.unwrap_or(Cow::Borrowed("")),
                        });
                    }
                    _ => {}
                }
                let message = match (message, deferred_message) {
                    (Some(value), _) => value,
                    (None, Some(raw)) => {
                        serde_json::from_str::<Value>(raw.get()).map_err(de::Error::custom)?
                    }
                    (None, None) => Value::Null,
                };
                Ok(ParsedClaudeLine::Record {
                    cwd,
                    uuid_is_str: uuid.is_str,
                    record: ClaudeRecord {
                        kind,
                        timestamp,
                        uuid: uuid.text,
                        request_id,
                        source_tool_assistant_uuid,
                        tool_use_result,
                        message,
                    },
                })
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(ParsedClaudeLine::NonObject)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(ParsedClaudeLine::NonObject)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(ParsedClaudeLine::NonObject)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(ParsedClaudeLine::NonObject)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(ParsedClaudeLine::NonObject)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(ParsedClaudeLine::NonObject)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(ParsedClaudeLine::NonObject)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(ParsedClaudeLine::NonObject)
            }
        }
        deserializer.deserialize_any(LineVisitor)
    }
}

fn user_parts(value: &Value, ts: f64) -> Vec<MessagePart> {
    match value {
        Value::String(s) => text_part(&super::message_text::strip_t3_wrappers(s), ts)
            .into_iter()
            .collect(),
        Value::Array(a) => a
            .iter()
            .filter(|v| v["type"] != "tool_result")
            .filter_map(|v| {
                let raw = if v.is_string() {
                    text_cow(v)
                } else {
                    text_cow(&v["text"])
                };
                text_part(&super::message_text::strip_t3_wrappers(&raw), ts)
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn output_parts(value: &Value, ts: f64) -> Vec<MessagePart> {
    match value {
        Value::Null => Vec::new(),
        Value::Array(a) => a
            .iter()
            .filter_map(|v| {
                if v["type"] == "image" && !v["source"].is_null() {
                    let data = v["source"]["data"].as_str().unwrap_or("");
                    let mime = v["source"]["media_type"].as_str().unwrap_or("");
                    return (!data.is_empty() && mime.starts_with("image/")).then_some(
                        MessagePart::Image {
                            url: None,
                            data: Some(data.into()),
                            mime_type: Some(mime.into()),
                            time_created: Some(ts),
                        },
                    );
                }
                if v.is_object() {
                    text_part(
                        &text_cow(
                            v.get("text")
                                .filter(|v| !v.is_null())
                                .unwrap_or(&v["content"]),
                        ),
                        ts,
                    )
                } else if v.is_string() {
                    text_part(&text_cow(v), ts)
                } else {
                    None
                }
            })
            .collect(),
        _ => text_part(&text_cow(value), ts).into_iter().collect(),
    }
}

fn parse(
    path: &Path,
    agent: &str,
    child: Option<&Child>,
    project: &Path,
    index: &Value,
    children: &HashMap<String, String>,
    pricing: &Pricing,
) -> Result<Option<(SessionHead, SessionDetail)>> {
    let file = File::open(path).with_context(|| format!("reading {}", path.display()))?;
    let mut parser = Parser::new(agent);
    let mut lines = super::jsonl::JsonLines::new(file);
    while let Some(line) = lines.next_line()? {
        parser.feed(line, children, pricing)?;
    }
    parser.finish(path, child, project, index, pricing)
}

#[derive(Clone)]
struct RequestUsage {
    model: Option<String>,
    speed: Option<String>,
    tokens: MessageTokens,
    advisors: Vec<AdvisorUsage>,
}

/// Line-by-line state of one transcript, so an appended transcript can resume where it stopped.
#[derive(Clone)]
struct Parser {
    agent: String,
    transcript: Transcript,
    first_time: f64,
    latest_time: f64,
    cwd: Option<String>,
    custom_title: Option<String>,
    ai_title: Option<String>,
    prompt_title: Option<String>,
    visible_count: usize,
    usage_by_request: HashMap<String, RequestUsage>,
    usage_order: Vec<String>,
    line_index: usize,
}

impl Parser {
    fn new(agent: &str) -> Self {
        Self {
            agent: agent.into(),
            // Claude Code keeps its original message label so cached search text stays valid.
            transcript: Transcript::new(if agent == "claudecode" {
                "claude"
            } else {
                agent
            }),
            first_time: 0.0,
            latest_time: 0.0,
            cwd: None,
            custom_title: None,
            ai_title: None,
            prompt_title: None,
            visible_count: 0,
            usage_by_request: HashMap::new(),
            usage_order: Vec::new(),
            line_index: 0,
        }
    }

    fn feed(
        &mut self,
        line: &str,
        children: &HashMap<String, String>,
        pricing: &Pricing,
    ) -> Result<()> {
        if line.trim().is_empty() {
            return Ok(());
        }
        let record_index = self.line_index;
        self.line_index += 1;
        let Ok(parsed) = serde_json::from_str::<ParsedClaudeLine<'_>>(line) else {
            if record_index == 0 {
                return Err(InvalidSession("malformed first Claude record").into());
            }
            return Ok(());
        };
        let (cwd, uuid_is_str, record) = match parsed {
            ParsedClaudeLine::NonObject => return Ok(()),
            ParsedClaudeLine::Internal { timestamp } => {
                if record_index == 0 {
                    self.first_time = timestamp;
                }
                return Ok(());
            }
            ParsedClaudeLine::CustomTitle {
                timestamp,
                title: raw_title,
            } => {
                if record_index == 0 {
                    self.first_time = timestamp;
                }
                if let Some(value) = title(&raw_title) {
                    self.custom_title = Some(value);
                }
                return Ok(());
            }
            ParsedClaudeLine::AiTitle {
                timestamp,
                title: raw_title,
            } => {
                if record_index == 0 {
                    self.first_time = timestamp;
                }
                if let Some(value) = title(&raw_title) {
                    self.ai_title = Some(value);
                }
                return Ok(());
            }
            ParsedClaudeLine::Record {
                cwd,
                uuid_is_str,
                record,
            } => (cwd, uuid_is_str, record),
        };
        if record_index == 0 {
            self.first_time = record.timestamp;
        }
        self.latest_time = self.latest_time.max(record.timestamp);
        if self.cwd.is_none()
            && let Some(cwd) = cwd.as_deref().filter(|s| !s.is_empty())
        {
            self.cwd = Some(cwd.to_owned());
        }
        let raw = &record.message;
        let role = raw["role"].as_str();
        let user_title = if role == Some("user") {
            let value = &raw["content"];
            if let Some(items) = value.as_array() {
                let mut texts = items
                    .iter()
                    .filter(|v| v.is_object() && v.get("text").is_some())
                    .map(|v| text_cow(&v["text"]))
                    .peekable();
                if texts.peek().is_some() {
                    let joined: Vec<_> = texts.collect();
                    title(&super::message_text::strip_t3_wrappers(&joined.join(" ")))
                } else {
                    None
                }
            } else if let Some(s) = value.as_str() {
                title(&super::message_text::strip_t3_wrappers(s))
            } else {
                None
            }
        } else {
            None
        };
        if role.is_some_and(|s| !s.trim().is_empty() && (s != "user" || user_title.is_some())) {
            self.visible_count += 1;
        }
        if self.prompt_title.is_none() && record_index < 20 {
            self.prompt_title = user_title;
        }
        if role == Some("assistant") && raw["usage"].is_object() {
            let key = record
                .request_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    uuid_is_str
                        .then_some(record.uuid.as_ref().trim())
                        .filter(|s| !s.is_empty())
                });
            if let Some(key) = key {
                if !self.usage_by_request.contains_key(key) {
                    self.usage_order.push(key.into());
                }
                self.usage_by_request.insert(
                    key.into(),
                    RequestUsage {
                        model: raw["model"]
                            .as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                        speed: raw["usage"]["speed"]
                            .as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                        tokens: usage_tokens(&raw["usage"]),
                        advisors: advisor_usages(&raw["usage"]),
                    },
                );
            }
        }
        self.transcript.convert(record, children, pricing);
        Ok(())
    }

    fn snapshot(
        &self,
        path: &Path,
        child: Option<&Child>,
        project: &Path,
        index: &Value,
        pricing: &Pricing,
    ) -> Result<Option<(SessionHead, SessionDetail)>> {
        self.build_result(
            self.transcript.messages.clone(),
            path,
            child,
            project,
            index,
            pricing,
        )
    }

    fn finish(
        self,
        path: &Path,
        child: Option<&Child>,
        project: &Path,
        index: &Value,
        pricing: &Pricing,
    ) -> Result<Option<(SessionHead, SessionDetail)>> {
        let messages = self.transcript.messages;
        finish_claude_session(
            &self.agent,
            self.line_index,
            self.visible_count,
            self.first_time,
            self.latest_time,
            self.cwd,
            self.custom_title,
            self.ai_title,
            self.prompt_title,
            &self.usage_order,
            &self.usage_by_request,
            messages,
            path,
            child,
            project,
            index,
            pricing,
        )
    }

    fn build_result(
        &self,
        messages: Vec<Message>,
        path: &Path,
        child: Option<&Child>,
        project: &Path,
        index: &Value,
        pricing: &Pricing,
    ) -> Result<Option<(SessionHead, SessionDetail)>> {
        finish_claude_session(
            &self.agent,
            self.line_index,
            self.visible_count,
            self.first_time,
            self.latest_time,
            self.cwd.clone(),
            self.custom_title.clone(),
            self.ai_title.clone(),
            self.prompt_title.clone(),
            &self.usage_order,
            &self.usage_by_request,
            messages,
            path,
            child,
            project,
            index,
            pricing,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn finish_claude_session(
    agent: &str,
    line_index: usize,
    visible_count: usize,
    first_time: f64,
    latest_time: f64,
    cwd: Option<String>,
    custom_title: Option<String>,
    ai_title: Option<String>,
    prompt_title: Option<String>,
    usage_order: &[String],
    usage_by_request: &HashMap<String, RequestUsage>,
    mut messages: Vec<Message>,
    path: &Path,
    child: Option<&Child>,
    project: &Path,
    index: &Value,
    pricing: &Pricing,
) -> Result<Option<(SessionHead, SessionDetail)>> {
    if line_index == 0 {
        return Err(InvalidSession("empty Claude session").into());
    }
    if visible_count == 0 {
        return Ok(None);
    }
    let id = child.map(|c| c.id.clone()).unwrap_or_else(|| {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    });
    let desktop_title = (agent == "claudecode" && child.is_none())
        .then(|| desktop_sidecar_title(path))
        .flatten();
    let explicit = child
        .and_then(|c| c.title.as_deref())
        .map(str::to_owned)
        .or_else(|| {
            index["entries"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|e| e["sessionId"] == id)
                .and_then(|e| e.get("summary"))
                .filter(|v| !v.is_null() && **v != false && **v != "")
                .map(text)
        });
    let created = match first_time {
        0.0 => mtime(path)?,
        t => t,
    };
    let updated = created.max(latest_time);
    let directory = cwd.unwrap_or_else(|| project.to_string_lossy().into_owned());
    let title = custom_title
        .or(desktop_title)
        .or(ai_title)
        .or_else(|| explicit.as_deref().and_then(title))
        .or(prompt_title)
        .or_else(|| {
            title(
                &Path::new(&directory)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy(),
            )
        })
        .or_else(|| title(&project.file_name().unwrap_or_default().to_string_lossy()))
        .unwrap_or_else(|| "Untitled Session".into());
    let mut head_stats = SessionStats {
        message_count: visible_count,
        total_cache_read_tokens: Some(0.0),
        total_cache_create_tokens: Some(0.0),
        ..Default::default()
    };
    let mut models = BTreeMap::<String, f64>::new();
    let mut head_estimated = false;
    for key in usage_order {
        let usage = &usage_by_request[key];
        let mut record_entry =
            |model: Option<&str>, speed: Option<&str>, tokens: &MessageTokens| {
                head_stats.total_input_tokens += tokens.input.unwrap_or(0.0);
                head_stats.total_output_tokens += tokens.output.unwrap_or(0.0);
                *head_stats.total_cache_read_tokens.as_mut().unwrap() +=
                    tokens.cache_read.unwrap_or(0.0);
                *head_stats.total_cache_create_tokens.as_mut().unwrap() +=
                    tokens.cache_create.unwrap_or(0.0);
                if !is_synthetic_model(model) && has_usage_tokens(tokens) {
                    if let Some(cost) = pricing.estimate_tracked(
                        priced_model(model, speed).as_deref(),
                        tokens,
                        0.0,
                        &mut head_stats.cost_inputs,
                    ) {
                        head_stats.total_cost += cost;
                        head_estimated = true;
                    }
                    if let Some(model) = model {
                        *models.entry(model.to_owned()).or_default() +=
                            tokens.input.unwrap_or(0.0) + tokens.output.unwrap_or(0.0);
                    }
                }
            };
        record_entry(
            usage.model.as_deref(),
            usage.speed.as_deref(),
            &usage.tokens,
        );
        for advisor in &usage.advisors {
            record_entry(
                advisor.model.as_deref(),
                advisor.speed.as_deref(),
                &advisor.tokens,
            );
        }
    }
    finish_messages(&mut messages);
    let mut detail = detail(
        SessionReference {
            source_node_id: crate::model::local_source_node_id(),
            agent_name: agent.to_owned(),
            session_id: id,
        },
        directory,
        title,
        created,
        updated,
        messages,
        models,
    );
    detail.head.parent_reference =
        child
            .and_then(|c| c.parent.as_ref())
            .map(|id| SessionReference {
                source_node_id: crate::model::local_source_node_id(),
                agent_name: agent.to_owned(),
                session_id: id.clone(),
            });
    head_stats.cost_source = head_estimated.then_some(CostSource::Estimated);
    let mut head = detail.head.clone();
    head.stats = head_stats;
    Ok(Some((head, detail)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn write(path: &Path, records: &[Value]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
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
    fn incremental_metadata_rename_relinks_parent_and_removes_previous_identity() {
        let root = tempfile::tempdir().unwrap();
        let parent = root.path().join("project/parent.jsonl");
        let child = root
            .path()
            .join("project/parent/subagents/agent-worker.jsonl");
        let meta = child.with_extension("meta.json");
        write(
            &parent,
            &[
                json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"call","name":"Agent","input":{}}]}}),
            ],
        );
        write(
            &child,
            &[json!({"type":"user","message":{"role":"user","content":"Work"}})],
        );
        fs::write(
            &meta,
            json!({"agentId":"old-worker","toolUseId":"call"}).to_string(),
        )
        .unwrap();
        let pricing = Pricing::bundled();
        let previous = scan(root.path(), &pricing).unwrap();
        fs::write(
            &meta,
            json!({"agentId":"new-worker","toolUseId":"call","name":"Renamed"}).to_string(),
        )
        .unwrap();
        fs::create_dir_all(root.path().join("unrelated/session.jsonl")).unwrap();
        let mut checkpoints = Checkpoints::default();
        let delta = scan_changed(
            root.path(),
            &pricing,
            &[meta],
            &previous
                .iter()
                .map(crate::agents::SessionRecord::from)
                .collect::<Vec<_>>(),
            &mut checkpoints,
        )
        .unwrap();
        assert!(!delta.complete);
        assert_eq!(delta.upserts.len(), 2);
        assert_eq!(delta.removed.len(), 1);
        assert_eq!(delta.removed[0].session_id, "old-worker");
        let parent = delta
            .upserts
            .iter()
            .find(|s| s.head.reference.session_id == "parent")
            .unwrap();
        assert_eq!(
            parent.detail.messages[0].subagent_id.as_deref(),
            Some("new-worker")
        );
        fs::remove_file(&child).unwrap();
        let delta = scan_changed(
            root.path(),
            &pricing,
            &[child],
            &delta
                .upserts
                .iter()
                .map(crate::agents::SessionRecord::from)
                .collect::<Vec<_>>(),
            &mut checkpoints,
        )
        .unwrap();
        assert_eq!(delta.removed[0].session_id, "new-worker");
        assert_eq!(delta.upserts[0].detail.messages[0].subagent_id, None);
    }
    #[test]
    fn rejects_malformed_opening_record_but_skips_later_corruption() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("project/session.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let user = json!({"type":"user","timestamp":"2026-04-20T10:00:00+08:00","message":{"role":"user","content":"Visible"}}).to_string();
        fs::write(&path, format!("invalid\n{user}")).unwrap();
        assert!(scan(root.path(), &Pricing::bundled()).unwrap().is_empty());
        fs::write(&path, format!("{user}\ninvalid")).unwrap();
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].head.time_created, 1776650400000.0);
        assert_eq!(sessions[0].detail.messages.len(), 1);
    }
    #[test]
    fn late_custom_title_outranks_ai_title_and_prompt() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("project/session.jsonl");
        let mut records = vec![json!({"type":"user","message":{"role":"user","content":"Prompt"}})];
        records.extend(vec![json!({"type":"progress"}); 20]);
        records.push(json!({"type":"ai-title","aiTitle":"Generated","sessionId":"session"}));
        write(&path, &records);
        let title = || {
            scan(root.path(), &Pricing::bundled()).unwrap()[0]
                .head
                .title
                .clone()
        };
        assert_eq!(title(), "Generated");
        records.extend([
            json!({"type":"custom-title","customTitle":"Old name","sessionId":"session"}),
            json!({"type":"custom-title","customTitle":"New name","sessionId":"session"}),
            json!({"type":"ai-title","aiTitle":"Regenerated","sessionId":"session"}),
        ]);
        write(&path, &records);
        assert_eq!(title(), "New name");
    }
    #[test]
    fn matches_frozen_node_adapter_fixture() {
        let root = tempfile::tempdir().unwrap();
        let records: Vec<Value> =
            serde_json::from_str(include_str!("claudecode/fixtures/records.json")).unwrap();
        write(&root.path().join("project/session.jsonl"), &records);
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
        assert_reference(
            &sessions[0].head,
            &sessions[0].detail,
            include_str!("claudecode/fixtures/expected.json"),
        );
    }
    #[test]
    fn checkpoints_resume_appends_and_match_full_parses() {
        use std::io::Write;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("project/session.jsonl");
        let project = path.parent().unwrap().to_owned();
        fs::create_dir_all(&project).unwrap();
        let records = [
            json!({"type":"summary","summary":"Earlier work"}),
            json!({"type":"user","uuid":"u","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Inspect files"}}),
            json!({"type":"assistant","uuid":"a","requestId":"r","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":100,"output_tokens":2},"content":[{"type":"text","text":"Checking"},{"type":"tool_use","id":"call","name":"Read","input":{"file_path":"a.rs"}}]}}),
            json!({"type":"progress","timestamp":"2026-04-20T10:00:02Z"}),
            json!({"type":"assistant","uuid":"b","requestId":"r","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":100,"output_tokens":10},"content":[]}}),
            json!({"type":"user","uuid":"c","sourceToolAssistantUUID":"a","toolUseResult":{"success":false,"commandName":"read"},"message":{"role":"user","content":[{"type":"tool_result","content":"Failed"}]}}),
            json!({"type":"assistant","uuid":"d","requestId":"s","timestamp":"2026-04-20T10:00:06Z","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":5,"output_tokens":1},"content":[{"type":"text","text":"Done"}]}}),
        ];
        let pricing = Pricing::bundled();
        let children = HashMap::new();
        let mut checkpoints = Checkpoints::default();
        let compare = |checkpoints: &mut Checkpoints| {
            let encode = |result: Result<Option<(SessionHead, SessionDetail)>>| {
                result
                    .map(|parsed| serde_json::to_value(parsed).unwrap())
                    .map_err(|error| error.to_string())
            };
            assert_eq!(
                encode(checkpoints.parse(
                    &path,
                    "claudecode",
                    None,
                    &project,
                    &Value::Null,
                    &children,
                    &pricing
                )),
                encode(parse(
                    &path,
                    "claudecode",
                    None,
                    &project,
                    &Value::Null,
                    &children,
                    &pricing
                ))
            );
        };
        let mut file = File::create(&path).unwrap();
        compare(&mut checkpoints);
        for record in &records {
            let line = format!("{record}\n");
            let (head, rest) = line.split_at(line.len() / 2);
            for chunk in [head, rest] {
                file.write_all(chunk.as_bytes()).unwrap();
                file.flush().unwrap();
                compare(&mut checkpoints);
            }
        }
        fs::write(&path, format!("{}\n{}\n", records[1], records[6])).unwrap();
        compare(&mut checkpoints);
    }

    #[test]
    fn checkpoints_resume_lines_containing_invalid_utf8() {
        use std::io::Write;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("project/session.jsonl");
        let project = path.parent().unwrap().to_owned();
        fs::create_dir_all(&project).unwrap();
        let pricing = Pricing::bundled();
        let children = HashMap::new();
        let mut checkpoints = Checkpoints::default();

        // 57 raw bytes (< 64-byte tail window), 107 bytes after U+FFFD replacement.
        let mut first_line = b"{\"type\":\"summary\",\"summary\":\"".to_vec();
        first_line.extend([0xff; 25]);
        first_line.extend_from_slice(b"\"}\n");
        let mut file = File::create(&path).unwrap();
        file.write_all(&first_line).unwrap();
        file.flush().unwrap();
        assert!(
            checkpoints
                .parse(
                    &path,
                    "claudecode",
                    None,
                    &project,
                    &Value::Null,
                    &children,
                    &pricing
                )
                .unwrap()
                .is_none()
        );

        let mut user_line =
            b"{\"type\":\"user\",\"uuid\":\"u\",\"cwd\":\"/tmp/project\",\"timestamp\":\"2026-04-20T10:00:00Z\",\"message\":{\"role\":\"user\",\"content\":\"Hello "
                .to_vec();
        user_line.extend([0xff; 12]);
        user_line.extend_from_slice(b"\"}}\n");
        file.write_all(&user_line).unwrap();
        file.flush().unwrap();

        let resumed = checkpoints
            .parse(
                &path,
                "claudecode",
                None,
                &project,
                &Value::Null,
                &children,
                &pricing,
            )
            .unwrap();
        let full = parse(
            &path,
            "claudecode",
            None,
            &project,
            &Value::Null,
            &children,
            &pricing,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&resumed).unwrap(),
            serde_json::to_value(&full).unwrap()
        );

        writeln!(
            file,
            "{}",
            json!({"type":"assistant","uuid":"a","requestId":"r","timestamp":"2026-04-20T10:00:02Z","message":{"role":"assistant","model":"claude-sonnet-4-5","content":[{"type":"text","text":"Done"}]}})
        )
        .unwrap();
        file.flush().unwrap();
        let resumed_after_tail = checkpoints
            .parse(
                &path,
                "claudecode",
                None,
                &project,
                &Value::Null,
                &children,
                &pricing,
            )
            .unwrap();
        let full_after_tail = parse(
            &path,
            "claudecode",
            None,
            &project,
            &Value::Null,
            &children,
            &pricing,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&resumed_after_tail).unwrap(),
            serde_json::to_value(&full_after_tail).unwrap()
        );
    }
    #[test]
    fn deduplicates_request_usage_and_backfills_tool_results() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("project/session.jsonl");
        write(
            &path,
            &[
                json!({"type":"user","uuid":"u","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Inspect files"}}),
                json!({"type":"assistant","uuid":"a","requestId":"r","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":100,"output_tokens":2},"content":[{"type":"text","text":"Checking"},{"type":"tool_use","id":"call","name":"Read","input":{"file_path":"a.rs"}}]}}),
                json!({"type":"assistant","uuid":"b","requestId":"r","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":100,"output_tokens":10},"content":[]}}),
                json!({"type":"user","uuid":"c","sourceToolAssistantUUID":"a","toolUseResult":{"success":false,"commandName":"read"},"message":{"role":"user","content":[{"type":"tool_result","content":"Failed"}]}}),
            ],
        );
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let d = &sessions[0].detail;
        assert_eq!(d.messages.len(), 2);
        assert_eq!(d.head.stats.total_input_tokens, 100.0);
        assert_eq!(d.head.stats.total_output_tokens, 10.0);
        let MessagePart::Tool { state, .. } = &d.messages[1].parts[1] else {
            panic!()
        };
        assert_eq!(state.status, crate::model::ToolPartStatus::Error);
        assert_eq!(state.output.as_ref().unwrap()[0]["text"], "Failed");
    }
    #[test]
    fn first_tool_result_settles_the_call_even_when_empty() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("project/session.jsonl");
        write(
            &path,
            &[
                json!({"type":"user","uuid":"u","cwd":"/tmp/project","message":{"role":"user","content":"Inspect files"}}),
                json!({"type":"assistant","uuid":"a","message":{"role":"assistant","content":[{"type":"tool_use","id":"read","name":"Read","input":{}},{"type":"tool_use","id":"touch","name":"Bash","input":{}}]}}),
                json!({"type":"user","uuid":"r1","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"read","content":"first"}]}}),
                json!({"type":"user","uuid":"r2","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"read","content":"replayed"}]}}),
                json!({"type":"user","uuid":"r3","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"touch","content":""}]}}),
            ],
        );
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let [
            MessagePart::Tool { state: read, .. },
            MessagePart::Tool { state: touch, .. },
        ] = sessions[0].detail.messages[1].parts.as_slice()
        else {
            panic!()
        };
        assert_eq!(
            read.output,
            Some(json!([{"type":"text","text":"first","time_created":0.0}]))
        );
        assert_eq!(touch.status, crate::model::ToolPartStatus::Completed);
    }
    #[test]
    fn one_hour_cache_writes_cost_twice_input() {
        let root = tempfile::tempdir().unwrap();
        write(
            &root.path().join("project/session.jsonl"),
            &[
                json!({"type":"user","uuid":"u","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Inspect files"}}),
                json!({"type":"assistant","uuid":"a","requestId":"r","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":10,"output_tokens":5,"cache_creation_input_tokens":400,"cache_creation":{"ephemeral_5m_input_tokens":100,"ephemeral_1h_input_tokens":300}},"content":[{"type":"text","text":"Checking"}]}}),
            ],
        );
        let pricing = Pricing::bundled();
        let price = pricing.resolve("claude-sonnet-4-5").unwrap();
        let expected = 10.0 * price.input_cost_per_token
            + 5.0 * price.output_cost_per_token
            + 100.0 * price.cache_create_cost_per_token
            + 300.0 * 2.0 * price.input_cost_per_token;
        let sessions = scan(root.path(), &pricing).unwrap();
        let message = &sessions[0].detail.messages[1];
        assert_eq!(
            message.tokens.as_ref().unwrap().cache_create_1h,
            Some(300.0)
        );
        assert!((message.cost.unwrap() - expected).abs() < 1e-8);
        assert!((sessions[0].head.stats.total_cost - expected).abs() < 1e-8);
        crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
    }
    #[test]
    fn fast_requests_use_the_fast_mode_multiplier() {
        let root = tempfile::tempdir().unwrap();
        write(
            &root.path().join("project/session.jsonl"),
            &[
                json!({"type":"user","uuid":"u","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Inspect files"}}),
                json!({"type":"assistant","uuid":"a","requestId":"r","message":{"role":"assistant","model":"claude-opus-4-6","usage":{"input_tokens":100,"output_tokens":10,"speed":"fast"},"content":[{"type":"text","text":"Checking"}]}}),
            ],
        );
        let pricing = Pricing::bundled();
        let tokens = serde_json::from_value(json!({"input":100,"output":10})).unwrap();
        let standard = pricing
            .estimate(Some("claude-opus-4-6"), &tokens, 0.0)
            .unwrap();
        let sessions = scan(root.path(), &pricing).unwrap();
        assert!((sessions[0].detail.messages[1].cost.unwrap() - standard * 6.0).abs() < 1e-8);
        assert!((sessions[0].head.stats.total_cost - standard * 6.0).abs() < 1e-8);
        assert_eq!(
            sessions[0].detail.messages[1].model.as_deref(),
            Some("claude-opus-4-6")
        );
        crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
    }
    #[test]
    fn child_metadata_links_parent_call_and_nested_session() {
        let root = tempfile::tempdir().unwrap();
        write(
            &root.path().join("project/parent.jsonl"),
            &[
                json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"call","name":"Agent","input":{}}]}}),
            ],
        );
        let child = root
            .path()
            .join("project/parent/subagents/agent-worker.jsonl");
        write(
            &child,
            &[json!({"type":"user","message":{"role":"user","content":"Work"}})],
        );
        fs::write(child.with_extension("meta.json"), json!({"agentId":"worker","parentAgentId":"nested","name":"Worker title","toolUseId":"call"}).to_string()).unwrap();
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        let parent = sessions
            .iter()
            .find(|s| s.detail.head.reference.session_id == "parent")
            .unwrap();
        let child = sessions
            .iter()
            .find(|s| s.detail.head.reference.session_id == "worker")
            .unwrap();
        assert_eq!(
            parent.detail.messages[0].subagent_id.as_deref(),
            Some("worker")
        );
        assert_eq!(
            child
                .detail
                .head
                .parent_reference
                .as_ref()
                .unwrap()
                .session_id,
            "nested"
        );
        assert_eq!(child.detail.head.title, "Worker title");
    }

    #[test]
    fn strips_t3_wrappers_from_user_prompts_and_preserves_assistant_text() {
        let root = tempfile::tempdir().unwrap();
        let reply = "Preserve `<t3_code_instructions>...</t3_code_instructions>` in replies";
        write(
            &root.path().join("project/session.jsonl"),
            &[
                json!({"type":"user","uuid":"u","cwd":"/tmp/project","message":{"role":"user","content":"<t3_code_instructions>\nMode\n</t3_code_instructions>\n\n<user_request>\nCheck Claude prompt\n</user_request><runtime_info>info</runtime_info>"}}),
                json!({"type":"assistant","uuid":"a","requestId":"r","message":{"role":"assistant","model":"claude-sonnet-4-5","content":[{"type":"text","text":reply}]}}),
            ],
        );
        let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
        assert_eq!(sessions[0].head.title, "Check Claude prompt");
        assert!(matches!(
            &sessions[0].detail.messages[0].parts[0],
            MessagePart::Text { text, .. } if text == "Check Claude prompt"
        ));
        assert!(matches!(
            &sessions[0].detail.messages[1].parts[0],
            MessagePart::Text { text, .. } if text == reply
        ));
    }

    #[test]
    fn skips_pricing_and_model_usage_for_synthetic_and_zero_token_records() {
        let root = tempfile::tempdir().unwrap();
        write(
            &root.path().join("project/mixed.jsonl"),
            &[
                json!({"type":"user","uuid":"u1","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Run check"}}),
                json!({"type":"assistant","uuid":"a1","requestId":"r1","timestamp":"2026-04-20T10:00:01Z","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":100,"output_tokens":20},"content":[{"type":"text","text":"Done"}]}}),
                json!({"type":"assistant","uuid":"a2","requestId":"r2","timestamp":"2026-04-20T10:00:02Z","message":{"role":"assistant","model":"<synthetic>","usage":{"input_tokens":0,"output_tokens":0,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},"content":[{"type":"text","text":"No response requested."}]}}),
                json!({"type":"assistant","uuid":"a3","requestId":"r3","timestamp":"2026-04-20T10:00:03Z","message":{"role":"assistant","model":"unknown-zero-model","usage":{"input_tokens":0,"output_tokens":0},"content":[{"type":"text","text":"Empty usage"}]}}),
            ],
        );
        write(
            &root.path().join("project/only-synthetic.jsonl"),
            &[
                json!({"type":"user","uuid":"u1","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Cancel"}}),
                json!({"type":"assistant","uuid":"a1","requestId":"r1","timestamp":"2026-04-20T10:00:01Z","message":{"role":"assistant","model":"<synthetic>","usage":{"input_tokens":0,"output_tokens":0},"content":[{"type":"text","text":"Interrupted"}]}}),
            ],
        );
        let pricing = Pricing::bundled();
        let sessions = scan(root.path(), &pricing).unwrap();
        let mixed = sessions
            .iter()
            .find(|s| s.head.reference.session_id == "mixed")
            .unwrap();
        assert_eq!(mixed.head.stats.cost_inputs.len(), 1);
        assert!(mixed.head.stats.cost_inputs[0].cost.is_some());
        assert_eq!(mixed.detail.head.stats.cost_inputs.len(), 1);
        assert!(mixed.detail.messages[2].cost_inputs.is_empty());
        assert_eq!(mixed.detail.messages[2].cost_source, None);
        assert!(mixed.detail.messages[3].cost_inputs.is_empty());
        assert_eq!(
            mixed
                .head
                .model_usage
                .as_ref()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            vec!["claude-sonnet-4-5"]
        );

        let only = sessions
            .iter()
            .find(|s| s.head.reference.session_id == "only-synthetic")
            .unwrap();
        assert!(only.head.stats.cost_inputs.is_empty());
        assert_eq!(only.head.stats.cost_source, None);
        assert_eq!(only.head.model_usage, None);

        crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
    }

    #[test]
    fn cache_creation_tiers_fallback_when_top_level_counter_is_absent() {
        let root = tempfile::tempdir().unwrap();
        write(
            &root.path().join("project/session.jsonl"),
            &[
                json!({"type":"user","uuid":"u1","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Check cache tiers"}}),
                json!({"type":"assistant","uuid":"a1","requestId":"r1","timestamp":"2026-04-20T10:00:01Z","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":20,"cache_creation":{"ephemeral_5m_input_tokens":100,"ephemeral_1h_input_tokens":300}},"content":[{"type":"text","text":"Both tiers"}]}}),
                json!({"type":"assistant","uuid":"a2","requestId":"r2","timestamp":"2026-04-20T10:00:02Z","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":10,"output_tokens":2,"cache_creation_input_tokens":null,"cache_creation":{"ephemeral_5m_input_tokens":80}},"content":[{"type":"text","text":"Only 5m"}]}}),
                json!({"type":"assistant","uuid":"a3","requestId":"r3","timestamp":"2026-04-20T10:00:03Z","message":{"role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":10,"output_tokens":3,"cache_creation_input_tokens":250,"cache_creation":{"ephemeral_5m_input_tokens":100,"ephemeral_1h_input_tokens":150}},"content":[{"type":"text","text":"Explicit top-level"}]}}),
            ],
        );
        let pricing = Pricing::bundled();
        let price = pricing.resolve("claude-sonnet-4-5").unwrap();
        let sessions = scan(root.path(), &pricing).unwrap();
        let session = &sessions[0];

        let m1 = &session.detail.messages[1];
        let t1 = m1.tokens.as_ref().unwrap();
        assert_eq!(t1.cache_create, Some(400.0));
        assert_eq!(t1.cache_create_1h, Some(300.0));
        assert_eq!(t1.input, Some(430.0));
        let expected_1 = 10.0 * price.input_cost_per_token
            + 5.0 * price.output_cost_per_token
            + 20.0 * price.cache_read_cost_per_token
            + 100.0 * price.cache_create_cost_per_token
            + 300.0 * 2.0 * price.input_cost_per_token;
        assert!((m1.cost.unwrap() - expected_1).abs() < 1e-8);

        let m2 = &session.detail.messages[2];
        let t2 = m2.tokens.as_ref().unwrap();
        assert_eq!(t2.cache_create, Some(80.0));
        assert_eq!(t2.cache_create_1h, None);
        assert_eq!(t2.input, Some(90.0));

        let m3 = &session.detail.messages[3];
        let t3 = m3.tokens.as_ref().unwrap();
        assert_eq!(t3.cache_create, Some(250.0));
        assert_eq!(t3.cache_create_1h, Some(150.0));
        assert_eq!(t3.input, Some(260.0));

        assert_eq!(session.head.stats.total_cache_create_tokens, Some(730.0));
        assert_eq!(session.head.stats.total_input_tokens, 780.0);
        assert_eq!(
            session.detail.head.stats.total_cache_create_tokens,
            Some(730.0)
        );
        crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
    }

    #[test]
    fn advisor_message_iterations_track_tokens_model_usage_and_repricing() {
        let root = tempfile::tempdir().unwrap();
        write(
            &root.path().join("project/session.jsonl"),
            &[
                json!({"type":"user","uuid":"u1","cwd":"/tmp/project","timestamp":"2026-04-20T10:00:00Z","message":{"role":"user","content":"Review architecture"}}),
                json!({
                    "type":"assistant","uuid":"a1","requestId":"r1","timestamp":"2026-04-20T10:00:01Z",
                    "message":{
                        "role":"assistant","model":"claude-sonnet-4-5",
                        "usage":{
                            "input_tokens":100,"output_tokens":20,"cache_read_input_tokens":50,
                            "iterations":[
                                {"type":"message","input_tokens":100,"output_tokens":20,"cache_read_input_tokens":50},
                                {
                                    "type":"advisor_message","model":"claude-opus-4-6",
                                    "input_tokens":200,"output_tokens":40,"cache_read_input_tokens":100,
                                    "cache_creation":{"ephemeral_5m_input_tokens":30,"ephemeral_1h_input_tokens":70}
                                },
                                {"type":"advisor_message","model":"<synthetic>","input_tokens":0,"output_tokens":0}
                            ]
                        },
                        "content":[{"type":"text","text":"Reviewed"}]
                    }
                }),
                json!({
                    "type":"assistant","uuid":"a2","requestId":"r2","timestamp":"2026-04-20T10:00:02Z",
                    "message":{
                        "role":"assistant","model":"claude-sonnet-4-5",
                        "usage":{
                            "input_tokens":50,"output_tokens":10,"speed":"fast",
                            "iterations":[
                                {"type":"advisor_message","model":"claude-opus-4-6","input_tokens":100,"output_tokens":10},
                                {"type":"advisor_message","model":"acme/unpriced-advisor","input_tokens":400,"output_tokens":50}
                            ]
                        },
                        "content":[{"type":"text","text":"Fast follow-up"}]
                    }
                }),
            ],
        );

        let pricing = Pricing::bundled();
        let mut sessions = scan(root.path(), &pricing).unwrap();
        let session = &sessions[0];

        // Request 1: primary (150 in, 20 out, 50 read) + advisor opus (400 in, 40 out, 100 read, 100 create, 70 1h).
        let m1 = &session.detail.messages[1];
        let t1 = m1.tokens.as_ref().unwrap();
        assert_eq!(t1.input, Some(550.0));
        assert_eq!(t1.output, Some(60.0));
        assert_eq!(t1.cache_read, Some(150.0));
        assert_eq!(t1.cache_create, Some(100.0));
        assert_eq!(t1.cache_create_1h, Some(70.0));
        let expected_m1 = pricing
            .estimate(
                Some("claude-sonnet-4-5"),
                &serde_json::from_value(json!({"input":150,"output":20,"cache_read":50})).unwrap(),
                0.0,
            )
            .unwrap()
            + pricing
                .estimate(
                    Some("claude-opus-4-6"),
                    &serde_json::from_value(json!({"input":400,"output":40,"cache_read":100,"cache_create":100,"cache_create_1h":70})).unwrap(),
                    0.0,
                )
                .unwrap();
        assert!((m1.cost.unwrap() - expected_m1).abs() < 1e-8);
        assert_eq!(m1.cost_source, Some(CostSource::Estimated));
        assert_eq!(m1.cost_inputs.len(), 2);
        assert!(pricing.message_cost_breakdown(m1).is_none());

        // Request 2: fast primary sonnet + fast advisor opus + unpriced advisor.
        let m2 = &session.detail.messages[2];
        let expected_m2 = pricing
            .estimate(
                Some("claude-sonnet-4-5@fast"),
                &serde_json::from_value(json!({"input":50,"output":10})).unwrap(),
                0.0,
            )
            .unwrap()
            + pricing
                .estimate(
                    Some("claude-opus-4-6@fast"),
                    &serde_json::from_value(json!({"input":100,"output":10})).unwrap(),
                    0.0,
                )
                .unwrap();
        assert!((m2.cost.unwrap() - expected_m2).abs() < 1e-8);
        assert_eq!(m2.cost_inputs.len(), 3);

        // Session head & detail stats agree and attribute model_usage per model.
        let expected_total_cost = expected_m1 + expected_m2;
        assert!((session.head.stats.total_cost - expected_total_cost).abs() < 1e-8);
        assert!((session.detail.head.stats.total_cost - expected_total_cost).abs() < 1e-8);
        assert_eq!(session.head.stats.total_input_tokens, 1100.0);
        assert_eq!(session.head.stats.total_output_tokens, 130.0);
        assert_eq!(session.detail.head.stats.total_input_tokens, 1100.0);
        assert_eq!(session.detail.head.stats.total_output_tokens, 130.0);
        assert_eq!(
            session.head.model_usage,
            Some(BTreeMap::from([
                ("acme/unpriced-advisor".to_owned(), 450.0),
                ("claude-opus-4-6".to_owned(), 550.0),
                ("claude-sonnet-4-5".to_owned(), 230.0),
            ]))
        );

        // Verify unmatched model analytics sees the unpriced advisor accurately via merged pricing models.
        let mut cache = crate::storage::Cache::open(None).unwrap();
        cache.publish(&mut sessions).unwrap();
        let unmatched = crate::analytics::query_unmatched_models(
            cache.connection(),
            &crate::search::QueryScope::default(),
            None,
            None,
            &pricing,
        )
        .unwrap();
        assert_eq!(unmatched.len(), 1);
        assert_eq!(unmatched[0].model_key, "acme/unpriced-advisor");
        assert_eq!(unmatched[0].input_tokens, 400.0);
        assert_eq!(unmatched[0].output_tokens, 50.0);
        assert_eq!(unmatched[0].total_tokens, 450.0);

        crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
    }
}
