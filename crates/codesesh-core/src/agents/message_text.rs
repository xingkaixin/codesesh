use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

// Match the JavaScript reference parser’s ASCII word boundaries.
static BLOCKS: LazyLock<Vec<(Regex, Regex, Regex)>> = LazyLock::new(|| {
    [
        "command-message",
        "command-name",
        "local-command-caveat",
        "local-command-stdout",
        "system-reminder",
    ]
    .iter()
    .map(|tag| {
        (
            Regex::new(&format!(
                r"(?is)(^|\r?\n)[ \t]*<{tag}(?-u:\b)[^>]*>.*?</{tag}>[ \t]*(?:\r?\n|$)"
            ))
            .unwrap(),
            Regex::new(&format!(r"(?is)<{tag}(?-u:\b)[^>]*>.*?</{tag}>")).unwrap(),
            Regex::new(&format!(r"(?is)\n*<{tag}(?-u:\b)[^>]*>.*$")).unwrap(),
        )
    })
    .collect()
});

fn strip_tags(value: &str) -> String {
    static TAGS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)</?(?:command-message|command-name|local-command-caveat|local-command-stdout|system-reminder|command-args)(?-u:\b)[^>]*>").unwrap()
    });
    let mut value = value.to_owned();
    if value.contains('<') && TAGS.is_match(&value) {
        for (line, block, open) in BLOCKS.iter() {
            for (pattern, replacement) in [(line, "$1"), (block, ""), (open, "")] {
                if let std::borrow::Cow::Owned(updated) = pattern.replace_all(&value, replacement) {
                    value = updated;
                }
            }
        }
        if let std::borrow::Cow::Owned(updated) = TAGS.replace_all(&value, "") {
            value = updated;
        }
    }
    value
}

fn trim_trailing_lines_len(s: &str) -> usize {
    let bytes = s.as_bytes();
    let mut end = bytes.len();
    while end > 0 && bytes[end - 1] == b'\n' {
        end -= 1;
        if end > 0 && bytes[end - 1] == b'\r' {
            end -= 1;
        }
    }
    end
}

fn has_trailing_line_space(s: &str) -> bool {
    let bytes = s.as_bytes();
    let len = bytes.len();
    if len == 0 {
        return false;
    }
    let mut eof = len;
    if bytes[eof - 1] == b'\r' {
        eof -= 1;
    }
    if eof > 0 && matches!(bytes[eof - 1], b' ' | b'\t') {
        return true;
    }
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' && i > 0 {
            let mut prev = i - 1;
            if bytes[prev] == b'\r' {
                if prev == 0 {
                    continue;
                }
                prev -= 1;
            }
            if matches!(bytes[prev], b' ' | b'\t') {
                return true;
            }
        }
    }
    false
}

fn strip_trailing_line_spaces_and_lines(value: &str, clear_blank: bool) -> String {
    let mut output = String::with_capacity(value.len());
    for (index, line) in value.split('\n').enumerate() {
        if index > 0 {
            output.push('\n');
        }
        if let Some(body) = line.strip_suffix('\r') {
            output.push_str(body.trim_end_matches([' ', '\t']));
            output.push('\r');
        } else {
            output.push_str(line.trim_end_matches([' ', '\t']));
        }
    }
    if clear_blank {
        if output.trim().is_empty() {
            output.clear();
        } else {
            output.truncate(output.trim_end_matches(['\r', '\n']).len());
        }
    } else {
        let end = trim_trailing_lines_len(&output);
        output.truncate(end);
    }
    output
}

fn clean_in_place_inner(value: &mut String, clear_blank: bool) {
    if value.is_empty() {
        return;
    }
    if value.as_bytes().contains(&b'<') {
        *value = strip_tags(value);
    }
    if clear_blank && value.trim().is_empty() {
        value.clear();
        return;
    }
    if !has_trailing_line_space(value) {
        let end = if clear_blank {
            value.trim_end_matches(['\r', '\n']).len()
        } else {
            trim_trailing_lines_len(value)
        };
        value.truncate(end);
        return;
    }
    *value = strip_trailing_line_spaces_and_lines(value, clear_blank);
}

fn clean_inner(value: &str, clear_blank: bool) -> String {
    if value.is_empty() {
        return String::new();
    }
    if value.as_bytes().contains(&b'<') {
        let mut stripped = strip_tags(value);
        if clear_blank && stripped.trim().is_empty() {
            stripped.clear();
            return stripped;
        }
        if !has_trailing_line_space(&stripped) {
            let end = if clear_blank {
                stripped.trim_end_matches(['\r', '\n']).len()
            } else {
                trim_trailing_lines_len(&stripped)
            };
            stripped.truncate(end);
            return stripped;
        }
        return strip_trailing_line_spaces_and_lines(&stripped, clear_blank);
    }
    if clear_blank && value.trim().is_empty() {
        return String::new();
    }
    if !has_trailing_line_space(value) {
        let end = if clear_blank {
            value.trim_end_matches(['\r', '\n']).len()
        } else {
            trim_trailing_lines_len(value)
        };
        return value[..end].to_owned();
    }
    strip_trailing_line_spaces_and_lines(value, clear_blank)
}

