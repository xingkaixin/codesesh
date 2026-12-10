pub(crate) mod body;
mod cursor;
mod facts;
mod hub;
mod json;
mod json_index;
mod legacy_parts;
mod memory;
mod message_reuse;
mod read;
mod reprice;
pub(crate) use reprice::{StoredPricing, reprice_session};
mod schema;
pub(crate) use schema::{COMPACT_MIN_FREE_PAGES, sparse_pages};
mod search_text;
mod snapshot;
pub(crate) mod source_fingerprints;
use crate::{
    agents::ParsedSession,
    model::{CostSource, Role, SessionDetail, SessionHead, SessionReference},
};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use std::{path::Path, sync::Arc};

pub(crate) const CACHE_SCHEMA_VERSION: i64 = 42;
// Bound WAL retention after burst writes while keeping headroom above SQLite's ~4 MiB auto-checkpoint cycle.
pub(crate) const WAL_JOURNAL_SIZE_LIMIT: i64 = 8 * 1024 * 1024;

pub struct StorageProgress {
    pub phase: String,
    pub done: u64,
    pub total: Option<u64>,
}

pub(crate) use read::detail as detail_from_connection;
#[cfg(test)]
pub(crate) use read::detail_with_cursor;
pub use read::{
    DetailEtagInputs, RawMessage, RawMessageParts, cursor_message_count, visit_detail_message_page,
    visit_detail_message_page_raw,
};
pub use snapshot::load as snapshot_from_connection;

pub fn analytics_revision_from_connection(connection: &Connection) -> Result<i64> {
    Ok(connection.query_row(
        "SELECT CAST(COALESCE((SELECT value FROM cache_meta WHERE key='analytics_revision'), '0') AS INTEGER)",
        [],
        |row| row.get::<_, i64>(0),
    )?)
}
pub fn head_from_connection(
    connection: &Connection,
    reference: &SessionReference,
) -> Result<Option<SessionHead>> {
    Ok(connection
        .query_row(
            &format!("SELECT {} FROM sessions WHERE source_node_id=? AND agent_name=? AND session_id=? AND publication_id IS NULL", snapshot::HEAD_COLUMNS),
            params![reference.source_node_id,reference.agent_name,reference.session_id],
            snapshot::head,
        )
        .optional()?)
}

pub struct Cache {
    connection: Connection,
    snapshot_data_version: std::cell::Cell<Option<i64>>,
    reclaim_connection: std::cell::Cell<bool>,
    synchronous_normal: bool,
    worker_leases: std::collections::HashMap<String, (String, std::time::Instant)>,
}

impl Cache {
    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    pub(crate) fn set_synchronous_normal(&mut self) -> Result<()> {
        self.connection.execute_batch("PRAGMA synchronous=NORMAL")?;
        self.synchronous_normal = true;
        Ok(())
    }

    pub fn snapshot(&self) -> Result<Vec<SessionHead>> {
        let transaction = self.connection.unchecked_transaction()?;
        let heads = snapshot::load(&transaction)?;
        let version = transaction.pragma_query_value(None, "data_version", |row| row.get(0))?;
        transaction.commit()?;
        self.snapshot_data_version.set(Some(version));
        Ok(heads)
    }

