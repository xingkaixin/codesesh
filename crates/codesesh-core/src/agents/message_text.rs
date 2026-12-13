use regex::Regex;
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

pub(super) fn strip_tags(value: &str) -> String {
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

pub(super) fn strip_tags_in_order(value: &str) -> String {
    static TAGS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        [
            "command-message",
            "command-name",
            "local-command-caveat",
            "local-command-stdout",
            "system-reminder",
            "command-args",
        ]
        .iter()
        .map(|tag| Regex::new(&format!(r"(?i)</?{tag}(?-u:\b)[^>]*>")).unwrap())
        .collect()
    });
    let mut value = value.to_owned();
    if value.contains('<') {
        for (line, block, open) in BLOCKS.iter() {
            for (pattern, replacement) in [(line, "$1"), (block, ""), (open, "")] {
                if let std::borrow::Cow::Owned(updated) = pattern.replace_all(&value, replacement) {
                    value = updated;
                }
            }
        }
        for pattern in TAGS.iter() {
            if let std::borrow::Cow::Owned(updated) = pattern.replace_all(&value, "") {
                value = updated;
            }
        }
    }
    value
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
