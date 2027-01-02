use super::{cjk, parser};
use crate::model::SessionReference;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params, types::ValueRef};
use serde::de::{
    self, Deserialize, DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor,
};
use std::{collections::HashSet, fmt};

const TOOL_TEXT_EDGE_LIMIT_BYTES: u64 = 128 * 1024;
const FTS_NARROW_MIN_MESSAGES: i64 = 64;
const STREAM_CHUNK_MAX_ROWS: usize = 64;
const STREAM_CHUNK_MAX_BYTES: usize = 1024 * 1024;
const PARALLEL_MIN_ROWS: usize = 128;
const PARALLEL_MIN_BYTES: usize = 256 * 1024;
const PARALLEL_MAX_THREADS: usize = 8;
const CANDIDATE_FETCH_CHUNK: usize = 200;

fn append_find_value(value: &serde_json::Value, fields: &mut Vec<String>, depth: u8) {
    use serde_json::Value;
    if depth > 8 {
        return;
    }
    match value {
        Value::String(text) if !text.is_empty() => fields.push(text.clone()),
        Value::Number(_) | Value::Bool(_) => fields.push(value.to_string()),
        Value::Array(values) => values
            .iter()
            .for_each(|value| append_find_value(value, fields, depth + 1)),
        Value::Object(values)
            if values.get("type").and_then(Value::as_str) == Some("text")
                && values.get("text").is_some_and(Value::is_string) =>
        {
            if let Some(text) = values["text"].as_str().filter(|text| !text.is_empty()) {
                fields.push(text.to_owned());
            }
        }
        Value::Object(values) => values
            .values()
            .for_each(|value| append_find_value(value, fields, depth + 1)),
        _ => {}
    }
}

fn find_message_text(parts: Vec<crate::model::MessagePart>) -> String {
    use crate::model::MessagePart;
    let mut fields = Vec::new();
    for part in parts {
        match part {
            MessagePart::Text { text, .. }
            | MessagePart::Reasoning { text, .. }
            | MessagePart::Plan { text, .. } => {
                if !text.is_empty() {
                    fields.push(text);
                }
            }
            MessagePart::Tool {
                tool, title, state, ..
            } => {
                if !tool.is_empty() {
                    fields.push(tool);
                }
                fields.extend(title.filter(|value| !value.is_empty()));
                for value in [&state.input, &state.output, &state.error, &state.metadata]
                    .into_iter()
                    .flatten()
                {
                    append_find_value(value, &mut fields, 0);
                }
            }
            MessagePart::Image { .. } => {}
        }
    }
    fields.join("\n")
}

// Unicode ranges whose codepoints are never produced by `str::to_lowercase()` of another char
// (CJK ideographs/kana/punctuation, Hangul syllables, emoji, and supplementary CJK blocks).
fn is_unmapped_caseless_non_ascii(ch: char) -> bool {
    matches!(
        ch as u32,
        0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x1F000..=0x3FFFF
    )
}

fn parse_hex4(bytes: &[u8], start: usize) -> Option<u16> {
    if start + 4 > bytes.len() {
        return None;
    }
    let mut val = 0u16;
    for &b in &bytes[start..start + 4] {
        let digit = match b {
            b'0'..=b'9' => (b - b'0') as u16,
            b'a'..=b'f' => (b - b'a' + 10) as u16,
            b'A'..=b'F' => (b - b'A' + 10) as u16,
            _ => return None,
        };
        val = (val << 4) | digit;
    }
    Some(val)
}

// Only treat `\uXXXX` as a prefilter escape hazard if the decoded UTF-16 code unit can
// actually appear in `term` (or case-fold into it), avoiding false fallbacks on `\u2014`, `\u003c`, etc.
fn has_prefilter_escape(
    bytes: &[u8],
    escape_re: &regex::bytes::Regex,
    ascii_u16_mask: u128,
    extra_u16s: &[u16],
) -> bool {
    for hit in escape_re.find_iter(bytes) {
        if &bytes[hit.start()..hit.end()] == b"\\u"
            && let Some(code) = parse_hex4(bytes, hit.end())
        {
            let matches_term = if code < 128 {
                ((ascii_u16_mask >> code) & 1) != 0
            } else {
                extra_u16s.contains(&code)
            };
            if !matches_term {
                continue;
            }
        }
        return true;
    }
    false
}

enum PrefilterMatcher {
    ExactBytes(regex::bytes::Regex),
    AsciiCaseInsensitive(regex::bytes::Regex),
    None,
}

struct TermPrefilter {
    matcher: PrefilterMatcher,
    escape_re: Option<regex::bytes::Regex>,
    ascii_u16_mask: u128,
    extra_u16s: Vec<u16>,
}

