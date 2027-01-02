use super::{Operation, QueueStatus};
use crate::model::SessionReference;
use anyhow::{Context, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{
    any::Any,
    collections::HashMap,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

const MAX_SNAPSHOT_CHUNK_BASE64_LEN: usize = 350_000;
const MAX_SNAPSHOT_CHUNK_BYTES: usize = crate::sync::worker_store::CHUNK_BYTES;
const SNAPSHOT_ZSTD_WINDOW_LOG_MAX: u32 = 26;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Upload {
    pub epoch: String,
    pub stream_id: String,
    pub sequence: i64,
    pub payload_version: u32,
    pub digest: String,
    pub operation: Operation,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BatchUploadItem {
    pub sequence: i64,
    pub payload_version: u32,
    pub digest: String,
    pub operation: Operation,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UploadBatch {
    pub epoch: String,
    pub stream_id: String,
    pub uploads: Vec<BatchUploadItem>,
}

#[derive(Clone, Debug)]
pub enum UploadPayload {
    Batch(UploadBatch),
    Single(Upload),
}

impl<'de> Deserialize<'de> for UploadPayload {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        enum Field {
            Epoch,
            StreamId,
            Uploads,
            Sequence,
            PayloadVersion,
            Digest,
            Operation,
        }

        impl<'de> Deserialize<'de> for Field {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                struct FieldVisitor;
                impl serde::de::Visitor<'_> for FieldVisitor {
                    type Value = Field;
                    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                        f.write_str("upload payload field")
                    }
                    fn visit_str<E>(self, value: &str) -> Result<Field, E>
                    where
                        E: serde::de::Error,
                    {
                        match value {
                            "epoch" => Ok(Field::Epoch),
                            "streamId" => Ok(Field::StreamId),
                            "uploads" => Ok(Field::Uploads),
                            "sequence" => Ok(Field::Sequence),
                            "payloadVersion" => Ok(Field::PayloadVersion),
                            "digest" => Ok(Field::Digest),
                            "operation" => Ok(Field::Operation),
                            other => Err(E::unknown_field(
                                other,
                                &[
                                    "epoch",
                                    "streamId",
                                    "uploads",
                                    "sequence",
                                    "payloadVersion",
                                    "digest",
                                    "operation",
                                ],
                            )),
                        }
                    }
                }
                deserializer.deserialize_identifier(FieldVisitor)
            }
        }

        struct PayloadVisitor;
        impl<'de> serde::de::Visitor<'de> for PayloadVisitor {
            type Value = UploadPayload;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("upload or upload batch object")
            }
            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let mut epoch = None;
                let mut stream_id = None;
                let mut uploads = None;
                let mut sequence = None;
                let mut payload_version = None;
                let mut digest = None;
                let mut operation = None;
                while let Some(field) = map.next_key::<Field>()? {
                    match field {
                        Field::Epoch => {
                            if epoch.is_some() {
                                return Err(serde::de::Error::duplicate_field("epoch"));
                            }
                            epoch = Some(map.next_value()?);
                        }
                        Field::StreamId => {
                            if stream_id.is_some() {
                                return Err(serde::de::Error::duplicate_field("streamId"));
                            }
                            stream_id = Some(map.next_value()?);
                        }
                        Field::Uploads => {
                            if uploads.is_some() {
                                return Err(serde::de::Error::duplicate_field("uploads"));
                            }
                            uploads = Some(map.next_value()?);
                        }
                        Field::Sequence => {
                            if sequence.is_some() {
                                return Err(serde::de::Error::duplicate_field("sequence"));
                            }
                            sequence = Some(map.next_value()?);
                        }
                        Field::PayloadVersion => {
                            if payload_version.is_some() {
                                return Err(serde::de::Error::duplicate_field("payloadVersion"));
                            }
                            payload_version = Some(map.next_value()?);
                        }
                        Field::Digest => {
                            if digest.is_some() {
                                return Err(serde::de::Error::duplicate_field("digest"));
                            }
                            digest = Some(map.next_value()?);
                        }
                        Field::Operation => {
                            if operation.is_some() {
                                return Err(serde::de::Error::duplicate_field("operation"));
                            }
                            operation = Some(map.next_value()?);
                        }
                    }
                }
                let epoch = epoch.ok_or_else(|| serde::de::Error::missing_field("epoch"))?;
                let stream_id =
                    stream_id.ok_or_else(|| serde::de::Error::missing_field("streamId"))?;
                if let Some(uploads) = uploads {
                    if sequence.is_some()
                        || payload_version.is_some()
                        || digest.is_some()
                        || operation.is_some()
                    {
                        return Err(serde::de::Error::custom(
                            "upload batch cannot include single-upload fields",
                        ));
                    }
                    Ok(UploadPayload::Batch(UploadBatch {
                        epoch,
                        stream_id,
                        uploads,
                    }))
                } else {
                    Ok(UploadPayload::Single(Upload {
                        epoch,
                        stream_id,
                        sequence: sequence
                            .ok_or_else(|| serde::de::Error::missing_field("sequence"))?,
                        payload_version: payload_version
                            .ok_or_else(|| serde::de::Error::missing_field("payloadVersion"))?,
                        digest: digest.ok_or_else(|| serde::de::Error::missing_field("digest"))?,
                        operation: operation
                            .ok_or_else(|| serde::de::Error::missing_field("operation"))?,
                    }))
                }
            }
        }

        deserializer.deserialize_map(PayloadVisitor)
    }
}

