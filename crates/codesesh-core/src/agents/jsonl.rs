use chrono::DateTime;
use regex::Regex;
use serde::de::{self, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use std::{
    borrow::Cow,
    fmt,
    io::{self, BufRead, BufReader, Read},
    sync::LazyLock,
};

#[derive(Default)]
pub(crate) struct CachedSources<'a> {
    pub(crate) paths: std::collections::HashSet<&'a std::path::Path>,
    pub(crate) damaged: Option<std::cell::RefCell<std::collections::HashSet<String>>>,
}

impl CachedSources<'_> {
    pub(super) fn reject_invalid(&self, session_id: &str, cached: bool) -> bool {
        if let Some(damaged) = &self.damaged {
            damaged.borrow_mut().insert(session_id.to_owned());
            false
        } else {
            cached
        }
    }
}

pub(super) fn records(
    path: &std::path::Path,
    reject_invalid: impl Fn() -> bool,
) -> anyhow::Result<impl Iterator<Item = anyhow::Result<Value>>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => Some(file),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    Ok(file
        .into_iter()
        .flat_map(|f| BufReader::new(f).split(b'\n'))
        .filter_map(move |line| {
            let bytes = match line {
                Ok(bytes) => bytes,
                Err(error) => return Some(Err(error.into())),
            };
            if bytes.iter().all(u8::is_ascii_whitespace) {
                return None;
            }
            match serde_json::from_str(&String::from_utf8_lossy(&bytes)) {
                Ok(value) => Some(Ok(value)),
                Err(error) if reject_invalid() => Some(Err(error.into())),
                Err(_) => None,
            }
        }))
}

pub(super) struct JsonLines<R> {
    reader: BufReader<R>,
    line: String,
}

impl<R: Read> JsonLines<R> {
    pub(super) fn new(reader: R) -> Self {
        Self {
            reader: BufReader::with_capacity(64 * 1024, reader),
            line: String::new(),
        }
    }

    pub(super) fn next_line(&mut self) -> io::Result<Option<&str>> {
        if self.line.capacity() > 1024 * 1024 {
            self.line = String::new();
        } else {
            self.line.clear();
        }
        if read_line(&mut self.reader, &mut self.line)? == 0 {
            return Ok(None);
        }
        Ok(Some(&self.line))
    }
}

pub(super) const MAX_LINE_BYTES: usize = 32 * 1024 * 1024;

fn read_line_bytes(
    reader: &mut impl BufRead,
    bytes: &mut Vec<u8>,
    max_line_bytes: usize,
) -> io::Result<usize> {
    let start = bytes.len();
    let read = reader
        .by_ref()
        .take(max_line_bytes as u64 + 1)
        .read_until(b'\n', bytes)?;
    if read > max_line_bytes {
        bytes.truncate(start);
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("JSONL line exceeds {max_line_bytes} byte limit"),
        ));
    }
    Ok(read)
}

/// `BufRead::read_line` that replaces invalid UTF-8 instead of failing the whole source.
/// The count is in source bytes, which can differ from the replaced line's length.
pub(super) fn read_line(reader: &mut impl BufRead, line: &mut String) -> io::Result<usize> {
    read_line_limited(reader, line, MAX_LINE_BYTES)
}

fn read_line_limited(
    reader: &mut impl BufRead,
    line: &mut String,
    max_line_bytes: usize,
) -> io::Result<usize> {
    let mut bytes = std::mem::take(line).into_bytes();
    let read = read_line_bytes(reader, &mut bytes, max_line_bytes)?;
    *line = String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned());
    Ok(read)
}

/// `read_line` that also records up to `tail_limit` trailing raw source bytes for complete lines.
pub(super) fn read_line_with_tail(
    reader: &mut impl BufRead,
    line: &mut String,
    tail: &mut Vec<u8>,
    tail_limit: usize,
) -> io::Result<usize> {
    read_line_with_tail_limited(reader, line, tail, tail_limit, MAX_LINE_BYTES)
}