impl TermPrefilter {
    fn new(term: &str) -> Self {
        let safe = !term.is_empty()
            && term.chars().all(|ch| {
                if ch.is_ascii() {
                    !ch.is_ascii_control() && ch != '"' && ch != '\\'
                } else {
                    is_unmapped_caseless_non_ascii(ch)
                }
            });
        let matcher = if !safe {
            PrefilterMatcher::None
        } else if !term.bytes().any(|b| b.is_ascii_lowercase()) {
            match regex::bytes::RegexBuilder::new(&regex::escape(term))
                .unicode(false)
                .build()
            {
                Ok(re) => PrefilterMatcher::ExactBytes(re),
                Err(_) => PrefilterMatcher::None,
            }
        } else {
            match regex::bytes::RegexBuilder::new(&regex::escape(term))
                .case_insensitive(true)
                .unicode(false)
                .build()
            {
                Ok(re) => PrefilterMatcher::AsciiCaseInsensitive(re),
                Err(_) => PrefilterMatcher::None,
            }
        };
        let mut ascii_u16_mask = 0u128;
        let mut extra_u16s = Vec::new();
        if !matches!(matcher, PrefilterMatcher::None) {
            for ch in term.chars() {
                let mut buf = [0u16; 2];
                for &u in ch.encode_utf16(&mut buf).iter() {
                    if u < 128 {
                        ascii_u16_mask |= 1u128 << u;
                    } else if !extra_u16s.contains(&u) {
                        extra_u16s.push(u);
                    }
                }
                if ch.is_ascii_lowercase() {
                    ascii_u16_mask |= 1u128 << (ch.to_ascii_uppercase() as u16);
                }
            }
            if term.as_bytes().contains(&b'i') && !extra_u16s.contains(&0x0130) {
                extra_u16s.push(0x0130);
            }
            if term.as_bytes().contains(&b'k') && !extra_u16s.contains(&0x212a) {
                extra_u16s.push(0x212a);
            }
        }
        let escape_re = (!matches!(matcher, PrefilterMatcher::None))
            .then(|| {
                let mut pattern = String::from(r"\\u");
                if term.as_bytes().contains(&b'/') {
                    pattern.push_str(r"|\\/");
                }
                // Only U+0130 ('İ' -> "i\u{307}") and U+212A ('K' -> "k") lowercase to ASCII.
                if term.as_bytes().contains(&b'i') {
                    pattern.push_str("|\u{0130}");
                }
                if term.as_bytes().contains(&b'k') {
                    pattern.push_str("|\u{212a}");
                }
                regex::bytes::RegexBuilder::new(&pattern)
                    .unicode(false)
                    .build()
                    .ok()
            })
            .flatten();
        Self {
            matcher,
            escape_re,
            ascii_u16_mask,
            extra_u16s,
        }
    }

    fn is_enabled(&self) -> bool {
        !matches!(self.matcher, PrefilterMatcher::None) && self.escape_re.is_some()
    }

    fn priority(&self) -> u8 {
        match self.matcher {
            PrefilterMatcher::ExactBytes(_) => 0,
            PrefilterMatcher::AsciiCaseInsensitive(_) => 1,
            PrefilterMatcher::None => 2,
        }
    }

    fn definitely_absent(&self, raw: &[u8]) -> bool {
        let Some(escape_re) = &self.escape_re else {
            return false;
        };
        let matched = match &self.matcher {
            PrefilterMatcher::None => return false,
            PrefilterMatcher::ExactBytes(re) | PrefilterMatcher::AsciiCaseInsensitive(re) => {
                re.is_match(raw)
            }
        };
        !matched && !has_prefilter_escape(raw, escape_re, self.ascii_u16_mask, &self.extra_u16s)
    }
}

enum FieldMatcherKind {
    ExactStr,
    AsciiCaseInsensitive {
        re: regex::bytes::Regex,
        check_dotted_i: bool,
        check_kelvin: bool,
    },
    UnicodeLower,
}

struct FieldTermMatcher<'a> {
    term: &'a str,
    kind: FieldMatcherKind,
}

impl<'a> FieldTermMatcher<'a> {
    fn new(term: &'a str) -> Self {
        let caseless_safe = term
            .chars()
            .all(|ch| ch.is_ascii() || is_unmapped_caseless_non_ascii(ch));
        let kind = if !caseless_safe {
            FieldMatcherKind::UnicodeLower
        } else if !term.bytes().any(|b| b.is_ascii_lowercase()) {
            FieldMatcherKind::ExactStr
        } else {
            match regex::bytes::RegexBuilder::new(&regex::escape(term))
                .case_insensitive(true)
                .unicode(false)
                .build()
            {
                Ok(re) => FieldMatcherKind::AsciiCaseInsensitive {
                    re,
                    check_dotted_i: term.as_bytes().contains(&b'i'),
                    check_kelvin: term.as_bytes().contains(&b'k'),
                },
                Err(_) => FieldMatcherKind::UnicodeLower,
            }
        };
        Self { term, kind }
    }

    fn matches(&self, text: &str) -> bool {
        match &self.kind {
            FieldMatcherKind::ExactStr => text.contains(self.term),
            FieldMatcherKind::AsciiCaseInsensitive {
                re,
                check_dotted_i,
                check_kelvin,
            } => {
                if re.is_match(text.as_bytes()) {
                    return true;
                }
                if !text.is_ascii()
                    && ((*check_dotted_i && text.contains('\u{0130}'))
                        || (*check_kelvin && text.contains('\u{212a}')))
                {
                    return text.to_lowercase().contains(self.term);
                }
                false
            }
            FieldMatcherKind::UnicodeLower => text.to_lowercase().contains(self.term),
        }
    }
}

struct StreamMatchState<'a> {
    matchers: &'a [FieldTermMatcher<'a>],
    any: bool,
    matched: u64,
    target_mask: u64,
}

