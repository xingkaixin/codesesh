mod connection;
mod scanning;

use crate::service::Phase;
use anyhow::{Context, Result, ensure};
use codesesh_core::{
    discovery::{self, PathEnvironment},
    sync::{
        HistoryChoice, HubHello, MAX_BATCH_UPLOADS, PAYLOAD_VERSION, PROTOCOL_VERSION,
        PairingGrant, PendingRawUpload, Receipt, WorkerHello, WorkerStore,
    },
};
use reqwest::StatusCode;
use serde::Serialize;
use std::time::{Duration, Instant};

const HISTORY_IMPORT_BATCH_SIZE: usize = 64;
const DEFAULT_MAX_WIRE_BYTES: usize = 900 * 1024;
const MAX_BATCH_RAW_JSON_BYTES: usize = 4 * 1024 * 1024;
const ZSTD_WIRE_LEVEL: i32 = 1;
const DEFAULT_WIRE_RATIO: f64 = 0.80;
const MIN_WIRE_RATIO: f64 = 0.25;
const MAX_WIRE_RATIO: f64 = 1.0;
const WIRE_BUDGET_MARGIN: f64 = 0.98;
const WIRE_ITEM_ENVELOPE_BYTES: usize = 128;
const DRAIN_HELLO_MIN_GAP: Duration = Duration::from_secs(2);

#[derive(Clone, Copy)]
struct HubCapabilities {
    max_batch_uploads: usize,
    max_batch_bytes: usize,
    supports_zstd: bool,
}

impl Default for HubCapabilities {
    fn default() -> Self {
        Self {
            max_batch_uploads: 1,
            max_batch_bytes: DEFAULT_MAX_WIRE_BYTES,
            supports_zstd: false,
        }
    }
}

