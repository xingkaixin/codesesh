use super::{ProjectScope, QueryScope, SearchOptions, prepare, reader, sql};
use crate::{
    model::{SessionFileActivity, SessionHead},
    wire::{FileActivityResult, activity, head},
};
use anyhow::Result;
use rusqlite::{Connection, Row, params, params_from_iter, types::Value};

const FILE_FTS_FAST_LIMIT: usize = 2000;
const FILE_ROWID_CHUNK: usize = 500;

#[derive(Clone, Debug, Default)]
pub struct FileActivityOptions {
    pub agent: Option<String>,
    pub session_id: Option<String>,
    pub project_kind: Option<String>,
    pub project_key: Option<String>,
    pub project: Option<String>,
    pub project_scope: Option<ProjectScope>,
    pub query_scope: Option<QueryScope>,
    pub path: Option<String>,
    pub kind: Option<String>,
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub limit: Option<usize>,
}

fn has_case_variants(value: &str) -> bool {
    value
        .chars()
        .any(|c| c.is_alphabetic() && (c.to_lowercase().ne([c]) || c.to_uppercase().ne([c])))
}

fn read_activity_row(row: &Row<'_>) -> rusqlite::Result<(SessionFileActivity, SessionHead)> {
    let mut session = reader::head(row)?;
    session.project_identity.key = row.get("file_project_identity_key")?;
    let file = SessionFileActivity {
        reference: session.reference.clone(),
        project_identity_key: row.get("file_project_identity_key")?,
        path: row.get("path")?,
        kind: row.get("kind")?,
        count: row.get::<_, i64>("count")? as usize,
        latest_time: row.get("latest_time")?,
    };
    Ok((file, session))
}