impl<'a> StreamMatchState<'a> {
    fn new(matchers: &'a [FieldTermMatcher<'a>], any: bool) -> Self {
        let target_mask = if matchers.len() >= 64 {
            u64::MAX
        } else {
            (1u64 << matchers.len()) - 1
        };
        Self {
            matchers,
            any,
            matched: 0,
            target_mask,
        }
    }

    #[inline]
    fn is_satisfied(&self) -> bool {
        if self.any {
            self.matched != 0
        } else {
            self.matched == self.target_mask
        }
    }

    fn scan_text(&mut self, text: &str, mask: &mut u64) {
        if text.is_empty() {
            return;
        }
        let needed = if self.any {
            if (*mask | self.matched) != 0 {
                return;
            }
            self.target_mask
        } else {
            self.target_mask & !(*mask | self.matched)
        };
        for (i, matcher) in self.matchers.iter().enumerate() {
            let bit = 1u64 << i;
            if (needed & bit) != 0 && matcher.matches(text) {
                *mask |= bit;
                if self.any {
                    return;
                }
            }
        }
    }

    fn commit(&mut self, local_mask: u64) -> bool {
        self.matched |= local_mask;
        self.is_satisfied()
    }
}

const EARLY_MATCH_MARKER: &str = "\x01EARLY_MATCH";
const FALLBACK_MARKER: &str = "\x01FALLBACK";

fn early_match_err<E: de::Error>() -> E {
    E::custom(EARLY_MATCH_MARKER)
}

fn fallback_err<E: de::Error>() -> E {
    E::custom(FALLBACK_MARKER)
}

enum StreamOutcome {
    Matched(bool),
    Fallback,
}

struct PartSeed<'a, 'b> {
    state: &'b mut StreamMatchState<'a>,
}

impl<'de> DeserializeSeed<'de> for PartSeed<'_, '_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> std::result::Result<(), D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for PartSeed<'_, '_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("message part object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<(), A::Error> {
        let Some(first_key) = map.next_key::<std::borrow::Cow<'de, str>>()? else {
            return Err(fallback_err());
        };
        if first_key != "type" {
            return Err(fallback_err());
        }
        let kind: std::borrow::Cow<'de, str> = map.next_value()?;
        match kind.as_ref() {
            "text" | "reasoning" | "plan" => {
                while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
                    if key == "text" {
                        let text: std::borrow::Cow<'de, str> = map.next_value()?;
                        let mut local = 0u64;
                        self.state.scan_text(&text, &mut local);
                        if self.state.commit(local) {
                            return Err(early_match_err());
                        }
                    } else {
                        let _: IgnoredAny = map.next_value()?;
                    }
                }
                Ok(())
            }
            "image" => {
                while let Some((_, _)) = map.next_entry::<IgnoredAny, IgnoredAny>()? {}
                Ok(())
            }
            "tool" => {
                while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
                    match key.as_ref() {
                        "tool" => {
                            let text: std::borrow::Cow<'de, str> = map.next_value()?;
                            let mut local = 0u64;
                            self.state.scan_text(&text, &mut local);
                            if self.state.commit(local) {
                                return Err(early_match_err());
                            }
                        }
                        "title" => {
                            if let Some(text) =
                                map.next_value::<Option<std::borrow::Cow<'de, str>>>()?
                            {
                                let mut local = 0u64;
                                self.state.scan_text(&text, &mut local);
                                if self.state.commit(local) {
                                    return Err(early_match_err());
                                }
                            }
                        }
                        "state" => {
                            map.next_value_seed(ToolStateSeed { state: self.state })?;
                            if self.state.is_satisfied() {
                                return Err(early_match_err());
                            }
                        }
                        _ => {
                            let _: IgnoredAny = map.next_value()?;
                        }
                    }
                }
                Ok(())
            }
            _ => Err(fallback_err()),
        }
    }
}

struct ToolStateSeed<'a, 'b> {
    state: &'b mut StreamMatchState<'a>,
}

impl<'de> DeserializeSeed<'de> for ToolStateSeed<'_, '_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> std::result::Result<(), D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for ToolStateSeed<'_, '_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("tool state object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<(), A::Error> {
        while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
            if matches!(key.as_ref(), "input" | "output" | "error" | "metadata") {
                let mut local = 0u64;
                map.next_value_seed(FindValueSeed {
                    state: self.state,
                    depth: 0,
                    local_mask: &mut local,
                    allow_early_exit: true,
                })?;
                if self.state.commit(local) {
                    return Err(early_match_err());
                }
            } else {
                let _: IgnoredAny = map.next_value()?;
            }
        }
        Ok(())
    }
}

struct FindValueSeed<'a, 'b, 'c> {
    state: &'b mut StreamMatchState<'a>,
    depth: u8,
    local_mask: &'c mut u64,
    allow_early_exit: bool,
}

