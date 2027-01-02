use super::{State, error, retry};
use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State as AxumState},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use codesesh_core::sync::{
    DecompressError, MAX_BATCH_UPLOADS, NodeRemovalError, PAYLOAD_VERSION, Upload, UploadPayload,
    WorkerAuthRejection, WorkerHello, check_compatibility, decompress_zstd_bounded,
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

const MINIMUM_WORKER_VERSION: &str = "1.1.1";
const MAX_UPLOAD_BODY_UNCOMPRESSED_BYTES: usize = 16 * 1024 * 1024;
const UPLOAD_BODY_ZSTD_WINDOW_LOG_MAX: u32 = 25;

fn compatibility(version: &str, protocol: u32, payload: u32) -> Option<Response> {
    check_compatibility(version,env!("CARGO_PKG_VERSION"),MINIMUM_WORKER_VERSION,protocol,payload).err().map(|reason| (StatusCode::CONFLICT,Json(json!({"error":reason,"hubVersion":env!("CARGO_PKG_VERSION"),"minimumWorkerVersion":MINIMUM_WORKER_VERSION}))).into_response())
}

struct AuthenticatedWorker {
    node: String,
}

struct NodeUploadPermit {
    state: Arc<State>,
    key: String,
    permit: Option<tokio::sync::OwnedSemaphorePermit>,
}

impl NodeUploadPermit {
    fn try_acquire(state: Arc<State>, key: String) -> Result<Self, &'static str> {
        let permit = {
            let Ok(mut slots) = state.node_uploads.lock() else {
                return Err("Node upload state is unavailable");
            };
            let slot = slots
                .entry(key.clone())
                .or_insert_with(|| Arc::new(tokio::sync::Semaphore::new(1)));
            match Arc::clone(slot).try_acquire_owned() {
                Ok(permit) => permit,
                Err(_) => return Err("This node already has an upload in flight"),
            }
        };
        Ok(Self {
            state,
            key,
            permit: Some(permit),
        })
    }
}

impl Drop for NodeUploadPermit {
    fn drop(&mut self) {
        if let Ok(mut slots) = self.state.node_uploads.lock() {
            drop(self.permit.take());
            // Acquiring and releasing happen under the same lock, so strong_count == 1 means idle.
            if slots
                .get(&self.key)
                .is_some_and(|slot| Arc::strong_count(slot) == 1)
            {
                slots.remove(&self.key);
            }
        }
    }
}

fn worker_headers(headers: &HeaderMap) -> Option<(String, String)> {
    let credential = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|v| v.len() == 64)?
        .to_owned();
    let instance = headers
        .get("x-codesesh-worker-instance")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    Some((credential, instance))
}

fn worker_auth_error(failure: &anyhow::Error) -> Option<Response> {
    match failure.downcast_ref::<WorkerAuthRejection>() {
        Some(reason @ WorkerAuthRejection::InvalidCredentialOrInstance) => {
            Some(error(StatusCode::UNAUTHORIZED, &reason.to_string()))
        }
        Some(reason @ WorkerAuthRejection::InstanceConflict) => Some(
            (
                [(axum::http::header::RETRY_AFTER, "2")],
                error(StatusCode::CONFLICT, &reason.to_string()),
            )
                .into_response(),
        ),
        None => None,
    }
}

fn worker_operation_error(failure: &anyhow::Error) -> Response {
    if codesesh_core::sync::is_transient_storage_error(failure) {
        retry("Hub is temporarily unavailable")
    } else {
        error(StatusCode::CONFLICT, &failure.to_string())
    }
}

async fn with_worker<T: Send + 'static>(
    state: &State,
    headers: &HeaderMap,
    operation: impl FnOnce(&mut codesesh_core::storage::Cache, AuthenticatedWorker) -> anyhow::Result<T>
    + Send
    + 'static,
) -> Result<T, Response> {
    let Some((credential, instance)) = worker_headers(headers) else {
        return Err(error(
            StatusCode::UNAUTHORIZED,
            "Worker credential required",
        ));
    };
    state
        .runtime
        .hub_control(move |cache| {
            let node = cache.authenticate_worker(&credential)?;
            cache.claim_worker_instance(&node, &instance)?;
            Ok(operation(cache, AuthenticatedWorker { node }))
        })
        .await
        .map_err(|failure| {
            worker_auth_error(&failure)
                .unwrap_or_else(|| retry("Worker authentication is temporarily unavailable"))
        })?
        .map_err(|failure| worker_operation_error(&failure))
}

