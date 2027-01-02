use super::*;
use std::collections::{HashMap, HashSet};

pub(super) const MAX_SNAPSHOT_CHUNK_BASE64_LEN: usize = 350_000;
pub(super) const MAX_SNAPSHOT_CHUNK_BYTES: usize = crate::sync::worker_store::CHUNK_BYTES;
pub(super) const MAX_SNAPSHOT_CHUNKS: i64 = crate::sync::MAX_SNAPSHOT_CHUNKS as i64;
pub(super) const MAX_SNAPSHOT_BYTES: i64 = crate::sync::MAX_SNAPSHOT_BYTES as i64;
pub(super) const MAX_PENDING_TRANSFERS_PER_NODE: i64 = 4;
pub(super) const MAX_PENDING_BYTES_PER_NODE: i64 = 64 * 1024 * 1024;
const SNAPSHOT_ZSTD_WINDOW_LOG_MAX: u32 = 26;

/// Transaction-scoped cache of `hub_chunks` counts and byte totals for one node so
/// multi-chunk uploads avoid O(chunks^2) aggregate scans inside a batch.
struct ChunkLedger {
    loaded: bool,
    by_transfer: HashMap<(String, String), (i64, i64)>,
    started_in_tx: HashSet<(String, String)>,
    pending_bytes: i64,
}

impl ChunkLedger {
    fn new() -> Self {
        Self {
            loaded: false,
            by_transfer: HashMap::new(),
            started_in_tx: HashSet::new(),
            pending_bytes: 0,
        }
    }

