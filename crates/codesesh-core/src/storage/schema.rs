use anyhow::{Result, bail, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::HashSet, path::Path};

fn exists(db: &Connection, name: &str) -> Result<bool> {
    Ok(db
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?",
            [name],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}
fn columns(db: &Connection, table: &str) -> Result<HashSet<String>> {
    let mut query = db.prepare(&format!("PRAGMA table_info(\"{table}\")"))?;
    Ok(query
        .query_map([], |row| row.get(1))?
        .collect::<rusqlite::Result<_>>()?)
}
fn backfill_head_metadata(db: &Connection) -> Result<()> {
    let mut query = db.prepare("SELECT rowid,meta_json FROM sessions")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let rowid: i64 = row.get(0)?;
        let text: Option<String> = row.get(1)?;
        let head = text
            .as_deref()
            .map(serde_json::from_str::<Option<super::snapshot::HeadMetadata>>)
            .transpose()?
            .flatten()
            .unwrap_or_default();
        db.execute(
            "UPDATE sessions SET head_meta_json=? WHERE rowid=?",
            params![serde_json::to_string(&head)?, rowid],
        )?;
    }
    Ok(())
}

fn migrate(
    db: &Connection,
    version: i64,
    progress: &mut dyn FnMut(super::StorageProgress) -> Result<()>,
) -> Result<()> {
    let tables = [
        "cache_meta",
        "source_fingerprints",
        "agent_cache",
        "cache_initialization",
        "pending_reindex",
        "sessions",
        "messages",
        "session_model_cost",
        "session_cost_summary",
        "session_usage_bucket",
        "message_tools",
        "session_file_activity",
        "session_documents",
    ];
    ensure!(
        exists(db, "sessions")? || exists(db, "cached_sessions")?,
        "Unrecognized cache schema {version}"
    );
    db.execute_batch("PRAGMA foreign_keys=OFF; BEGIN IMMEDIATE;")?;
    let result = (|| -> Result<()> {
        let mut query=db.prepare("SELECT type,name FROM sqlite_master WHERE type IN ('view','trigger','index') AND sql IS NOT NULL")?;
        let objects = query
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(query);
        for (kind, name) in objects {
            db.execute_batch(&format!("DROP {} \"{}\"", kind, name.replace('"', "\"\"")))?;
        }
        let mut query=db.prepare("SELECT name FROM sqlite_master WHERE type='table' AND sql LIKE 'CREATE VIRTUAL TABLE%'")?;
        let virtuals = query
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(query);
        for name in virtuals {
            db.execute_batch(&format!("DROP TABLE \"{}\"", name.replace('"', "\"\"")))?;
        }
        let mut saved = Vec::new();
        for table in tables {
            if exists(db, table)? {
                db.execute_batch(&format!("ALTER TABLE {table} RENAME TO migration_{table}"))?;
                saved.push(table);
            }
        }
        db.execute_batch(
            "DROP TABLE IF EXISTS message_locator; DROP TABLE IF EXISTS session_unreconciled_model_usage;",
        )?;
        db.execute_batch(include_str!("schema.sql"))?;
        if !saved.contains(&"sessions") && exists(db, "cached_sessions")? {
            restore_legacy_heads(db)?;
        }
        for table in &saved {
            progress(super::StorageProgress {
                phase: format!("Migrating table {table}"),
                done: 0,
                total: None,
            })?;
            let old = columns(db, &format!("migration_{table}"))?;
            let new = columns(db, table)?;
            let mut common: Vec<_> = old.intersection(&new).cloned().collect();
            common.sort();
            let mut expressions = common
                .iter()
                .map(|name| format!("\"{name}\""))
                .collect::<Vec<_>>();
            if *table == "session_documents" && !old.contains("indexed_message_count") {
                common.push("indexed_message_count".into());
                expressions.push("0".into());
            }
            let names = common
                .iter()
                .map(|name| format!("\"{name}\""))
                .collect::<Vec<_>>()
                .join(",");
            db.execute_batch(&format!(
                "INSERT INTO {table}({names}) SELECT {} FROM migration_{table}",
                expressions.join(",")
            ))?;
        }
        for table in saved.iter().rev() {
            db.execute_batch(&format!("DROP TABLE migration_{table}"))?;
        }
        // A full table migration drops the indexes installed by this patch and resets derived flags.
        db.execute(
            "DELETE FROM cache_meta WHERE key IN ('covering_read_indexes_v1','visible_sessions_index_v1','unmatched_pricing_meta_index_v1','unmatched_pricing_meta_v1','unmatched_pricing_meta_v1_cursor','message_locator_v1','unpriced_bucket_index_v1','model_usage_bucket_index_v1','message_tools_filter_index_v2','file_activity_kind_index_v2','pricing_flags_v1','pricing_flags_v1_cursor','source_fingerprints_v1','file_activity_path_au_trigger_v2','sessions_agent_activity_partial_v1','dead_indexes_retired_v1','sessions_pricing_state_index_v1','file_activity_non_ascii_index_v1','unreconciled_model_usage_v1')",
            [],
        )?;
        super::search_text::reset_index(db)?;
        db.execute_batch("DROP TABLE IF EXISTS cached_sessions; DROP TABLE IF EXISTS project_sessions; DROP TABLE IF EXISTS search_index_publication_entries;")?;
        if version < 22 {
            db.execute_batch("INSERT OR IGNORE INTO pending_reindex SELECT source_node_id,agent_name,session_id FROM sessions; UPDATE session_documents SET content_hash='';")?;
        }
        if version < 14 {
            db.execute_batch("UPDATE session_documents SET indexed_message_count=(SELECT COUNT(*) FROM messages WHERE messages.source_node_id=session_documents.source_node_id AND messages.agent_name=session_documents.agent_name AND messages.session_id=session_documents.session_id)")?;
        }
        progress(super::StorageProgress {
            phase: "Rebuilding cost summaries and indexes".into(),
            done: 0,
            total: None,
        })?;
        db.execute_batch("DELETE FROM session_model_cost; DELETE FROM session_cost_summary; INSERT INTO session_model_cost SELECT source_node_id,agent_name,session_id,model,SUM(COALESCE(cost,0)),SUM(CASE WHEN cost_source='recorded' THEN COALESCE(cost,0) ELSE 0 END) FROM messages WHERE model IS NOT NULL AND model<>'' GROUP BY source_node_id,agent_name,session_id,model;")?;
        let mut query = db.prepare("SELECT source_node_id,agent_name,session_id FROM sessions")?;
        let references = query
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(query);
        for (node, agent, id) in references {
            db.execute(include_str!("cost-summary.sql"), params![node, agent, id])?;
        }
        if version < 35 {
            backfill_head_metadata(db)?;
        }
        if version < 12 {
            backfill_legacy_projections(db, version)?;
        }
        let violations: i64 =
            db.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
                row.get(0)
            })?;
        ensure!(
            violations == 0,
            "Migrated cache has {violations} foreign-key violations"
        );
        db.pragma_update(None, "user_version", super::CACHE_SCHEMA_VERSION)?;
        db.execute(
            "INSERT OR REPLACE INTO cache_meta VALUES('version',?)",
            [super::CACHE_SCHEMA_VERSION.to_string()],
        )?;
        db.execute_batch("COMMIT")?;
        Ok(())
    })();
    if result.is_err() {
        let _ = db.execute_batch("ROLLBACK");
    }
    db.execute_batch("PRAGMA foreign_keys=ON")?;
    result
}

