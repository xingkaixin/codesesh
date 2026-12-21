mod cjk;
pub(crate) use cjk::index_parts;
mod file_activity;
mod parser;
mod reader;
pub use file_activity::{FileActivityOptions, list_file_activity};
use reader::{search_files, search_prepared};
mod snippet;
mod sql;

use crate::model::{SessionHead, SessionReference};
pub(crate) use crate::projects::ProjectScopeMatcher as ProjectScope;
pub(crate) use crate::wire::SearchHighlightRange as HighlightRange;
use anyhow::Result;
pub(crate) use parser::ParsedQuery;
pub use parser::parse_query;
use rusqlite::{Connection, params_from_iter, types::Value};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Clone, Debug, Default)]
pub struct QueryScope {
    pub source_node_id: Option<String>,
    pub agents: Vec<String>,
    pub project_scope: Option<ProjectScope>,
}

#[derive(Clone, Debug, Default)]
pub struct SearchOptions {
    pub model: Option<String>,
    pub agent: Option<String>,
    pub project: Option<String>,
    pub project_kind: Option<String>,
    pub project_key: Option<String>,
    pub project_scope: Option<ProjectScope>,
    pub query_scope: Option<QueryScope>,
    pub cwd: Option<String>,
    pub tags: Vec<String>,
    pub tools: Vec<String>,
    pub file: Option<String>,
    pub file_kind: Option<String>,
    pub cost_min: Option<f64>,
    pub cost_max: Option<f64>,
    pub cost_min_exclusive: bool,
    pub cost_max_exclusive: bool,
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub limit: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct SearchResult {
    pub reference: SessionReference,
    pub session: SessionHead,
    pub snippet: String,
    pub snippet_highlights: Vec<HighlightRange>,
    pub match_type: String,
    pub message_index: Option<usize>,
}

fn prepare(
    connection: &Connection,
    query: &str,
    options: &SearchOptions,
) -> Result<(ParsedQuery, SearchOptions)> {
    let (parsed, mut options) = parser::merge(query, options);
    if options.project_scope.is_none()
        && let Some(cwd) = &options.cwd
    {
        options.project_scope = Some(crate::projects::create_project_scope_matcher(cwd));
    }
    connection.create_scalar_function(
        "codesesh_project_scope_path",
        1,
        rusqlite::functions::FunctionFlags::SQLITE_UTF8
            | rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
        |context| {
            let value = context.get::<String>(0)?;
            Ok(crate::projects::normalize_project_scope_path(&value))
        },
    )?;
    Ok((parsed, options))
}

pub(crate) fn scope_where(
    connection: &Connection,
    scope: &QueryScope,
) -> Result<(String, Vec<Value>)> {
    let (_, options) = prepare(
        connection,
        "",
        &SearchOptions {
            query_scope: Some(scope.clone()),
            ..Default::default()
        },
    )?;
    let filters = sql::build(connection, &options)?;
    Ok((filters.where_sql(), filters.params))
}

pub fn execute(
    connection: &Connection,
    query: &str,
    options: &SearchOptions,
) -> Result<Vec<SearchResult>> {
    let (parsed, options) = prepare(connection, query, options)?;
    if options.limit == Some(0) {
        return Ok(Vec::new());
    }
    let file_query = options.file.clone().unwrap_or_else(|| {
        if !parsed.has_qualifiers && !query.is_empty() {
            parsed.text.clone()
        } else {
            String::new()
        }
    });
    let sessions = if !file_query.is_empty() && parsed.text.is_empty() {
        Vec::new()
    } else {
        search_prepared(connection, &parsed.text, &options)?
    };
    if file_query.is_empty() {
        return Ok(sessions);
    }
    let file_results = search_files(connection, &file_query, &options)?;
    let matching_text: HashSet<_> = sessions.iter().map(|r| r.reference.clone()).collect();
    let filter_text = !parsed.text.is_empty() && options.file.is_some();
    let mut seen = HashSet::new();
    Ok(file_results
        .into_iter()
        .filter(|r| !filter_text || matching_text.contains(&r.reference))
        .chain(sessions)
        .filter(|r| seen.insert(r.reference.clone()))
        .take(options.limit.unwrap_or(50))
        .collect())
}

pub fn execute_with_snapshot(
    connection: &Connection,
    query: &str,
    options: &SearchOptions,
    snapshot: &[SessionHead],
) -> Result<Vec<SearchResult>> {
    let (parsed, options) = prepare(connection, query, options)?;
    if !parsed.text.is_empty()
        || options.file.is_some()
        || options.file_kind.is_some()
        || options.model.is_some()
        || !options.tools.is_empty()
    {
        return execute(connection, query, &options);
    }
    let costs = inclusive_costs(snapshot, &options);
    Ok(snapshot
        .iter()
        .filter(|session| {
            matches_head(
                session,
                &options,
                costs
                    .get(&session.reference)
                    .copied()
                    .unwrap_or(session.stats.total_cost),
            )
        })
        .take(options.limit.unwrap_or(50))
        .map(|session| SearchResult {
            reference: session.reference.clone(),
            session: session.clone(),
            snippet: format!("Recent session · {}", session.directory),
            snippet_highlights: Vec::new(),
            match_type: "recent".into(),
            message_index: None,
        })
        .collect())
}

fn inclusive_costs(
    snapshot: &[SessionHead],
    options: &SearchOptions,
) -> HashMap<SessionReference, f64> {
    if options.cost_min.is_none() && options.cost_max.is_none() {
        return HashMap::new();
    }
    let tree = crate::session_list::SessionTree::new(snapshot);
    let mut costs: Vec<f64> = tree.sessions.iter().map(|s| s.stats.total_cost).collect();
    let mut order = Vec::with_capacity(tree.sessions.len());
    let mut pending = tree.entries.clone();
    while let Some(index) = pending.pop() {
        order.push(index);
        pending.extend(tree.children[index].iter().copied());
    }
    for index in order.into_iter().rev() {
        for &child in &tree.children[index] {
            costs[index] += costs[child];
        }
    }
    tree.sessions
        .iter()
        .zip(costs)
        .map(|(s, c)| (s.reference.clone(), c))
        .collect()
}

pub(crate) fn matches_head(
    session: &SessionHead,
    options: &SearchOptions,
    inclusive_cost: f64,
) -> bool {
    if options
        .agent
        .as_ref()
        .is_some_and(|a| a != &session.reference.agent_name)
    {
        return false;
    }
    let activity = if session.time_updated > 0.0 {
        session.time_updated
    } else {
        session.time_created
    };
    if options.model.is_none()
        && !crate::session_list::in_window(activity, options.from, options.to)
    {
        return false;
    }
    if let Some(scope) = &options.query_scope {
        if !scope.agents.is_empty() && !scope.agents.contains(&session.reference.agent_name) {
            return false;
        }
        if scope
            .project_scope
            .as_ref()
            .is_some_and(|p| !crate::projects::matches_project_scope(session, p))
        {
            return false;
        }
    }
    if options
        .project_scope
        .as_ref()
        .is_some_and(|p| !crate::projects::matches_project_scope(session, p))
    {
        return false;
    }
    match (&options.project_kind, &options.project_key) {
        (Some(kind), Some(key))
            if kind != &session.project_identity.kind || key != &session.project_identity.key =>
        {
            return false;
        }
        (Some(_), None) | (None, Some(_)) => return false,
        _ => (),
    }
    if options.project.as_ref().is_some_and(|p| {
        !format!(
            "{}\n{}\n{}",
            session.project_identity.key, session.project_identity.display_name, session.directory
        )
        .to_lowercase()
        .contains(&p.to_lowercase())
    }) {
        return false;
    }
    if !options
        .tags
        .iter()
        .all(|tag| session.smart_tags.contains(tag))
    {
        return false;
    }
    if options.cost_min.is_some_and(|cost| {
        if options.cost_min_exclusive {
            inclusive_cost <= cost
        } else {
            inclusive_cost < cost
        }
    }) {
        return false;
    }
    if options.cost_max.is_some_and(|cost| {
        if options.cost_max_exclusive {
            inclusive_cost >= cost
        } else {
            inclusive_cost > cost
        }
    }) {
        return false;
    }
    true
}

pub fn filter_candidates(
    connection: &Connection,
    candidates: Vec<SearchResult>,
    query: &str,
    options: &SearchOptions,
    snapshot: &[SessionHead],
) -> Result<Vec<SearchResult>> {
    if candidates.is_empty() {
        return Ok(candidates);
    }
    let (_, options) = prepare(connection, query, options)?;
    let costs = inclusive_costs(snapshot, &options);
    let candidates: Vec<_> = candidates
        .into_iter()
        .filter(|r| {
            matches_head(
                &r.session,
                &options,
                costs
                    .get(&r.reference)
                    .copied()
                    .unwrap_or(r.session.stats.total_cost),
            )
        })
        .collect();
    if options.file.is_none()
        && options.file_kind.is_none()
        && options.tools.is_empty()
        && options.model.is_none()
    {
        return Ok(candidates);
    }
    let references: Vec<_> = candidates.iter().map(|r| r.reference.clone()).collect();
    let matches = filter_indexed_references(
        connection,
        &references,
        &SearchOptions {
            file: options.file,
            file_kind: options.file_kind,
            tools: options.tools,
            from: options.from,
            to: options.to,
            model: options.model,
            query_scope: options.query_scope,
            agent: options.agent,
            project_kind: options.project_kind,
            project_key: options.project_key,
            ..Default::default()
        },
    )?;
    Ok(candidates
        .into_iter()
        .filter(|r| matches.contains(&r.reference))
        .collect())
}

#[cfg(test)]
pub(crate) fn search_sessions(
    connection: &Connection,
    query: &str,
    options: &SearchOptions,
) -> Result<Vec<SearchResult>> {
    let (parsed, options) = prepare(connection, query, options)?;
    search_prepared(connection, &parsed.text, &options)
}

pub(crate) fn filter_indexed_references(
    connection: &Connection,
    references: &[SessionReference],
    options: &SearchOptions,
) -> Result<HashSet<SessionReference>> {
    let (_, options) = prepare(connection, "", options)?;
    let filters = sql::build(connection, &options)?;
    let mut found = HashSet::new();
    for chunk in references.chunks(200) {
        let conditions =
            vec!["(s.source_node_id=? AND s.agent_name=? AND s.session_id=?)"; chunk.len()]
                .join(" OR ");
        let mut params: Vec<Value> = chunk
            .iter()
            .flat_map(|r| {
                [
                    r.source_node_id.clone().into(),
                    r.agent_name.clone().into(),
                    r.session_id.clone().into(),
                ]
            })
            .collect();
        params.extend(filters.params.clone());
        let mut statement = connection.prepare(&format!("SELECT s.agent_name,s.session_id,s.source_node_id FROM sessions s WHERE ({conditions}) AND s.publication_id IS NULL {}",filters.where_sql()))?;
        for row in statement.query_map(params_from_iter(params), |r| {
            Ok(SessionReference {
                source_node_id: r.get(2)?,
                agent_name: r.get(0)?,
                session_id: r.get(1)?,
            })
        })? {
            found.insert(row?);
        }
    }
    Ok(found)
}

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

// Prefilterable terms exclude ASCII control chars, so `\u0000`..`\u001f` escapes (such as
// ANSI `\u001b` in tool output) can never decode into a matching character.
fn is_ascii_control_unicode_escape(bytes: &[u8], after_backslash_u: usize) -> bool {
    after_backslash_u + 4 <= bytes.len()
        && bytes[after_backslash_u] == b'0'
        && bytes[after_backslash_u + 1] == b'0'
        && matches!(bytes[after_backslash_u + 2], b'0' | b'1')
        && bytes[after_backslash_u + 3].is_ascii_hexdigit()
}

fn has_prefilter_escape(bytes: &[u8], escape_re: &regex::bytes::Regex) -> bool {
    let mut offset = 0;
    while let Some(hit) = escape_re.find_at(bytes, offset) {
        if &bytes[hit.start()..hit.end()] == b"\\u"
            && is_ascii_control_unicode_escape(bytes, hit.end())
        {
            offset = hit.end() + 4;
            continue;
        }
        return true;
    }
    false
}

enum PrefilterMatcher<'a> {
    ExactUtf8(&'a str),
    AsciiCaseInsensitive(regex::bytes::Regex),
    None,
}

struct TermPrefilter<'a> {
    matcher: PrefilterMatcher<'a>,
    escape_re: Option<regex::bytes::Regex>,
}

