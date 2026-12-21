use axum::{
    body::{Body, Bytes},
    http::{HeaderMap, HeaderValue, header},
    response::Response,
};
use serde::Serialize;
use std::{
    collections::HashMap,
    io::{self, Seek, Write},
    sync::Arc,
};
use tokio::sync::mpsc;

pub(super) const CHUNK_BYTES: usize = 64 * 1024;
const BUFFERED_CHUNKS: usize = 2;
pub(super) const DETAIL_IN_MEMORY_LIMIT: usize = 8 * 1024 * 1024;

#[derive(Serialize)]
struct WireMessageRawParts<'a> {
    id: &'a str,
    role: &'a codesesh_core::model::Role,
    agent: &'a Option<String>,
    time_created: f64,
    time_completed: &'a Option<f64>,
    mode: &'a Option<String>,
    model: &'a Option<String>,
    provider: &'a Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tokens: &'a Option<codesesh_core::model::MessageTokens>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost: &'a Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost_source: &'a Option<codesesh_core::model::CostSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost_breakdown: &'a Option<codesesh_core::pricing::TokenCostBreakdown>,
    parts: &'a serde_json::value::RawValue,
    #[serde(skip_serializing_if = "Option::is_none")]
    subagent_id: &'a Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nickname: &'a Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    automated: &'a Option<bool>,
}

#[derive(Serialize)]
struct WireDetailFooter {
    #[serde(flatten)]
    head: codesesh_core::wire::WireSessionHead,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_usage: Option<std::collections::BTreeMap<String, f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    project_identity_input_signature: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    project_identity_resolver_revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    smart_tags_classifier_revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    smart_tags_source_updated_at: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail_freshness: Option<codesesh_core::model::DetailFreshness>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message_cursor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message_update: Option<codesesh_core::model::MessageUpdate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message_total: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    file_activity: Option<Vec<codesesh_core::wire::WireSessionFileActivity>>,
}

pub fn json_stream_with_guard<T, G>(data: T, guard: G) -> Response
where
    T: Serialize + Send + 'static,
    G: Send + 'static,
{
    let stream = async_stream::stream! {
        let _guard = guard;
        let (sender, mut receiver) = mpsc::channel(BUFFERED_CHUNKS);
        let worker = tokio::task::spawn_blocking(move || {
            let mut writer = ChunkWriter { sender, buffer: Vec::with_capacity(CHUNK_BYTES) };
            if let Err(error) = serde_json::to_writer(&mut writer, &data).map_err(io::Error::other).and_then(|()| writer.flush()) {
                let _ = writer.sender.blocking_send(Err(error));
            }
        });
        while let Some(chunk) = receiver.recv().await {
            yield chunk;
        }
        if let Err(error) = worker.await {
            yield Err(io::Error::other(error));
        }
    };
    Response::builder()
        .header(header::CONTENT_TYPE, "application/json; charset=UTF-8")
        .body(Body::from_stream(stream))
        .unwrap()
}

pub(super) fn stream_attachment<F>(
    content_type: &'static str,
    filename: &str,
    write_fn: F,
) -> Response
where
    F: FnOnce(&mut ChunkWriter) -> io::Result<()> + Send + 'static,
{
    let stream = async_stream::stream! {
        let (sender, mut receiver) = mpsc::channel(BUFFERED_CHUNKS);
        let worker = tokio::task::spawn_blocking(move || {
            let mut writer = ChunkWriter {
                sender,
                buffer: Vec::with_capacity(CHUNK_BYTES),
            };
            if let Err(error) = write_fn(&mut writer).and_then(|()| writer.flush()) {
                let _ = writer.sender.blocking_send(Err(error));
            }
        });
        while let Some(chunk) = receiver.recv().await {
            yield chunk;
        }
        if let Err(error) = worker.await {
            yield Err(io::Error::other(error));
        }
    };
    let disposition = format!("attachment; filename=\"{filename}\"");
    let mut builder = Response::builder()
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "no-store");
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        builder = builder.header(header::CONTENT_DISPOSITION, value);
    }
    builder.body(Body::from_stream(stream)).unwrap()
}

