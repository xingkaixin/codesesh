use crate::model::{Message, MessagePart, ToolState};
use serde_json::{Map, Value};

pub(crate) const OMITTED_PLACEHOLDER: &str = "[inline image omitted]";
const TOOL_DATA_URI_MIN_BASE64: usize = 64;
const TEXT_DATA_URI_MIN_BASE64: usize = 1024;
const IMAGE_HINT_BASE64_MIN_LEN: usize = 64;
const GENERIC_RASTER_BASE64_MIN_LEN: usize = 128;

pub(crate) fn strip_from_messages(messages: &mut [Message]) -> bool {
    let mut changed = false;
    for message in messages {
        if strip_from_parts(&mut message.parts) {
            changed = true;
        }
    }
    changed
}

pub(crate) fn strip_from_parts(parts: &mut [MessagePart]) -> bool {
    let mut changed = false;
    for part in parts {
        match part {
            MessagePart::Image {
                url,
                data,
                mime_type,
                ..
            } => {
                if let Some(raw_url) = url.as_deref()
                    && let Some(mime) = parse_inline_image_data_uri(raw_url)
                {
                    if mime_type.is_none() {
                        *mime_type = Some(mime.to_ascii_lowercase());
                    }
                    *url = None;
                    changed = true;
                }
                if let Some(raw_data) = data.take() {
                    if mime_type.is_none() && url.is_none() {
                        let inferred = infer_raster_image_mime(raw_data.trim())
                            .unwrap_or("application/octet-stream");
                        *mime_type = Some(inferred.to_owned());
                    }
                    changed = true;
                }
            }
            MessagePart::Tool { state, .. } => {
                if strip_tool_state(state) {
                    changed = true;
                }
            }
            MessagePart::Text { text, .. } => {
                if scrub_inline_image_data_uris(text, TEXT_DATA_URI_MIN_BASE64) {
                    changed = true;
                }
            }
            MessagePart::Reasoning { .. } | MessagePart::Plan { .. } => {}
        }
    }
    changed
}

/// Exact necessary condition for `strip_from_parts` to modify a v1 `parts_json` payload.
pub(crate) fn raw_parts_may_contain_inline_image(raw: &str) -> bool {
    raw.contains("\"data\"")
        || raw.contains("\"base64\"")
        || raw.contains("\"b64_json\"")
        || raw.contains("\"image_base64\"")
        || find_ascii_case_insensitive(raw.as_bytes(), b";base64,").is_some()
}

/// Returns the MIME type slice (e.g. `image/png`) when `value` is a `data:image/...;base64,...` URI.
pub(crate) fn parse_inline_image_data_uri(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    if trimmed.len() < 20 || !trimmed.get(..11)?.eq_ignore_ascii_case("data:image/") {
        return None;
    }
    let after_data = &trimmed[5..];
    let header_limit = after_data.len().min(128);
    let marker_rel =
        find_ascii_case_insensitive(&after_data.as_bytes()[..header_limit], b";base64,")?;
    let header = &after_data[..marker_rel];
    let mime = header.split(';').next()?;
    if mime.len() <= 6 || !mime.bytes().all(is_mime_byte) {
        return None;
    }
    if !header[mime.len()..].bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    Some(mime)
}

pub(crate) fn infer_raster_image_mime(base64: &str) -> Option<&'static str> {
    if base64.starts_with("iVBORw0KGgo") {
        Some("image/png")
    } else if base64.starts_with("/9j/") {
        Some("image/jpeg")
    } else if base64.starts_with("R0lGODlh") || base64.starts_with("R0lGODdh") {
        Some("image/gif")
    } else if base64.starts_with("UklGR") {
        Some("image/webp")
    } else {
        None
    }
}

fn strip_tool_state(state: &mut ToolState) -> bool {
    let mut changed = false;
    for slot in [
        &mut state.input,
        &mut state.output,
        &mut state.error,
        &mut state.metadata,
    ] {
        if let Some(value) = slot.as_mut()
            && strip_tool_value(value, None)
        {
            changed = true;
        }
    }
    changed
}