impl<'de> DeserializeSeed<'de> for FindValueSeed<'_, '_, '_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> std::result::Result<(), D::Error> {
        if self.depth > 8 {
            let _ = IgnoredAny::deserialize(deserializer)?;
            return Ok(());
        }
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for FindValueSeed<'_, '_, '_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("json value")
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> std::result::Result<(), E> {
        self.state
            .scan_text(if v { "true" } else { "false" }, self.local_mask);
        if self.allow_early_exit && self.state.commit(*self.local_mask) {
            return Err(early_match_err());
        }
        Ok(())
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<(), E> {
        let text = v.to_string();
        self.state.scan_text(&text, self.local_mask);
        if self.allow_early_exit && self.state.commit(*self.local_mask) {
            return Err(early_match_err());
        }
        Ok(())
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<(), E> {
        let text = v.to_string();
        self.state.scan_text(&text, self.local_mask);
        if self.allow_early_exit && self.state.commit(*self.local_mask) {
            return Err(early_match_err());
        }
        Ok(())
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<(), E> {
        if let Some(num) = serde_json::Number::from_f64(v) {
            let text = num.to_string();
            self.state.scan_text(&text, self.local_mask);
            if self.allow_early_exit && self.state.commit(*self.local_mask) {
                return Err(early_match_err());
            }
        }
        Ok(())
    }

    fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<(), E> {
        self.state.scan_text(v, self.local_mask);
        if self.allow_early_exit && self.state.commit(*self.local_mask) {
            return Err(early_match_err());
        }
        Ok(())
    }

    fn visit_unit<E: de::Error>(self) -> std::result::Result<(), E> {
        Ok(())
    }

    fn visit_none<E: de::Error>(self) -> std::result::Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<(), A::Error> {
        while seq
            .next_element_seed(FindValueSeed {
                state: self.state,
                depth: self.depth + 1,
                local_mask: self.local_mask,
                allow_early_exit: self.allow_early_exit,
            })?
            .is_some()
        {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<(), A::Error> {
        // Defer committing matches inside a nested object until we verify it is not a
        // `{"type":"text","text":"..."}` wrapper whose sibling fields must be excluded.
        let mut obj_mask = 0u64;
        let mut first = true;
        let mut text_block_mode = false;
        let mut saw_text_string = false;

        while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
            if first {
                first = false;
                if key == "type" {
                    let value: Option<std::borrow::Cow<'de, str>> =
                        map.next_value_seed(OptionalStringOrScan {
                            state: self.state,
                            depth: self.depth + 1,
                            local_mask: &mut obj_mask,
                        })?;
                    if let Some(s) = value {
                        if s == "text" {
                            text_block_mode = true;
                        } else {
                            self.state.scan_text(&s, &mut obj_mask);
                        }
                    }
                    continue;
                }
            } else if key == "type" {
                let value: Option<std::borrow::Cow<'de, str>> =
                    map.next_value_seed(OptionalStringOrScan {
                        state: self.state,
                        depth: self.depth + 1,
                        local_mask: &mut obj_mask,
                    })?;
                if let Some(s) = value {
                    if s == "text" {
                        return Err(fallback_err());
                    }
                    self.state.scan_text(&s, &mut obj_mask);
                }
                continue;
            }

            if text_block_mode {
                if key == "text" {
                    if saw_text_string {
                        return Err(fallback_err());
                    }
                    let Some(text) = map.next_value_seed(StrictStringOrFail)? else {
                        return Err(fallback_err());
                    };
                    saw_text_string = true;
                    self.state.scan_text(&text, &mut obj_mask);
                } else {
                    let _: IgnoredAny = map.next_value()?;
                }
            } else {
                map.next_value_seed(FindValueSeed {
                    state: self.state,
                    depth: self.depth + 1,
                    local_mask: &mut obj_mask,
                    allow_early_exit: false,
                })?;
            }
        }

        if text_block_mode && !saw_text_string {
            return Err(fallback_err());
        }
        *self.local_mask |= obj_mask;
        if self.allow_early_exit && self.state.commit(*self.local_mask) {
            return Err(early_match_err());
        }
        Ok(())
    }
}

struct OptionalStringOrScan<'a, 'b, 'c> {
    state: &'b mut StreamMatchState<'a>,
    depth: u8,
    local_mask: &'c mut u64,
}

impl<'de> DeserializeSeed<'de> for OptionalStringOrScan<'_, '_, '_> {
    type Value = Option<std::borrow::Cow<'de, str>>;

    fn deserialize<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> std::result::Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for OptionalStringOrScan<'_, '_, '_> {
    type Value = Option<std::borrow::Cow<'de, str>>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("json value")
    }

    fn visit_borrowed_str<E: de::Error>(self, v: &'de str) -> std::result::Result<Self::Value, E> {
        Ok(Some(std::borrow::Cow::Borrowed(v)))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Self::Value, E> {
        Ok(Some(std::borrow::Cow::Owned(v.to_owned())))
    }

    fn visit_string<E: de::Error>(self, v: String) -> std::result::Result<Self::Value, E> {
        Ok(Some(std::borrow::Cow::Owned(v)))
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> std::result::Result<Self::Value, E> {
        self.state
            .scan_text(if v { "true" } else { "false" }, self.local_mask);
        Ok(None)
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Self::Value, E> {
        self.state.scan_text(&v.to_string(), self.local_mask);
        Ok(None)
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Self::Value, E> {
        self.state.scan_text(&v.to_string(), self.local_mask);
        Ok(None)
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Self::Value, E> {
        if let Some(num) = serde_json::Number::from_f64(v) {
            self.state.scan_text(&num.to_string(), self.local_mask);
        }
        Ok(None)
    }

    fn visit_unit<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_none<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_seq<A: SeqAccess<'de>>(
        self,
        mut seq: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        while seq
            .next_element_seed(FindValueSeed {
                state: self.state,
                depth: self.depth + 1,
                local_mask: self.local_mask,
                allow_early_exit: false,
            })?
            .is_some()
        {}
        Ok(None)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> std::result::Result<Self::Value, A::Error> {
        FindValueSeed {
            state: self.state,
            depth: self.depth,
            local_mask: self.local_mask,
            allow_early_exit: false,
        }
        .visit_map(map)?;
        Ok(None)
    }
}

struct StrictStringOrFail;

impl<'de> DeserializeSeed<'de> for StrictStringOrFail {
    type Value = Option<std::borrow::Cow<'de, str>>;

    fn deserialize<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> std::result::Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for StrictStringOrFail {
    type Value = Option<std::borrow::Cow<'de, str>>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("string value")
    }

    fn visit_borrowed_str<E: de::Error>(self, v: &'de str) -> std::result::Result<Self::Value, E> {
        Ok(Some(std::borrow::Cow::Borrowed(v)))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Self::Value, E> {
        Ok(Some(std::borrow::Cow::Owned(v.to_owned())))
    }

    fn visit_string<E: de::Error>(self, v: String) -> std::result::Result<Self::Value, E> {
        Ok(Some(std::borrow::Cow::Owned(v)))
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_unit<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_none<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_seq<A: SeqAccess<'de>>(
        self,
        mut seq: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(None)
    }

    fn visit_map<A: MapAccess<'de>>(
        self,
        mut map: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(None)
    }
}

#[inline]
fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
        i += 1;
    }
    i
}

#[inline]
fn word_has_quote_or_backslash(word: u64) -> bool {
    let q = word ^ 0x2222_2222_2222_2222;
    let b = word ^ 0x5c5c_5c5c_5c5c_5c5c;
    let q_hit = q.wrapping_sub(0x0101_0101_0101_0101) & !q & 0x8080_8080_8080_8080;
    let b_hit = b.wrapping_sub(0x0101_0101_0101_0101) & !b & 0x8080_8080_8080_8080;
    (q_hit | b_hit) != 0
}

#[inline]
fn skip_json_string(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut i = start + 1;
    while i < bytes.len() {
        while i + 8 <= bytes.len() {
            let word = u64::from_ne_bytes(bytes[i..i + 8].try_into().unwrap());
            if word_has_quote_or_backslash(word) {
                break;
            }
            i += 8;
        }
        while i < bytes.len() {
            match bytes[i] {
                b'"' => return Some(i + 1),
                b'\\' => {
                    i += 2;
                    break;
                }
                _ => i += 1,
            }
        }
    }
    None
}

fn skip_json_object(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.get(start) != Some(&b'{') {
        return None;
    }
    let mut i = start + 1;
    let mut depth = 1usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => i = skip_json_string(bytes, i)?,
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                depth -= 1;
                let close = bytes[i];
                i += 1;
                if depth == 0 {
                    return (close == b'}').then_some(i);
                }
            }
            _ => i += 1,
        }
    }
    None
}