#[derive(Hash, PartialEq, Eq, Clone)]
struct PreparedKey {
    stream_id: String,
    sequence: i64,
    digest: String,
}

pub(crate) enum PreparedBody {
    VerifiedMetadata,
    Chunk {
        bytes: Vec<u8>,
    },
    InlineCommit {
        session: Box<crate::agents::ParsedSession>,
    },
    BatchMultiChunkCommit {
        chunks: u32,
        bytes: u64,
        session: Box<crate::agents::ParsedSession>,
    },
    VerifiedRawCommit,
    DigestMismatch,
    ApplyError(String),
}

struct PreparedSlot {
    token: u64,
    body: PreparedBody,
}

static NEXT_PREPARED_TOKEN: AtomicU64 = AtomicU64::new(1);
static PREPARED_UPLOADS: LazyLock<Mutex<HashMap<PreparedKey, PreparedSlot>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

struct PreparedUploadGuard {
    token: u64,
    keys: Vec<PreparedKey>,
}

impl Drop for PreparedUploadGuard {
    fn drop(&mut self) {
        if self.keys.is_empty() {
            return;
        }
        if let Ok(mut map) = PREPARED_UPLOADS.lock() {
            for key in &self.keys {
                if map.get(key).is_some_and(|slot| slot.token == self.token) {
                    map.remove(key);
                }
            }
        }
    }
}

pub(crate) fn take_prepared_upload(
    stream_id: &str,
    sequence: i64,
    digest: &str,
) -> Option<PreparedBody> {
    let mut map = PREPARED_UPLOADS.lock().ok()?;
    let key = PreparedKey {
        stream_id: stream_id.to_owned(),
        sequence,
        digest: digest.to_owned(),
    };
    map.remove(&key).map(|slot| slot.body)
}

fn check_prepared_digest(stream_id: &str, sequence: i64, digest: &str) -> Option<bool> {
    let mut map = PREPARED_UPLOADS.lock().ok()?;
    let key = PreparedKey {
        stream_id: stream_id.to_owned(),
        sequence,
        digest: digest.to_owned(),
    };
    let is_mismatch = matches!(
        map.get(&key).map(|slot| &slot.body),
        Some(PreparedBody::DigestMismatch)
    );
    if is_mismatch {
        map.remove(&key);
        return Some(false);
    }
    map.contains_key(&key).then_some(true)
}

