use super::{
    parser::{QueryTerm, parse_terms},
    reader::{HEAD_COLUMNS, MESSAGE_MATCH_SCAN_LIMIT},
    sql,
};
use crate::model::SessionHead;
use anyhow::Result;
use regex::{Regex, RegexBuilder};
use rusqlite::{Connection, params_from_iter, types::Value};
use std::{
    borrow::Cow,
    cmp::Ordering,
    collections::{BinaryHeap, HashMap, HashSet},
    sync::LazyLock,
};

static HAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{Han}").unwrap());

const CANDIDATE_CHUNK_SIZE: usize = 500;
const NON_HAN_HIT_CAP: usize = 2000;
const DENSE_ROWID_LIMIT: usize = 2_000_000;
const DIRECT_PROBE_LIMIT: usize = 500;
const DIRECT_SCAN_MSG_BUDGET: usize = 1_500;
const DIRECT_SCAN_BYTE_BUDGET: usize = 12 * 1024 * 1024;
const DIRECT_SCAN_MAX_FTS_VERIFY: usize = 8;
const NARROW_DIRECT_SESSION_LIMIT: usize = 256;
const NARROW_DIRECT_MSG_BUDGET: usize = 8_000;
const NARROW_DIRECT_BYTE_BUDGET: usize = 32 * 1024 * 1024;
const ROWID_BOUNDS_SESSION_LIMIT: usize = 2_000;

enum ActivityIndex {
    Dense(Vec<f64>),
    Sparse(HashMap<i64, f64>),
}

struct EligibleSessions {
    index: ActivityIndex,
    pairs: Vec<(i64, f64)>,
}

enum MessageRowidBounds {
    Unbounded,
    Empty,
    Range(i64, i64),
}

fn with_session_cheap_stmt<T>(
    connection: &Connection,
    sql: &str,
    dynamic_sql: bool,
    run: impl FnOnce(&mut rusqlite::Statement<'_>) -> rusqlite::Result<T>,
) -> rusqlite::Result<T> {
    if dynamic_sql {
        let mut stmt = connection.prepare(sql)?;
        run(&mut stmt)
    } else {
        let mut stmt = connection.prepare_cached(sql)?;
        run(&mut stmt)
    }
}

impl EligibleSessions {
    fn load(connection: &Connection, parts: &sql::FilterParts) -> Result<Self> {
        let sql = format!(
            "SELECT s.rowid, s.activity_time FROM sessions s WHERE s.publication_id IS NULL {}",
            parts.session_cheap.where_sql()
        );
        let (pairs, max_rowid, non_negative) = with_session_cheap_stmt(
            connection,
            &sql,
            parts.session_cheap.has_dynamic_sql,
            |stmt| {
                let mut rows = stmt.query(params_from_iter(parts.session_cheap.params.iter()))?;
                let mut pairs: Vec<(i64, f64)> = Vec::new();
                let mut max_rowid: i64 = 0;
                let mut non_negative = true;
                while let Some(row) = rows.next()? {
                    let rowid: i64 = row.get(0)?;
                    let time: f64 = row.get(1)?;
                    if rowid < 0 {
                        non_negative = false;
                    } else if rowid > max_rowid {
                        max_rowid = rowid;
                    }
                    pairs.push((rowid, time));
                }
                Ok((pairs, max_rowid, non_negative))
            },
        )?;
        let index = if non_negative && (max_rowid as usize) < DENSE_ROWID_LIMIT {
            let mut activity = vec![f64::NAN; max_rowid as usize + 1];
            for &(rowid, time) in &pairs {
                activity[rowid as usize] = time;
            }
            ActivityIndex::Dense(activity)
        } else {
            ActivityIndex::Sparse(pairs.iter().copied().collect())
        };
        Ok(Self { index, pairs })
    }

    fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    fn len(&self) -> usize {
        self.pairs.len()
    }

    #[inline]
    fn activity_time(&self, rowid: i64) -> Option<f64> {
        match &self.index {
            ActivityIndex::Dense(activity) => {
                let idx = usize::try_from(rowid).ok()?;
                let t = *activity.get(idx)?;
                (!t.is_nan()).then_some(t)
            }
            ActivityIndex::Sparse(map) => map.get(&rowid).copied(),
        }
    }

    fn ordered_by_activity(&self) -> Vec<(i64, f64)> {
        let mut ordered = self.pairs.clone();
        ordered.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
        ordered
    }

    fn message_rowid_bounds(
        &self,
        connection: &Connection,
        parts: &sql::FilterParts,
    ) -> Result<MessageRowidBounds> {
        if parts.session_cheap.clauses.is_empty() || self.len() > ROWID_BOUNDS_SESSION_LIMIT {
            return Ok(MessageRowidBounds::Unbounded);
        }
        let sql = format!(
            "SELECT MIN(m.rowid), MAX(m.rowid) \
             FROM sessions s \
             JOIN messages m \
               ON m.source_node_id = s.source_node_id \
              AND m.agent_name = s.agent_name \
              AND m.session_id = s.session_id \
             WHERE s.publication_id IS NULL {}",
            parts.session_cheap.where_sql()
        );
        let (min_r, max_r): (Option<i64>, Option<i64>) = with_session_cheap_stmt(
            connection,
            &sql,
            parts.session_cheap.has_dynamic_sql,
            |stmt| {
                stmt.query_row(params_from_iter(parts.session_cheap.params.iter()), |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })
            },
        )?;
        Ok(match (min_r, max_r) {
            (Some(lo), Some(hi)) if lo <= hi => MessageRowidBounds::Range(lo, hi),
            _ => MessageRowidBounds::Empty,
        })
    }
}

pub(super) fn contains_han(text: &str) -> bool {
    !text.is_ascii() && HAN.is_match(text)
}

pub(super) fn is_han_char(ch: char) -> bool {
    if ch.is_ascii() {
        return false;
    }
    let mut buf = [0u8; 4];
    HAN.is_match(ch.encode_utf8(&mut buf))
}

pub(crate) fn is_camel_boundary(prev: u8, curr: u8, next: Option<u8>) -> bool {
    (prev.is_ascii_lowercase() && curr.is_ascii_uppercase())
        || (prev.is_ascii_digit() && curr.is_ascii_uppercase())
        || (prev.is_ascii_uppercase()
            && curr.is_ascii_uppercase()
            && next.is_some_and(|b| b.is_ascii_lowercase()))
}

// unicode61 keeps continuous Han text in one token; one token per character makes
// substrings phrase-searchable.
pub(crate) fn index_text(text: &str) -> Cow<'_, str> {
    if text.is_ascii() {
        Cow::Borrowed(text)
    } else {
        HAN.replace_all(text, " $0 ")
    }
}

fn split_code_tokens(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut seen: Option<HashSet<String>> = None;
    let mut out = String::new();
    while i < bytes.len() {
        if !bytes[i].is_ascii_alphanumeric() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
            i += 1;
        }
        let run = &bytes[start..i];
        if run.len() < 2 {
            continue;
        }
        let mut part_start = 0;
        let mut has_split = false;
        for pos in 1..run.len() {
            let next = run.get(pos + 1).copied();
            if is_camel_boundary(run[pos - 1], run[pos], next) {
                has_split = true;
                push_code_token(&run[part_start..pos], &mut seen, &mut out);
                part_start = pos;
            }
        }
        if has_split {
            push_code_token(&run[part_start..], &mut seen, &mut out);
        }
    }
    out
}

fn push_code_token(slice: &[u8], seen: &mut Option<HashSet<String>>, out: &mut String) {
    let token = std::str::from_utf8(slice)
        .expect("ASCII alphanumeric slice is valid UTF-8")
        .to_ascii_lowercase();
    let set = seen.get_or_insert_with(HashSet::new);
    if set.insert(token.clone()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&token);
    }
}

