use super::*;
use crate::model::{CostSource, ProjectIdentity, SessionStats};
use rusqlite::{OptionalExtension, Row, params};

// Search sorts many rows; `s.*` would carry `meta_json` (pricing state) into the sorter.
pub(super) const HEAD_COLUMNS: &str = "s.source_node_id,s.agent_name,s.session_id,s.title,s.directory,s.parent_agent_name,s.parent_session_id,s.project_identity_kind,s.project_identity_key,s.project_display_name,s.time_created,s.time_updated,s.message_count,s.total_input_tokens,s.total_output_tokens,s.total_cost,s.total_cache_read_tokens,s.total_cache_create_tokens,s.total_tokens,s.cost_source,s.model_usage_json,s.smart_tags_json,s.smart_tags_source_updated_at";

pub(super) fn head(row: &Row<'_>) -> rusqlite::Result<SessionHead> {
    let source_node_id: String = row.get("source_node_id")?;
    let parent_agent: Option<String> = row.get("parent_agent_name")?;
    let parent_id: Option<String> = row.get("parent_session_id")?;
    let source: Option<String> = row.get("cost_source")?;
    let usage: Option<String> = row.get("model_usage_json")?;
    let tags: Option<String> = row.get("smart_tags_json")?;
    Ok(SessionHead {
        version: None,
        summary_files: None,
        reference: SessionReference {
            source_node_id: source_node_id.clone(),
            agent_name: row.get("agent_name")?,
            session_id: row.get("session_id")?,
        },
        title: row.get("title")?,
        directory: row.get("directory")?,
        display_title: None,
        parent_reference: parent_agent.zip(parent_id).map(|(agent_name, session_id)| {
            SessionReference {
                source_node_id,
                agent_name,
                session_id,
            }
        }),
        project_identity: ProjectIdentity {
            kind: row.get("project_identity_kind")?,
            key: row.get("project_identity_key")?,
            display_name: row.get("project_display_name")?,
        },
        recorded_git_remotes: Vec::new(),
        project_identity_resolver_revision: None,
        project_identity_input_signature: None,
        time_created: row.get("time_created")?,
        time_updated: row
            .get::<_, Option<f64>>("time_updated")?
            .unwrap_or_default(),
        stats: SessionStats {
            cost_inputs: Vec::new(),
            message_count: row.get::<_, i64>("message_count")? as usize,
            total_input_tokens: row.get("total_input_tokens")?,
            total_output_tokens: row.get("total_output_tokens")?,
            total_cost: row.get("total_cost")?,
            total_cache_read_tokens: row.get("total_cache_read_tokens")?,
            total_cache_create_tokens: row.get("total_cache_create_tokens")?,
            total_tokens: row.get("total_tokens")?,
            cost_source: match source.as_deref() {
                Some("recorded") => Some(CostSource::Recorded),
                Some("estimated") => Some(CostSource::Estimated),
                _ => None,
            },
        },
        model_usage: usage.and_then(|s| serde_json::from_str(&s).ok()),
        smart_tags: tags
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default(),
        smart_tags_source_updated_at: row.get("smart_tags_source_updated_at")?,
        smart_tags_classifier_revision: None,
    })
}

pub(super) fn search_prepared(
    connection: &Connection,
    query: &str,
    options: &SearchOptions,
) -> Result<Vec<SearchResult>> {
    let query = query.trim();
    let limit = options.limit.unwrap_or(50);
    if query.is_empty() {
        let parts = sql::build_parts(connection, options)?;
        if parts.impossible {
            return Ok(Vec::new());
        }
        let mut filters = parts.into_filters();
        filters.params.push((limit as i64).into());
        let mut statement = connection.prepare(&format!(
            "SELECT {HEAD_COLUMNS} FROM sessions s WHERE s.publication_id IS NULL {} ORDER BY s.activity_time DESC LIMIT ?",
            filters.where_sql()
        ))?;
        let rows = statement
            .query_map(params_from_iter(filters.params), head)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        return Ok(rows
            .into_iter()
            .map(|session| SearchResult {
                reference: session.reference.clone(),
                snippet: format!("Recent session · {}", session.directory),
                session,
                snippet_highlights: Vec::new(),
                match_type: "recent".into(),
                message_index: None,
            })
            .collect());
    }

    let matched = cjk::search_candidates(connection, query, options, limit)?;
    let terms = snippet::Terms::parse(query);
    let mut message_stmt = connection.prepare_cached(
        "SELECT message_index,role,mode,COALESCE(has_tools, tool_metadata_json IS NOT NULL AND tool_metadata_json<>''),content_text FROM messages WHERE rowid=?",
    )?;
    let mut result = Vec::with_capacity(matched.len());
    for entry in matched {
        let maybe_match = if entry.title_match {
            let (text, ranges) = snippet::build(&entry.session.title, &terms);
            Some((text, ranges, "title", None))
        } else if terms.is_empty() {
            None
        } else {
            let mut covered = HashSet::new();
            let mut covering = Vec::new();
            match scan_message_hits(
                &entry.message_hits,
                &mut message_stmt,
                &terms,
                &mut covered,
                &mut covering,
            )? {
                Some(found) => Some(found),
                None => finalize_fallback_match(
                    connection,
                    &entry.session.reference,
                    &covering,
                    &terms,
                )?,
            }
        };
        let session = entry.session;
        let (text, ranges, kind, message_index) = maybe_match.unwrap_or_else(|| {
            let ranges = snippet::highlights(&session.title, &terms);
            (session.title.clone(), ranges, "assistant_reply", None)
        });
        result.push(SearchResult {
            reference: session.reference.clone(),
            session,
            snippet: text,
            snippet_highlights: ranges,
            match_type: kind.into(),
            message_index,
        });
    }
    Ok(result)
}