impl HubCapabilities {
    fn from_hello(hello: &HubHello) -> Self {
        let max_batch_uploads = hello
            .max_batch_uploads
            .map(|limit| (limit as usize).clamp(1, MAX_BATCH_UPLOADS))
            .unwrap_or(1);
        let max_batch_bytes = hello
            .max_batch_bytes
            .map(|limit| (limit as usize).clamp(64 * 1024, DEFAULT_MAX_WIRE_BYTES))
            .unwrap_or(DEFAULT_MAX_WIRE_BYTES);
        let supports_zstd = hello
            .upload_encodings
            .iter()
            .any(|enc| enc.eq_ignore_ascii_case("zstd"));
        Self {
            max_batch_uploads,
            max_batch_bytes,
            supports_zstd,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RawSingleUpload<'a> {
    epoch: &'a str,
    stream_id: &'a str,
    sequence: i64,
    payload_version: u32,
    digest: &'a str,
    operation: &'a serde_json::value::RawValue,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RawBatchUploadItem<'a> {
    sequence: i64,
    payload_version: u32,
    digest: &'a str,
    operation: &'a serde_json::value::RawValue,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RawUploadBatch<'a> {
    epoch: &'a str,
    stream_id: &'a str,
    uploads: &'a [RawBatchUploadItem<'a>],
}

struct BatchSizer {
    wire_ratio: f64,
    compressor: Option<zstd::bulk::Compressor<'static>>,
}

impl Default for BatchSizer {
    fn default() -> Self {
        Self {
            wire_ratio: DEFAULT_WIRE_RATIO,
            compressor: None,
        }
    }
}

impl BatchSizer {
    fn raw_budget(&self, caps: HubCapabilities) -> usize {
        if !caps.supports_zstd {
            return caps.max_batch_bytes.saturating_sub(256).max(1);
        }
        let target =
            ((caps.max_batch_bytes as f64) * WIRE_BUDGET_MARGIN / self.wire_ratio) as usize;
        target.clamp(caps.max_batch_bytes, MAX_BATCH_RAW_JSON_BYTES)
    }

    fn serialize_prefix(
        epoch: &str,
        stream_id: &str,
        items: &[PendingRawUpload],
        count: usize,
        caps: HubCapabilities,
    ) -> Result<Vec<u8>> {
        let slice = &items[..count];
        if caps.max_batch_uploads > 1 && (count > 1 || caps.supports_zstd) {
            let batch_items: Vec<_> = slice
                .iter()
                .map(|item| RawBatchUploadItem {
                    sequence: item.sequence,
                    payload_version: item.payload_version,
                    digest: &item.digest,
                    operation: item.operation_json.as_ref(),
                })
                .collect();
            Ok(serde_json::to_vec(&RawUploadBatch {
                epoch,
                stream_id,
                uploads: &batch_items,
            })?)
        } else {
            let item = &slice[0];
            Ok(serde_json::to_vec(&RawSingleUpload {
                epoch,
                stream_id,
                sequence: item.sequence,
                payload_version: item.payload_version,
                digest: &item.digest,
                operation: item.operation_json.as_ref(),
            })?)
        }
    }

    fn encode_prefix(
        &mut self,
        epoch: &str,
        stream_id: &str,
        items: &[PendingRawUpload],
        count: usize,
        caps: HubCapabilities,
    ) -> Result<(Vec<u8>, bool, usize)> {
        let json_bytes = Self::serialize_prefix(epoch, stream_id, items, count, caps)?;
        let raw_len = json_bytes.len();
        if caps.supports_zstd {
            let compressor = match &mut self.compressor {
                Some(compressor) => compressor,
                None => self
                    .compressor
                    .insert(zstd::bulk::Compressor::new(ZSTD_WIRE_LEVEL)?),
            };
            let compressed = compressor.compress(&json_bytes)?;
            let use_zstd = compressed.len() < raw_len;
            let body = if use_zstd { compressed } else { json_bytes };
            Ok((body, use_zstd, raw_len))
        } else {
            Ok((json_bytes, false, raw_len))
        }
    }

    fn observe_ratio(&mut self, wire_len: usize, raw_len: usize, overflowed: bool) {
        if raw_len < 32 * 1024 {
            return;
        }
        let observed = (wire_len as f64 / raw_len as f64).clamp(MIN_WIRE_RATIO, MAX_WIRE_RATIO);
        self.wire_ratio = if overflowed {
            self.wire_ratio.max(observed)
        } else {
            (self.wire_ratio * 0.5 + observed * 0.5).clamp(MIN_WIRE_RATIO, MAX_WIRE_RATIO)
        };
    }

    fn encode(
        &mut self,
        epoch: &str,
        stream_id: &str,
        items: &[PendingRawUpload],
        caps: HubCapabilities,
    ) -> Result<(Vec<u8>, bool, usize)> {
        let total_items = items.len().max(1);
        let (body, used_zstd, raw_len) =
            self.encode_prefix(epoch, stream_id, items, total_items, caps)?;
        if body.len() <= caps.max_batch_bytes || total_items == 1 {
            if caps.supports_zstd {
                self.observe_ratio(body.len(), raw_len, false);
            }
            return Ok((body, used_zstd, total_items));
        }

        let mut observed_ratio = (body.len() as f64 / raw_len.max(1) as f64).max(0.1);
        if caps.supports_zstd {
            self.observe_ratio(body.len(), raw_len, true);
        }

        let base_overhead = epoch.len() + stream_id.len() + 64;
        let mut prefix_raw = Vec::with_capacity(total_items + 1);
        prefix_raw.push(base_overhead);
        for item in items.iter().take(total_items) {
            let next = prefix_raw
                .last()
                .copied()
                .unwrap_or(base_overhead)
                .saturating_add(item.operation_json.get().len())
                .saturating_add(WIRE_ITEM_ENVELOPE_BYTES);
            prefix_raw.push(next);
        }

        let mut lo = 1usize;
        let mut hi = total_items - 1;
        let mut best: Option<(Vec<u8>, bool, usize)> = None;
        while lo <= hi {
            let target_raw = ((caps.max_batch_bytes as f64) * 0.96 / observed_ratio) as usize;
            let proportional = (lo..=hi)
                .rev()
                .find(|&count| prefix_raw[count] <= target_raw)
                .unwrap_or(lo);
            let guess = if best.is_some() {
                // Once a fitting candidate exists, binary-search upper counts so we converge in O(log N).
                (lo + hi).div_ceil(2)
            } else {
                proportional
            };
            let (cand_body, cand_zstd, cand_raw) =
                self.encode_prefix(epoch, stream_id, items, guess, caps)?;
            observed_ratio = (cand_body.len() as f64 / cand_raw.max(1) as f64).max(0.1);
            if cand_body.len() <= caps.max_batch_bytes {
                if caps.supports_zstd {
                    self.observe_ratio(cand_body.len(), cand_raw, false);
                }
                if guess == hi || cand_body.len() >= caps.max_batch_bytes * 85 / 100 {
                    return Ok((cand_body, cand_zstd, guess));
                }
                best = Some((cand_body, cand_zstd, guess));
                lo = guess + 1;
            } else {
                if caps.supports_zstd {
                    self.observe_ratio(cand_body.len(), cand_raw, true);
                }
                if guess == 1 {
                    return Ok((cand_body, cand_zstd, 1));
                }
                hi = guess - 1;
            }
        }
        if let Some(found) = best {
            return Ok(found);
        }
        let (single_body, single_zstd, _) = self.encode_prefix(epoch, stream_id, items, 1, caps)?;
        Ok((single_body, single_zstd, 1))
    }
}

#[cfg(test)]
fn encode_upload_request(
    epoch: &str,
    stream_id: &str,
    items: &[PendingRawUpload],
    caps: HubCapabilities,
) -> Result<(Vec<u8>, bool, usize)> {
    BatchSizer::default().encode(epoch, stream_id, items, caps)
}

struct Collector {
    store: WorkerStore,
    scanning: scanning::Scanning,
    agents: Vec<String>,
}

impl Collector {
    fn hello(&self) -> Result<WorkerHello> {
        Ok(WorkerHello {
            collection_status: Some(self.scanning.status(&self.store)?),
            collection_complete: self.store.collection_complete(&self.agents)?,
            collection_error: self.scanning.error().or(self.store.pause_reason()?),
            epoch: self
                .store
                .recovery()?
                .map(|recovery| recovery.epoch)
                .or(self.store.binding()?.map(|(_, grant)| grant.epoch)),
            confirmed_sequence: self.store.confirmed_sequence()?,
            version: env!("CARGO_PKG_VERSION").into(),
            protocol_version: PROTOCOL_VERSION,
            payload_version: PAYLOAD_VERSION,
            stream_id: self.store.stream_id()?,
            queue: self.store.queue_status()?,
            rescan: self.store.rescan_progress()?,
            host: Some(host_info()),
        })
    }
}

fn host_info() -> codesesh_core::sync::HostInfo {
    codesesh_core::sync::HostInfo {
        hostname: host_name().unwrap_or_default(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
    }
}

/// Short host name: macOS reports `name.local`, and the domain adds nothing for identification.
fn host_name() -> Option<String> {
    #[cfg(unix)]
    let name = {
        let mut buffer = [0u8; 256];
        (unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) } == 0).then(|| {
            let end = buffer
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(buffer.len());
            String::from_utf8_lossy(&buffer[..end]).into_owned()
        })
    };
    #[cfg(windows)]
    let name = std::env::var("COMPUTERNAME").ok();
    name.and_then(|name| name.split('.').next().map(str::to_owned))
        .filter(|name| !name.is_empty() && name.len() <= 128)
}

pub async fn run(
    environment: &PathEnvironment,
    agents: &[String],
    hub: &str,
    name: Option<&str>,
    pair_token: Option<&str>,
    pair_token_stdin: bool,
    history: Option<crate::options::History>,
) -> Result<()> {
    let origin = connection::hub_url(hub)?;
    let _lock = crate::node_identity::lock(&environment.home, "collector.lock")?;
    let path = codesesh_core::app_paths::root(&environment.home).join("worker.db");
    let sources = discovery::selected_sources(environment, agents);
    let names = sources.iter().map(|s| s.agent.clone()).collect();
    let mut collector = Collector {
        store: WorkerStore::open(&path)?,
        scanning: scanning::Scanning::new(sources, path.clone()),
        agents: names,
    };
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        "x-codesesh-worker-instance",
        uuid::Uuid::new_v4().to_string().parse()?,
    );
    let client = connection::client(&origin, headers).await?;
    let existing = collector.store.binding()?;
    let explicit_pairing = pair_token.is_some() || pair_token_stdin;
    let mut grant = match existing {
        Some((saved, grant)) if !explicit_pairing => {
            if saved != origin.as_str() {
                let response = client
                    .post(origin.join("api/worker/hello")?)
                    .bearer_auth(&grant.credential)
                    .json(&collector.hello()?)
                    .send()
                    .await?;
                ensure!(
                    response.status().is_success(),
                    "Cannot verify the new Hub URL; existing binding and queue preserved"
                );
                let hello: HubHello = response.json().await?;
                ensure!(
                    hello.hub_id == grant.hub_id,
                    "HUB_IDENTITY_CHANGED: supply a new pairing token explicitly; queue preserved"
                );
                collector.store.update_origin(origin.as_str())?;
            }
            grant
        }
        existing => {
            let token = if pair_token_stdin {
                eprintln!("Pairing token:");
                tokio::task::spawn_blocking(|| -> Result<String> {
                    use std::io::{BufRead, Read};
                    let mut value = String::new();
                    std::io::stdin().lock().take(513).read_line(&mut value)?;
                    ensure!(value.trim().len() == 64, "Invalid pairing token length");
                    Ok(value.trim().to_owned())
                })
                .await??
            } else {
                pair_token.map(str::to_owned).or_else(||std::env::var("CODESESH_PAIRING_TOKEN").ok()).context("Pairing required: create a token in the Hub, then use --pair-token-stdin or CODESESH_PAIRING_TOKEN")?
            };
            let root = codesesh_core::app_paths::root(&environment.home);
            let local_identity =
                if root.join("local-worker-key").exists() && root.join("hub-identity").exists() {
                    Some((
                        std::fs::read_to_string(root.join("hub-identity"))?,
                        std::fs::read_to_string(root.join("local-worker-key"))?,
                    ))
                } else {
                    None
                };
            let stream = collector.store.stream_id()?;
            let mut request = client.post(origin.join("api/worker/pair")?).json(&serde_json::json!({"token":token,"name":name.map(str::to_owned).or_else(host_name).unwrap_or_else(||"Worker".into()),"hello":collector.hello()?}));
            if let Some((hub_id, key)) = &local_identity {
                request = request
                    .header("x-codesesh-local-hub-id", hub_id.trim())
                    .header(
                        "x-codesesh-local-proof",
                        codesesh_core::sync::local_worker_proof(
                            key,
                            hub_id.trim(),
                            &token,
                            &stream,
                        ),
                    );
            }
            let response = request.send().await?;
            ensure!(
                response.status().is_success(),
                "Hub rejected pairing (HTTP {}): {}",
                response.status(),
                response.text().await.unwrap_or_default()
            );
            let grant: PairingGrant = response.json().await?;
            if let Ok(identity) = std::fs::read_to_string(root.join("hub-identity")) {
                ensure!(
                    identity.trim() != grant.hub_id
                        || grant.node_id == codesesh_core::model::LOCAL_SOURCE_NODE_ID,
                    "This machine's Hub did not confirm the local source. Restart Hub with this version before pairing again; no history was uploaded."
                );
            }
            if existing.is_some() {
                collector.store.rebind(origin.as_str(), &grant)?;
            } else {
                collector.store.bind(origin.as_str(), &grant)?;
            }
            grant
        }
    };
    crate::service::clear_pairing(&environment.home);
    if grant.node_id == codesesh_core::model::LOCAL_SOURCE_NODE_ID {
        let root = codesesh_core::app_paths::root(&environment.home);
        let identity = std::fs::read_to_string(root.join("hub-identity"))
            .context("Local Worker requires this Hub's installation identity")?;
        ensure!(
            identity.trim() == grant.hub_id,
            "Hub returned a local source belonging to another installation"
        );
        if collector.store.history_choice()? != Some(HistoryChoice::Local)
            && collector.store.next_upload()?.is_none()
            && collector.store.recovery()?.is_none()
        {
            eprintln!(
                "Same-machine Hub verified; adopting existing local scan progress (no history import)."
            );
            crate::service::report(
                Phase::Starting,
                "Adopting existing local scan progress",
                None,
                None,
            );
            let archive = root.join("codesesh.db");
            let mut store = collector.store;
            let local_grant = grant.clone();
            collector.store = tokio::task::spawn_blocking(move || -> Result<WorkerStore> {
                let cache = codesesh_core::storage::Cache::open_read_only(&archive)?;
                if let Some(count) = store.adopt_local_history(&cache, &local_grant)? {
                    eprintln!("Local Worker ready: {count} existing sessions retained under the same source.");
                }
                Ok(store)
            })
            .await??;
        }
    } else if collector.store.history_choice()?.is_none() {
        let archive = codesesh_core::app_paths::root(&environment.home).join("codesesh.db");
        let choice = if archive.exists() {
            history.context("Existing standalone history found. Worker is paired; rerun without a pairing token and choose --history import to upload it, or --history ignore to leave it untouched. Neither option deletes the original database.")?
        } else {
            crate::options::History::Ignore
        };
        if matches!(choice, crate::options::History::Import) {
            let mut store = collector.store;
            collector.store = tokio::task::spawn_blocking(move || -> Result<WorkerStore> {
                let cache = crate::cache_open::open(&archive)?;
                let mut buffered: std::collections::BTreeMap<
                    String,
                    Vec<codesesh_core::agents::ParsedSession>,
                > = std::collections::BTreeMap::new();
                let flush_agent = |store: &mut WorkerStore,
                                   agent: &str,
                                   sessions: Vec<codesesh_core::agents::ParsedSession>|
                 -> Result<()> {
                    if sessions.is_empty() {
                        return Ok(());
                    }
                    let mut batch = codesesh_core::runtime::ScanBatch {
                        source_presence: None,
                        sessions,
                        removed: Vec::new(),
                        checkpoint: None,
                        complete: false,
                        completion: None,
                        on_reject: None,
                        pricing: None,
                    };
                    store.save_batch(agent, &mut batch)
                };
                for head in cache.snapshot()? {
                    if head.reference.source_node_id != codesesh_core::model::LOCAL_SOURCE_NODE_ID {
                        continue;
                    }
                    if let Some(captured) = cache.capture_session(&head.reference)? {
                        let agent = head.reference.agent_name.clone();
                        let entry = buffered.entry(agent.clone()).or_default();
                        entry.push(captured.into_parsed()?);
                        if entry.len() >= HISTORY_IMPORT_BATCH_SIZE {
                            let sessions = std::mem::take(entry);
                            flush_agent(&mut store, &agent, sessions)?;
                        }
                    }
                }
                for (agent, sessions) in buffered {
                    flush_agent(&mut store, &agent, sessions)?;
                }
                store.finish_history_import(HistoryChoice::Import)?;
                Ok(store)
            })
            .await??;
        } else {
            collector
                .store
                .finish_history_import(HistoryChoice::Ignore)?;
        }
    }

    eprintln!("Worker {} paired with {}", grant.node_id, origin);
    crate::service::report(
        Phase::Starting,
        "Worker paired; connecting to Hub",
        None,
        None,
    );
    let mut next_status = Instant::now();
    let mut next_hello = Instant::now();
    let mut next_upload = Instant::now();
    let mut outbox_may_have_items = true;
    let mut link = if collector.store.pause_reason()?.is_some() {
        Link::Paused
    } else {
        Link::Connecting
    };
    let mut reported = None;
    let mut retry_seconds = 1u64;
    let mut auth_retry_seconds = 60u64;
    let mut hub_caps = HubCapabilities::default();
    let mut batch_limit = 1usize;
    let mut batch_sizer = BatchSizer::default();
    let mut uploaded_since_hello = false;
    let mut last_hello_at = Instant::now() - Duration::from_secs(60);
    let mut last_reported_collection_complete = false;
    let mut shutdown = Box::pin(crate::ShutdownSignals::install()?.wait());
    let wake = collector.scanning.notifier();
    loop {
        let now = Instant::now();
        let mut sleep_until = if reported != Some(link) {
            now
        } else {
            next_status
        };
        sleep_until = sleep_until.min(next_hello);
        if link == Link::Connected && outbox_may_have_items {
            sleep_until = sleep_until.min(next_upload);
        }
        if let Some(scan_wake) = collector.scanning.next_wake(link.suspended()) {
            sleep_until = sleep_until.min(scan_wake);
        }
        if sleep_until > now {
            tokio::select! {
                biased;
                _ = &mut shutdown => break,
                _ = tokio::time::sleep_until(sleep_until.into()) => {}
                _ = wake.notified() => {}
            }
        } else {
            tokio::select! {
                biased;
                _ = &mut shutdown => break,
                _ = tokio::task::yield_now() => {}
            }
        }
        if Instant::now() >= next_status || reported != Some(link) {
            let queue = collector.store.queue_status()?;
            let detail = format!(
                "{} pending batches, {} bytes{}",
                queue.batches,
                queue.bytes,
                collector
                    .store
                    .pause_reason()?
                    .map(|reason| format!("; {reason}"))
                    .unwrap_or_default()
            );
            crate::service::report(link.phase(), &detail, None, None);
            reported = Some(link);
            next_status = Instant::now() + Duration::from_secs(5);
        }
        if Instant::now() >= next_hello {
            if let Some(recovery) = collector.store.recovery()? {
                crate::service::report(
                    Phase::Recovering,
                    "Reconciling the Hub data epoch; pending queue preserved",
                    None,
                    None,
                );
                let response = client
                    .post(origin.join("api/worker/recover")?)
                    .bearer_auth(&grant.credential)
                    .header("x-codesesh-worker-version", env!("CARGO_PKG_VERSION"))
                    .header("x-codesesh-protocol-version", PROTOCOL_VERSION)
                    .json(&recovery)
                    .send()
                    .await;
                let refresh_epoch = match response {
                    Ok(response) if response.status().is_success() => {
                        grant.epoch = recovery.epoch;
                        collector.store.finish_recovery(origin.as_str(), &grant)?;
                        outbox_may_have_items = true;
                        log_info("worker.recovery.done", serde_json::json!({}));
                        next_hello = Instant::now();
                        false
                    }
                    Ok(response) => {
                        let status = response.status();
                        match response.text().await {
                            Ok(reason) => {
                                eprintln!("Worker recovery pending: {reason}");
                                log_warn(
                                    "worker.recovery.pending",
                                    serde_json::json!({"status":status.as_u16(),"error_code":error_code(&reason)}),
                                );
                                next_hello = Instant::now() + backoff(15);
                                status == StatusCode::CONFLICT
                                    && serde_json::from_str::<serde_json::Value>(&reason)
                                        .is_ok_and(|body| body["error"] == "HUB_EPOCH_CHANGED")
                            }
                            Err(_) => {
                                request_failed("recover", Some(status));
                                next_hello = Instant::now() + backoff(5);
                                false
                            }
                        }
                    }
                    Err(_) => {
                        request_failed("recover", None);
                        next_hello = Instant::now() + backoff(5);
                        false
                    }
                };
                link = Link::Recovering;
                if !refresh_epoch {
                    continue;
                }
            }
            let worker_hello = collector.hello()?;
            let reported_complete = worker_hello.collection_complete;
            let result = client
                .post(origin.join("api/worker/hello")?)
                .bearer_auth(&grant.credential)
                .json(&worker_hello)
                .send()
                .await;
            match result {
                Ok(response) if response.status().is_success() => {
                    let status = response.status();
                    let hello: HubHello = match response.json().await {
                        Ok(hello) => hello,
                        Err(_) => {
                            request_failed("hello", Some(status));
                            link = link.unreachable();
                            next_hello = Instant::now() + backoff(retry_seconds);
                            retry_seconds = (retry_seconds * 2).min(60);
                            continue;
                        }
                    };
                    auth_retry_seconds = 60;
                    ensure!(
                        hello.hub_id == grant.hub_id,
                        "HUB_IDENTITY_CHANGED: stop and pair explicitly with the new Hub"
                    );
                    if hello.error.is_none()
                        && (hello.epoch != grant.epoch
                            || hello.confirmed_sequence < collector.store.confirmed_sequence()?
                            || collector.store.recovery()?.is_some())
                    {
                        collector.scanning.reset();
                        collector.store.prepare_recovery(&hello.epoch)?;
                        outbox_may_have_items = true;
                        next_hello = Instant::now();
                        link = Link::Recovering;
                        continue;
                    }
                    if hello.error.is_none()
                        && let Some(task) = &hello.rescan
                        && collector.store.begin_rescan(task, &collector.agents)?
                    {
                        collector.scanning.reset();
                        outbox_may_have_items = true;
                    }
                    let new_caps = HubCapabilities::from_hello(&hello);
                    if new_caps.max_batch_uploads != hub_caps.max_batch_uploads {
                        batch_limit = new_caps.max_batch_uploads;
                    } else {
                        batch_limit = batch_limit.clamp(1, new_caps.max_batch_uploads);
                    }
                    hub_caps = new_caps;
                    if hello.error.is_none() && hello.epoch == grant.epoch {
                        let stream_id = collector.store.stream_id()?;
                        let _ = collector.store.reconcile_confirmed(
                            &stream_id,
                            hello.confirmed_sequence,
                            hello.confirmed_digest.as_deref(),
                        )?;
                    }
                    let answered = if hello.error.is_some() {
                        Link::Paused
                    } else {
                        Link::Connected
                    };
                    collector
                        .store
                        .set_pause(hello.error.map(|_| "VERSION_INCOMPATIBLE"))?;
                    if answered == Link::Connected && link != Link::Connected {
                        log_info("worker.connected", serde_json::json!({}));
                    }
                    link = answered;
                    if let Some(reason) = hello.error {
                        eprintln!(
                            "Worker paused: {reason:?}; Hub {}, minimum Worker {}",
                            hello.version, hello.minimum_worker_version
                        );
                        log_warn(
                            "worker.paused",
                            serde_json::json!({"operation":"hello","error_code":reason,"version":hello.version}),
                        );
                    }
                    next_hello = Instant::now()
                        + Duration::from_secs(if link == Link::Paused {
                            60
                        } else {
                            hello.heartbeat_seconds.clamp(5, 60) as u64
                        });
                    uploaded_since_hello = false;
                    last_hello_at = Instant::now();
                    last_reported_collection_complete = reported_complete;
                    retry_seconds = 1;
                }
                Ok(response)
                    if matches!(
                        response.status(),
                        StatusCode::UNAUTHORIZED | StatusCode::CONFLICT
                    ) =>
                {
                    let status = response.status();
                    let delay = if status == StatusCode::UNAUTHORIZED {
                        let d = retry_delay(&response, auth_retry_seconds);
                        auth_retry_seconds = (auth_retry_seconds * 2).min(300);
                        d
                    } else {
                        retry_delay(&response, 60)
                    };
                    let reason = match response.text().await {
                        Ok(reason) => reason,
                        Err(_) => {
                            request_failed("hello", Some(status));
                            link = link.unreachable();
                            next_hello = Instant::now() + backoff(retry_seconds);
                            retry_seconds = (retry_seconds * 2).min(60);
                            continue;
                        }
                    };
                    link = Link::Paused;
                    next_hello = Instant::now() + delay;
                    collector.store.set_pause(Some(&reason))?;
                    eprintln!("Worker paused: {reason}");
                    log_warn(
                        "worker.paused",
                        serde_json::json!({"operation":"hello","status":status.as_u16(),"error_code":error_code(&reason)}),
                    );
                }
                result => {
                    request_failed("hello", result.ok().map(|response| response.status()));
                    link = link.unreachable();
                    next_hello = Instant::now() + backoff(retry_seconds);
                    retry_seconds = (retry_seconds * 2).min(60);
                }
            }
        }
        if collector
            .scanning
            .tick(&mut collector.store, link.suspended())
            .await?
        {
            outbox_may_have_items = true;
        }
        if link == Link::Connected
            && !outbox_may_have_items
            && !last_reported_collection_complete
            && collector.store.collection_complete(&collector.agents)?
        {
            next_hello = Instant::now();
        }
        if link == Link::Connected && outbox_may_have_items && Instant::now() >= next_upload {
            let max_ops = if hub_caps.max_batch_uploads > 1 {
                batch_limit.clamp(1, hub_caps.max_batch_uploads)
            } else {
                1
            };
            let max_raw_bytes = batch_sizer.raw_budget(hub_caps);
            let pending = collector.store.next_upload_batch(max_ops, max_raw_bytes)?;
            if pending.is_empty() {
                outbox_may_have_items = false;
                let now_complete = collector.store.collection_complete(&collector.agents)?;
                if (uploaded_since_hello
                    && (now_complete || last_hello_at.elapsed() >= DRAIN_HELLO_MIN_GAP))
                    || (now_complete && !last_reported_collection_complete)
                {
                    next_hello = Instant::now();
                }
                continue;
            }
            let stream_id = collector.store.stream_id()?;
            let (body, used_zstd, sent_count) =
                batch_sizer.encode(&grant.epoch, &stream_id, &pending, hub_caps)?;
            let mut request_builder = client
                .post(origin.join("api/worker/upload")?)
                .bearer_auth(&grant.credential)
                .header("content-type", "application/json")
                .header("x-codesesh-worker-version", env!("CARGO_PKG_VERSION"))
                .header("x-codesesh-protocol-version", PROTOCOL_VERSION);
            if used_zstd {
                request_builder = request_builder.header("content-encoding", "zstd");
            }
            let result = request_builder.body(body).send().await;
            match result {
                Ok(response) if response.status().is_success() => {
                    let status = response.status();
                    let receipt: Receipt = match response.json().await {
                        Ok(receipt) => receipt,
                        Err(_) => {
                            request_failed("upload", Some(status));
                            if hub_caps.max_batch_uploads > 1 {
                                batch_limit = (batch_limit / 2).max(1);
                            }
                            link = link.unreachable();
                            next_hello = Instant::now() + backoff(retry_seconds);
                            retry_seconds = (retry_seconds * 2).min(60);
                            continue;
                        }
                    };
                    ensure!(
                        receipt.epoch == grant.epoch,
                        "Receipt belongs to a different Hub epoch; queue preserved"
                    );
                    if sent_count > 1 {
                        collector.store.acknowledge_batch(
                            &receipt.stream_id,
                            receipt.sequence,
                            &receipt.digest,
                        )?;
                    } else {
                        collector.store.acknowledge(
                            &receipt.stream_id,
                            receipt.sequence,
                            &receipt.digest,
                        )?;
                    }
                    retry_seconds = 1;
                    uploaded_since_hello = true;
                    if hub_caps.max_batch_uploads > 1 {
                        batch_limit = (batch_limit * 2).min(hub_caps.max_batch_uploads);
                    }
                    next_upload = Instant::now();
                }
                Ok(response)
                    if response.status() == StatusCode::UNSUPPORTED_MEDIA_TYPE && used_zstd =>
                {
                    hub_caps.supports_zstd = false;
                    next_upload = Instant::now();
                }
                Ok(response)
                    if response.status() == StatusCode::CONFLICT
                        || response.status() == StatusCode::UNAUTHORIZED =>
                {
                    let status = response.status();
                    let delay = if status == StatusCode::UNAUTHORIZED {
                        let d = retry_delay(&response, auth_retry_seconds);
                        auth_retry_seconds = (auth_retry_seconds * 2).min(300);
                        d
                    } else {
                        retry_delay(&response, 60)
                    };
                    let error = match response.text().await {
                        Ok(error) => error,
                        Err(_) => {
                            request_failed("upload", Some(status));
                            if hub_caps.max_batch_uploads > 1 {
                                batch_limit = (batch_limit / 2).max(1);
                            }
                            link = link.unreachable();
                            next_hello = Instant::now() + backoff(retry_seconds);
                            retry_seconds = (retry_seconds * 2).min(60);
                            continue;
                        }
                    };
                    let code = error_code(&error);
                    if status == StatusCode::CONFLICT
                        && matches!(
                            code.as_str(),
                            "HUB_EPOCH_CHANGED" | "UPLOAD_SEQUENCE_GAP" | "UPLOAD_STREAM_MISMATCH"
                        )
                    {
                        link = link.unreachable();
                        next_hello = Instant::now() + backoff(1);
                        retry_seconds = 1;
                        log_warn(
                            "worker.upload.reconcile",
                            serde_json::json!({"status":status.as_u16(),"error_code":code}),
                        );
                        continue;
                    }
                    link = Link::Paused;
                    next_hello = Instant::now() + delay;
                    collector.store.set_pause(Some(&error))?;
                    eprintln!("Worker upload paused: {error}");
                    log_warn(
                        "worker.paused",
                        serde_json::json!({"operation":"upload","status":status.as_u16(),"error_code":code}),
                    );
                }
                Ok(response) => {
                    request_failed("upload", Some(response.status()));
                    if hub_caps.max_batch_uploads > 1 {
                        batch_limit = (batch_limit / 2).max(1);
                    }
                    next_upload = Instant::now() + retry_delay(&response, retry_seconds);
                    retry_seconds = (retry_seconds * 2).min(60);
                }
                Err(_) => {
                    request_failed("upload", None);
                    if hub_caps.max_batch_uploads > 1 {
                        batch_limit = (batch_limit / 2).max(1);
                    }
                    link = link.unreachable();
                    next_hello = Instant::now() + backoff(retry_seconds);
                    retry_seconds = (retry_seconds * 2).min(60);
                }
            }
        }
    }
    match client
        .post(origin.join("api/worker/goodbye")?)
        .bearer_auth(&grant.credential)
        .json(&serde_json::json!({}))
        .timeout(Duration::from_secs(3))
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => {}
        _ => {
            eprintln!(
                "Worker stopped; Hub lease could not be released and will expire automatically."
            );
            log_warn("worker.lease.unreleased", serde_json::json!({}));
        }
    }
    Ok(())
}

