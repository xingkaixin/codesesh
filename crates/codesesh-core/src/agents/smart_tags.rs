use crate::model::{Message, MessagePart, Role};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

fn rule(source: &str) -> String {
    format!("(?i){}", source.replace(r"\b", r"(?-u:\b)"))
}
fn pattern(source: &str) -> Regex {
    Regex::new(&rule(source)).unwrap()
}
static USER_RULES: LazyLock<Vec<(usize, Regex)>> = LazyLock::new(|| {
    vec![
        (
            0,
            pattern(
                r"\b(fix|bug|error|crash|exception|fail(?:ed|ure)?)\b|修复|错误|报错|崩溃|异常",
            ),
        ),
        (
            1,
            pattern(r"\b(refactor|rename|simplify|clean up|cleanup)\b|重构|重命名|简化|清理"),
        ),
        (
            2,
            pattern(r"\b(add|create|implement|new|support|build)\b|新增|创建|实现|增加|开发|支持"),
        ),
        (
            4,
            pattern(r"\b(document|documentation|readme|docs?)\b|文档|说明"),
        ),
    ]
});
// Testing, git and build-deploy tags; matched individually to skip already-set tags without PatternSet allocation.
static PAYLOAD_RULES: LazyLock<[(usize, Regex); 3]> = LazyLock::new(|| {
    [
        (
            3,
            pattern(r"\b(pytest|vitest|jest|mocha|pnpm\s+test|npm\s+test|yarn\s+test)\b"),
        ),
        (
            5,
            pattern(r"\bgit\s+(push|commit|merge|branch|checkout|switch|rebase|tag)\b"),
        ),
        (
            6,
            pattern(r"\b((npm|pnpm|yarn|bun)\s+(run\s+)?build|docker|pm2|deploy|vercel|netlify)\b"),
        ),
    ]
});
static READ: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\b(read|grep|glob|websearch|web_search|search|find|rg)\b"));
static EDIT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\b(edit|write|apply_patch|patch|multiedit|notebookedit)\b"));
static PLAN: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\b(enterplanmode|taskcreate|update_plan|plan)\b"));

fn is_doc_path(text: &str) -> bool {
    let Some((_, ext)) = text.rsplit_once('.') else {
        return false;
    };
    ext.eq_ignore_ascii_case("md")
        || ext.eq_ignore_ascii_case("mdx")
        || ext.eq_ignore_ascii_case("txt")
        || ext.eq_ignore_ascii_case("rst")
        || ext.eq_ignore_ascii_case("adoc")
}

fn doc_path(value: &Value) -> bool {
    match value {
        Value::String(text) => is_doc_path(text),
        Value::Array(values) => values.iter().any(doc_path),
        Value::Object(values) => values.values().any(doc_path),
        _ => false,
    }
}

fn matches_tool_name(pattern: &Regex, tool: &str, title: Option<&str>) -> bool {
    pattern.is_match(tool) || title.is_some_and(|t| pattern.is_match(t))
}

fn match_payload_raw(text: &str, tags: &mut [bool; 9]) {
    for &(tag, ref re) in PAYLOAD_RULES.iter() {
        if !tags[tag] && re.is_match(text) {
            tags[tag] = true;
        }
    }
}

fn match_payload_json_str(text: &str, tags: &mut [bool; 9], scratch: &mut Vec<u8>) {
    if tags[3] && tags[5] && tags[6] {
        return;
    }
    // Control chars become `\n`/`\t`/`\u00XX` in JSON, introducing word chars that alter `\b` and `\s`.
    if text.bytes().any(|b| b < 0x20) {
        scratch.clear();
        serde_json::to_writer(&mut *scratch, text).unwrap();
        let escaped = std::str::from_utf8(scratch).expect("JSON string is valid UTF-8");
        match_payload_raw(escaped, tags);
    } else {
        match_payload_raw(text, tags);
    }
}

fn match_payload_value(value: &Value, tags: &mut [bool; 9], scratch: &mut Vec<u8>) {
    if tags[3] && tags[5] && tags[6] {
        return;
    }
    match value {
        Value::String(text) => match_payload_json_str(text, tags, scratch),
        Value::Array(values) => {
            for item in values {
                match_payload_value(item, tags, scratch);
                if tags[3] && tags[5] && tags[6] {
                    return;
                }
            }
        }
        Value::Object(values) => {
            for (key, item) in values {
                match_payload_json_str(key, tags, scratch);
                match_payload_value(item, tags, scratch);
                if tags[3] && tags[5] && tags[6] {
                    return;
                }
            }
        }
        _ => {}
    }
}

