use crate::model::{MessagePart, MessageTokens, PlanApprovalStatus, SessionHead, ToolState};
use serde::Serialize;
use serde_json::Value;

const ESCAPE: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 0x20 {
        table[i] = b'u';
        i += 1;
    }
    table[0x08] = b'b';
    table[0x09] = b't';
    table[0x0a] = b'n';
    table[0x0c] = b'f';
    table[0x0d] = b'r';
    table[b'"' as usize] = b'"';
    table[b'\\' as usize] = b'\\';
    table
};

pub fn stringify(value: &impl Serialize) -> serde_json::Result<String> {
    let value = serde_json::to_value(value)?;
    Ok(stringify_value(&value))
}

struct JsFormatter;

impl serde_json::ser::Formatter for JsFormatter {
    fn write_f32<W>(&mut self, writer: &mut W, value: f32) -> std::io::Result<()>
    where
        W: ?Sized + std::io::Write,
    {
        writer.write_all(ryu_js::Buffer::new().format(f64::from(value)).as_bytes())
    }

    fn write_f64<W>(&mut self, writer: &mut W, value: f64) -> std::io::Result<()>
    where
        W: ?Sized + std::io::Write,
    {
        writer.write_all(ryu_js::Buffer::new().format(value).as_bytes())
    }
}

/// Streams a `Serialize` value directly with JS number formatting (`ryu_js`) without building a `Value` DOM.
/// Callers must already serialize object keys in JS property order (e.g. fixed structs and `BTreeMap<usize, _>`).
pub fn stringify_js(value: &impl Serialize) -> serde_json::Result<String> {
    let mut buf = Vec::with_capacity(256);
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, JsFormatter);
    value.serialize(&mut ser)?;
    Ok(String::from_utf8(buf).expect("JSON output is valid UTF-8"))
}

pub fn stringify_value(value: &Value) -> String {
    let mut out = Vec::with_capacity(128);
    write_value(value, &mut out);
    // All written bytes are ASCII punctuation/digits or valid UTF-8 slices.
    String::from_utf8(out).expect("JSON output is valid UTF-8")
}

#[cfg(test)]
pub fn message_parts(head: &SessionHead, parts: &[MessagePart]) -> serde_json::Result<String> {
    let mut out = Vec::with_capacity(256);
    write_message_parts(head, parts, &mut out);
    Ok(String::from_utf8(out).expect("JSON output is valid UTF-8"))
}

pub fn write_message_parts(head: &SessionHead, parts: &[MessagePart], out: &mut Vec<u8>) {
    write_message_parts_for_agent(
        head.reference.agent_name.as_str(),
        head.stats.total_tokens.is_some(),
        parts,
        out,
    );
}