pub async fn goodbye(AxumState(state): AxumState<Arc<State>>, headers: HeaderMap) -> Response {
    let Some((credential, instance)) = worker_headers(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "Worker credential required");
    };
    match state
        .runtime
        .hub_control(move |cache| {
            let node = cache.authenticate_worker(&credential)?;
            cache.release_worker_instance(&node, &instance)
        })
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(failure) => worker_auth_error(&failure)
            .unwrap_or_else(|| retry("Worker authentication is temporarily unavailable")),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pair {
    token: String,
    name: String,
    hello: WorkerHello,
}

pub async fn pair(
    AxumState(state): AxumState<Arc<State>>,
    headers: HeaderMap,
    Json(request): Json<Pair>,
) -> Response {
    let local_hub_id = headers
        .get("x-codesesh-local-hub-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let local_proof = headers
        .get("x-codesesh-local-proof")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    if local_proof.is_some() != local_hub_id.is_some() {
        return error(StatusCode::BAD_REQUEST, "Incomplete local Worker proof");
    }
    if let Some(response) = compatibility(
        &request.hello.version,
        request.hello.protocol_version,
        request.hello.payload_version,
    ) {
        return response;
    }
    match state
        .runtime
        .hub_control(move |cache| {
            cache.pair_worker_with_origin(
                &request.token,
                &request.name,
                &request.hello.version,
                &request.hello.stream_id,
                local_hub_id.as_deref().zip(local_proof.as_deref()),
            )
        })
        .await
    {
        Ok(grant) => Json(grant).into_response(),
        Err(failure) if failure.is::<codesesh_core::runtime::ReadBusy>() => retry("Hub is busy"),
        Err(_) => error(
            StatusCode::UNAUTHORIZED,
            "Pairing failed: token expired, already used, or request invalid",
        ),
    }
}

pub async fn hello(
    AxumState(state): AxumState<Arc<State>>,
    headers: HeaderMap,
    Json(request): Json<WorkerHello>,
) -> Response {
    match with_worker(&state, &headers, move |cache, auth| {
        cache.worker_hello(&auth.node, &request, MINIMUM_WORKER_VERSION)
    })
    .await
    {
        Ok(hello) => {
            let keep_info = hello.error.is_some();
            let mut response = Json(hello).into_response();
            if keep_info {
                response
                    .extensions_mut()
                    .insert(super::security::KeepInfoLog);
            }
            response
        }
        Err(response) => response,
    }
}

pub async fn upload(
    AxumState(state): AxumState<Arc<State>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let encoding = headers
        .get(header::CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim().to_ascii_lowercase());
    let payload_result = match encoding.as_deref() {
        None | Some("") | Some("identity") => {
            if body.len() > 16 * 1024 {
                tokio::task::spawn_blocking(move || serde_json::from_slice::<UploadPayload>(&body))
                    .await
                    .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "Upload decode failed"))
                    .and_then(|parsed| {
                        parsed.map_err(|err| {
                            let status = if err.is_data() {
                                StatusCode::UNPROCESSABLE_ENTITY
                            } else {
                                StatusCode::BAD_REQUEST
                            };
                            error(status, &format!("Invalid upload payload: {err}"))
                        })
                    })
            } else {
                serde_json::from_slice::<UploadPayload>(&body).map_err(|err| {
                    let status = if err.is_data() {
                        StatusCode::UNPROCESSABLE_ENTITY
                    } else {
                        StatusCode::BAD_REQUEST
                    };
                    error(status, &format!("Invalid upload payload: {err}"))
                })
            }
        }
        Some("zstd") => tokio::task::spawn_blocking(move || {
            let raw = decompress_zstd_bounded(
                &body,
                MAX_UPLOAD_BODY_UNCOMPRESSED_BYTES,
                UPLOAD_BODY_ZSTD_WINDOW_LOG_MAX,
            )
            .map_err(|err| match err {
                DecompressError::TooLarge => (
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "Decompressed upload body too large".to_owned(),
                ),
                DecompressError::Invalid(io_err) => (
                    StatusCode::BAD_REQUEST,
                    format!("Invalid zstd upload body: {io_err}"),
                ),
            })?;
            serde_json::from_slice::<UploadPayload>(&raw).map_err(|err| {
                let status = if err.is_data() {
                    StatusCode::UNPROCESSABLE_ENTITY
                } else {
                    StatusCode::BAD_REQUEST
                };
                (status, format!("Invalid upload payload: {err}"))
            })
        })
        .await
        .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "Upload decode failed"))
        .and_then(|parsed| parsed.map_err(|(status, msg)| error(status, &msg))),
        Some(_) => Err(error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Unsupported Content-Encoding; expected identity or zstd",
        )),
    };
    let payload = match payload_result {
        Ok(payload) => payload,
        Err(response) => return response,
    };

    let version = headers
        .get("x-codesesh-worker-version")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let protocol = headers
        .get("x-codesesh-protocol-version")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let request = match payload {
        UploadPayload::Single(upload) => {
            if let Some(response) = compatibility(version, protocol, upload.payload_version) {
                return response;
            }
            upload
        }
        UploadPayload::Batch(batch) => {
            if batch.uploads.is_empty() || batch.uploads.len() > MAX_BATCH_UPLOADS {
                return error(
                    StatusCode::BAD_REQUEST,
                    "Upload batch must contain between 1 and 128 items",
                );
            }
            for item in &batch.uploads {
                if let Some(response) = compatibility(version, protocol, item.payload_version) {
                    return response;
                }
            }
            Upload::batch(batch.epoch, batch.stream_id, batch.uploads)
        }
    };
    let Some((credential, instance)) = worker_headers(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "Worker credential required");
    };
    if uuid::Uuid::parse_str(&instance).is_err() {
        return error(
            StatusCode::UNAUTHORIZED,
            &WorkerAuthRejection::InvalidCredentialOrInstance.to_string(),
        );
    }
    let Ok(_global) = state.upload_slots.clone().try_acquire_owned() else {
        return retry("Hub upload capacity is busy");
    };
    let _node = match NodeUploadPermit::try_acquire(Arc::clone(&state), credential.clone()) {
        Ok(permit) => permit,
        Err(message) => return retry(message),
    };
    let pricing = match state.pricing.snapshot() {
        Ok(pricing) => pricing,
        Err(_) => return retry("Pricing is temporarily unavailable"),
    };
    match state
        .runtime
        .receive_worker_upload(credential, instance, request, pricing)
        .await
    {
        Ok(receipt) => Json(receipt).into_response(),
        Err(failure) => {
            if failure.is::<codesesh_core::runtime::WorkerAuthUnavailable>() {
                retry("Worker authentication is temporarily unavailable")
            } else {
                worker_auth_error(&failure).unwrap_or_else(|| worker_operation_error(&failure))
            }
        }
    }
}

