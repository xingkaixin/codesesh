mod capture;
mod hub_types;
mod protocol;
pub(crate) mod worker_store;

pub(crate) use capture::CapturedSession;
pub use protocol::{
    DecompressError, MAX_BATCH_UPLOADS, MAX_SNAPSHOT_BYTES, MAX_SNAPSHOT_CHUNKS, PAYLOAD_VERSION,
    PROTOCOL_VERSION, check_compatibility, decompress_zstd_bounded,
};
pub(crate) use protocol::{
    MessageState, Operation, PayloadError, SnapshotBase, SnapshotCompression,
};
pub(crate) use worker_store::QueueStatus;
pub use worker_store::{HistoryChoice, PendingRawUpload, WorkerStore};

pub use hub_types::{
    BatchUploadItem, CollectionStatus, HostInfo, HubHello, HubNodes, LocalNode, Node,
    NodeAgentActivity, PairingGrant, Receipt, Recovery, RescanHistory, Upload, UploadBatch,
    UploadPayload, WorkerHello,
};
pub(crate) use hub_types::{
    NodeHealth, NodeTask, RescanProgress, RescanRequest, RescanScanProgress, RescanStatus,
};

#[derive(Debug)]
pub enum WorkerAuthRejection {
    InvalidCredentialOrInstance,
    InstanceConflict,
}

pub fn is_transient_storage_error(failure: &anyhow::Error) -> bool {
    for cause in failure.chain() {
        if cause.is::<crate::runtime::ReadBusy>() {
            return true;
        }
        if let Some(rusqlite::Error::SqliteFailure(err, _)) =
            cause.downcast_ref::<rusqlite::Error>()
            && matches!(
                err.code,
                rusqlite::ErrorCode::DatabaseBusy
                    | rusqlite::ErrorCode::DatabaseLocked
                    | rusqlite::ErrorCode::SystemIoFailure
                    | rusqlite::ErrorCode::DiskFull
                    | rusqlite::ErrorCode::OutOfMemory
            )
        {
            return true;
        }
        if cause.is::<std::io::Error>() {
            return true;
        }
    }
    false
}

impl std::fmt::Display for WorkerAuthRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidCredentialOrInstance => "Worker credential or instance is invalid or revoked",
            Self::InstanceConflict => "WORKER_INSTANCE_CONFLICT: another Worker instance still holds this node lease; waiting for release or expiry (up to 60 seconds)",
        })
    }
}

impl std::error::Error for WorkerAuthRejection {}

#[derive(Debug, PartialEq, Eq)]
pub enum NodeRemovalError {
    NotFound,
    LocalSource,
    NotRevoked,
    HasHistory,
}

impl std::fmt::Display for NodeRemovalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotFound => "Unknown node",
            Self::LocalSource => "The local source cannot be removed",
            Self::NotRevoked => "Revoke this node before removing it",
            Self::HasHistory => "Nodes with saved history cannot be removed",
        })
    }
}

impl std::error::Error for NodeRemovalError {}

fn local_worker_mac(
    key: &str,
    hub_id: &str,
    token: &str,
    stream: &str,
) -> hmac::Hmac<sha2::Sha256> {
    use hmac::{KeyInit, Mac};
    let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(key.as_bytes())
        .expect("HMAC accepts any key length");
    for part in ["codesesh-local-worker-v1", hub_id, token, stream] {
        mac.update(&(part.len() as u64).to_be_bytes());
        mac.update(part.as_bytes());
    }
    mac
}

pub fn local_worker_proof(key: &str, hub_id: &str, token: &str, stream: &str) -> String {
    use base64::Engine;
    use hmac::Mac;
    base64::engine::general_purpose::STANDARD.encode(
        local_worker_mac(key, hub_id, token, stream)
            .finalize()
            .into_bytes(),
    )
}

pub(crate) fn verify_local_worker_proof(
    key: &str,
    hub_id: &str,
    token: &str,
    stream: &str,
    proof: &str,
) -> bool {
    use base64::Engine;
    use hmac::Mac;
    base64::engine::general_purpose::STANDARD
        .decode(proof)
        .is_ok_and(|proof| {
            local_worker_mac(key, hub_id, token, stream)
                .verify_slice(&proof)
                .is_ok()
        })
}