// Fast top-level part dispatcher: skips huge `"image"` base64 objects in raw bytes and
// narrows individual `"tool"`/`"text"` parts with `TermPrefilter` before invoking `serde_json`.
fn match_parts_json_fast(
    raw: &[u8],
    prefilters: &[TermPrefilter],
    can_prefilter_any: bool,
    matchers: &[FieldTermMatcher<'_>],
    any: bool,
) -> StreamOutcome {
    let mut i = skip_ws(raw, 0);
    if raw.get(i) != Some(&b'[') {
        return StreamOutcome::Fallback;
    }
    i = skip_ws(raw, i + 1);
    if raw.get(i) == Some(&b']') {
        return if skip_ws(raw, i + 1) == raw.len() {
            StreamOutcome::Matched(false)
        } else {
            StreamOutcome::Fallback
        };
    }

    let mut state = StreamMatchState::new(matchers, any);
    loop {
        let obj_start = i;
        let Some(obj_end) = skip_json_object(raw, obj_start) else {
            return StreamOutcome::Fallback;
        };
        let slice = &raw[obj_start..obj_end];
        if !slice.starts_with(b"{\"type\":\"image\"") {
            let part_skip = if any {
                can_prefilter_any && prefilters.iter().all(|pf| pf.definitely_absent(slice))
            } else {
                // For multi-term AND, only skip a single part if NONE of the still-needed terms can appear in it.
                let needed_mask = state.target_mask & !state.matched;
                can_prefilter_any
                    && prefilters.iter().enumerate().all(|(idx, pf)| {
                        (needed_mask & (1u64 << idx)) == 0 || pf.definitely_absent(slice)
                    })
            };
            if !part_skip {
                let mut deserializer = serde_json::Deserializer::from_slice(slice);
                match (PartSeed { state: &mut state }).deserialize(&mut deserializer) {
                    Ok(()) => {
                        if state.is_satisfied() {
                            return StreamOutcome::Matched(true);
                        }
                    }
                    Err(err) => {
                        if err.to_string().contains(EARLY_MATCH_MARKER) {
                            return StreamOutcome::Matched(true);
                        }
                        return StreamOutcome::Fallback;
                    }
                }
            }
        }
        i = skip_ws(raw, obj_end);
        match raw.get(i) {
            Some(&b',') => i = skip_ws(raw, i + 1),
            Some(&b']') => {
                return if skip_ws(raw, i + 1) == raw.len() {
                    StreamOutcome::Matched(state.is_satisfied())
                } else {
                    StreamOutcome::Fallback
                };
            }
            _ => return StreamOutcome::Fallback,
        }
    }
}

fn unpack_bytes<'a>(
    bytes: &'a [u8],
    is_blob: bool,
    decompressor: &mut zstd::bulk::Decompressor<'static>,
    scratch: &'a mut Vec<u8>,
) -> Result<&'a [u8]> {
    if !is_blob {
        return Ok(bytes);
    }
    scratch.clear();
    if let Ok(Some(size)) = zstd::zstd_safe::get_frame_content_size(bytes)
        && let Ok(size) = usize::try_from(size)
    {
        scratch.reserve(size);
        decompressor.decompress_to_buffer(bytes, scratch)?;
        return Ok(scratch.as_slice());
    }
    *scratch = zstd::stream::decode_all(bytes)?;
    Ok(scratch.as_slice())
}