fn weak_etag_from_bytes(namespace: uuid::Uuid, body: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;
    let mut hasher = Sha256::new();
    hasher.update(namespace.as_bytes());
    hasher.update(body);
    let digest = hasher.finalize();
    let mut tag = String::with_capacity(3 + 32 + 1);
    tag.push_str("W/\"");
    for byte in &digest[..16] {
        let _ = write!(&mut tag, "{byte:02x}");
    }
    tag.push('"');
    tag
}

pub async fn nodes(AxumState(state): AxumState<Arc<State>>, headers: HeaderMap) -> Response {
    if !state.hub_enabled {
        return error(StatusCode::NOT_FOUND, "Hub mode is not enabled");
    }
    let snapshot = state.runtime.snapshot();
    let mut local_sessions = 0usize;
    let mut activity: std::collections::HashMap<
        &str,
        std::collections::HashMap<&str, codesesh_core::sync::NodeAgentActivity>,
    > = std::collections::HashMap::new();
    for head in snapshot.iter() {
        let node_id = head.reference.source_node_id.as_str();
        if node_id == "local" {
            local_sessions += 1;
        }
        let entry = activity
            .entry(node_id)
            .or_default()
            .entry(head.reference.agent_name.as_str())
            .or_default();
        entry.sessions += 1;
        entry.last_activity = Some(
            entry
                .last_activity
                .map_or(head.time_updated, |last| last.max(head.time_updated)),
        );
    }
    let enabled = state.runtime.scans_local_agents();
    let local = (enabled || local_sessions > 0).then_some(codesesh_core::sync::LocalNode {
        enabled,
        sessions: local_sessions,
    });
    match state
        .runtime
        .read(move |conn| {
            codesesh_core::sync::HubNodes::load_from_connection(
                conn,
                local,
                env!("CARGO_PKG_VERSION").into(),
                MINIMUM_WORKER_VERSION.into(),
            )
        })
        .await
    {
        Ok(mut hub_nodes) => {
            for node in &mut hub_nodes.nodes {
                if let Some(agents) = activity.remove(node.id.as_str()) {
                    node.agents = agents
                        .into_iter()
                        .map(|(agent, stats)| (agent.to_owned(), stats))
                        .collect();
                }
            }
            let Ok(body) = serde_json::to_vec(&hub_nodes) else {
                return error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to serialize node state",
                );
            };
            let tag = weak_etag_from_bytes(state.etag_namespace, &body);
            if super::etag::matches_if_none_match(&headers, &tag) {
                return super::etag::not_modified(&tag);
            }
            let mut response = Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(body))
                .expect("nodes response");
            super::etag::apply_headers(&mut response, &tag);
            response
        }
        Err(_) => retry("Node state is temporarily unavailable"),
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PairingTokenRequest {
    #[serde(default)]
    replace_token: Option<String>,
}

