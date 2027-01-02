mod local;
mod snapshot;
use super::{Operation, PAYLOAD_VERSION, capture::CapturedSessionRef};
use crate::{
    agents::{SessionRecord, dsh::AttachmentReferences},
    runtime::ScanBatch,
    storage::source_fingerprints::{self, SourceFingerprints, SourceStateDelta},
};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{path::Path, time::Duration};

pub(crate) const CHUNK_BYTES: usize = 256 * 1024;
const WORKER_SCHEMA_VERSION: i64 = 4;
const OP_KIND_METADATA: i64 = 0;
const OP_KIND_CHUNK: i64 = 1;
const OP_KIND_COMMIT: i64 = 2;

fn op_kind(operation: &Operation) -> i64 {
    match operation {
        Operation::Metadata { .. } => OP_KIND_METADATA,
        Operation::SnapshotChunk { .. } => OP_KIND_CHUNK,
        Operation::SnapshotCommit { .. } => OP_KIND_COMMIT,
        Operation::Batch(_) => {
            unreachable!("batch operations are never persisted in worker_outbox")
        }
    }
}

pub struct WorkerStore {
    db: Connection,
}

/// What a Worker decided about the standalone history on its machine. Unset
/// until the Worker is paired and the decision is made; never changes after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryChoice {
    /// Queued for upload as this Worker's own sessions.
    Import,
    /// Left in the standalone database.
    Ignore,
    /// The same-machine Hub already holds it; its scan progress was adopted.
    Local,
}

impl HistoryChoice {
    fn as_str(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Ignore => "ignore",
            Self::Local => "local",
        }
    }

    fn parse(value: &str) -> Result<Self> {
        [Self::Import, Self::Ignore, Self::Local]
            .into_iter()
            .find(|choice| choice.as_str() == value)
            .with_context(|| format!("Unknown history choice {value:?} in Worker state"))
    }
}

pub struct PendingUpload {
    pub sequence: i64,
    pub payload_version: u32,
    pub operation: Operation,
    pub digest: String,
}

pub struct PendingRawUpload {
    pub sequence: i64,
    pub payload_version: u32,
    pub digest: String,
    pub operation_json: Box<serde_json::value::RawValue>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct QueueStatus {
    #[ts(type = "number")]
    pub batches: i64,
    #[ts(type = "number")]
    pub bytes: i64,
    #[ts(type = "number | null")]
    pub oldest_at: Option<i64>,
}

pub(crate) struct SourceBaseline {
    pub state: Option<Value>,
    pub fingerprints: SourceFingerprints,
    pub complete: bool,
    pub sessions: Vec<SessionRecord>,
}

pub(crate) fn digest(bytes: &[u8]) -> String {
    crate::hash::hex(&Sha256::digest(bytes))
}

fn enqueue(tx: &Transaction<'_>, operation: &Operation) -> Result<()> {
    let payload = serde_json::to_vec(operation)?;
    let payload_digest = digest(&payload);
    let created_at = chrono::Utc::now().timestamp_millis();
    let payload_bytes = i64::try_from(payload.len())?;
    let kind = op_kind(operation);
    tx.execute(
        "INSERT INTO worker_outbox(payload_version,digest,created_at,payload) VALUES(?,?,?,?)",
        params![PAYLOAD_VERSION, payload_digest, created_at, payload],
    )?;
    let sequence = tx.last_insert_rowid();
    ensure!(
        sequence <= 9_007_199_254_740_991,
        "Upload sequence exhausted"
    );
    tx.execute(
        "INSERT INTO worker_outbox_meta(sequence,payload_version,digest,created_at,payload_bytes,op_kind) VALUES(?,?,?,?,?,?)",
        params![
            sequence,
            PAYLOAD_VERSION,
            payload_digest,
            created_at,
            payload_bytes,
            kind
        ],
    )?;
    tx.execute(
        "UPDATE worker_queue_stats SET pending_batches=pending_batches+1,pending_bytes=pending_bytes+? WHERE id=1",
        [payload_bytes],
    )?;
    Ok(())
}

impl WorkerStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(false)
                .mode(0o600)
                .open(path)?;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(&format!(
            "PRAGMA journal_mode=WAL; PRAGMA journal_size_limit={}; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;",
            crate::storage::WAL_JOURNAL_SIZE_LIMIT,
        ))?;
        let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        ensure!(
            (0..=WORKER_SCHEMA_VERSION).contains(&version),
            "Unsupported Worker state schema {version}"
        );
        // A drained backlog leaves the queue file at its high-water mark; compaction is best effort.
        if crate::storage::sparse_pages(&db, crate::storage::COMPACT_MIN_FREE_PAGES)?.is_some() {
            let _ = db.execute_batch("VACUUM");
        }
        if version == 0 {
            let tx = db.unchecked_transaction()?;
            tx.execute_batch("CREATE TABLE worker_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);
                CREATE TABLE worker_sources(agent TEXT PRIMARY KEY,state TEXT,checkpoint TEXT,complete INTEGER NOT NULL);
                CREATE TABLE worker_source_fingerprints(agent TEXT NOT NULL,kind TEXT NOT NULL,entry_key TEXT NOT NULL,fingerprint TEXT NOT NULL,PRIMARY KEY(agent,kind,entry_key));
                CREATE TABLE worker_sessions(agent TEXT NOT NULL,session_id TEXT NOT NULL,head TEXT NOT NULL,source TEXT NOT NULL,attachments TEXT NOT NULL,content_hash TEXT NOT NULL,metadata_hash TEXT NOT NULL,message_digests BLOB,PRIMARY KEY(agent,session_id));
                CREATE TABLE worker_outbox(sequence INTEGER PRIMARY KEY AUTOINCREMENT,payload_version INTEGER NOT NULL,digest TEXT NOT NULL,created_at INTEGER NOT NULL,payload BLOB NOT NULL);
                CREATE TABLE worker_outbox_meta(sequence INTEGER PRIMARY KEY,payload_version INTEGER NOT NULL,digest TEXT NOT NULL,created_at INTEGER NOT NULL,payload_bytes INTEGER NOT NULL,op_kind INTEGER NOT NULL);
                CREATE TABLE worker_queue_stats(id INTEGER PRIMARY KEY CHECK(id=1),pending_batches INTEGER NOT NULL,pending_bytes INTEGER NOT NULL);
                INSERT INTO worker_queue_stats VALUES(1,0,0);
                PRAGMA user_version=4;")?;
            tx.execute(
                "INSERT INTO worker_meta VALUES('stream_id',?)",
                [uuid::Uuid::new_v4().to_string()],
            )?;
            tx.execute(
                "INSERT INTO worker_meta VALUES('confirmed_sequence','0')",
                [],
            )?;
            tx.commit()?;
        } else if version < WORKER_SCHEMA_VERSION {
            let mut db = db;
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            if version == 1 {
                // Schema 2 adds per-message digests; releases before it refuse the file.
                tx.execute_batch("ALTER TABLE worker_sessions ADD COLUMN message_digests BLOB;")?;
            }
            if version < 3 {
                tx.execute_batch(
                    "CREATE TABLE IF NOT EXISTS worker_source_fingerprints(agent TEXT NOT NULL,kind TEXT NOT NULL,entry_key TEXT NOT NULL,fingerprint TEXT NOT NULL,PRIMARY KEY(agent,kind,entry_key));",
                )?;
                migrate_worker_source_fingerprints(&tx)?;
            }
            if version < 4 {
                migrate_outbox_stats(&tx)?;
            }
            tx.pragma_update(None, "user_version", WORKER_SCHEMA_VERSION)?;
            tx.commit()?;
            return Self::finish_open(db, path);
        }
        Self::finish_open(db, path)
    }