struct PendingMessage {
    index: usize,
    payload: Vec<u8>,
    is_blob: bool,
    format_version: i64,
}

fn eval_rows_stream(
    mut feed: impl FnMut(&mut dyn FnMut(PendingMessage) -> Result<()>) -> Result<()>,
    evaluate_row: &(impl Fn(&[u8], i64) -> Result<bool> + Sync),
) -> Result<Vec<usize>> {
    // Buffer the first small chunk so short sessions run inline without spawning worker threads.
    let mut initial: Vec<PendingMessage> = Vec::with_capacity(PARALLEL_MIN_ROWS);
    let mut initial_bytes = 0usize;
    let mut switched_to_parallel = false;
    let mut indices = Vec::new();

    let max_threads = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
        .min(PARALLEL_MAX_THREADS);

    if max_threads <= 1 {
        let mut decompressor = zstd::bulk::Decompressor::new()?;
        let mut scratch = Vec::with_capacity(64 * 1024);
        feed(&mut |item| {
            let raw = unpack_bytes(&item.payload, item.is_blob, &mut decompressor, &mut scratch)?;
            if evaluate_row(raw, item.format_version)? {
                indices.push(item.index);
            }
            Ok(())
        })?;
        return Ok(indices);
    }

    // Stream micro-batches into a single persistent scoped worker pool so SQLite row reads
    // overlap with multi-core zstd decompression and scanning instead of respawning threads per batch.
    let mut cur_batch: Vec<PendingMessage> = Vec::with_capacity(STREAM_CHUNK_MAX_ROWS);
    let mut cur_bytes = 0usize;

    let result: Result<Vec<usize>> = std::thread::scope(|scope| {
        let mut senders: Vec<std::sync::mpsc::SyncSender<Vec<PendingMessage>>> = Vec::new();
        let mut handles = Vec::new();
        let mut next_worker = 0usize;

        feed(&mut |item| {
            if !switched_to_parallel {
                initial_bytes += item.payload.len();
                initial.push(item);
                if initial.len() >= PARALLEL_MIN_ROWS || initial_bytes >= PARALLEL_MIN_BYTES {
                    switched_to_parallel = true;
                    for _ in 0..max_threads {
                        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<PendingMessage>>(4);
                        senders.push(tx);
                        handles.push(scope.spawn(move || -> Result<Vec<usize>> {
                            let mut decompressor = zstd::bulk::Decompressor::new()?;
                            let mut scratch = Vec::with_capacity(64 * 1024);
                            let mut local = Vec::new();
                            while let Ok(chunk) = rx.recv() {
                                for item in chunk {
                                    let raw = unpack_bytes(
                                        &item.payload,
                                        item.is_blob,
                                        &mut decompressor,
                                        &mut scratch,
                                    )?;
                                    if evaluate_row(raw, item.format_version)? {
                                        local.push(item.index);
                                    }
                                }
                            }
                            Ok(local)
                        }));
                    }
                    let drained = std::mem::take(&mut initial);
                    for item in drained {
                        cur_bytes += item.payload.len();
                        cur_batch.push(item);
                        if cur_batch.len() >= STREAM_CHUNK_MAX_ROWS
                            || cur_bytes >= STREAM_CHUNK_MAX_BYTES
                        {
                            let full = std::mem::replace(
                                &mut cur_batch,
                                Vec::with_capacity(STREAM_CHUNK_MAX_ROWS),
                            );
                            cur_bytes = 0;
                            let _ = senders[next_worker % senders.len()].send(full);
                            next_worker += 1;
                        }
                    }
                }
            } else {
                cur_bytes += item.payload.len();
                cur_batch.push(item);
                if cur_batch.len() >= STREAM_CHUNK_MAX_ROWS || cur_bytes >= STREAM_CHUNK_MAX_BYTES {
                    let full = std::mem::replace(
                        &mut cur_batch,
                        Vec::with_capacity(STREAM_CHUNK_MAX_ROWS),
                    );
                    cur_bytes = 0;
                    let _ = senders[next_worker % senders.len()].send(full);
                    next_worker += 1;
                }
            }
            Ok(())
        })?;

        if !switched_to_parallel {
            let mut decompressor = zstd::bulk::Decompressor::new()?;
            let mut scratch = Vec::with_capacity(64 * 1024);
            for item in initial {
                let raw =
                    unpack_bytes(&item.payload, item.is_blob, &mut decompressor, &mut scratch)?;
                if evaluate_row(raw, item.format_version)? {
                    indices.push(item.index);
                }
            }
            return Ok(indices);
        }

        if !cur_batch.is_empty() {
            let _ = senders[next_worker % senders.len()].send(std::mem::take(&mut cur_batch));
        }
        drop(senders);
        for handle in handles {
            indices.extend(handle.join().expect("session find worker panicked")?);
        }
        indices.sort_unstable();
        Ok(indices)
    });
    result
}