fn strip_tool_value(value: &mut Value, parent_key: Option<&str>) -> bool {
    match value {
        Value::String(text) => scrub_inline_image_data_uris(text, TOOL_DATA_URI_MIN_BASE64),
        Value::Array(items) => {
            let mut changed = false;
            for item in items {
                if strip_tool_value(item, parent_key) {
                    changed = true;
                }
            }
            changed
        }
        Value::Object(map) => strip_tool_object(map, parent_key),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

fn strip_tool_object(map: &mut Map<String, Value>, parent_key: Option<&str>) -> bool {
    let mut changed = false;
    let typed_image = is_image_object_type(map);
    if typed_image {
        for key in ["data", "base64", "b64_json", "image_base64"] {
            if map
                .get(key)
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
            {
                map.remove(key);
                changed = true;
            }
        }
        for key in ["url", "image_url"] {
            if map
                .get(key)
                .and_then(Value::as_str)
                .is_some_and(|s| parse_inline_image_data_uri(s).is_some())
            {
                map.remove(key);
                changed = true;
            }
        }
        if let Some(Value::Object(image_url)) = map.get_mut("image_url")
            && image_url
                .get("url")
                .and_then(Value::as_str)
                .is_some_and(|s| parse_inline_image_data_uri(s).is_some())
        {
            image_url.remove("url");
            changed = true;
        }
        if let Some(Value::Object(source)) = map.get_mut("source") {
            if source
                .get("data")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
            {
                source.remove("data");
                changed = true;
            }
            if source
                .get("url")
                .and_then(Value::as_str)
                .is_some_and(|s| parse_inline_image_data_uri(s).is_some())
            {
                source.remove("url");
                changed = true;
            }
        }
    }

    let image_hint = typed_image || object_hints_image(map, parent_key);
    for key in ["data", "base64", "b64_json", "image_base64"] {
        let should_remove = map.get(key).and_then(Value::as_str).is_some_and(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return false;
            }
            if parse_inline_image_data_uri(trimmed).is_some() {
                return true;
            }
            let key_specific_hint = matches!(key, "b64_json" | "image_base64");
            if (image_hint || key_specific_hint)
                && trimmed.len() >= IMAGE_HINT_BASE64_MIN_LEN
                && looks_like_base64_payload(trimmed, IMAGE_HINT_BASE64_MIN_LEN)
            {
                return true;
            }
            trimmed.len() >= GENERIC_RASTER_BASE64_MIN_LEN
                && infer_raster_image_mime(trimmed).is_some()
                && looks_like_base64_payload(trimmed, GENERIC_RASTER_BASE64_MIN_LEN)
        });
        if should_remove {
            map.remove(key);
            changed = true;
        }
    }

    for (key, value) in map.iter_mut() {
        if strip_tool_value(value, Some(key.as_str())) {
            changed = true;
        }
    }
    changed
}

fn is_image_object_type(map: &Map<String, Value>) -> bool {
    map.get("type").and_then(Value::as_str).is_some_and(|kind| {
        kind.eq_ignore_ascii_case("image")
            || kind.eq_ignore_ascii_case("input_image")
            || kind.eq_ignore_ascii_case("image_url")
    })
}

fn key_hints_image(key: &str) -> bool {
    let bytes = key.as_bytes();
    find_ascii_case_insensitive(bytes, b"image").is_some()
        || find_ascii_case_insensitive(bytes, b"img").is_some()
        || find_ascii_case_insensitive(bytes, b"screenshot").is_some()
        || find_ascii_case_insensitive(bytes, b"thumbnail").is_some()
}

fn object_hints_image(map: &Map<String, Value>, parent_key: Option<&str>) -> bool {
    if parent_key.is_some_and(key_hints_image) {
        return true;
    }
    for key in [
        "mime_type",
        "mimeType",
        "media_type",
        "mediaType",
        "mime",
        "content_type",
        "contentType",
    ] {
        if map.get(key).and_then(Value::as_str).is_some_and(|value| {
            value
                .trim()
                .get(..6)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("image/"))
        }) {
            return true;
        }
    }
    false
}