pub(super) fn stream_spooled_attachment(
    content_type: &'static str,
    filename: &str,
    data: tempfile::SpooledData,
) -> Response {
    let content_length = match &data {
        tempfile::SpooledData::InMemory(cursor) => Some(cursor.get_ref().len()),
        tempfile::SpooledData::OnDisk(file) => file.metadata().ok().map(|m| m.len() as usize),
    };
    let stream = async_stream::stream! {
        match data {
            tempfile::SpooledData::InMemory(cursor) => {
                let bytes = Bytes::from(cursor.into_inner());
                let mut offset = 0;
                while offset < bytes.len() {
                    let end = (offset + CHUNK_BYTES).min(bytes.len());
                    yield Ok::<_, io::Error>(bytes.slice(offset..end));
                    offset = end;
                }
            }
            tempfile::SpooledData::OnDisk(file) => {
                use futures_util::StreamExt;
                let mut chunks = tokio_util::io::ReaderStream::with_capacity(
                    tokio::fs::File::from_std(file),
                    CHUNK_BYTES,
                );
                while let Some(chunk) = chunks.next().await {
                    yield chunk;
                }
            }
        }
    };
    let disposition = format!("attachment; filename=\"{filename}\"");
    let mut builder = Response::builder()
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "no-store");
    if let Some(len) = content_length {
        builder = builder.header(header::CONTENT_LENGTH, HeaderValue::from(len));
    }
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        builder = builder.header(header::CONTENT_DISPOSITION, value);
    }
    builder.body(Body::from_stream(stream)).unwrap()
}

pub(super) struct ChunkWriter {
    sender: mpsc::Sender<io::Result<Bytes>>,
    buffer: Vec<u8>,
}

impl Write for ChunkWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut remaining = bytes;
        while !remaining.is_empty() {
            let space = CHUNK_BYTES.saturating_sub(self.buffer.len());
            let take = remaining.len().min(space);
            self.buffer.extend_from_slice(&remaining[..take]);
            remaining = &remaining[take..];
            if self.buffer.len() >= CHUNK_BYTES {
                self.flush()?;
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.buffer.is_empty() {
            return Ok(());
        }
        let chunk = Bytes::from(std::mem::replace(
            &mut self.buffer,
            Vec::with_capacity(CHUNK_BYTES),
        ));
        self.sender
            .blocking_send(Ok(chunk))
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "response receiver dropped"))
    }
}

enum DetailOutcome {
    NotModified(String),
    Body {
        data: tempfile::SpooledData,
        etag: Option<String>,
    },
}

