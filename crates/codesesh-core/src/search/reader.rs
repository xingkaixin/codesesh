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
        let rows = query_recent_heads(connection, options, limit)?;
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
        "SELECT message_index,role,mode,tool_metadata_json,content_text FROM messages WHERE rowid=?",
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

pub(super) fn search_prepared_heads(
    connection: &Connection,
    query: &str,
    options: &SearchOptions,
) -> Result<Vec<SessionHead>> {
    let query = query.trim();
    let limit = options.limit.unwrap_or(50);
    if query.is_empty() {
        return query_recent_heads(connection, options, limit);
    }
    let matched = cjk::search_candidates(connection, query, options, limit)?;
    Ok(matched.into_iter().map(|entry| entry.session).collect())
}

fn query_recent_heads(
    connection: &Connection,
    options: &SearchOptions,
    limit: usize,
) -> Result<Vec<SessionHead>> {
    let mut filters = sql::build(connection, options)?;
    filters.params.push((limit as i64).into());
    let mut statement = connection.prepare(&format!(
        "SELECT {HEAD_COLUMNS} FROM sessions s WHERE s.publication_id IS NULL {} ORDER BY s.activity_time DESC LIMIT ?",
        filters.where_sql()
    ))?;
    let rows = statement
        .query_map(params_from_iter(filters.params), head)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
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
        let (index, role, mode, tools, text) = message_stmt.query_row([rowid], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                crate::storage::body::unpack(row.get_ref(4)?)?.into_owned(),
            ))
        })?;
        if let Some(hit) = terms.satisfied_match(&text) {
            let kind = if role == "user" {
                "user_message"
            } else if role == "tool"
                || mode.as_deref() == Some("tool")
                || tools.is_some_and(|s| !s.is_empty())
            {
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

pub(super) fn search_files_heads(
    connection: &Connection,
    query: &str,
    options: &SearchOptions,
) -> Result<Vec<SessionHead>> {
    let path = sql::normalize_file(query);
    if path.is_empty() {
        return Ok(Vec::new());
    }
    let mut filters = sql::build(connection, options)?;
    sql::file_filter(&mut filters, path);
    if let Some(kind) = &options.file_kind {
        filters.text("fa.kind = ?", kind);
    }
    let statement = format!(
        "SELECT {HEAD_COLUMNS} FROM (SELECT fa.rowid AS activity_rowid,ROW_NUMBER() OVER (PARTITION BY fa.source_node_id,fa.agent_name,fa.session_id ORDER BY fa.latest_time DESC,fa.count DESC,fa.path) AS session_rank FROM session_file_activity fa JOIN sessions s ON s.source_node_id=fa.source_node_id AND s.agent_name=fa.agent_name AND s.session_id=fa.session_id AND s.publication_id IS NULL WHERE 1=1 {}) ranked JOIN session_file_activity fa ON fa.rowid=ranked.activity_rowid JOIN sessions s ON s.source_node_id=fa.source_node_id AND s.agent_name=fa.agent_name AND s.session_id=fa.session_id WHERE ranked.session_rank=1 ORDER BY fa.latest_time DESC,fa.count DESC,fa.path LIMIT ?",
        filters.where_sql()
    );
    filters
        .params
        .push((options.limit.unwrap_or(50) as i64).into());
    let mut statement = connection.prepare(&statement)?;
    let rows = statement
        .query_map(params_from_iter(filters.params), head)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(super) fn search_files(
    connection: &Connection,
    query: &str,
    options: &SearchOptions,
) -> Result<Vec<SearchResult>> {
    let path = sql::normalize_file(query);
    if path.is_empty() {
        return Ok(Vec::new());
    }
    let mut filters = sql::build(connection, options)?;
    sql::file_filter(&mut filters, path);
    if let Some(kind) = &options.file_kind {
        filters.text("fa.kind = ?", kind);
    }
    let statement = format!(
        "SELECT {HEAD_COLUMNS},fa.path,fa.kind,fa.count FROM (SELECT fa.rowid AS activity_rowid,ROW_NUMBER() OVER (PARTITION BY fa.source_node_id,fa.agent_name,fa.session_id ORDER BY fa.latest_time DESC,fa.count DESC,fa.path) AS session_rank FROM session_file_activity fa JOIN sessions s ON s.source_node_id=fa.source_node_id AND s.agent_name=fa.agent_name AND s.session_id=fa.session_id AND s.publication_id IS NULL WHERE 1=1 {}) ranked JOIN session_file_activity fa ON fa.rowid=ranked.activity_rowid JOIN sessions s ON s.source_node_id=fa.source_node_id AND s.agent_name=fa.agent_name AND s.session_id=fa.session_id WHERE ranked.session_rank=1 ORDER BY fa.latest_time DESC,fa.count DESC,fa.path LIMIT ?",
        filters.where_sql()
    );
    filters
        .params
        .push((options.limit.unwrap_or(50) as i64).into());
    let mut statement = connection.prepare(&statement)?;
    let rows = statement.query_map(params_from_iter(filters.params), |row| {
        Ok((
            head(row)?,
            row.get::<_, String>("path")?,
            row.get::<_, String>("kind")?,
            row.get::<_, i64>("count")?,
        ))
    })?;
    rows.map(|row| {
        let (session, file, kind, count) = row?;
        let prefix = format!("{kind} ");
        let lower = file.to_lowercase();
        let highlights = lower
            .find(&path.to_lowercase())
            .map(|i| {
                let start = prefix.encode_utf16().count() + lower[..i].encode_utf16().count();
                vec![HighlightRange {
                    start,
                    end: start + path.encode_utf16().count(),
                }]
            })
            .unwrap_or_default();
        Ok(SearchResult {
            reference: session.reference.clone(),
            session,
            snippet: format!("{prefix}{file} · {count} events"),
            snippet_highlights: highlights,
            match_type: "file_path".into(),
            message_index: None,
        })
    })
    .collect()
}