fn read_line_with_tail_limited(
    reader: &mut impl BufRead,
    line: &mut String,
    tail: &mut Vec<u8>,
    tail_limit: usize,
    max_line_bytes: usize,
) -> io::Result<usize> {
    let mut bytes = std::mem::take(line).into_bytes();
    let read = read_line_bytes(reader, &mut bytes, max_line_bytes)?;
    if read > 0 && bytes.ends_with(b"\n") {
        let start = bytes.len().saturating_sub(tail_limit);
        tail.clear();
        tail.extend_from_slice(&bytes[start..]);
    }
    *line = String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned());
    Ok(read)
}

pub(crate) const ACTIVE_WINDOW: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// Parser checkpoints only pay off for transcripts that are still being appended to.
pub(super) fn recently_written(metadata: &std::fs::Metadata) -> bool {
    match metadata.modified().map(|time| time.elapsed()) {
        Ok(Ok(age)) => age < ACTIVE_WINDOW,
        // An unknown or future mtime gives no evidence that the file is idle.
        _ => true,
    }
}

pub(super) fn parse_timestamp_str(value: &str) -> f64 {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return 0.0;
    }
    if !trimmed.contains(' ')
        && let Ok(date) = DateTime::parse_from_rfc3339(trimmed)
    {
        return date.timestamp_millis() as f64;
    }
    let mut owned = trimmed.replacen(' ', "T", 1);
    static SUFFIX: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)(?:Z|[+-]\d{2}:?\d{2})$").unwrap());
    if !SUFFIX.is_match(&owned) {
        owned.push('Z');
    }
    DateTime::parse_from_rfc3339(&owned)
        .or_else(|_| DateTime::parse_from_str(&owned, "%Y-%m-%dT%H:%M:%S%.f%z"))
        .map(|date| date.timestamp_millis() as f64)
        .unwrap_or(0.0)
}

pub(super) fn timestamp(record: &Value) -> f64 {
    if let Some(value) = record["timestamp"].as_f64() {
        return value;
    }
    let Some(value) = record["timestamp"].as_str() else {
        return 0.0;
    };
    parse_timestamp_str(value)
}

#[derive(Default)]
pub(super) struct OptStr<'a>(pub(super) Option<Cow<'a, str>>);