pub async fn pairing_token(AxumState(state): AxumState<Arc<State>>, body: Bytes) -> Response {
    if !state.hub_enabled {
        return error(StatusCode::NOT_FOUND, "Hub mode is not enabled");
    }
    let request = if body.is_empty() {
        PairingTokenRequest::default()
    } else {
        match serde_json::from_slice::<PairingTokenRequest>(&body) {
            Ok(request) => request,
            Err(_) => return error(StatusCode::BAD_REQUEST, "Invalid pairing token request"),
        }
    };
    let replace_token = request
        .replace_token
        .filter(|token| !token.trim().is_empty());
    match state
        .runtime
        .hub_control(move |cache| match replace_token.as_deref() {
            Some(previous) => cache.replace_pairing_token(previous),
            None => cache.create_pairing_token(),
        })
        .await
    {
        Ok(token) => Json(json!({"token":token,"expiresInSeconds":600})).into_response(),
        Err(_) => retry("Pairing is temporarily unavailable"),
    }
}

pub async fn revoke(AxumState(state): AxumState<Arc<State>>, Path(node): Path<String>) -> Response {
    if !state.hub_enabled {
        return error(StatusCode::NOT_FOUND, "Hub mode is not enabled");
    }
    match state
        .runtime
        .hub_control(move |cache| cache.revoke_worker(&node))
        .await
    {
        Ok(()) => Json(json!({"revoked":true})).into_response(),
        Err(failure) if failure.is::<codesesh_core::runtime::ReadBusy>() => retry("Hub is busy"),
        Err(_) => error(StatusCode::NOT_FOUND, "Unknown node"),
    }
}

