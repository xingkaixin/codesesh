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

fn visit_paths<'a>(
    value: &'a Value,
    key: &str,
    depth: usize,
    first: &mut Option<&'a str>,
    seen: &mut Option<HashSet<&'a str>>,
    emit: &mut impl FnMut(&'a str),
) {
    if depth > 4 {
        return;
    }
    match value {
        Value::String(text) if path_key(key) && file_path(text) => {
            let trimmed = text.trim();
            match *first {
                None => {
                    *first = Some(trimmed);
                    emit(trimmed);
                }
                Some(prev) if seen.is_none() => {
                    if prev != trimmed {
                        let mut set = HashSet::with_capacity(4);
                        set.insert(prev);
                        set.insert(trimmed);
                        *seen = Some(set);
                        emit(trimmed);
                    }
                }
                Some(_) => {
                    if seen.as_mut().expect("seen initialized").insert(trimmed) {
                        emit(trimmed);
                    }
                }
            }
        }
        Value::Array(values) => {
            for value in values {
                visit_paths(value, key, depth + 1, first, seen, emit);
            }
        }
        Value::Object(values) => {
            for (key, value) in values {
                visit_paths(value, key, depth + 1, first, seen, emit);
            }
        }
        _ => {}
    }
}

fn visit_operations<'a>(tool: &str, input: &'a Value, mut emit: impl FnMut(&'static str, &'a str)) {
    let entries = input.as_array().or_else(|| input["content"].as_array());
    if let Some(entries) = entries {
        let mut emitted = false;
        for entry in entries {
            let Some(kind) = entry["type"].as_str().and_then(|kind| match kind {
                "edit_file" | "update_file" | "move_file" => Some("edit"),
                "write_file" => Some("write"),
                "delete_file" => Some("delete"),
                _ => None,
            }) else {
                continue;
            };
            let Some(path) = entry["path"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| entry["old_path"].as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            emitted = true;
            emit(kind, path);
        }
        if emitted {
            return;
        }
    }
    let Some(kind) = kind(tool) else {
        return;
    };
    let mut first = None;
    let mut seen = None;
    visit_paths(input, "", 0, &mut first, &mut seen, &mut |path| {
        emit(kind, path);
    });
}

pub fn summarize(head: &SessionHead, messages: &[Message]) -> Vec<SessionFileActivity> {
    let mut activities = Vec::<SessionFileActivity>::new();
    let mut indexes: [HashMap<&str, usize>; 4] = Default::default();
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
                visit_operations(tool, input, |kind, path| {
                    let slot = &mut indexes[kind_slot(kind)];
                    let index = if let Some(&index) = slot.get(path) {
                        index
                    } else {
                        let index = activities.len();
                        slot.insert(path, index);
                        activities.push(SessionFileActivity {
                            reference: head.reference.clone(),
                            project_identity_key: head.project_identity.key.clone(),
                            path: path.to_owned(),
                            kind: kind.to_owned(),
                            count: 0,
                            latest_time: time,
                        });
                        index
                    };
                    let activity = &mut activities[index];
                    activity.count += 1;
                    activity.latest_time = activity.latest_time.max(time);
                });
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