type MessageMatch = (String, Vec<HighlightRange>, &'static str, Option<usize>);

pub(super) const MESSAGE_MATCH_SCAN_LIMIT: usize = 200;

fn scan_message_hits(
    list: &[(i64, i64)],
    message_stmt: &mut rusqlite::CachedStatement<'_>,
    terms: &snippet::Terms,
    covered: &mut HashSet<usize>,
    covering: &mut Vec<String>,
) -> Result<Option<MessageMatch>> {
    for &(_, rowid) in list.iter().take(MESSAGE_MATCH_SCAN_LIMIT) {
        let (index, role, mode, has_tools, text) = message_stmt.query_row([rowid], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, bool>(3)?,
                crate::storage::body::unpack(row.get_ref(4)?)?.into_owned(),
            ))
        })?;
        if let Some(hit) = terms.satisfied_match(&text) {
            let kind = if role == "user" {
                "user_message"
            } else if role == "tool" || mode.as_deref() == Some("tool") || has_tools {
                "tool_output"
            } else {
                "assistant_reply"
            };
            let (text, ranges) = snippet::build_around(&text, hit, terms);
            return Ok(Some((text, ranges, kind, Some(index as usize))));
        }
        let before = covered.len();
        covered.extend(terms.matched_indices(&text));
        if covered.len() > before {
            covering.push(text);
        }
    }
    Ok(None)
}

fn finalize_fallback_match(
    connection: &Connection,
    reference: &SessionReference,
    covering: &[String],
    terms: &snippet::Terms,
) -> Result<Option<MessageMatch>> {
    let text = if covering.is_empty() {
        connection
            .query_row(
                "SELECT content_text FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=? AND length(content_text)>0 ORDER BY message_index LIMIT 1",
                params![reference.source_node_id, reference.agent_name, reference.session_id],
                |row| Ok(crate::storage::body::unpack(row.get_ref(0)?)?.into_owned()),
            )
            .optional()?
    } else {
        Some(covering.join("\n"))
    };
    Ok(text.map(|text| {
        let (text, ranges) = snippet::build(&text, terms);
        (text, ranges, "assistant_reply", None)
    }))
}

const FILE_FTS_FAST_LIMIT: usize = 2000;
const FILE_ROWID_CHUNK: usize = 500;
const FILE_SMALL_SESSION_SET_LIMIT: usize = 500;

struct FileActivityRow {
    source_node_id: String,
    agent_name: String,
    session_id: String,
    path: String,
    kind: String,
    count: i64,
    latest_time: f64,
}