pub(crate) fn index_parts(text: &str) -> (Cow<'_, str>, String) {
    (index_text(text), split_code_tokens(text))
}

fn fts_expr(term: &QueryTerm, primary_col: &str) -> String {
    let has_han = contains_han(&term.text);
    let indexed = index_text(&term.text);
    let escaped = indexed.replace('"', "\"\"");
    let prefix = !term.quoted
        && term
            .text
            .chars()
            .last()
            .is_some_and(|ch| ch.is_alphanumeric() && !is_han_char(ch));
    let phrase = if prefix {
        format!("\"{escaped}\"*")
    } else {
        format!("\"{escaped}\"")
    };
    let single_alnum_token =
        !term.quoted && !has_han && term.text.chars().all(char::is_alphanumeric);
    if single_alnum_token {
        phrase
    } else {
        format!("{primary_col}:{phrase}")
    }
}

type MessageHit = (i64, i64);

pub(super) struct MatchedSession {
    pub session: SessionHead,
    pub title_match: bool,
    pub message_hits: Vec<MessageHit>,
}

struct MatchedRow {
    title_match: bool,
    rowid: i64,
    message_hits: Vec<MessageHit>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DirectMatch {
    Match,
    NoMatch,
    Uncertain,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenBoundary {
    Separator,
    Word,
    Uncertain,
}

enum DirectTerm {
    AsciiPrefix(regex::bytes::Regex),
    AsciiExact(regex::bytes::Regex),
    PureHan(String),
}

impl DirectTerm {
    fn from_query_term(term: &QueryTerm) -> Option<Self> {
        if term.text.is_empty() {
            return None;
        }
        if term.text.bytes().all(|b| b.is_ascii_alphanumeric()) {
            let re = regex::bytes::RegexBuilder::new(&regex::escape(&term.text))
                .case_insensitive(true)
                .unicode(false)
                .build()
                .ok()?;
            Some(if term.quoted {
                Self::AsciiExact(re)
            } else {
                Self::AsciiPrefix(re)
            })
        } else if term.text.chars().all(is_han_char) {
            Some(Self::PureHan(term.text.clone()))
        } else {
            None
        }
    }

    fn is_ascii(&self) -> bool {
        matches!(self, Self::AsciiPrefix(_) | Self::AsciiExact(_))
    }

    fn is_prefix(&self) -> bool {
        matches!(self, Self::AsciiPrefix(_))
    }

    // Probe without `*` for AsciiPrefix so FTS5 never runs slow prefix expansion just to test
    // whether a term is high-frequency; exact hits are a lower bound on prefix hits.
    fn probe_fts_query(&self, term: &QueryTerm) -> String {
        match self {
            Self::AsciiPrefix(_) => format!("\"{}\"", term.text.replace('"', "\"\"")),
            Self::AsciiExact(_) | Self::PureHan(_) => fts_expr(term, "content_text"),
        }
    }

    fn matches(&self, text: &str) -> DirectMatch {
        match self {
            Self::PureHan(needle) => {
                if text.contains(needle.as_str()) {
                    DirectMatch::Match
                } else {
                    DirectMatch::NoMatch
                }
            }
            Self::AsciiPrefix(re) => matches_ascii_token(text, re, false),
            Self::AsciiExact(re) => matches_ascii_token(text, re, true),
        }
    }
}

fn token_boundary_before(text: &str, pos: usize) -> TokenBoundary {
    if pos == 0 {
        return TokenBoundary::Separator;
    }
    let prev_byte = text.as_bytes()[pos - 1];
    if prev_byte.is_ascii() {
        if prev_byte.is_ascii_alphanumeric() {
            TokenBoundary::Word
        } else {
            TokenBoundary::Separator
        }
    } else if text[..pos].chars().next_back().is_some_and(is_han_char) {
        // `index_text` pads every Han character with spaces.
        TokenBoundary::Separator
    } else {
        TokenBoundary::Uncertain
    }
}

fn token_boundary_after(text: &str, end: usize) -> TokenBoundary {
    let bytes = text.as_bytes();
    if end >= bytes.len() {
        return TokenBoundary::Separator;
    }
    let next_byte = bytes[end];
    if next_byte.is_ascii() {
        if next_byte.is_ascii_alphanumeric() {
            TokenBoundary::Word
        } else {
            TokenBoundary::Separator
        }
    } else if text[end..].chars().next().is_some_and(is_han_char) {
        TokenBoundary::Separator
    } else {
        TokenBoundary::Uncertain
    }
}

fn matches_ascii_token(text: &str, re: &regex::bytes::Regex, exact: bool) -> DirectMatch {
    let bytes = text.as_bytes();
    let mut offset = 0;
    let mut uncertain = false;
    while let Some(hit) = re.find_at(bytes, offset) {
        let i = hit.start();
        let end = hit.end();
        match token_boundary_before(text, i) {
            TokenBoundary::Separator => {
                if !exact {
                    return DirectMatch::Match;
                }
                match token_boundary_after(text, end) {
                    TokenBoundary::Separator => return DirectMatch::Match,
                    TokenBoundary::Word => {}
                    TokenBoundary::Uncertain => uncertain = true,
                }
            }
            TokenBoundary::Word => {
                if !exact
                    && is_camel_boundary(bytes[i - 1], bytes[i], bytes.get(i + 1).copied())
                    && (i + 1..end).all(|k| {
                        !is_camel_boundary(bytes[k - 1], bytes[k], bytes.get(k + 1).copied())
                    })
                {
                    return DirectMatch::Match;
                }
            }
            TokenBoundary::Uncertain => {
                uncertain = true;
            }
        }
        offset = i + 1;
    }
    if uncertain {
        DirectMatch::Uncertain
    } else {
        DirectMatch::NoMatch
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Unicode61Fold {
    None,
    Ascii(u8),
    Stripped,
    Unknown,
}

// Exact SQLite FTS5 `unicode61(remove_diacritics=1)` ASCII folding for Latin-1 and
// Latin-Extended-A; remaining foldable Unicode blocks return `Unknown` for single-session FTS verification.
fn fold_unicode61_ascii(ch: char) -> Unicode61Fold {
    match ch as u32 {
        0x00C0..=0x00C5 | 0x00E0..=0x00E5 | 0x0100..=0x0105 => Unicode61Fold::Ascii(b'a'),
        0x00C7 | 0x00E7 | 0x0106..=0x010D => Unicode61Fold::Ascii(b'c'),
        0x010E..=0x010F => Unicode61Fold::Ascii(b'd'),
        0x00C8..=0x00CB | 0x00E8..=0x00EB | 0x0112..=0x011B => Unicode61Fold::Ascii(b'e'),
        0x011C..=0x0123 => Unicode61Fold::Ascii(b'g'),
        0x0124..=0x0125 => Unicode61Fold::Ascii(b'h'),
        0x00CC..=0x00CF | 0x00EC..=0x00EF | 0x0128..=0x0130 => Unicode61Fold::Ascii(b'i'),
        0x0134..=0x0135 => Unicode61Fold::Ascii(b'j'),
        0x0136..=0x0137 => Unicode61Fold::Ascii(b'k'),
        0x0139..=0x013E => Unicode61Fold::Ascii(b'l'),
        0x00D1 | 0x00F1 | 0x0143..=0x0148 => Unicode61Fold::Ascii(b'n'),
        0x00D2..=0x00D6 | 0x00F2..=0x00F6 | 0x014C..=0x0151 => Unicode61Fold::Ascii(b'o'),
        0x0154..=0x0159 => Unicode61Fold::Ascii(b'r'),
        0x015A..=0x0161 | 0x017F => Unicode61Fold::Ascii(b's'),
        0x0162..=0x0165 => Unicode61Fold::Ascii(b't'),
        0x00D9..=0x00DC | 0x00F9..=0x00FC | 0x0168..=0x0173 => Unicode61Fold::Ascii(b'u'),
        0x0174..=0x0175 => Unicode61Fold::Ascii(b'w'),
        0x00DD | 0x00FD | 0x00FF | 0x0176..=0x0178 => Unicode61Fold::Ascii(b'y'),
        0x0179..=0x017E => Unicode61Fold::Ascii(b'z'),
        0x0300..=0x036F => Unicode61Fold::Stripped,
        0x0180..=0x02FF | 0x1E00..=0x1EFF | 0x2100..=0x21FF => Unicode61Fold::Unknown,
        _ => Unicode61Fold::None,
    }
}

fn ascii_query_char_mask(terms: &[QueryTerm], direct_terms: &[DirectTerm]) -> u128 {
    let mut mask = 0u128;
    for (term, dt) in terms.iter().zip(direct_terms) {
        if dt.is_ascii() {
            for b in term.text.bytes() {
                let lower = b.to_ascii_lowercase();
                if lower < 128 {
                    mask |= 1u128 << lower;
                }
            }
        }
    }
    mask
}

fn is_token_separator(ch: char) -> bool {
    if ch.is_ascii() {
        !ch.is_ascii_alphanumeric()
    } else {
        ch.is_whitespace() || is_han_char(ch)
    }
}

fn message_may_match_via_diacritics(
    text: &str,
    direct_terms: &[DirectTerm],
    query_mask: u128,
    folded_buf: &mut String,
) -> bool {
    if text.is_ascii() || query_mask == 0 {
        return false;
    }
    let mut skip_until = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        if byte_idx < skip_until || ch.is_ascii() {
            continue;
        }
        match fold_unicode61_ascii(ch) {
            Unicode61Fold::None => continue,
            Unicode61Fold::Unknown => return true,
            Unicode61Fold::Ascii(b) if ((query_mask >> b) & 1) == 0 => continue,
            Unicode61Fold::Ascii(_) | Unicode61Fold::Stripped => {}
        }
        let mut tok_start = byte_idx;
        for (idx, prev) in text[..byte_idx].char_indices().rev() {
            if is_token_separator(prev) {
                break;
            }
            tok_start = idx;
        }
        let mut tok_end = byte_idx + ch.len_utf8();
        for (offset, next) in text[tok_end..].char_indices() {
            if is_token_separator(next) {
                break;
            }
            tok_end = byte_idx + ch.len_utf8() + offset + next.len_utf8();
        }
        skip_until = tok_end;
        folded_buf.clear();
        for c in text[tok_start..tok_end].chars() {
            if c.is_ascii() {
                folded_buf.push(c);
            } else {
                match fold_unicode61_ascii(c) {
                    Unicode61Fold::Ascii(b) => folded_buf.push(b as char),
                    Unicode61Fold::Stripped => {}
                    Unicode61Fold::Unknown => return true,
                    Unicode61Fold::None => folded_buf.push(c),
                }
            }
        }
        if direct_terms
            .iter()
            .any(|dt| dt.is_ascii() && dt.matches(folded_buf) != DirectMatch::NoMatch)
        {
            return true;
        }
    }
    false
}

fn verify_session_fts_terms(
    connection: &Connection,
    terms: &[QueryTerm],
    session_rowid: i64,
    source_node_id: &str,
    agent_name: &str,
    session_id: &str,
    cap: usize,
) -> Result<Vec<(i64, i64)>> {
    let (lo, hi): (Option<i64>, Option<i64>) = connection
        .prepare_cached(
            "SELECT MIN(rowid), MAX(rowid) FROM messages \
             WHERE source_node_id=? AND agent_name=? AND session_id=?",
        )?
        .query_row(
            rusqlite::params![source_node_id, agent_name, session_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
    let (Some(lo), Some(hi)) = (lo, hi) else {
        return Ok(Vec::new());
    };
    let mut stmt = connection.prepare_cached(
        "SELECT l.message_index, l.message_rowid \
         FROM message_fts \
         CROSS JOIN message_locator l ON l.message_rowid = message_fts.rowid \
         WHERE message_fts MATCH ? AND message_fts.rowid >= ? AND message_fts.rowid <= ? AND l.session_rowid = ?",
    )?;
    let mut hits = Vec::new();
    for term in terms {
        let query = fts_expr(term, "content_text");
        let mut rows = stmt.query(rusqlite::params![query.as_str(), lo, hi, session_rowid])?;
        while let Some(row) = rows.next()? {
            hits.push((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?));
        }
    }
    hits.sort_unstable();
    hits.dedup();
    if hits.len() > cap {
        hits.truncate(cap);
    }
    Ok(hits)
}

fn fts_term_is_common(connection: &Connection, probe_query: &str) -> Result<bool> {
    let mut stmt = connection
        .prepare_cached("SELECT rowid FROM message_fts WHERE message_fts MATCH ? LIMIT ?")?;
    let mut rows = stmt.query(rusqlite::params![probe_query, DIRECT_PROBE_LIMIT as i64])?;
    let mut count = 0usize;
    while rows.next()?.is_some() {
        count += 1;
    }
    Ok(count >= DIRECT_PROBE_LIMIT)
}

#[derive(Clone, Copy)]
struct MinActivityEntry {
    activity_time: f64,
    session_rowid: i64,
}

impl PartialEq for MinActivityEntry {
    fn eq(&self, other: &Self) -> bool {
        self.activity_time.total_cmp(&other.activity_time) == Ordering::Equal
            && self.session_rowid == other.session_rowid
    }
}

impl Eq for MinActivityEntry {}

// Reversed ordering so BinaryHeap keeps the lowest-ranked winner at peek().
impl Ord for MinActivityEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .activity_time
            .total_cmp(&self.activity_time)
            .then_with(|| other.session_rowid.cmp(&self.session_rowid))
    }
}

impl PartialOrd for MinActivityEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn push_bounded_hit(heap: &mut BinaryHeap<(i64, i64)>, pair: (i64, i64), cap: usize) {
    if heap.len() < cap {
        heap.push(pair);
    } else if let Some(&max_pair) = heap.peek()
        && pair < max_pair
    {
        heap.pop();
        heap.push(pair);
    }
}

struct TermData {
    title_hits: HashSet<i64>,
    // session_rowid -> Vec<(message_index, message_rowid)>
    message_hits: HashMap<i64, Vec<(i64, i64)>>,
    han_pattern: Option<Regex>,
}

impl TermData {
    fn is_empty(&self) -> bool {
        self.title_hits.is_empty() && self.message_hits.is_empty()
    }

    fn candidate_count(&self) -> usize {
        self.title_hits.len() + self.message_hits.len()
    }

    fn has_session(&self, session_rowid: i64) -> bool {
        self.title_hits.contains(&session_rowid) || self.message_hits.contains_key(&session_rowid)
    }

    fn matches_session(
        &self,
        connection: &Connection,
        session_rowid: i64,
        cached_title: &mut Option<String>,
    ) -> Result<bool> {
        let Some(pattern) = &self.han_pattern else {
            return Ok(self.has_session(session_rowid));
        };
        if self.title_hits.contains(&session_rowid) {
            let title = match cached_title {
                Some(title) => title.as_str(),
                None => {
                    let loaded: String = connection
                        .prepare_cached("SELECT title FROM sessions WHERE rowid=?")?
                        .query_row([session_rowid], |row| row.get(0))?;
                    cached_title.insert(loaded).as_str()
                }
            };
            if pattern.is_match(title) {
                return Ok(true);
            }
        }
        if let Some(hits) = self.message_hits.get(&session_rowid) {
            let mut content =
                connection.prepare_cached("SELECT content_text FROM messages WHERE rowid=?")?;
            for &(_, msg_rowid) in hits {
                if content.query_row([msg_rowid], |row| {
                    Ok(pattern.is_match(&crate::storage::body::unpack(row.get_ref(0)?)?))
                })? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

struct RankedCandidate {
    rowid: i64,
    activity_time: f64,
    title_match: bool,
    title: Option<String>,
}

fn title_match_rowids(
    connection: &Connection,
    title_hits: &[HashSet<i64>],
    han_patterns: &[Option<Regex>],
    groups: &[Vec<usize>],
) -> Result<HashSet<i64>> {
    let mut candidates = HashSet::new();
    for group in groups {
        if group.iter().any(|&idx| title_hits[idx].is_empty()) {
            continue;
        }
        let pivot = *group
            .iter()
            .min_by_key(|&&idx| title_hits[idx].len())
            .unwrap();
        for &rowid in &title_hits[pivot] {
            if group
                .iter()
                .all(|&idx| idx == pivot || title_hits[idx].contains(&rowid))
            {
                candidates.insert(rowid);
            }
        }
    }
    let any_han = han_patterns.iter().any(Option::is_some);
    if !any_han || candidates.is_empty() {
        return Ok(candidates);
    }
    let titles = fetch_titles(connection, &candidates)?;
    Ok(candidates
        .into_iter()
        .filter(|&rowid| {
            let Some(title) = titles.get(&rowid) else {
                return false;
            };
            groups.iter().any(|group| {
                group.iter().all(|&idx| {
                    title_hits[idx].contains(&rowid)
                        && han_patterns[idx]
                            .as_ref()
                            .is_none_or(|pattern| pattern.is_match(title))
                })
            })
        })
        .collect())
}

fn build_matched_sessions(
    connection: &Connection,
    items: Vec<MatchedRow>,
) -> Result<Vec<MatchedSession>> {
    let mut head_stmt = connection.prepare_cached(&format!(
        "SELECT {HEAD_COLUMNS} FROM sessions s WHERE s.rowid=?"
    ))?;
    let mut results = Vec::with_capacity(items.len());
    for item in items {
        let session = head_stmt.query_row([item.rowid], super::reader::head)?;
        results.push(MatchedSession {
            session,
            title_match: item.title_match,
            message_hits: item.message_hits,
        });
    }
    Ok(results)
}

#[allow(clippy::too_many_arguments)]
fn try_direct_scan(
    connection: &Connection,
    unique_terms: &[QueryTerm],
    groups: &[Vec<usize>],
    verified_title_matches: &HashSet<i64>,
    eligible: &EligibleSessions,
    extra_cache: &mut ExtraFilterCache<'_>,
    limit: usize,
) -> Result<Option<Vec<MatchedSession>>> {
    // Only scan sessions directly when every OR branch is a single term: the first matching
    // message in a session is guaranteed to be a full match, so we break out immediately
    // without reading the rest of the session.
    if !groups.iter().all(|group| group.len() == 1) {
        return Ok(None);
    }
    let Some(direct_terms) = unique_terms
        .iter()
        .map(DirectTerm::from_query_term)
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(None);
    };

    // Non-prefix FTS queries (exact/CJK) use FTS5 doclist seeking directly and don't pay the
    // prefix-expansion cost, so only run direct scan when a prefix term is involved.
    if !direct_terms.iter().any(DirectTerm::is_prefix) {
        return Ok(None);
    }

    let mut has_common = false;
    for (term, dt) in unique_terms.iter().zip(&direct_terms) {
        if fts_term_is_common(connection, &dt.probe_fts_query(term))? {
            has_common = true;
            break;
        }
    }
    if !has_common {
        return Ok(None);
    }

    let mut ranked_titles: Vec<(f64, i64)> = verified_title_matches
        .iter()
        .filter_map(|&rowid| eligible.activity_time(rowid).map(|t| (t, rowid)))
        .collect();
    ranked_titles.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let remaining = limit - ranked_titles.len();

    let ordered = eligible.ordered_by_activity();
    let mut session_key_stmt = connection.prepare_cached(
        "SELECT source_node_id, agent_name, session_id FROM sessions WHERE rowid=?",
    )?;
    let mut messages_stmt = connection.prepare_cached(
        "SELECT rowid, message_index, content_text \
         FROM messages \
         WHERE source_node_id=? AND agent_name=? AND session_id=? \
         ORDER BY message_index",
    )?;

    let ascii_mask = ascii_query_char_mask(unique_terms, &direct_terms);
    let mut folded_buf = String::new();
    let mut scanned_messages = 0usize;
    let mut scanned_bytes = 0usize;
    let mut fts_verifications = 0usize;
    let mut body_matches: Vec<(i64, Vec<(i64, i64)>)> = Vec::with_capacity(remaining);

    for (session_rowid, _) in ordered {
        if verified_title_matches.contains(&session_rowid) {
            continue;
        }
        if !extra_cache.accepts(connection, session_rowid)? {
            continue;
        }

        let (source_node_id, agent_name, session_id): (String, String, String) =
            session_key_stmt.query_row([session_rowid], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?;
        let mut rows =
            messages_stmt.query(rusqlite::params![&source_node_id, &agent_name, &session_id])?;
        let mut session_matched = false;
        let mut session_uncertain = false;

        while let Some(row) = rows.next()? {
            let msg_rowid: i64 = row.get(0)?;
            let msg_index: i64 = row.get(1)?;
            let text = crate::storage::body::unpack(row.get_ref(2)?)?;
            scanned_messages += 1;
            scanned_bytes += text.len();

            let mut msg_matched = false;
            let mut msg_uncertain = false;
            for dt in &direct_terms {
                match dt.matches(&text) {
                    DirectMatch::Match => {
                        msg_matched = true;
                        break;
                    }
                    DirectMatch::Uncertain => msg_uncertain = true,
                    DirectMatch::NoMatch => {}
                }
            }
            if msg_matched {
                if !session_uncertain {
                    body_matches.push((session_rowid, vec![(msg_index, msg_rowid)]));
                    session_matched = true;
                }
                break;
            }
            if msg_uncertain {
                session_uncertain = true;
                break;
            }
            if !session_uncertain
                && message_may_match_via_diacritics(
                    &text,
                    &direct_terms,
                    ascii_mask,
                    &mut folded_buf,
                )
            {
                session_uncertain = true;
                break;
            }
            if scanned_messages >= DIRECT_SCAN_MSG_BUDGET
                || scanned_bytes >= DIRECT_SCAN_BYTE_BUDGET
            {
                return Ok(None);
            }
        }
        drop(rows);

        if !session_matched && session_uncertain {
            fts_verifications += 1;
            if fts_verifications > DIRECT_SCAN_MAX_FTS_VERIFY {
                return Ok(None);
            }
            let hits = verify_session_fts_terms(
                connection,
                unique_terms,
                session_rowid,
                &source_node_id,
                &agent_name,
                &session_id,
                MESSAGE_MATCH_SCAN_LIMIT,
            )?;
            if !hits.is_empty() {
                body_matches.push((session_rowid, hits));
            }
        }
        if body_matches.len() >= remaining {
            break;
        }
        if scanned_messages >= DIRECT_SCAN_MSG_BUDGET || scanned_bytes >= DIRECT_SCAN_BYTE_BUDGET {
            return Ok(None);
        }
    }

    let mut items = Vec::with_capacity(ranked_titles.len() + body_matches.len());
    for (_, rowid) in ranked_titles {
        items.push(MatchedRow {
            title_match: true,
            rowid,
            message_hits: Vec::new(),
        });
    }
    for (rowid, message_hits) in body_matches {
        items.push(MatchedRow {
            title_match: false,
            rowid,
            message_hits,
        });
    }
    items.truncate(limit);
    Ok(Some(build_matched_sessions(connection, items)?))
}

pub(super) fn search_candidates(
    connection: &Connection,
    query: &str,
    options: &super::SearchOptions,
    limit: usize,
) -> Result<Vec<MatchedSession>> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let parsed_groups = parse_terms(query);
    if parsed_groups.is_empty() {
        return Ok(Vec::new());
    }
    let parts = sql::build_parts(connection, options)?;
    if parts.impossible {
        return Ok(Vec::new());
    }
    let eligible = EligibleSessions::load(connection, &parts)?;
    if eligible.is_empty() {
        return Ok(Vec::new());
    }
    let limit = limit.min(eligible.len());

    let mut unique_terms: Vec<QueryTerm> = Vec::new();
    let mut term_index: HashMap<(String, bool), usize> = HashMap::new();
    let mut groups: Vec<Vec<usize>> = Vec::with_capacity(parsed_groups.len());
    for group in parsed_groups {
        let mut indices = Vec::with_capacity(group.len());
        for term in group {
            let key = (term.text.to_lowercase(), term.quoted);
            let idx = *term_index.entry(key).or_insert_with(|| {
                let idx = unique_terms.len();
                unique_terms.push(term);
                idx
            });
            if !indices.contains(&idx) {
                indices.push(idx);
            }
        }
        if !indices.is_empty() {
            groups.push(indices);
        }
    }

    let mut extra_cache = ExtraFilterCache::new(&parts);
    let han_patterns: Vec<Option<Regex>> = unique_terms
        .iter()
        .map(|term| {
            if contains_han(&term.text) {
                Ok(Some(
                    RegexBuilder::new(&regex::escape(&term.text))
                        .case_insensitive(true)
                        .build()?,
                ))
            } else {
                Ok(None)
            }
        })
        .collect::<Result<_>>()?;
    let title_hits: Vec<HashSet<i64>> = unique_terms
        .iter()
        .map(|term| {
            query_title_hits(
                connection,
                &fts_expr(term, "title"),
                &eligible,
                &mut extra_cache,
            )
        })
        .collect::<Result<_>>()?;
    let verified_title_matches =
        title_match_rowids(connection, &title_hits, &han_patterns, &groups)?;

    if verified_title_matches.len() >= limit {
        let mut ranked_titles: Vec<(f64, i64)> = verified_title_matches
            .into_iter()
            .filter_map(|rowid| eligible.activity_time(rowid).map(|t| (t, rowid)))
            .collect();
        ranked_titles.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        ranked_titles.truncate(limit);
        return build_matched_sessions(
            connection,
            ranked_titles
                .into_iter()
                .map(|(_, rowid)| MatchedRow {
                    title_match: true,
                    rowid,
                    message_hits: Vec::new(),
                })
                .collect(),
        );
    }

    if let Some(results) = try_direct_scan(
        connection,
        &unique_terms,
        &groups,
        &verified_title_matches,
        &eligible,
        &mut extra_cache,
        limit,
    )? {
        return Ok(results);
    }

    let bounds = eligible.message_rowid_bounds(connection, &parts)?;

    // Fast path for single-term non-Han queries: retain top-`limit` sessions and their earliest
    // hits in a single pass without building a 150k-entry HashMap or re-scanning FTS.
    if unique_terms.len() == 1 && han_patterns[0].is_none() {
        return search_single_non_han_term(
            connection,
            &unique_terms[0],
            &title_hits[0],
            &bounds,
            &eligible,
            &mut extra_cache,
            limit,
        );
    }

    let mut term_data: Vec<Option<TermData>> = (0..unique_terms.len()).map(|_| None).collect();
    let mut title_hits_opt: Vec<Option<HashSet<i64>>> = title_hits.into_iter().map(Some).collect();
    let mut han_patterns_opt: Vec<Option<Regex>> = han_patterns;
    let mut probe_cache: Vec<Option<(usize, bool)>> = vec![None; unique_terms.len()];
    let mut term_group_count = vec![0usize; unique_terms.len()];
    for group in &groups {
        for &idx in group {
            term_group_count[idx] += 1;
        }
    }

    for group in &groups {
        if group
            .iter()
            .any(|&idx| term_data[idx].as_ref().is_some_and(TermData::is_empty))
        {
            continue;
        }
        let mut ordered = group.clone();
        if ordered.len() >= 2 {
            let mut group_dead = false;
            for &idx in &ordered {
                if term_data[idx].is_some() || probe_cache[idx].is_some() {
                    continue;
                }
                let (count, is_exact_query) =
                    probe_term_selectivity(connection, &unique_terms[idx], &bounds)?;
                probe_cache[idx] = Some((count, is_exact_query));
                if is_exact_query
                    && count == 0
                    && title_hits_opt[idx].as_ref().is_none_or(HashSet::is_empty)
                {
                    term_data[idx] = Some(TermData {
                        title_hits: title_hits_opt[idx].take().unwrap_or_default(),
                        message_hits: HashMap::new(),
                        han_pattern: han_patterns_opt[idx].take(),
                    });
                    group_dead = true;
                    break;
                }
            }
            if group_dead {
                continue;
            }
            ordered.sort_by_key(|&idx| {
                let est_msg = if let Some(data) = term_data[idx].as_ref() {
                    data.message_hits.len()
                } else {
                    probe_cache[idx].map_or(usize::MAX, |(c, _)| c)
                };
                let title_len = if let Some(data) = term_data[idx].as_ref() {
                    data.title_hits.len()
                } else {
                    title_hits_opt[idx].as_ref().map_or(0, HashSet::len)
                };
                (est_msg, title_len)
            });
        }

        let mut narrowed_sessions: Option<HashSet<i64>> = None;
        for (pos, &idx) in ordered.iter().enumerate() {
            if term_data[idx].is_none()
                && let Some(allowed) = narrowed_sessions
                    .as_ref()
                    .filter(|s| !s.is_empty() && s.len() <= NARROW_DIRECT_SESSION_LIMIT)
            {
                let rem_indices: Vec<usize> = ordered[pos..]
                    .iter()
                    .copied()
                    .filter(|&i| term_data[i].is_none() && term_group_count[i] == 1)
                    .collect();
                let rem_direct: Option<Vec<DirectTerm>> = rem_indices
                    .iter()
                    .map(|&i| DirectTerm::from_query_term(&unique_terms[i]))
                    .collect();
                if let Some(rem_direct) = rem_direct
                    && !rem_direct.is_empty()
                    && let Some(batch_hits) = scan_narrowed_sessions_direct(
                        connection,
                        allowed,
                        &rem_indices,
                        unique_terms.as_slice(),
                        &rem_direct,
                        &verified_title_matches,
                        &eligible,
                        &han_patterns_opt,
                    )?
                {
                    for (rem_idx, hits) in rem_indices.into_iter().zip(batch_hits) {
                        term_data[rem_idx] = Some(TermData {
                            title_hits: title_hits_opt[rem_idx].take().unwrap_or_default(),
                            message_hits: hits,
                            han_pattern: han_patterns_opt[rem_idx].take(),
                        });
                    }
                }
            }
            if term_data[idx].is_none() {
                let message_query = fts_expr(&unique_terms[idx], "content_text");
                let han_pattern = han_patterns_opt[idx].take();
                let session_filter = (term_group_count[idx] == 1)
                    .then_some(narrowed_sessions.as_ref())
                    .flatten();
                let message_hits = query_message_hits(
                    connection,
                    &message_query,
                    han_pattern.is_none(),
                    &bounds,
                    &eligible,
                    session_filter,
                    &mut extra_cache,
                )?;
                term_data[idx] = Some(TermData {
                    title_hits: title_hits_opt[idx].take().unwrap_or_default(),
                    message_hits,
                    han_pattern,
                });
            }
            let data = term_data[idx].as_ref().unwrap();
            if data.is_empty() {
                break;
            }
            if ordered.len() >= 2 {
                match &mut narrowed_sessions {
                    Some(existing) => existing.retain(|&sid| data.has_session(sid)),
                    None => {
                        let mut set = HashSet::with_capacity(data.candidate_count());
                        set.extend(data.title_hits.iter().copied());
                        set.extend(data.message_hits.keys().copied());
                        narrowed_sessions = Some(set);
                    }
                }
                if narrowed_sessions.as_ref().is_some_and(HashSet::is_empty) {
                    break;
                }
            }
        }
    }

    let mut candidate_rowids: HashSet<i64> = HashSet::new();
    for group in &groups {
        if group
            .iter()
            .any(|&idx| term_data[idx].as_ref().is_none_or(TermData::is_empty))
        {
            continue;
        }
        let smallest = *group
            .iter()
            .min_by_key(|&&idx| term_data[idx].as_ref().unwrap().candidate_count())
            .unwrap();
        let pivot = term_data[smallest].as_ref().unwrap();
        let matches_group = |rowid: i64| {
            group
                .iter()
                .all(|&idx| idx == smallest || term_data[idx].as_ref().unwrap().has_session(rowid))
        };
        for &rowid in &pivot.title_hits {
            if matches_group(rowid) {
                candidate_rowids.insert(rowid);
            }
        }
        for &rowid in pivot.message_hits.keys() {
            if !pivot.title_hits.contains(&rowid) && matches_group(rowid) {
                candidate_rowids.insert(rowid);
            }
        }
    }

    if candidate_rowids.is_empty() {
        return Ok(Vec::new());
    }

    let any_han = term_data
        .iter()
        .flatten()
        .any(|data| data.han_pattern.is_some());

    let mut ranked = Vec::with_capacity(candidate_rowids.len());
    for rowid in candidate_rowids {
        let Some(activity_time) = eligible.activity_time(rowid) else {
            continue;
        };
        ranked.push(RankedCandidate {
            rowid,
            activity_time,
            title_match: verified_title_matches.contains(&rowid),
            title: None,
        });
    }

    ranked.sort_unstable_by(|a, b| {
        b.title_match
            .cmp(&a.title_match)
            .then_with(|| b.activity_time.total_cmp(&a.activity_time))
            .then_with(|| b.rowid.cmp(&a.rowid))
    });

    let mut head_stmt = connection.prepare_cached(&format!(
        "SELECT {HEAD_COLUMNS} FROM sessions s WHERE s.rowid=?"
    ))?;
    let mut results = Vec::with_capacity(limit.min(ranked.len()));
    for mut candidate in ranked {
        if results.len() >= limit {
            break;
        }
        if !candidate.title_match
            && any_han
            && !accepts_session(
                connection,
                candidate.rowid,
                &mut candidate.title,
                &term_data,
                &groups,
            )?
        {
            continue;
        }
        let session = head_stmt.query_row([candidate.rowid], super::reader::head)?;
        let message_hits = if candidate.title_match {
            Vec::new()
        } else {
            collect_session_message_hits(candidate.rowid, &term_data, &groups)
        };
        results.push(MatchedSession {
            session,
            title_match: candidate.title_match,
            message_hits,
        });
    }
    Ok(results)
}

fn fetch_titles(connection: &Connection, rowids: &HashSet<i64>) -> Result<HashMap<i64, String>> {
    let list: Vec<i64> = rowids.iter().copied().collect();
    let mut titles = HashMap::with_capacity(list.len());
    for chunk in list.chunks(CANDIDATE_CHUNK_SIZE) {
        let placeholders = vec!["?"; chunk.len()].join(",");
        let params: Vec<Value> = chunk.iter().copied().map(Value::Integer).collect();
        let sql = format!("SELECT rowid,title FROM sessions WHERE rowid IN ({placeholders})");
        let mut statement = connection.prepare(&sql)?;
        let mut rows = statement.query(params_from_iter(params))?;
        while let Some(row) = rows.next()? {
            titles.insert(row.get(0)?, row.get(1)?);
        }
    }
    Ok(titles)
}

struct ExtraFilterCache<'a> {
    parts: &'a sql::FilterParts,
    extra_sql: Option<String>,
    verdict: HashMap<i64, bool>,
}

impl<'a> ExtraFilterCache<'a> {
    fn new(parts: &'a sql::FilterParts) -> Self {
        let extra_sql = (!parts.extra.clauses.is_empty()).then(|| {
            format!(
                "SELECT 1 FROM sessions s WHERE s.rowid = ? {}",
                parts.extra.where_sql()
            )
        });
        Self {
            parts,
            extra_sql,
            verdict: HashMap::new(),
        }
    }

    fn accepts(&mut self, connection: &Connection, session_rowid: i64) -> Result<bool> {
        let Some(sql) = self.extra_sql.as_deref() else {
            return Ok(true);
        };
        if let Some(&cached) = self.verdict.get(&session_rowid) {
            return Ok(cached);
        }
        let mut params = Vec::with_capacity(1 + self.parts.extra.params.len());
        params.push(Value::Integer(session_rowid));
        params.extend(self.parts.extra.params.iter().cloned());
        let mut statement = connection.prepare_cached(sql)?;
        let matched = statement.exists(params_from_iter(params))?;
        self.verdict.insert(session_rowid, matched);
        Ok(matched)
    }
}

fn search_single_non_han_term(
    connection: &Connection,
    term: &QueryTerm,
    title_hits: &HashSet<i64>,
    bounds: &MessageRowidBounds,
    eligible: &EligibleSessions,
    extra_cache: &mut ExtraFilterCache<'_>,
    limit: usize,
) -> Result<Vec<MatchedSession>> {
    let mut ranked_titles: Vec<(f64, i64)> = title_hits
        .iter()
        .filter_map(|&rowid| eligible.activity_time(rowid).map(|t| (t, rowid)))
        .collect();
    ranked_titles.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    let remaining = limit.saturating_sub(ranked_titles.len());
    if remaining == 0 || matches!(bounds, MessageRowidBounds::Empty) {
        ranked_titles.truncate(limit);
        return build_matched_sessions(
            connection,
            ranked_titles
                .into_iter()
                .map(|(_, rowid)| MatchedRow {
                    title_match: true,
                    rowid,
                    message_hits: Vec::new(),
                })
                .collect(),
        );
    }

    let message_query = fts_expr(term, "content_text");
    let mut top_heap: BinaryHeap<MinActivityEntry> = BinaryHeap::with_capacity(remaining + 1);
    let mut top_hits: HashMap<i64, BinaryHeap<(i64, i64)>> = HashMap::with_capacity(remaining + 1);
    let mut cutoff: Option<MinActivityEntry> = None;

    let mut process_row = |msg_rowid: i64, msg_index: i64, session_rowid: i64| -> Result<()> {
        if let Some(hits) = top_hits.get_mut(&session_rowid) {
            push_bounded_hit(hits, (msg_index, msg_rowid), MESSAGE_MATCH_SCAN_LIMIT);
            return Ok(());
        }
        let Some(time) = eligible.activity_time(session_rowid) else {
            return Ok(());
        };
        if let Some(min_entry) = cutoff
            && time
                .total_cmp(&min_entry.activity_time)
                .then_with(|| session_rowid.cmp(&min_entry.session_rowid))
                != Ordering::Greater
        {
            return Ok(());
        }
        if title_hits.contains(&session_rowid) || !extra_cache.accepts(connection, session_rowid)? {
            return Ok(());
        }
        let mut hits = BinaryHeap::with_capacity(1);
        hits.push((msg_index, msg_rowid));
        top_hits.insert(session_rowid, hits);
        top_heap.push(MinActivityEntry {
            activity_time: time,
            session_rowid,
        });
        if top_heap.len() > remaining
            && let Some(evicted) = top_heap.pop()
        {
            top_hits.remove(&evicted.session_rowid);
        }
        if top_heap.len() == remaining {
            cutoff = top_heap.peek().copied();
        }
        Ok(())
    };

    match *bounds {
        MessageRowidBounds::Range(lo, hi) => {
            let mut stmt = connection.prepare_cached(
                "SELECT l.message_rowid, l.message_index, l.session_rowid \
                 FROM message_fts \
                 CROSS JOIN message_locator l ON l.message_rowid = message_fts.rowid \
                 WHERE message_fts MATCH ? AND message_fts.rowid >= ? AND message_fts.rowid <= ?",
            )?;
            let mut rows = stmt.query(rusqlite::params![message_query.as_str(), lo, hi])?;
            while let Some(row) = rows.next()? {
                process_row(row.get(0)?, row.get(1)?, row.get(2)?)?;
            }
        }
        MessageRowidBounds::Unbounded => {
            let mut stmt = connection.prepare_cached(
                "SELECT l.message_rowid, l.message_index, l.session_rowid \
                 FROM message_fts \
                 CROSS JOIN message_locator l ON l.message_rowid = message_fts.rowid \
                 WHERE message_fts MATCH ?",
            )?;
            let mut rows = stmt.query([message_query.as_str()])?;
            while let Some(row) = rows.next()? {
                process_row(row.get(0)?, row.get(1)?, row.get(2)?)?;
            }
        }
        MessageRowidBounds::Empty => unreachable!(),
    }

    let mut ranked_body: Vec<(f64, i64, Vec<MessageHit>)> = top_hits
        .into_iter()
        .map(|(session_rowid, hits)| {
            let time = eligible.activity_time(session_rowid).unwrap();
            (time, session_rowid, hits.into_sorted_vec())
        })
        .collect();
    ranked_body.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    let mut items = Vec::with_capacity(ranked_titles.len() + ranked_body.len());
    for (_, rowid) in ranked_titles {
        items.push(MatchedRow {
            title_match: true,
            rowid,
            message_hits: Vec::new(),
        });
    }
    for (_, rowid, message_hits) in ranked_body {
        items.push(MatchedRow {
            title_match: false,
            rowid,
            message_hits,
        });
    }
    items.truncate(limit);
    build_matched_sessions(connection, items)
}

fn query_title_hits(
    connection: &Connection,
    fts_query: &str,
    eligible: &EligibleSessions,
    extra_cache: &mut ExtraFilterCache<'_>,
) -> Result<HashSet<i64>> {
    let mut statement = connection
        .prepare_cached("SELECT rowid FROM session_title_fts WHERE session_title_fts MATCH ?")?;
    let mut rows = statement.query([fts_query])?;
    let mut rowids = HashSet::new();
    while let Some(row) = rows.next()? {
        let session_rowid: i64 = row.get(0)?;
        if eligible.activity_time(session_rowid).is_none() {
            continue;
        }
        if !extra_cache.accepts(connection, session_rowid)? {
            continue;
        }
        rowids.insert(session_rowid);
    }
    Ok(rowids)
}

// Probe without `*` for prefix terms so selectivity ordering never pays prefix-expansion cost
// up front; exact hits are a lower bound on prefix hits, and `(count, is_exact_query)` tells
// callers whether a 0 result already proves the full FTS expression is empty.
fn probe_term_selectivity(
    connection: &Connection,
    term: &QueryTerm,
    bounds: &MessageRowidBounds,
) -> Result<(usize, bool)> {
    const SELECTIVITY_PROBE_LIMIT: usize = 501;
    if matches!(bounds, MessageRowidBounds::Empty) {
        return Ok((0, true));
    }
    let has_prefix = !term.quoted
        && term
            .text
            .chars()
            .last()
            .is_some_and(|ch| ch.is_alphanumeric() && !is_han_char(ch));
    let (probe_query, is_exact_query) =
        if has_prefix && term.text.bytes().all(|b| b.is_ascii_alphanumeric()) {
            (format!("\"{}\"", term.text.replace('"', "\"\"")), false)
        } else {
            (fts_expr(term, "content_text"), true)
        };
    let count = match *bounds {
        MessageRowidBounds::Empty => 0,
        MessageRowidBounds::Range(lo, hi) => {
            let mut stmt = connection.prepare_cached(
                "SELECT rowid FROM message_fts \
                 WHERE message_fts MATCH ? AND rowid >= ? AND rowid <= ? \
                 LIMIT ?",
            )?;
            let mut rows = stmt.query(rusqlite::params![
                probe_query.as_str(),
                lo,
                hi,
                SELECTIVITY_PROBE_LIMIT as i64
            ])?;
            let mut count = 0usize;
            while rows.next()?.is_some() {
                count += 1;
            }
            count
        }
        MessageRowidBounds::Unbounded => {
            let mut stmt = connection.prepare_cached(
                "SELECT rowid FROM message_fts WHERE message_fts MATCH ? LIMIT ?",
            )?;
            let mut rows = stmt.query(rusqlite::params![
                probe_query.as_str(),
                SELECTIVITY_PROBE_LIMIT as i64
            ])?;
            let mut count = 0usize;
            while rows.next()?.is_some() {
                count += 1;
            }
            count
        }
    };
    Ok((count, is_exact_query))
}

type SessionHitsMap = HashMap<i64, Vec<MessageHit>>;

#[allow(clippy::too_many_arguments)]
fn scan_narrowed_sessions_direct(
    connection: &Connection,
    allowed: &HashSet<i64>,
    term_indices: &[usize],
    unique_terms: &[QueryTerm],
    direct_terms: &[DirectTerm],
    verified_title_matches: &HashSet<i64>,
    eligible: &EligibleSessions,
    han_patterns: &[Option<Regex>],
) -> Result<Option<Vec<SessionHitsMap>>> {
    let mut session_key_stmt = connection.prepare_cached(
        "SELECT source_node_id, agent_name, session_id FROM sessions WHERE rowid=?",
    )?;
    let mut messages_stmt = connection.prepare_cached(
        "SELECT rowid, message_index, content_text \
         FROM messages \
         WHERE source_node_id=? AND agent_name=? AND session_id=? \
         ORDER BY message_index",
    )?;
    let term_masks: Vec<u128> = term_indices
        .iter()
        .zip(direct_terms)
        .map(|(&idx, dt)| {
            if !dt.is_ascii() {
                return 0;
            }
            let mut mask = 0u128;
            for b in unique_terms[idx].text.bytes() {
                let lower = b.to_ascii_lowercase();
                if lower < 128 {
                    mask |= 1u128 << lower;
                }
            }
            mask
        })
        .collect();
    let mut ordered_sessions: Vec<(f64, i64)> = allowed
        .iter()
        .filter_map(|&sid| eligible.activity_time(sid).map(|t| (t, sid)))
        .collect();
    ordered_sessions.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    let mut per_term_hits: Vec<HashMap<i64, Vec<(i64, i64)>>> =
        (0..term_indices.len()).map(|_| HashMap::new()).collect();
    let mut scanned_messages = 0usize;
    let mut scanned_bytes = 0usize;
    let mut fts_verifications = 0usize;
    let mut folded_buf = String::new();

    for (_, session_rowid) in ordered_sessions {
        if verified_title_matches.contains(&session_rowid) {
            continue;
        }
        let (source_node_id, agent_name, session_id): (String, String, String) =
            session_key_stmt.query_row([session_rowid], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?;
        let mut rows =
            messages_stmt.query(rusqlite::params![&source_node_id, &agent_name, &session_id])?;
        let mut uncertain = vec![false; term_indices.len()];
        while let Some(row) = rows.next()? {
            let msg_rowid: i64 = row.get(0)?;
            let msg_index: i64 = row.get(1)?;
            let text = crate::storage::body::unpack(row.get_ref(2)?)?;
            scanned_messages += 1;
            scanned_bytes += text.len();
            if scanned_messages > NARROW_DIRECT_MSG_BUDGET
                || scanned_bytes > NARROW_DIRECT_BYTE_BUDGET
            {
                return Ok(None);
            }
            for (k, dt) in direct_terms.iter().enumerate() {
                if uncertain[k] {
                    continue;
                }
                match dt.matches(&text) {
                    DirectMatch::Match => {
                        let cap_hits = han_patterns[term_indices[k]].is_none();
                        let entry = per_term_hits[k].entry(session_rowid).or_default();
                        if !cap_hits || entry.len() < NON_HAN_HIT_CAP {
                            entry.push((msg_index, msg_rowid));
                        }
                    }
                    DirectMatch::Uncertain => uncertain[k] = true,
                    DirectMatch::NoMatch => {
                        if message_may_match_via_diacritics(
                            &text,
                            std::slice::from_ref(dt),
                            term_masks[k],
                            &mut folded_buf,
                        ) {
                            uncertain[k] = true;
                        }
                    }
                }
            }
        }
        drop(rows);
        for (k, &is_uncertain) in uncertain.iter().enumerate() {
            if !is_uncertain {
                continue;
            }
            fts_verifications += 1;
            if fts_verifications > DIRECT_SCAN_MAX_FTS_VERIFY {
                return Ok(None);
            }
            let cap = if han_patterns[term_indices[k]].is_none() {
                NON_HAN_HIT_CAP
            } else {
                usize::MAX
            };
            let hits = verify_session_fts_terms(
                connection,
                std::slice::from_ref(&unique_terms[term_indices[k]]),
                session_rowid,
                &source_node_id,
                &agent_name,
                &session_id,
                cap,
            )?;
            if hits.is_empty() {
                per_term_hits[k].remove(&session_rowid);
            } else {
                per_term_hits[k].insert(session_rowid, hits);
            }
        }
    }
    Ok(Some(per_term_hits))
}

fn query_message_hits(
    connection: &Connection,
    fts_query: &str,
    cap_hits: bool,
    bounds: &MessageRowidBounds,
    eligible: &EligibleSessions,
    session_filter: Option<&HashSet<i64>>,
    extra_cache: &mut ExtraFilterCache<'_>,
) -> Result<HashMap<i64, Vec<(i64, i64)>>> {
    let mut hits: HashMap<i64, Vec<(i64, i64)>> = HashMap::new();
    let mut process_row = |msg_rowid: i64, msg_index: i64, session_rowid: i64| -> Result<()> {
        if let Some(allowed) = session_filter
            && !allowed.contains(&session_rowid)
        {
            return Ok(());
        }
        if eligible.activity_time(session_rowid).is_none() {
            return Ok(());
        }
        if !extra_cache.accepts(connection, session_rowid)? {
            return Ok(());
        }
        let entry = hits.entry(session_rowid).or_default();
        entry.push((msg_index, msg_rowid));
        if cap_hits && entry.len() >= NON_HAN_HIT_CAP * 2 {
            entry.sort_unstable();
            entry.truncate(NON_HAN_HIT_CAP);
        }
        Ok(())
    };
    match *bounds {
        MessageRowidBounds::Empty => return Ok(hits),
        MessageRowidBounds::Range(lo, hi) => {
            let mut statement = connection.prepare_cached(
                "SELECT l.message_rowid, l.message_index, l.session_rowid \
                 FROM message_fts \
                 CROSS JOIN message_locator l ON l.message_rowid = message_fts.rowid \
                 WHERE message_fts MATCH ? AND message_fts.rowid >= ? AND message_fts.rowid <= ?",
            )?;
            let mut rows = statement.query(rusqlite::params![fts_query, lo, hi])?;
            while let Some(row) = rows.next()? {
                process_row(row.get(0)?, row.get(1)?, row.get(2)?)?;
            }
        }
        MessageRowidBounds::Unbounded => {
            let mut statement = connection.prepare_cached(
                "SELECT l.message_rowid, l.message_index, l.session_rowid \
                 FROM message_fts \
                 CROSS JOIN message_locator l ON l.message_rowid = message_fts.rowid \
                 WHERE message_fts MATCH ?",
            )?;
            let mut rows = statement.query([fts_query])?;
            while let Some(row) = rows.next()? {
                process_row(row.get(0)?, row.get(1)?, row.get(2)?)?;
            }
        }
    }
    Ok(hits)
}

fn accepts_session(
    connection: &Connection,
    session_rowid: i64,
    cached_title: &mut Option<String>,
    term_data: &[Option<TermData>],
    groups: &[Vec<usize>],
) -> Result<bool> {
    let mut verified: HashMap<usize, bool> = HashMap::new();
    'groups: for group in groups {
        for &idx in group {
            let matched = if let Some(&cached) = verified.get(&idx) {
                cached
            } else {
                let Some(term) = term_data[idx].as_ref() else {
                    continue 'groups;
                };
                let result = term.matches_session(connection, session_rowid, cached_title)?;
                verified.insert(idx, result);
                result
            };
            if !matched {
                continue 'groups;
            }
        }
        return Ok(true);
    }
    Ok(false)
}

fn collect_session_message_hits(
    session_rowid: i64,
    term_data: &[Option<TermData>],
    groups: &[Vec<usize>],
) -> Vec<(i64, i64)> {
    let mut full_match: HashSet<(i64, i64)> = HashSet::new();
    for group in groups {
        let lists: Option<Vec<&[(i64, i64)]>> = group
            .iter()
            .map(|&idx| {
                term_data[idx]
                    .as_ref()
                    .and_then(|t| t.message_hits.get(&session_rowid))
                    .map(Vec::as_slice)
            })
            .collect();
        let Some(lists) = lists else {
            continue;
        };
        if lists.len() == 1 {
            full_match.extend(lists[0].iter().copied());
            continue;
        }
        let (smallest_idx, _) = lists
            .iter()
            .enumerate()
            .min_by_key(|(_, list)| list.len())
            .unwrap();
        let other_sets: Vec<HashSet<(i64, i64)>> = lists
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != smallest_idx)
            .map(|(_, list)| list.iter().copied().collect())
            .collect();
        for &item in lists[smallest_idx] {
            if other_sets.iter().all(|set| set.contains(&item)) {
                full_match.insert(item);
            }
        }
    }

    let mut primary: Vec<(i64, i64)> = full_match.iter().copied().collect();
    primary.sort_unstable();

    let mut fallback: Vec<(i64, i64)> = Vec::new();
    let mut seen = full_match;
    for term in term_data.iter().flatten() {
        if let Some(list) = term.message_hits.get(&session_rowid) {
            for &item in list {
                if seen.insert(item) {
                    fallback.push(item);
                }
            }
        }
    }
    fallback.sort_unstable();
    primary.extend(fallback);
    primary
}