pub(crate) fn write_message_parts_for_agent(
    agent: &str,
    has_total_tokens: bool,
    parts: &[MessagePart],
    out: &mut Vec<u8>,
) {
    // Node cursors hash JSON text, including each adapter's property insertion order.
    let reorder_tool = matches!(agent, "dsh" | "deepchat")
        || (matches!(agent, "opencode" | "zcode") && has_total_tokens);
    let grok = agent == "grok";

    out.push(b'[');
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        match part {
            MessagePart::Text { text, time_created } => {
                out.extend_from_slice(br#"{"type":"text","text":"#);
                write_str(text, out);
                if let Some(ts) = time_created {
                    out.extend_from_slice(br#","time_created":"#);
                    write_f64(*ts, out);
                }
                out.push(b'}');
            }
            MessagePart::Reasoning { text, time_created } => {
                out.extend_from_slice(br#"{"type":"reasoning","text":"#);
                write_str(text, out);
                if let Some(ts) = time_created {
                    out.extend_from_slice(br#","time_created":"#);
                    write_f64(*ts, out);
                }
                out.push(b'}');
            }
            MessagePart::Plan {
                text,
                approval_status,
                time_created,
            } => {
                out.extend_from_slice(br#"{"type":"plan","text":"#);
                write_str(text, out);
                out.extend_from_slice(br#","approval_status":"#);
                out.extend_from_slice(match approval_status {
                    PlanApprovalStatus::Pending => br#""pending""#,
                    PlanApprovalStatus::Success => br#""success""#,
                    PlanApprovalStatus::Fail => br#""fail""#,
                });
                if let Some(ts) = time_created {
                    out.extend_from_slice(br#","time_created":"#);
                    write_f64(*ts, out);
                }
                out.push(b'}');
            }
            MessagePart::Tool {
                tool,
                call_id,
                state,
                time_created,
                title,
            } => {
                out.extend_from_slice(br#"{"type":"tool","tool":"#);
                write_str(tool, out);
                if let Some(call_id) = call_id {
                    out.extend_from_slice(br#","callID":"#);
                    write_str(call_id, out);
                }
                if reorder_tool {
                    if let Some(ts) = time_created {
                        out.extend_from_slice(br#","time_created":"#);
                        write_f64(*ts, out);
                    }
                    out.extend_from_slice(br#","state":"#);
                    write_tool_state(state, true, out);
                } else {
                    out.extend_from_slice(br#","state":"#);
                    write_tool_state(state, true, out);
                    if let Some(ts) = time_created {
                        out.extend_from_slice(br#","time_created":"#);
                        write_f64(*ts, out);
                    }
                }
                if let Some(title) = title {
                    out.extend_from_slice(br#","title":"#);
                    write_str(title, out);
                }
                out.push(b'}');
            }
            MessagePart::Image {
                url,
                data,
                mime_type,
                time_created,
            } => {
                out.extend_from_slice(br#"{"type":"image""#);
                if grok && data.is_some() {
                    if let Some(data) = data {
                        out.extend_from_slice(br#","data":"#);
                        write_str(data, out);
                    }
                    if let Some(mime_type) = mime_type {
                        out.extend_from_slice(br#","mime_type":"#);
                        write_str(mime_type, out);
                    }
                    if let Some(url) = url {
                        out.extend_from_slice(br#","url":"#);
                        write_str(url, out);
                    }
                } else {
                    if let Some(url) = url {
                        out.extend_from_slice(br#","url":"#);
                        write_str(url, out);
                    }
                    if let Some(data) = data {
                        out.extend_from_slice(br#","data":"#);
                        write_str(data, out);
                    }
                    if let Some(mime_type) = mime_type {
                        out.extend_from_slice(br#","mime_type":"#);
                        write_str(mime_type, out);
                    }
                }
                if let Some(ts) = time_created {
                    out.extend_from_slice(br#","time_created":"#);
                    write_f64(*ts, out);
                }
                out.push(b'}');
            }
        }
    }
    out.push(b']');
}

pub fn tool_metadata_parts(parts: &[MessagePart]) -> Option<String> {
    let mut out = Vec::new();
    for part in parts {
        if let MessagePart::Tool {
            tool,
            call_id,
            state,
            title,
            ..
        } = part
        {
            if out.is_empty() {
                out.reserve(128);
                out.push(b'[');
            } else {
                out.push(b',');
            }
            out.extend_from_slice(br#"{"type":"tool","tool":"#);
            write_str(tool, &mut out);
            if let Some(call_id) = call_id {
                out.extend_from_slice(br#","callID":"#);
                write_str(call_id, &mut out);
            }
            out.extend_from_slice(br#","state":"#);
            write_tool_state(state, false, &mut out);
            if let Some(title) = title {
                out.extend_from_slice(br#","title":"#);
                write_str(title, &mut out);
            }
            out.push(b'}');
        }
    }
    if out.is_empty() {
        return None;
    }
    out.push(b']');
    Some(String::from_utf8(out).expect("JSON output is valid UTF-8"))
}

fn write_tool_state(state: &ToolState, include_io: bool, out: &mut Vec<u8>) {
    out.extend_from_slice(br#"{"status":"#);
    write_str(state.status.as_str(), out);
    if include_io {
        if let Some(input) = &state.input {
            out.extend_from_slice(br#","input":"#);
            write_value(input, out);
        }
        if let Some(output) = &state.output {
            out.extend_from_slice(br#","output":"#);
            write_value(output, out);
        }
    }
    if let Some(error) = &state.error {
        out.extend_from_slice(br#","error":"#);
        write_value(error, out);
    }
    if let Some(metadata) = &state.metadata {
        out.extend_from_slice(br#","metadata":"#);
        write_value(metadata, out);
    }
    out.push(b'}');
}

#[cfg(test)]
pub fn tokens(agent: &str, tokens: &MessageTokens) -> serde_json::Result<String> {
    let mut out = Vec::with_capacity(96);
    write_tokens(agent, tokens, &mut out);
    Ok(String::from_utf8(out).expect("JSON output is valid UTF-8"))
}

pub fn write_tokens(agent: &str, tokens: &MessageTokens, out: &mut Vec<u8>) {
    out.push(b'{');
    let mut first = true;
    let mut push_field = |key: &[u8], value: Option<f64>, out: &mut Vec<u8>| {
        if let Some(value) = value {
            if !first {
                out.push(b',');
            }
            first = false;
            out.extend_from_slice(key);
            write_f64(value, out);
        }
    };
    if agent == "cherrystudio" {
        push_field(br#""input":"#, tokens.input, out);
        push_field(br#""output":"#, tokens.output, out);
        push_field(br#""cache_read":"#, tokens.cache_read, out);
        push_field(br#""cache_create":"#, tokens.cache_create, out);
        push_field(br#""reasoning":"#, tokens.reasoning, out);
    } else {
        push_field(br#""input":"#, tokens.input, out);
        push_field(br#""output":"#, tokens.output, out);
        push_field(br#""reasoning":"#, tokens.reasoning, out);
        push_field(br#""cache_read":"#, tokens.cache_read, out);
        push_field(br#""cache_create":"#, tokens.cache_create, out);
        push_field(br#""cache_create_1h":"#, tokens.cache_create_1h, out);
    }
    out.push(b'}');
}

#[inline]
fn write_f64(value: f64, out: &mut Vec<u8>) {
    if value.is_finite() {
        out.extend_from_slice(ryu_js::Buffer::new().format(value).as_bytes());
    } else {
        out.extend_from_slice(b"null");
    }
}

#[inline]
pub(super) fn write_str(value: &str, out: &mut Vec<u8>) {
    out.push(b'"');
    let bytes = value.as_bytes();
    let mut start = 0;
    for (index, &byte) in bytes.iter().enumerate() {
        let escape = ESCAPE[byte as usize];
        if escape == 0 {
            continue;
        }
        if start < index {
            out.extend_from_slice(&bytes[start..index]);
        }
        if escape == b'u' {
            const HEX: &[u8; 16] = b"0123456789abcdef";
            out.extend_from_slice(&[
                b'\\',
                b'u',
                b'0',
                b'0',
                HEX[(byte >> 4) as usize],
                HEX[(byte & 0x0f) as usize],
            ]);
        } else {
            out.push(b'\\');
            out.push(escape);
        }
        start = index + 1;
    }
    if start < bytes.len() {
        out.extend_from_slice(&bytes[start..]);
    }
    out.push(b'"');
}

#[inline]
fn js_array_index(key: &str) -> Option<u32> {
    let bytes = key.as_bytes();
    if bytes.is_empty() || bytes.len() > 10 {
        return None;
    }
    if bytes[0] == b'0' {
        return (bytes.len() == 1).then_some(0);
    }
    if !bytes[0].is_ascii_digit() {
        return None;
    }
    let mut acc = u64::from(bytes[0] - b'0');
    for &byte in &bytes[1..] {
        if !byte.is_ascii_digit() {
            return None;
        }
        acc = acc * 10 + u64::from(byte - b'0');
    }
    (acc < u64::from(u32::MAX)).then_some(acc as u32)
}

fn write_value(value: &Value, out: &mut Vec<u8>) {
    match value {
        Value::Null => out.extend_from_slice(b"null"),
        Value::Bool(true) => out.extend_from_slice(b"true"),
        Value::Bool(false) => out.extend_from_slice(b"false"),
        Value::Number(number) => write_f64(number.as_f64().expect("JSON number is finite"), out),
        Value::String(text) => write_str(text, out),
        Value::Array(values) => {
            out.push(b'[');
            for (index, item) in values.iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write_value(item, out);
            }
            out.push(b']');
        }
        Value::Object(values) => {
            out.push(b'{');
            let has_index = values.keys().any(|key| {
                key.as_bytes().first().is_some_and(u8::is_ascii_digit)
                    && js_array_index(key).is_some()
            });
            if !has_index {
                for (index, (key, item)) in values.iter().enumerate() {
                    if index > 0 {
                        out.push(b',');
                    }
                    write_str(key, out);
                    out.push(b':');
                    write_value(item, out);
                }
            } else {
                let mut numeric: Vec<(u32, &str, &Value)> = values
                    .iter()
                    .filter_map(|(key, item)| {
                        js_array_index(key).map(|index| (index, key.as_str(), item))
                    })
                    .collect();
                numeric.sort_unstable_by_key(|(index, _, _)| *index);
                let mut first = true;
                for (_, key, item) in numeric {
                    if !first {
                        out.push(b',');
                    }
                    first = false;
                    write_str(key, out);
                    out.push(b':');
                    write_value(item, out);
                }
                for (key, item) in values {
                    if js_array_index(key).is_some() {
                        continue;
                    }
                    if !first {
                        out.push(b',');
                    }
                    first = false;
                    write_str(key, out);
                    out.push(b':');
                    write_value(item, out);
                }
            }
            out.push(b'}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ProjectIdentity, SessionReference, SessionStats, ToolPartStatus};
    use serde_json::json;

    #[test]
    fn string_escaping_matches_serde_json_for_all_ascii_and_unicode() {
        let mut s = String::new();
        for b in 0u8..=127 {
            s.push(b as char);
        }
        s.push_str("中文 🔎 \u{2028}\u{2029}\u{00a0}");
        let mut out = Vec::new();
        write_str(&s, &mut out);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            serde_json::to_string(&s).unwrap()
        );
    }

    #[test]
    fn js_array_index_ordering_and_adapter_part_orders_match_legacy() {
        let mut map = serde_json::Map::new();
        for (k, v) in [
            ("b", json!(1)),
            ("10", json!(2)),
            ("01", json!(3)),
            ("2", json!(4)),
            ("0", json!(5)),
            ("4294967295", json!(6)),
            ("4294967294", json!(7)),
            ("a", json!(8)),
        ] {
            map.insert(k.into(), v);
        }
        assert_eq!(
            stringify_value(&Value::Object(map)),
            r#"{"0":5,"2":4,"10":2,"4294967294":7,"b":1,"01":3,"4294967295":6,"a":8}"#
        );

        let make_head = |agent: &str, total_tokens: Option<f64>| SessionHead {
            version: None,
            summary_files: None,
            reference: SessionReference {
                source_node_id: "local".into(),
                agent_name: agent.into(),
                session_id: "s1".into(),
            },
            title: String::new(),
            directory: String::new(),
            display_title: None,
            parent_reference: None,
            project_identity: ProjectIdentity {
                kind: "path".into(),
                key: "/".into(),
                display_name: "/".into(),
            },
            recorded_git_remotes: Vec::new(),
            project_identity_resolver_revision: None,
            project_identity_input_signature: None,
            time_created: 0.0,
            time_updated: 0.0,
            stats: SessionStats {
                total_tokens,
                ..Default::default()
            },
            model_usage: None,
            smart_tags: Vec::new(),
            smart_tags_source_updated_at: None,
            smart_tags_classifier_revision: None,
        };

        let tool_part = MessagePart::Tool {
            tool: "read".into(),
            call_id: Some("c1".into()),
            state: Box::new(ToolState {
                status: ToolPartStatus::Completed,
                input: Some(json!({"2": "two", "1": "one", "x": null})),
                output: Some(Value::Null),
                error: None,
                metadata: Some(json!({"ms": 1.5})),
            }),
            time_created: Some(123.0),
            title: Some("Read".into()),
        };
        assert_eq!(
            message_parts(&make_head("codex", None), std::slice::from_ref(&tool_part)).unwrap(),
            r#"[{"type":"tool","tool":"read","callID":"c1","state":{"status":"completed","input":{"1":"one","2":"two","x":null},"output":null,"metadata":{"ms":1.5}},"time_created":123,"title":"Read"}]"#
        );
        assert_eq!(
            message_parts(
                &make_head("opencode", Some(10.0)),
                std::slice::from_ref(&tool_part)
            )
            .unwrap(),
            r#"[{"type":"tool","tool":"read","callID":"c1","time_created":123,"state":{"status":"completed","input":{"1":"one","2":"two","x":null},"output":null,"metadata":{"ms":1.5}},"title":"Read"}]"#
        );
        let img = MessagePart::Image {
            url: Some("https://x".into()),
            data: Some("abc".into()),
            mime_type: Some("image/png".into()),
            time_created: Some(5.0),
        };
        assert_eq!(
            message_parts(&make_head("grok", None), std::slice::from_ref(&img)).unwrap(),
            r#"[{"type":"image","data":"abc","mime_type":"image/png","url":"https://x","time_created":5}]"#
        );
        assert_eq!(
            message_parts(&make_head("codex", None), std::slice::from_ref(&img)).unwrap(),
            r#"[{"type":"image","url":"https://x","data":"abc","mime_type":"image/png","time_created":5}]"#
        );

        let toks = MessageTokens {
            input: Some(1.0),
            output: Some(2.0),
            reasoning: Some(3.0),
            cache_read: Some(4.0),
            cache_create: Some(5.0),
            cache_create_1h: Some(6.0),
        };
        assert_eq!(
            tokens("cherrystudio", &toks).unwrap(),
            r#"{"input":1,"output":2,"cache_read":4,"cache_create":5,"reasoning":3}"#
        );
        assert_eq!(
            tokens("codex", &toks).unwrap(),
            r#"{"input":1,"output":2,"reasoning":3,"cache_read":4,"cache_create":5,"cache_create_1h":6}"#
        );
    }
}