struct Sha256Writer(sha2::Sha256);

impl std::io::Write for Sha256Writer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        use sha2::Digest;
        self.0.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(crate) fn digest_operation(operation: &Operation) -> anyhow::Result<String> {
    use sha2::Digest;
    let mut writer = Sha256Writer(sha2::Sha256::new());
    serde_json::to_writer(&mut writer, operation)?;
    Ok(crate::hash::hex(&writer.0.finalize()))
}

fn decode_captured_session(
    payload: &[u8],
    expected_digest: &str,
    compression: Option<super::SnapshotCompression>,
) -> anyhow::Result<Box<crate::agents::ParsedSession>> {
    ensure!(
        super::worker_store::digest(payload) == expected_digest,
        "SNAPSHOT_CHECKSUM_MISMATCH"
    );
    let decompressed;
    let json_bytes: &[u8] = match compression {
        Some(super::SnapshotCompression::Zstd) => {
            decompressed = super::decompress_zstd_bounded(
                payload,
                usize::try_from(super::MAX_SNAPSHOT_BYTES)?,
                SNAPSHOT_ZSTD_WINDOW_LOG_MAX,
            )
            .map_err(|error| match error {
                super::DecompressError::TooLarge => {
                    anyhow::anyhow!("Snapshot transfer exceeds size limit")
                }
                super::DecompressError::Invalid(io_err) => {
                    anyhow::anyhow!("Invalid compressed snapshot: {io_err}")
                }
            })?;
            &decompressed
        }
        None => payload,
    };
    let captured = serde_json::from_slice::<super::CapturedSession>(json_bytes)?;
    Ok(Box::new(captured.into_parsed()?))
}

fn prepare_single_operation(
    operation: &Operation,
    expected_digest: &str,
    staged: &[(PreparedKey, PreparedBody)],
    batch_chunks: &mut HashMap<String, Vec<usize>>,
) -> PreparedBody {
    match digest_operation(operation) {
        Ok(actual) if actual == expected_digest => {}
        Ok(_) => return PreparedBody::DigestMismatch,
        Err(err) => return PreparedBody::ApplyError(err.to_string()),
    }
    match operation {
        Operation::Metadata { .. } => PreparedBody::VerifiedMetadata,
        Operation::SnapshotChunk {
            transfer_id,
            index,
            data,
        } => {
            let decoded = (|| -> anyhow::Result<Vec<u8>> {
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
                Ok(bytes)
            })();
            match decoded {
                Ok(bytes) => {
                    let indices = batch_chunks.entry(transfer_id.clone()).or_default();
                    if *index as usize == indices.len() {
                        indices.push(staged.len());
                    } else {
                        indices.clear();
                    }
                    PreparedBody::Chunk { bytes }
                }
                Err(err) => PreparedBody::ApplyError(err.to_string()),
            }
        }
        Operation::SnapshotCommit {
            transfer_id,
            chunks,
            bytes,
            digest: expected,
            data,
            compression,
            ..
        } => {
            if let Some(encoded) = data {
                let parsed = (|| -> anyhow::Result<Box<crate::agents::ParsedSession>> {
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
                    decode_captured_session(&payload, expected, *compression)
                })();
                match parsed {
                    Ok(session) => PreparedBody::InlineCommit { session },
                    Err(err) => PreparedBody::ApplyError(err.to_string()),
                }
            } else if let Some(indices) = batch_chunks.remove(transfer_id)
                && *chunks > 0
                && indices.len() == *chunks as usize
            {
                let total_bytes: u64 = indices
                    .iter()
                    .filter_map(|&idx| match &staged[idx].1 {
                        PreparedBody::Chunk { bytes } => Some(bytes.len() as u64),
                        _ => None,
                    })
                    .sum();
                if total_bytes == *bytes && total_bytes <= super::MAX_SNAPSHOT_BYTES {
                    let mut payload = Vec::new();
                    if let Ok(cap) = usize::try_from(total_bytes)
                        && payload.try_reserve_exact(cap).is_ok()
                    {
                        for &idx in &indices {
                            if let PreparedBody::Chunk { bytes } = &staged[idx].1 {
                                payload.extend_from_slice(bytes);
                            }
                        }
                        match decode_captured_session(&payload, expected, *compression) {
                            Ok(session) => PreparedBody::BatchMultiChunkCommit {
                                chunks: *chunks,
                                bytes: *bytes,
                                session,
                            },
                            Err(err) => PreparedBody::ApplyError(err.to_string()),
                        }
                    } else {
                        PreparedBody::VerifiedRawCommit
                    }
                } else {
                    PreparedBody::VerifiedRawCommit
                }
            } else {
                PreparedBody::VerifiedRawCommit
            }
        }
        Operation::Batch(_) => {
            PreparedBody::ApplyError("Nested batch upload is not supported".into())
        }
    }
}