pub fn list_file_activity(
    connection: &Connection,
    options: &FileActivityOptions,
) -> Result<Vec<FileActivityResult>> {
    let limit = options.limit.unwrap_or(50);
    if limit == 0 {
        return Ok(Vec::new());
    }
    let (_, search) = prepare(
        connection,
        "",
        &SearchOptions {
            agent: options.agent.clone(),
            project_scope: options.project_scope.clone(),
            query_scope: options.query_scope.clone(),
            ..Default::default()
        },
    )?;
    let mut filters = sql::build(connection, &search)?;
    match (&options.project_kind, &options.project_key) {
        (Some(kind), Some(key)) => {
            filters.text("s.project_identity_kind = ?", kind);
            filters.text("fa.project_identity_key = ?", key);
        }
        (None, None) => (),
        _ => filters.clauses.push("0".into()),
    }
    if let Some(project) = &options.project {
        filters.clauses.push("(LOWER(fa.project_identity_key) LIKE ? ESCAPE '\\' OR LOWER(s.project_display_name) LIKE ? ESCAPE '\\' OR LOWER(s.directory) LIKE ? ESCAPE '\\')".into());
        filters.params.extend(std::iter::repeat_n(
            Value::Text(sql::like_pattern(project)),
            3,
        ));
    }
    if let Some(session_id) = &options.session_id {
        filters.text("fa.session_id = ?", session_id);
    }
    if let Some(kind) = &options.kind {
        filters.text("fa.kind = ?", kind);
    }
    for (clause, value) in [
        ("fa.latest_time >= ?", options.from),
        ("fa.latest_time <= ?", options.to),
    ] {
        if let Some(value) = value {
            filters.clauses.push(clause.into());
            filters.params.push(value.into());
        }
    }

    let normalized_path = options
        .path
        .as_deref()
        .map(sql::normalize_file)
        .filter(|path| !path.is_empty());
    let mut uses_fts_subquery = false;

    if let Some(path) = normalized_path {
        let is_trigram = path.chars().count() >= 3;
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
                let extra_where = filters.where_sql();
                let mut matched = Vec::with_capacity(rowids.len().min(limit));
                for chunk in rowids.chunks(FILE_ROWID_CHUNK) {
                    let placeholders = vec!["?"; chunk.len()].join(",");
                    let query = format!(
                        "SELECT {},fa.project_identity_key AS file_project_identity_key,fa.path,fa.kind,fa.count,fa.latest_time \
                         FROM session_file_activity fa \
                         JOIN sessions s ON s.source_node_id=fa.source_node_id AND s.agent_name=fa.agent_name AND s.session_id=fa.session_id AND s.publication_id IS NULL \
                         WHERE fa.rowid IN ({placeholders}) {extra_where}",
                        reader::HEAD_COLUMNS
                    );
                    let mut params = Vec::with_capacity(chunk.len() + filters.params.len());
                    params.extend(chunk.iter().copied().map(Value::Integer));
                    params.extend(filters.params.iter().cloned());
                    let mut statement = connection.prepare(&query)?;
                    for row in statement.query_map(params_from_iter(params), read_activity_row)? {
                        matched.push(row?);
                    }
                }
                matched.sort_unstable_by(|(a, _), (b, _)| {
                    b.latest_time
                        .total_cmp(&a.latest_time)
                        .then_with(|| b.count.cmp(&a.count))
                        .then_with(|| a.path.cmp(&b.path))
                });
                matched.truncate(limit);
                return matched
                    .into_iter()
                    .map(|(file, session)| {
                        Ok(FileActivityResult {
                            activity: activity(file)?,
                            session: head(session)?,
                        })
                    })
                    .collect();
            }
        }

        if !path.is_ascii() {
            filters.clauses.push("fa.path GLOB '*[^ -~]*'".into());
        }
        if is_trigram && !path.is_ascii() && has_case_variants(path) {
            filters.text(
                "fa.rowid IN (SELECT rowid FROM session_file_activity_path_fts WHERE path MATCH ?)",
                fts_query.as_deref().unwrap(),
            );
            uses_fts_subquery = true;
        } else if !path.bytes().any(|b| b.is_ascii_alphabetic()) {
            // SQLite LOWER() only folds ASCII letters, so instr() is exact when none appear in the query.
            filters.text("instr(fa.path, ?) > 0", path);
        } else {
            filters.text(
                "LOWER(fa.path) LIKE ? ESCAPE '\\'",
                &sql::like_pattern(path),
            );
        }
    }

    // When no narrow secondary filter restricts fa, walking the time-ordered index directly
    // avoids SQLite picking idx_file_activity_agent_latest for an IN-list and temp-sorting all rows.
    let no_secondary_filter = options.agent.is_none()
        && options.project_key.is_none()
        && options.project.is_none()
        && options.session_id.is_none()
        && options.kind.is_none();
    let from_clause = if no_secondary_filter && !uses_fts_subquery {
        if normalized_path.is_some_and(|path| !path.is_ascii()) {
            "FROM session_file_activity fa INDEXED BY idx_file_activity_non_ascii_latest CROSS JOIN sessions s"
        } else {
            "FROM session_file_activity fa INDEXED BY idx_file_activity_latest CROSS JOIN sessions s"
        }
    } else {
        "FROM session_file_activity fa JOIN sessions s"
    };
    let query = format!(
        "SELECT {},fa.project_identity_key AS file_project_identity_key,fa.path,fa.kind,fa.count,fa.latest_time {from_clause} ON s.source_node_id=fa.source_node_id AND s.agent_name=fa.agent_name AND s.session_id=fa.session_id AND s.publication_id IS NULL WHERE 1=1 {} ORDER BY fa.latest_time DESC,fa.count DESC,fa.path LIMIT ?",
        reader::HEAD_COLUMNS,
        filters.where_sql()
    );
    filters.params.push((limit as i64).into());
    let mut statement = connection.prepare(&query)?;
    statement
        .query_map(params_from_iter(filters.params), read_activity_row)?
        .map(|row| {
            let (file, session) = row?;
            Ok(FileActivityResult {
                activity: activity(file)?,
                session: head(session)?,
            })
        })
        .collect()
}
