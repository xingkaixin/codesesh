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

pub(crate) const CACHE_SCHEMA_VERSION: i64 = 44;
// Bound WAL retention after burst writes while keeping headroom above SQLite's ~4 MiB auto-checkpoint cycle.
pub(crate) const WAL_JOURNAL_SIZE_LIMIT: i64 = 8 * 1024 * 1024;

// Retained for legacy schema <11 migration compatibility without modifying facts.rs/json.rs.
#[allow(dead_code)]
const _KEEP_LEGACY_TOOL_METADATA: fn(&crate::model::Message) -> Result<Option<String>> =
    facts::tool_metadata;

pub fn unpack_body(
    value: rusqlite::types::ValueRef<'_>,
) -> rusqlite::Result<std::borrow::Cow<'_, str>> {
    body::unpack(value)
}

pub struct StorageProgress {
    pub phase: String,
    pub done: u64,
    pub total: Option<u64>,
}

pub(crate) use read::detail as detail_from_connection;
#[cfg(test)]
pub(crate) use read::detail_with_cursor;
pub use read::{
    DetailEtagInputs, RawMessage, RawMessageParts, cursor_message_count,
    parts_json_has_top_level_image, session_cost_revision, visit_detail_message_page,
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

pub(crate) struct SnapshotRefresh {
    pub heads: Vec<Arc<SessionHead>>,
    pub changed: Vec<Arc<SessionHead>>,
}

pub struct Cache {
    connection: Connection,
    snapshot_data_version: std::cell::Cell<Option<i64>>,
    pending_removed: std::cell::RefCell<Vec<SessionReference>>,
    facts_cache: facts::FactsCache,
    reclaim_connection: std::cell::Cell<bool>,
    fts_writes_since_merge: std::cell::Cell<usize>,
    synchronous_normal: bool,
    worker_leases: std::collections::HashMap<String, (String, std::time::Instant)>,
}

const FTS_MERGE_WRITE_INTERVAL: usize = 256;
const FTS_MERGE_PAGE_BUDGET: i64 = 64;

impl Cache {
    pub(crate) fn clear_facts_cache(&self) {
        self.facts_cache.clear();
    }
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
        self.pending_removed.borrow_mut().clear();
        Ok(heads)
    }

    #[cfg(test)]
    pub(crate) fn refresh_snapshot(
        &self,
        previous: &[Arc<SessionHead>],
        changed: &[SessionReference],
    ) -> Result<Vec<Arc<SessionHead>>> {
        Ok(self.refresh_snapshot_delta(previous, changed, &[])?.heads)
    }

    pub(crate) fn refresh_snapshot_delta(
        &self,
        previous: &[Arc<SessionHead>],
        changed: &[SessionReference],
        removed: &[SessionReference],
    ) -> Result<SnapshotRefresh> {
        let pending_removed = std::mem::take(&mut *self.pending_removed.borrow_mut());
        let transaction = self.connection.unchecked_transaction()?;
        let version = transaction.pragma_query_value(None, "data_version", |row| row.get(0))?;
        if self.snapshot_data_version.get() != Some(version) {
            // Another connection may have changed headers outside this publication.
            let heads: Vec<Arc<SessionHead>> = snapshot::load(&transaction)?
                .into_iter()
                .map(Arc::new)
                .collect();
            transaction.commit()?;
            self.snapshot_data_version.set(Some(version));
            let changed_heads = if changed.is_empty() {
                Vec::new()
            } else if changed.len() <= 4 {
                heads
                    .iter()
                    .filter(|head| changed.iter().any(|r| r == &head.reference))
                    .cloned()
                    .collect()
            } else {
                let changed_set: std::collections::HashSet<_> = changed.iter().collect();
                heads
                    .iter()
                    .filter(|head| changed_set.contains(&head.reference))
                    .cloned()
                    .collect()
            };
            return Ok(SnapshotRefresh {
                heads,
                changed: changed_heads,
            });
        }

        let unique_changed: Vec<&SessionReference> = if changed.len() <= 1 {
            changed.iter().collect()
        } else {
            let mut seen = std::collections::HashSet::with_capacity(changed.len());
            changed
                .iter()
                .filter(|reference| seen.insert(*reference))
                .collect()
        };
        let loaded = snapshot::load_many(&transaction, &unique_changed)?;
        transaction.commit()?;
        self.snapshot_data_version.set(Some(version));

        let mut changed_heads: Vec<Arc<SessionHead>> = loaded.into_values().collect();
        changed_heads.sort_unstable_by(|a, b| cmp_session_head_order(a, b));

        let dirty_count = unique_changed.len() + removed.len() + pending_removed.len();
        if dirty_count == 0 {
            return Ok(SnapshotRefresh {
                heads: previous.to_vec(),
                changed: changed_heads,
            });
        }
        let dirty_set = (dirty_count > 4).then(|| {
            let mut set = std::collections::HashSet::with_capacity(dirty_count);
            set.extend(unique_changed.iter().copied());
            set.extend(removed.iter());
            set.extend(pending_removed.iter());
            set
        });
        let is_dirty = |reference: &SessionReference| match &dirty_set {
            Some(set) => set.contains(reference),
            None => {
                unique_changed.contains(&reference)
                    || removed.contains(reference)
                    || pending_removed.contains(reference)
            }
        };

        let mut heads = Vec::with_capacity(previous.len() + changed_heads.len());
        let mut insert_index = 0;
        for head in previous {
            if is_dirty(&head.reference) {
                continue;
            }
            while insert_index < changed_heads.len()
                && cmp_session_head_order(&changed_heads[insert_index], head)
                    != std::cmp::Ordering::Greater
            {
                heads.push(Arc::clone(&changed_heads[insert_index]));
                insert_index += 1;
            }
            heads.push(Arc::clone(head));
        }
        while insert_index < changed_heads.len() {
            heads.push(Arc::clone(&changed_heads[insert_index]));
            insert_index += 1;
        }
        Ok(SnapshotRefresh {
            heads,
            changed: changed_heads,
        })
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
        connection.execute_batch(
            "PRAGMA query_only=ON; PRAGMA cache_size=-32768; PRAGMA temp_store=MEMORY;",
        )?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        anyhow::ensure!(
            version == CACHE_SCHEMA_VERSION,
            "Read-only cache requires schema {CACHE_SCHEMA_VERSION}, found {version}"
        );
        Ok(Self {
            connection,
            snapshot_data_version: std::cell::Cell::new(None),
            pending_removed: std::cell::RefCell::new(Vec::new()),
            facts_cache: Default::default(),
            reclaim_connection: std::cell::Cell::new(false),
            fts_writes_since_merge: std::cell::Cell::new(0),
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
            pending_removed: std::cell::RefCell::new(Vec::new()),
            facts_cache: Default::default(),
            reclaim_connection,
            fts_writes_since_merge: std::cell::Cell::new(0),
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
        let fts_corrupt = result
            .as_ref()
            .err()
            .and_then(|error| error.downcast_ref::<rusqlite::Error>())
            .is_some_and(|error| {
                matches!(
                    error,
                    rusqlite::Error::SqliteFailure(code, _)
                        if code.extended_code.get() == rusqlite::ffi::SQLITE_CORRUPT_VTAB
                )
            });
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
        let (cursors, fts_writes) = match Self::write_sessions_inner(
            &transaction,
            sessions,
            removed,
            checkpoint,
            index,
            &self.reclaim_connection,
            &self.facts_cache,
        ) {
            Ok(pair) => pair,
            Err(error) => {
                self.facts_cache.clear();
                return Err(error);
            }
        };
        let total_fts_writes = self.fts_writes_since_merge.get().saturating_add(fts_writes);
        if total_fts_writes >= FTS_MERGE_WRITE_INTERVAL {
            search_text::merge_fts(&transaction, FTS_MERGE_PAGE_BUDGET)?;
            self.fts_writes_since_merge.set(0);
        } else {
            self.fts_writes_since_merge.set(total_fts_writes);
        }
        if let Err(error) = transaction.commit() {
            self.facts_cache.clear();
            return Err(error.into());
        }
        if !removed.is_empty() {
            self.pending_removed
                .borrow_mut()
                .extend(removed.iter().cloned());
        }
        for (session, cursor) in sessions.iter_mut().zip(cursors) {
            session.detail.message_cursor = Some(cursor);
            session.detail.message_update = Some(crate::model::MessageUpdate::Reset);
        }
        Ok(())
    }

    fn write_sessions(
        transaction: &rusqlite::Transaction<'_>,
        sessions: &mut [ParsedSession],
        removed: &[SessionReference],
        checkpoint: Option<(&str, &Option<serde_json::Value>, bool)>,
        index: Option<&json_index::Publication<'_>>,
        reclaim_connection: &std::cell::Cell<bool>,
        facts_cache: &facts::FactsCache,
    ) -> Result<Vec<String>> {
        let (cursors, fts_writes) = Self::write_sessions_inner(
            transaction,
            sessions,
            removed,
            checkpoint,
            index,
            reclaim_connection,
            facts_cache,
        )?;
        if fts_writes >= FTS_MERGE_WRITE_INTERVAL {
            search_text::merge_fts(transaction, FTS_MERGE_PAGE_BUDGET)?;
        }
        Ok(cursors)
    }

    fn write_sessions_inner(
        transaction: &rusqlite::Transaction<'_>,
        sessions: &mut [ParsedSession],
        removed: &[SessionReference],
        checkpoint: Option<(&str, &Option<serde_json::Value>, bool)>,
        index: Option<&json_index::Publication<'_>>,
        reclaim_connection: &std::cell::Cell<bool>,
        facts_cache: &facts::FactsCache,
    ) -> Result<(Vec<String>, usize)> {
        let profile = std::env::var_os("CODESESH_PROFILE_SCAN").is_some();
        let mut message_time = std::time::Duration::ZERO;
        let mut document_time = std::time::Duration::ZERO;
        let mut facts_time = std::time::Duration::ZERO;
        if let Some(index) = index {
            index.validate(transaction)?;
        }
        for reference in removed {
            facts_cache.remove(reference);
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
        let mut fts_writes = 0usize;
        let mut parts_buf = Vec::with_capacity(1024);
        let mut tokens_buf = Vec::with_capacity(128);
        let mut invalidated_generations: Vec<u64> = Vec::new();
        for (order, session) in sessions.iter_mut().enumerate() {
            crate::inline_images::strip_from_messages(&mut session.detail.messages);
            let head = &session.head;
            let reference = &head.reference;
            anyhow::ensure!(
                head.parent_reference
                    .as_ref()
                    .is_none_or(|parent| parent.source_node_id == reference.source_node_id),
                "Parent session must belong to the same source node"
            );
            let head_metadata = snapshot::HeadMetadata::encode(head)?;
            let pricing_state = reprice::state(session);
            let has_unmatched_pricing_meta = pricing_state.has_unmatched_head_input();
            let has_merged_pricing_models =
                pricing_state.has_merged_pricing_models(&session.detail.messages);
            let has_head_pricing_inputs = pricing_state.has_head_pricing_inputs();
            let pricing_generation = reprice::pricing_generation_tag(&pricing_state);
            if let Some(generation) = pricing_state.generation
                && !invalidated_generations.contains(&generation)
            {
                invalidated_generations.push(generation);
            }
            let (metadata_json, detail_version) = build_session_metadata(session, &pricing_state)?;
            transaction.execute(
                "DELETE FROM session_documents WHERE source_node_id=? AND agent_name=? AND session_id=?",
                params![reference.source_node_id,reference.agent_name,reference.session_id],
            )?;
            let reuse = message_reuse::stored_digests(transaction, reference)?;
            let retained = reuse.digests;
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
                let count = session.detail.messages.len() as i64;
                if reuse.max_index.is_some_and(|max| max >= count) {
                    search_text::forget(transaction, reference, count..i64::MAX)?;
                    transaction.execute(
                        "DELETE FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index>=?",
                        params![reference.source_node_id, reference.agent_name, reference.session_id, count],
                    )?;
                }
            }
            upsert_session_row(
                transaction,
                session,
                order as i64,
                &head_metadata,
                &metadata_json,
                has_unmatched_pricing_meta,
                has_merged_pricing_models,
                has_head_pricing_inputs,
                &pricing_generation,
            )?;
            if retained.is_empty() || reuse.previous_title.as_deref() != Some(head.title.as_str()) {
                search_text::index_title_for_reference(transaction, reference, &head.title)?;
            }
            let message_started = std::time::Instant::now();
            let mut digest = cursor::initial(reference);
            let mut indexed_bytes = 0;
            let mut reused_count = 0usize;
            let mut pure_append =
                !retained.is_empty() && reuse.total_rows <= session.detail.messages.len();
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
                parts_buf.clear();
                json::write_message_parts(head, &message.parts, &mut parts_buf);
                let parts = std::str::from_utf8(&parts_buf).expect("JSON output is valid UTF-8");
                let tokens = message.tokens.as_ref().map(|tokens| {
                    tokens_buf.clear();
                    json::write_tokens(&reference.agent_name, tokens, &mut tokens_buf);
                    std::str::from_utf8(&tokens_buf).expect("JSON output is valid UTF-8")
                });
                digest = cursor::advance(&digest, message, parts, tokens, 1)?;
                if retained.get(&(index as i64)) == Some(&digest) {
                    if index != reused_count {
                        pure_append = false;
                    }
                    reused_count += 1;
                    continue;
                }
                if index < reuse.total_rows {
                    pure_append = false;
                }
                if !retained.is_empty() {
                    let index = index as i64;
                    search_text::forget(transaction, reference, index..index + 1)?;
                    transaction.prepare_cached("DELETE FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index=?")?.execute(
                        params![reference.source_node_id, reference.agent_name, reference.session_id, index],
                    )?;
                }
                indexed_bytes += insert_message(
                    transaction,
                    reference,
                    index as i64,
                    message,
                    parts,
                    tokens,
                    &digest,
                )?;
                fts_writes += 1;
            }
            message_time += message_started.elapsed();
            let document_started = std::time::Instant::now();
            memory::note_document_size(indexed_bytes, reclaim_connection);
            transaction.prepare_cached("INSERT INTO session_documents(source_node_id,agent_name,session_id,title,content_hash,indexed_message_count,indexed_at,detail_version) VALUES(?,?,?,?,?,?,?,?)")?.execute(
                params![reference.source_node_id,reference.agent_name,reference.session_id,session.detail.head.title,facts::content_hash(head)?,session.detail.messages.len() as i64,chrono::Utc::now().timestamp_millis(),detail_version],
            )?;
            document_time += document_started.elapsed();
            let facts_started = std::time::Instant::now();
            sync_file_activity(
                transaction,
                reference,
                &session.detail.file_activity,
                !retained.is_empty(),
            )?;
            if !(pure_append
                && reused_count == reuse.total_rows
                && facts::append_from_messages_cached(
                    transaction,
                    reference,
                    reused_count,
                    &session.detail.messages[reused_count..],
                    pricing_state.generation,
                    facts_cache,
                )?)
            {
                facts::replace_from_messages_cached(
                    transaction,
                    reference,
                    &session.detail.messages,
                    !retained.is_empty(),
                    pricing_state.generation,
                    facts_cache,
                )?;
            }
            transaction.prepare_cached(
                "DELETE FROM pending_reindex WHERE source_node_id=? AND agent_name=? AND session_id=?",
            )?.execute(
                params![reference.source_node_id,reference.agent_name,reference.session_id],
            )?;
            facts_time += facts_started.elapsed();
            cursors.push(cursor::encode(session.detail.messages.len(), &digest)?);
        }
        for generation in invalidated_generations {
            reprice::invalidate_other_generation(transaction, generation)?;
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
        Ok((cursors, fts_writes))
    }

    #[allow(clippy::too_many_arguments)]
    fn write_delta_session(
        transaction: &rusqlite::Transaction<'_>,
        session: &mut ParsedSession,
        keep: usize,
        previous_count: usize,
        previous_title: &str,
        mut digest: String,
        pricing: reprice::DeltaPricingResult,
        reclaim_connection: &std::cell::Cell<bool>,
        facts_cache: &facts::FactsCache,
    ) -> Result<()> {
        crate::inline_images::strip_from_messages(&mut session.detail.messages);
        let head = &session.head;
        let reference = &head.reference;
        anyhow::ensure!(
            head.parent_reference
                .as_ref()
                .is_none_or(|parent| parent.source_node_id == reference.source_node_id),
            "Parent session must belong to the same source node"
        );
        let head_metadata = snapshot::HeadMetadata::encode(head)?;
        if let Some(generation) = pricing.pricing_state.generation {
            reprice::invalidate_other_generation(transaction, generation)?;
        }
        let (metadata_json, detail_version) =
            build_session_metadata(session, &pricing.pricing_state)?;
        transaction
            .prepare_cached(
                "DELETE FROM session_documents WHERE source_node_id=? AND agent_name=? AND session_id=?",
            )?
            .execute(params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ])?;
        if keep < previous_count {
            let keep_i64 = keep as i64;
            search_text::forget(transaction, reference, keep_i64..i64::MAX)?;
            transaction
                .prepare_cached(
                    "DELETE FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index>=?",
                )?
                .execute(params![
                    reference.source_node_id,
                    reference.agent_name,
                    reference.session_id,
                    keep_i64
                ])?;
        }
        let pricing_generation = reprice::pricing_generation_tag(&pricing.pricing_state);
        upsert_session_row(
            transaction,
            session,
            0,
            &head_metadata,
            &metadata_json,
            pricing.has_unmatched_pricing_meta,
            pricing.has_merged_pricing_models,
            pricing.has_head_pricing_inputs,
            &pricing_generation,
        )?;
        if previous_title != head.title {
            search_text::index_title_for_reference(transaction, reference, &head.title)?;
        }
        let mut parts_buf = Vec::with_capacity(1024);
        let mut tokens_buf = Vec::with_capacity(128);
        let mut indexed_bytes = 0;
        for (offset, message) in session.detail.messages.iter().enumerate() {
            let index = keep + offset;
            let normalized;
            let message = if message.id.is_empty() {
                let mut copy = message.clone();
                copy.id = format!("{}:{index}", reference.session_id);
                normalized = copy;
                &normalized
            } else {
                message
            };
            parts_buf.clear();
            json::write_message_parts(head, &message.parts, &mut parts_buf);
            let parts = std::str::from_utf8(&parts_buf).expect("JSON output is valid UTF-8");
            let tokens = message.tokens.as_ref().map(|tokens| {
                tokens_buf.clear();
                json::write_tokens(&reference.agent_name, tokens, &mut tokens_buf);
                std::str::from_utf8(&tokens_buf).expect("JSON output is valid UTF-8")
            });
            digest = cursor::advance(&digest, message, parts, tokens, 1)?;
            indexed_bytes += insert_message(
                transaction,
                reference,
                index as i64,
                message,
                parts,
                tokens,
                &digest,
            )?;
        }
        memory::note_document_size(indexed_bytes, reclaim_connection);
        let total_count = keep + session.detail.messages.len();
        transaction
            .prepare_cached(
                "INSERT INTO session_documents(source_node_id,agent_name,session_id,title,content_hash,indexed_message_count,indexed_at,detail_version) VALUES(?,?,?,?,?,?,?,?)",
            )?
            .execute(params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id,
                session.detail.head.title,
                facts::content_hash(head)?,
                total_count as i64,
                chrono::Utc::now().timestamp_millis(),
                detail_version
            ])?;
        sync_file_activity(transaction, reference, &session.detail.file_activity, true)?;
        if !(keep == previous_count
            && facts::append_from_messages_cached(
                transaction,
                reference,
                previous_count,
                &session.detail.messages,
                pricing.pricing_state.generation,
                facts_cache,
            )?)
        {
            facts::replace_from_db_cached(
                transaction,
                reference,
                pricing.pricing_state.generation,
                facts_cache,
            )?;
        }
        transaction
            .prepare_cached(
                "DELETE FROM pending_reindex WHERE source_node_id=? AND agent_name=? AND session_id=?",
            )?
            .execute(params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ])?;
        transaction.execute(
            "INSERT INTO cache_meta VALUES('analytics_revision','1') ON CONFLICT(key) DO UPDATE SET value=CAST(value AS INTEGER)+1",
            [],
        )?;
        Ok(())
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

fn cmp_session_head_order(a: &SessionHead, b: &SessionHead) -> std::cmp::Ordering {
    b.time_updated
        .total_cmp(&a.time_updated)
        .then_with(|| a.reference.agent_name.cmp(&b.reference.agent_name))
        .then_with(|| a.reference.session_id.cmp(&b.reference.session_id))
        .then_with(|| a.reference.source_node_id.cmp(&b.reference.source_node_id))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionMetadata<'a> {
    source_path: std::borrow::Cow<'a, str>,
    source_fingerprint: &'a str,
    parser_version: &'a str,
    rust_pricing: &'a reprice::PricingState,
}

fn build_session_metadata(
    session: &ParsedSession,
    pricing_state: &reprice::PricingState,
) -> Result<(String, String)> {
    let reference = &session.head.reference;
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
    let parser_version = crate::agents::parser_version(&reference.agent_name);
    let fingerprint = json::stringify(&serde_json::json!([
        parser_version,
        modified,
        file_meta.as_ref().map(|meta| meta.len())
    ]))?;
    let metadata_json = json::stringify_js(&SessionMetadata {
        source_path: session.source.to_string_lossy(),
        source_fingerprint: &fingerprint,
        parser_version,
        rust_pricing: pricing_state,
    })?;
    let detail_version = json::stringify(&serde_json::json!([
        "session-detail-v1",
        fingerprint,
        [["parserVersion", parser_version]]
    ]))?;
    Ok((metadata_json, detail_version))
}

#[allow(clippy::too_many_arguments)]
fn upsert_session_row(
    transaction: &rusqlite::Transaction<'_>,
    session: &ParsedSession,
    order: i64,
    head_metadata: &str,
    metadata_json: &str,
    has_unmatched_pricing_meta: bool,
    has_merged_pricing_models: bool,
    has_head_pricing_inputs: bool,
    pricing_generation: &str,
) -> Result<()> {
    let head = &session.head;
    let reference = &head.reference;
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
             has_unmatched_pricing_meta,has_merged_pricing_models,has_head_pricing_inputs,\
             rust_pricing_revision,pricing_generation\
             ) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,0,?) \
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
             has_head_pricing_inputs=excluded.has_head_pricing_inputs,\
             rust_pricing_revision=0,pricing_generation=excluded.pricing_generation,publication_id=NULL",
        )?
        .execute(params![
            reference.source_node_id,
            reference.agent_name,
            reference.session_id,
            order,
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
            metadata_json,
            head_metadata,
            has_unmatched_pricing_meta,
            has_merged_pricing_models,
            has_head_pricing_inputs,
            pricing_generation,
        ])?;
    Ok(())
}