impl Upload {
    pub fn batch(epoch: String, stream_id: String, uploads: Vec<BatchUploadItem>) -> Self {
        let (sequence, payload_version, digest) = uploads
            .last()
            .map(|last| (last.sequence, last.payload_version, last.digest.clone()))
            .unwrap_or((0, super::PAYLOAD_VERSION, String::new()));
        Self {
            epoch,
            stream_id,
            sequence,
            payload_version,
            digest,
            operation: Operation::Batch(uploads),
        }
    }

    /// Runs CPU-heavy upload verification, Base64 decoding, Zstd decompression, and session
    /// JSON parsing off the SQLite writer thread; dropping the returned guard cleans up any
    /// unconsumed entries.
    pub fn prepare_for_hub(&self) -> Box<dyn Any + Send> {
        let mut staged: Vec<(PreparedKey, PreparedBody)> = Vec::new();
        let mut batch_chunks: HashMap<String, Vec<usize>> = HashMap::new();
        match &self.operation {
            Operation::Batch(items) => {
                staged.reserve(items.len());
                for item in items {
                    let body = prepare_single_operation(
                        &item.operation,
                        &item.digest,
                        &staged,
                        &mut batch_chunks,
                    );
                    staged.push((
                        PreparedKey {
                            stream_id: self.stream_id.clone(),
                            sequence: item.sequence,
                            digest: item.digest.clone(),
                        },
                        body,
                    ));
                }
            }
            operation => {
                let body =
                    prepare_single_operation(operation, &self.digest, &staged, &mut batch_chunks);
                staged.push((
                    PreparedKey {
                        stream_id: self.stream_id.clone(),
                        sequence: self.sequence,
                        digest: self.digest.clone(),
                    },
                    body,
                ));
            }
        }
        let token = NEXT_PREPARED_TOKEN.fetch_add(1, Ordering::Relaxed);
        let keys: Vec<PreparedKey> = staged.iter().map(|(key, _)| key.clone()).collect();
        if let Ok(mut map) = PREPARED_UPLOADS.lock() {
            for (key, body) in staged {
                map.insert(key, PreparedSlot { token, body });
            }
        }
        Box::new(PreparedUploadGuard { token, keys })
    }

    pub(crate) fn verify_operation_digest(
        stream_id: &str,
        sequence: i64,
        expected_digest: &str,
        operation: &Operation,
    ) -> anyhow::Result<()> {
        match check_prepared_digest(stream_id, sequence, expected_digest) {
            Some(true) => Ok(()),
            Some(false) => anyhow::bail!("Payload checksum mismatch"),
            None => {
                ensure!(
                    digest_operation(operation)? == expected_digest,
                    "Payload checksum mismatch"
                );
                Ok(())
            }
        }
    }

    pub(crate) fn take_prepared_chunk(
        stream_id: &str,
        sequence: i64,
        expected_digest: &str,
    ) -> Option<anyhow::Result<Vec<u8>>> {
        match take_prepared_upload(stream_id, sequence, expected_digest)? {
            PreparedBody::Chunk { bytes } => Some(Ok(bytes)),
            PreparedBody::ApplyError(message) => Some(Err(anyhow::anyhow!("{message}"))),
            _ => None,
        }
    }