impl<'de: 'a, 'a> serde::Deserialize<'de> for OptStr<'a> {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StrVisitor;
        impl<'de> Visitor<'de> for StrVisitor {
            type Value = OptStr<'de>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("optional string")
            }
            fn visit_borrowed_str<E: de::Error>(self, v: &'de str) -> Result<Self::Value, E> {
                Ok(OptStr(Some(Cow::Borrowed(v))))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(OptStr(Some(Cow::Owned(v.to_owned()))))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(OptStr(Some(Cow::Owned(v))))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(OptStr(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(OptStr(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(OptStr(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(OptStr(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(OptStr(None))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(OptStr(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(OptStr(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(OptStr(None))
            }
        }
        deserializer.deserialize_any(StrVisitor)
    }
}

#[derive(Default)]
pub(super) struct RawTime(pub(super) f64);

impl<'de> serde::Deserialize<'de> for RawTime {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TimeVisitor;
        impl<'de> Visitor<'de> for TimeVisitor {
            type Value = RawTime;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("timestamp number or string")
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                Ok(RawTime(if v.is_finite() { v } else { 0.0 }))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(RawTime(v as f64))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(RawTime(v as f64))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(RawTime(parse_timestamp_str(v)))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(RawTime(0.0))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(RawTime(0.0))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(RawTime(0.0))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(RawTime(0.0))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(RawTime(0.0))
            }
        }
        deserializer.deserialize_any(TimeVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::borrow::Cow;
    use std::io::Cursor;

    #[test]
    fn parse_timestamp_str_handles_rfc3339_space_and_offsets() {
        let expected = chrono::DateTime::parse_from_rfc3339("2026-04-20T10:00:00Z")
            .unwrap()
            .timestamp_millis() as f64;
        assert_eq!(parse_timestamp_str("2026-04-20T10:00:00Z"), expected);
        assert_eq!(parse_timestamp_str(" 2026-04-20 10:00:00 "), expected);
        assert_eq!(parse_timestamp_str("2026-04-20 18:00:00+0800"), expected);
        assert_eq!(parse_timestamp_str("2026-04-20T18:00:00+08:00"), expected);
        assert_eq!(parse_timestamp_str(""), 0.0);
        assert_eq!(parse_timestamp_str("   "), 0.0);
        assert_eq!(parse_timestamp_str("not-a-timestamp"), 0.0);
    }

    #[test]
    fn timestamp_delegates_strings_and_preserves_numbers() {
        let expected = chrono::DateTime::parse_from_rfc3339("2026-04-20T10:00:00Z")
            .unwrap()
            .timestamp_millis() as f64;
        assert_eq!(timestamp(&json!({"timestamp": 1234.5})), 1234.5);
        assert_eq!(
            timestamp(&json!({"timestamp": "2026-04-20 10:00:00"})),
            expected
        );
        assert_eq!(timestamp(&json!({"timestamp": null})), 0.0);
        assert_eq!(timestamp(&json!({})), 0.0);
    }

    #[test]
    fn opt_str_borrows_plain_strings_and_ignores_other_json_types() {
        let plain: OptStr<'_> = serde_json::from_str(r#""hello""#).unwrap();
        assert!(matches!(plain.0, Some(Cow::Borrowed("hello"))));

        let escaped: OptStr<'_> = serde_json::from_str(r#""hello\nworld""#).unwrap();
        assert!(matches!(escaped.0, Some(Cow::Owned(ref s)) if s == "hello\nworld"));

        for input in [
            "true",
            "42",
            "-7",
            "3.5",
            "null",
            "[1,{\"a\":2}]",
            "{\"a\":[1]}",
        ] {
            let parsed: OptStr<'_> = serde_json::from_str(input).unwrap();
            assert!(parsed.0.is_none(), "expected None for {input}");
        }
    }

    #[test]
    fn raw_time_parses_numbers_strings_and_drains_other_json_types() {
        let expected = chrono::DateTime::parse_from_rfc3339("2026-04-20T10:00:00Z")
            .unwrap()
            .timestamp_millis() as f64;
        assert_eq!(serde_json::from_str::<RawTime>("1234.5").unwrap().0, 1234.5);
        assert_eq!(serde_json::from_str::<RawTime>("100").unwrap().0, 100.0);
        assert_eq!(serde_json::from_str::<RawTime>("-5").unwrap().0, -5.0);
        assert_eq!(
            serde_json::from_str::<RawTime>(r#""2026-04-20T10:00:00Z""#)
                .unwrap()
                .0,
            expected
        );
        for input in ["true", "null", "[1,2]", "{\"a\":1}"] {
            assert_eq!(
                serde_json::from_str::<RawTime>(input).unwrap().0,
                0.0,
                "expected 0.0 for {input}"
            );
        }
    }

    #[test]
    fn read_line_and_read_line_with_tail_enforce_byte_limit() {
        let mut reader = BufReader::new(Cursor::new(b"1234\n12345\n"));
        let mut line = String::new();
        assert_eq!(read_line_limited(&mut reader, &mut line, 5).unwrap(), 5);
        assert_eq!(line, "1234\n");

        line.clear();
        let err = read_line_limited(&mut reader, &mut line, 5).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(line.is_empty());

        let mut reader = BufReader::new(Cursor::new(b"1234\n123456"));
        let mut line = String::new();
        let mut tail = Vec::new();
        assert_eq!(
            read_line_with_tail_limited(&mut reader, &mut line, &mut tail, 4, 5).unwrap(),
            5
        );
        assert_eq!(line, "1234\n");
        assert_eq!(tail, b"234\n");

        line.clear();
        let err = read_line_with_tail_limited(&mut reader, &mut line, &mut tail, 4, 5).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(line.is_empty());
    }
}
