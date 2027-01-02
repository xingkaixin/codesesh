use std::{collections::HashMap, sync::LazyLock};

use regex::Regex;

use crate::model::ToolPartStatus;
use serde_json::{Map, Number, Value};

#[derive(Debug, PartialEq)]
pub struct ExecInnerCall {
    pub name: String,
    pub args: Value,
}

pub fn split_tool_name(name: &str) -> (&str, Option<&str>) {
    if name.starts_with("mcp__")
        && let Some(separator) = name.rfind("__")
        && separator > 0
        && separator + 2 < name.len()
    {
        return (&name[separator + 2..], Some(&name[..separator + 2]));
    }
    (name, None)
}

pub fn output_target(calls: &[ExecInnerCall]) -> Option<usize> {
    calls
        .iter()
        .rposition(|call| !matches!(split_tool_name(&call.name).0, "apply_patch" | "update_plan"))
        .or_else(|| calls.len().checked_sub(1))
}

pub fn patch_text(args: &Value) -> &str {
    args.as_str()
        .or_else(|| args.get("patch").and_then(Value::as_str))
        .unwrap_or("")
}

pub fn running_cell_id(value: &Value) -> Option<String> {
    let first_text = match value {
        Value::String(text) => text.as_str(),
        Value::Array(items) => items
            .iter()
            .find_map(|item| item.as_str().or_else(|| item["text"].as_str()))?,
        _ => return None,
    };
    let rest = first_text.strip_prefix("Script running with cell ID ")?;
    let id = rest.split_whitespace().next()?.trim();
    (!id.is_empty()).then(|| id.to_owned())
}

pub fn output(value: &Value, time: f64) -> (Value, ToolPartStatus) {
    static ENVELOPE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^Script (?:completed|failed)\nWall time [^\n]*\nOutput:\n?").unwrap()
    });
    let items = match value {
        Value::Array(items) => items.clone(),
        _ => vec![value.clone()],
    };
    let first_text = items
        .iter()
        .find_map(|item| item.as_str().or_else(|| item["text"].as_str()))
        .unwrap_or("");
    let status = if first_text.starts_with("Script failed\n") || first_text == "Script failed" {
        ToolPartStatus::Error
    } else if first_text.starts_with("Script running with cell ID ") {
        ToolPartStatus::Running
    } else {
        ToolPartStatus::Completed
    };
    let mut first_text_block = true;
    let blocks = items
        .into_iter()
        .filter_map(|item| {
            if let Some(text) = item.as_str().or_else(|| item["text"].as_str()) {
                let text = if first_text_block {
                    ENVELOPE.replace(text, "").into_owned()
                } else {
                    text.to_owned()
                };
                first_text_block = false;
                return (!text.trim().is_empty())
                    .then(|| serde_json::json!({"type":"text","text":text,"time_created":time}));
            }
            if item["type"] == "input_image" {
                let url = item["image_url"].as_str()?;
                if let Some(mime) = crate::inline_images::parse_inline_image_data_uri(url) {
                    return Some(serde_json::json!({
                        "type": "image",
                        "mime_type": mime.to_ascii_lowercase()
                    }));
                }
                return Some(serde_json::json!({"type":"image","url":url}));
            }
            (!item.is_null()).then_some(item)
        })
        .collect::<Vec<_>>();
    (Value::Array(blocks), status)
}

pub fn decode(input: &Value) -> Vec<ExecInnerCall> {
    static ASSIGN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:const|let|var)\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*=\s*").unwrap()
    });
    static CALL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"tools\.([A-Za-z_$][A-Za-z0-9_$]*)\s*\(").unwrap());
    let Some(input) = input.as_str().filter(|input| input.contains("tools.")) else {
        return Vec::new();
    };
    let code_mask = code_byte_mask(input);
    let mut scope = HashMap::new();
    let mut pos = 0;
    while let Some(capture) = ASSIGN.captures_at(input, pos) {
        let matched = capture.get(0).unwrap();
        pos = matched.end();
        if !code_mask[matched.start()] {
            continue;
        }
        let mut reader = Reader::new(input, pos, &scope);
        if let Some(value) = reader.value(0) {
            pos = reader.pos;
            if let Some(Value::String(value)) = value {
                scope.insert(capture[1].to_owned(), value);
            }
        }
    }
    let mut calls = Vec::new();
    pos = 0;
    while let Some(capture) = CALL.captures_at(input, pos) {
        let matched = capture.get(0).unwrap();
        pos = matched.end();
        if !code_mask[matched.start()] {
            continue;
        }
        let mut reader = Reader::new(input, pos, &scope);
        if let Some(args) = reader.value(0) {
            calls.push(ExecInnerCall {
                name: capture[1].to_owned(),
                args: args.unwrap_or(Value::Null),
            });
            pos = reader.pos;
        }
    }
    calls
}