impl<'a> TermPrefilter<'a> {
    fn new(term: &'a str) -> Self {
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
            PrefilterMatcher::ExactUtf8(term)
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
        Self { matcher, escape_re }
    }

    fn is_enabled(&self) -> bool {
        !matches!(self.matcher, PrefilterMatcher::None) && self.escape_re.is_some()
    }

    fn priority(&self) -> u8 {
        match self.matcher {
            PrefilterMatcher::ExactUtf8(_) => 0,
            PrefilterMatcher::AsciiCaseInsensitive(_) => 1,
            PrefilterMatcher::None => 2,
        }
    }

    fn definitely_absent(&self, raw: &str) -> bool {
        let Some(escape_re) = &self.escape_re else {
            return false;
        };
        let matched = match &self.matcher {
            PrefilterMatcher::None => return false,
            PrefilterMatcher::ExactUtf8(term) => raw.contains(term),
            PrefilterMatcher::AsciiCaseInsensitive(re) => re.is_match(raw.as_bytes()),
        };
        !matched && !has_prefilter_escape(raw.as_bytes(), escape_re)
    }
}

struct FindQuery {
    any: bool,
    terms: Vec<String>,
}

impl FindQuery {
    fn parse(query: &str) -> Self {
        let tokens = parser::split_tokens(query);
        let any = tokens.iter().any(|token| token.eq_ignore_ascii_case("OR"));
        let terms = tokens
            .iter()
            .filter(|token| !token.eq_ignore_ascii_case("OR"))
            .map(|token| parser::unwrap_value(token).to_lowercase())
            .filter(|term| !term.is_empty())
            .collect();
        Self { any, terms }
    }