#[cfg(test)]
pub fn ensure(db: &Connection, path: Option<&Path>) -> Result<()> {
    ensure_with_progress(db, path, &mut |_| Ok(()))
}

pub fn ensure_with_progress(
    db: &Connection,
    path: Option<&Path>,
    progress: &mut dyn FnMut(super::StorageProgress) -> Result<()>,
) -> Result<()> {
    let mut version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version == 0 && exists(db, "cache_meta")? {
        version = db
            .query_row(
                "SELECT value FROM cache_meta WHERE key='version'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .and_then(|v| v.parse().ok())
            .unwrap_or_default();
    }
    if version > super::CACHE_SCHEMA_VERSION {
        bail!("Unsupported future cache schema {version}");
    }
    if version == 0 && !exists(db, "sessions")? && !exists(db, "cached_sessions")? {
        db.execute_batch("BEGIN IMMEDIATE")?;
        if let Err(error) = db.execute_batch(include_str!("schema.sql")) {
            let _ = db.execute_batch("ROLLBACK");
            return Err(error.into());
        }
        db.pragma_update(None, "user_version", super::CACHE_SCHEMA_VERSION)?;
        db.execute(
            "INSERT INTO cache_meta VALUES('version',?)",
            [super::CACHE_SCHEMA_VERSION.to_string()],
        )?;
        db.execute_batch("COMMIT")?;
    } else if matches!(version, 36..=42) {
        // Schemas 37-43 upgrade in place below without rebuilding tables.
    } else if version < super::CACHE_SCHEMA_VERSION {
        if let Some(path) = path {
            let backup = path.with_extension(format!(
                "cache-migration-{version}-{}.db",
                chrono::Utc::now().timestamp_millis()
            ));
            let phase = format!("Backing up schema {version} to {}", backup.display());
            progress(super::StorageProgress {
                phase: phase.clone(),
                done: 0,
                total: None,
            })?;
            let partial = backup.with_extension("db.partial");
            let mut destination = Connection::open(&partial)?;
            let copy = rusqlite::backup::Backup::new(db, &mut destination)?;
            let mut busy_since = None;
            loop {
                let step = copy.step(512)?;
                let status = copy.progress();
                progress(super::StorageProgress {
                    phase: phase.clone(),
                    done: (status.pagecount - status.remaining).max(0) as u64,
                    total: Some(status.pagecount.max(0) as u64),
                })?;
                match step {
                    rusqlite::backup::StepResult::Done => break,
                    rusqlite::backup::StepResult::More => busy_since = None,
                    _ => {
                        let started = busy_since.get_or_insert_with(std::time::Instant::now);
                        ensure!(
                            started.elapsed() < std::time::Duration::from_secs(5),
                            "Database backup is busy; stop older CodeSesh processes and retry"
                        );
                        std::thread::sleep(std::time::Duration::from_millis(50));
                    }
                }
            }
            drop(copy);
            destination.close().map_err(|(_, error)| error)?;
            std::fs::rename(&partial, &backup)?;
            progress(super::StorageProgress {
                phase: format!(
                    "Backup complete; upgrading schema {version} to {}",
                    super::CACHE_SCHEMA_VERSION
                ),
                done: 0,
                total: None,
            })?;
        }
        migrate(db, version, progress)?;
        progress(super::StorageProgress {
            phase: "Database schema upgrade complete".into(),
            done: 0,
            total: None,
        })?;
    }
    // Ensure new in-place columns exist before `missing_objects_schema()` can create indexes over them.
    let session_cols = columns(db, "sessions")?;
    for (col, ddl) in [
        ("has_unmatched_pricing_meta", "INTEGER NOT NULL DEFAULT 0"),
        ("has_merged_pricing_models", "INTEGER NOT NULL DEFAULT 0"),
        ("has_head_pricing_inputs", "INTEGER NOT NULL DEFAULT 0"),
        ("rust_pricing_revision", "INTEGER"),
        ("pricing_generation", "TEXT"),
    ] {
        if !session_cols.contains(col) {
            db.execute_batch("BEGIN IMMEDIATE")?;
            let altered = db.execute_batch(&format!("ALTER TABLE sessions ADD COLUMN {col} {ddl}"));
            if altered.is_err() {
                let _ = db.execute_batch("ROLLBACK");
            } else {
                db.execute_batch("COMMIT")?;
            }
            altered?;
        }
    }
    let message_cols = columns(db, "messages")?;
    for (col, ddl) in [("has_tools", "INTEGER"), ("has_non_tool_parts", "INTEGER")] {
        if !message_cols.contains(col) {
            db.execute_batch("BEGIN IMMEDIATE")?;
            let altered = db.execute_batch(&format!("ALTER TABLE messages ADD COLUMN {col} {ddl}"));
            if altered.is_err() {
                let _ = db.execute_batch("ROLLBACK");
            } else {
                db.execute_batch("COMMIT")?;
            }
            altered?;
        }
    }
    if !exists(db, "session_file_activity_path_fts")? {
        db.execute_batch("BEGIN IMMEDIATE")?;
        let repaired = (|| -> Result<()> {
            db.execute_batch(&missing_objects_schema())?;
            db.execute("INSERT INTO session_file_activity_path_fts(session_file_activity_path_fts) VALUES('rebuild')",[])?;
            db.execute_batch("COMMIT")?;
            Ok(())
        })();
        if repaired.is_err() {
            let _ = db.execute_batch("ROLLBACK");
        }
        repaired?;
    }
    db.execute_batch("BEGIN IMMEDIATE")?;
    let result = (|| -> Result<()> {
        // Schema 37 builds versioned summaries for an in-memory fact cache; usage buckets replaced it.
        if columns(db, "session_cost_summary")?.contains("revision") {
            db.execute_batch("ALTER TABLE session_cost_summary DROP COLUMN revision; DELETE FROM cache_meta WHERE key='cost_facts_revision';")?;
        }
        if !exists(db, "session_usage_bucket")?
            || !exists(db, "message_locator")?
            || !exists(db, "source_fingerprints")?
            || !exists(db, "session_unreconciled_model_usage")?
        {
            db.execute_batch(&missing_objects_schema())?;
        }
        let fingerprints_migrated = db
            .query_row(
                "SELECT 1 FROM cache_meta WHERE key='source_fingerprints_v1'",
                [],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if version < 42 || !fingerprints_migrated {
            migrate_source_fingerprints(db)?;
            db.execute(
                "INSERT OR REPLACE INTO cache_meta VALUES('source_fingerprints_v1','1')",
                [],
            )?;
        }
        for (key, sql) in [
            ("covering_read_indexes_v1", include_str!("read-indexes.sql")),
            ("cost_only_publication_v1", ""),
            (
                "duplicate_message_index_v1",
                "DROP INDEX IF EXISTS idx_messages_session",
            ),
            (
                "usage_time_index_retired_v1",
                "DROP INDEX IF EXISTS idx_messages_usage_time",
            ),
            (
                "redundant_indexes_retired_v1",
                "DROP INDEX IF EXISTS idx_sessions_activity; DROP INDEX IF EXISTS idx_file_activity_project_latest;",
            ),
            (
                "visible_sessions_index_v1",
                "CREATE INDEX IF NOT EXISTS idx_sessions_visible ON sessions(source_node_id,agent_name,session_id,publication_id)",
            ),
            (
                "unmatched_pricing_meta_index_v1",
                "CREATE INDEX IF NOT EXISTS idx_sessions_unmatched_pricing_meta ON sessions(has_unmatched_pricing_meta,activity_time) WHERE publication_id IS NULL AND has_unmatched_pricing_meta=1",
            ),
            (
                "message_locator_v1",
                "DELETE FROM message_locator; INSERT OR REPLACE INTO message_locator(message_rowid,session_rowid,message_index) SELECT m.rowid,s.rowid,m.message_index FROM messages m JOIN sessions s ON s.source_node_id=m.source_node_id AND s.agent_name=m.agent_name AND s.session_id=m.session_id;",
            ),
            (
                "unpriced_bucket_index_v1",
                "CREATE INDEX IF NOT EXISTS idx_session_usage_bucket_unpriced ON session_usage_bucket(source_node_id,agent_name,session_id,bucket_start,model,input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,cache_create_tokens) WHERE cost_source='' AND model<>''",
            ),
            (
                "model_usage_bucket_index_v1",
                "CREATE INDEX IF NOT EXISTS idx_session_usage_bucket_model ON session_usage_bucket(model,bucket_start,input_tokens,output_tokens,reasoning_tokens) WHERE model<>''",
            ),
            (
                "message_tools_filter_index_v2",
                "DROP INDEX IF EXISTS idx_message_tools_filter; CREATE INDEX IF NOT EXISTS idx_message_tools_filter ON message_tools(tool_name,source_node_id,agent_name,session_id);",
            ),
            (
                "file_activity_kind_index_v2",
                "DROP INDEX IF EXISTS idx_file_activity_kind; CREATE INDEX IF NOT EXISTS idx_file_activity_kind ON session_file_activity(kind,latest_time DESC,count DESC,path);",
            ),
            (
                "file_activity_path_au_trigger_v2",
                "DROP TRIGGER IF EXISTS session_file_activity_path_au; \
                 CREATE TRIGGER session_file_activity_path_au \
                 AFTER UPDATE OF path ON session_file_activity BEGIN \
                   INSERT INTO session_file_activity_path_fts(session_file_activity_path_fts, rowid, path) \
                   VALUES ('delete', old.rowid, old.path); \
                   INSERT INTO session_file_activity_path_fts(rowid, path) \
                   VALUES (new.rowid, new.path); \
                 END;",
            ),
            (
                "sessions_agent_activity_partial_v1",
                "DROP INDEX IF EXISTS idx_sessions_agent_activity_order; \
                 CREATE INDEX IF NOT EXISTS idx_sessions_agent_activity_order \
                 ON sessions(agent_name,activity_time DESC,session_id) WHERE publication_id IS NULL; \
                 DROP INDEX IF EXISTS idx_sessions_unmatched_pricing_meta; \
                 CREATE INDEX IF NOT EXISTS idx_sessions_unmatched_pricing_meta \
                 ON sessions(has_unmatched_pricing_meta,activity_time) WHERE publication_id IS NULL AND has_unmatched_pricing_meta=1;",
            ),
            (
                "dead_indexes_retired_v1",
                "DROP INDEX IF EXISTS idx_session_documents_state; DROP INDEX IF EXISTS idx_file_activity_path;",
            ),
            (
                "sessions_pricing_state_index_v1",
                "CREATE INDEX IF NOT EXISTS idx_sessions_pricing_state \
                 ON sessions(source_node_id,agent_name,session_id,publication_id,rust_pricing_revision,pricing_generation);",
            ),
            (
                "file_activity_non_ascii_index_v1",
                "CREATE INDEX IF NOT EXISTS idx_file_activity_non_ascii_latest \
                 ON session_file_activity(latest_time DESC,count DESC,path) WHERE path GLOB '*[^ -~]*';",
            ),
            (
                "unreconciled_model_usage_v1",
                "DELETE FROM session_unreconciled_model_usage; \
                 INSERT OR IGNORE INTO session_unreconciled_model_usage(source_node_id,agent_name,session_id) \
                 SELECT s.source_node_id,s.agent_name,s.session_id \
                 FROM sessions s \
                 LEFT JOIN session_cost_summary c \
                   ON c.source_node_id=s.source_node_id AND c.agent_name=s.agent_name AND c.session_id=s.session_id \
                 WHERE s.publication_id IS NULL AND s.model_usage_json IS NOT NULL \
                   AND ( \
                     c.session_id IS NULL \
                     OR c.untimed_input_tokens>0 OR c.untimed_output_tokens>0 OR c.untimed_reasoning_tokens>0 \
                     OR c.untimed_cache_read_tokens>0 OR c.untimed_cache_create_tokens>0 \
                     OR MAX(c.input_tokens,0)<>MAX(s.total_input_tokens,0) \
                     OR (MAX(c.output_tokens,0)<>MAX(s.total_output_tokens,0) AND MAX(c.output_tokens,0)+MAX(c.reasoning_tokens,0)<>MAX(s.total_output_tokens,0)) \
                     OR MAX(c.cache_read_tokens,0)<>MAX(COALESCE(s.total_cache_read_tokens,0),0) \
                     OR MAX(c.cache_create_tokens,0)<>MAX(COALESCE(s.total_cache_create_tokens,0),0) \
                     OR MAX(c.input_tokens,0)+MAX(s.total_output_tokens,0)<>MAX(COALESCE(s.total_tokens,MAX(s.total_input_tokens,0)+MAX(s.total_output_tokens,0)),0) \
                   );",
            ),
            (
                "pi_automated_messages_v1",
                "INSERT OR IGNORE INTO pending_reindex SELECT source_node_id,agent_name,session_id FROM sessions WHERE agent_name='pi'",
            ),
            (
                "codex_exec_decode_migrated_v3",
                "INSERT OR IGNORE INTO pending_reindex SELECT source_node_id,agent_name,session_id FROM sessions WHERE agent_name='codex'",
            ),
            (
                "opencode_subagent_fold_v1",
                "DELETE FROM agent_cache WHERE agent_name IN ('zcode','opencode')",
            ),
            (
                "subagent_tree_v1",
                "DELETE FROM agent_cache WHERE agent_name IN ('codex','zcode','opencode')",
            ),
        ] {
            let present = db
                .query_row("SELECT 1 FROM cache_meta WHERE key=?", [key], |_| Ok(()))
                .optional()?
                .is_some();
            if !present {
                db.execute_batch(sql)?;
                db.execute("INSERT INTO cache_meta VALUES(?,'1')", [key])?;
            }
        }
        db.execute("INSERT INTO cache_meta VALUES('version',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value WHERE value<>excluded.value",params![super::CACHE_SCHEMA_VERSION.to_string()])?;
        if version != super::CACHE_SCHEMA_VERSION {
            db.pragma_update(None, "user_version", super::CACHE_SCHEMA_VERSION)?;
        }
        db.execute_batch("COMMIT")?;
        Ok(())
    })();
    if result.is_err() {
        let _ = db.execute_batch("ROLLBACK");
    }
    result?;
    ensure_unmatched_pricing_meta(db, progress)?;
    ensure_pricing_flags(db, progress)?;
    ensure_usage_buckets(db, progress)?;
    super::search_text::rebuild(db, progress)?;
    super::search_text::ensure_index(db, progress)?;
    super::body::compress_existing(db, progress)?;
    super::body::compress_existing_content_text(db, progress)?;
    if path.is_some() {
        compact(db, COMPACT_MIN_FREE_PAGES, progress)?;
    }
    Ok(())
}

fn missing_objects_schema() -> String {
    include_str!("schema.sql")
        .replace("CREATE TABLE ", "CREATE TABLE IF NOT EXISTS ")
        .replace("CREATE INDEX ", "CREATE INDEX IF NOT EXISTS ")
        .replace(
            "CREATE VIRTUAL TABLE ",
            "CREATE VIRTUAL TABLE IF NOT EXISTS ",
        )
        .replace("CREATE TRIGGER ", "CREATE TRIGGER IF NOT EXISTS ")
        .replace("CREATE VIEW ", "CREATE VIEW IF NOT EXISTS ")
}

fn migrate_source_fingerprints(db: &Connection) -> Result<()> {
    let rows = db
        .prepare("SELECT key,value FROM cache_meta WHERE key LIKE 'rust_source_state:%'")?
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (key, raw) in rows {
        let Some(agent) = key.strip_prefix("rust_source_state:") else {
            continue;
        };
        let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        if let Some(fingerprints) = super::source_fingerprints::extract_inline_fields(&mut value) {
            super::source_fingerprints::insert_all(
                db,
                "source_fingerprints",
                "agent_name",
                agent,
                &fingerprints,
            )?;
            db.execute(
                "UPDATE cache_meta SET value=?1 WHERE key=?2",
                params![super::json::stringify(&value)?, key],
            )?;
        }
    }
    let checkpoints = db
        .prepare("SELECT key,value FROM cache_meta WHERE key LIKE 'rust_sync_checkpoint:%'")?
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (key, raw) in checkpoints {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let cleaned = super::source_fingerprints::strip_checkpoint_delta(&value);
        if matches!(cleaned, std::borrow::Cow::Owned(_)) {
            db.execute(
                "UPDATE cache_meta SET value=?1 WHERE key=?2",
                params![super::json::stringify(cleaned.as_ref())?, key],
            )?;
        }
    }
    Ok(())
}

const USAGE_BUCKETS_KEY: &str = "usage_buckets_v1";
const UNMATCHED_PRICING_META_KEY: &str = "unmatched_pricing_meta_v1";
const UNMATCHED_PRICING_META_CURSOR_KEY: &str = "unmatched_pricing_meta_v1_cursor";
const UNMATCHED_PRICING_META_BATCH: i64 = 500;

fn ensure_unmatched_pricing_meta(
    db: &Connection,
    progress: &mut dyn FnMut(super::StorageProgress) -> Result<()>,
) -> Result<()> {
    let present = db
        .query_row(
            "SELECT 1 FROM cache_meta WHERE key=?",
            [UNMATCHED_PRICING_META_KEY],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if present {
        return Ok(());
    }
    let total: i64 = db.query_row("SELECT COALESCE(MAX(rowid),0) FROM sessions", [], |row| {
        row.get(0)
    })?;
    let mut cursor: i64 = db
        .query_row(
            "SELECT value FROM cache_meta WHERE key=?",
            [UNMATCHED_PRICING_META_CURSOR_KEY],
            |row| row.get::<_, String>(0),
        )
        .optional()?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    while cursor < total {
        progress(super::StorageProgress {
            phase: "Indexing unmatched pricing metadata".into(),
            done: cursor as u64,
            total: Some(total as u64),
        })?;
        db.execute_batch("BEGIN IMMEDIATE")?;
        let result = (|| -> Result<i64> {
            let rows = db
                .prepare_cached(
                    "SELECT rowid,has_unmatched_pricing_meta,
                        CASE WHEN meta_json LIKE '%\"rustPricing\"%'
                              AND (instr(meta_json,'\"cost\":null')>0 OR instr(meta_json,'\"cost\": null')>0)
                             THEN meta_json END
                     FROM sessions WHERE rowid>? ORDER BY rowid LIMIT ?",
                )?
                .query_map(params![cursor, UNMATCHED_PRICING_META_BATCH], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, bool>(1)?,
                        row.get::<_, Option<String>>(2)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let mut last = total;
            for (rowid, current, raw) in rows {
                let desired = super::reprice::has_unmatched_pricing_meta(raw.as_deref());
                if desired != current {
                    db.prepare_cached(
                        "UPDATE sessions SET has_unmatched_pricing_meta=? WHERE rowid=?",
                    )?
                    .execute(params![desired, rowid])?;
                }
                last = rowid;
            }
            db.execute(
                "INSERT INTO cache_meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![UNMATCHED_PRICING_META_CURSOR_KEY, last.to_string()],
            )?;
            Ok(last)
        })();
        match result {
            Ok(last) => {
                db.execute_batch("COMMIT")?;
                cursor = last;
            }
            Err(error) => {
                let _ = db.execute_batch("ROLLBACK");
                return Err(error);
            }
        }
    }
    db.execute(
        "DELETE FROM cache_meta WHERE key=?",
        [UNMATCHED_PRICING_META_CURSOR_KEY],
    )?;
    db.execute(
        "INSERT OR REPLACE INTO cache_meta VALUES(?,'1')",
        [UNMATCHED_PRICING_META_KEY],
    )?;
    Ok(())
}

const PRICING_FLAGS_KEY: &str = "pricing_flags_v1";
const PRICING_FLAGS_CURSOR_KEY: &str = "pricing_flags_v1_cursor";
const PRICING_FLAGS_BATCH: i64 = 500;

fn ensure_pricing_flags(
    db: &Connection,
    progress: &mut dyn FnMut(super::StorageProgress) -> Result<()>,
) -> Result<()> {
    let present = db
        .query_row(
            "SELECT 1 FROM cache_meta WHERE key=?",
            [PRICING_FLAGS_KEY],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if present {
        return Ok(());
    }
    let total: i64 = db.query_row("SELECT COALESCE(MAX(rowid),0) FROM sessions", [], |row| {
        row.get(0)
    })?;
    let mut cursor: i64 = db
        .query_row(
            "SELECT value FROM cache_meta WHERE key=?",
            [PRICING_FLAGS_CURSOR_KEY],
            |row| row.get::<_, String>(0),
        )
        .optional()?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    while cursor < total {
        progress(super::StorageProgress {
            phase: "Indexing session pricing flags".into(),
            done: cursor as u64,
            total: Some(total as u64),
        })?;
        db.execute_batch("BEGIN IMMEDIATE")?;
        let result = (|| -> Result<i64> {
            let rows = db
                .prepare_cached(
                    "SELECT rowid, source_node_id, agent_name, session_id, \
                            has_merged_pricing_models, has_head_pricing_inputs, \
                            CASE WHEN meta_json LIKE '%\"rustPricing\"%' THEN meta_json END \
                     FROM sessions WHERE rowid>? ORDER BY rowid LIMIT ?",
                )?
                .query_map(params![cursor, PRICING_FLAGS_BATCH], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, bool>(4)?,
                        row.get::<_, bool>(5)?,
                        row.get::<_, Option<String>>(6)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let mut msg_models_stmt = db.prepare_cached(
                "SELECT message_index, model FROM messages \
                 WHERE source_node_id=? AND agent_name=? AND session_id=?",
            )?;
            let mut update_stmt = db.prepare_cached(
                "UPDATE sessions SET has_merged_pricing_models=?, has_head_pricing_inputs=? WHERE rowid=?",
            )?;
            let mut last = total;
            for (rowid, node_id, agent_name, session_id, cur_merged, cur_head, raw) in rows {
                let (desired_merged, desired_head) = if let Some(raw) = raw.as_deref()
                    && let Ok(stored) = serde_json::from_str::<super::reprice::StoredPricing>(raw)
                {
                    let head_inputs = stored.state.has_head_pricing_inputs();
                    let merged = if stored.state.messages.is_empty() {
                        false
                    } else {
                        let msg_models: std::collections::HashMap<usize, Option<String>> =
                            msg_models_stmt
                                .query_map(params![node_id, agent_name, session_id], |r| {
                                    Ok((
                                        r.get::<_, i64>(0)? as usize,
                                        r.get::<_, Option<String>>(1)?,
                                    ))
                                })?
                                .collect::<rusqlite::Result<_>>()?;
                        stored.state.messages.iter().any(|(&idx, basis)| {
                            let Some(msg_model) = msg_models.get(&idx) else {
                                return false;
                            };
                            basis.inputs.iter().any(|input| {
                                !super::reprice::pricing_models_match(
                                    input.model.as_deref(),
                                    msg_model.as_deref(),
                                )
                            })
                        })
                    };
                    (merged, head_inputs)
                } else {
                    (false, false)
                };
                if desired_merged != cur_merged || desired_head != cur_head {
                    update_stmt.execute(params![desired_merged, desired_head, rowid])?;
                }
                last = rowid;
            }
            db.execute(
                "INSERT INTO cache_meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![PRICING_FLAGS_CURSOR_KEY, last.to_string()],
            )?;
            Ok(last)
        })();
        match result {
            Ok(last) => {
                db.execute_batch("COMMIT")?;
                cursor = last;
            }
            Err(error) => {
                let _ = db.execute_batch("ROLLBACK");
                return Err(error);
            }
        }
    }
    db.execute(
        "DELETE FROM cache_meta WHERE key=?",
        [PRICING_FLAGS_CURSOR_KEY],
    )?;
    db.execute(
        "INSERT OR REPLACE INTO cache_meta VALUES(?,'1')",
        [PRICING_FLAGS_KEY],
    )?;
    Ok(())
}

fn ensure_usage_buckets(
    db: &Connection,
    progress: &mut dyn FnMut(super::StorageProgress) -> Result<()>,
) -> Result<()> {
    let present = db
        .query_row(
            "SELECT 1 FROM cache_meta WHERE key=?",
            [USAGE_BUCKETS_KEY],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if present {
        return Ok(());
    }
    db.execute_batch("BEGIN IMMEDIATE")?;
    let result = (|| -> Result<()> {
        let references = db
            .prepare("SELECT source_node_id,agent_name,session_id FROM sessions")?
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        db.execute("DELETE FROM session_usage_bucket", [])?;
        for (index, (node, agent, id)) in references.iter().enumerate() {
            if index % 256 == 0 {
                progress(super::StorageProgress {
                    phase: "Building usage buckets".into(),
                    done: index as u64,
                    total: Some(references.len() as u64),
                })?;
            }
            db.prepare_cached(include_str!("usage-buckets.sql"))?
                .execute(params![node, agent, id])?;
        }
        db.execute("INSERT INTO cache_meta VALUES(?,'1')", [USAGE_BUCKETS_KEY])?;
        db.execute_batch("COMMIT")?;
        Ok(())
    })();
    if result.is_err() {
        let _ = db.execute_batch("ROLLBACK");
    }
    result
}

// 64 MB of 4 KB pages; smaller gaps are reused by later writes.
pub(crate) const COMPACT_MIN_FREE_PAGES: i64 = 16 * 1024;

/// Free and total pages when a VACUUM would reclaim at least a quarter of the file.
pub(crate) fn sparse_pages(db: &Connection, min_free_pages: i64) -> Result<Option<(i64, i64)>> {
    let pages: i64 = db.pragma_query_value(None, "page_count", |row| row.get(0))?;
    let free: i64 = db.pragma_query_value(None, "freelist_count", |row| row.get(0))?;
    Ok((free >= min_free_pages && free * 4 >= pages).then_some((free, pages)))
}

fn compact(
    db: &Connection,
    min_free_pages: i64,
    progress: &mut dyn FnMut(super::StorageProgress) -> Result<()>,
) -> Result<()> {
    let Some((free, pages)) = sparse_pages(db, min_free_pages)? else {
        return Ok(());
    };
    progress(super::StorageProgress {
        phase: format!("Compacting database ({free} of {pages} pages unused)"),
        done: 0,
        total: None,
    })?;
    // Compaction needs free disk space for a full copy; the cache stays usable without it.
    if let Err(error) = db.execute_batch("VACUUM") {
        progress(super::StorageProgress {
            phase: format!("Database compaction skipped: {error}"),
            done: 0,
            total: None,
        })?;
    }
    Ok(())
}

fn restore_legacy_heads(db: &Connection) -> Result<()> {
    let mut query=db.prepare("SELECT agent_name,session_id,session_json,meta_json,rowid FROM cached_sessions ORDER BY rowid")?;
    let rows = query
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (agent, id, text, meta, order) in rows {
        let value: serde_json::Value = serde_json::from_str(&text)?;
        let directory = value["directory"].as_str().unwrap_or("");
        let identity = crate::projects::compute_identity(directory);
        let created = value["time_created"].as_f64().unwrap_or(0.0);
        let updated = value["time_updated"].as_f64().unwrap_or(created);
        let stats = &value["stats"];
        db.execute("INSERT INTO sessions(agent_name,session_id,sort_index,title,source_path,directory,project_identity_kind,project_identity_key,project_display_name,time_created,time_updated,activity_time,message_count,total_input_tokens,total_output_tokens,total_cost,meta_json) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",params![agent,id,order,value["title"].as_str().unwrap_or(""),meta.as_ref().and_then(|text|serde_json::from_str::<serde_json::Value>(text).ok()).and_then(|value|value["sourcePath"].as_str().map(str::to_owned)),directory,identity.kind,identity.key,identity.display_name,created,updated,updated,stats["message_count"].as_i64().unwrap_or(0),stats["total_input_tokens"].as_f64().unwrap_or(0.0),stats["total_output_tokens"].as_f64().unwrap_or(0.0),stats["total_cost"].as_f64().unwrap_or(0.0),meta])?;
        db.execute("UPDATE sessions SET parent_agent_name=?,parent_session_id=?,total_cache_read_tokens=?,total_cache_create_tokens=?,cost_source=?,total_tokens=?,model_usage_json=?,smart_tags_json=?,smart_tags_source_updated_at=?,smart_tags_classifier_revision=? WHERE source_node_id=? AND agent_name=? AND session_id=?",params![value["parent_reference"]["agentName"].as_str(),value["parent_reference"]["sessionId"].as_str(),stats["total_cache_read_tokens"].as_f64(),stats["total_cache_create_tokens"].as_f64(),stats["cost_source"].as_str(),stats["total_tokens"].as_f64(),value.get("model_usage").filter(|v|!v.is_null()).map(super::json::stringify).transpose()?,value.get("smart_tags").filter(|v|!v.is_null()).map(super::json::stringify).transpose()?,value["smart_tags_source_updated_at"].as_f64(),value["smart_tags_classifier_revision"].as_str(),"local",agent,id])?;
    }
    Ok(())
}

fn backfill_legacy_projections(db: &Connection, version: i64) -> Result<()> {
    for mut head in super::snapshot::load(db)? {
        let identity = crate::projects::compute_identity(&head.directory);
        head.project_identity = identity;
        let reference = &head.reference;
        db.execute("UPDATE sessions SET project_identity_kind=?,project_identity_key=?,project_display_name=? WHERE source_node_id=? AND agent_name=? AND session_id=?",params![head.project_identity.kind,head.project_identity.key,head.project_identity.display_name,reference.source_node_id,reference.agent_name,reference.session_id])?;
        db.execute("UPDATE session_file_activity SET project_identity_key=? WHERE source_node_id=? AND agent_name=? AND session_id=?",params![head.project_identity.key,reference.source_node_id,reference.agent_name,reference.session_id])?;
        if version >= 11 {
            continue;
        }
        let Some(detail) = super::read::detail(db, head.clone())? else {
            continue;
        };
        let mut query=db.prepare("SELECT message_index,tool_metadata_json FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=? AND tool_metadata_json IS NOT NULL")?;
        let rows = query
            .query_map(
                params![
                    reference.source_node_id,
                    reference.agent_name,
                    reference.session_id
                ],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (index, text) in rows {
            if let Ok(serde_json::Value::Array(tools)) = serde_json::from_str(&text) {
                for tool in tools {
                    if let Some(tool) = tool["tool"]
                        .as_str()
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                    {
                        db.execute(
                            "INSERT OR IGNORE INTO message_tools VALUES(?,?,?,?,?)",
                            params![
                                reference.source_node_id,
                                reference.agent_name,
                                reference.session_id,
                                index,
                                tool.to_lowercase()
                            ],
                        )?;
                    }
                }
            }
        }
        if version < 8 {
            let mut parsed = crate::agents::ParsedSession {
                head: head.clone(),
                detail,
                source: std::path::PathBuf::new(),
            };
            crate::agents::complete_projections(&mut parsed);
            db.execute(
                "DELETE FROM session_file_activity WHERE source_node_id=? AND agent_name=? AND session_id=?",
                params![reference.source_node_id, reference.agent_name, reference.session_id],
            )?;
            for activity in parsed.detail.file_activity {
                db.execute(
                    "INSERT INTO session_file_activity VALUES(?,?,?,?,?,?,?,?)",
                    params![
                        reference.source_node_id,
                        reference.agent_name,
                        reference.session_id,
                        head.project_identity.key,
                        activity.path,
                        activity.kind,
                        activity.count as i64,
                        activity.latest_time
                    ],
                )?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrates_legacy_json_heads_without_losing_metadata() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE cache_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL); INSERT INTO cache_meta VALUES('version','3'); CREATE TABLE cached_sessions(agent_name TEXT,session_id TEXT,session_json TEXT,meta_json TEXT);").unwrap();
        db.execute("INSERT INTO cached_sessions VALUES('codex','legacy',?,?)",params![r#"{"title":"历史记录","directory":"/project","time_created":12,"stats":{"message_count":5,"total_input_tokens":8,"total_output_tokens":3,"total_cost":0.2}}"#,r#"{"sourcePath":"/source.jsonl"}"#]).unwrap();
        ensure(&db, None).unwrap();
        let heads = super::super::snapshot::load(&db).unwrap();
        assert_eq!(heads[0].title, "历史记录");
        assert_eq!(heads[0].stats.message_count, 5);
        assert_eq!(
            db.query_row("SELECT source_path FROM sessions", [], |row| row
                .get::<_, String>(0))
                .unwrap(),
            "/source.jsonl"
        );
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM pending_reindex", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }

    #[test]
    fn rejects_future_schema_without_writing() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA user_version=999").unwrap();
        assert!(ensure(&db, None).is_err());
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM sqlite_master", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
    #[test]
    fn failed_legacy_migration_preserves_rows_and_creates_backup() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("cache.db");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA user_version=3; CREATE TABLE cache_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL); INSERT INTO cache_meta VALUES('version','3'); CREATE TABLE cached_sessions(agent_name TEXT,session_id TEXT,session_json TEXT,meta_json TEXT); INSERT INTO cached_sessions VALUES('codex','broken','not json',NULL)").unwrap();
        assert!(ensure(&db, Some(&path)).is_err());
        assert_eq!(
            db.query_row("SELECT session_json FROM cached_sessions", [], |row| row
                .get::<_, String>(
                0
            ))
            .unwrap(),
            "not json"
        );
        assert_eq!(
            db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            3
        );
        assert!(
            std::fs::read_dir(root.path())
                .unwrap()
                .flatten()
                .any(|entry| entry
                    .file_name()
                    .to_string_lossy()
                    .contains("cache-migration-3-"))
        );
    }

    #[test]
    fn upgrades_existing_cache_in_place_with_model_usage_bucket_index() {
        let db = Connection::open_in_memory().unwrap();
        ensure(&db, None).unwrap();
        db.execute(
            "INSERT INTO sessions(agent_name,session_id,title,directory,project_identity_kind,project_identity_key,project_display_name,time_created,time_updated,activity_time,message_count,total_input_tokens,total_output_tokens,total_cost) VALUES('codex','s1','t','/p','path','/p','p',100,200,200,1,10,5,0.1)",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO session_usage_bucket VALUES(150,'local','codex','s1','claude-opus-4-6','recorded',1,10,5,0,0,0,0.1)",
            [],
        )
        .unwrap();
        db.execute_batch(
            "DROP INDEX idx_session_usage_bucket_model; DELETE FROM cache_meta WHERE key='model_usage_bucket_index_v1';",
        )
        .unwrap();
        let before: Option<String> = db
            .query_row(
                "SELECT name FROM sqlite_master WHERE type='index' AND name='idx_session_usage_bucket_model'",
                [],
                |row| row.get(0),
            )
            .optional()
            .unwrap();
        assert!(before.is_none());

        ensure(&db, None).unwrap();

        let after: Option<String> = db
            .query_row(
                "SELECT name FROM sqlite_master WHERE type='index' AND name='idx_session_usage_bucket_model'",
                [],
                |row| row.get(0),
            )
            .optional()
            .unwrap();
        assert_eq!(after.as_deref(), Some("idx_session_usage_bucket_model"));
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM sessions", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM session_usage_bucket", [], |row| row
                .get::<_, i64>(
                0
            ),)
                .unwrap(),
            1
        );
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM pending_reindex", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        // Running ensure a second time is idempotent.
        ensure(&db, None).unwrap();
    }

    #[test]
    fn upgrades_tool_filter_and_file_activity_kind_indexes_in_place() {
        let db = Connection::open_in_memory().unwrap();
        ensure(&db, None).unwrap();
        db.execute_batch(
            "DROP INDEX idx_message_tools_filter;
             CREATE INDEX idx_message_tools_filter ON message_tools(tool_name, agent_name, session_id);
             DROP INDEX idx_file_activity_kind;
             CREATE INDEX idx_file_activity_kind ON session_file_activity(kind);
             DELETE FROM cache_meta WHERE key IN ('message_tools_filter_index_v2','file_activity_kind_index_v2');",
        )
        .unwrap();

        ensure(&db, None).unwrap();

        let tools_sql: String = db
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='index' AND name='idx_message_tools_filter'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(tools_sql.contains("source_node_id"), "{tools_sql}");
        let kind_sql: String = db
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='index' AND name='idx_file_activity_kind'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(kind_sql.contains("latest_time DESC"), "{kind_sql}");

        let exists_plan: Vec<String> = db
            .prepare(
                "EXPLAIN QUERY PLAN SELECT s.session_id FROM sessions s \
                 WHERE s.publication_id IS NULL \
                   AND EXISTS (SELECT 1 FROM message_tools mt \
                               WHERE mt.tool_name = ? AND mt.source_node_id = s.source_node_id \
                                 AND mt.agent_name = s.agent_name AND mt.session_id = s.session_id) \
                 ORDER BY s.activity_time DESC LIMIT 50",
            )
            .unwrap()
            .query_map(["apply_patch"], |row| row.get(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert!(
            exists_plan
                .iter()
                .any(|line| line.contains("COVERING INDEX idx_message_tools_filter")),
            "{exists_plan:?}"
        );

        let kind_plan: Vec<String> = db
            .prepare(
                "EXPLAIN QUERY PLAN SELECT fa.path FROM session_file_activity fa \
                 JOIN sessions s ON s.source_node_id=fa.source_node_id \
                   AND s.agent_name=fa.agent_name AND s.session_id=fa.session_id \
                   AND s.publication_id IS NULL \
                 WHERE fa.kind = ? \
                 ORDER BY fa.latest_time DESC, fa.count DESC, fa.path LIMIT 50",
            )
            .unwrap()
            .query_map(["read"], |row| row.get(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert!(
            kind_plan
                .iter()
                .any(|line| line.contains("idx_file_activity_kind")),
            "{kind_plan:?}"
        );
        assert!(
            !kind_plan.iter().any(|line| line.contains("TEMP B-TREE")),
            "{kind_plan:?}"
        );

        let detail_plan: Vec<String> = db
            .prepare(
                "EXPLAIN QUERY PLAN SELECT project_identity_key,path,kind,count,latest_time \
                 FROM session_file_activity \
                 WHERE source_node_id=? AND agent_name=? AND session_id=? \
                 ORDER BY +latest_time DESC,path",
            )
            .unwrap()
            .query_map(["local", "codex", "s1"], |row| row.get(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert!(
            detail_plan
                .iter()
                .any(|line| line.contains("sqlite_autoindex_session_file_activity_1")),
            "{detail_plan:?}"
        );
    }

    #[test]
    fn upgrades_schema42_to_schema43_in_place_without_rebuilding_messages() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("cache.db");
        let mut session = super::super::tests::source(root.path(), "v42");
        session.detail.messages.push(serde_json::from_value(serde_json::json!({
            "id": "tool-only",
            "role": "assistant",
            "time_created": 200.0,
            "parts": [{"type": "tool", "tool": "Read", "state": {"status": "completed", "output": "ok"}}]
        })).unwrap());
        session
            .detail
            .file_activity
            .push(crate::model::SessionFileActivity {
                reference: session.head.reference.clone(),
                project_identity_key: session.head.project_identity.key.clone(),
                path: "src/测试.rs".into(),
                kind: "edit".into(),
                count: 1,
                latest_time: 100.0,
            });
        let mut cache = super::super::Cache::open(Some(&path)).unwrap();
        cache.publish(std::slice::from_mut(&mut session)).unwrap();

        // Simulate a v42 database: old indexes/triggers, missing v43 columns & table, user_version=42.
        let db = cache.connection();
        db.execute_batch(
            "DROP INDEX IF EXISTS idx_sessions_pricing_state;
             DROP INDEX IF EXISTS idx_file_activity_non_ascii_latest;
             DROP INDEX IF EXISTS idx_sessions_agent_activity_order;
             CREATE INDEX idx_sessions_agent_activity_order ON sessions(agent_name, activity_time DESC, session_id);
             CREATE INDEX idx_session_documents_state ON session_documents(agent_name, session_id, content_hash, indexed_message_count, detail_version);
             CREATE INDEX idx_file_activity_path ON session_file_activity(path);
             DROP TRIGGER IF EXISTS session_file_activity_path_au;
             CREATE TRIGGER session_file_activity_path_au AFTER UPDATE ON session_file_activity BEGIN
               INSERT INTO session_file_activity_path_fts(session_file_activity_path_fts, rowid, path) VALUES('delete', old.rowid, old.path);
               INSERT INTO session_file_activity_path_fts(rowid, path) VALUES(new.rowid, new.path);
             END;
             DROP TRIGGER IF EXISTS session_unreconciled_s_ai;
             DROP TRIGGER IF EXISTS session_unreconciled_s_au;
             DROP TRIGGER IF EXISTS session_unreconciled_c_ai;
             DROP TRIGGER IF EXISTS session_unreconciled_c_au;
             DROP TRIGGER IF EXISTS session_unreconciled_c_ad;
             DROP TABLE IF EXISTS session_unreconciled_model_usage;
             ALTER TABLE sessions DROP COLUMN rust_pricing_revision;
             ALTER TABLE sessions DROP COLUMN pricing_generation;
             ALTER TABLE messages DROP COLUMN has_tools;
             ALTER TABLE messages DROP COLUMN has_non_tool_parts;
             UPDATE sessions SET meta_json = json_set(meta_json, '$.rustPricingRevision', 7);
             UPDATE messages SET tool_metadata_json = '[{\"type\":\"tool\",\"tool\":\"Read\"}]' WHERE message_index = 1;
             DELETE FROM cache_meta WHERE key IN (
               'file_activity_path_au_trigger_v2',
               'sessions_agent_activity_partial_v1',
               'dead_indexes_retired_v1',
               'sessions_pricing_state_index_v1',
               'file_activity_non_ascii_index_v1',
               'unreconciled_model_usage_v1'
             );
             PRAGMA user_version = 42;
             UPDATE cache_meta SET value = '42' WHERE key = 'version';
             CREATE TRIGGER reject_messages_delete BEFORE DELETE ON messages BEGIN
               SELECT RAISE(ABORT, 'v42->v43 must not rebuild messages');
             END;",
        )
        .unwrap();

        ensure(db, Some(&path)).unwrap();
        db.execute_batch("DROP TRIGGER reject_messages_delete")
            .unwrap();

        assert_eq!(
            db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            super::super::CACHE_SCHEMA_VERSION
        );
        let dead_indexes: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name IN ('idx_session_documents_state','idx_file_activity_path')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(dead_indexes, 0);
        let trigger_sql: String = db
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='trigger' AND name='session_file_activity_path_au'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(trigger_sql.contains("UPDATE OF path"), "{trigger_sql}");
        let agent_idx_sql: String = db
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='index' AND name='idx_sessions_agent_activity_order'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(
            agent_idx_sql.contains("WHERE publication_id IS NULL"),
            "{agent_idx_sql}"
        );

        // Legacy NULL rows keep full parity via fallbacks.
        assert_eq!(
            super::super::read::session_cost_revision(db, &session.head.reference).unwrap(),
            7
        );
        let window = crate::search::load_session_window(
            db,
            &session.head.reference,
            &crate::search::SessionWindowRequest {
                offset: 0,
                limit: Some(10),
                role: None,
                include_tools: false,
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(window.matched_messages, 1);
        assert_eq!(window.messages[0].index, 0);

        // Updating file activity count/time must not fire the FTS path trigger.
        let before_fts_changes = db.total_changes();
        db.execute(
            "UPDATE session_file_activity SET count = 9, latest_time = 999.0 WHERE path = 'src/测试.rs'",
            [],
        )
        .unwrap();
        assert_eq!(db.total_changes() - before_fts_changes, 1);

        // Newly written rows populate v43 scalar columns and omit tool_metadata_json.
        let mut fresh = super::super::tests::source(root.path(), "v43");
        fresh.detail.messages.push(serde_json::from_value(serde_json::json!({
            "id": "tool-only-v43",
            "role": "assistant",
            "time_created": 300.0,
            "parts": [{"type": "tool", "tool": "Bash", "state": {"status": "completed", "output": "ok"}}]
        })).unwrap());
        cache.publish(std::slice::from_mut(&mut fresh)).unwrap();
        let (has_tools, has_non_tool, legacy_meta): (Option<i64>, Option<i64>, Option<String>) =
            cache
                .connection()
                .query_row(
                    "SELECT has_tools, has_non_tool_parts, tool_metadata_json FROM messages WHERE session_id=? AND message_index=1",
                    [&fresh.head.reference.session_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .unwrap();
        assert_eq!(
            (has_tools, has_non_tool, legacy_meta),
            (Some(1), Some(0), None)
        );
    }
}