fn insert_message(
    transaction: &rusqlite::Transaction<'_>,
    reference: &SessionReference,
    index: i64,
    message: &crate::model::Message,
    parts: &str,
    tokens: Option<&str>,
    digest: &str,
) -> Result<i64> {
    let content = search_text::message_text(message);
    let mut has_tools = false;
    let mut has_non_tool_parts = false;
    for part in &message.parts {
        if matches!(part, crate::model::MessagePart::Tool { .. }) {
            has_tools = true;
        } else {
            has_non_tool_parts = true;
        }
        if has_tools && has_non_tool_parts {
            break;
        }
    }
    transaction
        .prepare_cached(
            "INSERT INTO messages(source_node_id,agent_name,session_id,message_index,message_id,role,time_created,time_completed,agent,mode,model,provider,tokens_json,cost,cost_source,parts_json,parts_format_version,content_chain_digest,subagent_id,nickname,automated,content_text,tool_metadata_json,has_tools,has_non_tool_parts) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,1,?,?,?,?,?,NULL,?,?)",
        )?
        .execute(params![
            reference.source_node_id,
            reference.agent_name,
            reference.session_id,
            index,
            message.id,
            role_name(&message.role),
            message.time_created,
            message.time_completed,
            message.agent,
            message.mode,
            message.model,
            message.provider,
            tokens,
            message.cost,
            message.cost_source.as_ref().map(CostSource::as_str),
            body::pack(parts)?,
            digest,
            message.subagent_id,
            message.nickname,
            message.automated.unwrap_or(false),
            body::pack(&content)?,
            has_tools,
            has_non_tool_parts
        ])?;
    search_text::index(transaction, transaction.last_insert_rowid(), &content)?;
    facts::insert_message_tools(transaction, reference, index, message)?;
    Ok(content.len() as i64)
}