    pub(crate) fn refresh_snapshot(
        &self,
        previous: &[Arc<SessionHead>],
        changed: &[SessionReference],
    ) -> Result<Vec<Arc<SessionHead>>> {
        let transaction = self.connection.unchecked_transaction()?;
        let references = {
            let mut query = transaction.prepare(
                "SELECT agent_name,session_id,source_node_id FROM sessions WHERE publication_id IS NULL ORDER BY activity_time DESC,agent_name,session_id",
            )?;
            query
                .query_map([], |row| {
                    Ok(SessionReference {
                        source_node_id: row.get(2)?,
                        agent_name: row.get(0)?,
                        session_id: row.get(1)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let version = transaction.pragma_query_value(None, "data_version", |row| row.get(0))?;
        let heads = if self.snapshot_data_version.get() != Some(version) {
            // Another connection may have changed headers outside this publication.
            snapshot::load(&transaction)?
                .into_iter()
                .map(Arc::new)
                .collect()
        } else {
            let previous: std::collections::HashMap<_, _> = previous
                .iter()
                .map(|head| (&head.reference, head))
                .collect();
            let changed: std::collections::HashSet<_> = changed.iter().collect();
            let to_load: Vec<_> = references
                .iter()
                .filter(|reference| {
                    changed.contains(*reference) || !previous.contains_key(*reference)
                })
                .collect();
            let mut loaded = snapshot::load_many(&transaction, &to_load)?;
            references
                .into_iter()
                .map(|reference| {
                    if !changed.contains(&reference)
                        && let Some(head) = previous.get(&reference)
                    {
                        return Ok(Arc::clone(head));
                    }
                    loaded
                        .remove(&reference)
                        .ok_or_else(|| anyhow::anyhow!("published session is missing"))
                })
                .collect::<Result<Vec<_>>>()?
        };
        transaction.commit()?;
        self.snapshot_data_version.set(Some(version));
        Ok(heads)
    }

    #[cfg(test)]
    pub(crate) fn agent_snapshot(&self, agent: &str) -> Result<Vec<SessionHead>> {
        self.source_agent_snapshot(crate::model::LOCAL_SOURCE_NODE_ID, agent)
    }

    pub(crate) fn source_agent_snapshot(
        &self,
        node: &str,
        agent: &str,
    ) -> Result<Vec<SessionHead>> {
        let mut query = self.connection.prepare(&format!("SELECT {} FROM sessions WHERE publication_id IS NULL AND source_node_id=? AND agent_name=? ORDER BY activity_time DESC,session_id", snapshot::HEAD_COLUMNS))?;
        Ok(query
            .query_map([node, agent], snapshot::head)?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub(crate) fn source_agent_restore_rows(
        &self,
        node: &str,
        agent: &str,
    ) -> Result<Vec<(SessionHead, Option<String>, bool)>> {
        let mut query = self.connection.prepare(&format!(
            "SELECT {},source_path,COALESCE(json_extract(meta_json,'$.rustPricing.version')=1,0) FROM sessions WHERE publication_id IS NULL AND source_node_id=? AND agent_name=? ORDER BY activity_time DESC,session_id",
            snapshot::HEAD_COLUMNS
        ))?;
        Ok(query
            .query_map([node, agent], |row| {
                Ok((
                    snapshot::head(row)?,
                    row.get(snapshot::HEAD_COLUMN_COUNT)?,
                    row.get(snapshot::HEAD_COLUMN_COUNT + 1)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn head(&self, reference: &SessionReference) -> Result<Option<SessionHead>> {
        Ok(self.connection.query_row(&format!("SELECT {} FROM sessions WHERE source_node_id=? AND agent_name=? AND session_id=? AND publication_id IS NULL", snapshot::HEAD_COLUMNS),params![reference.source_node_id,reference.agent_name,reference.session_id],snapshot::head).optional()?)
    }

    pub fn has_sessions(&self) -> Result<bool> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE publication_id IS NULL)",
            [],
            |row| row.get::<_, bool>(0),
        )?)
    }

    pub fn search(
        &self,
        query: &str,
        options: &crate::search::SearchOptions,
    ) -> Result<Vec<crate::search::SearchResult>> {
        crate::search::execute(&self.connection, query, options)
    }

    pub fn list_file_activity(
        &self,
        options: &crate::search::FileActivityOptions,
    ) -> Result<Vec<crate::wire::FileActivityResult>> {
        crate::search::list_file_activity(&self.connection, options)
    }

    pub fn open_read_only(path: &Path) -> Result<Self> {
        let connection =
            Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch("PRAGMA query_only=ON;")?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        anyhow::ensure!(
            version == CACHE_SCHEMA_VERSION,
            "Read-only cache requires schema {CACHE_SCHEMA_VERSION}, found {version}"
        );
        Ok(Self {
            connection,
            snapshot_data_version: std::cell::Cell::new(None),
            reclaim_connection: std::cell::Cell::new(false),
            synchronous_normal: false,
            worker_leases: Default::default(),
        })
    }

    pub fn detail(&self, head: SessionHead) -> Result<Option<SessionDetail>> {
        read::detail(&self.connection, head)
    }

    pub fn open(path: Option<&Path>) -> Result<Self> {
        Self::open_with_progress(path, |_| Ok(()))
    }

    pub fn open_with_progress(
        path: Option<&Path>,
        mut progress: impl FnMut(StorageProgress) -> Result<()>,
    ) -> Result<Self> {
        let connection = match path {
            Some(path) => {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                Connection::open(path)?
            }
            None => Connection::open_in_memory()?,
        };
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch(&format!(
            "PRAGMA foreign_keys=ON; PRAGMA temp_store=FILE; PRAGMA journal_size_limit={WAL_JOURNAL_SIZE_LIMIT};"
        ))?;
        schema::ensure_with_progress(&connection, path, &mut progress)?;
        connection.execute_batch("PRAGMA journal_mode=WAL; PRAGMA cache_size=-16384")?;
        // Startup migration or repair may have populated FTS before writes are tracked.
        let reclaim_connection = std::cell::Cell::new(connection.total_changes() > 0);
        Ok(Self {
            connection,
            snapshot_data_version: std::cell::Cell::new(None),
            reclaim_connection,
            synchronous_normal: false,
            worker_leases: Default::default(),
        })
    }

    pub fn publish(&mut self, sessions: &mut [ParsedSession]) -> Result<()> {
        self.apply(sessions, &[])
    }

    pub(crate) fn apply(
        &mut self,
        sessions: &mut [ParsedSession],
        removed: &[SessionReference],
    ) -> Result<()> {
        self.apply_with_recovery(sessions, removed, None, None)
    }

    pub(crate) fn apply_checkpoint(
        &mut self,
        sessions: &mut [ParsedSession],
        removed: &[SessionReference],
        agent: &str,
        checkpoint: &Option<serde_json::Value>,
        complete: bool,
    ) -> Result<()> {
        self.apply_with_recovery(sessions, removed, Some((agent, checkpoint, complete)), None)
    }

    fn apply_with_recovery(
        &mut self,
        sessions: &mut [ParsedSession],
        removed: &[SessionReference],
        checkpoint: Option<(&str, &Option<serde_json::Value>, bool)>,
        index: Option<&json_index::Publication<'_>>,
    ) -> Result<()> {
        let result = self.apply_inner(sessions, removed, checkpoint, index);
        let fts_corrupt=result.as_ref().err().and_then(|error|error.downcast_ref::<rusqlite::Error>()).is_some_and(|error|matches!(error,rusqlite::Error::SqliteFailure(code,_) if code.extended_code==rusqlite::ffi::SQLITE_CORRUPT_VTAB));
        if fts_corrupt {
            self.rebuild_search_indexes()?;
            self.apply_inner(sessions, removed, checkpoint, index)
        } else {
            result
        }
    }

    fn apply_inner(
        &mut self,
        sessions: &mut [ParsedSession],
        removed: &[SessionReference],
        checkpoint: Option<(&str, &Option<serde_json::Value>, bool)>,
        index: Option<&json_index::Publication<'_>>,
    ) -> Result<()> {
        let transaction = self.connection.transaction()?;
        let cursors = Self::write_sessions(
            &transaction,
            sessions,
            removed,
            checkpoint,
            index,
            &self.reclaim_connection,
        )?;
        transaction.commit()?;
        for (session, cursor) in sessions.iter_mut().zip(cursors) {
            session.detail.message_cursor = Some(cursor);
            session.detail.message_update = Some(crate::model::MessageUpdate::Reset);
        }
        Ok(())
    }

    fn write_sessions(
        transaction: &rusqlite::Transaction<'_>,
        sessions: &[ParsedSession],
        removed: &[SessionReference],
        checkpoint: Option<(&str, &Option<serde_json::Value>, bool)>,
        index: Option<&json_index::Publication<'_>>,
        reclaim_connection: &std::cell::Cell<bool>,
    ) -> Result<Vec<String>> {
        let profile = std::env::var_os("CODESESH_PROFILE_SCAN").is_some();
        let mut message_time = std::time::Duration::ZERO;
        let mut document_time = std::time::Duration::ZERO;
        let mut facts_time = std::time::Duration::ZERO;
        if let Some(index) = index {
            index.validate(transaction)?;
        }
        for reference in removed {
            search_text::forget(transaction, reference, 0..i64::MAX)?;
            search_text::forget_title(transaction, reference)?;
            for table in ["pending_reindex", "session_documents", "sessions"] {
                transaction.execute(
                    &format!("DELETE FROM {table} WHERE source_node_id=? AND agent_name=? AND session_id=?"),
                    params![reference.source_node_id,reference.agent_name,reference.session_id],
                )?;
            }
        }
        let mut cursors = Vec::with_capacity(sessions.len());
        for (order, session) in sessions.iter().enumerate() {
            let head = &session.head;
            let reference = &head.reference;
            anyhow::ensure!(
                head.parent_reference
                    .as_ref()
                    .is_none_or(|parent| parent.source_node_id == reference.source_node_id),
                "Parent session must belong to the same source node"
            );
            let file_meta = if reference.source_node_id == crate::model::LOCAL_SOURCE_NODE_ID {
                std::fs::metadata(&session.source).ok()
            } else {
                None
            };
            let modified = file_meta
                .as_ref()
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs_f64() * 1000.0);
            let fingerprint = json::stringify(&serde_json::json!([
                crate::agents::parser_version(&reference.agent_name),
                modified,
                file_meta.as_ref().map(|meta| meta.len())
            ]))?;
            let mut metadata = serde_json::json!({"sourcePath":session.source.to_string_lossy(),"sourceFingerprint":fingerprint,"parserVersion":crate::agents::parser_version(&reference.agent_name)});
            let head_metadata = snapshot::HeadMetadata::encode(head)?;
            let pricing_state = reprice::state(session);
            let has_unmatched_pricing_meta = pricing_state.has_unmatched_head_input();
            let has_merged_pricing_models =
                pricing_state.has_merged_pricing_models(&session.detail.messages);
            let has_head_pricing_inputs = pricing_state.has_head_pricing_inputs();
            if let Some(generation) = pricing_state.generation {
                reprice::invalidate_other_generation(transaction, generation)?;
            }
            metadata["rustPricing"] = serde_json::to_value(&pricing_state)?;
            let detail_version = json::stringify(&serde_json::json!([
                "session-detail-v1",
                fingerprint,
                [[
                    "parserVersion",
                    crate::agents::parser_version(&reference.agent_name)
                ]]
            ]))?;
            transaction.execute(
                "DELETE FROM session_documents WHERE source_node_id=? AND agent_name=? AND session_id=?",
                params![reference.source_node_id,reference.agent_name,reference.session_id],
            )?;
            let retained = message_reuse::stored_digests(transaction, reference)?;
            if retained.is_empty() {
                search_text::forget(transaction, reference, 0..i64::MAX)?;
                search_text::forget_title(transaction, reference)?;
                transaction.execute(
                    "DELETE FROM sessions WHERE source_node_id=? AND agent_name=? AND session_id=?",
                    params![
                        reference.source_node_id,
                        reference.agent_name,
                        reference.session_id
                    ],
                )?;
            } else {
                for table in [
                    "session_model_cost",
                    "session_cost_summary",
                    "session_file_activity",
                ] {
                    transaction.execute(
                        &format!("DELETE FROM {table} WHERE source_node_id=? AND agent_name=? AND session_id=?"),
                        params![reference.source_node_id, reference.agent_name, reference.session_id],
                    )?;
                }
                let count = session.detail.messages.len() as i64;
                search_text::forget(transaction, reference, count..i64::MAX)?;
                transaction.execute(
                    "DELETE FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index>=?",
                    params![reference.source_node_id, reference.agent_name, reference.session_id, session.detail.messages.len() as i64],
                )?;
            }
            // Upsert all session columns in one statement so the 29-column idx_sessions_heads index is updated once.
            transaction
                .prepare_cached(
                    "INSERT INTO sessions(\
                     source_node_id,agent_name,session_id,sort_index,title,source_path,directory,\
                     parent_agent_name,parent_session_id,project_identity_kind,project_identity_key,\
                     project_display_name,project_identity_resolver_revision,project_identity_input_signature,\
                     time_created,time_updated,activity_time,message_count,total_input_tokens,\
                     total_output_tokens,total_cache_read_tokens,total_cache_create_tokens,total_cost,\
                     cost_source,total_tokens,model_usage_json,smart_tags_json,\
                     smart_tags_source_updated_at,smart_tags_classifier_revision,meta_json,head_meta_json,\
                     has_unmatched_pricing_meta,has_merged_pricing_models,has_head_pricing_inputs\
                     ) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) \
                     ON CONFLICT(source_node_id,agent_name,session_id) DO UPDATE SET \
                     sort_index=excluded.sort_index,title=excluded.title,source_path=excluded.source_path,\
                     directory=excluded.directory,parent_agent_name=excluded.parent_agent_name,\
                     parent_session_id=excluded.parent_session_id,\
                     project_identity_kind=excluded.project_identity_kind,\
                     project_identity_key=excluded.project_identity_key,\
                     project_display_name=excluded.project_display_name,\
                     project_identity_resolver_revision=excluded.project_identity_resolver_revision,\
                     project_identity_input_signature=excluded.project_identity_input_signature,\
                     time_created=excluded.time_created,time_updated=excluded.time_updated,\
                     activity_time=excluded.activity_time,message_count=excluded.message_count,\
                     total_input_tokens=excluded.total_input_tokens,\
                     total_output_tokens=excluded.total_output_tokens,\
                     total_cache_read_tokens=excluded.total_cache_read_tokens,\
                     total_cache_create_tokens=excluded.total_cache_create_tokens,\
                     total_cost=excluded.total_cost,cost_source=excluded.cost_source,\
                     total_tokens=excluded.total_tokens,model_usage_json=excluded.model_usage_json,\
                     smart_tags_json=excluded.smart_tags_json,\
                     smart_tags_source_updated_at=excluded.smart_tags_source_updated_at,\
                     smart_tags_classifier_revision=excluded.smart_tags_classifier_revision,\
                     meta_json=excluded.meta_json,head_meta_json=excluded.head_meta_json,\
                     has_unmatched_pricing_meta=excluded.has_unmatched_pricing_meta,\
                     has_merged_pricing_models=excluded.has_merged_pricing_models,\
                     has_head_pricing_inputs=excluded.has_head_pricing_inputs,publication_id=NULL",
                )?
                .execute(params![
                    reference.source_node_id,
                    reference.agent_name,
                    reference.session_id,
                    order as i64,
                    head.title,
                    session.source.to_string_lossy(),
                    head.directory,
                    head.parent_reference.as_ref().map(|parent| &parent.agent_name),
                    head.parent_reference.as_ref().map(|parent| &parent.session_id),
                    head.project_identity.kind,
                    head.project_identity.key,
                    head.project_identity.display_name,
                    head.project_identity_resolver_revision,
                    head.project_identity_input_signature,
                    head.time_created,
                    head.time_updated,
                    head.time_updated,
                    head.stats.message_count as i64,
                    head.stats.total_input_tokens,
                    head.stats.total_output_tokens,
                    head.stats.total_cache_read_tokens,
                    head.stats.total_cache_create_tokens,
                    head.stats.total_cost,
                    head.stats.cost_source.as_ref().map(CostSource::as_str),
                    head.stats.total_tokens,
                    head.model_usage.as_ref().map(json::stringify).transpose()?,
                    serde_json::to_string(&head.smart_tags)?,
                    head.smart_tags_source_updated_at,
                    head.smart_tags_classifier_revision,
                    json::stringify(&metadata)?,
                    head_metadata,
                    has_unmatched_pricing_meta,
                    has_merged_pricing_models,
                    has_head_pricing_inputs,
                ])?;
            search_text::index_title_for_reference(transaction, reference, &head.title)?;
            let message_started = std::time::Instant::now();
            let mut digest = cursor::initial(reference);
            let mut indexed_bytes = 0;
            for (index, message) in session.detail.messages.iter().enumerate() {
                let normalized;
                let message = if message.id.is_empty() {
                    let mut copy = message.clone();
                    copy.id = format!("{}:{index}", reference.session_id);
                    normalized = copy;
                    &normalized
                } else {
                    message
                };
                let parts = json::message_parts(head, &message.parts)?;
                let tokens = message
                    .tokens
                    .as_ref()
                    .map(|tokens| json::tokens(&reference.agent_name, tokens))
                    .transpose()?;
                digest = cursor::advance(&digest, message, &parts, tokens.as_deref(), 1)?;
                if retained.get(&(index as i64)) == Some(&digest) {
                    continue;
                }
                let content = search_text::message_text(message);
                if !retained.is_empty() {
                    let index = index as i64;
                    search_text::forget(transaction, reference, index..index + 1)?;
                    transaction.prepare_cached("DELETE FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index=?")?.execute(
                        params![reference.source_node_id, reference.agent_name, reference.session_id, index],
                    )?;
                }
                transaction.prepare_cached("INSERT INTO messages(source_node_id,agent_name,session_id,message_index,message_id,role,time_created,time_completed,agent,mode,model,provider,tokens_json,cost,cost_source,parts_json,parts_format_version,content_chain_digest,subagent_id,nickname,automated,content_text,tool_metadata_json) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,1,?,?,?,?,?,?)")?.execute(
                    params![reference.source_node_id,reference.agent_name,reference.session_id,index as i64,message.id,role_name(&message.role),message.time_created,message.time_completed,message.agent,message.mode,message.model,message.provider,tokens,message.cost,message.cost_source.as_ref().map(CostSource::as_str),body::pack(&parts)?,digest,message.subagent_id,message.nickname,message.automated.unwrap_or(false),body::pack(&content)?,facts::tool_metadata(message)?])?;
                search_text::index(transaction, transaction.last_insert_rowid(), &content)?;
                indexed_bytes += content.len() as i64;
            }
            message_time += message_started.elapsed();
            let document_started = std::time::Instant::now();
            memory::note_document_size(indexed_bytes, reclaim_connection);
            transaction.execute("INSERT INTO session_documents(source_node_id,agent_name,session_id,title,content_hash,indexed_message_count,indexed_at,detail_version) VALUES(?,?,?,?,?,?,?,?)", params![reference.source_node_id,reference.agent_name,reference.session_id,session.detail.head.title,facts::content_hash(head)?,session.detail.messages.len() as i64,chrono::Utc::now().timestamp_millis(),detail_version])?;
            document_time += document_started.elapsed();
            let facts_started = std::time::Instant::now();
            for activity in &session.detail.file_activity {
                transaction.execute("INSERT INTO session_file_activity(source_node_id,agent_name,session_id,project_identity_key,path,kind,count,latest_time) VALUES(?,?,?,?,?,?,?,?)",params![reference.source_node_id,reference.agent_name,reference.session_id,activity.project_identity_key,activity.path,activity.kind,activity.count as i64,activity.latest_time])?;
            }
            facts::write(transaction, reference, &session.detail.messages)?;
            transaction.execute(
                "DELETE FROM pending_reindex WHERE source_node_id=? AND agent_name=? AND session_id=?",
                params![reference.source_node_id,reference.agent_name,reference.session_id],
            )?;
            facts_time += facts_started.elapsed();
            cursors.push(cursor::encode(session.detail.messages.len(), &digest)?);
        }
        if let Some((agent, checkpoint, complete)) = checkpoint {
            if let Some(checkpoint) = checkpoint.as_ref() {
                if let Some(state) = checkpoint.get("sourceState") {
                    let metadata = source_fingerprints::strip_metadata_state(state);
                    transaction.execute(
                        "INSERT INTO cache_meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value WHERE value<>excluded.value",
                        params![
                            format!("rust_source_state:{agent}"),
                            json::stringify(metadata.as_ref())?
                        ],
                    )?;
                }
                if let Some(delta) = checkpoint.get("sourceStateDelta") {
                    let delta: source_fingerprints::SourceStateDelta =
                        serde_json::from_value(delta.clone())?;
                    source_fingerprints::apply(
                        transaction,
                        "source_fingerprints",
                        "agent_name",
                        agent,
                        &delta,
                    )?;
                }
            }

            let key = format!("rust_sync_checkpoint:{agent}");
            if complete {
                transaction.execute("DELETE FROM cache_meta WHERE key=?", [key])?;
                let now = chrono::Utc::now().timestamp_millis();
                transaction.execute("INSERT INTO agent_cache VALUES(?,?) ON CONFLICT(agent_name) DO UPDATE SET timestamp=excluded.timestamp",params![agent,now])?;
                transaction.execute("INSERT INTO cache_initialization VALUES(?,?,'session-cache-v2',?) ON CONFLICT(agent_name) DO UPDATE SET index_version=excluded.index_version,last_sync_at=excluded.last_sync_at",params![agent,now,now])?;
            } else if let Some(checkpoint) = checkpoint {
                let stored = source_fingerprints::strip_checkpoint_delta(checkpoint);
                transaction.execute("INSERT INTO cache_meta VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![key,json::stringify(stored.as_ref())?])?;
            }
        }
        if !sessions.is_empty() || !removed.is_empty() {
            transaction.execute("INSERT INTO cache_meta VALUES('analytics_revision','1') ON CONFLICT(key) DO UPDATE SET value=CAST(value AS INTEGER)+1",[])?;
        }
        if let Some(index) = index {
            index.publish(transaction)?;
        }
        if profile {
            eprintln!(
                "scan-profile storage messages_ms={:.3} document_ms={:.3} facts_ms={:.3}",
                message_time.as_secs_f64() * 1000.0,
                document_time.as_secs_f64() * 1000.0,
                facts_time.as_secs_f64() * 1000.0
            );
        }
        Ok(cursors)
    }

    #[cfg(test)]
    pub(crate) fn remove(&mut self, references: &[SessionReference]) -> Result<()> {
        self.apply(&mut [], references)
    }

    pub(crate) fn rebuild_search_indexes(&mut self) -> Result<()> {
        self.reclaim_connection.set(true);
        let transaction = self.connection.transaction()?;
        transaction.execute("INSERT INTO session_file_activity_path_fts(session_file_activity_path_fts) VALUES('rebuild')",[])?;
        search_text::reset_index(&transaction)?;
        transaction.commit()?;
        search_text::ensure_index(&self.connection, &mut |_| Ok(()))
    }

    #[cfg(test)]
    pub(crate) fn messages(&self, reference: &SessionReference) -> Result<i64> {
        Ok(self.connection.query_row(
            "SELECT count(*) FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=?",
            params![reference.source_node_id,reference.agent_name,reference.session_id],
            |row| row.get(0),
        )?)
    }
}

pub(crate) fn role_name(role: &Role) -> &'static str {
    match role {
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool",
    }
}

#[cfg(test)]
mod tests;