// Marks bytes outside JS comments and string/template literal text so `store("cmd", `...tools.exec_command(...)...`)`
// helper definitions are not mistaken for executed calls.
fn code_byte_mask(src: &str) -> Vec<bool> {
    let bytes = src.as_bytes();
    let mut mask = vec![false; bytes.len()];
    let mut i = 0;
    // Stack of brace depths for active `${ ... }` template interpolations.
    let mut template_expr_depths: Vec<usize> = Vec::new();
    let mut brace_depth = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
            }
            quote @ (b'\'' | b'"') => {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                        continue;
                    }
                    let done = bytes[i] == quote;
                    i += 1;
                    if done {
                        break;
                    }
                }
            }
            b'`' => {
                i = scan_template_literal(bytes, i + 1, &mut template_expr_depths, brace_depth);
            }
            b'{' => {
                mask[i] = true;
                brace_depth += 1;
                i += 1;
            }
            b'}' => {
                mask[i] = true;
                if template_expr_depths.last().copied() == Some(brace_depth) {
                    template_expr_depths.pop();
                    i = scan_template_literal(bytes, i + 1, &mut template_expr_depths, brace_depth);
                } else {
                    brace_depth = brace_depth.saturating_sub(1);
                    i += 1;
                }
            }
            _ => {
                mask[i] = true;
                i += 1;
            }
        }
    }
    mask
}

fn scan_template_literal(
    bytes: &[u8],
    mut i: usize,
    template_expr_depths: &mut Vec<usize>,
    brace_depth: usize,
) -> usize {
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == b'`' {
            return i + 1;
        }
        if bytes[i] == b'$' && bytes.get(i + 1) == Some(&b'{') {
            template_expr_depths.push(brace_depth);
            return i + 2;
        }
        i += 1;
    }
    i
}

struct Reader<'a> {
    src: &'a str,
    pos: usize,
    scope: &'a HashMap<String, String>,
}

impl<'a> Reader<'a> {
    fn new(src: &'a str, pos: usize, scope: &'a HashMap<String, String>) -> Self {
        Self { src, pos, scope }
    }

    fn peek(&self) -> Option<u8> {
        self.src.as_bytes().get(self.pos).copied()
    }

    // The outer Option marks parse failure; the inner Option represents JS undefined.
    fn value(&mut self, depth: usize) -> Option<Option<Value>> {
        if depth > 256 {
            return None;
        }
        self.trivia();
        match self.peek()? {
            b'{' => self.object(depth + 1).map(Some),
            b'[' => self.array(depth + 1).map(Some),
            quote @ (b'"' | b'\'' | b'`') => Some(Some(Value::String(self.string(quote)))),
            b'-' | b'+' | b'0'..=b'9' => self.number().map(Some),
            b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'$' => {
                let name = self.identifier();
                Some(match name {
                    "true" => Some(Value::Bool(true)),
                    "false" => Some(Value::Bool(false)),
                    "null" => Some(Value::Null),
                    "undefined" => None,
                    _ => self.scope.get(name).cloned().map(Value::String),
                })
            }
            _ => None,
        }
    }

