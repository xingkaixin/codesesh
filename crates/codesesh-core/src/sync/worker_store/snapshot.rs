use super::{CHUNK_BYTES, Operation, enqueue};
use crate::sync::{MAX_SNAPSHOT_BYTES, MAX_SNAPSHOT_CHUNKS, SnapshotCompression};
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::Transaction;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{self, Write};

const ZSTD_SNAPSHOT_LEVEL: i32 = 3;

/// Content hash of a session plus a prefix chain over its messages.
pub(super) struct SessionDigests {
    /// Same bytes as the SHA-256 of the JSON `(messages, file_activity, cost_inputs)` tuple, so queued
    /// state from earlier releases still compares equal.
    pub content: String,
    pub chain: Vec<[u8; 16]>,
}

pub(super) fn session_digests(
    messages: &[crate::model::Message],
    file_activity: &[crate::model::SessionFileActivity],
    cost_inputs: &std::collections::BTreeMap<usize, &[crate::pricing::CostInput]>,
) -> Result<SessionDigests> {
    let mut content = Sha256::new();
    let mut chain = Vec::with_capacity(messages.len());
    let mut previous = [0_u8; 16];
    let mut buffer = Vec::new();
    content.update(b"[[");
    for (index, message) in messages.iter().enumerate() {
        if index > 0 {
            content.update(b",");
        }
        buffer.clear();
        serde_json::to_writer(&mut buffer, message)?;
        content.update(&buffer);
        let mut link = Sha256::new();
        link.update(previous);
        link.update(&buffer);
        if let Some(inputs) = cost_inputs.get(&index) {
            buffer.clear();
            serde_json::to_writer(&mut buffer, inputs)?;
            link.update(&buffer);
        } else {
            link.update(b"null");
        }
        previous.copy_from_slice(&link.finalize()[..16]);
        chain.push(previous);
    }
    content.update(b"],");
    buffer.clear();
    serde_json::to_writer(&mut buffer, file_activity)?;
    content.update(&buffer);
    content.update(b",");
    buffer.clear();
    serde_json::to_writer(&mut buffer, cost_inputs)?;
    content.update(&buffer);
    content.update(b"]");
    Ok(SessionDigests {
        content: crate::hash::hex(&content.finalize()),
        chain,
    })
}

pub(super) fn enqueue_snapshot(
    tx: &Transaction<'_>,
    snapshot: &impl Serialize,
    base: Option<crate::sync::SnapshotBase>,
    messages: Option<crate::sync::MessageState>,
) -> Result<()> {
    let writer = SnapshotWriter {
        tx,
        transfer_id: uuid::Uuid::new_v4().to_string(),
        buffer: Vec::new(),
        hash: Sha256::new(),
        chunks: 0,
        bytes: 0,
    };
    let encoder = zstd::stream::write::Encoder::new(writer, ZSTD_SNAPSHOT_LEVEL)?;
    let mut bounded = BoundedRawWriter {
        inner: encoder,
        raw_bytes: 0,
    };
    serde_json::to_writer(&mut bounded, snapshot)?;
    let mut writer = bounded.inner.finish()?;
    let data = if writer.chunks == 0 {
        ensure!(!writer.buffer.is_empty(), "Session snapshot is empty");
        writer.hash.update(&writer.buffer);
        writer.bytes = writer.buffer.len() as u64;
        Some(STANDARD.encode(&writer.buffer))
    } else {
        writer.enqueue_chunk()?;
        None
    };
    enqueue(
        tx,
        &Operation::SnapshotCommit {
            transfer_id: writer.transfer_id,
            chunks: writer.chunks,
            bytes: writer.bytes,
            digest: crate::hash::hex(&writer.hash.finalize()),
            data,
            base,
            messages,
            compression: Some(SnapshotCompression::Zstd),
        },
    )
}

struct BoundedRawWriter<W: Write> {
    inner: W,
    raw_bytes: u64,
}

impl<W: Write> Write for BoundedRawWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let next = self
            .raw_bytes
            .checked_add(buf.len() as u64)
            .ok_or_else(|| io::Error::other("Snapshot transfer exceeds size limit"))?;
        if next > MAX_SNAPSHOT_BYTES {
            return Err(io::Error::other("Snapshot transfer exceeds size limit"));
        }
        let written = self.inner.write(buf)?;
        self.raw_bytes += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

struct SnapshotWriter<'a, 'db> {
    tx: &'a Transaction<'db>,
    transfer_id: String,
    buffer: Vec<u8>,
    hash: Sha256,
    chunks: u32,
    bytes: u64,
}

impl SnapshotWriter<'_, '_> {
    fn enqueue_chunk(&mut self) -> Result<()> {
        if self.buffer.is_empty() {
            return Ok(());
        }
        ensure!(
            self.chunks < MAX_SNAPSHOT_CHUNKS,
            "Snapshot transfer exceeds chunk limit"
        );
        let next_bytes = self
            .bytes
            .checked_add(self.buffer.len() as u64)
            .filter(|total| *total <= MAX_SNAPSHOT_BYTES)
            .ok_or_else(|| anyhow::anyhow!("Snapshot transfer exceeds size limit"))?;
        enqueue(
            self.tx,
            &Operation::SnapshotChunk {
                transfer_id: self.transfer_id.clone(),
                index: self.chunks,
                data: STANDARD.encode(&self.buffer),
            },
        )?;
        self.hash.update(&self.buffer);
        self.bytes = next_bytes;
        self.chunks += 1;
        self.buffer.clear();
        Ok(())
    }
}

impl Write for SnapshotWriter<'_, '_> {
    fn write(&mut self, mut bytes: &[u8]) -> io::Result<usize> {
        let len = bytes.len();
        while !bytes.is_empty() {
            // Delay flushing a full buffer until more bytes arrive so exact CHUNK_BYTES snapshots stay inline.
            if self.buffer.len() == CHUNK_BYTES {
                self.enqueue_chunk().map_err(io::Error::other)?;
            }
            let take = (CHUNK_BYTES - self.buffer.len()).min(bytes.len());
            self.buffer.extend_from_slice(&bytes[..take]);
            bytes = &bytes[take..];
        }
        Ok(len)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