enum FilePathMatcher<'a> {
    ExactStr(&'a str),
    AsciiCaseInsensitive {
        re: regex::bytes::Regex,
        unicode_lower: Option<&'a str>,
    },
    AsciiLower(&'a str),
    UnicodeLower(&'a str),
}

impl<'a> FilePathMatcher<'a> {
    fn new(path: &'a str, needle_lower: &'a str, is_trigram: bool) -> Self {
        if !path.bytes().any(|b| b.is_ascii_alphabetic()) && (!is_trigram || path.is_ascii()) {
            Self::ExactStr(needle_lower)
        } else if path.is_ascii() {
            match regex::bytes::RegexBuilder::new(&regex::escape(path))
                .case_insensitive(true)
                .unicode(false)
                .build()
            {
                Ok(re) => Self::AsciiCaseInsensitive {
                    re,
                    unicode_lower: is_trigram.then_some(needle_lower),
                },
                Err(_) if is_trigram => Self::UnicodeLower(needle_lower),
                Err(_) => Self::AsciiLower(needle_lower),
            }
        } else if is_trigram {
            Self::UnicodeLower(needle_lower)
        } else {
            Self::AsciiLower(needle_lower)
        }
    }

    fn is_match(&self, candidate: &str) -> bool {
        match self {
            Self::ExactStr(needle) => candidate.contains(needle),
            Self::AsciiCaseInsensitive { re, unicode_lower } => {
                if re.is_match(candidate.as_bytes()) {
                    return true;
                }
                if let Some(lower) = unicode_lower
                    && !candidate.is_ascii()
                {
                    return candidate.to_lowercase().contains(lower);
                }
                false
            }
            Self::AsciiLower(needle) => candidate.to_ascii_lowercase().contains(needle),
            Self::UnicodeLower(needle) => candidate.to_lowercase().contains(needle),
        }
    }
}

fn load_small_session_keys(
    connection: &Connection,
    parts: &sql::FilterParts,
) -> Result<Option<Vec<(String, String, String)>>> {
    if parts.session_cheap.clauses.is_empty() {
        return Ok(None);
    }
    let sql = format!(
        "SELECT s.source_node_id, s.agent_name, s.session_id \
         FROM sessions s \
         WHERE s.publication_id IS NULL {} \
         LIMIT ?",
        parts.session_cheap.where_sql()
    );
    let mut params = Vec::with_capacity(parts.session_cheap.params.len() + 1);
    params.extend(parts.session_cheap.params.iter().cloned());
    params.push(Value::Integer((FILE_SMALL_SESSION_SET_LIMIT + 1) as i64));
    let mut stmt = connection.prepare(&sql)?;
    let keys = stmt
        .query_map(params_from_iter(params), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if keys.len() > FILE_SMALL_SESSION_SET_LIMIT {
        return Ok(None);
    }
    Ok(Some(keys))
}

fn build_file_search_result(
    session: SessionHead,
    file: String,
    kind: String,
    count: i64,
    needle_lower: &str,
    needle_utf16_len: usize,
) -> SearchResult {
    let prefix = format!("{kind} ");
    let lower = file.to_lowercase();
    let highlights = lower
        .find(needle_lower)
        .map(|i| {
            let start = prefix.encode_utf16().count() + lower[..i].encode_utf16().count();
            vec![HighlightRange {
                start,
                end: start + needle_utf16_len,
            }]
        })
        .unwrap_or_default();
    SearchResult {
        reference: session.reference.clone(),
        session,
        snippet: format!("{prefix}{file} · {count} events"),
        snippet_highlights: highlights,
        match_type: "file_path".into(),
        message_index: None,
    }
}

pub(super) fn search_files(
    connection: &Connection,
    query: &str,
    options: &SearchOptions,
) -> Result<Vec<SearchResult>> {
    let path = sql::normalize_file(query);
    let limit = options.limit.unwrap_or(50);
    if path.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let mut session_options = options.clone();
    session_options.file = None;
    session_options.file_kind = None;
    let parts = sql::build_parts(connection, &session_options)?;
    if parts.impossible {
        return Ok(Vec::new());
    }
    let small_sessions = load_small_session_keys(connection, &parts)?;
    if small_sessions.as_ref().is_some_and(Vec::is_empty) {
        return Ok(Vec::new());
    }
    let session_filters = parts.into_filters();
    let session_sql = format!(
        "SELECT {HEAD_COLUMNS} FROM sessions s WHERE s.source_node_id=? AND s.agent_name=? AND s.session_id=? AND s.publication_id IS NULL {}",
        session_filters.where_sql()
    );
    let mut session_stmt = connection.prepare(&session_sql)?;
    let mut session_params = Vec::with_capacity(3 + session_filters.params.len());
    session_params.extend([Value::Null, Value::Null, Value::Null]);
    session_params.extend(session_filters.params);

    let needle_lower = path.to_lowercase();
    let needle_utf16_len = path.encode_utf16().count();
    let is_trigram = path.chars().count() >= 3;
    let kind_filter = options.file_kind.as_deref();

    if let Some(session_keys) = small_sessions {
        let matcher = FilePathMatcher::new(path, &needle_lower, is_trigram);
        let mut fa_stmt = if kind_filter.is_some() {
            connection.prepare_cached(
                "SELECT path,kind,count,latest_time FROM session_file_activity \
                 WHERE source_node_id=? AND agent_name=? AND session_id=? AND kind=?",
            )?
        } else {
            connection.prepare_cached(
                "SELECT path,kind,count,latest_time FROM session_file_activity \
                 WHERE source_node_id=? AND agent_name=? AND session_id=?",
            )?
        };
        let mut winners: Vec<FileActivityRow> = Vec::new();
        for (source_node_id, agent_name, session_id) in session_keys {
            let mut rows = if let Some(kind) = kind_filter {
                fa_stmt.query(params![&source_node_id, &agent_name, &session_id, kind])?
            } else {
                fa_stmt.query(params![&source_node_id, &agent_name, &session_id])?
            };
            let mut best: Option<(String, String, i64, f64)> = None;
            while let Some(row) = rows.next()? {
                let candidate_path = row.get_ref(0)?.as_str()?;
                if !matcher.is_match(candidate_path) {
                    continue;
                }
                let count: i64 = row.get(2)?;
                let latest_time: f64 = row.get(3)?;
                let better = match &best {
                    None => true,
                    Some((best_path, _, best_count, best_time)) => {
                        latest_time
                            .total_cmp(best_time)
                            .then_with(|| count.cmp(best_count))
                            .then_with(|| best_path.as_str().cmp(candidate_path))
                            == std::cmp::Ordering::Greater
                    }
                };
                if better {
                    best = Some((candidate_path.to_owned(), row.get(1)?, count, latest_time));
                }
            }
            if let Some((file, kind, count, latest_time)) = best {
                winners.push(FileActivityRow {
                    source_node_id,
                    agent_name,
                    session_id,
                    path: file,
                    kind,
                    count,
                    latest_time,
                });
            }
        }
        winners.sort_unstable_by(|a, b| {
            b.latest_time
                .total_cmp(&a.latest_time)
                .then_with(|| b.count.cmp(&a.count))
                .then_with(|| a.path.cmp(&b.path))
        });
        let mut results = Vec::with_capacity(limit.min(winners.len()));
        for row in winners {
            session_params[0] = Value::Text(row.source_node_id);
            session_params[1] = Value::Text(row.agent_name);
            session_params[2] = Value::Text(row.session_id);
            if let Some(session) = session_stmt
                .query_row(params_from_iter(session_params.iter()), head)
                .optional()?
            {
                results.push(build_file_search_result(
                    session,
                    row.path,
                    row.kind,
                    row.count,
                    &needle_lower,
                    needle_utf16_len,
                ));
                if results.len() >= limit {
                    break;
                }
            }
        }
        return Ok(results);
    }

    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    let mut results: Vec<SearchResult> = Vec::with_capacity(limit.min(64));

    let mut accept = |source_node_id: String,
                      agent_name: String,
                      session_id: String,
                      file: String,
                      kind: String,
                      count: i64|
     -> Result<bool> {
        if !seen.insert((
            source_node_id.clone(),
            agent_name.clone(),
            session_id.clone(),
        )) {
            return Ok(false);
        }
        session_params[0] = Value::Text(source_node_id);
        session_params[1] = Value::Text(agent_name);
        session_params[2] = Value::Text(session_id);
        if let Some(session) = session_stmt
            .query_row(params_from_iter(session_params.iter()), head)
            .optional()?
        {
            results.push(build_file_search_result(
                session,
                file,
                kind,
                count,
                &needle_lower,
                needle_utf16_len,
            ));
            if results.len() >= limit {
                return Ok(true);
            }
        }
        Ok(false)
    };

    let source_node_filter = options
        .query_scope
        .as_ref()
        .and_then(|scope| scope.source_node_id.as_deref());
    let agent_filter = options.agent.as_deref();

    let fts_query = is_trigram.then(|| format!("\"{}\"", path.replace('"', "\"\"")));
    if let Some(fts_query) = fts_query.as_deref() {
        let mut probe_stmt = connection.prepare_cached(
            "SELECT rowid FROM session_file_activity_path_fts WHERE path MATCH ? LIMIT ?",
        )?;
        let rowids: Vec<i64> = probe_stmt
            .query_map(
                params![fts_query, (FILE_FTS_FAST_LIMIT + 1) as i64],
                |row| row.get(0),
            )?
            .collect::<rusqlite::Result<_>>()?;
        if rowids.is_empty() {
            return Ok(Vec::new());
        }
        if rowids.len() <= FILE_FTS_FAST_LIMIT {
            let mut matched_rows = Vec::with_capacity(rowids.len());
            for chunk in rowids.chunks(FILE_ROWID_CHUNK) {
                let placeholders = vec!["?"; chunk.len()].join(",");
                let mut fa_filters = sql::Filters::default();
                fa_filters
                    .clauses
                    .push(format!("fa.rowid IN ({placeholders})"));
                fa_filters
                    .params
                    .extend(chunk.iter().copied().map(Value::Integer));
                if let Some(kind) = kind_filter {
                    fa_filters.text("fa.kind = ?", kind);
                }
                if let Some(agent) = agent_filter {
                    fa_filters.text("fa.agent_name = ?", agent);
                }
                if let Some(node) = source_node_filter {
                    fa_filters.text("fa.source_node_id = ?", node);
                }
                let sql = format!(
                    "SELECT fa.source_node_id,fa.agent_name,fa.session_id,fa.path,fa.kind,fa.count,fa.latest_time \
                     FROM session_file_activity fa WHERE 1=1 {}",
                    fa_filters.where_sql()
                );
                let mut stmt = connection.prepare(&sql)?;
                let mut rows = stmt.query(params_from_iter(fa_filters.params))?;
                while let Some(row) = rows.next()? {
                    matched_rows.push(FileActivityRow {
                        source_node_id: row.get(0)?,
                        agent_name: row.get(1)?,
                        session_id: row.get(2)?,
                        path: row.get(3)?,
                        kind: row.get(4)?,
                        count: row.get(5)?,
                        latest_time: row.get(6)?,
                    });
                }
            }
            matched_rows.sort_unstable_by(|a, b| {
                b.latest_time
                    .total_cmp(&a.latest_time)
                    .then_with(|| b.count.cmp(&a.count))
                    .then_with(|| a.path.cmp(&b.path))
            });
            for row in matched_rows {
                if accept(
                    row.source_node_id,
                    row.agent_name,
                    row.session_id,
                    row.path,
                    row.kind,
                    row.count,
                )? {
                    break;
                }
            }
            return Ok(results);
        }
    }

    let mut fa_filters = sql::Filters::default();
    let has_unicode_case = !path.is_ascii()
        && path
            .chars()
            .any(|c| c.is_alphabetic() && (c.to_lowercase().ne([c]) || c.to_uppercase().ne([c])));
    if !path.is_ascii() {
        fa_filters.clauses.push("fa.path GLOB '*[^ -~]*'".into());
    }
    let uses_fts_subquery = is_trigram && has_unicode_case;
    if uses_fts_subquery {
        fa_filters.text(
            "fa.rowid IN (SELECT rowid FROM session_file_activity_path_fts WHERE path MATCH ?)",
            fts_query.as_deref().unwrap(),
        );
    } else if !path.bytes().any(|b| b.is_ascii_alphabetic()) {
        // SQLite LOWER() only folds ASCII letters, so instr() is exact when none appear in the query.
        fa_filters.text("instr(fa.path, ?) > 0", path);
    } else {
        fa_filters.text(
            "LOWER(fa.path) LIKE ? ESCAPE '\\'",
            &sql::like_pattern(path),
        );
    }
    if let Some(kind) = kind_filter {
        fa_filters.text("fa.kind = ?", kind);
    }
    if let Some(agent) = agent_filter {
        fa_filters.text("fa.agent_name = ?", agent);
    }
    if let Some(node) = source_node_filter {
        fa_filters.text("fa.source_node_id = ?", node);
    }
    let use_latest_index = !uses_fts_subquery && kind_filter.is_none() && agent_filter.is_none();
    let from_clause = if use_latest_index {
        if !path.is_ascii() {
            "FROM session_file_activity fa INDEXED BY idx_file_activity_non_ascii_latest"
        } else {
            "FROM session_file_activity fa INDEXED BY idx_file_activity_latest"
        }
    } else {
        "FROM session_file_activity fa"
    };
    let sql = format!(
        "SELECT fa.source_node_id,fa.agent_name,fa.session_id,fa.path,fa.kind,fa.count \
         {from_clause} WHERE 1=1 {} ORDER BY fa.latest_time DESC,fa.count DESC,fa.path",
        fa_filters.where_sql()
    );
    let mut stmt = connection.prepare(&sql)?;
    let mut rows = stmt.query(params_from_iter(fa_filters.params))?;
    while let Some(row) = rows.next()? {
        if accept(
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get(4)?,
            row.get(5)?,
        )? {
            break;
        }
    }
    Ok(results)
}