    fn ensure_loaded(&mut self, tx: &Transaction<'_>, node: &str) -> Result<()> {
        if self.loaded {
            return Ok(());
        }
        let mut query = tx.prepare_cached(
            "SELECT stream_id, transfer_id, COUNT(*), COALESCE(SUM(length(data)), 0) \
             FROM hub_chunks WHERE node_id=? GROUP BY stream_id, transfer_id",
        )?;
        let rows = query
            .query_map([node], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (stream_id, transfer_id, chunks, bytes) in rows {
            self.pending_bytes = self.pending_bytes.saturating_add(bytes);
            self.by_transfer
                .insert((stream_id, transfer_id), (chunks, bytes));
        }
        self.loaded = true;
        Ok(())
    }

    fn transfer_stats(&self, stream: &str, transfer_id: &str) -> (i64, i64) {
        self.by_transfer
            .iter()
            .find(|((s, t), _)| s == stream && t == transfer_id)
            .map(|(_, stats)| *stats)
            .unwrap_or((0, 0))
    }

    fn active_transfer_count(&self) -> i64 {
        let distinct: HashSet<&str> = self
            .by_transfer
            .keys()
            .map(|(_, transfer_id)| transfer_id.as_str())
            .collect();
        distinct.len() as i64
    }

    fn record_chunk(&mut self, stream: &str, transfer_id: &str, chunk_bytes: i64) {
        let key = (stream.to_owned(), transfer_id.to_owned());
        let entry = self.by_transfer.entry(key.clone()).or_insert((0, 0));
        if entry.0 == 0 {
            self.started_in_tx.insert(key);
        }
        entry.0 += 1;
        entry.1 = entry.1.saturating_add(chunk_bytes);
        self.pending_bytes = self.pending_bytes.saturating_add(chunk_bytes);
    }

    fn started_in_this_tx(&self, stream: &str, transfer_id: &str) -> bool {
        self.started_in_tx
            .iter()
            .any(|(s, t)| s == stream && t == transfer_id)
    }

    fn remove_transfer(&mut self, stream: &str, transfer_id: &str) {
        if let Some(key) = self
            .by_transfer
            .keys()
            .find(|(s, t)| s == stream && t == transfer_id)
            .cloned()
            && let Some((_, bytes)) = self.by_transfer.remove(&key)
        {
            self.pending_bytes = self.pending_bytes.saturating_sub(bytes);
            self.started_in_tx.remove(&key);
        }
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static DELTA_FAST_PATH_HITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn namespace(head: &mut SessionHead, node: &str) -> Result<()> {
    ensure!(
        head.reference.source_node_id == crate::model::LOCAL_SOURCE_NODE_ID,
        "Worker must submit its own local session identity"
    );
    ensure!(
        crate::agents::catalog(0)
            .iter()
            .any(|agent| agent.name == head.reference.agent_name),
        "Unknown Agent"
    );
    head.reference.source_node_id = node.into();
    if let Some(parent) = &mut head.parent_reference {
        ensure!(
            parent.source_node_id == crate::model::LOCAL_SOURCE_NODE_ID,
            "Parent belongs to a different source"
        );
        parent.source_node_id = node.into();
    }
    if node != crate::model::LOCAL_SOURCE_NODE_ID {
        head.project_identity.key = format!("@{node}/{}", head.project_identity.key);
    }
    head.display_title = None;
    Ok(())
}

impl Cache {
    pub fn capture_session(&self, reference: &SessionReference) -> Result<Option<CapturedSession>> {
        let Some(head) = self.head(reference)? else {
            return Ok(None);
        };
        let Some(detail) = self.detail(head.clone())? else {
            return Ok(None);
        };
        let raw: String = self.connection.query_row("SELECT meta_json FROM sessions WHERE source_node_id=? AND agent_name=? AND session_id=?",params![reference.source_node_id,reference.agent_name,reference.session_id],|r|r.get(0))?;
        let metadata: serde_json::Value = serde_json::from_str(&raw)?;
        let source = metadata["sourcePath"]
            .as_str()
            .context("Stored session is missing its source path")?
            .into();
        let mut session = crate::agents::ParsedSession {
            head,
            detail,
            source,
        };
        crate::storage::reprice::restore_inputs(&mut session, &metadata["rustPricing"])?;
        Ok(Some(CapturedSession::from_parsed(session)))
    }

    pub(crate) fn receive_upload(
        &mut self,
        node: &str,
        upload: &Upload,
        pricing: &Pricing,
    ) -> Result<Receipt> {
        ensure!(
            upload.payload_version == PAYLOAD_VERSION,
            "PAYLOAD_UNSUPPORTED"
        );
        ensure!(
            upload.sequence > 0 && upload.sequence <= 9_007_199_254_740_991,
            "Invalid sequence"
        );
        Upload::verify_operation_digest(
            &upload.stream_id,
            upload.sequence,
            &upload.digest,
            &upload.operation,
        )?;
        let tx = self.connection.transaction()?;
        let epoch: String =
            tx.query_row("SELECT value FROM hub_meta WHERE key='epoch'", [], |r| {
                r.get(0)
            })?;
        ensure!(epoch == upload.epoch, "HUB_EPOCH_CHANGED");
        let (stream,confirmed,last_digest,last_reference): (String,i64,Option<String>,Option<String>)=tx.query_row("SELECT stream_id,confirmed_sequence,confirmed_digest,confirmed_reference FROM hub_nodes WHERE id=? AND revoked=0 AND id IN (SELECT id FROM hub_control.nodes WHERE revoked=0)", [node], |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?.context("Worker is unknown or revoked")?;
        ensure!(stream == upload.stream_id, "UPLOAD_STREAM_MISMATCH");
        let mut receipt = Receipt {
            epoch,
            stream_id: stream,
            sequence: upload.sequence,
            digest: upload.digest.clone(),
            changed: None,
        };
        if upload.sequence == confirmed {
            ensure!(
                last_digest.as_ref() == Some(&upload.digest),
                "SEQUENCE_CONFLICT"
            );
            receipt.changed = last_reference
                .map(|raw| serde_json::from_str(&raw))
                .transpose()?;
            return Ok(receipt);
        }
        ensure!(upload.sequence == confirmed + 1, "UPLOAD_SEQUENCE_GAP");
        let mut ledger = ChunkLedger::new();
        receipt.changed = match apply_operation(
            &tx,
            node,
            &upload.stream_id,
            upload.sequence,
            &upload.digest,
            &upload.operation,
            &mut ledger,
            pricing,
            &self.reclaim_connection,
            &self.facts_cache,
        ) {
            Ok(changed) => changed,
            Err(error) => {
                self.facts_cache.clear();
                return Err(error);
            }
        };
        tx.execute(
            "UPDATE hub_nodes SET confirmed_sequence=?,confirmed_digest=?,confirmed_reference=?,last_seen=?4,last_confirmed_at=?4 WHERE id=?5",
            params![
                upload.sequence,
                upload.digest,
                receipt.changed.as_ref().map(serde_json::to_string).transpose()?,
                chrono::Utc::now().timestamp_millis(),
                node
            ],
        )?;
        if let Err(error) = tx.commit() {
            self.facts_cache.clear();
            return Err(error.into());
        }
        Ok(receipt)
    }

    pub(crate) fn receive_upload_batch(
        &mut self,
        node: &str,
        epoch: &str,
        stream_id: &str,
        items: &[crate::sync::BatchUploadItem],
        pricing: &Pricing,
    ) -> Result<(Receipt, Vec<SessionReference>)> {
        ensure!(
            !items.is_empty() && items.len() <= crate::sync::MAX_BATCH_UPLOADS,
            "Invalid upload batch size"
        );
        for (offset, item) in items.iter().enumerate() {
            ensure!(
                item.payload_version == PAYLOAD_VERSION,
                "PAYLOAD_UNSUPPORTED"
            );
            ensure!(
                item.sequence > 0 && item.sequence <= 9_007_199_254_740_991,
                "Invalid sequence"
            );
            if offset > 0 {
                ensure!(
                    item.sequence == items[0].sequence + offset as i64,
                    "UPLOAD_SEQUENCE_GAP"
                );
            }
            Upload::verify_operation_digest(
                stream_id,
                item.sequence,
                &item.digest,
                &item.operation,
            )?;
        }

        let tx = self.connection.transaction()?;
        let current_epoch: String =
            tx.query_row("SELECT value FROM hub_meta WHERE key='epoch'", [], |r| {
                r.get(0)
            })?;
        ensure!(current_epoch == epoch, "HUB_EPOCH_CHANGED");
        let (stream, confirmed, last_digest, last_reference): (
            String,
            i64,
            Option<String>,
            Option<String>,
        ) = tx
            .query_row(
                "SELECT stream_id,confirmed_sequence,confirmed_digest,confirmed_reference FROM hub_nodes WHERE id=? AND revoked=0 AND id IN (SELECT id FROM hub_control.nodes WHERE revoked=0)",
                [node],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .context("Worker is unknown or revoked")?;
        ensure!(stream == stream_id, "UPLOAD_STREAM_MISMATCH");

        let first_seq = items[0].sequence;
        let last_item = items.last().unwrap();
        let mut receipt = Receipt {
            epoch: current_epoch,
            stream_id: stream,
            sequence: last_item.sequence,
            digest: last_item.digest.clone(),
            changed: None,
        };
        if last_item.sequence == confirmed {
            ensure!(
                last_digest.as_ref() == Some(&last_item.digest),
                "SEQUENCE_CONFLICT"
            );
            receipt.changed = last_reference
                .map(|raw| serde_json::from_str(&raw))
                .transpose()?;
            return Ok((receipt, Vec::new()));
        }
        let start_index = if first_seq == confirmed + 1 {
            0
        } else if first_seq <= confirmed && last_item.sequence > confirmed {
            let overlap_index = usize::try_from(confirmed - first_seq)?;
            ensure!(
                last_digest.as_ref() == Some(&items[overlap_index].digest),
                "SEQUENCE_CONFLICT"
            );
            overlap_index + 1
        } else {
            anyhow::bail!("UPLOAD_SEQUENCE_GAP");
        };

        let mut changed_refs = Vec::new();
        let mut last_changed = None;
        let mut ledger = ChunkLedger::new();
        for item in &items[start_index..] {
            let changed = match apply_operation(
                &tx,
                node,
                stream_id,
                item.sequence,
                &item.digest,
                &item.operation,
                &mut ledger,
                pricing,
                &self.reclaim_connection,
                &self.facts_cache,
            ) {
                Ok(changed) => changed,
                Err(error) => {
                    self.facts_cache.clear();
                    return Err(error);
                }
            };
            if let Some(reference) = changed {
                last_changed = Some(reference.clone());
                changed_refs.push(reference);
            }
        }
        receipt.changed = last_changed;
        tx.execute(
            "UPDATE hub_nodes SET confirmed_sequence=?,confirmed_digest=?,confirmed_reference=?,last_seen=?4,last_confirmed_at=?4 WHERE id=?5",
            params![
                last_item.sequence,
                last_item.digest,
                receipt
                    .changed
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()?,
                chrono::Utc::now().timestamp_millis(),
                node
            ],
        )?;
        if let Err(error) = tx.commit() {
            self.facts_cache.clear();
            return Err(error.into());
        }
        Ok((receipt, changed_refs))
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_operation(
    tx: &Transaction<'_>,
    node: &str,
    stream: &str,
    sequence: i64,
    op_digest: &str,
    operation: &Operation,
    ledger: &mut ChunkLedger,
    pricing: &Pricing,
    reclaim_connection: &std::cell::Cell<bool>,
    facts_cache: &crate::storage::facts::FactsCache,
) -> Result<Option<SessionReference>> {
    match operation {
        Operation::SnapshotChunk {
            transfer_id,
            index,
            data,
        } => {
            let bytes = match Upload::take_prepared_chunk(stream, sequence, op_digest) {
                Some(result) => result?,
                None => {
                    uuid::Uuid::parse_str(transfer_id).context("Invalid transfer ID")?;
                    ensure!(
                        data.len() <= MAX_SNAPSHOT_CHUNK_BASE64_LEN,
                        "Snapshot chunk exceeds transport limit"
                    );
                    let bytes = STANDARD.decode(data)?;
                    ensure!(
                        bytes.len() <= MAX_SNAPSHOT_CHUNK_BYTES,
                        "Snapshot chunk exceeds transport limit"
                    );
                    bytes
                }
            };
            ledger.ensure_loaded(tx, node)?;
            let (stored_chunks, stored_bytes) = ledger.transfer_stats(stream, transfer_id);
            ensure!(i64::from(*index) == stored_chunks, "SNAPSHOT_CHUNK_GAP");
            let chunk_bytes = i64::try_from(bytes.len())?;
            ensure!(
                stored_chunks < MAX_SNAPSHOT_CHUNKS,
                "Snapshot transfer exceeds chunk limit"
            );
            ensure!(
                stored_bytes
                    .checked_add(chunk_bytes)
                    .is_some_and(|total| total <= MAX_SNAPSHOT_BYTES),
                "Snapshot transfer exceeds size limit"
            );
            let active_transfers = ledger.active_transfer_count();
            let pending_bytes = ledger.pending_bytes;
            let next_transfers = if stored_chunks == 0 {
                active_transfers.saturating_add(1)
            } else {
                active_transfers
            };
            ensure!(
                next_transfers <= MAX_PENDING_TRANSFERS_PER_NODE,
                "Worker has too many pending snapshot transfers"
            );
            ensure!(
                pending_bytes
                    .checked_add(chunk_bytes)
                    .is_some_and(|total| total <= MAX_PENDING_BYTES_PER_NODE),
                "Worker pending snapshot storage exceeds limit"
            );
            tx.execute(
                "INSERT INTO hub_chunks VALUES(?,?,?,?,?)",
                params![node, stream, transfer_id, index, bytes],
            )?;
            ledger.record_chunk(stream, transfer_id, chunk_bytes);
            Ok(None)
        }
        Operation::SnapshotCommit {
            transfer_id,
            chunks,
            bytes,
            digest: expected,
            data,
            base,
            messages,
            compression,
        } => {
            let started_in_tx = data.is_none() && ledger.started_in_this_tx(stream, transfer_id);
            let mut session = match Upload::take_prepared_commit(
                stream,
                sequence,
                op_digest,
                data.is_some(),
                *chunks,
                *bytes,
                started_in_tx,
            ) {
                Some(result) => {
                    let parsed = *result?;
                    if data.is_none() {
                        ledger.ensure_loaded(tx, node)?;
                        let (stored_chunks, stored_bytes) =
                            ledger.transfer_stats(stream, transfer_id);
                        ensure!(
                            stored_chunks > 0 && stored_chunks == i64::from(*chunks),
                            "SNAPSHOT_INCOMPLETE"
                        );
                        ensure!(
                            stored_chunks <= MAX_SNAPSHOT_CHUNKS,
                            "Snapshot transfer exceeds chunk limit"
                        );
                        ensure!(
                            (0..=MAX_SNAPSHOT_BYTES).contains(&stored_bytes),
                            "Snapshot transfer exceeds size limit"
                        );
                        ensure!(stored_bytes as u64 == *bytes, "SNAPSHOT_CHECKSUM_MISMATCH");
                    }
                    parsed
                }
                None => {
                    let payload = if let Some(encoded) = data {
                        uuid::Uuid::parse_str(transfer_id).context("Invalid transfer ID")?;
                        ensure!(*chunks == 0, "SNAPSHOT_INCOMPLETE");
                        ensure!(
                            encoded.len() <= MAX_SNAPSHOT_CHUNK_BASE64_LEN,
                            "Snapshot chunk exceeds transport limit"
                        );
                        let payload = STANDARD.decode(encoded)?;
                        ensure!(
                            payload.len() <= MAX_SNAPSHOT_CHUNK_BYTES,
                            "Snapshot chunk exceeds transport limit"
                        );
                        ensure!(!payload.is_empty(), "SNAPSHOT_INCOMPLETE");
                        ensure!(payload.len() as u64 == *bytes, "SNAPSHOT_CHECKSUM_MISMATCH");
                        payload
                    } else {
                        ledger.ensure_loaded(tx, node)?;
                        let (stored_chunks, stored_bytes) =
                            ledger.transfer_stats(stream, transfer_id);
                        ensure!(
                            stored_chunks > 0 && stored_chunks == i64::from(*chunks),
                            "SNAPSHOT_INCOMPLETE"
                        );
                        ensure!(
                            stored_chunks <= MAX_SNAPSHOT_CHUNKS,
                            "Snapshot transfer exceeds chunk limit"
                        );
                        ensure!(
                            (0..=MAX_SNAPSHOT_BYTES).contains(&stored_bytes),
                            "Snapshot transfer exceeds size limit"
                        );
                        ensure!(stored_bytes as u64 == *bytes, "SNAPSHOT_CHECKSUM_MISMATCH");
                        let mut payload = Vec::new();
                        payload.try_reserve_exact(usize::try_from(stored_bytes)?)?;
                        {
                            let mut query = tx.prepare("SELECT data FROM hub_chunks WHERE node_id=? AND stream_id=? AND transfer_id=? ORDER BY chunk_index")?;
                            let mut rows = query.query(params![node, stream, transfer_id])?;
                            while let Some(row) = rows.next()? {
                                payload.extend_from_slice(row.get_ref(0)?.as_blob()?);
                            }
                        }
                        payload
                    };
                    ensure!(digest(&payload) == *expected, "SNAPSHOT_CHECKSUM_MISMATCH");
                    let json_bytes = match compression {
                        Some(crate::sync::SnapshotCompression::Zstd) => {
                            let decompressed = crate::sync::decompress_zstd_bounded(
                                &payload,
                                usize::try_from(MAX_SNAPSHOT_BYTES)?,
                                SNAPSHOT_ZSTD_WINDOW_LOG_MAX,
                            )
                            .map_err(|error| match error {
                                crate::sync::DecompressError::TooLarge => {
                                    anyhow::anyhow!("Snapshot transfer exceeds size limit")
                                }
                                crate::sync::DecompressError::Invalid(io_err) => {
                                    anyhow::anyhow!("Invalid compressed snapshot: {io_err}")
                                }
                            })?;
                            drop(payload);
                            decompressed
                        }
                        None => payload,
                    };
                    let captured = serde_json::from_slice::<CapturedSession>(&json_bytes)?;
                    drop(json_bytes);
                    captured.into_parsed()?
                }
            };
            // Defensively strip inline images from older Workers before storage or repricing.
            crate::inline_images::strip_from_messages(&mut session.detail.messages);
            namespace(&mut session.head, node)?;
            session.detail.head = session.head.clone();
            for activity in &mut session.detail.file_activity {
                activity.project_identity_key = session.head.project_identity.key.clone();
                activity.reference = session.head.reference.clone();
            }
            let reference = session.head.reference.clone();
            let mut applied_delta = false;
            if let Some(base) = base {
                match inspect_delta_base(tx, &reference, base)? {
                    DeltaCheck::Mismatch => {
                        // This Hub no longer holds the state the delta extends; the Worker resends the Agent.
                        super::tasks::queue_rescan(
                            tx,
                            node,
                            std::slice::from_ref(&reference.agent_name),
                            "Session update did not match the Hub copy",
                        )?;
                        tx.execute("INSERT INTO hub_orphans VALUES(?,?,?,?) ON CONFLICT(node_id,agent,session_id) DO UPDATE SET payload=excluded.payload",params![node,reference.agent_name,reference.session_id,serde_json::to_string(operation)?])?;
                        if data.is_none() {
                            tx.execute(
                                "DELETE FROM hub_chunks WHERE node_id=? AND stream_id=? AND transfer_id=?",
                                params![node, stream, transfer_id],
                            )?;
                            ledger.remove_transfer(stream, transfer_id);
                        }
                        return Ok(None);
                    }
                    DeltaCheck::Fast {
                        keep,
                        previous_count,
                        previous_title,
                        prefix_digest,
                        stored_pricing,
                        existing_has_merged_pricing_models,
                    } => {
                        if let Some(delta_pricing) = crate::storage::reprice::reprice_delta_tail(
                            tx,
                            &mut session,
                            keep,
                            previous_count,
                            stored_pricing,
                            existing_has_merged_pricing_models,
                            pricing,
                        )? {
                            Cache::write_delta_session(
                                tx,
                                &mut session,
                                keep,
                                previous_count,
                                &previous_title,
                                prefix_digest,
                                delta_pricing,
                                reclaim_connection,
                                facts_cache,
                            )?;
                            #[cfg(test)]
                            DELTA_FAST_PATH_HITS.with(|hits| hits.set(hits.get() + 1));
                            applied_delta = true;
                        }
                    }
                    DeltaCheck::Fallback => {}
                }
                if !applied_delta && !extend_from_base(tx, &mut session, base)? {
                    super::tasks::queue_rescan(
                        tx,
                        node,
                        std::slice::from_ref(&reference.agent_name),
                        "Session update did not match the Hub copy",
                    )?;
                    tx.execute("INSERT INTO hub_orphans VALUES(?,?,?,?) ON CONFLICT(node_id,agent,session_id) DO UPDATE SET payload=excluded.payload",params![node,reference.agent_name,reference.session_id,serde_json::to_string(operation)?])?;
                    if data.is_none() {
                        tx.execute(
                            "DELETE FROM hub_chunks WHERE node_id=? AND stream_id=? AND transfer_id=?",
                            params![node, stream, transfer_id],
                        )?;
                        ledger.remove_transfer(stream, transfer_id);
                    }
                    return Ok(None);
                }
            }
            if !applied_delta {
                session.detail.head = session.head.clone();
                crate::storage::reprice::reprice_session(&mut session, pricing);
                Cache::write_sessions(
                    tx,
                    std::slice::from_mut(&mut session),
                    &[],
                    None,
                    None,
                    reclaim_connection,
                    facts_cache,
                )?;
            }
            match messages {
                Some(state) => tx.execute(
                    "INSERT OR REPLACE INTO hub_message_bases VALUES(?,?,?,?,?)",
                    params![
                        reference.source_node_id,
                        reference.agent_name,
                        reference.session_id,
                        state.count,
                        state.digest
                    ],
                )?,
                None => tx.execute(
                    "DELETE FROM hub_message_bases WHERE node_id=? AND agent=? AND session_id=?",
                    params![
                        reference.source_node_id,
                        reference.agent_name,
                        reference.session_id
                    ],
                )?,
            };
            tx.execute(
                "DELETE FROM hub_orphans WHERE node_id=? AND agent=? AND session_id=?",
                params![node, reference.agent_name, reference.session_id],
            )?;
            if data.is_none() {
                tx.execute(
                    "DELETE FROM hub_chunks WHERE node_id=? AND stream_id=? AND transfer_id=?",
                    params![node, stream, transfer_id],
                )?;
                ledger.remove_transfer(stream, transfer_id);
            }
            Ok(Some(reference))
        }
        Operation::Metadata {
            head,
            cost_inputs,
            source_path,
        } => {
            Upload::take_prepared_error(stream, sequence, op_digest)?;
            let mut head = head.as_ref().clone();
            namespace(&mut head, node)?;
            if crate::storage::head_from_connection(tx, &head.reference)?.is_none() {
                let recovering: bool = tx.query_row(
                    "SELECT recovery_epoch IS NOT NULL FROM hub_nodes WHERE id=?",
                    [node],
                    |r| r.get(0),
                )?;
                ensure!(recovering, "SNAPSHOT_REQUIRED");
                tx.execute("INSERT INTO hub_orphans VALUES(?,?,?,?) ON CONFLICT(node_id,agent,session_id) DO UPDATE SET payload=excluded.payload",params![node,head.reference.agent_name,head.reference.session_id,serde_json::to_string(operation)?])?;
                return Ok(None);
            }
            head.stats.cost_inputs = cost_inputs.clone();
            update_metadata(tx, &mut head, source_path, pricing)?;
            let reference = head.reference;
            Ok(Some(reference))
        }
        Operation::Batch(_) => anyhow::bail!("Nested batch upload is not supported"),
    }
}

enum DeltaCheck {
    Mismatch,
    Fast {
        keep: usize,
        previous_count: usize,
        previous_title: String,
        prefix_digest: String,
        stored_pricing: Option<crate::storage::reprice::PricingState>,
        existing_has_merged_pricing_models: bool,
    },
    Fallback,
}

/// Validates a delta base against Hub state without loading prefix message bodies.
fn inspect_delta_base(
    tx: &Transaction<'_>,
    reference: &SessionReference,
    base: &crate::sync::SnapshotBase,
) -> Result<DeltaCheck> {
    let stored: Option<(u32, String)> = tx
        .query_row(
            "SELECT message_count,digest FROM hub_message_bases WHERE node_id=? AND agent=? AND session_id=?",
            params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if base.keep > base.previous.count
        || stored.as_ref() != Some(&(base.previous.count, base.previous.digest.clone()))
    {
        return Ok(DeltaCheck::Mismatch);
    }
    let Some((previous_title, raw_meta, existing_has_merged_pricing_models)): Option<(
        String,
        Option<String>,
        bool,
    )> = tx
        .query_row(
            "SELECT title,meta_json,has_merged_pricing_models FROM sessions \
             WHERE source_node_id=? AND agent_name=? AND session_id=? AND publication_id IS NULL",
            params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
    else {
        return Ok(DeltaCheck::Mismatch);
    };
    let Some(indexed_count): Option<i64> = tx
        .query_row(
            "SELECT indexed_message_count FROM session_documents \
             WHERE source_node_id=? AND agent_name=? AND session_id=?",
            params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ],
            |r| r.get(0),
        )
        .optional()?
    else {
        return Ok(DeltaCheck::Mismatch);
    };
    let expected_count = i64::from(base.previous.count);
    if indexed_count != expected_count {
        return Ok(DeltaCheck::Mismatch);
    }
    if base.keep == 0 {
        return Ok(DeltaCheck::Fallback);
    }
    // Check boundary indices via O(log N) seeks instead of scanning all N message index entries.
    let min_index: Option<i64> = tx
        .prepare_cached(
            "SELECT message_index FROM messages \
             WHERE source_node_id=? AND agent_name=? AND session_id=? \
             ORDER BY message_index ASC LIMIT 1",
        )?
        .query_row(
            params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ],
            |r| r.get(0),
        )
        .optional()?;
    let max_index: Option<i64> = tx
        .prepare_cached(
            "SELECT message_index FROM messages \
             WHERE source_node_id=? AND agent_name=? AND session_id=? \
             ORDER BY message_index DESC LIMIT 1",
        )?
        .query_row(
            params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ],
            |r| r.get(0),
        )
        .optional()?;
    if min_index != Some(0) || max_index != Some(expected_count - 1) {
        return Ok(DeltaCheck::Fallback);
    }
    let pending: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM pending_reindex WHERE source_node_id=? AND agent_name=? AND session_id=?)",
        params![
            reference.source_node_id,
            reference.agent_name,
            reference.session_id
        ],
        |r| r.get(0),
    )?;
    if pending {
        return Ok(DeltaCheck::Fallback);
    }
    let Some(raw_meta) = raw_meta else {
        return Ok(DeltaCheck::Fallback);
    };
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct DeltaMeta {
        parser_version: Option<String>,
        #[serde(default)]
        rust_pricing_revision: i64,
        rust_pricing: Option<crate::storage::reprice::PricingState>,
    }
    let Ok(metadata) = serde_json::from_str::<DeltaMeta>(&raw_meta) else {
        return Ok(DeltaCheck::Fallback);
    };
    if metadata.parser_version.as_deref()
        != Some(crate::agents::parser_version(&reference.agent_name))
        || metadata.rust_pricing_revision != 0
    {
        return Ok(DeltaCheck::Fallback);
    }
    let stored_pricing = metadata.rust_pricing;
    let prefix_row: Option<(Option<String>, i64)> = tx
        .query_row(
            "SELECT content_chain_digest, parts_format_version FROM messages \
             WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index=?",
            params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id,
                i64::from(base.keep) - 1
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((Some(prefix_digest), parts_format_version)) = prefix_row else {
        return Ok(DeltaCheck::Fallback);
    };
    if parts_format_version < 1 {
        return Ok(DeltaCheck::Fallback);
    }
    Ok(DeltaCheck::Fast {
        keep: base.keep as usize,
        previous_count: base.previous.count as usize,
        previous_title,
        prefix_digest,
        stored_pricing,
        existing_has_merged_pricing_models,
    })
}

/// Prepends the stored messages a delta keeps, if the Hub copy is the state the Worker built on.
fn extend_from_base(
    tx: &Transaction<'_>,
    session: &mut crate::agents::ParsedSession,
    base: &crate::sync::SnapshotBase,
) -> Result<bool> {
    let reference = &session.head.reference;
    let stored: Option<(u32, String)> = tx
        .query_row(
            "SELECT message_count,digest FROM hub_message_bases WHERE node_id=? AND agent=? AND session_id=?",
            params![reference.source_node_id, reference.agent_name, reference.session_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if base.keep > base.previous.count
        || stored.as_ref() != Some(&(base.previous.count, base.previous.digest.clone()))
    {
        return Ok(false);
    }
    let Some(head) = crate::storage::head_from_connection(tx, reference)? else {
        return Ok(false);
    };
    let Some(detail) = crate::storage::detail_from_connection(tx, head.clone())? else {
        return Ok(false);
    };
    if detail.messages.len() != base.previous.count as usize {
        return Ok(false);
    }
    let raw: String = tx.query_row(
        "SELECT meta_json FROM sessions WHERE source_node_id=? AND agent_name=? AND session_id=?",
        params![
            reference.source_node_id,
            reference.agent_name,
            reference.session_id
        ],
        |r| r.get(0),
    )?;
    let metadata: serde_json::Value = serde_json::from_str(&raw)?;
    let mut stored = crate::agents::ParsedSession {
        head,
        detail,
        source: session.source.clone(),
    };
    crate::storage::reprice::restore_inputs(&mut stored, &metadata["rustPricing"])?;
    let mut messages = stored.detail.messages;
    messages.truncate(base.keep as usize);
    messages.append(&mut session.detail.messages);
    session.detail.messages = messages;
    Ok(true)
}

fn update_metadata(
    tx: &Transaction<'_>,
    head: &mut SessionHead,
    source: &str,
    pricing: &Pricing,
) -> Result<()> {
    let (mut metadata, previous_title): (serde_json::Value, String) = {
        let (raw, title): (String, String) = tx.query_row(
            "SELECT meta_json,title FROM sessions WHERE source_node_id=? AND agent_name=? AND session_id=?",
            params![
                head.reference.source_node_id,
                head.reference.agent_name,
                head.reference.session_id
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        (serde_json::from_str(&raw)?, title)
    };
    let has_unmatched_pricing_meta =
        crate::storage::reprice::reprice_head(head, pricing, &mut metadata["rustPricing"])?;
    let has_head_pricing_inputs = metadata["rustPricing"]["head"]["inputs"]
        .as_array()
        .is_some_and(|inputs| !inputs.is_empty());
    crate::storage::reprice::invalidate_other_generation(tx, pricing.generation())?;
    metadata["sourcePath"] = source.into();
    let reference = &head.reference;
    let head_metadata = crate::storage::snapshot::HeadMetadata::encode(head)?;
    tx.execute("UPDATE sessions SET message_count=?,title=?,source_path=?,directory=?,project_identity_kind=?,project_identity_key=?,project_display_name=?,project_identity_resolver_revision=?,project_identity_input_signature=?,time_created=?,time_updated=?,activity_time=?,parent_agent_name=?,parent_session_id=?,total_input_tokens=?,total_output_tokens=?,total_cache_read_tokens=?,total_cache_create_tokens=?,total_tokens=?,total_cost=?,cost_source=?,model_usage_json=?,smart_tags_json=?,smart_tags_source_updated_at=?,smart_tags_classifier_revision=?,meta_json=?,head_meta_json=?,has_unmatched_pricing_meta=?,has_head_pricing_inputs=? WHERE source_node_id=? AND agent_name=? AND session_id=?",
        params![head.stats.message_count as i64,head.title,source,head.directory,head.project_identity.kind,head.project_identity.key,head.project_identity.display_name,head.project_identity_resolver_revision,head.project_identity_input_signature,head.time_created,head.time_updated,head.time_updated,head.parent_reference.as_ref().map(|p|&p.agent_name),head.parent_reference.as_ref().map(|p|&p.session_id),head.stats.total_input_tokens,head.stats.total_output_tokens,head.stats.total_cache_read_tokens,head.stats.total_cache_create_tokens,head.stats.total_tokens,head.stats.total_cost,head.stats.cost_source.as_ref().map(|v|v.as_str()),head.model_usage.as_ref().map(serde_json::to_string).transpose()?,serde_json::to_string(&head.smart_tags)?,head.smart_tags_source_updated_at,head.smart_tags_classifier_revision,serde_json::to_string(&metadata)?,head_metadata,has_unmatched_pricing_meta,has_head_pricing_inputs,reference.source_node_id,reference.agent_name,reference.session_id])?;
    let content_hash = crate::storage::facts::content_hash(head)?;
    if previous_title != head.title {
        crate::storage::search_text::index_title_for_reference(tx, reference, &head.title)?;
        tx.execute(
            "UPDATE session_documents SET content_hash=?,title=? WHERE source_node_id=? AND agent_name=? AND session_id=?",
            params![
                content_hash,
                head.title,
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ],
        )?;
    } else {
        tx.execute(
            "UPDATE session_documents SET content_hash=? WHERE source_node_id=? AND agent_name=? AND session_id=?",
            params![
                content_hash,
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ],
        )?;
    }
    tx.execute("UPDATE session_file_activity SET project_identity_key=? WHERE source_node_id=? AND agent_name=? AND session_id=?",params![head.project_identity.key,reference.source_node_id,reference.agent_name,reference.session_id])?;
    tx.execute("INSERT INTO cache_meta VALUES('analytics_revision','1') ON CONFLICT(key) DO UPDATE SET value=CAST(value AS INTEGER)+1",[])?;
    Ok(())
}
