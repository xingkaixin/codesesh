mod status;
mod watcher;
mod writer;

use crate::{
    agents::ParsedSession,
    model::{SessionHead, SessionReference},
    wire::AgentScanPhase,
};
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{Semaphore, broadcast, mpsc, oneshot, watch};

pub(crate) use status::ScanStatus;
pub use watcher::{WatchHandle, WatchRoot, WatchRoots, watch_paths};
pub use writer::release_unused_memory;

pub(crate) type Scanner = dyn Fn(ScanRequest) -> Result<ScanBatch> + Send + Sync;

pub struct AgentSource {
    pub name: String,
    pub roots: WatchRoots,
    pub scan: Arc<Scanner>,
    /// Drops parser state for files that stopped being written; runs once the source goes quiet.
    pub release_idle: Option<Arc<dyn Fn() + Send + Sync>>,
}

#[cfg(not(test))]
const CHANGE_DEBOUNCE: Duration = Duration::from_millis(1000);
#[cfg(test)]
const CHANGE_DEBOUNCE: Duration = Duration::from_millis(150);

#[cfg(not(test))]
const IDLE_RELEASE_DELAY: Duration = crate::agents::jsonl::ACTIVE_WINDOW;
#[cfg(test)]
const IDLE_RELEASE_DELAY: Duration = Duration::from_millis(50);

#[cfg(not(test))]
const RETRY_INITIAL_DELAY: Duration = Duration::from_secs(5);
#[cfg(not(test))]
const RETRY_MAX_DELAY: Duration = Duration::from_secs(60);
#[cfg(test)]
const RETRY_INITIAL_DELAY: Duration = Duration::from_millis(50);
#[cfg(test)]
const RETRY_MAX_DELAY: Duration = Duration::from_millis(400);

fn next_retry_delay(current: Option<Duration>, initial: Duration, max: Duration) -> Duration {
    match current {
        None => initial.min(max),
        Some(delay) => delay.saturating_mul(2).min(max),
    }
}

#[derive(Clone)]
pub struct Cancellation {
    stopped: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    expected: u64,
}

impl Cancellation {
    pub(crate) fn is_cancelled(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
            || self.generation.load(Ordering::Acquire) != self.expected
    }

    pub(crate) fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            bail!("scan generation cancelled");
        }
        Ok(())
    }
}

pub struct ScanRequest {
    pub retry: bool,
    pub changed_paths: Option<Vec<PathBuf>>,
    pub checkpoint: Option<Value>,
    pub cancellation: Cancellation,
    pub watch: WatchHandle,
}

pub struct ScanBatch {
    pub source_presence: Option<crate::discovery::SourcePresence>,
    pub sessions: Vec<ParsedSession>,
    pub removed: Vec<SessionReference>,
    pub checkpoint: Option<Value>,
    pub complete: bool,
    pub completion: Option<crate::wire::ScanCompletion>,
    pub on_reject: Option<Box<dyn FnOnce() + Send>>,
    pub pricing: Option<crate::pricing::PricingSnapshot>,
}

impl Drop for ScanBatch {
    fn drop(&mut self) {
        if let Some(reject) = self.on_reject.take() {
            reject();
        }
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    Sessions {
        revision: u64,
        changed: Arc<Vec<Arc<SessionHead>>>,
        removed: Arc<Vec<SessionReference>>,
    },
    Status(Arc<ScanStatus>),
}

#[derive(Clone)]
pub struct SnapshotView {
    pub revision: u64,
    pub analytics_revision: i64,
    pub heads: Arc<Vec<Arc<SessionHead>>>,
    tree_index: Arc<OnceLock<crate::session_list::SessionTreeIndex>>,
}

impl SnapshotView {
    pub fn new(revision: u64, analytics_revision: i64, heads: Arc<Vec<Arc<SessionHead>>>) -> Self {
        Self {
            revision,
            analytics_revision,
            heads,
            tree_index: Arc::new(OnceLock::new()),
        }
    }

    pub fn tree_index(&self) -> &crate::session_list::SessionTreeIndex {
        self.tree_index
            .get_or_init(|| crate::session_list::SessionTreeIndex::build(&self.heads))
    }