#[allow(clippy::too_many_arguments)]
pub async fn detail_with_etag(
    runtime: codesesh_core::runtime::Runtime,
    pricing: codesesh_core::pricing::Pricing,
    reference: codesesh_core::model::SessionReference,
    cursor: Option<String>,
    message_limit: Option<usize>,
    aliases: Arc<HashMap<codesesh_core::model::SessionReference, String>>,
    headers: HeaderMap,
    etag_namespace: uuid::Uuid,
    guard: tokio::sync::OwnedSemaphorePermit,
) -> Response {
    let result = runtime
        .read(move |connection| {
            // Single read transaction keeps head, document metadata, messages, and file activity on one snapshot.
            let _tx = if connection.is_autocommit() {
                Some(connection.unchecked_transaction()?)
            } else {
                None
            };
            let head = codesesh_core::storage::head_from_connection(connection, &reference)?
                .ok_or(DetailNotReady)?;
            let mut spool = tempfile::spooled_tempfile(DETAIL_IN_MEMORY_LIMIT);
            let mut writer = io::BufWriter::with_capacity(CHUNK_BYTES, &mut spool);
            let mut computed_etag: Option<String> = None;
            let mut wrote_header = false;
            let mut first = true;
            let pricing_generation = pricing.generation();
            let check_etag = |head: &codesesh_core::model::SessionHead,
                              inputs: &codesesh_core::storage::DetailEtagInputs|
             -> bool {
                let alias = aliases.get(&head.reference).map(String::as_str);
                let tag = super::etag::weak_etag(
                    etag_namespace,
                    &serde_json::json!([
                        "session-detail",
                        head,
                        inputs.indexed_message_count,
                        &inputs.content_hash,
                        inputs.indexed_at,
                        inputs.detail_version,
                        &inputs.tail_digest,
                        inputs.cost_revision,
                        inputs.pending_reindex,
                        pricing_generation,
                        &cursor,
                        message_limit,
                        alias
                    ]),
                );
                let matched = super::etag::matches_if_none_match(&headers, &tag);
                computed_etag = Some(tag);
                matched
            };
            let outcome = codesesh_core::storage::visit_detail_message_page_raw(
                connection,
                head,
                cursor.as_deref(),
                message_limit,
                check_etag,
                |mut raw| {
                    if !wrote_header {
                        writer.write_all(b"{\"messages\":[")?;
                        wrote_header = true;
                    }
                    raw.message.cost_breakdown = pricing.message_cost_breakdown(&raw.message);
                    if !first {
                        writer.write_all(b",")?;
                    }
                    first = false;
                    match raw.parts {
                        codesesh_core::storage::RawMessageParts::RawJson(raw_json) => {
                            let raw_parts = serde_json::value::RawValue::from_string(raw_json)?;
                            let msg = WireMessageRawParts {
                                id: &raw.message.id,
                                role: &raw.message.role,
                                agent: &raw.message.agent,
                                time_created: raw.message.time_created,
                                time_completed: &raw.message.time_completed,
                                mode: &raw.message.mode,
                                model: &raw.message.model,
                                provider: &raw.message.provider,
                                tokens: &raw.message.tokens,
                                cost: &raw.message.cost,
                                cost_source: &raw.message.cost_source,
                                cost_breakdown: &raw.message.cost_breakdown,
                                parts: &raw_parts,
                                subagent_id: &raw.message.subagent_id,
                                nickname: &raw.message.nickname,
                                automated: &raw.message.automated,
                            };
                            serde_json::to_writer(&mut writer, &msg)?;
                        }
                        codesesh_core::storage::RawMessageParts::Decoded(parts) => {
                            raw.message.parts = parts;
                            let message = super::wire::message(raw.message)?;
                            serde_json::to_writer(&mut writer, &message)?;
                        }
                    }
                    Ok(())
                },
            )?
            .ok_or(DetailNotReady)?;
            let (mut detail, total) = match outcome {
                Err(()) => {
                    return Ok(DetailOutcome::NotModified(
                        computed_etag.expect("etag computed when matched"),
                    ));
                }
                Ok(pair) => pair,
            };
            if !wrote_header {
                writer.write_all(b"{\"messages\":[")?;
            }
            super::decorate(&mut detail.head, &aliases);
            let detail = super::wire::detail(detail)?;
            let footer = WireDetailFooter {
                head: detail.head,
                model_usage: detail.model_usage,
                project_identity_input_signature: detail.project_identity_input_signature,
                project_identity_resolver_revision: detail.project_identity_resolver_revision,
                smart_tags_classifier_revision: detail.smart_tags_classifier_revision,
                smart_tags_source_updated_at: detail.smart_tags_source_updated_at,
                detail_freshness: detail.detail_freshness,
                message_cursor: detail.message_cursor,
                message_update: detail.message_update,
                message_total: message_limit.map(|_| total as f64),
                file_activity: detail.file_activity,
            };
            let footer_bytes = serde_json::to_vec(&footer)?;
            writer.write_all(b"],")?;
            writer.write_all(&footer_bytes[1..])?;
            writer.flush()?;
            drop(writer);
            spool.rewind()?;
            Ok(DetailOutcome::Body {
                data: spool.into_inner(),
                etag: computed_etag,
            })
        })
        .await;
    let (data, etag) = match result {
        Ok(DetailOutcome::NotModified(tag)) => return super::etag::not_modified(&tag),
        Ok(DetailOutcome::Body { data, etag }) => (data, etag),
        Err(error) if error.is::<codesesh_core::runtime::ReadBusy>() => {
            return super::retry("Session details busy; retry later");
        }
        Err(error) if error.is::<DetailNotReady>() => {
            return super::retry("Session detail not ready; retry later");
        }
        Err(_) => {
            return super::error(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load session",
            );
        }
    };
    let content_length = match &data {
        tempfile::SpooledData::InMemory(cursor) => Some(cursor.get_ref().len()),
        tempfile::SpooledData::OnDisk(file) => file.metadata().ok().map(|m| m.len() as usize),
    };
    let stream = async_stream::stream! {
        let _guard = guard;
        match data {
            tempfile::SpooledData::InMemory(cursor) => {
                let bytes = Bytes::from(cursor.into_inner());
                let mut offset = 0;
                while offset < bytes.len() {
                    let end = (offset + CHUNK_BYTES).min(bytes.len());
                    yield Ok::<_, io::Error>(bytes.slice(offset..end));
                    offset = end;
                }
            }
            tempfile::SpooledData::OnDisk(file) => {
                use futures_util::StreamExt;
                let mut chunks = tokio_util::io::ReaderStream::with_capacity(tokio::fs::File::from_std(file), CHUNK_BYTES);
                while let Some(chunk) = chunks.next().await { yield chunk; }
            }
        }
    };
    let mut builder =
        Response::builder().header(header::CONTENT_TYPE, "application/json; charset=UTF-8");
    if let Some(len) = content_length {
        builder = builder.header(header::CONTENT_LENGTH, HeaderValue::from(len));
    }
    let mut response = builder.body(Body::from_stream(stream)).unwrap();
    if let Some(tag) = etag {
        super::etag::apply_headers(&mut response, &tag);
    }
    response
}

#[derive(Debug)]
struct DetailNotReady;
impl std::fmt::Display for DetailNotReady {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("session detail not ready")
    }
}
impl std::error::Error for DetailNotReady {}

#[cfg(test)]
mod tests;