    fn object(&mut self, depth: usize) -> Option<Value> {
        self.pos += 1;
        let mut result = Map::new();
        self.trivia();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Some(Value::Object(result));
        }
        loop {
            self.trivia();
            let key = match self.peek()? {
                quote @ (b'"' | b'\'' | b'`') => self.string(quote),
                b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'$' => self.identifier().to_owned(),
                _ => return None,
            };
            self.trivia();
            let value = if self.peek() == Some(b':') {
                self.pos += 1;
                self.value(depth)?
            } else {
                self.scope.get(&key).cloned().map(Value::String)
            };
            if let Some(value) = value {
                result.insert(key, value);
            } else {
                result.remove(&key);
            }
            self.trivia();
            match self.peek()? {
                b',' => {
                    self.pos += 1;
                    self.trivia();
                    if self.peek() != Some(b'}') {
                        continue;
                    }
                }
                b'}' => {}
                _ => return None,
            }
            self.pos += 1;
            return Some(Value::Object(result));
        }
    }

    fn array(&mut self, depth: usize) -> Option<Value> {
        self.pos += 1;
        let mut result = Vec::new();
        self.trivia();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Some(Value::Array(result));
        }
        loop {
            result.push(self.value(depth)?.unwrap_or(Value::Null));
            self.trivia();
            match self.peek()? {
                b',' => {
                    self.pos += 1;
                    self.trivia();
                    if self.peek() != Some(b']') {
                        continue;
                    }
                }
                b']' => {}
                _ => return None,
            }
            self.pos += 1;
            return Some(Value::Array(result));
        }
    }

    fn string(&mut self, quote: u8) -> String {
        self.pos += 1;
        let mut result = Vec::<u16>::new();
        while let Some(byte) = self.peek() {
            if byte == quote {
                self.pos += 1;
                break;
            }
            if byte == b'\\' {
                self.pos += 1;
                let Some(escaped) = self.peek() else { break };
                let replacement = match escaped {
                    b'n' => Some(10),
                    b't' => Some(9),
                    b'r' => Some(13),
                    b'b' => Some(8),
                    b'f' => Some(12),
                    b'v' => Some(11),
                    b'0' => Some(0),
                    _ => None,
                };
                if let Some(replacement) = replacement {
                    self.pos += 1;
                    result.push(replacement);
                    continue;
                }
                if matches!(escaped, b'u' | b'x') {
                    self.pos += 1;
                    let length = if escaped == b'u' { 4 } else { 2 };
                    if let Some(hex) = self.src.as_bytes().get(self.pos..self.pos + length)
                        && hex.iter().all(u8::is_ascii_hexdigit)
                    {
                        let text = std::str::from_utf8(hex).unwrap();
                        result.push(u16::from_str_radix(text, 16).unwrap());
                        self.pos += length;
                    } else {
                        result.push(escaped as u16);
                    }
                    continue;
                }
            }
            let character = self.src[self.pos..].chars().next().unwrap();
            self.pos += character.len_utf8();
            result.extend(character.encode_utf16(&mut [0; 2]).iter().copied());
        }
        String::from_utf16_lossy(&result)
    }

    fn number(&mut self) -> Option<Value> {
        static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"^[-+]?(?:0[xX][0-9a-fA-F]+|(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:[eE][-+]?[0-9]+)?)",
            )
            .unwrap()
        });
        let token = NUMBER.find(&self.src[self.pos..])?.as_str();
        self.pos += token.len();
        let number = if token.starts_with("0x") || token.starts_with("0X") {
            token[2..].bytes().fold(0.0, |value, digit| {
                value * 16.0 + (digit as char).to_digit(16).unwrap() as f64
            })
        } else {
            token.parse::<f64>().unwrap_or(f64::NAN)
        };
        Some(
            if number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_991.0 {
                Value::Number(Number::from(number as i64))
            } else {
                Number::from_f64(number)
                    .map(Value::Number)
                    .unwrap_or(Value::Null)
            },
        )
    }

    fn identifier(&mut self) -> &'a str {
        let start = self.pos;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'$')
        {
            self.pos += 1;
        }
        &self.src[start..self.pos]
    }

    fn trivia(&mut self) {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\n' | b'\r') => self.pos += 1,
                Some(b'/') if self.src[self.pos..].starts_with("//") => {
                    self.pos = self.src[self.pos + 2..]
                        .find('\n')
                        .map_or(self.src.len(), |offset| self.pos + 3 + offset);
                }
                Some(b'/') if self.src[self.pos..].starts_with("/*") => {
                    self.pos = self.src[self.pos + 2..]
                        .find("*/")
                        .map_or(self.src.len(), |offset| self.pos + 4 + offset);
                }
                _ => return,
            }
        }
    }
}