/// The Worker's standing with its Hub. Uploads run only while `Connected`;
/// collection is held while `Paused` or `Recovering`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Link {
    /// No hello has been answered yet in this process.
    Connecting,
    Connected,
    /// The Hub could not be reached; hello retries with backoff.
    Offline,
    /// The Hub refused this Worker; the reason is persisted as `pause_reason`.
    Paused,
    /// Reconciling a changed Hub data epoch before uploads resume.
    Recovering,
}

impl Link {
    fn phase(self) -> Phase {
        match self {
            Self::Connecting => Phase::Connecting,
            Self::Connected => Phase::Connected,
            Self::Offline => Phase::Offline,
            Self::Paused => Phase::Paused,
            Self::Recovering => Phase::Recovering,
        }
    }

    fn suspended(self) -> bool {
        matches!(self, Self::Paused | Self::Recovering)
    }

    /// A request got no usable answer. A refusal or pending recovery outlives the outage.
    fn unreachable(self) -> Self {
        match self {
            Self::Connecting | Self::Connected | Self::Offline => Self::Offline,
            Self::Paused | Self::Recovering => self,
        }
    }
}

fn retry_delay(response: &reqwest::Response, fallback_seconds: u64) -> Duration {
    let seconds = response
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(fallback_seconds)
        .clamp(1, 300);
    backoff(seconds)
}