pub fn classify(messages: &[Message]) -> Vec<String> {
    let mut tags = [false; 9];
    let mut reads = 0usize;
    let mut edits = 0usize;
    let mut payload_scratch = Vec::new();
    for message in messages {
        if message.role == Role::User && !(tags[0] && tags[1] && tags[2] && tags[4]) {
            for part in &message.parts {
                let text = match part {
                    MessagePart::Text { text, .. }
                    | MessagePart::Reasoning { text, .. }
                    | MessagePart::Plan { text, .. } => text.as_str(),
                    _ => continue,
                };
                for (tag, rule) in USER_RULES.iter() {
                    if !tags[*tag] && rule.is_match(text) {
                        tags[*tag] = true;
                    }
                }
                if tags[0] && tags[1] && tags[2] && tags[4] {
                    break;
                }
            }
        }
        for part in &message.parts {
            if matches!(part, MessagePart::Plan { .. }) {
                tags[8] = true;
            }
            if let MessagePart::Tool {
                tool, title, state, ..
            } = part
            {
                let title = title.as_deref();
                if !tags[8] {
                    tags[8] = matches_tool_name(&PLAN, tool, title);
                }
                if edits <= 1 {
                    if reads < 3 && matches_tool_name(&READ, tool, title) {
                        reads += 1;
                    }
                    if matches_tool_name(&EDIT, tool, title) {
                        edits += 1;
                    }
                }
                if !(tags[3] && tags[5] && tags[6]) {
                    match_payload_raw(tool, &mut tags);
                    if let Some(title) = title {
                        match_payload_raw(title, &mut tags);
                        if !(tags[3] && tags[5] && tags[6])
                            && (tool.eq_ignore_ascii_case("git")
                                || tool.eq_ignore_ascii_case("npm")
                                || tool.eq_ignore_ascii_case("pnpm")
                                || tool.eq_ignore_ascii_case("yarn")
                                || tool.eq_ignore_ascii_case("bun"))
                        {
                            let combined = format!("{tool} {title}");
                            match_payload_raw(&combined, &mut tags);
                        }
                    }
                    for value in [&state.input, &state.output, &state.error, &state.metadata]
                        .into_iter()
                        .flatten()
                    {
                        match_payload_value(value, &mut tags, &mut payload_scratch);
                        if tags[3] && tags[5] && tags[6] {
                            break;
                        }
                    }
                }
                if !tags[4] {
                    tags[4] = state.input.as_ref().is_some_and(doc_path);
                }
            }
        }
    }
    tags[7] = reads >= 3 && edits <= 1;
    [
        "bugfix",
        "refactoring",
        "feature-dev",
        "testing",
        "docs",
        "git-ops",
        "build-deploy",
        "exploration",
        "planning",
    ]
    .into_iter()
    .enumerate()
    .filter(|(i, _)| tags[*i])
    .map(|(_, tag)| tag.into())
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ToolPartStatus, ToolState};

    fn tool_message(command: &str) -> Message {
        Message {
            cost_inputs: Vec::new(),
            cost_breakdown: None,
            id: "m1".into(),
            role: Role::Assistant,
            agent: Some("codex".into()),
            time_created: 1.0,
            time_completed: None,
            mode: Some("tool".into()),
            model: None,
            provider: None,
            tokens: None,
            cost: None,
            cost_source: None,
            parts: vec![MessagePart::Tool {
                tool: "bash".into(),
                call_id: None,
                state: Box::new(ToolState {
                    status: ToolPartStatus::Completed,
                    input: Some(serde_json::json!({ "command": command })),
                    output: None,
                    error: None,
                    metadata: None,
                }),
                time_created: None,
                title: None,
            }],
            subagent_id: None,
            nickname: None,
            automated: None,
        }
    }

    #[test]
    fn multiline_tool_command_preserves_json_escaped_word_boundaries() {
        assert!(!classify(&[tool_message("cd app\nnpm test")]).contains(&"testing".to_string()));
        assert!(classify(&[tool_message("cd app && npm test")]).contains(&"testing".to_string()));
    }
}