pub(super) fn clean_in_place(value: &mut String) {
    clean_in_place_inner(value, true);
}

pub(super) fn clean(value: &str) -> String {
    clean_inner(value, true)
}

pub(super) fn clean_in_place_preserving_whitespace(value: &mut String) {
    clean_in_place_inner(value, false);
}

pub(super) fn clean_preserving_whitespace(value: &str) -> String {
    clean_inner(value, false)
}

fn clean_value_in_place_with(value: &mut Value, clean_str: fn(&mut String)) {
    match value {
        Value::String(text) => clean_str(text),
        Value::Array(values) => values
            .iter_mut()
            .for_each(|item| clean_value_in_place_with(item, clean_str)),
        Value::Object(map) => map
            .values_mut()
            .for_each(|item| clean_value_in_place_with(item, clean_str)),
        _ => {}
    }
}

pub(super) fn clean_value_in_place(value: &mut Value) {
    clean_value_in_place_with(value, clean_in_place);
}

pub(super) fn clean_value(mut value: Value) -> Value {
    clean_value_in_place(&mut value);
    value
}

pub(super) fn clean_value_ref(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(clean(text)),
        Value::Array(values) => Value::Array(values.iter().map(clean_value_ref).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), clean_value_ref(v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

pub(super) fn clean_value_preserving_whitespace(mut value: Value) -> Value {
    clean_value_in_place_with(&mut value, clean_in_place_preserving_whitespace);
    value
}

pub(super) fn title(value: &str) -> Option<String> {
    let cleaned = clean(value);
    let line = cleaned.lines().find(|line| !line.trim().is_empty())?;
    let normalized = line.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(String::from_utf16_lossy(
        &normalized.encode_utf16().take(100).collect::<Vec<_>>(),
    ))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum T3TagKind {
    Instructions,
    RuntimeInfo,
    UserRequest,
}

static T3_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<(/?)(t3_code_instructions|runtime_info|user_request)(?-u:\b)[^>]*>").unwrap()
});

static T3_TITLE_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^<(?:t3_code_instructions|runtime_info)(?-u:\b)[^>]*>").unwrap()
});

pub(super) fn strip_t3_wrappers(value: &str) -> String {
    if !value.contains('<') {
        return value.to_owned();
    }
    let tags: Vec<(usize, usize, bool, T3TagKind)> = T3_TAG
        .captures_iter(value)
        .map(|caps| {
            let full = caps.get(0).unwrap();
            let is_close = !caps.get(1).unwrap().as_str().is_empty();
            let kind = match caps.get(2).unwrap().as_str().to_ascii_lowercase().as_str() {
                "t3_code_instructions" => T3TagKind::Instructions,
                "runtime_info" => T3TagKind::RuntimeInfo,
                _ => T3TagKind::UserRequest,
            };
            (full.start(), full.end(), is_close, kind)
        })
        .collect();
    if tags.is_empty() {
        return value.to_owned();
    }

    let mut output = String::with_capacity(value.len());
    let mut cursor = 0;
    let mut changed = false;
    let mut index = 0;

    while index < tags.len() {
        let (start, end, is_close, kind) = tags[index];
        if is_close {
            index += 1;
            continue;
        }
        match kind {
            T3TagKind::Instructions | T3TagKind::RuntimeInfo => {
                // Prefer an inner same-kind open tag so an earlier literal mention like
                // `Explain <runtime_info> syntax` stays intact when followed by a real wrapper.
                let mut close_index = None;
                for (offset, &(_, _, close, k)) in tags[index + 1..].iter().enumerate() {
                    if k != kind {
                        continue;
                    }
                    if close {
                        close_index = Some(index + 1 + offset);
                    }
                    break;
                }
                let Some(close_index) = close_index else {
                    index += 1;
                    continue;
                };
                let close_end = tags[close_index].1;
                let before = &value[cursor..start];
                let line_indent = before.len() - before.trim_end_matches([' ', '\t']).len();
                let prefix_end = start - line_indent;
                let at_line_start = prefix_end == 0 || value.as_bytes()[prefix_end - 1] == b'\n';
                let after = &value[close_end..];
                let trailing_ws = after.len() - after.trim_start_matches([' ', '\t']).len();
                let rest = &after[trailing_ws..];
                let (at_line_end, eol_len) = if rest.starts_with("\r\n") {
                    (true, 2)
                } else if rest.starts_with('\n') {
                    (true, 1)
                } else if rest.is_empty() {
                    (true, 0)
                } else {
                    (false, 0)
                };
                if at_line_start && at_line_end {
                    output.push_str(&before[..before.len() - line_indent]);
                    cursor = close_end + trailing_ws + eol_len;
                    if output.ends_with("\n\n") || output.ends_with("\r\n\r\n") {
                        if value[cursor..].starts_with("\r\n") {
                            cursor += 2;
                        } else if value[cursor..].starts_with('\n') {
                            cursor += 1;
                        }
                    }
                } else {
                    output.push_str(before);
                    cursor = close_end;
                }
                changed = true;
                index = close_index + 1;
            }
            T3TagKind::UserRequest => {
                // Track nesting so literal <user_request> mentions inside a wrapped prompt stay intact.
                let mut depth = 1usize;
                let mut matched = None;
                let mut fallback = None;
                for (offset, &(_, _, close, k)) in tags[index + 1..].iter().enumerate() {
                    if k != T3TagKind::UserRequest {
                        continue;
                    }
                    if close {
                        depth -= 1;
                        if depth == 0 {
                            matched = Some(index + 1 + offset);
                            break;
                        }
                        fallback = Some(index + 1 + offset);
                    } else {
                        depth += 1;
                    }
                }
                let Some(close_index) = matched.or(fallback) else {
                    index += 1;
                    continue;
                };
                let (close_start, close_end, _, _) = tags[close_index];
                output.push_str(&value[cursor..start]);
                output.push_str(value[end..close_start].trim_matches(['\r', '\n']));
                cursor = close_end;
                changed = true;
                index = close_index + 1;
            }
        }
    }

    if !changed {
        return value.to_owned();
    }
    output.push_str(&value[cursor..]);
    output.trim().to_owned()
}