    pub fn root_times(&self) -> &[f64] {
        &self.tree_index().root_times
    }
}

type PublishedSnapshot = SnapshotView;

#[derive(Debug)]
pub struct ReadBusy;

impl std::fmt::Display for ReadBusy {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("database readers are busy")
    }
}
impl std::error::Error for ReadBusy {}

#[derive(Debug)]
pub struct WorkerAuthUnavailable(pub anyhow::Error);

impl std::fmt::Display for WorkerAuthUnavailable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

impl std::error::Error for WorkerAuthUnavailable {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.0.as_ref())
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StartupTimings {
    pub cache_open: Duration,
    pub snapshot: Duration,
    pub watch_registration: Duration,
    pub watch_snapshot: Duration,
}

#[derive(Clone)]
pub struct Runtime {
    inner: Arc<Inner>,
    startup_timings: StartupTimings,
}

struct Inner {
    cache_path: PathBuf,
    snapshots: watch::Receiver<PublishedSnapshot>,
    statuses: watch::Receiver<Arc<ScanStatus>>,
    events: broadcast::Sender<Event>,
    writer: mpsc::Sender<writer::Command>,
    controls: Vec<Control>,
    readers: Arc<Semaphore>,
    idle_readers: Mutex<Vec<Connection>>,
    read_queue: Arc<Semaphore>,
    stopped: Arc<AtomicBool>,
    shutdown: watch::Sender<bool>,
    watch_handle: WatchHandle,
}

struct Control {
    #[cfg(test)]
    name: String,
    roots: WatchRoots,
    generation: Arc<AtomicU64>,
    pending: watch::Sender<Pending>,
}

#[derive(Clone, Default)]
struct Pending {
    generation: u64,
    paths: Option<BTreeSet<PathBuf>>,
}

impl Runtime {
    pub async fn start(
        cache_path: PathBuf,
        sources: Vec<AgentSource>,
        concurrency: usize,
    ) -> Result<Self> {
        Self::start_with_retention(cache_path, sources, concurrency, false).await
    }

    pub async fn start_hub(
        cache_path: PathBuf,
        sources: Vec<AgentSource>,
        concurrency: usize,
    ) -> Result<Self> {
        Self::start_with_retention(cache_path, sources, concurrency, true).await
    }

    async fn start_with_retention(
        cache_path: PathBuf,
        sources: Vec<AgentSource>,
        concurrency: usize,
        retain_history: bool,
    ) -> Result<Self> {
        if concurrency == 0 {
            bail!("runtime concurrency must be positive");
        }
        let stopped = Arc::new(AtomicBool::new(false));
        let (shutdown, _) = watch::channel(false);
        let (events, _) = broadcast::channel(128);
        let (snapshots_tx, snapshots) =
            watch::channel(PublishedSnapshot::new(0, 0, Arc::new(Vec::new())));
        let (statuses_tx, statuses) = watch::channel(Arc::new(ScanStatus::new(
            sources.iter().map(|source| source.name.clone()),
        )));
        let (writer, receiver) = mpsc::channel(16);
        let (ready_tx, ready_rx) = oneshot::channel();
        let path = cache_path.clone();
        let writer_events = events.clone();
        std::thread::Builder::new()
            .name("codesesh-sqlite-writer".into())
            .spawn(move || {
                writer::run(
                    path,
                    receiver,
                    snapshots_tx,
                    statuses_tx,
                    writer_events,
                    ready_tx,
                    retain_history,
                );
            })?;
        let (cache_open, snapshot) = ready_rx
            .await
            .context("SQLite writer exited during startup")??;
        let controls: Vec<_> = sources
            .iter()
            .map(|source| {
                let (pending, _) = watch::channel(Pending::default());
                Control {
                    #[cfg(test)]
                    name: source.name.clone(),
                    roots: source.roots.clone(),
                    generation: Arc::new(AtomicU64::new(0)),
                    pending,
                }
            })
            .collect();
        let mut runtime = Self {
            startup_timings: StartupTimings {
                cache_open,
                snapshot,
                ..Default::default()
            },
            inner: Arc::new(Inner {
                cache_path,
                snapshots,
                statuses,
                events,
                writer,
                controls,
                readers: Arc::new(Semaphore::new(concurrency)),
                idle_readers: Mutex::new(Vec::with_capacity(concurrency)),
                read_queue: Arc::new(Semaphore::new(64)),
                stopped,
                shutdown,
                watch_handle: WatchHandle::default(),
            }),
        };
        let scanners = Arc::new(Semaphore::new(concurrency.min(3)));
        for (index, source) in sources.into_iter().enumerate() {
            let runtime = runtime.clone();
            let scans = scanners.clone();
            tokio::spawn(async move {
                runtime.agent_loop(index, source, scans).await;
            });
        }
        match runtime.watch_sources() {
            Ok((registration, snapshot)) => {
                runtime.startup_timings.watch_registration = registration;
                runtime.startup_timings.watch_snapshot = snapshot;
            }
            Err(error) => {
                let _ = runtime.shutdown().await;
                return Err(error);
            }
        }
        Ok(runtime)
    }