fn sync_file_activity(
    transaction: &rusqlite::Transaction<'_>,
    reference: &SessionReference,
    incoming: &[crate::model::SessionFileActivity],
    had_existing: bool,
) -> Result<()> {
    if !had_existing {
        let mut stmt = transaction.prepare_cached(
            "INSERT INTO session_file_activity(source_node_id,agent_name,session_id,project_identity_key,path,kind,count,latest_time) VALUES(?,?,?,?,?,?,?,?)",
        )?;
        for activity in incoming {
            stmt.execute(params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id,
                activity.project_identity_key,
                activity.path,
                activity.kind,
                activity.count as i64,
                activity.latest_time
            ])?;
        }
        return Ok(());
    }
    let mut existing = std::collections::HashMap::new();
    {
        let mut query = transaction.prepare_cached(
            "SELECT project_identity_key,path,kind,count,latest_time \
             FROM session_file_activity \
             WHERE source_node_id=? AND agent_name=? AND session_id=?",
        )?;
        let mut rows = query.query(params![
            reference.source_node_id,
            reference.agent_name,
            reference.session_id
        ])?;
        while let Some(row) = rows.next()? {
            let key: (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
            let value: (i64, f64) = (row.get(3)?, row.get(4)?);
            existing.insert(key, value);
        }
    }
    for activity in incoming {
        let key = (
            activity.project_identity_key.clone(),
            activity.path.clone(),
            activity.kind.clone(),
        );
        match existing.remove(&key) {
            Some((old_count, old_time))
                if old_count == activity.count as i64 && old_time == activity.latest_time => {}
            Some(_) => {
                transaction
                    .prepare_cached(
                        "UPDATE session_file_activity SET count=?,latest_time=? \
                         WHERE source_node_id=? AND agent_name=? AND session_id=? \
                           AND project_identity_key=? AND path=? AND kind=?",
                    )?
                    .execute(params![
                        activity.count as i64,
                        activity.latest_time,
                        reference.source_node_id,
                        reference.agent_name,
                        reference.session_id,
                        activity.project_identity_key,
                        activity.path,
                        activity.kind,
                    ])?;
            }
            None => {
                transaction
                    .prepare_cached(
                        "INSERT INTO session_file_activity(source_node_id,agent_name,session_id,project_identity_key,path,kind,count,latest_time) VALUES(?,?,?,?,?,?,?,?)",
                    )?
                    .execute(params![
                        reference.source_node_id,
                        reference.agent_name,
                        reference.session_id,
                        activity.project_identity_key,
                        activity.path,
                        activity.kind,
                        activity.count as i64,
                        activity.latest_time,
                    ])?;
            }
        }
    }
    if !existing.is_empty() {
        let mut delete = transaction.prepare_cached(
            "DELETE FROM session_file_activity \
             WHERE source_node_id=? AND agent_name=? AND session_id=? \
               AND project_identity_key=? AND path=? AND kind=?",
        )?;
        for (project_identity_key, path, kind) in existing.into_keys() {
            delete.execute(params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id,
                project_identity_key,
                path,
                kind,
            ])?;
        }
    }
    Ok(())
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