fn scrub_inline_image_data_uris(text: &mut String, min_base64_len: usize) -> bool {
    if text.len() < 20 + min_base64_len {
        return false;
    }
    let bytes = text.as_bytes();
    let Some(first) = find_ascii_case_insensitive(bytes, b"data:image/") else {
        return false;
    };
    let mut out: Option<String> = None;
    let mut copied = 0usize;
    let mut i = first;
    while i < bytes.len() {
        let Some(rel) = find_ascii_case_insensitive(&bytes[i..], b"data:image/") else {
            break;
        };
        let start = i + rel;
        let after_data_start = start + 5;
        let header_end = bytes.len().min(after_data_start + 128);
        if let Some(marker_rel) =
            find_ascii_case_insensitive(&bytes[after_data_start..header_end], b";base64,")
        {
            let header = &bytes[after_data_start..after_data_start + marker_rel];
            let mime_end = header
                .iter()
                .position(|&b| b == b';')
                .unwrap_or(header.len());
            let mime = &header[..mime_end];
            let valid_header = mime.len() > 6
                && mime.iter().all(|&b| is_mime_byte(b))
                && header[mime_end..].iter().all(u8::is_ascii_graphic);
            if valid_header {
                let payload_start = after_data_start + marker_rel + 8;
                let mut payload_end = payload_start;
                while payload_end < bytes.len() && is_base64_byte(bytes[payload_end]) {
                    payload_end += 1;
                }
                if payload_end - payload_start >= min_base64_len {
                    let buf = out.get_or_insert_with(|| String::with_capacity(start + 64));
                    buf.push_str(&text[copied..start]);
                    buf.push_str(OMITTED_PLACEHOLDER);
                    copied = payload_end;
                    i = payload_end;
                    continue;
                }
                i = payload_end.max(start + 11);
                continue;
            }
        }
        i = start + 11;
    }
    if let Some(mut buf) = out {
        buf.push_str(&text[copied..]);
        *text = buf;
        true
    } else {
        false
    }
}

#[inline]
fn is_mime_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'+' | b'-' | b'_')
}

#[inline]
fn is_base64_data_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'-' | b'_')
}

#[inline]
fn is_base64_byte(byte: u8) -> bool {
    is_base64_data_byte(byte) || byte == b'='
}

fn looks_like_base64_payload(trimmed: &str, min_non_ws: usize) -> bool {
    let mut non_ws = 0usize;
    let mut seen_pad = false;
    for &byte in trimmed.as_bytes() {
        if matches!(byte, b'\n' | b'\r') {
            continue;
        }
        if byte == b'=' {
            seen_pad = true;
            non_ws += 1;
            continue;
        }
        if seen_pad || !is_base64_data_byte(byte) {
            return false;
        }
        non_ws += 1;
    }
    non_ws >= min_non_ws
}