fn pure_han_fts_candidates(
    connection: &Connection,
    reference: &SessionReference,
    terms: &[String],
    any: bool,
) -> Result<Option<Vec<i64>>> {
    if terms.is_empty()
        || !terms
            .iter()
            .all(|term| !term.is_empty() && term.chars().all(cjk::is_han_char))
    {
        return Ok(None);
    }
    let has_fts_v2 = connection
        .prepare_cached("SELECT 1 FROM cache_meta WHERE key='message_fts_v2'")?
        .exists([])?;
    if !has_fts_v2 {
        return Ok(None);
    }
    let pending = connection
        .prepare_cached(
            "SELECT 1 FROM pending_reindex WHERE source_node_id=? AND agent_name=? AND session_id=?",
        )?
        .exists(params![
            reference.source_node_id,
            reference.agent_name,
            reference.session_id
        ])?;
    if pending {
        return Ok(None);
    }
    let Some(indexed_count) = connection
        .prepare_cached(
            "SELECT indexed_message_count FROM session_documents WHERE source_node_id=? AND agent_name=? AND session_id=?",
        )?
        .query_row(
            params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ],
            |row| row.get::<_, i64>(0),
        )
        .optional()?
    else {
        return Ok(None);
    };
    if indexed_count <= FTS_NARROW_MIN_MESSAGES {
        return Ok(None);
    }
    let Some(session_rowid) = connection
        .prepare_cached(
            "SELECT rowid FROM sessions WHERE source_node_id=? AND agent_name=? AND session_id=?",
        )?
        .query_row(
            params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ],
            |row| row.get::<_, i64>(0),
        )
        .optional()?
    else {
        return Ok(None);
    };
    let (lo, hi, actual_count): (Option<i64>, Option<i64>, i64) = connection
        .prepare_cached(
            "SELECT MIN(rowid), MAX(rowid), COUNT(*) FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=?",
        )?
        .query_row(
            params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
    let (Some(lo), Some(hi)) = (lo, hi) else {
        return Ok(Some(Vec::new()));
    };
    if actual_count != indexed_count {
        return Ok(None);
    }

    let mut fts_stmt = connection.prepare_cached(
        "SELECT l.message_index \
         FROM message_fts \
         CROSS JOIN message_locator l ON l.message_rowid = message_fts.rowid \
         WHERE message_fts MATCH ? AND message_fts.rowid >= ? AND message_fts.rowid <= ? AND l.session_rowid = ?",
    )?;
    let mut fts_set: Option<HashSet<i64>> = None;
    for term in terms {
        let indexed = cjk::index_text(term);
        let query = format!("content_text:\"{}\"", indexed.replace('"', "\"\""));
        let mut hits = HashSet::new();
        let mut rows = fts_stmt.query(params![query.as_str(), lo, hi, session_rowid])?;
        while let Some(row) = rows.next()? {
            hits.insert(row.get::<_, i64>(0)?);
        }
        match &mut fts_set {
            None => fts_set = Some(hits),
            Some(existing) if any => existing.extend(hits),
            Some(existing) => existing.retain(|idx| hits.contains(idx)),
        }
        if !any && fts_set.as_ref().is_some_and(HashSet::is_empty) {
            break;
        }
    }
    let mut candidates = fts_set.unwrap_or_default();

    // `search_text::edges()` truncates tool outputs >128 KiB and legacy rows may diverge from
    // `message_fts`; gate `substr(parts_json, 1, 18)` on compressed length <=128 KiB so SQLite
    // never materializes overflow chains of multi-MB blobs just to check their frame header.
    let mut edge_stmt = connection.prepare_cached(
        "SELECT message_index, typeof(parts_json), length(parts_json), \
                CASE WHEN typeof(parts_json) = 'blob' AND length(parts_json) <= 131072 \
                     THEN substr(parts_json, 1, 18) END, \
                parts_format_version \
         FROM messages \
         WHERE source_node_id=? AND agent_name=? AND session_id=?",
    )?;
    let mut rows = edge_stmt.query(params![
        reference.source_node_id,
        reference.agent_name,
        reference.session_id
    ])?;
    while let Some(row) = rows.next()? {
        let index: i64 = row.get(0)?;
        if candidates.contains(&index) {
            continue;
        }
        let format_version: i64 = row.get(4)?;
        if format_version < 1 {
            candidates.insert(index);
            continue;
        }
        let kind: String = row.get(1)?;
        let stored_len = row.get::<_, i64>(2)?.max(0) as u64;
        let uncompressed_len = if kind == "text" || stored_len > TOOL_TEXT_EDGE_LIMIT_BYTES {
            stored_len
        } else {
            let header = row.get_ref(3)?;
            match header {
                ValueRef::Blob(bytes) => zstd::zstd_safe::get_frame_content_size(bytes)
                    .ok()
                    .flatten()
                    .unwrap_or(u64::MAX),
                _ => u64::MAX,
            }
        };
        if uncompressed_len > TOOL_TEXT_EDGE_LIMIT_BYTES {
            candidates.insert(index);
        }
    }

    let mut list: Vec<i64> = candidates.into_iter().collect();
    list.sort_unstable();
    Ok(Some(list))
}