fn log_info(event: &str, data: serde_json::Value) {
    if let Some(logger) = crate::logging::current() {
        logger.info(event, &data);
    }
}

fn log_warn(event: &str, data: serde_json::Value) {
    if let Some(logger) = crate::logging::current() {
        logger.warn(event, &data);
    }
}

fn request_failed(operation: &str, status: Option<StatusCode>) {
    log_warn(
        "worker.request.failed",
        serde_json::json!({"operation":operation,"status":status.map(|status| status.as_u16())}),
    );
}

/// Hub errors read `{"error":"CODE: detail"}`; only the leading code is safe to log verbatim.
fn error_code(body: &str) -> String {
    let error = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|body| body["error"].as_str().map(str::to_owned))
        .unwrap_or_else(|| body.to_owned());
    error
        .split(':')
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn backoff(seconds: u64) -> Duration {
    let random = uuid::Uuid::new_v4();
    let jitter = u16::from_le_bytes([random.as_bytes()[0], random.as_bytes()[1]]) as u64 % 1000;
    Duration::from_millis(seconds * 1000 + jitter)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_item(sequence: i64, payload_len: usize) -> PendingRawUpload {
        let json = format!(
            "{{\"type\":\"snapshot-chunk\",\"transfer_id\":\"00000000-0000-4000-8000-000000000001\",\"index\":{},\"data\":\"{}\"}}",
            sequence,
            "A".repeat(payload_len)
        );
        PendingRawUpload {
            sequence,
            payload_version: PAYLOAD_VERSION,
            digest: "0".repeat(64),
            operation_json: serde_json::value::RawValue::from_string(json).unwrap(),
        }
    }

    #[test]
    fn encode_upload_request_respects_legacy_and_batched_zstd_capabilities() {
        let items = vec![raw_item(1, 2048), raw_item(2, 2048)];

        // Legacy Hub: sends single uncompressed Upload JSON.
        let (legacy_body, legacy_zstd, legacy_count) =
            encode_upload_request("ep", "stream", &items[..1], HubCapabilities::default()).unwrap();
        assert!(!legacy_zstd);
        assert_eq!(legacy_count, 1);
        let parsed: serde_json::Value = serde_json::from_slice(&legacy_body).unwrap();
        assert_eq!(parsed["sequence"], 1);
        assert!(parsed.get("uploads").is_none());

        // Modern Hub: sends batched zstd-compressed UploadBatch JSON.
        let modern = HubCapabilities {
            max_batch_uploads: 64,
            max_batch_bytes: DEFAULT_MAX_WIRE_BYTES,
            supports_zstd: true,
        };
        let (batch_body, batch_zstd, batch_count) =
            encode_upload_request("ep", "stream", &items, modern).unwrap();
        assert!(batch_zstd);
        assert_eq!(batch_count, 2);
        assert!(batch_body.len() < 512);
        let decompressed = zstd::stream::decode_all(batch_body.as_slice()).unwrap();
        let parsed: serde_json::Value = serde_json::from_slice(&decompressed).unwrap();
        assert_eq!(parsed["uploads"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn batch_sizer_picks_three_chunks_instead_of_halving_to_two_and_adapts_budget() {
        use base64::{Engine, engine::general_purpose::STANDARD};

        // Build 4 high-entropy Base64 chunks (~340 KiB each), matching real Zstd-compressed chunks.
        let mut sizer = BatchSizer::default();
        let mut items = Vec::new();
        for seq in 1..=4i64 {
            let mut state = (seq as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut raw = vec![0u8; 255 * 1024];
            for byte in &mut raw {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                *byte = (state & 0xff) as u8;
            }
            let b64 = STANDARD.encode(&raw);
            let json = format!(
                "{{\"type\":\"snapshot-chunk\",\"transfer_id\":\"00000000-0000-4000-8000-000000000001\",\"index\":{},\"data\":\"{}\"}}",
                seq - 1,
                b64
            );
            items.push(PendingRawUpload {
                sequence: seq,
                payload_version: PAYLOAD_VERSION,
                digest: "0".repeat(64),
                operation_json: serde_json::value::RawValue::from_string(json).unwrap(),
            });
        }

        let caps = HubCapabilities {
            max_batch_uploads: 64,
            max_batch_bytes: DEFAULT_MAX_WIRE_BYTES,
            supports_zstd: true,
        };
        let (body, used_zstd, sent_count) = sizer.encode("ep", "stream", &items, caps).unwrap();
        assert!(used_zstd);
        assert!(body.len() <= caps.max_batch_bytes);
        // Must pick 3 chunks (~800 KiB compressed), not halve 4 -> 2!
        assert_eq!(sent_count, 3);
        // Subsequent raw budget should now fit ~3 chunks on the first try without overfetching 4 MiB.
        let next_budget = sizer.raw_budget(caps);
        assert!((900 * 1024..1_300 * 1024).contains(&next_budget));
    }
}