pub async fn remove(AxumState(state): AxumState<Arc<State>>, Path(node): Path<String>) -> Response {
    if !state.hub_enabled {
        return error(StatusCode::NOT_FOUND, "Hub mode is not enabled");
    }
    match state
        .runtime
        .hub_control(move |cache| cache.remove_worker(&node))
        .await
    {
        Ok(()) => Json(json!({"removed":true})).into_response(),
        Err(failure) if failure.is::<codesesh_core::runtime::ReadBusy>() => retry("Hub is busy"),
        Err(failure) => match failure.downcast_ref::<NodeRemovalError>() {
            Some(reason @ NodeRemovalError::NotFound) => {
                error(StatusCode::NOT_FOUND, &reason.to_string())
            }
            Some(
                reason @ (NodeRemovalError::LocalSource
                | NodeRemovalError::NotRevoked
                | NodeRemovalError::HasHistory),
            ) => error(StatusCode::CONFLICT, &reason.to_string()),
            None => retry("Node removal is temporarily unavailable"),
        },
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rescan {
    #[serde(default)]
    node_ids: Vec<String>,
    #[serde(default)]
    agents: Vec<String>,
}

pub async fn rescan(
    AxumState(state): AxumState<Arc<State>>,
    Json(request): Json<Rescan>,
) -> Response {
    if !state.hub_enabled {
        return error(StatusCode::NOT_FOUND, "Hub mode is not enabled");
    }
    match state
        .runtime
        .hub_control(move |cache| {
            cache.request_rescan(&request.node_ids, &request.agents, "manual")
        })
        .await
    {
        Ok(tasks) => Json(json!({"tasks":tasks})).into_response(),
        Err(failure) if failure.is::<codesesh_core::runtime::ReadBusy>() => retry("Hub is busy"),
        Err(failure) => error(StatusCode::BAD_REQUEST, &failure.to_string()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rename {
    name: String,
}

pub async fn rename(
    AxumState(state): AxumState<Arc<State>>,
    Path(node): Path<String>,
    Json(request): Json<Rename>,
) -> Response {
    if !state.hub_enabled {
        return error(StatusCode::NOT_FOUND, "Hub mode is not enabled");
    }
    match state
        .runtime
        .hub_control(move |cache| cache.rename_worker(&node, &request.name))
        .await
    {
        Ok(()) => Json(json!({"renamed":true})).into_response(),
        Err(failure) if failure.is::<codesesh_core::runtime::ReadBusy>() => retry("Hub is busy"),
        Err(failure) => error(StatusCode::BAD_REQUEST, &failure.to_string()),
    }
}

#[derive(Deserialize)]
pub struct IgnoreSource {
    ignored: bool,
}

pub async fn ignore_source(
    AxumState(state): AxumState<Arc<State>>,
    Path((node, agent)): Path<(String, String)>,
    Json(request): Json<IgnoreSource>,
) -> Response {
    if !state.hub_enabled {
        return error(StatusCode::NOT_FOUND, "Hub mode is not enabled");
    }
    if !state.known(&agent) {
        return error(StatusCode::BAD_REQUEST, "Unknown agent");
    }
    match state
        .runtime
        .hub_control(move |cache| cache.set_source_ignored(&node, &agent, request.ignored))
        .await
    {
        Ok(()) => Json(json!({"ignored":request.ignored})).into_response(),
        Err(failure) if failure.is::<codesesh_core::runtime::ReadBusy>() => retry("Hub is busy"),
        Err(failure) => error(StatusCode::BAD_REQUEST, &failure.to_string()),
    }
}

pub async fn recover(
    AxumState(state): AxumState<Arc<State>>,
    headers: HeaderMap,
    Json(request): Json<codesesh_core::sync::Recovery>,
) -> Response {
    let version = headers
        .get("x-codesesh-worker-version")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let protocol = headers
        .get("x-codesesh-protocol-version")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if let Some(response) = compatibility(version, protocol, PAYLOAD_VERSION) {
        return response;
    }
    match with_worker(&state, &headers, move |cache, auth| {
        cache.recover_worker(&auth.node, &request)
    })
    .await
    {
        Ok(()) => Json(json!({"recovered":true})).into_response(),
        Err(response) => response,
    }
}

#[derive(Deserialize)]
pub struct TaskHistoryQuery {
    before: Option<i64>,
}

pub async fn task_history(
    AxumState(state): AxumState<Arc<State>>,
    Path(node): Path<String>,
    Query(query): Query<TaskHistoryQuery>,
) -> Response {
    if !state.hub_enabled {
        return error(StatusCode::NOT_FOUND, "Hub mode is not enabled");
    }
    match state
        .runtime
        .hub_control(move |cache| cache.rescan_history(&node, query.before))
        .await
    {
        Ok(page) => Json(page).into_response(),
        Err(_) => retry("Task history is temporarily unavailable"),
    }
}

pub async fn cancel_task(
    AxumState(state): AxumState<Arc<State>>,
    Path((node, task)): Path<(String, String)>,
) -> Response {
    if !state.hub_enabled {
        return error(StatusCode::NOT_FOUND, "Hub mode is not enabled");
    }
    match state
        .runtime
        .hub_control(move |cache| cache.cancel_rescan(&node, &task))
        .await
    {
        Ok(true) => Json(json!({"cancelled":true})).into_response(),
        Ok(false) => error(
            StatusCode::CONFLICT,
            "Only active tasks can be cancelled. Refresh node state.",
        ),
        Err(_) => retry("Hub is busy"),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairingStatusRequest {
    token: String,
}

pub async fn pairing_status(
    AxumState(state): AxumState<Arc<State>>,
    Json(request): Json<PairingStatusRequest>,
) -> Response {
    if !state.hub_enabled {
        return error(StatusCode::NOT_FOUND, "Hub mode is not enabled");
    }
    match state
        .runtime
        .hub_control(move |cache| cache.pairing_status(&request.token))
        .await
    {
        Ok(node_id) => Json(json!({"nodeId": node_id})).into_response(),
        Err(_) => retry("Pairing status is temporarily unavailable"),
    }
}

pub async fn replacement_token(
    AxumState(state): AxumState<Arc<State>>,
    Path(node): Path<String>,
) -> Response {
    if !state.hub_enabled {
        return error(StatusCode::NOT_FOUND, "Hub mode is not enabled");
    }
    match state
        .runtime
        .hub_control(move |cache| cache.create_replacement_token(&node))
        .await
    {
        Ok(token) => Json(json!({"token":token,"expiresInSeconds":600})).into_response(),
        Err(failure) if failure.is::<codesesh_core::runtime::ReadBusy>() => retry("Hub is busy"),
        Err(_) => error(StatusCode::NOT_FOUND, "Unknown node"),
    }
}