pub fn find_session_message_matches(
    connection: &Connection,
    reference: &SessionReference,
    query: &str,
) -> Result<Vec<usize>> {
    let tokens = parser::split_tokens(query);
    let any = tokens.iter().any(|token| token.eq_ignore_ascii_case("OR"));
    let terms: Vec<_> = tokens
        .iter()
        .filter(|token| !token.eq_ignore_ascii_case("OR"))
        .map(|token| parser::unwrap_value(token).to_lowercase())
        .filter(|term| !term.is_empty())
        .collect();
    if terms.is_empty() {
        return Ok(Vec::new());
    }
    let prefilters: Vec<_> = terms.iter().map(|term| TermPrefilter::new(term)).collect();
    let mut prefilter_order: Vec<usize> = (0..terms.len()).collect();
    // For AND queries, test exact-byte (e.g. CJK) terms first to reject misses earliest.
    if !any {
        prefilter_order.sort_by_key(|&i| prefilters[i].priority());
    }
    let can_prefilter_any = prefilters.iter().all(TermPrefilter::is_enabled);
    let can_stream_json = terms.len() <= 64 && terms.iter().all(|term| !term.contains('\n'));
    let field_matchers: Vec<_> = if can_stream_json {
        terms
            .iter()
            .map(|term| FieldTermMatcher::new(term))
            .collect()
    } else {
        Vec::new()
    };

    let evaluate_row = |raw: &[u8], format_version: i64| -> Result<bool> {
        let skip = if any {
            can_prefilter_any && prefilters.iter().all(|pf| pf.definitely_absent(raw))
        } else {
            prefilter_order
                .iter()
                .any(|&i| prefilters[i].definitely_absent(raw))
        };
        if skip {
            return Ok(false);
        }
        if can_stream_json && format_version >= 1 {
            match match_parts_json_fast(raw, &prefilters, can_prefilter_any, &field_matchers, any) {
                StreamOutcome::Matched(matched) => return Ok(matched),
                StreamOutcome::Fallback => {}
            }
        }
        let text = std::str::from_utf8(raw)?;
        let content_text =
            find_message_text(crate::storage::body::decode_parts(text, format_version)?);
        let lower = content_text.to_lowercase();
        let mut hits = terms.iter().map(|term| lower.contains(term));
        Ok(if any {
            hits.any(|hit| hit)
        } else {
            hits.all(|hit| hit)
        })
    };

    if let Some(candidates) = pure_han_fts_candidates(connection, reference, &terms, any)? {
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        return eval_rows_stream(
            |emit| {
                for chunk in candidates.chunks(CANDIDATE_FETCH_CHUNK) {
                    let placeholders = vec!["?"; chunk.len()].join(",");
                    let sql = format!(
                        "SELECT message_index, parts_json, parts_format_version FROM messages \
                         WHERE source_node_id=? AND agent_name=? AND session_id=? \
                           AND message_index IN ({placeholders}) \
                         ORDER BY message_index"
                    );
                    let mut stmt = connection.prepare(&sql)?;
                    let mut bind: Vec<rusqlite::types::Value> = Vec::with_capacity(3 + chunk.len());
                    bind.push(rusqlite::types::Value::Text(
                        reference.source_node_id.clone(),
                    ));
                    bind.push(rusqlite::types::Value::Text(reference.agent_name.clone()));
                    bind.push(rusqlite::types::Value::Text(reference.session_id.clone()));
                    bind.extend(chunk.iter().copied().map(rusqlite::types::Value::Integer));
                    let mut rows = stmt.query(rusqlite::params_from_iter(bind))?;
                    while let Some(row) = rows.next()? {
                        let index: i64 = row.get(0)?;
                        if index < 0 {
                            continue;
                        }
                        let (bytes, is_blob) = match row.get_ref(1)? {
                            ValueRef::Text(b) => (b, false),
                            ValueRef::Blob(b) => (b, true),
                            other => {
                                return Err(rusqlite::Error::InvalidColumnType(
                                    1,
                                    "message body".into(),
                                    other.data_type(),
                                )
                                .into());
                            }
                        };
                        let format_version: i64 = row.get(2)?;
                        emit(PendingMessage {
                            index: index as usize,
                            payload: bytes.to_vec(),
                            is_blob,
                            format_version,
                        })?;
                    }
                }
                Ok(())
            },
            &evaluate_row,
        );
    }

    eval_rows_stream(
        |emit| {
            let mut statement = connection.prepare_cached(
                "SELECT message_index, parts_json, parts_format_version FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=? ORDER BY message_index",
            )?;
            let mut rows = statement.query(params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ])?;
            while let Some(row) = rows.next()? {
                let index: i64 = row.get(0)?;
                if index < 0 {
                    continue;
                }
                let (bytes, is_blob) = match row.get_ref(1)? {
                    ValueRef::Text(b) => (b, false),
                    ValueRef::Blob(b) => (b, true),
                    other => {
                        return Err(rusqlite::Error::InvalidColumnType(
                            1,
                            "message body".into(),
                            other.data_type(),
                        )
                        .into());
                    }
                };
                let format_version: i64 = row.get(2)?;
                emit(PendingMessage {
                    index: index as usize,
                    payload: bytes.to_vec(),
                    is_blob,
                    format_version,
                })?;
            }
            Ok(())
        },
        &evaluate_row,
    )
}