    pub(crate) fn take_prepared_commit(
        stream_id: &str,
        sequence: i64,
        expected_digest: &str,
        inline: bool,
        chunks: u32,
        bytes: u64,
        started_in_tx: bool,
    ) -> Option<anyhow::Result<Box<crate::agents::ParsedSession>>> {
        match take_prepared_upload(stream_id, sequence, expected_digest)? {
            PreparedBody::InlineCommit { session } if inline => Some(Ok(session)),
            PreparedBody::BatchMultiChunkCommit {
                chunks: prepared_chunks,
                bytes: prepared_bytes,
                session,
            } if !inline
                && started_in_tx
                && prepared_chunks == chunks
                && prepared_bytes == bytes =>
            {
                Some(Ok(session))
            }
            PreparedBody::ApplyError(message) => Some(Err(anyhow::anyhow!("{message}"))),
            _ => None,
        }
    }

    pub(crate) fn take_prepared_error(
        stream_id: &str,
        sequence: i64,
        expected_digest: &str,
    ) -> anyhow::Result<()> {
        if let Some(PreparedBody::ApplyError(message)) =
            take_prepared_upload(stream_id, sequence, expected_digest)
        {
            anyhow::bail!("{message}");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub epoch: String,
    pub stream_id: String,
    pub sequence: i64,
    pub digest: String,
    pub changed: Option<SessionReference>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct CollectionStatus {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sources:
        Option<std::collections::BTreeMap<String, crate::discovery::AgentCollectionStatus>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rescan: Option<RescanScanProgress>,
    pub active_agent: Option<String>,
    #[ts(type = "number | null")]
    pub last_success_at: Option<i64>,
    pub errors: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct RescanScanProgress {
    pub id: String,
    pub agent: String,
    #[ts(type = "number")]
    pub completed: i64,
    #[ts(type = "number")]
    pub total: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct HostInfo {
    pub hostname: String,
    pub os: String,
    pub arch: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct NodeHealth {
    #[ts(type = "number")]
    pub reported_at: i64,
    pub collection: CollectionStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub host: Option<HostInfo>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct NodeAgentActivity {
    #[ts(type = "number")]
    pub sessions: usize,
    #[ts(type = "number | null")]
    pub last_activity: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub health: Option<NodeHealth>,
    pub id: String,
    pub name: String,
    pub version: String,
    #[ts(type = "number")]
    pub paired_at: i64,
    #[ts(type = "number | null")]
    pub last_seen: Option<i64>,
    #[ts(type = "number | null")]
    pub last_confirmed_at: Option<i64>,
    pub revoked: bool,
    #[ts(type = "number")]
    pub incomplete_sessions: i64,
    pub collection_complete: bool,
    pub queue: Option<QueueStatus>,
    pub error: Option<String>,
    pub agents: std::collections::BTreeMap<String, NodeAgentActivity>,
    pub ignored_sources: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingGrant {
    pub node_id: String,
    pub credential: String,
    pub hub_id: String,
    pub epoch: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkerHello {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection_status: Option<CollectionStatus>,
    #[serde(default)]
    pub collection_complete: bool,
    #[serde(default)]
    pub collection_error: Option<String>,
    #[serde(default)]
    pub epoch: Option<String>,
    #[serde(default)]
    pub confirmed_sequence: i64,
    pub version: String,
    pub protocol_version: u32,
    pub payload_version: u32,
    pub stream_id: String,
    pub queue: QueueStatus,
    #[serde(default)]
    pub rescan: Option<RescanProgress>,
    #[serde(default)]
    pub host: Option<HostInfo>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HubHello {
    pub hub_id: String,
    pub epoch: String,
    pub version: String,
    pub minimum_worker_version: String,
    pub protocol_version: u32,
    pub payload_version: u32,
    pub error: Option<super::PayloadError>,
    pub confirmed_sequence: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_digest: Option<String>,
    pub heartbeat_seconds: u32,
    pub max_in_flight: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_batch_uploads: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_batch_bytes: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upload_encodings: Vec<String>,
    pub rescan: Option<RescanRequest>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RescanRequest {
    pub id: String,
    pub agents: Vec<String>,
    pub reason: String,
    pub required_revisions: std::collections::BTreeMap<String, String>,
    #[ts(type = "number")]
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RescanProgress {
    pub id: String,
    pub pending_agents: Vec<String>,
    #[ts(type = "number | null")]
    pub target_sequence: Option<i64>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Recovery {
    pub epoch: String,
    pub previous_stream: String,
    pub new_stream: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum RescanStatus {
    Waiting,
    Dispatched,
    Running,
    Paused,
    Uploading,
    Completed,
    Partial,
    Failed,
    Cancelled,
    Superseded,
}

impl RescanStatus {
    pub const ALL: [Self; 10] = [
        Self::Waiting,
        Self::Dispatched,
        Self::Running,
        Self::Paused,
        Self::Uploading,
        Self::Completed,
        Self::Partial,
        Self::Failed,
        Self::Cancelled,
        Self::Superseded,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Dispatched => "dispatched",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Uploading => "uploading",
            Self::Completed => "completed",
            Self::Partial => "partial",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Superseded => "superseded",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Waiting | Self::Dispatched | Self::Running | Self::Paused | Self::Uploading
        )
    }
}

impl rusqlite::ToSql for RescanStatus {
    fn to_sql(&self, assign: rusqlite::types::Assign<'_>) -> rusqlite::Result<()> {
        self.as_str().to_sql(assign)
    }
}

impl rusqlite::types::FromSql for RescanStatus {
    fn column_result(value: rusqlite::types::ValueRef<'_>) -> rusqlite::types::FromSqlResult<Self> {
        let text = value.as_str()?;
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == text)
            .ok_or(rusqlite::types::FromSqlError::InvalidType)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct NodeTask {
    pub node_id: String,
    pub request: RescanRequest,
    pub status: RescanStatus,
    pub progress: Option<RescanProgress>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalNode {
    pub enabled: bool,
    #[ts(type = "number")]
    pub sessions: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct HubNodes {
    pub nodes: Vec<Node>,
    pub tasks: Vec<NodeTask>,
    pub local: Option<LocalNode>,
    pub version: String,
    pub minimum_worker_version: String,
}

impl HubNodes {
    pub fn load_from_connection(
        conn: &rusqlite::Connection,
        local: Option<LocalNode>,
        version: String,
        minimum_worker_version: String,
    ) -> anyhow::Result<Self> {
        let mut nodes_query = conn.prepare_cached(
            "SELECT id,name,version,paired_at,last_seen,revoked,queue,error,\
             (SELECT COUNT(*) FROM hub_orphans WHERE node_id=hub_nodes.id),\
             collection_complete,last_confirmed_at,\
             (SELECT payload FROM hub_node_health WHERE node_id=hub_nodes.id),\
             (SELECT json_group_array(agent) FROM hub_ignored_sources WHERE node_id=hub_nodes.id) \
             FROM hub_nodes ORDER BY paired_at,id",
        )?;
        let raw_nodes = nodes_query
            .query_map([], |r| {
                Ok((
                    Node {
                        health: None,
                        id: r.get(0)?,
                        name: r.get(1)?,
                        version: r.get(2)?,
                        paired_at: r.get(3)?,
                        last_seen: r.get(4)?,
                        last_confirmed_at: r.get(10)?,
                        revoked: r.get(5)?,
                        queue: None,
                        error: r.get(7)?,
                        incomplete_sessions: r.get(8)?,
                        collection_complete: r.get(9)?,
                        agents: Default::default(),
                        ignored_sources: Vec::new(),
                    },
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, Option<String>>(11)?,
                    r.get::<_, String>(12)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut nodes = Vec::with_capacity(raw_nodes.len());
        for (mut node, queue, health, ignored) in raw_nodes {
            node.health = health.map(|raw| serde_json::from_str(&raw)).transpose()?;
            node.ignored_sources = serde_json::from_str(&ignored)?;
            node.ignored_sources.sort();
            node.queue = queue.map(|raw| serde_json::from_str(&raw)).transpose()?;
            nodes.push(node);
        }

        let mut tasks_query = conn.prepare_cached(
            "SELECT node_id,request,status,progress FROM hub_rescans \
             WHERE status IN ('waiting','dispatched','running','paused','uploading') \
             OR rowid IN (SELECT MAX(rowid) FROM hub_rescans \
             WHERE status NOT IN ('waiting','dispatched','running','paused','uploading') \
             GROUP BY node_id) ORDER BY rowid DESC",
        )?;
        let raw_tasks = tasks_query
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, RescanStatus>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut tasks = Vec::with_capacity(raw_tasks.len());
        for (node_id, request, status, progress) in raw_tasks {
            tasks.push(NodeTask {
                node_id,
                request: serde_json::from_str(&request)?,
                status,
                progress: progress.map(|raw| serde_json::from_str(&raw)).transpose()?,
            });
        }

        Ok(Self {
            local: local.filter(|_| !nodes.iter().any(|node| node.id == "local")),
            nodes,
            tasks,
            version,
            minimum_worker_version,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct RescanHistory {
    pub tasks: Vec<NodeTask>,
    pub next_cursor: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_payload_deserializes_single_and_batch_without_untagged_buffering() {
        let single_json = r#"{
            "operation": {"type":"snapshot-chunk","transfer_id":"00000000-0000-4000-8000-000000000001","index":0,"data":"eA=="},
            "digest": "abc",
            "payloadVersion": 1,
            "sequence": 7,
            "streamId": "stream-1",
            "epoch": "epoch-1"
        }"#;
        let single: UploadPayload = serde_json::from_str(single_json).unwrap();
        match single {
            UploadPayload::Single(upload) => {
                assert_eq!(upload.epoch, "epoch-1");
                assert_eq!(upload.stream_id, "stream-1");
                assert_eq!(upload.sequence, 7);
                assert_eq!(upload.payload_version, 1);
                assert_eq!(upload.digest, "abc");
            }
            UploadPayload::Batch(_) => panic!("expected Single"),
        }

        let batch_json = r#"{
            "uploads": [
                {"sequence":1,"payloadVersion":1,"digest":"d1","operation":{"type":"snapshot-chunk","transfer_id":"00000000-0000-4000-8000-000000000001","index":0,"data":"eA=="}}
            ],
            "streamId": "stream-2",
            "epoch": "epoch-2"
        }"#;
        let batch: UploadPayload = serde_json::from_str(batch_json).unwrap();
        match batch {
            UploadPayload::Batch(batch) => {
                assert_eq!(batch.epoch, "epoch-2");
                assert_eq!(batch.stream_id, "stream-2");
                assert_eq!(batch.uploads.len(), 1);
            }
            UploadPayload::Single(_) => panic!("expected Batch"),
        }

        // Unknown fields, duplicate fields, and mixed single/batch fields are rejected as data errors.
        for bad in [
            r#"{"epoch":"e","streamId":"s","uploads":[],"extra":1}"#,
            r#"{"epoch":"e","epoch":"e2","streamId":"s","uploads":[]}"#,
            r#"{"epoch":"e","streamId":"s","uploads":[],"sequence":1}"#,
        ] {
            let err = serde_json::from_str::<UploadPayload>(bad).unwrap_err();
            assert!(err.is_data(), "expected data error for {bad}, got {err}");
        }
    }
}