    fn finish_open(db: Connection, path: &Path) -> Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for suffix in ["", "-wal", "-shm"] {
                let file = std::path::PathBuf::from(format!("{}{suffix}", path.display()));
                if file.exists() {
                    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600))?;
                }
            }
        }
        let _ = path;
        Ok(Self { db })
    }

    pub(crate) fn open_read_only(path: &Path) -> Result<Self> {
        let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(Duration::from_secs(5))?;
        let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        ensure!(
            version == WORKER_SCHEMA_VERSION,
            "Read-only Worker state requires schema {WORKER_SCHEMA_VERSION}, found {version}"
        );
        Ok(Self { db })
    }

    pub fn last_scan_success(&self) -> Result<Option<i64>> {
        let value: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM worker_meta WHERE key='last_scan_success'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        value
            .map(|value| value.parse().map_err(Into::into))
            .transpose()
    }

    pub fn record_scan_success(&mut self) -> Result<()> {
        self.db.execute("INSERT INTO worker_meta VALUES('last_scan_success',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [chrono::Utc::now().timestamp_millis().to_string()])?;
        Ok(())
    }

    pub fn collection_complete(&self, agents: &[String]) -> Result<bool> {
        for agent in agents {
            let complete: bool = self.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM worker_sources WHERE agent=? AND complete=1)",
                [agent],
                |r| r.get(0),
            )?;
            if !complete {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn pause_reason(&self) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row(
                "SELECT value FROM worker_meta WHERE key='pause_reason'",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn set_pause(&mut self, reason: Option<&str>) -> Result<()> {
        if let Some(reason) = reason {
            self.db.execute("INSERT INTO worker_meta VALUES('pause_reason',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[reason])?;
        } else {
            self.db
                .execute("DELETE FROM worker_meta WHERE key='pause_reason'", [])?;
        }
        Ok(())
    }

    pub fn recovery(&self) -> Result<Option<super::Recovery>> {
        let raw: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM worker_meta WHERE key='recovery'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        raw.map(|raw| serde_json::from_str(&raw).map_err(Into::into))
            .transpose()
    }

    pub fn prepare_recovery(&mut self, epoch: &str) -> Result<super::Recovery> {
        let previous_stream = if let Some(recovery) = self.recovery()? {
            if recovery.epoch == epoch {
                return Ok(recovery);
            }
            // The Hub may still own the original stream if it never accepted the pending recovery.
            recovery.previous_stream
        } else {
            self.stream_id()?
        };
        let recovery = super::Recovery {
            epoch: epoch.into(),
            previous_stream,
            new_stream: uuid::Uuid::new_v4().to_string(),
        };
        let tx = self.db.transaction()?;
        reset_queue(&tx, &recovery.new_stream)?;
        tx.execute("DELETE FROM worker_meta WHERE key='rescan'", [])?;
        tx.execute(
            "INSERT INTO worker_meta VALUES('recovery',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [serde_json::to_string(&recovery)?],
        )?;
        tx.commit()?;
        Ok(recovery)
    }

    pub fn finish_recovery(&mut self, origin: &str, grant: &super::PairingGrant) -> Result<()> {
        let recovery = self.recovery()?.context("No pending recovery")?;
        ensure!(recovery.epoch == grant.epoch, "Recovery epoch mismatch");
        let tx = self.db.transaction()?;
        tx.execute(
            "UPDATE worker_meta SET value=? WHERE key='binding'",
            [serde_json::to_string(&(origin, grant))?],
        )?;
        tx.execute("DELETE FROM worker_meta WHERE key='recovery'", [])?;
        tx.commit()?;
        Ok(())
    }

    pub fn rescan_progress(&self) -> Result<Option<super::RescanProgress>> {
        let raw: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM worker_meta WHERE key='rescan'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        raw.map(|raw| serde_json::from_str(&raw).map_err(Into::into))
            .transpose()
    }

    pub fn begin_rescan(
        &mut self,
        request: &super::RescanRequest,
        enabled: &[String],
    ) -> Result<bool> {
        if self
            .rescan_progress()?
            .is_some_and(|progress| progress.id == request.id)
        {
            return Ok(false);
        }
        let agents = if request.agents.is_empty() {
            enabled.to_vec()
        } else {
            request.agents.clone()
        };
        let unavailable = agents.iter().find(|agent| {
            !enabled.contains(agent)
                || request
                    .required_revisions
                    .get(*agent)
                    .is_none_or(|revision| revision != crate::agents::parser_version(agent))
        });
        let progress = super::RescanProgress {
            id: request.id.clone(),
            pending_agents: agents.clone(),
            target_sequence: None,
            error: unavailable
                .map(|agent| format!("Agent {agent} is disabled or requires a Worker upgrade")),
        };
        let tx = self.db.transaction()?;
        if progress.error.is_none() {
            for agent in &agents {
                tx.execute("DELETE FROM worker_sources WHERE agent=?", [agent])?;
                tx.execute(
                    "DELETE FROM worker_source_fingerprints WHERE agent=?",
                    [agent],
                )?;
                tx.execute(
                    "UPDATE worker_sessions SET content_hash='',metadata_hash='',message_digests=NULL WHERE agent=?",
                    [agent],
                )?;
            }
        }
        tx.execute("INSERT INTO worker_meta VALUES('rescan',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[serde_json::to_string(&progress)?])?;
        tx.commit()?;
        Ok(progress.error.is_none())
    }

    pub fn rescan_scan_progress(&self) -> Result<Option<super::RescanScanProgress>> {
        let Some(progress) = self.rescan_progress()? else {
            return Ok(None);
        };
        if progress.error.is_some() || progress.target_sequence.is_some() {
            return Ok(None);
        }
        for agent in progress.pending_agents {
            let counts: Option<(Option<i64>, Option<i64>)> = self.db.query_row(
                "SELECT json_extract(checkpoint,'$.offset'),json_extract(checkpoint,'$.total') FROM worker_sources WHERE agent=? AND complete=0",
                [&agent],
                |row| Ok((row.get(0)?, row.get(1)?)),
            ).optional()?;
            if let Some((Some(completed), Some(total))) = counts
                && total > 0
                && completed >= 0
                && completed <= total
            {
                return Ok(Some(super::RescanScanProgress {
                    id: progress.id,
                    agent,
                    completed,
                    total,
                }));
            }
        }
        Ok(None)
    }

    pub fn history_choice(&self) -> Result<Option<HistoryChoice>> {
        let stored: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM worker_meta WHERE key='history_choice'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        stored.as_deref().map(HistoryChoice::parse).transpose()
    }

    pub fn finish_history_import(&mut self, choice: HistoryChoice) -> Result<()> {
        ensure!(
            choice != HistoryChoice::Local,
            "Local history is adopted together with its scan progress"
        );
        self.db.execute("INSERT INTO worker_meta VALUES('history_choice',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[choice.as_str()])?;
        Ok(())
    }

    pub fn binding(&self) -> Result<Option<(String, super::PairingGrant)>> {
        let raw: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM worker_meta WHERE key='binding'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        raw.map(|raw| serde_json::from_str(&raw).map_err(Into::into))
            .transpose()
    }

    pub fn bind(&mut self, origin: &str, grant: &super::PairingGrant) -> Result<()> {
        ensure!(
            self.binding()?.is_none(),
            "Worker is already paired; retain its queue and binding"
        );
        self.db.execute(
            "INSERT INTO worker_meta VALUES('binding',?)",
            [serde_json::to_string(&(origin, grant))?],
        )?;
        Ok(())
    }

    pub fn update_origin(&mut self, origin: &str) -> Result<()> {
        let (_, grant) = self.binding()?.context("Worker is not paired")?;
        self.db.execute(
            "UPDATE worker_meta SET value=? WHERE key='binding'",
            [serde_json::to_string(&(origin, grant))?],
        )?;
        Ok(())
    }

    pub fn rebind(&mut self, origin: &str, grant: &super::PairingGrant) -> Result<()> {
        let recovery = super::Recovery {
            epoch: grant.epoch.clone(),
            previous_stream: self.stream_id()?,
            new_stream: uuid::Uuid::new_v4().to_string(),
        };
        let tx = self.db.transaction()?;
        reset_queue(&tx, &recovery.new_stream)?;
        tx.execute(
            "DELETE FROM worker_meta WHERE key IN ('rescan','recovery','pause_reason')",
            [],
        )?;
        tx.execute(
            "INSERT INTO worker_meta VALUES('recovery',?)",
            [serde_json::to_string(&recovery)?],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO worker_meta VALUES('binding',?)",
            [serde_json::to_string(&(origin, grant))?],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn stream_id(&self) -> Result<String> {
        Ok(self.db.query_row(
            "SELECT value FROM worker_meta WHERE key='stream_id'",
            [],
            |r| r.get(0),
        )?)
    }

    pub fn confirmed_sequence(&self) -> Result<i64> {
        let value: String = self.db.query_row(
            "SELECT value FROM worker_meta WHERE key='confirmed_sequence'",
            [],
            |r| r.get(0),
        )?;
        Ok(value.parse()?)
    }

    pub fn checkpoint(&self, agent: &str) -> Result<Option<Value>> {
        let raw: Option<String> = self
            .db
            .query_row(
                "SELECT checkpoint FROM worker_sources WHERE agent=?",
                [agent],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        raw.map(|raw| serde_json::from_str(&raw).map_err(Into::into))
            .transpose()
    }

    pub(crate) fn baseline(&self, agent: &str) -> Result<SourceBaseline> {
        let saved: Option<(Option<String>, bool)> = self
            .db
            .query_row(
                "SELECT state,complete FROM worker_sources WHERE agent=?",
                [agent],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (state, complete) = saved.unwrap_or_default();
        let mut query = self.db.prepare(
            "SELECT head,source,attachments FROM worker_sessions WHERE agent=? ORDER BY rowid",
        )?;
        let raw = query
            .query_map([agent], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let sessions = raw
            .into_iter()
            .map(|(head, source, attachments)| {
                Ok(SessionRecord {
                    head: serde_json::from_str(&head)?,
                    source: source.into(),
                    attachments: serde_json::from_str(&attachments)?,
                })
            })
            .collect::<Result<_>>()?;
        let state: Option<Value> = state.map(|s| serde_json::from_str(&s)).transpose()?;
        let mut fingerprints = state
            .as_ref()
            .map(source_fingerprints::parse_inline_fields)
            .unwrap_or_default();
        fingerprints.merge_from(source_fingerprints::load(
            &self.db,
            "worker_source_fingerprints",
            "agent",
            agent,
        )?);
        Ok(SourceBaseline {
            state,
            fingerprints,
            complete,
            sessions,
        })
    }

    pub(crate) fn load_sessions_by_ids(
        &self,
        agent: &str,
        session_ids: &[&str],
    ) -> Result<Vec<SessionRecord>> {
        if session_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut query = self.db.prepare(
            "SELECT head,source,attachments FROM worker_sessions WHERE agent=?1 AND session_id=?2",
        )?;
        let mut sessions = Vec::with_capacity(session_ids.len());
        let mut seen = std::collections::HashSet::with_capacity(session_ids.len());
        for &session_id in session_ids {
            if !seen.insert(session_id) {
                continue;
            }
            if let Some((head, source, attachments)) = query
                .query_row(params![agent, session_id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })
                .optional()?
            {
                sessions.push(SessionRecord {
                    head: serde_json::from_str(&head)?,
                    source: source.into(),
                    attachments: serde_json::from_str(&attachments)?,
                });
            }
        }
        Ok(sessions)
    }

    pub fn save_batch(&mut self, agent: &str, batch: &mut ScanBatch) -> Result<()> {
        let tx = self.db.transaction()?;
        for session in &batch.sessions {
            ensure!(
                session.head.reference.agent_name == agent,
                "Scan batch contains a different Agent"
            );
            let captured = CapturedSessionRef::new(session);
            let digests = snapshot::session_digests(
                &session.detail.messages,
                &session.detail.file_activity,
                &captured.message_cost_inputs,
            )?;
            let content_hash = digests.content;
            let mut head = session.head.clone();
            let cost_inputs = std::mem::take(&mut head.stats.cost_inputs);
            let metadata = Operation::Metadata {
                head: Box::new(head),
                cost_inputs,
                source_path: captured.source_path.to_string(),
            };
            let metadata_bytes = serde_json::to_vec(&metadata)?;
            let metadata_hash = digest(&metadata_bytes);
            let previous: Option<(String, String, String, Option<Vec<u8>>)> = tx
                .query_row(
                    "SELECT content_hash,metadata_hash,source,message_digests FROM worker_sessions WHERE agent=? AND session_id=?",
                    params![agent, session.head.reference.session_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            if previous.as_ref().is_some_and(
                |(prev_content, prev_metadata, prev_source, prev_digests)| {
                    *prev_content == content_hash
                        && *prev_metadata == metadata_hash
                        && prev_source.as_str() == captured.source_path.as_ref()
                        && prev_digests.is_some()
                },
            ) {
                continue;
            }
            let state = super::MessageState {
                count: u32::try_from(digests.chain.len())?,
                digest: digests
                    .chain
                    .last()
                    .map(|digest| crate::hash::hex(digest))
                    .unwrap_or_default(),
            };
            if previous
                .as_ref()
                .is_none_or(|(content, _, _, _)| *content != content_hash)
                || previous
                    .as_ref()
                    .is_some_and(|(_, hash, _, _)| *hash != metadata_hash)
                    && metadata_bytes.len() > CHUNK_BYTES
            {
                let base = previous
                    .as_ref()
                    .and_then(|(_, _, _, sent)| sent.as_deref())
                    .and_then(|sent| delta_base(sent, &digests.chain));
                match base {
                    Some(base) => snapshot::enqueue_snapshot(
                        &tx,
                        &CapturedSessionRef::tail(session, base.keep as usize),
                        Some(base),
                        Some(state),
                    )?,
                    None => snapshot::enqueue_snapshot(&tx, &captured, None, Some(state))?,
                }
            } else if previous
                .as_ref()
                .is_some_and(|(_, metadata, _, _)| *metadata != metadata_hash)
            {
                enqueue(&tx, &metadata)?;
            }
            let attachments = if agent == "dsh" {
                AttachmentReferences::from_messages(&session.detail.messages)
            } else {
                AttachmentReferences::default()
            };
            tx.execute("INSERT INTO worker_sessions(agent,session_id,head,source,attachments,content_hash,metadata_hash,message_digests) VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(agent,session_id) DO UPDATE SET head=excluded.head,source=excluded.source,attachments=excluded.attachments,content_hash=excluded.content_hash,metadata_hash=excluded.metadata_hash,message_digests=excluded.message_digests",
                params![agent,session.head.reference.session_id,serde_json::to_string(&session.head)?,captured.source_path,serde_json::to_string(&attachments)?,content_hash,metadata_hash,digests.chain.concat()])?;
        }
        let source_state = batch
            .checkpoint
            .as_ref()
            .and_then(|v| v.get("sourceState"))
            .map(|state| {
                serde_json::to_string(source_fingerprints::strip_metadata_state(state).as_ref())
            })
            .transpose()?;
        if let Some(delta) = batch
            .checkpoint
            .as_ref()
            .and_then(|v| v.get("sourceStateDelta"))
        {
            let delta: SourceStateDelta = serde_json::from_value(delta.clone())?;
            source_fingerprints::apply(&tx, "worker_source_fingerprints", "agent", agent, &delta)?;
        }
        let checkpoint = if batch.complete {
            None
        } else {
            batch
                .checkpoint
                .as_ref()
                .map(|checkpoint| {
                    serde_json::to_string(
                        source_fingerprints::strip_checkpoint_delta(checkpoint).as_ref(),
                    )
                })
                .transpose()?
        };
        // Idle rounds resend the same state; skipping the no-op update avoids rewriting it.
        tx.execute("INSERT INTO worker_sources VALUES(?,?,?,?) ON CONFLICT(agent) DO UPDATE SET state=COALESCE(excluded.state,worker_sources.state),checkpoint=excluded.checkpoint,complete=excluded.complete WHERE worker_sources.state IS NOT COALESCE(excluded.state,worker_sources.state) OR worker_sources.checkpoint IS NOT excluded.checkpoint OR worker_sources.complete IS NOT excluded.complete",
            params![agent,source_state,checkpoint,batch.complete])?;
        let progress: Option<String> = tx
            .query_row(
                "SELECT value FROM worker_meta WHERE key='rescan'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(raw) = progress {
            let mut progress: super::RescanProgress = serde_json::from_str(&raw)?;
            if batch.complete && progress.error.is_none() && progress.target_sequence.is_none() {
                progress.pending_agents.retain(|pending| pending != agent);
                if progress.pending_agents.is_empty() {
                    progress.target_sequence = Some(tx.query_row("SELECT COALESCE((SELECT MAX(sequence) FROM worker_outbox_meta),CAST((SELECT value FROM worker_meta WHERE key='confirmed_sequence') AS INTEGER))",[],|r|r.get(0))?);
                }
                tx.execute(
                    "UPDATE worker_meta SET value=? WHERE key='rescan'",
                    [serde_json::to_string(&progress)?],
                )?;
            }
        }
        tx.commit()?;
        batch.on_reject.take();
        Ok(())
    }

    pub fn next_upload(&self) -> Result<Option<PendingUpload>> {
        let raw: Option<(i64,u32,Vec<u8>,String)> = self.db.query_row("SELECT sequence,payload_version,payload,digest FROM worker_outbox WHERE sequence>CAST((SELECT value FROM worker_meta WHERE key='confirmed_sequence') AS INTEGER) ORDER BY sequence LIMIT 1", [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
        raw.map(|(sequence,payload_version,payload,digest)| {
            ensure!(payload_version == PAYLOAD_VERSION, "Unsupported queued payload version {payload_version}; preserve the queue and upgrade Worker");
            ensure!(super::worker_store::digest(&payload) == digest, "Queued payload checksum mismatch; preserve the queue for recovery");
            let operation: Operation = serde_json::from_slice(&payload)?;
            // The Hub checks the digest against its own serialization; only Metadata holds Value fields that can drop `Some(null)` on round trip.
            let digest = match operation {
                Operation::Metadata { .. } => {
                    super::worker_store::digest(&serde_json::to_vec(&operation)?)
                }
                Operation::SnapshotChunk { .. } | Operation::SnapshotCommit { .. } => digest,
                Operation::Batch(_) => unreachable!("batch operations are never persisted"),
            };
            Ok(PendingUpload { sequence,payload_version,operation,digest })
        }).transpose()
    }

    pub fn next_upload_batch(
        &self,
        max_ops: usize,
        max_raw_bytes: usize,
    ) -> Result<Vec<PendingRawUpload>> {
        let confirmed = self.confirmed_sequence()?;
        let limit = max_ops.max(1) as i64;
        let mut meta_stmt = self.db.prepare_cached(
            "SELECT sequence,payload_version,digest,payload_bytes,op_kind FROM worker_outbox_meta WHERE sequence>? ORDER BY sequence LIMIT ?",
        )?;
        let candidates = meta_stmt
            .query_map(params![confirmed, limit], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, u32>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        let mut chosen_len = 0usize;
        let mut total_bytes = 0usize;
        for (_, _, _, payload_bytes, _) in &candidates {
            let size = usize::try_from((*payload_bytes).max(0)).unwrap_or(usize::MAX);
            if chosen_len > 0 && total_bytes.saturating_add(size) > max_raw_bytes {
                break;
            }
            total_bytes = total_bytes.saturating_add(size);
            chosen_len += 1;
        }
        let last_sequence = candidates[chosen_len - 1].0;
        let mut payload_stmt = self.db.prepare_cached(
            "SELECT sequence,payload FROM worker_outbox WHERE sequence>? AND sequence<=? ORDER BY sequence",
        )?;
        let payloads = payload_stmt
            .query_map(params![confirmed, last_sequence], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        ensure!(
            payloads.len() == chosen_len,
            "Queued payload metadata mismatch; preserve the queue for recovery"
        );
        let mut batch = Vec::with_capacity(chosen_len);
        for ((sequence, payload_version, stored_digest, _, kind), (payload_seq, payload)) in
            candidates.into_iter().take(chosen_len).zip(payloads)
        {
            ensure!(
                sequence == payload_seq,
                "Queued payload metadata mismatch; preserve the queue for recovery"
            );
            ensure!(
                payload_version == PAYLOAD_VERSION,
                "Unsupported queued payload version {payload_version}; preserve the queue and upgrade Worker"
            );
            ensure!(
                super::worker_store::digest(&payload) == stored_digest,
                "Queued payload checksum mismatch; preserve the queue for recovery"
            );
            if kind == OP_KIND_METADATA {
                let operation: Operation = serde_json::from_slice(&payload)?;
                let normalized = serde_json::to_string(&operation)?;
                let normalized_digest = super::worker_store::digest(normalized.as_bytes());
                let operation_json = serde_json::value::RawValue::from_string(normalized)?;
                batch.push(PendingRawUpload {
                    sequence,
                    payload_version,
                    digest: normalized_digest,
                    operation_json,
                });
            } else {
                let json = String::from_utf8(payload).context(
                    "Queued payload is not valid UTF-8; preserve the queue for recovery",
                )?;
                let operation_json = serde_json::value::RawValue::from_string(json)?;
                batch.push(PendingRawUpload {
                    sequence,
                    payload_version,
                    digest: stored_digest,
                    operation_json,
                });
            }
        }
        Ok(batch)
    }

    pub fn reconcile_confirmed(
        &mut self,
        stream_id: &str,
        hub_confirmed: i64,
        hub_digest: Option<&str>,
    ) -> Result<bool> {
        let Some(hub_digest) = hub_digest else {
            return Ok(false);
        };
        if hub_confirmed <= self.confirmed_sequence()? {
            return Ok(false);
        }
        Ok(self
            .acknowledge_batch(stream_id, hub_confirmed, hub_digest)
            .is_ok())
    }

    pub fn acknowledge(&mut self, stream_id: &str, sequence: i64, digest: &str) -> Result<()> {
        self.acknowledge_inner(stream_id, sequence, digest, false)
    }

    pub fn acknowledge_batch(
        &mut self,
        stream_id: &str,
        sequence: i64,
        digest: &str,
    ) -> Result<()> {
        self.acknowledge_inner(stream_id, sequence, digest, true)
    }

    fn acknowledge_inner(
        &mut self,
        stream_id: &str,
        sequence: i64,
        digest: &str,
        allow_batch: bool,
    ) -> Result<()> {
        ensure!(
            self.stream_id()? == stream_id,
            "Confirmation belongs to another upload stream"
        );
        let confirmed = self.confirmed_sequence()?;
        if sequence <= confirmed {
            return Ok(());
        }
        let target: Option<(i64, u32, String, i64, i64)> = if allow_batch {
            self.db
                .query_row(
                    "SELECT sequence,payload_version,digest,payload_bytes,op_kind FROM worker_outbox_meta WHERE sequence=?",
                    [sequence],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?
        } else {
            self.db
                .query_row(
                    "SELECT sequence,payload_version,digest,payload_bytes,op_kind FROM worker_outbox_meta WHERE sequence>? ORDER BY sequence LIMIT 1",
                    [confirmed],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?
        };
        let (target_sequence, payload_version, stored_digest, row_bytes, kind) =
            target.context("Confirmation has no pending upload")?;
        ensure!(
            payload_version == PAYLOAD_VERSION,
            "Unsupported queued payload version {payload_version}; preserve the queue and upgrade Worker"
        );
        ensure!(
            target_sequence == sequence,
            "Confirmation does not match the pending upload"
        );
        if stored_digest != digest || kind == OP_KIND_METADATA {
            // Metadata payloads with `Some(null)` round-trip to a different digest than `worker_outbox.digest`.
            let payload: Vec<u8> = self.db.query_row(
                "SELECT payload FROM worker_outbox WHERE sequence=?",
                [sequence],
                |r| r.get(0),
            )?;
            let operation: Operation = serde_json::from_slice(&payload)?;
            let expected_digest = match operation {
                Operation::Metadata { .. } => {
                    super::worker_store::digest(&serde_json::to_vec(&operation)?)
                }
                Operation::SnapshotChunk { .. } | Operation::SnapshotCommit { .. } => stored_digest,
                Operation::Batch(_) => unreachable!("batch operations are never persisted"),
            };
            ensure!(
                expected_digest == digest,
                "Confirmation does not match the pending upload"
            );
        }
        let (acked_batches, acked_bytes): (i64, i64) = if allow_batch {
            self.db.query_row(
                "SELECT COUNT(*),COALESCE(SUM(payload_bytes),0) FROM worker_outbox_meta WHERE sequence>? AND sequence<=?",
                params![confirmed, sequence],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?
        } else {
            (1, row_bytes)
        };
        let delete_through = if kind != OP_KIND_CHUNK {
            Some(sequence)
        } else if allow_batch {
            self.db.query_row(
                "SELECT MAX(sequence) FROM worker_outbox_meta WHERE sequence<=? AND op_kind<>?",
                params![sequence, OP_KIND_CHUNK],
                |r| r.get::<_, Option<i64>>(0),
            )?
        } else {
            None
        };
        let tx = self.db.transaction()?;
        if let Some(delete_through) = delete_through {
            tx.execute(
                "DELETE FROM worker_outbox WHERE sequence<=?",
                [delete_through],
            )?;
            tx.execute(
                "DELETE FROM worker_outbox_meta WHERE sequence<=?",
                [delete_through],
            )?;
        }
        tx.execute(
            "UPDATE worker_meta SET value=? WHERE key='confirmed_sequence'",
            [sequence.to_string()],
        )?;
        tx.execute(
            "UPDATE worker_queue_stats SET pending_batches=MAX(0,pending_batches-?),pending_bytes=MAX(0,pending_bytes-?) WHERE id=1",
            params![acked_batches, acked_bytes],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn queue_status(&self) -> Result<QueueStatus> {
        let (batches, bytes): (i64, i64) = self.db.query_row(
            "SELECT pending_batches,pending_bytes FROM worker_queue_stats WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let oldest_at = if batches > 0 {
            self.db
                .query_row(
                    "SELECT created_at FROM worker_outbox_meta WHERE sequence>CAST((SELECT value FROM worker_meta WHERE key='confirmed_sequence') AS INTEGER) ORDER BY sequence LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .optional()?
        } else {
            None
        };
        Ok(QueueStatus {
            batches,
            bytes,
            oldest_at,
        })
    }
}

/// The unchanged message prefix since the last sent state, when there is one to build on.
fn delta_base(sent: &[u8], chain: &[[u8; 16]]) -> Option<super::SnapshotBase> {
    let previous: Vec<_> = sent.chunks_exact(16).collect();
    let keep = previous
        .iter()
        .zip(chain)
        .take_while(|(sent, current)| **sent == current.as_slice())
        .count();
    (keep > 0).then(|| super::SnapshotBase {
        keep: keep as u32,
        previous: super::MessageState {
            count: previous.len() as u32,
            digest: crate::hash::hex(previous[previous.len() - 1]),
        },
    })
}

fn reset_queue(tx: &rusqlite::Transaction<'_>, stream: &str) -> Result<()> {
    tx.execute_batch(
        "CREATE TEMP TABLE recovery_queue AS \
           SELECT o.payload_version,o.digest,o.created_at,o.payload,m.payload_bytes,m.op_kind \
           FROM worker_outbox o \
           JOIN worker_outbox_meta m ON m.sequence=o.sequence \
           ORDER BY o.sequence; \
         DELETE FROM worker_outbox; \
         DELETE FROM worker_outbox_meta; \
         DELETE FROM sqlite_sequence WHERE name='worker_outbox'; \
         INSERT INTO worker_outbox(sequence,payload_version,digest,created_at,payload) \
           SELECT rowid,payload_version,digest,created_at,payload FROM recovery_queue ORDER BY rowid; \
         INSERT INTO worker_outbox_meta(sequence,payload_version,digest,created_at,payload_bytes,op_kind) \
           SELECT rowid,payload_version,digest,created_at,payload_bytes,op_kind FROM recovery_queue ORDER BY rowid; \
         UPDATE worker_queue_stats \
           SET pending_batches=(SELECT COUNT(*) FROM worker_outbox_meta), \
               pending_bytes=(SELECT COALESCE(SUM(payload_bytes),0) FROM worker_outbox_meta) \
           WHERE id=1; \
         DROP TABLE recovery_queue;",
    )?;
    tx.execute(
        "UPDATE worker_meta SET value=? WHERE key='stream_id'",
        [stream],
    )?;
    tx.execute(
        "UPDATE worker_meta SET value='0' WHERE key='confirmed_sequence'",
        [],
    )?;
    Ok(())
}

fn migrate_outbox_stats(tx: &Transaction<'_>) -> Result<()> {
    let outbox_empty: bool =
        tx.query_row("SELECT NOT EXISTS(SELECT 1 FROM worker_outbox)", [], |r| {
            r.get(0)
        })?;
    if outbox_empty {
        let last_seq: Option<i64> = tx
            .query_row(
                "SELECT seq FROM sqlite_sequence WHERE name='worker_outbox'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        tx.execute_batch(
            "DROP TABLE worker_outbox; \
             CREATE TABLE worker_outbox(sequence INTEGER PRIMARY KEY AUTOINCREMENT,payload_version INTEGER NOT NULL,digest TEXT NOT NULL,created_at INTEGER NOT NULL,payload BLOB NOT NULL);",
        )?;
        if let Some(seq) = last_seq {
            tx.execute(
                "INSERT INTO sqlite_sequence(name,seq) VALUES('worker_outbox',?)",
                [seq],
            )?;
        }
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS worker_outbox_meta(sequence INTEGER PRIMARY KEY,payload_version INTEGER NOT NULL,digest TEXT NOT NULL,created_at INTEGER NOT NULL,payload_bytes INTEGER NOT NULL,op_kind INTEGER NOT NULL); \
         CREATE TABLE IF NOT EXISTS worker_queue_stats(id INTEGER PRIMARY KEY CHECK(id=1),pending_batches INTEGER NOT NULL,pending_bytes INTEGER NOT NULL); \
         DELETE FROM worker_outbox_meta; \
         INSERT INTO worker_outbox_meta(sequence,payload_version,digest,created_at,payload_bytes,op_kind) \
           SELECT sequence,payload_version,digest,created_at,length(payload), \
             CASE \
               WHEN substr(payload,1,24)=CAST('{\"type\":\"snapshot-chunk\"' AS BLOB) THEN 1 \
               WHEN substr(payload,1,25)=CAST('{\"type\":\"snapshot-commit\"' AS BLOB) THEN 2 \
               ELSE 0 \
             END \
           FROM worker_outbox; \
         INSERT OR REPLACE INTO worker_queue_stats(id,pending_batches,pending_bytes) \
           SELECT 1,COUNT(*),COALESCE(SUM(payload_bytes),0) \
           FROM worker_outbox_meta \
           WHERE sequence>CAST((SELECT value FROM worker_meta WHERE key='confirmed_sequence') AS INTEGER);",
    )?;
    Ok(())
}

fn migrate_worker_source_fingerprints(tx: &Transaction<'_>) -> Result<()> {
    let rows = tx
        .prepare("SELECT agent,state,checkpoint FROM worker_sources")?
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (agent, state, checkpoint) in rows {
        if let Some(raw) = state
            && let Ok(mut value) = serde_json::from_str::<Value>(&raw)
            && let Some(fingerprints) = source_fingerprints::extract_inline_fields(&mut value)
        {
            source_fingerprints::insert_all(
                tx,
                "worker_source_fingerprints",
                "agent",
                &agent,
                &fingerprints,
            )?;
            tx.execute(
                "UPDATE worker_sources SET state=?1 WHERE agent=?2",
                params![serde_json::to_string(&value)?, agent],
            )?;
        }
        if let Some(raw) = checkpoint
            && let Ok(value) = serde_json::from_str::<Value>(&raw)
        {
            let cleaned = source_fingerprints::strip_checkpoint_delta(&value);
            if matches!(cleaned, std::borrow::Cow::Owned(_)) {
                tx.execute(
                    "UPDATE worker_sources SET checkpoint=?1 WHERE agent=?2",
                    params![serde_json::to_string(cleaned.as_ref())?, agent],
                )?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