pub(super) fn strip_t3_title(value: &str) -> Option<String> {
    let cleaned = strip_t3_wrappers(value);
    let trimmed = cleaned.trim();
    (!trimmed.is_empty() && !T3_TITLE_PREFIX.is_match(trimmed)).then_some(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_strips_system_tags_and_matches_ascii_word_boundaries() {
        for (input, expected) in [
            (
                "<system-reminder>hidden</system-reminder>\nvisible",
                "visible",
            ),
            (
                "before\n  <local-command-caveat>ignore</local-command-caveat>  \nafter",
                "before\nafter",
            ),
            (
                "<COMMAND-NAME>/help</COMMAND-NAME> <command-args>arg1</command-args>",
                " arg1",
            ),
            ("visible\n<local-command-stdout>unclosed tail", "visible"),
            (
                "<system-reminder中文>hidden</system-reminder>visible",
                "visible",
            ),
            ("<command-args中文>visible</command-args>", "visible"),
            (
                "<system-reminder_extra>visible",
                "<system-reminder_extra>visible",
            ),
            ("<system-reminderx>visible", "<system-reminderx>visible"),
        ] {
            assert_eq!(clean(input), expected, "clean({input:?})");
            let mut in_place = input.to_owned();
            clean_in_place(&mut in_place);
            assert_eq!(in_place, expected, "clean_in_place({input:?})");
        }
    }

    #[test]
    fn clean_trims_trailing_line_spaces_crlf_and_blank_strings() {
        for (input, expected) in [
            ("", ""),
            ("   \t \n\r\n  ", ""),
            ("\u{00A0}", ""),
            ("line1  \t\r\nline2\t \n\r\n", "line1\r\nline2"),
            ("no trailing spaces\r\n\n", "no trailing spaces"),
            ("  keep indent  \n  second  ", "  keep indent\n  second"),
            ("bare cr\r", "bare cr"),
        ] {
            assert_eq!(clean(input), expected, "clean({input:?})");
            let mut in_place = input.to_owned();
            clean_in_place(&mut in_place);
            assert_eq!(in_place, expected, "clean_in_place({input:?})");
        }

        // Codex-compatible variant preserves non-ASCII whitespace and bare trailing CR.
        assert_eq!(clean_preserving_whitespace("\u{00A0}"), "\u{00A0}");
        assert_eq!(clean_preserving_whitespace("bare cr\r"), "bare cr\r");
        assert_eq!(clean_preserving_whitespace("line1  \r\n\r\n"), "line1");
        assert_eq!(clean_preserving_whitespace("   \t\n  "), "");

        let mut in_place = "\u{00A0}".to_owned();
        clean_in_place_preserving_whitespace(&mut in_place);
        assert_eq!(in_place, "\u{00A0}");
    }

    #[test]
    fn clean_value_helpers_recursively_clean_nested_json() {
        let raw = serde_json::json!({
            "text": "hello  \r\n<system-reminder>secret</system-reminder>\n",
            "nested": [
                "<command-message>cmd</command-message>item  \n",
                {"blank": "   \t  ", "count": 42, "ok": true, "none": null}
            ]
        });
        let expected = serde_json::json!({
            "text": "hello",
            "nested": [
                "item",
                {"blank": "", "count": 42, "ok": true, "none": null}
            ]
        });

        assert_eq!(clean_value_ref(&raw), expected);
        assert_eq!(clean_value(raw.clone()), expected);

        let mut in_place = raw;
        clean_value_in_place(&mut in_place);
        assert_eq!(in_place, expected);

        let codex_raw = serde_json::json!({"nbsp": "\u{00A0}", "trimmed": "hi  \n"});
        assert_eq!(
            clean_value_preserving_whitespace(codex_raw),
            serde_json::json!({"nbsp": "\u{00A0}", "trimmed": "hi"})
        );
    }

    #[test]
    fn title_extracts_first_non_empty_line_and_truncates_to_100_utf16_units() {
        assert_eq!(
            title(
                "<system-reminder>skip</system-reminder>\n\n   first   line\twith   spaces \nsecond line"
            ),
            Some("first line with spaces".into())
        );
        assert_eq!(
            title("<system-reminder>only tag</system-reminder>\n  "),
            None
        );

        let long_ascii = "a".repeat(120);
        assert_eq!(title(&long_ascii).as_deref(), Some(&"a".repeat(100)[..]));

        // Each emoji is 2 UTF-16 code units; 51 emojis = 102 UTF-16 units -> truncated to 50 emojis.
        let emojis = "😀".repeat(51);
        assert_eq!(title(&emojis), Some("😀".repeat(50)));

        // Splitting a surrogate pair at unit 100 yields replacement character via from_utf16_lossy.
        let boundary = format!("a{}", "😀".repeat(50));
        let truncated = title(&boundary).unwrap();
        assert_eq!(truncated.encode_utf16().count(), 100);
        assert!(truncated.ends_with('\u{FFFD}'));
    }

    #[test]
    fn strip_t3_wrappers_removes_paired_wrappers_and_unwraps_user_request() {
        let wrapped = "<t3_code_instructions>\n## Mode\nDefault\n</t3_code_instructions>\n\n<user_request>\nInvestigate parser\n</user_request><runtime_info>Running in T3 Code</runtime_info>";
        assert_eq!(strip_t3_wrappers(wrapped), "Investigate parser");

        let upper = "<T3_CODE_INSTRUCTIONS>inst</T3_CODE_INSTRUCTIONS>\n<USER_REQUEST>\nHello\n</USER_REQUEST>\n<RUNTIME_INFO>meta</RUNTIME_INFO>";
        assert_eq!(strip_t3_wrappers(upper), "Hello");

        let middle = "Before\n\n<runtime_info>\nmeta\n</runtime_info>\n\nAfter";
        assert_eq!(strip_t3_wrappers(middle), "Before\n\nAfter");
    }

    #[test]
    fn strip_t3_wrappers_preserves_unclosed_tags_and_plain_prose() {
        let plain = "  keep leading spaces  \n";
        assert_eq!(strip_t3_wrappers(plain), plain);

        let unclosed = "Check <t3_code_instructions> and <runtime_info> and <user_request> parsing";
        assert_eq!(strip_t3_wrappers(unclosed), unclosed);

        let literal_before_wrapper =
            "Explain <runtime_info> syntax\n<runtime_info>meta</runtime_info>";
        assert_eq!(
            strip_t3_wrappers(literal_before_wrapper),
            "Explain <runtime_info> syntax"
        );

        let literal_instructions_before_wrapper =
            "Check <t3_code_instructions> tag\n<t3_code_instructions>inst</t3_code_instructions>";
        assert_eq!(
            strip_t3_wrappers(literal_instructions_before_wrapper),
            "Check <t3_code_instructions> tag"
        );

        let nested = "<t3_code_instructions>inst</t3_code_instructions>\n\n<user_request>\nStrip `<t3_code_instructions>a</t3_code_instructions>` and `<user_request>b</user_request>`\n</user_request><runtime_info>meta</runtime_info>";
        assert_eq!(
            strip_t3_wrappers(nested),
            "Strip `<t3_code_instructions>a</t3_code_instructions>` and `<user_request>b</user_request>`"
        );
    }

    #[test]
    fn strip_t3_title_rejects_truncated_wrapper_prefix_but_keeps_mentions() {
        assert_eq!(
            strip_t3_title("<t3_code_instructions> ## T3 Code interaction mode: Default"),
            None
        );
        assert_eq!(strip_t3_title("<runtime_info>In case you're asked"), None);
        assert_eq!(
            strip_t3_title("Fix <t3_code_instructions> tag stripping").as_deref(),
            Some("Fix <t3_code_instructions> tag stripping")
        );
    }
}