    pub fn startup_timings(&self) -> StartupTimings {
        self.startup_timings
    }

    pub fn shutdown_receiver(&self) -> watch::Receiver<bool> {
        self.inner.shutdown.subscribe()
    }

    pub fn snapshot(&self) -> Arc<Vec<Arc<SessionHead>>> {
        self.inner.snapshots.borrow().heads.clone()
    }
    pub fn snapshot_with_revision(&self) -> (u64, Arc<Vec<Arc<SessionHead>>>) {
        let current = self.inner.snapshots.borrow();
        (current.revision, current.heads.clone())
    }
    pub fn snapshot_view(&self) -> SnapshotView {
        self.inner.snapshots.borrow().clone()
    }
    pub fn status(&self) -> Arc<ScanStatus> {
        self.inner.statuses.borrow().clone()
    }
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.inner.events.subscribe()
    }
    pub fn statuses(&self) -> watch::Receiver<Arc<ScanStatus>> {
        self.inner.statuses.clone()
    }
    pub fn scans_local_agents(&self) -> bool {
        !self.inner.controls.is_empty()
    }

    pub fn refresh_all(&self) {
        for control in &self.inner.controls {
            Self::invalidate(control, None, true);
        }
    }

    #[cfg(test)]
    pub(crate) fn refresh(&self, agent: &str) -> Result<()> {
        let Some(control) = self
            .inner
            .controls
            .iter()
            .find(|control| control.name == agent)
        else {
            bail!("unknown agent {agent}");
        };
        Self::invalidate(control, None, true);
        Ok(())
    }

    pub async fn read_snapshot<T: Send + 'static>(
        &self,
        query: impl FnOnce(&Connection, &[Arc<SessionHead>]) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let heads = self.snapshot();
        self.read(move |connection| query(connection, &heads)).await
    }

    pub async fn reprice_all(&self, pricing: crate::pricing::PricingSnapshot) -> Result<()> {
        loop {
            let (response, result) = oneshot::channel();
            self.inner
                .writer
                .send(writer::Command::Reprice {
                    pricing: pricing.clone(),
                    response,
                })
                .await
                .map_err(|_| anyhow::anyhow!("SQLite writer stopped"))?;
            if result.await?? {
                return Ok(());
            }
        }
    }

    pub async fn hub_control<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&mut crate::storage::Cache) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (response, result) = oneshot::channel();
        self.inner
            .writer
            .try_send(writer::Command::HubControl(Box::new(move |cache| {
                let _ = response.send(operation(cache));
            })))
            .map_err(|_| ReadBusy)?;
        result.await.map_err(|_| ReadBusy)?
    }

    pub async fn receive_upload(
        &self,
        credential: String,
        upload: crate::sync::Upload,
        pricing: crate::pricing::PricingSnapshot,
    ) -> Result<crate::sync::Receipt> {
        self.receive_upload_inner(credential, None, upload, pricing)
            .await
    }

    pub async fn receive_worker_upload(
        &self,
        credential: String,
        instance: String,
        upload: crate::sync::Upload,
        pricing: crate::pricing::PricingSnapshot,
    ) -> Result<crate::sync::Receipt> {
        self.receive_upload_inner(credential, Some(instance), upload, pricing)
            .await
    }

    async fn receive_upload_inner(
        &self,
        credential: String,
        instance: Option<String>,
        upload: crate::sync::Upload,
        pricing: crate::pricing::PricingSnapshot,
    ) -> Result<crate::sync::Receipt> {
        let (response, result) = oneshot::channel();
        self.inner
            .writer
            .try_send(writer::Command::Upload {
                credential,
                instance,
                upload,
                pricing,
                response,
            })
            .map_err(|_| ReadBusy)?;
        result.await.map_err(|_| ReadBusy)?
    }

    pub async fn read<T: Send + 'static>(
        &self,
        query: impl FnOnce(&Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let queued = self
            .inner
            .read_queue
            .clone()
            .try_acquire_owned()
            .map_err(|_| ReadBusy)?;
        let permit = self.inner.readers.clone().acquire_owned().await?;
        drop(queued);
        let inner = self.inner.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let connection = inner
                .idle_readers
                .lock()
                .map_err(|_| anyhow::anyhow!("SQLite reader pool poisoned"))?
                .pop();
            let connection = match connection {
                Some(connection) => connection,
                None => {
                    let connection = Connection::open_with_flags(
                        &inner.cache_path,
                        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
                    )?;
                    connection.busy_timeout(Duration::from_secs(5))?;
                    connection.execute_batch(
                        "PRAGMA query_only=ON; PRAGMA cache_size=-32768; PRAGMA temp_store=MEMORY;",
                    )?;
                    connection
                }
            };
            connection.execute_batch("BEGIN DEFERRED")?;
            let result = query(&connection);
            let rollback = if connection.is_autocommit() {
                Ok(())
            } else {
                connection.execute_batch("ROLLBACK")
            };
            if rollback.is_ok() {
                inner
                    .idle_readers
                    .lock()
                    .map_err(|_| anyhow::anyhow!("SQLite reader pool poisoned"))?
                    .push(connection);
            }
            let value = result?;
            rollback.context("failed to release SQLite read snapshot")?;
            Ok(value)
        })
        .await?
    }

    pub async fn shutdown(&self) -> Result<()> {
        if self.inner.stopped.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        self.inner.shutdown.send_replace(true);
        for control in &self.inner.controls {
            control.generation.fetch_add(1, Ordering::AcqRel);
        }
        let (tx, rx) = oneshot::channel();
        self.inner
            .writer
            .send(writer::Command::Stop(tx))
            .await
            .map_err(|_| anyhow::anyhow!("SQLite writer stopped"))?;
        rx.await
            .context("SQLite writer failed to acknowledge shutdown")?
    }

    fn invalidate(control: &Control, paths: Option<Vec<PathBuf>>, cancel: bool) {
        if cancel {
            control.generation.fetch_add(1, Ordering::AcqRel);
        }
        control.pending.send_modify(|pending| {
            pending.generation = pending.generation.wrapping_add(1);
            match (&mut pending.paths, paths) {
                (Some(existing), Some(paths)) => {
                    existing.extend(paths);
                    if existing.len() > 1024 {
                        pending.paths = None;
                    }
                }
                (_, None) => pending.paths = None,
                (None, Some(_)) => (),
            }
        });
    }

    async fn agent_loop(&self, index: usize, source: AgentSource, scans: Arc<Semaphore>) {
        let control = &self.inner.controls[index];
        let mut pending = control.pending.subscribe();
        let mut shutdown = self.inner.shutdown.subscribe();
        let mut first = true;
        let mut retry_delay: Option<Duration> = None;
        loop {
            if self.inner.stopped.load(Ordering::Acquire) {
                return;
            }
            if !first {
                match wait_for_change(&source, &mut pending, &mut shutdown, retry_delay).await {
                    WaitOutcome::Shutdown => return,
                    WaitOutcome::Changed => {
                        tokio::select! {
                            _ = tokio::time::sleep(CHANGE_DEBOUNCE) => (),
                            _ = shutdown.changed() => return,
                        }
                    }
                    WaitOutcome::Retry => {}
                }
            }
            first = false;
            if self.inner.stopped.load(Ordering::Acquire) {
                return;
            }
            let request = take_pending(control, &mut pending);
            let cancellation = Cancellation {
                stopped: self.inner.stopped.clone(),
                generation: control.generation.clone(),
                expected: control.generation.load(Ordering::Acquire),
            };
            let mut checkpoint = match self.checkpoint(&source.name).await {
                Ok(value) => value,
                Err(error) => {
                    self.report(
                        &source.name,
                        AgentScanPhase::Failed,
                        Some(error.to_string()),
                    )
                    .await;
                    retry_delay = Some(next_retry_delay(
                        retry_delay,
                        RETRY_INITIAL_DELAY,
                        RETRY_MAX_DELAY,
                    ));
                    continue;
                }
            };
            let mut retry = retry_delay.is_some();
            let mut changed_paths = if retry {
                None
            } else {
                request.paths.map(|paths| paths.into_iter().collect())
            };
            let mut prefetched = None;
            loop {
                if cancellation.is_cancelled() {
                    break;
                }
                self.report(&source.name, AgentScanPhase::Scanning, None)
                    .await;
                let task = match prefetched.take() {
                    Some(task) => task,
                    None => {
                        let permit = tokio::select! { permit = scans.clone().acquire_owned() => match permit { Ok(permit) => permit, Err(_) => return }, _ = shutdown.changed() => return };
                        spawn_scan(
                            source.scan.clone(),
                            ScanRequest {
                                retry: std::mem::take(&mut retry),
                                changed_paths: changed_paths.take(),
                                checkpoint: checkpoint.clone(),
                                cancellation: cancellation.clone(),
                                watch: self.inner.watch_handle.clone(),
                            },
                            permit,
                        )
                    }
                };
                let result = task.await;
                let (result, permit) = match result {
                    Ok((result, permit, elapsed)) => {
                        if std::env::var_os("CODESESH_PROFILE_SCAN").is_some() {
                            eprintln!(
                                "scan-profile parse agent={} ms={:.3}",
                                source.name,
                                elapsed.as_secs_f64() * 1000.0
                            );
                        }
                        (Ok(result), Some(permit))
                    }
                    Err(error) => (Err(error), None),
                };
                let batch = match result {
                    Ok(Ok(batch)) => batch,
                    error => {
                        if !cancellation.is_cancelled() {
                            self.report(
                                &source.name,
                                AgentScanPhase::Failed,
                                Some(match error {
                                    Ok(Err(error)) => error.to_string(),
                                    Err(error) => error.to_string(),
                                    _ => unreachable!(),
                                }),
                            )
                            .await;
                            retry_delay = Some(next_retry_delay(
                                retry_delay,
                                RETRY_INITIAL_DELAY,
                                RETRY_MAX_DELAY,
                            ));
                        }
                        break;
                    }
                };
                if cancellation.is_cancelled() {
                    break;
                }
                if !batch.complete && (batch.checkpoint.is_none() || batch.checkpoint == checkpoint)
                {
                    self.report(
                        &source.name,
                        AgentScanPhase::Failed,
                        Some("incomplete scan did not advance its durable checkpoint".into()),
                    )
                    .await;
                    retry_delay = Some(next_retry_delay(
                        retry_delay,
                        RETRY_INITIAL_DELAY,
                        RETRY_MAX_DELAY,
                    ));
                    break;
                }
                checkpoint = batch.checkpoint.clone();
                let complete = batch.complete;
                self.report(&source.name, AgentScanPhase::Publishing, None)
                    .await;
                let (tx, rx) = oneshot::channel();
                if self
                    .inner
                    .writer
                    .send(writer::Command::Publish {
                        agent: source.name.clone(),
                        batch,
                        cancellation: cancellation.clone(),
                        response: tx,
                    })
                    .await
                    .is_err()
                {
                    return;
                }
                if !complete
                    && changed_paths.is_none()
                    && !pending.has_changed().unwrap_or(false)
                    && let Ok(next_permit) = scans.clone().try_acquire_owned()
                {
                    prefetched = Some(spawn_scan(
                        source.scan.clone(),
                        ScanRequest {
                            retry: false,
                            changed_paths: None,
                            checkpoint: checkpoint.clone(),
                            cancellation: cancellation.clone(),
                            watch: self.inner.watch_handle.clone(),
                        },
                        next_permit,
                    ));
                }
                let publication = rx.await;
                drop(permit);
                match publication {
                    Ok(Ok(())) if complete => {
                        retry_delay = None;
                        self.report(&source.name, AgentScanPhase::Complete, None)
                            .await;
                        break;
                    }
                    Ok(Ok(())) => {
                        retry_delay = None;
                        if prefetched.is_none() && pending.has_changed().unwrap_or(false) {
                            let pending_request = take_pending(control, &mut pending);
                            changed_paths = pending_request
                                .paths
                                .map(|paths| paths.into_iter().collect());
                        }
                    }
                    error => {
                        if !cancellation.is_cancelled() {
                            self.report(
                                &source.name,
                                AgentScanPhase::Failed,
                                Some(format!("publication failed: {error:?}")),
                            )
                            .await;
                            retry_delay = Some(next_retry_delay(
                                retry_delay,
                                RETRY_INITIAL_DELAY,
                                RETRY_MAX_DELAY,
                            ));
                        }
                        break;
                    }
                }
            }
            if let Some(task) = prefetched {
                // Await and reject speculative work before restarting the same scanner.
                let _ = task.await;
            }
        }
    }

    async fn checkpoint(&self, agent: &str) -> Result<Option<Value>> {
        let agent = agent.to_owned();
        self.read(move |connection| {
            use rusqlite::OptionalExtension;
            let value: Option<String> = connection
                .query_row(
                    "SELECT value FROM cache_meta WHERE key=?",
                    [format!("rust_sync_checkpoint:{agent}")],
                    |row| row.get(0),
                )
                .optional()?;
            value
                .map(|value| serde_json::from_str(&value).map_err(Into::into))
                .transpose()
        })
        .await
    }

    async fn report(&self, agent: &str, phase: AgentScanPhase, error: Option<String>) {
        let _ = self
            .inner
            .writer
            .send(writer::Command::Status {
                agent: agent.to_owned(),
                phase,
                error,
            })
            .await;
    }
}