fn find_ascii_case_insensitive(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    let first_lower = needle[0].to_ascii_lowercase();
    let first_upper = needle[0].to_ascii_uppercase();
    let limit = haystack.len() - needle.len();
    let mut i = 0;
    while i <= limit {
        let b = haystack[i];
        if (b == first_lower || b == first_upper)
            && haystack[i..i + needle.len()].eq_ignore_ascii_case(needle)
        {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Role, ToolPartStatus};
    use serde_json::json;

    fn tool_part(state: ToolState) -> MessagePart {
        MessagePart::Tool {
            tool: "test".into(),
            call_id: Some("c1".into()),
            state: Box::new(state),
            time_created: Some(100.0),
            title: None,
        }
    }

    #[test]
    fn strips_top_level_image_data_and_data_uris_while_preserving_remote_urls() {
        let mut parts = vec![
            MessagePart::Image {
                url: None,
                data: Some("iVBORw0KGgoAAAANSUhEUg==".into()),
                mime_type: Some("image/png".into()),
                time_created: Some(10.0),
            },
            MessagePart::Image {
                url: Some("DATA:IMAGE/JPEG;charset=utf-8;BASE64,/9j/4AAQSkZJRg==".into()),
                data: None,
                mime_type: None,
                time_created: Some(20.0),
            },
            MessagePart::Image {
                url: Some("https://tracker.invalid/tool-output.png".into()),
                data: None,
                mime_type: Some("image/png".into()),
                time_created: Some(30.0),
            },
            MessagePart::Image {
                url: Some("file:///tmp/ref.webp".into()),
                data: None,
                mime_type: Some("image/webp".into()),
                time_created: Some(40.0),
            },
        ];

        assert!(strip_from_parts(&mut parts));
        assert_eq!(
            parts,
            vec![
                MessagePart::Image {
                    url: None,
                    data: None,
                    mime_type: Some("image/png".into()),
                    time_created: Some(10.0),
                },
                MessagePart::Image {
                    url: None,
                    data: None,
                    mime_type: Some("image/jpeg".into()),
                    time_created: Some(20.0),
                },
                MessagePart::Image {
                    url: Some("https://tracker.invalid/tool-output.png".into()),
                    data: None,
                    mime_type: Some("image/png".into()),
                    time_created: Some(30.0),
                },
                MessagePart::Image {
                    url: Some("file:///tmp/ref.webp".into()),
                    data: None,
                    mime_type: Some("image/webp".into()),
                    time_created: Some(40.0),
                },
            ]
        );
        assert!(!strip_from_parts(&mut parts));
    }

    #[test]
    fn strips_structured_tool_images_across_codex_claude_pi_and_openai_shapes() {
        let mut parts = vec![tool_part(ToolState {
            status: ToolPartStatus::Completed,
            input: Some(json!([
                {"type": "input_image", "image_url": "data:image/png;base64,eA=="},
                {"type": "image_url", "image_url": {"url": "data:image/webp;base64,UklGRh4="}},
                {"type": "image_url", "image_url": {"url": "https://example.com/keep.png"}}
            ])),
            output: Some(json!([
                {"type": "text", "text": "Captured viewport"},
                {"type": "image", "mime_type": "image/png", "data": "AAABBB=="},
                {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "iVBORw0KGgo="}},
                {"type": "image", "b64_json": "CCCDDD==", "url": "https://example.com/remote.png"}
            ])),
            error: Some(json!({"type": "image", "image_base64": "EEEFFF=="})),
            metadata: Some(json!({"type": "image", "base64": "GGGHHH=="})),
        })];

        assert!(strip_from_parts(&mut parts));
        let MessagePart::Tool { state, .. } = &parts[0] else {
            panic!("expected tool");
        };
        assert_eq!(
            state.input,
            Some(json!([
                {"type": "input_image"},
                {"type": "image_url", "image_url": {}},
                {"type": "image_url", "image_url": {"url": "https://example.com/keep.png"}}
            ]))
        );
        assert_eq!(
            state.output,
            Some(json!([
                {"type": "text", "text": "Captured viewport"},
                {"type": "image", "mime_type": "image/png"},
                {"type": "image", "source": {"type": "base64", "media_type": "image/png"}},
                {"type": "image", "url": "https://example.com/remote.png"}
            ]))
        );
        assert_eq!(state.error, Some(json!({"type": "image"})));
        assert_eq!(state.metadata, Some(json!({"type": "image"})));
        assert!(!strip_from_parts(&mut parts));
    }

    #[test]
    fn strips_grok_image_content_zcode_display_images_and_unhinted_raster_magic() {
        let png_64 = format!("iVBORw0KGgo{}", "A".repeat(60));
        let jpeg_128 = format!("/9j/{}", "B".repeat(130));
        let gif_128 = format!("R0lGODlh{}", "C".repeat(130));
        let webp_128 = format!("UklGR{}", "D".repeat(130));
        let non_image_b64 = format!("eyJhbGciOiJIUzI1NiJ9{}", "E".repeat(140));
        let normal_prose = "The quick brown fox jumps over the lazy dog ".repeat(5);

        let mut parts = vec![tool_part(ToolState {
            status: ToolPartStatus::Completed,
            input: Some(json!({
                "blob": {"data": jpeg_128},
                "anim": {"base64": gif_128},
                "thumb": {"data": webp_128},
                "jwt": {"data": non_image_b64},
                "doc": {"data": normal_prose}
            })),
            output: Some(json!({
                "ImageContent": {"data": png_64, "mimeType": "image/png"},
                "summary": "ok"
            })),
            error: None,
            metadata: Some(json!({
                "display": {
                    "images": [
                        {"base64": "X".repeat(80), "width": 800, "height": 600}
                    ]
                }
            })),
        })];

        assert!(strip_from_parts(&mut parts));
        let MessagePart::Tool { state, .. } = &parts[0] else {
            panic!("expected tool");
        };
        assert_eq!(
            state.input,
            Some(json!({
                "blob": {},
                "anim": {},
                "thumb": {},
                "jwt": {"data": non_image_b64},
                "doc": {"data": normal_prose}
            }))
        );
        assert_eq!(
            state.output,
            Some(json!({
                "ImageContent": {"mimeType": "image/png"},
                "summary": "ok"
            }))
        );
        assert_eq!(
            state.metadata,
            Some(json!({
                "display": {
                    "images": [{"width": 800, "height": 600}]
                }
            }))
        );
    }

    #[test]
    fn scrubs_data_uris_in_tool_strings_and_large_text_while_preserving_small_prose_snippets() {
        let tool_payload = "A".repeat(80);
        let text_large_payload = "B".repeat(1200);
        let text_tiny_svg = "PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=";

        let mut messages = vec![Message {
            cost_inputs: Vec::new(),
            cost_breakdown: None,
            id: "m1".into(),
            role: Role::User,
            agent: None,
            time_created: 1.0,
            time_completed: None,
            mode: None,
            model: None,
            provider: None,
            tokens: None,
            cost: None,
            cost_source: None,
            subagent_id: None,
            nickname: None,
            automated: None,
            parts: vec![
                tool_part(ToolState {
                    status: ToolPartStatus::Completed,
                    input: None,
                    output: Some(Value::String(format!(
                        "[Attachment] shot.png data:image/png;base64,{tool_payload}\nNext line"
                    ))),
                    error: None,
                    metadata: None,
                }),
                MessagePart::Text {
                    text: format!(
                        "前缀 [unsupported content: {{\"type\":\"image_url\",\"image_url\":{{\"url\":\"data:image/png;base64,{text_large_payload}\"}}}}] 后缀"
                    ),
                    time_created: Some(1.0),
                },
                MessagePart::Text {
                    text: format!(
                        "CSS icon: background: url(\"data:image/svg+xml;base64,{text_tiny_svg}\");"
                    ),
                    time_created: Some(2.0),
                },
            ],
        }];

        assert!(strip_from_messages(&mut messages));
        let MessagePart::Tool { state, .. } = &messages[0].parts[0] else {
            panic!("expected tool");
        };
        assert_eq!(
            state.output,
            Some(Value::String(
                "[Attachment] shot.png [inline image omitted]\nNext line".into()
            ))
        );
        assert_eq!(
            messages[0].parts[1],
            MessagePart::Text {
                text: "前缀 [unsupported content: {\"type\":\"image_url\",\"image_url\":{\"url\":\"[inline image omitted]\"}}] 后缀".into(),
                time_created: Some(1.0),
            }
        );
        assert_eq!(
            messages[0].parts[2],
            MessagePart::Text {
                text: format!(
                    "CSS icon: background: url(\"data:image/svg+xml;base64,{text_tiny_svg}\");"
                ),
                time_created: Some(2.0),
            }
        );
        assert!(!strip_from_messages(&mut messages));
    }

    #[test]
    fn raw_prefilter_matches_every_strippable_shape_and_skips_plain_logs() {
        assert!(!raw_parts_may_contain_inline_image(
            r#"[{"type":"text","text":"docker image build completed without issues"}]"#
        ));
        assert!(raw_parts_may_contain_inline_image(
            r#"[{"type":"image","data":"abc","mime_type":"image/png"}]"#
        ));
        assert!(raw_parts_may_contain_inline_image(
            r#"[{"type":"text","text":"data:image/png;BASE64,AAAA"}]"#
        ));
        assert!(raw_parts_may_contain_inline_image(
            r#"[{"type":"tool","tool":"z","state":{"status":"completed","metadata":{"display":{"images":[{"base64":"AAAA"}]}}}}]"#
        ));
    }
}
