use crate::model::{Message, MessagePart, SessionFileActivity, SessionHead};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

fn kind(tool: &str) -> Option<&'static str> {
    let trimmed = tool.trim();
    if trimmed.len() > 20 || !trimmed.is_ascii() {
        return None;
    }
    let mut lower = [0u8; 20];
    for (dst, &src) in lower.iter_mut().zip(trimmed.as_bytes()) {
        *dst = src.to_ascii_lowercase();
    }
    match &lower[..trimmed.len()] {
        b"read" | b"read_file" | b"read_file_v2" | b"read_text_file" | b"readfile"
        | b"view_file" | b"view_image" => Some("read"),
        b"apply_patch"
        | b"edit"
        | b"edit_file"
        | b"edit_file_v2"
        | b"editfile"
        | b"multiedit"
        | b"notebookedit"
        | b"patch"
        | b"replace_file_content"
        | b"search_replace"
        | b"str_replace" => Some("edit"),
        b"create_file" | b"write" | b"write_file" | b"write_to_file" | b"writefile" => {
            Some("write")
        }
        b"delete" | b"delete_file" => Some("delete"),
        _ => None,
    }
}

fn kind_slot(kind: &str) -> usize {
    match kind {
        "read" => 0,
        "edit" => 1,
        "write" => 2,
        _ => 3,
    }
}

fn contains_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

fn path_key(key: &str) -> bool {
    let trimmed = key.trim();
    if !trimmed.is_ascii() {
        let key = trimmed.to_lowercase();
        return ![
            "command",
            "content",
            "text",
            "prompt",
            "url",
            "body",
            "title",
            "description",
        ]
        .iter()
        .any(|excluded| key.contains(excluded))
            && !matches!(key.as_str(), "cwd" | "workdir" | "directory")
            && (key.contains("file") || key.contains("path"));
    }
    let bytes = trimmed.as_bytes();
    if !(contains_ascii_ci(bytes, b"file") || contains_ascii_ci(bytes, b"path")) {
        return false;
    }
    ![
        b"command".as_slice(),
        b"content",
        b"text",
        b"prompt",
        b"url",
        b"body",
        b"title",
        b"description",
    ]
    .iter()
    .any(|excluded| contains_ascii_ci(bytes, excluded))
}

fn has_url_scheme(text: &str) -> bool {
    let bytes = text.as_bytes();
    let scheme_len = bytes.iter().take_while(|b| b.is_ascii_alphabetic()).count();
    scheme_len > 0 && bytes[scheme_len..].starts_with(b"://")
}

fn is_simple_filename(text: &str) -> bool {
    let Some((stem, ext)) = text.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && !ext.is_empty()
        && stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'@' | b'-'))
        && ext
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn file_path(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() {
        return false;
    }
    let within_limit = if text.is_ascii() {
        text.len() <= 300
    } else {
        text.encode_utf16().count() <= 300
    };
    within_limit
        && !text.contains(['\n', '<', '>', '{', '}'])
        && !has_url_scheme(text)
        && (text.contains(['/', '\\']) || is_simple_filename(text))
}

fn paths(
    value: &Value,
    key: &str,
    depth: usize,
    output: &mut Vec<String>,
    seen: &mut Option<HashSet<String>>,
) {
    if depth > 4 {
        return;
    }
    match value {
        Value::String(text) if path_key(key) && file_path(text) => {
            let trimmed = text.trim();
            if output.is_empty() {
                output.push(trimmed.to_owned());
            } else if output.len() == 1 && seen.is_none() {
                if output[0] != trimmed {
                    let mut set = HashSet::with_capacity(4);
                    set.insert(output[0].clone());
                    let owned = trimmed.to_owned();
                    set.insert(owned.clone());
                    output.push(owned);
                    *seen = Some(set);
                }
            } else if let Some(set) = seen.as_mut()
                && !set.contains(trimmed)
            {
                let owned = trimmed.to_owned();
                set.insert(owned.clone());
                output.push(owned);
            }
        }
        Value::Array(values) => {
            for value in values {
                paths(value, key, depth + 1, output, seen);
            }
        }
        Value::Object(values) => {
            for (key, value) in values {
                paths(value, key, depth + 1, output, seen);
            }
        }
        _ => {}
    }
}

fn operations(tool: &str, input: &Value) -> Vec<(&'static str, String)> {
    let entries = input.as_array().or_else(|| input["content"].as_array());
    if let Some(entries) = entries {
        let patch = entries
            .iter()
            .filter_map(|entry| {
                let kind = match entry["type"].as_str()? {
                    "edit_file" | "update_file" | "move_file" => "edit",
                    "write_file" => "write",
                    "delete_file" => "delete",
                    _ => return None,
                };
                let path = entry["path"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| entry["old_path"].as_str())?
                    .trim();
                (!path.is_empty()).then(|| (kind, path.to_owned()))
            })
            .collect::<Vec<_>>();
        if !patch.is_empty() {
            return patch;
        }
    }
    let Some(kind) = kind(tool) else {
        return Vec::new();
    };
    let mut collected = Vec::new();
    paths(input, "", 0, &mut collected, &mut None);
    collected.into_iter().map(|path| (kind, path)).collect()
}

pub fn summarize(head: &SessionHead, messages: &[Message]) -> Vec<SessionFileActivity> {
    let mut activities = Vec::<SessionFileActivity>::new();
    let mut indexes: [HashMap<String, usize>; 4] = Default::default();
    for message in messages {
        for part in &message.parts {
            if let MessagePart::Tool {
                tool,
                state,
                time_created,
                ..
            } = part
                && let Some(input) = &state.input
            {
                let time = time_created.unwrap_or(message.time_created);
                for (kind, path) in operations(tool, input) {
                    let slot = &mut indexes[kind_slot(kind)];
                    let index = if let Some(&index) = slot.get(path.as_str()) {
                        index
                    } else {
                        let index = activities.len();
                        slot.insert(path.clone(), index);
                        activities.push(SessionFileActivity {
                            reference: head.reference.clone(),
                            project_identity_key: head.project_identity.key.clone(),
                            path,
                            kind: kind.to_owned(),
                            count: 0,
                            latest_time: time,
                        });
                        index
                    };
                    let activity = &mut activities[index];
                    activity.count += 1;
                    activity.latest_time = activity.latest_time.max(time);
                }
            }
        }
    }
    activities.sort_by(|a, b| {
        b.latest_time
            .total_cmp(&a.latest_time)
            .then_with(|| crate::locale::compare(&a.path, &b.path))
    });
    activities
}