enum WaitOutcome {
    Changed,
    Retry,
    Shutdown,
}

async fn wait_for_change(
    source: &AgentSource,
    pending: &mut watch::Receiver<Pending>,
    shutdown: &mut watch::Receiver<bool>,
    retry_after: Option<Duration>,
) -> WaitOutcome {
    if *shutdown.borrow() {
        return WaitOutcome::Shutdown;
    }
    // A file that stops being written raises no change, so nothing else would re-check it.
    let idle = tokio::time::sleep(IDLE_RELEASE_DELAY);
    tokio::pin!(idle);
    let retry = async {
        match retry_after {
            Some(delay) => tokio::time::sleep(delay).await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(retry);
    let mut release = source.release_idle.clone();
    loop {
        tokio::select! {
            result = pending.changed() => {
                return if result.is_ok() {
                    WaitOutcome::Changed
                } else {
                    WaitOutcome::Shutdown
                };
            }
            _ = &mut retry, if retry_after.is_some() => return WaitOutcome::Retry,
            _ = &mut idle, if release.is_some() => {
                if let Some(release) = release.take() {
                    let _ = tokio::task::spawn_blocking(move || release()).await;
                }
            }
            _ = shutdown.changed() => return WaitOutcome::Shutdown,
        }
    }
}

fn take_pending(control: &Control, receiver: &mut watch::Receiver<Pending>) -> Pending {
    let pending = receiver.borrow_and_update().clone();
    control.pending.send_if_modified(|value| {
        if value.generation == pending.generation {
            value.paths = Some(BTreeSet::new());
        }
        false
    });
    pending
}

#[cfg(test)]
mod tests;

fn spawn_scan(
    scan: Arc<Scanner>,
    request: ScanRequest,
    permit: tokio::sync::OwnedSemaphorePermit,
) -> tokio::task::JoinHandle<(
    Result<ScanBatch>,
    tokio::sync::OwnedSemaphorePermit,
    Duration,
)> {
    tokio::task::spawn_blocking(move || {
        let started = Instant::now();
        let result = request.cancellation.check().and_then(|()| scan(request));
        (result, permit, started.elapsed())
    })
}