    fn matches(&self, lower_text: &str) -> bool {
        let mut hits = self.terms.iter().map(|term| lower_text.contains(term));
        if self.any {
            hits.any(|hit| hit)
        } else {
            hits.all(|hit| hit)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionFindVersion {
    pub message_count: usize,
    pub max_message_index: Option<i64>,
    pub max_rowid: Option<i64>,
    pub tail_digest: Option<String>,
}

#[derive(Debug, Clone)]
struct IndexedMessageSpan {
    message_index: usize,
    start: usize,
    end: usize,
}

const MAX_FIND_INDEX_SEGMENTS: usize = 16;

#[derive(Debug)]
struct IndexSegment {
    text: String,
    spans: Vec<IndexedMessageSpan>,
}

impl IndexSegment {
    fn new() -> Self {
        Self {
            text: String::new(),
            spans: Vec::new(),
        }
    }

    fn estimated_bytes(&self) -> usize {
        self.text.capacity()
            + self.spans.capacity() * std::mem::size_of::<IndexedMessageSpan>()
            + std::mem::size_of::<Self>()
    }

    fn try_push_row(
        &mut self,
        index: i64,
        parts_value: rusqlite::types::ValueRef<'_>,
        parts_format_version: i64,
        base_bytes: usize,
        max_bytes: usize,
    ) -> Result<bool> {
        if index < 0 {
            return Ok(true);
        }
        let raw = crate::storage::body::unpack(parts_value)?;
        let content_text = find_message_text(crate::storage::body::decode_parts(
            &raw,
            parts_format_version,
        )?);
        let lower = content_text.to_lowercase();
        let next_bytes = base_bytes
            .saturating_add(self.text.len())
            .saturating_add(lower.len())
            .saturating_add(
                self.spans
                    .len()
                    .saturating_add(1)
                    .saturating_mul(std::mem::size_of::<IndexedMessageSpan>()),
            )
            .saturating_add(std::mem::size_of::<Self>());
        if next_bytes > max_bytes {
            return Ok(false);
        }
        let start = self.text.len();
        self.text.push_str(&lower);
        let end = self.text.len();
        self.spans.push(IndexedMessageSpan {
            message_index: index as usize,
            start,
            end,
        });
        Ok(true)
    }

    fn shrink_to_fit(&mut self) {
        self.text.shrink_to_fit();
        self.spans.shrink_to_fit();
    }
}

#[derive(Debug, Clone, Default)]
pub struct SessionFindIndex {
    segments: Vec<Arc<IndexSegment>>,
    estimated_bytes: usize,
    message_count: usize,
}

pub enum ExtendSessionFindResult {
    Extended(SessionFindIndex),
    ExceededByteLimit,
    NeedsRebuild,
}

impl SessionFindIndex {
    fn from_segments(mut segments: Vec<Arc<IndexSegment>>) -> Self {
        segments.shrink_to_fit();
        let message_count = segments.iter().map(|seg| seg.spans.len()).sum();
        let estimated_bytes = std::mem::size_of::<Self>()
            + segments.capacity() * std::mem::size_of::<Arc<IndexSegment>>()
            + segments
                .iter()
                .map(|seg| seg.estimated_bytes())
                .fold(0usize, usize::saturating_add);
        Self {
            segments,
            estimated_bytes,
            message_count,
        }
    }

    pub fn search(&self, query: &str) -> Vec<usize> {
        let parsed = FindQuery::parse(query);
        if parsed.terms.is_empty() {
            return Vec::new();
        }
        let mut indices = Vec::new();
        for segment in &self.segments {
            for span in &segment.spans {
                let slice = &segment.text[span.start..span.end];
                if parsed.matches(slice) {
                    indices.push(span.message_index);
                }
            }
        }
        indices
    }

    pub fn estimated_bytes(&self) -> usize {
        self.estimated_bytes
    }

    pub fn message_count(&self) -> usize {
        self.message_count
    }
}

pub fn session_find_version(
    connection: &Connection,
    reference: &SessionReference,
) -> Result<SessionFindVersion> {
    let mut statement = connection.prepare_cached(
        "SELECT
             COUNT(*),
             MAX(message_index),
             MAX(rowid),
             (
                 SELECT content_chain_digest
                 FROM messages
                 WHERE source_node_id = ?1 AND agent_name = ?2 AND session_id = ?3
                 ORDER BY message_index DESC
                 LIMIT 1
             )
         FROM messages
         WHERE source_node_id = ?1 AND agent_name = ?2 AND session_id = ?3",
    )?;
    let (count, max_message_index, max_rowid, tail_digest): (
        i64,
        Option<i64>,
        Option<i64>,
        Option<String>,
    ) = statement.query_row(
        rusqlite::params![
            reference.source_node_id,
            reference.agent_name,
            reference.session_id
        ],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    Ok(SessionFindVersion {
        message_count: usize::try_from(count).unwrap_or(0),
        max_message_index,
        max_rowid,
        tail_digest,
    })
}

pub fn build_session_find_index(
    connection: &Connection,
    reference: &SessionReference,
    max_bytes: usize,
) -> Result<Option<SessionFindIndex>> {
    let base_bytes =
        std::mem::size_of::<SessionFindIndex>() + std::mem::size_of::<Arc<IndexSegment>>();
    if base_bytes > max_bytes {
        return Ok(None);
    }
    let mut statement = connection.prepare_cached(
        "SELECT message_index, parts_json, parts_format_version FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=? ORDER BY message_index",
    )?;
    let mut rows = statement.query(rusqlite::params![
        reference.source_node_id,
        reference.agent_name,
        reference.session_id
    ])?;
    let mut segment = IndexSegment::new();
    while let Some(row) = rows.next()? {
        if !segment.try_push_row(
            row.get(0)?,
            row.get_ref(1)?,
            row.get(2)?,
            base_bytes,
            max_bytes,
        )? {
            return Ok(None);
        }
    }
    segment.shrink_to_fit();
    let index = SessionFindIndex::from_segments(vec![Arc::new(segment)]);
    if index.estimated_bytes() > max_bytes {
        return Ok(None);
    }
    Ok(Some(index))
}

pub fn try_extend_session_find_index(
    connection: &Connection,
    reference: &SessionReference,
    previous: &SessionFindIndex,
    previous_version: &SessionFindVersion,
    current_version: &SessionFindVersion,
    max_bytes: usize,
) -> Result<ExtendSessionFindResult> {
    if previous_version.message_count == 0
        || current_version.message_count <= previous_version.message_count
        || previous.segments.len() >= MAX_FIND_INDEX_SEGMENTS
    {
        return Ok(ExtendSessionFindResult::NeedsRebuild);
    }
    let (Some(prev_max_index), Some(prev_max_rowid), Some(prev_digest)) = (
        previous_version.max_message_index,
        previous_version.max_rowid,
        previous_version.tail_digest.as_deref(),
    ) else {
        return Ok(ExtendSessionFindResult::NeedsRebuild);
    };
    if current_version.tail_digest.is_none()
        || current_version
            .max_message_index
            .is_none_or(|idx| idx <= prev_max_index)
    {
        return Ok(ExtendSessionFindResult::NeedsRebuild);
    }
    let mut verify = connection.prepare_cached(
        "SELECT
             COUNT(*),
             MAX(rowid),
             (
                 SELECT content_chain_digest
                 FROM messages
                 WHERE source_node_id = ?1 AND agent_name = ?2 AND session_id = ?3 AND message_index = ?4
             )
         FROM messages
         WHERE source_node_id = ?1 AND agent_name = ?2 AND session_id = ?3 AND message_index <= ?4",
    )?;
    let (prefix_count, prefix_max_rowid, prefix_digest): (i64, Option<i64>, Option<String>) =
        verify.query_row(
            rusqlite::params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id,
                prev_max_index
            ],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
    if usize::try_from(prefix_count).unwrap_or(0) != previous_version.message_count
        || prefix_max_rowid != Some(prev_max_rowid)
        || prefix_digest.as_deref() != Some(prev_digest)
    {
        return Ok(ExtendSessionFindResult::NeedsRebuild);
    }

    let base_bytes = previous
        .estimated_bytes()
        .saturating_add(std::mem::size_of::<Arc<IndexSegment>>());
    if base_bytes > max_bytes {
        return Ok(ExtendSessionFindResult::ExceededByteLimit);
    }
    let mut tail = IndexSegment::new();
    let mut statement = connection.prepare_cached(
        "SELECT message_index, parts_json, parts_format_version FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index>? ORDER BY message_index",
    )?;
    let mut rows = statement.query(rusqlite::params![
        reference.source_node_id,
        reference.agent_name,
        reference.session_id,
        prev_max_index
    ])?;
    while let Some(row) = rows.next()? {
        if !tail.try_push_row(
            row.get(0)?,
            row.get_ref(1)?,
            row.get(2)?,
            base_bytes,
            max_bytes,
        )? {
            return Ok(ExtendSessionFindResult::ExceededByteLimit);
        }
    }
    tail.shrink_to_fit();
    let mut segments = Vec::with_capacity(previous.segments.len() + 1);
    segments.extend(previous.segments.iter().cloned());
    segments.push(Arc::new(tail));
    let extended = SessionFindIndex::from_segments(segments);
    if extended.estimated_bytes() > max_bytes {
        return Ok(ExtendSessionFindResult::ExceededByteLimit);
    }
    Ok(ExtendSessionFindResult::Extended(extended))
}

pub fn find_session_message_matches(
    connection: &Connection,
    reference: &SessionReference,
    query: &str,
) -> Result<Vec<usize>> {
    let parsed = FindQuery::parse(query);
    if parsed.terms.is_empty() {
        return Ok(Vec::new());
    }
    let mut prefilters: Vec<_> = parsed
        .terms
        .iter()
        .map(|term| TermPrefilter::new(term))
        .collect();
    // For AND queries, test SIMD ExactUtf8 (e.g. CJK) terms first to reject misses earliest.
    if !parsed.any {
        prefilters.sort_by_key(TermPrefilter::priority);
    }
    let can_prefilter_any = prefilters.iter().all(TermPrefilter::is_enabled);
    let mut statement = connection.prepare_cached(
        "SELECT message_index, parts_json, parts_format_version FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=? ORDER BY message_index",
    )?;
    let mut rows = statement.query(rusqlite::params![
        reference.source_node_id,
        reference.agent_name,
        reference.session_id
    ])?;
    let mut indices = Vec::new();
    while let Some(row) = rows.next()? {
        let index: i64 = row.get(0)?;
        let raw = crate::storage::body::unpack(row.get_ref(1)?)?;
        let skip = if parsed.any {
            can_prefilter_any && prefilters.iter().all(|pf| pf.definitely_absent(&raw))
        } else {
            prefilters.iter().any(|pf| pf.definitely_absent(&raw))
        };
        if skip {
            continue;
        }
        let content_text =
            find_message_text(crate::storage::body::decode_parts(&raw, row.get(2)?)?);
        let lower = content_text.to_lowercase();
        if index >= 0 && parsed.matches(&lower) {
            indices.push(index as usize);
        }
    }
    Ok(indices)
}

#[cfg(test)]
mod tests;
