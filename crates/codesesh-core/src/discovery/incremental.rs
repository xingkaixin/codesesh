use super::{
    AgentSource,
    backfill::{BATCH_SIZE, Backfill, Item, ItemScope, database_stamp, inventory},
    has_sources, scan_source_raw,
};
use crate::{
    agents::{self, ParsedSession, ScanDelta, SessionRecord, opencode::DatabaseSnapshot},
    pricing::{PriceDependencies, Pricing, PricingController, capture_dependencies},
    runtime,
    storage::{
        Cache,
        source_fingerprints::{self, SourceFingerprints, SourceStateDelta},
    },
};
use anyhow::Result;
use rusqlite::OptionalExtension;
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

impl AgentSource {
    pub fn is_database_source(&self) -> bool {
        agents::database_paths(&self.agent, &self.scan_path).is_some()
    }

    pub fn watch_roots(&self) -> Vec<runtime::WatchRoot> {
        let root = &self.scan_path;
        let mut roots: Vec<runtime::WatchRoot> = match self.agent.as_str() {
            "antigravity" | "antigravity-cli" => {
                let mut roots = vec![
                    runtime::WatchRoot::recursive(root.clone()).with_sqlite_polling(),
                    runtime::WatchRoot::recursive(self.data_root.join("conversation_summaries.db")),
                    runtime::WatchRoot::recursive(self.data_root.join("history.jsonl")),
                ];
                if let Some(profiles) = &self.antigravity_profiles {
                    // Watch the profiles container shallowly so new/removed profiles trigger
                    // reconciliation without watching unrelated sibling trees like brain/ or log/.
                    roots.push(runtime::WatchRoot::shallow(profiles.clone()));
                    if let Ok(scan_roots) = self.scan_roots() {
                        for conversations in scan_roots {
                            if conversations == *root {
                                continue;
                            }
                            if let Some(store) = conversations.parent() {
                                roots.push(
                                    runtime::WatchRoot::recursive(conversations.clone())
                                        .with_sqlite_polling(),
                                );
                                roots.push(runtime::WatchRoot::recursive(
                                    store.join("conversation_summaries.db"),
                                ));
                                roots.push(runtime::WatchRoot::recursive(
                                    store.join("history.jsonl"),
                                ));
                            }
                        }
                    }
                }
                roots
            }
            "cursor" => vec![
                runtime::WatchRoot::recursive(root.join("globalStorage/state.vscdb")),
                runtime::WatchRoot::recursive(root.join("workspaceStorage"))
                    .with_sqlite_polling()
                    .with_max_depth(2),
            ],
            "gemini-cli" => vec![
                runtime::WatchRoot::recursive(root.clone())
                    .with_max_depth(4)
                    .with_nested_dir("chats"),
            ],
            "droid" => {
                let mut roots: Vec<_> = self
                    .scan_roots()
                    .unwrap_or_else(|_| vec![root.clone()])
                    .into_iter()
                    .map(runtime::WatchRoot::recursive)
                    .collect();
                roots.push(runtime::WatchRoot::recursive(
                    self.data_root.join("settings.json"),
                ));
                roots
            }
            "deepchat" => vec![
                runtime::WatchRoot::recursive(root.join("app_db/agent.db")),
                runtime::WatchRoot::recursive(root.join("images")),
            ],
            "cherrystudio" => vec![runtime::WatchRoot::recursive(
                root.join("Data/cherrystudio.sqlite"),
            )],
            "minimax-code" => vec![runtime::WatchRoot::recursive(
                root.join("v2/sqlite/runtime-state.sqlite"),
            )],
            "dim" => agents::dim::database_paths(root)
                .into_iter()
                .map(runtime::WatchRoot::recursive)
                .collect(),
            "zcode" => vec![runtime::WatchRoot::recursive(root.join("cli/db/db.sqlite"))],
            "dsh" => vec![
                runtime::WatchRoot::recursive(root.join("sessions")),
                runtime::WatchRoot::recursive(root.join("attachments/v1")),
            ],
            "codex" => vec![
                runtime::WatchRoot::recursive(root.clone()),
                runtime::WatchRoot::recursive(self.data_root.join("archived_sessions")),
                runtime::WatchRoot::recursive(self.data_root.join("session_index.jsonl")),
            ],
            "kimi-code" => vec![
                runtime::WatchRoot::recursive(root.clone()),
                runtime::WatchRoot::recursive(self.data_root.join("session_index.jsonl")),
            ],
            "kimi" => vec![
                runtime::WatchRoot::recursive(root.clone()),
                runtime::WatchRoot::recursive(self.data_root.join("kimi.json")),
                runtime::WatchRoot::recursive(self.data_root.join("config.toml")),
            ],
            "claudecode" => {
                let mut roots = vec![runtime::WatchRoot::recursive(root.clone())];
                if let Ok(scan_roots) = self.scan_roots() {
                    for scan_root in scan_roots {
                        roots.push(runtime::WatchRoot::recursive(scan_root));
                    }
                }
                if let Some(desktop) = self
                    .claude_roots
                    .as_ref()
                    .and_then(|claude| claude.desktop_sessions.as_ref())
                    && let Ok(layout) = super::paths::claude_desktop_layout(desktop)
                {
                    for container in layout.containers {
                        roots.push(runtime::WatchRoot::shallow(container));
                    }
                }
                roots
            }
            "pi-roam" => {
                let mut roots = vec![runtime::WatchRoot::shallow(root.clone())];
                if let Ok(instances) = agents::pi_roam::instance_dirs(root) {
                    for instance in instances {
                        if instance != *root {
                            roots.push(runtime::WatchRoot::shallow(instance.clone()));
                        }
                        roots.push(runtime::WatchRoot::recursive(
                            instance.join("server/store.sqlite"),
                        ));
                        roots.push(
                            runtime::WatchRoot::recursive(instance.join("workers"))
                                .with_sqlite_polling(),
                        );
                    }
                }
                roots
            }
            _ => vec![runtime::WatchRoot::recursive(root.clone())],
        };
        roots.sort();
        roots.dedup();
        roots
    }

    pub fn watch_spec(&self) -> runtime::WatchRoots {
        if self.antigravity_profiles.is_some()
            || self.claude_roots.as_ref().is_some_and(|roots| {
                roots.sibling_home.is_some() || roots.desktop_sessions.is_some()
            })
            || self.agent == "pi-roam"
        {
            let source = self.clone();
            runtime::WatchRoots::Dynamic(Arc::new(move || source.watch_roots()))
        } else {
            runtime::WatchRoots::Static(self.watch_roots())
        }
    }
}

struct AntigravitySummaryExpansion {
    paths: Vec<PathBuf>,
    updated_summaries: Vec<(PathBuf, HashMap<String, String>)>,
}

#[derive(Default)]
struct TrackedFingerprints {
    files: HashMap<String, String>,
    database: HashMap<String, String>,
    empty: HashSet<String>,
    pending: SourceStateDelta,
}

impl TrackedFingerprints {
    fn reset_from_persisted(&mut self, persisted: SourceFingerprints) {
        self.files = persisted.files;
        self.database = persisted.database_sessions;
        self.empty = persisted.empty_sources;
        self.pending = SourceStateDelta::default();
    }

    fn discard_and_mark_reset(&mut self) {
        self.files.clear();
        self.database.clear();
        self.empty.clear();
        self.pending = SourceStateDelta {
            reset: true,
            ..Default::default()
        };
    }

    fn files(&self) -> &HashMap<String, String> {
        &self.files
    }

    fn file(&self, key: &str) -> Option<&str> {
        self.files.get(key).map(String::as_str)
    }

    fn database(&self, key: &str) -> Option<&str> {
        self.database.get(key).map(String::as_str)
    }

    fn is_empty_source(&self, key: &str) -> bool {
        self.empty.contains(key)
    }

    fn set_file(&mut self, key: String, fingerprint: String) -> bool {
        if self.files.get(&key).map(String::as_str) == Some(fingerprint.as_str()) {
            return false;
        }
        self.files.insert(key.clone(), fingerprint.clone());
        self.pending.file_removes.remove(&key);
        self.pending.file_upserts.insert(key, fingerprint);
        true
    }

    fn remove_file(&mut self, key: &str) -> bool {
        if self.files.remove(key).is_none() {
            return false;
        }
        self.pending.file_upserts.remove(key);
        if !self.pending.reset {
            self.pending.file_removes.insert(key.to_owned());
        }
        true
    }

    fn retain_files(&mut self, mut keep: impl FnMut(&str) -> bool) -> bool {
        let removed: Vec<String> = self
            .files
            .keys()
            .filter(|key| !keep(key.as_str()))
            .cloned()
            .collect();
        let changed = !removed.is_empty();
        for key in removed {
            self.remove_file(&key);
        }
        changed
    }

    fn set_database(&mut self, key: String, fingerprint: String) -> bool {
        if self.database.get(&key).map(String::as_str) == Some(fingerprint.as_str()) {
            return false;
        }
        self.database.insert(key.clone(), fingerprint.clone());
        self.pending.database_removes.remove(&key);
        self.pending.database_upserts.insert(key, fingerprint);
        true
    }

    fn remove_database(&mut self, key: &str) -> bool {
        if self.database.remove(key).is_none() {
            return false;
        }
        self.pending.database_upserts.remove(key);
        if !self.pending.reset {
            self.pending.database_removes.insert(key.to_owned());
        }
        true
    }

    fn add_empty(&mut self, key: String) -> bool {
        if !self.empty.insert(key.clone()) {
            return false;
        }
        self.pending.empty_removes.remove(&key);
        self.pending.empty_adds.insert(key);
        true
    }

    fn remove_empty(&mut self, key: &str) -> bool {
        if !self.empty.remove(key) {
            return false;
        }
        self.pending.empty_adds.remove(key);
        if !self.pending.reset {
            self.pending.empty_removes.insert(key.to_owned());
        }
        true
    }

    fn retain_empty_in_files(&mut self) -> bool {
        let removed: Vec<String> = self
            .empty
            .iter()
            .filter(|key| !self.files.contains_key(*key))
            .cloned()
            .collect();
        let changed = !removed.is_empty();
        for key in removed {
            self.remove_empty(&key);
        }
        changed
    }

    fn replace_all_desktop(&mut self, current: &HashMap<String, String>) -> bool {
        let mut changed = self.retain_files(|key| current.contains_key(key));
        let removed_db: Vec<String> = self
            .database
            .keys()
            .filter(|key| !current.contains_key(*key))
            .cloned()
            .collect();
        for key in removed_db {
            changed |= self.remove_database(&key);
        }
        for (id, hash) in current {
            if self.files.get(id) != Some(hash) {
                changed |= self.set_file(id.clone(), hash.clone());
            }
            if self.database.get(id) != Some(hash) {
                changed |= self.set_database(id.clone(), hash.clone());
            }
        }
        changed
    }

    fn take_delta(&mut self) -> Option<SourceStateDelta> {
        (!self.pending.is_empty()).then(|| std::mem::take(&mut self.pending))
    }
}

pub struct AgentScanner {
    source: AgentSource,
    source_available: Option<bool>,
    cache_path: PathBuf,
    worker: bool,
    source_node_id: String,
    pricing: Arc<Pricing>,
    controller: Option<PricingController>,
    previous: Vec<SessionRecord>,
    previous_complete: bool,
    previous_identities:
        HashMap<crate::model::SessionReference, (crate::model::ProjectIdentity, Option<String>)>,
    durable_references: HashSet<crate::model::SessionReference>,
    retained_worker_sessions: bool,
    initialized: bool,
    identities_verified: bool,
    #[cfg(test)]
    restore_count: usize,
    #[cfg(test)]
    inventory_count: usize,
    retry_live_inventory: bool,
    history_complete: bool,
    backfill: Option<Backfill>,
    startup_from: Option<f64>,
    startup_to: Option<f64>,
    target: Option<crate::model::SessionReference>,
    baseline: HashMap<
        crate::model::SessionReference,
        (Option<crate::model::SessionReference>, Option<PathBuf>),
    >,
    rejected: Arc<AtomicBool>,
    codex: agents::codex::Checkpoints,
    claude: agents::claudecode::Checkpoints,
    opencode: Option<DatabaseSnapshot>,
    fingerprints: TrackedFingerprints,
    price_dependencies: Option<PriceDependencies>,
    persisted_database_stamp: Option<String>,
    backfill_database_stamp: Option<String>,
    source_state_dirty: bool,
    database_inventory: Option<(String, Vec<Item>)>,
    antigravity_summaries: HashMap<PathBuf, HashMap<String, String>>,
    hot_paths: Vec<PathBuf>,
    promote_backfill_hot: bool,
}
impl AgentScanner {
    pub(crate) fn new(source: AgentSource, cache_path: PathBuf, pricing: Arc<Pricing>) -> Self {
        Self {
            source,
            source_available: None,
            cache_path,
            worker: false,
            source_node_id: crate::model::local_source_node_id(),
            pricing,
            controller: None,
            previous: Vec::new(),
            previous_complete: true,
            previous_identities: HashMap::new(),
            durable_references: HashSet::new(),
            retained_worker_sessions: false,
            initialized: false,
            identities_verified: false,
            #[cfg(test)]
            restore_count: 0,
            #[cfg(test)]
            inventory_count: 0,
            retry_live_inventory: false,
            history_complete: false,
            backfill: None,
            startup_from: None,
            startup_to: None,
            target: None,
            baseline: HashMap::new(),
            rejected: Arc::new(AtomicBool::new(false)),
            codex: Default::default(),
            claude: Default::default(),
            opencode: None,
            fingerprints: TrackedFingerprints::default(),
            price_dependencies: Some(HashMap::new()),
            persisted_database_stamp: None,
            backfill_database_stamp: None,
            source_state_dirty: true,
            database_inventory: None,
            antigravity_summaries: HashMap::new(),
            hot_paths: Vec::new(),
            promote_backfill_hot: false,
        }
    }
    pub fn with_source_node(mut self, node: &str) -> Self {
        self.source_node_id = node.into();
        self
    }

    pub fn for_worker(source: AgentSource, state_path: PathBuf) -> Self {
        let mut scanner = Self::new(source, state_path, Arc::new(Pricing::capture_only()));
        scanner.worker = true;
        scanner
    }

    pub fn with_pricing_controller(
        source: AgentSource,
        cache_path: PathBuf,
        controller: PricingController,
    ) -> Result<Self> {
        let ticket = controller.snapshot()?;
        let mut scanner = Self::new(source, cache_path, Arc::new(ticket.pricing));
        scanner.controller = Some(controller);
        Ok(scanner)
    }
    pub fn with_startup_window(mut self, from: Option<f64>, to: Option<f64>) -> Self {
        self.startup_from = from;
        self.startup_to = to;
        self
    }
    pub fn with_target_session(mut self, target: Option<crate::model::SessionReference>) -> Self {
        self.target = target.filter(|target| target.agent_name == self.source.agent);
        self
    }
    pub fn into_runtime_source(self) -> runtime::AgentSource {
        let name = self.source.agent.clone();
        let roots = self.source.watch_spec();
        let scanner = Arc::new(Mutex::new(self));
        let idle = scanner.clone();
        runtime::AgentSource {
            name,
            roots,
            scan: Arc::new(move |request| {
                request.cancellation.check()?;
                let mut scanner = scanner
                    .lock()
                    .map_err(|_| anyhow::anyhow!("agent scanner lock poisoned"))?;
                if request.retry {
                    scanner.clear_backfill();
                }
                let batch = scanner.refresh_with_checkpoint(
                    request.changed_paths.as_deref(),
                    request.checkpoint.as_ref(),
                )?;
                request.watch.promote_paths(scanner.take_hot_paths());
                request.cancellation.check()?;
                Ok(batch)
            }),
            release_idle: Some(Arc::new(move || {
                if let Ok(mut scanner) = idle.lock() {
                    scanner.release_idle();
                }
            })),
        }
    }
    pub fn clear_backfill(&mut self) {
        self.backfill = None;
        self.backfill_database_stamp = None;
        self.promote_backfill_hot = false;
    }
    pub fn take_hot_paths(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.hot_paths)
    }
    pub fn release_idle(&mut self) {
        self.codex.release_idle();
        self.claude.release_idle();
    }
    #[cfg(test)]
    pub(crate) fn refresh(&mut self, paths: Option<&[PathBuf]>) -> Result<runtime::ScanBatch> {
        self.refresh_with_checkpoint(paths, None)
    }
    pub fn refresh_with_checkpoint(
        &mut self,
        paths: Option<&[PathBuf]>,
        checkpoint: Option<&serde_json::Value>,
    ) -> Result<runtime::ScanBatch> {
        self.release_idle();
        let checkpoint = checkpoint.filter(|value| {
            value["sourceNodeId"]
                .as_str()
                .unwrap_or(crate::model::LOCAL_SOURCE_NODE_ID)
                == self.source_node_id
        });
        let ticket = self
            .controller
            .as_ref()
            .map(PricingController::snapshot)
            .transpose()?;
        let pricing_changed = ticket.as_ref().is_some_and(|ticket| {
            ticket.generation() != self.pricing.generation()
                && self
                    .price_dependencies
                    .as_ref()
                    .is_none_or(|dependencies| !ticket.pricing.matches_dependencies(dependencies))
        });
        if let Some(ticket) = &ticket {
            if ticket.pricing.generation() != self.pricing.generation() {
                self.source_state_dirty = true;
            }
            self.pricing = Arc::new(ticket.pricing.clone());
        }
        let was_rejected = self.rejected.swap(false, Ordering::AcqRel);
        if was_rejected {
            self.initialized = false;
            self.backfill = None;
            self.backfill_database_stamp = None;
            self.promote_backfill_hot = false;
            self.opencode = None;
            self.fingerprints.discard_and_mark_reset();
            self.persisted_database_stamp = None;
            self.source_state_dirty = true;
            self.antigravity_summaries.clear();
        }
        if pricing_changed || !self.initialized {
            self.antigravity_summaries.clear();
        }
        if pricing_changed
            || !self.initialized
            || self.baseline.is_empty() && !self.durable_references.is_empty()
        {
            self.restore()?;
        }
        if !self.previous_complete {
            // Discard any partial records left over from a prior failed refresh before reading.
            self.previous.clear();
            self.previous_identities.clear();
        }
        if pricing_changed || was_rejected {
            self.persisted_database_stamp = None;
            self.backfill_database_stamp = None;
            self.promote_backfill_hot = false;
        }
        let promote_live_page = !pricing_changed && !was_rejected;
        let page_mode =
            self.backfill.is_some() || !self.initialized || paths.is_none() || checkpoint.is_some();
        let (result, dependencies) = capture_dependencies(|| {
            if page_mode {
                self.page(paths, checkpoint, promote_live_page)
            } else {
                let result = self.read_live(if self.retry_live_inventory {
                    None
                } else {
                    paths
                });
                self.retry_live_inventory = result.is_err();
                result
            }
        });
        if result.is_err() && self.backfill.as_ref().is_some_and(|plan| plan.offset == 0) {
            self.clear_backfill();
        }
        let (mut delta, mut next_checkpoint, complete) = result?;
        if let Some(previous) = &mut self.price_dependencies {
            for (model, price) in dependencies {
                if previous.get(&model) != Some(&price) {
                    previous.insert(model, price);
                    self.source_state_dirty = true;
                }
            }
        }
        if !delta.upserts.is_empty()
            && !self.previous_complete
            && !self.baseline.is_empty()
            && self.cache_path.is_file()
        {
            let upsert_refs: Vec<_> = delta
                .upserts
                .iter()
                .map(|session| &session.head.reference)
                .filter(|reference| {
                    self.baseline.contains_key(*reference)
                        && !self.previous_identities.contains_key(*reference)
                })
                .cloned()
                .collect();
            self.load_previous_identities_for_references(&upsert_refs)?;
        }
        let projection_workers = if delta.upserts.len() < 2 {
            1
        } else {
            std::thread::available_parallelism()
                .map(usize::from)
                .unwrap_or(1)
                .clamp(1, 8)
                .min(delta.upserts.len())
        };
        if projection_workers > 1 {
            let previous_identities = &self.previous_identities;
            let chunk_size = delta.upserts.len().div_ceil(projection_workers);
            std::thread::scope(|scope| {
                for chunk in delta.upserts.chunks_mut(chunk_size) {
                    scope.spawn(move || {
                        for session in chunk {
                            let previous = previous_identities
                                .get(&session.head.reference)
                                .map(|(identity, signature)| (identity, signature.as_deref()));
                            agents::complete_projections_with_previous(session, previous);
                        }
                    });
                }
            });
        } else {
            for session in &mut delta.upserts {
                let previous = self
                    .previous_identities
                    .get(&session.head.reference)
                    .map(|(identity, signature)| (identity, signature.as_deref()));
                agents::complete_projections_with_previous(session, previous);
            }
        }
        if delta.complete {
            let refs: HashSet<_> = delta
                .upserts
                .iter()
                .map(|session| session.head.reference.clone())
                .collect();
            delta.removed.extend(
                self.durable_references
                    .iter()
                    .filter(|reference| !refs.contains(*reference))
                    .cloned(),
            );
        }
        let mut removed = HashSet::new();
        for reference in delta.removed {
            if let Some((_, Some(path))) = self.baseline.get(&reference)
                && self.source.retains_missing_source(path)?
            {
                continue;
            }
            removed.insert(reference);
        }
        if self.source.agent == "grok" && !removed.is_empty() {
            let upserted_parents: HashMap<_, _> = delta
                .upserts
                .iter()
                .map(|session| {
                    (
                        session.head.reference.clone(),
                        session.head.parent_reference.clone(),
                    )
                })
                .collect();
            let mut affected_paths = BTreeSet::new();
            for (reference, (baseline_parent, source)) in &self.baseline {
                if removed.contains(reference) {
                    continue;
                }
                let current_parent = upserted_parents.get(reference).unwrap_or(baseline_parent);
                if let Some(parent) = current_parent
                    && removed.contains(parent)
                    && let Some(source) = source
                {
                    affected_paths.insert(source.clone());
                }
            }
            if !affected_paths.is_empty() {
                for reference in &removed {
                    if let Some((_, Some(source))) = self.baseline.get(reference) {
                        affected_paths.insert(source.clone());
                    }
                }
                let paths: Vec<_> = affected_paths.into_iter().collect();
                if !self.previous_complete && !self.baseline.is_empty() {
                    let loaded: HashSet<_> = self
                        .previous
                        .iter()
                        .map(|record| record.head.reference.clone())
                        .collect();
                    let path_set: HashSet<&std::path::Path> =
                        paths.iter().map(PathBuf::as_path).collect();
                    let grok_refs: Vec<_> = self
                        .baseline
                        .iter()
                        .filter(|(reference, (_, source))| {
                            !loaded.contains(*reference)
                                && source
                                    .as_deref()
                                    .is_some_and(|path| path_set.contains(path))
                        })
                        .map(|(reference, _)| reference.clone())
                        .collect();
                    self.load_previous_for_references(&grok_refs)?;
                }
                let (reparsed, extra_dependencies) = capture_dependencies(|| {
                    agents::grok::scan_changed(
                        &self.source.scan_path,
                        &self.pricing,
                        &paths,
                        &self.previous,
                    )
                });
                let reparsed = reparsed?;
                if let Some(previous) = &mut self.price_dependencies {
                    for (model, price) in extra_dependencies {
                        if previous.get(&model) != Some(&price) {
                            previous.insert(model, price);
                            self.source_state_dirty = true;
                        }
                    }
                }
                let mut by_ref: HashMap<_, _> = delta
                    .upserts
                    .iter()
                    .enumerate()
                    .map(|(index, session)| (session.head.reference.clone(), index))
                    .collect();
                for mut session in reparsed.upserts {
                    let previous = self
                        .previous_identities
                        .get(&session.head.reference)
                        .map(|(identity, signature)| (identity, signature.as_deref()));
                    agents::complete_projections_with_previous(&mut session, previous);
                    if let Some(&index) = by_ref.get(&session.head.reference) {
                        delta.upserts[index] = session;
                    } else {
                        by_ref.insert(session.head.reference.clone(), delta.upserts.len());
                        delta.upserts.push(session);
                    }
                }
            }
        }
        if self.previous_complete {
            let changed: HashSet<_> = delta
                .upserts
                .iter()
                .map(|session| session.head.reference.clone())
                .collect();
            self.previous.retain(|session| {
                !removed.contains(&session.head.reference)
                    && !changed.contains(&session.head.reference)
            });
            self.previous
                .extend(delta.upserts.iter().map(SessionRecord::from));
            for reference in &removed {
                self.previous_identities.remove(reference);
            }
            for session in &delta.upserts {
                self.previous_identities.insert(
                    session.head.reference.clone(),
                    (
                        session.head.project_identity.clone(),
                        session.head.project_identity_input_signature.clone(),
                    ),
                );
            }
        }
        for reference in &removed {
            self.baseline.remove(reference);
        }
        for session in &delta.upserts {
            self.baseline.insert(
                session.head.reference.clone(),
                (
                    session.head.parent_reference.clone(),
                    Some(session.source.clone()),
                ),
            );
        }
        self.durable_references = self.baseline.keys().cloned().collect();
        // WorkerStore retains uploaded sessions across source deletions; track that separately from baseline.
        if self.worker && !self.durable_references.is_empty() {
            self.retained_worker_sessions = true;
        }
        self.initialized = true;
        if self.fingerprints.retain_empty_in_files() {
            self.source_state_dirty = true;
        }
        let next_history_complete = self.history_complete || complete;
        if next_history_complete != self.history_complete {
            self.source_state_dirty = true;
        }
        let fingerprint_delta = self.fingerprints.take_delta();
        if fingerprint_delta.is_some() {
            self.source_state_dirty = true;
        }
        let checkpoint = next_checkpoint.get_or_insert_with(|| serde_json::json!({}));
        checkpoint["incremental"] = self.history_complete.into();
        if page_mode || !complete || self.source_state_dirty {
            checkpoint["sourceState"] = serde_json::json!({
                "version": 1,
                "sourceNodeId": self.source_node_id,
                "historyComplete": next_history_complete,
                "parserVersion": agents::parser_version(&self.source.agent),
                "generation": self.pricing.generation(),
                "priceDependencies": self.price_dependencies,
                "root": self.source.scan_path,
                "antigravityProfiles": self.source.antigravity_profiles,
                "claudeRoots": self.source.claude_roots,
                "databaseStamp": self.persisted_database_stamp,
            });
            self.source_state_dirty = false;
        }
        if let Some(fingerprint_delta) = fingerprint_delta {
            checkpoint["sourceStateDelta"] = serde_json::to_value(fingerprint_delta)?;
        }
        if complete {
            self.history_complete = true;
        }
        if (complete || !self.previous_complete) && self.cache_path.is_file() {
            // Release full SessionHead copies once history has completed (and after every
            // subsequent page) so multi-page backfills stay in baseline-only mode without
            // pinning SessionHeads in memory.
            self.previous = Vec::new();
            self.previous_identities.clear();
            self.previous_identities.shrink_to_fit();
            self.previous_complete = false;
            if complete {
                self.identities_verified = true;
            }
        }
        if let Some(checkpoint) = &mut next_checkpoint {
            checkpoint["sourceNodeId"] = self.source_node_id.clone().into();
        }
        for session in &mut delta.upserts {
            session.set_source_node(&self.source_node_id);
        }
        let removed = removed
            .into_iter()
            .map(|mut reference| {
                reference.source_node_id = self.source_node_id.clone();
                reference
            })
            .collect();
        let rejected = self.rejected.clone();
        Ok(runtime::ScanBatch {
            source_presence: self.source_available.map(|available| {
                if available {
                    super::SourcePresence::Available
                } else if !self.durable_references.is_empty() || self.retained_worker_sessions {
                    super::SourcePresence::Missing
                } else {
                    super::SourcePresence::NotFound
                }
            }),
            sessions: delta.upserts,
            removed,
            checkpoint: next_checkpoint,
            pricing: ticket,
            complete,
            completion: None,
            on_reject: Some(Box::new(move || {
                rejected.store(true, Ordering::Release);
            })),
        })
    }
    fn page(
        &mut self,
        paths: Option<&[PathBuf]>,
        checkpoint: Option<&serde_json::Value>,
        promote_live: bool,
    ) -> Result<(ScanDelta, Option<serde_json::Value>, bool)> {
        self.page_with_items(paths, checkpoint, promote_live, None)
    }
    fn page_with_items(
        &mut self,
        paths: Option<&[PathBuf]>,
        checkpoint: Option<&serde_json::Value>,
        promote_live: bool,
        precomputed_items: Option<Vec<Item>>,
    ) -> Result<(ScanDelta, Option<serde_json::Value>, bool)> {
        let hints = paths.is_some_and(|paths| !paths.is_empty());
        if self.backfill.is_none() {
            self.promote_backfill_hot = false;
            if checkpoint.is_none()
                && precomputed_items.is_none()
                && self.source.is_database_source()
                && self.history_complete
                && self.persisted_database_stamp.is_some()
                && database_stamp(&self.source)?
                    .as_deref()
                    .is_some_and(|stamp| {
                        !stamp.is_empty() && self.persisted_database_stamp.as_deref() == Some(stamp)
                    })
                && self.all_previous_identities_current()
            {
                self.source_available = Some(true);
                return Ok((ScanDelta::default(), None, true));
            }
            let local = self.backfill.as_ref().map(Backfill::checkpoint);
            let saved = checkpoint.or(local.as_ref());
            let start_database_stamp = if self.source.is_database_source() {
                database_stamp(&self.source)?
            } else {
                None
            };
            let mut items = match precomputed_items {
                Some(items) => items,
                None => self.inventory()?,
            };
            self.source_available = Some(!items.is_empty() || has_sources(&self.source)?);
            if self.source_available == Some(false) && !self.durable_references.is_empty() {
                return Ok((ScanDelta::default(), None, true));
            }
            let present: HashSet<_> = items.iter().map(|item| item.key.as_str()).collect();
            if self.fingerprints.retain_files(|key| present.contains(key)) {
                self.source_state_dirty = true;
            }
            if let Some(target) = &self.target {
                let known = self
                    .baseline
                    .get(target)
                    .and_then(|(_, source)| source.as_ref());
                let target_key = super::backfill::target_key(&self.source, &target.session_id)?;
                for item in &mut items {
                    item.target = known.is_some_and(|path| item.path.as_ref() == Some(path))
                        || item.key == target_key
                        || item.path.as_ref().is_some_and(|path| {
                            path.file_stem().is_some_and(|name| {
                                name.to_string_lossy().ends_with(&target.session_id)
                            }) || path.file_name().is_some_and(|name| {
                                name == target.session_id.as_str() || name == target_key.as_str()
                            }) || (self.source.agent == "pi-roam"
                                && path
                                    .parent()
                                    .and_then(|parent| parent.file_name())
                                    .is_some_and(|name| name == target_key.as_str()))
                        });
                }
            }
            let restart = saved.is_some_and(|saved| {
                saved["sourceState"]["parserVersion"].as_str()
                    != Some(agents::parser_version(&self.source.agent))
            });
            let backfill = Backfill::new(
                items,
                self.startup_from,
                self.startup_to,
                self.pricing.generation(),
                saved,
                restart,
            );
            // Only a fresh full-pass backfill can certify the database stamp on completion.
            self.backfill_database_stamp = if backfill.offset == 0 {
                start_database_stamp
            } else {
                None
            };
            self.promote_backfill_hot =
                promote_live && self.history_complete && checkpoint.is_none();
            self.backfill = Some(backfill);
        }
        if hints {
            self.backfill
                .as_mut()
                .unwrap()
                .dirty
                .extend(paths.unwrap().iter().cloned());
        }
        let plan = self.backfill.as_ref().unwrap();
        if plan.offset > 0
            && !plan.dirty.is_empty()
            && (!plan.refreshed || plan.offset == plan.items.len())
        {
            let dirty = std::mem::take(&mut self.backfill.as_mut().unwrap().dirty);
            let delta = match self.read_dirty(&dirty) {
                Ok(delta) => delta,
                Err(error) => {
                    self.backfill.as_mut().unwrap().dirty.extend(dirty);
                    return Err(error);
                }
            };
            let plan = self.backfill.as_mut().unwrap();
            plan.refreshed = true;
            plan.epoch = plan.epoch.wrapping_add(1);
            let complete = plan.offset == plan.items.len() && plan.dirty.is_empty();
            let checkpoint = (!complete).then(|| plan.checkpoint());
            if complete {
                self.finish_database_backfill();
            }
            return Ok((delta, checkpoint, complete));
        }
        let offset = plan.offset;
        let items = std::mem::take(&mut self.backfill.as_mut().unwrap().items);
        let result = self.read_page(&items[offset..], true, self.promote_backfill_hot);
        self.backfill.as_mut().unwrap().items = items;
        let (mut delta, reused, consumed) = result?;
        if self.source.is_database_source() && self.source_available == Some(false) {
            self.backfill = None;
            self.backfill_database_stamp = None;
            self.update_persisted_database_stamp(None);
            return Ok((ScanDelta::default(), None, true));
        }
        let end = offset + consumed;
        let selected = self.backfill.as_ref().unwrap().items[offset..end].to_vec();
        let refs: HashSet<_> = delta
            .upserts
            .iter()
            .map(|session| session.head.reference.clone())
            .collect();
        let mut refs = refs;
        refs.extend(reused);
        if let Some(snapshot) = &self.opencode {
            refs.extend(
                snapshot
                    .sessions
                    .iter()
                    .map(|session| session.head.reference.clone()),
            );
        }
        let scope = ItemScope::new(&selected);
        delta.removed.extend(
            self.baseline
                .iter()
                .filter(|(reference, _)| {
                    !refs.contains(*reference) && self.matches_scope(reference, &scope)
                })
                .map(|(reference, _)| reference.clone()),
        );
        self.backfill.as_mut().unwrap().offset = end;
        self.backfill.as_mut().unwrap().refreshed = false;
        let plan = self.backfill.as_ref().unwrap();
        let exhausted = end == plan.items.len();
        let complete = exhausted && plan.dirty.is_empty();
        let checkpoint = (!complete).then(|| plan.checkpoint());
        if exhausted {
            let scope = ItemScope::new(&plan.items);
            delta.removed.extend(
                self.baseline
                    .iter()
                    .filter(|(reference, (_, source))| {
                        source.is_some()
                            && !refs.contains(*reference)
                            && !self.matches_scope(reference, &scope)
                    })
                    .map(|(reference, _)| reference.clone()),
            );
            if complete {
                self.finish_database_backfill();
            }
        }
        delta.complete = false;
        Ok((delta, checkpoint, complete))
    }
    fn all_previous_identities_current(&self) -> bool {
        self.identities_verified || self.previous.iter().all(record_identity_current)
    }
    fn update_persisted_database_stamp(&mut self, stamp: Option<String>) {
        if self.persisted_database_stamp != stamp {
            self.persisted_database_stamp = stamp;
            self.source_state_dirty = true;
        }
    }
    fn finish_database_backfill(&mut self) {
        self.backfill = None;
        self.promote_backfill_hot = false;
        let expected = self.backfill_database_stamp.take();
        if !self.source.is_database_source() {
            return;
        }
        if self.source_available != Some(true) {
            self.update_persisted_database_stamp(None);
            return;
        }
        // Never discard an already-read batch on a post-read stat error; just leave the stamp uncertified.
        let current = database_stamp(&self.source)
            .ok()
            .flatten()
            .filter(|s| !s.is_empty());
        let verified =
            expected.filter(|stamp| !stamp.is_empty() && Some(stamp) == current.as_ref());
        self.update_persisted_database_stamp(verified);
    }
    fn inventory(&mut self) -> Result<Vec<Item>> {
        #[cfg(test)]
        {
            self.inventory_count += 1;
        }
        if matches!(
            self.source.agent.as_str(),
            "antigravity" | "antigravity-cli"
        ) {
            let mut summaries = HashMap::new();
            let items = super::backfill::inventory_with_antigravity_summaries(
                &self.source,
                Some(&mut summaries),
            )?;
            self.antigravity_summaries = summaries;
            return Ok(items);
        }
        // Enumerating a database reads every session row; an unchanged file lists the same sessions.
        let Some(stamp) = database_stamp(&self.source)? else {
            return inventory(&self.source);
        };
        if let Some((cached, items)) = &self.database_inventory
            && *cached == stamp
        {
            return Ok(items.clone());
        }
        let items = inventory(&self.source)?;
        self.database_inventory = Some((stamp, items.clone()));
        Ok(items)
    }
    fn matches_scope(&self, reference: &crate::model::SessionReference, scope: &ItemScope) -> bool {
        if !scope.paths.is_empty() {
            return self
                .baseline
                .get(reference)
                .and_then(|(_, source)| source.as_ref())
                .is_some_and(|source| scope.paths.contains(source));
        }
        if matches!(self.source.agent.as_str(), "deepchat" | "dim") {
            return scope.keys.contains(reference.session_id.as_str());
        }
        let mut current = Some(reference);
        let mut seen = HashSet::new();
        while let Some(reference) = current {
            if scope.keys.contains(reference.session_id.as_str()) {
                return true;
            }
            if !seen.insert(reference) {
                return false;
            }
            current = self
                .baseline
                .get(reference)
                .and_then(|(parent, _)| parent.as_ref());
        }
        false
    }
    fn read_dirty(&mut self, dirty: &BTreeSet<PathBuf>) -> Result<ScanDelta> {
        if !self.source.is_database_source() && !dirty.is_empty() {
            let dirty_paths: Vec<PathBuf> = dirty.iter().cloned().collect();
            let expanded = if matches!(
                self.source.agent.as_str(),
                "antigravity" | "antigravity-cli"
            ) {
                self.expand_antigravity_summary_paths(&dirty_paths, self.fingerprints.files())?
            } else {
                Some(AntigravitySummaryExpansion {
                    paths: dirty_paths,
                    updated_summaries: Vec::new(),
                })
            };
            if let Some(AntigravitySummaryExpansion {
                paths: effective_paths,
                updated_summaries,
            }) = expanded
            {
                if effective_paths.is_empty() {
                    for (store, map) in updated_summaries {
                        self.antigravity_summaries.insert(store, map);
                    }
                    return Ok(ScanDelta::default());
                }
                if let Some(targeted) = super::backfill::targeted_items(
                    &self.source,
                    &effective_paths,
                    self.fingerprints.files(),
                )? {
                    if targeted.is_empty() {
                        for (store, map) in updated_summaries {
                            self.antigravity_summaries.insert(store, map);
                        }
                        return Ok(ScanDelta::default());
                    }
                    let (offset, original): (usize, HashMap<String, usize>) = {
                        let plan = self.backfill.as_ref().unwrap();
                        (
                            plan.offset,
                            plan.items
                                .iter()
                                .enumerate()
                                .map(|(index, item)| (item.key.clone(), index))
                                .collect(),
                        )
                    };
                    let pending: Vec<Item> = targeted
                        .iter()
                        .filter(|item| {
                            original.get(&item.key).is_none_or(|&index| index < offset)
                                && self.fingerprints.file(&item.key)
                                    != Some(item.fingerprint.as_str())
                        })
                        .cloned()
                        .collect();
                    let mut count = 0;
                    let mut bytes = 0_u64;
                    for item in pending.iter().take(BATCH_SIZE) {
                        if count > 0 && bytes.saturating_add(item.bytes) > 16 * 1024 * 1024 {
                            break;
                        }
                        bytes = bytes.saturating_add(item.bytes);
                        count += 1;
                    }
                    let (mut delta, mut retained, _) =
                        self.read_page(&pending[..count], false, true)?;
                    for (store, map) in updated_summaries {
                        self.antigravity_summaries.insert(store, map);
                    }
                    if !pending[..count].is_empty() {
                        retained.extend(
                            delta
                                .upserts
                                .iter()
                                .map(|session| session.head.reference.clone()),
                        );
                        let scope = ItemScope::new(&pending[..count]);
                        delta.removed.extend(
                            self.baseline
                                .iter()
                                .filter(|(reference, _)| {
                                    !retained.contains(*reference)
                                        && self.matches_scope(reference, &scope)
                                })
                                .map(|(reference, _)| reference.clone()),
                        );
                    }
                    let plan = self.backfill.as_mut().unwrap();
                    plan.dirty
                        .extend(pending[count..].iter().filter_map(|item| item.path.clone()));
                    for item in targeted {
                        match original.get(&item.key) {
                            Some(&index) if index >= offset => plan.items[index] = item,
                            None => plan.items.push(item),
                            _ => {}
                        }
                    }
                    return Ok(delta);
                }
            }
        }
        let current = self.inventory()?;
        let plan = self.backfill.as_ref().unwrap();
        let original: HashMap<_, _> = plan
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| (item.key.clone(), index))
            .collect();
        if current.iter().all(|item| item.path.is_none())
            && !has_sources(&self.source)?
            && !self.durable_references.is_empty()
        {
            return Ok(ScanDelta::default());
        }
        let mut missing: HashSet<_> = plan.items[plan.offset..]
            .iter()
            .map(|item| item.key.clone())
            .collect();
        for item in &current {
            missing.remove(&item.key);
        }
        let eligible: HashSet<_> = plan.items[..plan.offset]
            .iter()
            .chain(
                current
                    .iter()
                    .filter(|item| !original.contains_key(&item.key)),
            )
            .map(|item| item.key.clone())
            .chain(missing.iter().cloned())
            .collect();
        let result = match self.source.agent.as_str() {
            "opencode" | "zcode" => {
                let path = if self.source.agent == "opencode" {
                    self.source.scan_path.clone()
                } else {
                    self.source.scan_path.join("cli/db/db.sqlite")
                };
                let mut snapshot = agents::opencode::refresh_selected_database(
                    &path,
                    &self.source.agent,
                    self.source.agent == "opencode",
                    &self.pricing,
                    &eligible,
                    self.opencode.as_ref(),
                )?;
                if !snapshot.present {
                    self.source_available = Some(false);
                    return Ok(ScanDelta::default());
                }
                self.source_available = Some(true);
                let mut delta = ScanDelta {
                    upserts: std::mem::take(&mut snapshot.upserts),
                    removed: std::mem::take(&mut snapshot.removed),
                    complete: false,
                };
                let mut absent = missing.clone();
                for session in &snapshot.sessions {
                    absent.remove(&session.head.reference.session_id);
                }
                delta.removed.extend(
                    self.durable_references
                        .iter()
                        .filter(|reference| absent.contains(&reference.session_id))
                        .cloned(),
                );
                snapshot.release_bodies();
                self.opencode = Some(snapshot);
                Ok(delta)
            }
            "cursor" | "deepchat" | "cherrystudio" | "minimax-code" | "dim" => {
                self.desktop_selected(Some(&eligible))
            }
            _ => {
                let pending: Vec<_> = current
                    .iter()
                    .filter(|item| {
                        eligible.contains(&item.key)
                            && self.fingerprints.file(&item.key) != Some(item.fingerprint.as_str())
                    })
                    .cloned()
                    .collect();
                let mut count = 0;
                let mut bytes = 0_u64;
                for item in pending.iter().take(BATCH_SIZE) {
                    if count > 0 && bytes.saturating_add(item.bytes) > 16 * 1024 * 1024 {
                        break;
                    }
                    bytes = bytes.saturating_add(item.bytes);
                    count += 1;
                }
                let (mut delta, _, _) = self.read_page(&pending[..count], false, true)?;
                self.backfill
                    .as_mut()
                    .unwrap()
                    .dirty
                    .extend(pending[count..].iter().filter_map(|item| item.path.clone()));
                let present: HashSet<_> = current
                    .iter()
                    .filter_map(|item| item.path.as_ref())
                    .collect();
                delta.removed.extend(
                    self.baseline
                        .iter()
                        .filter(|(_, (_, source))| {
                            source
                                .as_ref()
                                .is_some_and(|source| !present.contains(source))
                        })
                        .map(|(reference, _)| reference.clone()),
                );
                Ok(delta)
            }
        };
        let delta = result?;
        let parsed: HashSet<_> = delta
            .upserts
            .iter()
            .map(|session| &session.source)
            .collect();
        let plan = self.backfill.as_mut().unwrap();
        for item in current {
            if item.path.as_ref().is_some_and(|path| parsed.contains(path))
                && self
                    .fingerprints
                    .set_file(item.key.clone(), item.fingerprint.clone())
            {
                self.source_state_dirty = true;
            }
            match original.get(&item.key) {
                Some(&index) if index >= plan.offset => plan.items[index] = item,
                None => plan.items.push(item),
                _ => {}
            }
        }
        plan.items.retain(|item| !missing.contains(&item.key));
        Ok(delta)
    }
    fn expand_antigravity_summary_paths(
        &self,
        paths: &[PathBuf],
        known: &HashMap<String, String>,
    ) -> Result<Option<AntigravitySummaryExpansion>> {
        let store_to_conversations: HashMap<PathBuf, PathBuf> = self
            .source
            .scan_roots()?
            .into_iter()
            .filter_map(|conversations| {
                let store = conversations.parent()?.to_path_buf();
                Some((store, conversations))
            })
            .collect();
        let mut expanded = Vec::with_capacity(paths.len());
        let mut stores_to_diff = Vec::new();
        let mut seen_stores = HashSet::new();
        for path in paths {
            let is_summary = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    matches!(
                        name,
                        "conversation_summaries.db"
                            | "conversation_summaries.db-wal"
                            | "conversation_summaries.db-journal"
                            | "conversation_summaries.db-shm"
                    )
                });
            if is_summary
                && let Some(store) = path.parent()
                && store_to_conversations.contains_key(store)
            {
                if seen_stores.insert(store.to_path_buf()) {
                    stores_to_diff.push(store.to_path_buf());
                }
                continue;
            }
            expanded.push(path.clone());
        }
        if stores_to_diff.is_empty() {
            return Ok(Some(AntigravitySummaryExpansion {
                paths: expanded,
                updated_summaries: Vec::new(),
            }));
        }
        let mut total_changed = 0usize;
        let mut updated_summaries = Vec::with_capacity(stores_to_diff.len());
        for store in stores_to_diff {
            let Some(prev_map) = self.antigravity_summaries.get(&store) else {
                return Ok(None);
            };
            let Some(next_map) = agents::antigravity::summary_fingerprints(&store)? else {
                return Ok(None);
            };
            let conversations = &store_to_conversations[&store];
            let mut changed_ids = Vec::new();
            for (id, fp) in &next_map {
                if prev_map.get(id) != Some(fp) {
                    changed_ids.push(id.as_str());
                }
            }
            for id in prev_map.keys() {
                if !next_map.contains_key(id) {
                    changed_ids.push(id.as_str());
                }
            }
            total_changed += changed_ids.len();
            if total_changed > BATCH_SIZE {
                return Ok(None);
            }
            for id in changed_ids {
                let db_path = conversations.join(format!("{id}.db"));
                match std::fs::symlink_metadata(&db_path) {
                    Ok(meta) if meta.file_type().is_file() => expanded.push(db_path),
                    // Child sessions follow symlinks to parent DBs, so fall back to full inventory.
                    Ok(meta) if meta.file_type().is_symlink() => return Ok(None),
                    _ if known.contains_key(db_path.to_string_lossy().as_ref()) => return Ok(None),
                    _ => {}
                }
            }
            updated_summaries.push((store, next_map));
        }
        Ok(Some(AntigravitySummaryExpansion {
            paths: expanded,
            updated_summaries,
        }))
    }
    fn read_live(
        &mut self,
        paths: Option<&[PathBuf]>,
    ) -> Result<(ScanDelta, Option<serde_json::Value>, bool)> {
        if self.source.is_database_source() {
            let before_stamp = database_stamp(&self.source)?.filter(|s| !s.is_empty());
            if self.history_complete
                && before_stamp.is_some()
                && before_stamp == self.persisted_database_stamp
                && self.all_previous_identities_current()
            {
                self.source_available = Some(true);
                return Ok((ScanDelta::default(), None, true));
            }
            self.source_available = Some(has_sources(&self.source)?);
            let delta = self.read(paths)?;
            // Never discard an already-read batch on a post-read stat error; just clear the stamp.
            let after_stamp = database_stamp(&self.source)
                .ok()
                .flatten()
                .filter(|s| !s.is_empty());
            let verified = if self.source_available == Some(true)
                && before_stamp.is_some()
                && before_stamp == after_stamp
            {
                before_stamp
            } else {
                None
            };
            self.update_persisted_database_stamp(verified);
            return Ok((delta, None, true));
        }
        if let Some(paths) = paths
            && !paths.is_empty()
        {
            let expanded = if matches!(
                self.source.agent.as_str(),
                "antigravity" | "antigravity-cli"
            ) {
                self.expand_antigravity_summary_paths(paths, self.fingerprints.files())?
            } else {
                Some(AntigravitySummaryExpansion {
                    paths: paths.to_vec(),
                    updated_summaries: Vec::new(),
                })
            };
            if let Some(AntigravitySummaryExpansion {
                paths: effective_paths,
                updated_summaries,
            }) = expanded
            {
                if effective_paths.is_empty() {
                    for (store, map) in updated_summaries {
                        self.antigravity_summaries.insert(store, map);
                    }
                    return Ok((ScanDelta::default(), None, true));
                }
                if let Some(targeted) = super::backfill::targeted_items(
                    &self.source,
                    &effective_paths,
                    self.fingerprints.files(),
                )? {
                    if targeted.is_empty() {
                        for (store, map) in updated_summaries {
                            self.antigravity_summaries.insert(store, map);
                        }
                        return Ok((ScanDelta::default(), None, true));
                    }
                    self.source_available = Some(true);
                    let changed: Vec<_> = targeted
                        .iter()
                        .filter(|item| {
                            self.fingerprints.file(&item.key) != Some(item.fingerprint.as_str())
                        })
                        .collect();
                    if changed.len() > BATCH_SIZE
                        || (changed.len() > 1
                            && changed.iter().map(|item| item.bytes).sum::<u64>()
                                > 16 * 1024 * 1024)
                    {
                        return self.page(None, None, true);
                    }
                    let (mut delta, mut retained, _) = self.read_page(&targeted, false, true)?;
                    for (store, map) in updated_summaries {
                        self.antigravity_summaries.insert(store, map);
                    }
                    retained.extend(
                        delta
                            .upserts
                            .iter()
                            .map(|session| session.head.reference.clone()),
                    );
                    let scope = ItemScope::new(&targeted);
                    delta.removed.extend(
                        self.baseline
                            .iter()
                            .filter(|(reference, _)| {
                                !retained.contains(*reference)
                                    && self.matches_scope(reference, &scope)
                            })
                            .map(|(reference, _)| reference.clone()),
                    );
                    delta.complete = false;
                    return Ok((delta, None, true));
                }
            }
        }
        let current = self.inventory()?;
        self.source_available = Some(!current.is_empty() || has_sources(&self.source)?);
        if current.is_empty() && !self.source.is_present()? && !self.durable_references.is_empty() {
            return Ok((ScanDelta::default(), None, true));
        }
        let changed: Vec<_> = current
            .iter()
            .filter(|item| self.fingerprints.file(&item.key) != Some(item.fingerprint.as_str()))
            .collect();
        if changed.len() > BATCH_SIZE
            || (changed.len() > 1
                && changed.iter().map(|item| item.bytes).sum::<u64>() > 16 * 1024 * 1024)
        {
            return self.page_with_items(None, None, true, Some(current));
        }
        let (mut delta, mut retained, _) = self.read_page(&current, false, true)?;
        retained.extend(
            delta
                .upserts
                .iter()
                .map(|session| session.head.reference.clone()),
        );
        delta
            .removed
            .extend(self.durable_references.difference(&retained).cloned());
        let present: HashSet<_> = current.iter().map(|item| item.key.as_str()).collect();
        if self.fingerprints.retain_files(|key| present.contains(key)) {
            self.source_state_dirty = true;
        }
        Ok((delta, None, true))
    }
    fn read_page(
        &mut self,
        selected: &[Item],
        limit_changes: bool,
        promote_changed: bool,
    ) -> Result<(ScanDelta, HashSet<crate::model::SessionReference>, usize)> {
        let mut reused = HashSet::new();
        let mut changed = Vec::new();
        let mut bytes = 0_u64;
        let mut consumed = 0;
        let use_baseline_only =
            !self.previous_complete && !self.baseline.is_empty() && self.identities_verified;
        if use_baseline_only {
            let selected_paths: Option<HashSet<&std::path::Path>> = (selected.len() <= BATCH_SIZE)
                .then(|| {
                    selected
                        .iter()
                        .filter_map(|item| item.path.as_deref())
                        .collect()
                });
            let mut by_source: HashMap<&std::path::Path, Vec<&crate::model::SessionReference>> =
                HashMap::new();
            if selected_paths.as_ref().map_or_else(
                || selected.iter().any(|item| item.path.is_some()),
                |paths| !paths.is_empty(),
            ) {
                for (reference, (_, source)) in &self.baseline {
                    if let Some(source) = source
                        && selected_paths
                            .as_ref()
                            .is_none_or(|paths| paths.contains(source.as_path()))
                    {
                        by_source
                            .entry(source.as_path())
                            .or_default()
                            .push(reference);
                    }
                }
            }
            let mut by_key: HashMap<&str, Vec<&crate::model::SessionReference>> = HashMap::new();
            if selected.iter().any(|item| item.path.is_none()) {
                for reference in self.baseline.keys() {
                    let mut root_ref = reference;
                    if !matches!(self.source.agent.as_str(), "deepchat" | "dim") {
                        let mut seen = HashSet::new();
                        while seen.insert(root_ref) {
                            let Some((Some(parent), _)) = self.baseline.get(root_ref) else {
                                break;
                            };
                            if !self.baseline.contains_key(parent) {
                                break;
                            }
                            root_ref = parent;
                        }
                    }
                    by_key
                        .entry(root_ref.session_id.as_str())
                        .or_default()
                        .push(reference);
                }
            }
            for item in selected {
                let refs = match &item.path {
                    Some(path) => by_source.get(path.as_path()),
                    None => by_key.get(item.key.as_str()),
                };
                let current = (refs.is_some() || self.fingerprints.is_empty_source(&item.key))
                    && self.fingerprints.file(&item.key) == Some(item.fingerprint.as_str());
                if current {
                    reused.extend(
                        refs.into_iter()
                            .flatten()
                            .map(|reference| (*reference).clone()),
                    );
                } else {
                    if limit_changes
                        && !changed.is_empty()
                        && (changed.len() >= BATCH_SIZE
                            || bytes.saturating_add(item.bytes) > 16 * 1024 * 1024)
                    {
                        break;
                    }
                    bytes = bytes.saturating_add(item.bytes);
                    changed.push(item.clone());
                }
                consumed += 1;
            }
        } else {
            let mut by_source: HashMap<_, Vec<_>> = HashMap::new();
            for record in &self.previous {
                by_source.entry(&record.source).or_default().push(record);
            }
            let mut by_key: HashMap<_, Vec<_>> = HashMap::new();
            if selected.iter().any(|item| item.path.is_none()) {
                for record in &self.previous {
                    let mut reference = &record.head.reference;
                    if !matches!(self.source.agent.as_str(), "deepchat" | "dim") {
                        let mut seen = HashSet::new();
                        while seen.insert(reference) {
                            let Some((Some(parent), _)) = self.baseline.get(reference) else {
                                break;
                            };
                            if !self.baseline.contains_key(parent) {
                                break;
                            }
                            reference = parent;
                        }
                    }
                    by_key
                        .entry(&reference.session_id)
                        .or_default()
                        .push(record);
                }
            }
            for item in selected {
                let records = match &item.path {
                    Some(path) => by_source.get(path),
                    None => by_key.get(&item.key),
                };
                let current = (records.is_some() || self.fingerprints.is_empty_source(&item.key))
                    && self.fingerprints.file(&item.key) == Some(item.fingerprint.as_str())
                    && records
                        .into_iter()
                        .flatten()
                        .all(|record| record_identity_current(record));
                if current {
                    reused.extend(
                        records
                            .into_iter()
                            .flatten()
                            .map(|record| record.head.reference.clone()),
                    );
                } else {
                    if limit_changes
                        && !changed.is_empty()
                        && (changed.len() >= BATCH_SIZE
                            || bytes.saturating_add(item.bytes) > 16 * 1024 * 1024)
                    {
                        break;
                    }
                    bytes = bytes.saturating_add(item.bytes);
                    changed.push(item.clone());
                }
                consumed += 1;
            }
        }
        if self.source.is_database_source() {
            let available = has_sources(&self.source)?;
            self.source_available = Some(available);
            if !available {
                return Ok((ScanDelta::default(), reused, consumed));
            }
        }
        if !changed.is_empty() && use_baseline_only {
            self.load_previous_for_items(&changed)?;
        }
        let delta = self.read_selected(&changed)?;
        if self.source.is_database_source() && self.source_available == Some(false) {
            return Ok((ScanDelta::default(), reused, consumed));
        }
        for item in &changed {
            if delta.upserts.iter().any(|session| match &item.path {
                Some(path) => path == &session.source,
                None => session.head.reference.session_id == item.key,
            }) {
                if self.fingerprints.remove_empty(&item.key) {
                    self.source_state_dirty = true;
                }
            } else if self.fingerprints.add_empty(item.key.clone()) {
                self.source_state_dirty = true;
            }
            let fingerprint = if item.path.is_none() {
                self.fingerprints
                    .database(&item.key)
                    .map(str::to_owned)
                    .unwrap_or_else(|| item.fingerprint.clone())
            } else {
                item.fingerprint.clone()
            };
            if self.fingerprints.set_file(item.key.clone(), fingerprint) {
                self.source_state_dirty = true;
                if cfg!(target_os = "macos")
                    && promote_changed
                    && matches!(
                        self.source.agent.as_str(),
                        "antigravity" | "antigravity-cli" | "pi-roam"
                    )
                    && let Some(path) = &item.path
                {
                    self.hot_paths.push(path.clone());
                }
            }
        }
        Ok((delta, reused, consumed))
    }
    fn read_selected(&mut self, selected: &[Item]) -> Result<ScanDelta> {
        if selected.is_empty() {
            return Ok(ScanDelta::default());
        }
        let ids: HashSet<_> = selected.iter().map(|item| item.key.clone()).collect();
        let root = &self.source.scan_path;
        let upserts = match self.source.agent.as_str() {
            "opencode" | "zcode" => {
                let path = if self.source.agent == "opencode" {
                    root.clone()
                } else {
                    root.join("cli/db/db.sqlite")
                };
                let mut snapshot = agents::opencode::scan_selected_snapshot(
                    &path,
                    &self.source.agent,
                    self.source.agent == "opencode",
                    &self.pricing,
                    &ids,
                    self.opencode.as_ref(),
                )?;
                if !snapshot.present {
                    self.source_available = Some(false);
                    return Ok(ScanDelta::default());
                }
                self.source_available = Some(true);
                let upserts = std::mem::take(&mut snapshot.upserts);
                snapshot.release_bodies();
                self.opencode = Some(snapshot);
                upserts
            }
            "cursor" | "deepchat" | "cherrystudio" | "minimax-code" | "dim" => {
                let (upserts, fingerprints) = match self.source.agent.as_str() {
                    "cursor" => {
                        let keys = selected
                            .iter()
                            .map(|item| {
                                (
                                    item.key.clone(),
                                    item.cursor_composer_key
                                        .clone()
                                        .expect("Cursor inventory lookup key"),
                                )
                            })
                            .collect();
                        agents::cursor::scan_page(root, &self.pricing, &keys)?
                    }
                    "deepchat" => agents::deepchat::scan_page(root, &self.pricing, &ids)?,
                    "cherrystudio" => agents::cherrystudio::scan_page(root, &self.pricing, &ids)?,
                    "dim" => agents::dim::scan_page(root, &self.pricing, &ids)?,
                    _ => agents::minimax_code::scan_page(root, &self.pricing, &ids)?,
                };
                for (id, hash) in fingerprints {
                    if self.fingerprints.set_database(id, hash) {
                        self.source_state_dirty = true;
                    }
                }
                upserts
            }
            _ => {
                let paths: Vec<_> = selected
                    .iter()
                    .filter_map(|item| item.path.clone())
                    .collect();
                return self.read(Some(&paths));
            }
        };
        Ok(ScanDelta {
            upserts,
            ..Default::default()
        })
    }
    fn load_previous_for_items(&mut self, items: &[Item]) -> Result<()> {
        if self.source.is_database_source() || !self.cache_path.is_file() {
            return Ok(());
        }
        let changed_paths: HashSet<&std::path::Path> = items
            .iter()
            .filter_map(|item| item.path.as_deref())
            .collect();
        if changed_paths.is_empty() {
            return Ok(());
        }
        let mut refs: HashSet<crate::model::SessionReference> = HashSet::new();
        let mut related_ids: HashSet<String> = HashSet::new();
        for (reference, (parent, source)) in &self.baseline {
            if source
                .as_deref()
                .is_some_and(|path| changed_paths.contains(path))
            {
                refs.insert(reference.clone());
                related_ids.insert(reference.session_id.clone());
                if let Some(parent) = parent {
                    related_ids.insert(parent.session_id.clone());
                }
            }
        }
        if matches!(
            self.source.agent.as_str(),
            "claudecode" | "qoder" | "qoder-cn" | "codex" | "grok"
        ) && !related_ids.is_empty()
        {
            for (reference, (parent, _)) in &self.baseline {
                if related_ids.contains(&reference.session_id)
                    || parent
                        .as_ref()
                        .is_some_and(|p| related_ids.contains(&p.session_id))
                {
                    refs.insert(reference.clone());
                }
            }
        }
        let refs: Vec<_> = refs.into_iter().collect();
        self.load_previous_for_references(&refs)
    }

    fn load_previous_for_references(
        &mut self,
        references: &[crate::model::SessionReference],
    ) -> Result<()> {
        if references.is_empty() || !self.cache_path.is_file() {
            return Ok(());
        }
        if self.worker {
            let needed: HashSet<&crate::model::SessionReference> = references.iter().collect();
            let ids: Vec<&str> = references
                .iter()
                .filter(|reference| reference.agent_name == self.source.agent)
                .map(|reference| reference.session_id.as_str())
                .collect();
            let sessions = crate::sync::WorkerStore::open_read_only(&self.cache_path)?
                .load_sessions_by_ids(&self.source.agent, &ids)?;
            for record in sessions {
                if needed.contains(&record.head.reference) {
                    self.previous_identities.insert(
                        record.head.reference.clone(),
                        (
                            record.head.project_identity.clone(),
                            record.head.project_identity_input_signature.clone(),
                        ),
                    );
                    self.previous.push(record);
                }
            }
            return Ok(());
        }
        let cache = Cache::open_read_only(&self.cache_path)?;
        for reference in references {
            let Some((_, Some(source))) = self.baseline.get(reference) else {
                continue;
            };
            let lookup = crate::model::SessionReference {
                source_node_id: self.source_node_id.clone(),
                agent_name: reference.agent_name.clone(),
                session_id: reference.session_id.clone(),
            };
            let Some(mut head) = cache.head(&lookup)? else {
                continue;
            };
            let attachments = if head.reference.agent_name == "dsh" {
                cache
                    .detail(head.clone())?
                    .map(|detail| {
                        agents::dsh::AttachmentReferences::from_messages(&detail.messages)
                    })
                    .unwrap_or_default()
            } else {
                Default::default()
            };
            head.set_source_node(crate::model::LOCAL_SOURCE_NODE_ID);
            self.previous_identities.insert(
                head.reference.clone(),
                (
                    head.project_identity.clone(),
                    head.project_identity_input_signature.clone(),
                ),
            );
            self.previous.push(SessionRecord {
                head,
                source: source.clone(),
                attachments,
            });
        }
        Ok(())
    }

    fn load_previous_identities_for_references(
        &mut self,
        references: &[crate::model::SessionReference],
    ) -> Result<()> {
        if references.is_empty() || !self.cache_path.is_file() {
            return Ok(());
        }
        if self.worker {
            let needed: HashSet<&crate::model::SessionReference> = references.iter().collect();
            let ids: Vec<&str> = references
                .iter()
                .filter(|reference| reference.agent_name == self.source.agent)
                .map(|reference| reference.session_id.as_str())
                .collect();
            let sessions = crate::sync::WorkerStore::open_read_only(&self.cache_path)?
                .load_sessions_by_ids(&self.source.agent, &ids)?;
            for record in sessions {
                if needed.contains(&record.head.reference) {
                    self.previous_identities.insert(
                        record.head.reference.clone(),
                        (
                            record.head.project_identity.clone(),
                            record.head.project_identity_input_signature.clone(),
                        ),
                    );
                }
            }
            return Ok(());
        }
        let cache = Cache::open_read_only(&self.cache_path)?;
        for reference in references {
            let lookup = crate::model::SessionReference {
                source_node_id: self.source_node_id.clone(),
                agent_name: reference.agent_name.clone(),
                session_id: reference.session_id.clone(),
            };
            let Some(mut head) = cache.head(&lookup)? else {
                continue;
            };
            head.set_source_node(crate::model::LOCAL_SOURCE_NODE_ID);
            self.previous_identities.insert(
                head.reference.clone(),
                (
                    head.project_identity.clone(),
                    head.project_identity_input_signature.clone(),
                ),
            );
        }
        Ok(())
    }

    fn restore(&mut self) -> Result<()> {
        #[cfg(test)]
        {
            self.restore_count += 1;
        }
        self.previous.clear();
        self.previous_complete = true;
        self.previous_identities.clear();
        self.durable_references.clear();
        self.retained_worker_sessions = false;
        self.baseline.clear();
        self.identities_verified = false;
        self.fingerprints.discard_and_mark_reset();
        self.persisted_database_stamp = None;
        self.backfill_database_stamp = None;
        self.history_complete = false;
        self.price_dependencies = Some(HashMap::new());
        self.source_state_dirty = true;
        if !self.cache_path.exists() {
            self.antigravity_summaries.clear();
            return Ok(());
        }
        if self.worker {
            let baseline = crate::sync::WorkerStore::open_read_only(&self.cache_path)?
                .baseline(&self.source.agent)?;
            self.restore_source_state(
                baseline.state.as_ref(),
                Some(baseline.fingerprints),
                baseline.complete,
            );
            self.retained_worker_sessions = !baseline.sessions.is_empty();
            for record in baseline.sessions {
                self.durable_references
                    .insert(record.head.reference.clone());
                self.previous_identities.insert(
                    record.head.reference.clone(),
                    (
                        record.head.project_identity.clone(),
                        record.head.project_identity_input_signature.clone(),
                    ),
                );
                self.baseline.insert(
                    record.head.reference.clone(),
                    (
                        record.head.parent_reference.clone(),
                        Some(record.source.clone()),
                    ),
                );
                self.previous.push(record);
            }
            return Ok(());
        }
        let cache = Cache::open_read_only(&self.cache_path)?;
        let saved: Option<String> = cache
            .connection()
            .query_row(
                "SELECT value FROM cache_meta WHERE key=?1",
                [format!("rust_source_state:{}", self.source.agent)],
                |row| row.get(0),
            )
            .optional()?;
        let state = saved.and_then(|value| serde_json::from_str::<serde_json::Value>(&value).ok());
        let pricing_changed = state.as_ref().is_some_and(|state| {
            state["generation"].as_u64() != Some(self.pricing.generation())
                && !serde_json::from_value::<PriceDependencies>(state["priceDependencies"].clone())
                    .is_ok_and(|dependencies| self.pricing.matches_dependencies(&dependencies))
        });
        let complete = cache.connection().query_row(
            "SELECT EXISTS(SELECT 1 FROM cache_initialization WHERE agent_name=?)",
            [&self.source.agent],
            |row| row.get(0),
        )?;
        let table_fingerprints = if self.source_state_matches(state.as_ref()) {
            Some(source_fingerprints::load(
                cache.connection(),
                "source_fingerprints",
                "agent_name",
                &self.source.agent,
            )?)
        } else {
            None
        };
        self.restore_source_state(state.as_ref(), table_fingerprints, complete);
        if pricing_changed {
            self.persisted_database_stamp = None;
            self.backfill_database_stamp = None;
        }

        let restore_rows: Vec<(crate::model::SessionHead, Option<String>, bool)> =
            if pricing_changed {
                cache.source_agent_restore_rows(&self.source_node_id, &self.source.agent)?
            } else {
                // Skip meta_json overflow pages / json_extract when pricing has not changed.
                let heads =
                    cache.source_agent_snapshot(&self.source_node_id, &self.source.agent)?;
                let mut query = cache.connection().prepare(
                    "SELECT session_id, source_path FROM sessions \
                     WHERE publication_id IS NULL AND source_node_id=? AND agent_name=? \
                       AND source_path IS NOT NULL",
                )?;
                let mut source_paths: HashMap<String, String> = query
                    .query_map([&self.source_node_id, &self.source.agent], |row| {
                        Ok((row.get(0)?, row.get(1)?))
                    })?
                    .collect::<rusqlite::Result<_>>()?;
                heads
                    .into_iter()
                    .map(|head| {
                        let source = source_paths.remove(&head.reference.session_id);
                        (head, source, false)
                    })
                    .collect()
            };

        for (mut head, source, has_cost_inputs) in restore_rows {
            let attachments = if head.reference.agent_name == "dsh" {
                cache
                    .detail(head.clone())?
                    .map(|detail| {
                        agents::dsh::AttachmentReferences::from_messages(&detail.messages)
                    })
                    .unwrap_or_default()
            } else {
                Default::default()
            };
            head.set_source_node(crate::model::LOCAL_SOURCE_NODE_ID);
            self.durable_references.insert(head.reference.clone());
            self.previous_identities.insert(
                head.reference.clone(),
                (
                    head.project_identity.clone(),
                    head.project_identity_input_signature.clone(),
                ),
            );
            if pricing_changed && !has_cost_inputs {
                let mut removed = self.fingerprints.remove_file(&head.reference.session_id);
                removed |= self
                    .fingerprints
                    .remove_database(&head.reference.session_id);
                if let Some(source) = &source {
                    removed |= self.fingerprints.remove_file(source);
                }
                if removed {
                    self.source_state_dirty = true;
                }
            }
            self.baseline.insert(
                head.reference.clone(),
                (
                    head.parent_reference.clone(),
                    source.as_ref().map(PathBuf::from),
                ),
            );
            if let Some(source) = source {
                self.previous.push(SessionRecord {
                    head,
                    source: source.into(),
                    attachments,
                });
            }
        }
        Ok(())
    }
    fn source_state_matches(&self, state: Option<&serde_json::Value>) -> bool {
        state.is_some_and(|state| {
            state["sourceNodeId"]
                .as_str()
                .unwrap_or(crate::model::LOCAL_SOURCE_NODE_ID)
                == self.source_node_id
                && state["version"] == 1
                && state["parserVersion"].as_str()
                    == Some(agents::parser_version(&self.source.agent))
                && state["root"].as_str() == self.source.scan_path.to_str()
                && state["antigravityProfiles"].as_str()
                    == self
                        .source
                        .antigravity_profiles
                        .as_deref()
                        .and_then(|path| path.to_str())
                && serde_json::from_value::<Option<super::ClaudeRoots>>(
                    state["claudeRoots"].clone(),
                )
                .ok()
                    == Some(self.source.claude_roots.clone())
        })
    }
    fn restore_source_state(
        &mut self,
        state: Option<&serde_json::Value>,
        table_fingerprints: Option<SourceFingerprints>,
        complete: bool,
    ) {
        if let Some(state) = state
            && self.source_state_matches(Some(state))
        {
            self.price_dependencies =
                serde_json::from_value(state["priceDependencies"].clone()).ok();
            self.history_complete = state["historyComplete"].as_bool().unwrap_or(complete);
            let mut merged = source_fingerprints::parse_inline_fields(state);
            if let Some(persisted) = table_fingerprints {
                merged.merge_from(persisted);
            }
            self.fingerprints.reset_from_persisted(merged);
            self.persisted_database_stamp = state["databaseStamp"]
                .as_str()
                .filter(|stamp| {
                    self.history_complete && self.source.is_database_source() && !stamp.is_empty()
                })
                .map(str::to_owned);
            if state["generation"].as_u64() == Some(self.pricing.generation())
                && self.history_complete
            {
                self.source_state_dirty = false;
            }
        } else {
            self.antigravity_summaries.clear();
        }
    }

    fn full(&self) -> Result<ScanDelta> {
        let cached_sources = agents::jsonl::CachedSources {
            paths: self
                .baseline
                .values()
                .filter_map(|(_, source)| source.as_deref())
                .collect(),
            damaged: None,
        };
        let result = scan_source_raw(&self.source, &self.pricing, &cached_sources)?;
        if !result.available && (!self.previous.is_empty() || !self.durable_references.is_empty()) {
            return Ok(ScanDelta::default());
        }
        Ok(ScanDelta {
            upserts: result.sessions,
            removed: vec![],
            complete: true,
        })
    }
    fn read(&mut self, paths: Option<&[PathBuf]>) -> Result<ScanDelta> {
        let root = &self.source.scan_path;
        let pricing = &self.pricing;
        match self.source.agent.as_str() {
            "droid" if paths.is_some() => {
                let paths = paths.unwrap();
                let upserts = agents::droid::scan_paths(&self.source.data_root, pricing, paths)?;
                Ok(selected_delta(upserts, &self.previous, |session| {
                    paths.contains(&session.source)
                }))
            }
            "opencode" | "zcode" => {
                if !has_sources(&self.source)?
                    && (!self.previous.is_empty() || !self.durable_references.is_empty())
                {
                    return Ok(ScanDelta::default());
                }
                let path = if self.source.agent == "opencode" {
                    root.clone()
                } else {
                    root.join("cli/db/db.sqlite")
                };
                let mut snapshot = agents::opencode::refresh_database(
                    &path,
                    &self.source.agent,
                    self.source.agent == "opencode",
                    pricing,
                    self.opencode.as_ref(),
                )?;
                if !snapshot.present {
                    self.source_available = Some(false);
                    return Ok(ScanDelta::default());
                }
                self.source_available = Some(true);
                let present: HashSet<_> = snapshot
                    .sessions
                    .iter()
                    .map(|session| &session.head.reference)
                    .collect();
                let mut removed = std::mem::take(&mut snapshot.removed);
                removed.extend(
                    self.durable_references
                        .iter()
                        .filter(|reference| !present.contains(*reference))
                        .cloned(),
                );
                let delta = ScanDelta {
                    upserts: std::mem::take(&mut snapshot.upserts),
                    removed,
                    complete: false,
                };
                snapshot.release_bodies();
                self.opencode = Some(snapshot);
                Ok(delta)
            }
            "cursor" | "deepchat" | "cherrystudio" | "minimax-code" | "dim" => self.desktop(),
            "kimi" if paths.is_some() => agents::kimi::scan_changed(
                root,
                &self.source.data_root,
                pricing,
                paths.unwrap(),
                &self.previous,
            ),
            "kimi-code" if paths.is_some() => {
                agents::kimi_code::scan_changed(root, pricing, paths.unwrap(), &self.previous)
            }
            "grok" if paths.is_some() => agents::grok::scan_changed_with_baseline(
                root,
                pricing,
                paths.unwrap(),
                &self.previous,
                Some(&self.baseline),
            ),
            "antigravity" | "antigravity-cli" if paths.is_some() => {
                let paths = paths.unwrap();
                let upserts = agents::antigravity::scan_paths(pricing, paths, &self.source.agent)?;
                Ok(selected_delta(upserts, &self.previous, |session| {
                    paths.contains(&session.source)
                }))
            }
            "gemini-cli" if paths.is_some() => {
                agents::gemini_cli::scan_changed(root, pricing, paths.unwrap(), &self.previous)
            }
            "codex" if paths.is_some() => agents::codex::scan_changed(
                &self.source.data_root,
                pricing,
                paths.unwrap(),
                &self.previous,
                &mut self.codex,
            ),
            "claudecode" | "qoder" | "qoder-cn" if paths.is_some() => {
                let paths = paths.unwrap();
                let mut merged = ScanDelta::default();
                let mut removed = HashSet::new();
                for scan_root in self.source.scan_roots()? {
                    let delta = agents::claudecode::scan_changed_as(
                        &scan_root,
                        &self.source.agent,
                        pricing,
                        paths,
                        &self.previous,
                        &mut self.claude,
                    )?;
                    merged.upserts.extend(delta.upserts);
                    removed.extend(delta.removed);
                }
                merged.removed = removed.into_iter().collect();
                merged
                    .removed
                    .sort_by(|a, b| a.session_id.cmp(&b.session_id));
                Ok(merged)
            }
            "pi" if paths.is_some() => {
                agents::pi::scan_changed(root, pricing, paths.unwrap(), &self.previous)
            }
            "pi-roam" if paths.is_some() => {
                let paths = paths.unwrap();
                let upserts = agents::pi_roam::scan_paths(pricing, paths)?;
                Ok(selected_delta(upserts, &self.previous, |session| {
                    paths.contains(&session.source)
                }))
            }
            "omp" if paths.is_some() => {
                agents::omp::scan_changed(root, pricing, paths.unwrap(), &self.previous)
            }
            "dsh" if paths.is_some() => {
                agents::dsh::scan_changed(root, pricing, paths.unwrap(), &self.previous)
            }
            _ => self.full(),
        }
    }
    fn desktop(&mut self) -> Result<ScanDelta> {
        self.desktop_selected(None)
    }
    fn desktop_selected(&mut self, eligible: Option<&HashSet<String>>) -> Result<ScanDelta> {
        if !has_sources(&self.source)? {
            if self.previous.is_empty() && self.durable_references.is_empty() {
                return Ok(ScanDelta {
                    complete: true,
                    ..Default::default()
                });
            }
            return Ok(ScanDelta::default());
        }
        let root = &self.source.scan_path;
        let mut cursor_keys = HashMap::new();
        let current = match self.source.agent.as_str() {
            "cursor" => agents::cursor::enumerate_session_keys(root)?
                .into_iter()
                .map(|key| {
                    cursor_keys.insert(key.id.clone(), key.composer_key);
                    (key.id, key.fingerprint)
                })
                .collect(),
            "deepchat" => agents::deepchat::fingerprints(root)?,
            "cherrystudio" => agents::cherrystudio::fingerprints(root)?,
            "dim" => agents::dim::fingerprints(root)?,
            _ => agents::minimax_code::fingerprints(root)?,
        };
        let changed: HashSet<_> = current
            .iter()
            .filter(|(id, hash)| {
                eligible.is_none_or(|eligible| eligible.contains(*id))
                    && self.fingerprints.database(id) != Some(hash.as_str())
            })
            .map(|(id, _)| id.clone())
            .collect();
        let mut removed: Vec<_> = self
            .baseline
            .keys()
            .filter(|reference| {
                eligible.is_none_or(|eligible| eligible.contains(&reference.session_id))
                    && !current.contains_key(&reference.session_id)
            })
            .cloned()
            .collect();
        let upserts = if changed.is_empty() {
            Vec::new()
        } else {
            match self.source.agent.as_str() {
                "cursor" => {
                    cursor_keys.retain(|id, _| changed.contains(id));
                    agents::cursor::scan_page(root, &self.pricing, &cursor_keys)?.0
                }
                "deepchat" => agents::deepchat::scan_selected(root, &self.pricing, &changed)?,
                "cherrystudio" => {
                    agents::cherrystudio::scan_selected(root, &self.pricing, &changed)?
                }
                "dim" => agents::dim::scan_selected(root, &self.pricing, &changed)?,
                _ => agents::minimax_code::scan_selected(root, &self.pricing, &changed)?,
            }
        };
        let retained: HashSet<_> = upserts
            .iter()
            .map(|session| session.head.reference.clone())
            .collect();
        removed.extend(
            self.baseline
                .keys()
                .filter(|reference| {
                    changed.contains(&reference.session_id) && !retained.contains(*reference)
                })
                .cloned(),
        );
        for id in &changed {
            if upserts
                .iter()
                .any(|session| session.head.reference.session_id == *id)
            {
                if self.fingerprints.remove_empty(id) {
                    self.source_state_dirty = true;
                }
            } else if self.fingerprints.add_empty(id.clone()) {
                self.source_state_dirty = true;
            }
        }
        if let Some(eligible) = eligible {
            for id in eligible {
                if let Some(hash) = current.get(id) {
                    if self.fingerprints.set_database(id.clone(), hash.clone()) {
                        self.source_state_dirty = true;
                    }
                    if self.fingerprints.set_file(id.clone(), hash.clone()) {
                        self.source_state_dirty = true;
                    }
                } else {
                    let mut removed = self.fingerprints.remove_database(id);
                    removed |= self.fingerprints.remove_file(id);
                    removed |= self.fingerprints.remove_empty(id);
                    if removed {
                        self.source_state_dirty = true;
                    }
                }
            }
        } else {
            if self.fingerprints.replace_all_desktop(&current) {
                self.source_state_dirty = true;
            }
            if self.fingerprints.retain_empty_in_files() {
                self.source_state_dirty = true;
            }
        }
        Ok(ScanDelta {
            upserts,
            removed,
            complete: false,
        })
    }
}
fn record_identity_current(record: &SessionRecord) -> bool {
    let projection = crate::projects::compute_identity_projection_with_context(
        &record.head.directory,
        &record.head.recorded_git_remotes,
        Some((
            &record.head.project_identity,
            record.head.project_identity_input_signature.as_deref(),
        )),
    );
    projection.identity == record.head.project_identity
        && record.head.project_identity_input_signature.as_ref()
            == Some(&projection.input_signature)
        && record.head.project_identity_resolver_revision.as_ref()
            == Some(&projection.resolver_revision)
}
fn selected_delta(
    upserts: Vec<ParsedSession>,
    previous: &[SessionRecord],
    affected: impl Fn(&SessionRecord) -> bool,
) -> ScanDelta {
    let refs: HashSet<_> = upserts
        .iter()
        .map(|session| session.head.reference.clone())
        .collect();
    let removed = previous
        .iter()
        .filter(|session| affected(session) && !refs.contains(&session.head.reference))
        .map(|session| session.head.reference.clone())
        .collect();
    ScanDelta {
        upserts,
        removed,
        complete: false,
    }
}

#[cfg(test)]
mod restore_memory_tests {
    use super::*;

    #[test]
    fn live_edit_after_backfill_does_not_rerun_restore_or_pin_session_heads() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("claude");
        let project = root.join("projects/-work-mem");
        std::fs::create_dir_all(&project).unwrap();
        let write_claude = |id: &str, text: &str| {
            let path = project.join(format!("{id}.jsonl"));
            std::fs::write(
                &path,
                format!(
                    "{}\n",
                    serde_json::json!({
                        "type": "user",
                        "uuid": format!("{id}-u1"),
                        "timestamp": "2026-10-01T00:00:00.000Z",
                        "cwd": "/work/mem",
                        "sessionId": id,
                        "message": { "role": "user", "content": text }
                    })
                ),
            )
            .unwrap();
            path
        };

        let mut paths = Vec::new();
        for i in 0..10 {
            paths.push(write_claude(
                &format!("sess-{i:02}"),
                &format!("prompt {i}"),
            ));
        }
        let source = AgentSource {
            antigravity_profiles: None,
            claude_roots: None,
            agent: "claudecode".into(),
            data_root: root,
            scan_path: project.parent().unwrap().to_path_buf(),
        };
        let db = temp.path().join("cache.db");
        let pricing = Arc::new(Pricing::bundled());
        let mut cache = Cache::open(Some(&db)).unwrap();
        let mut scanner = AgentScanner::new(source.clone(), db.clone(), pricing);

        let mut initial = scanner.refresh(None).unwrap();
        assert!(initial.complete);
        assert_eq!(initial.sessions.len(), 10);
        assert_eq!(scanner.restore_count, 1);
        assert!(
            scanner.previous.is_empty(),
            "startup backfill must release SessionHeads after completion"
        );
        assert!(scanner.previous_identities.is_empty());
        assert_eq!(scanner.baseline.len(), 10);
        cache
            .apply_checkpoint(
                &mut initial.sessions,
                &initial.removed,
                "claudecode",
                &initial.checkpoint,
                initial.complete,
            )
            .unwrap();
        initial.on_reject.take();

        // Live targeted edit must NOT call restore() again and must NOT retain SessionHeads.
        write_claude("sess-00", "updated prompt 0");
        let mut live = scanner.refresh(Some(&paths[..1])).unwrap();
        assert!(live.complete);
        assert_eq!(live.sessions.len(), 1);
        assert_eq!(live.sessions[0].head.title, "updated prompt 0");
        assert!(live.removed.is_empty());
        assert_eq!(
            scanner.restore_count, 1,
            "targeted live edit must not trigger a second full restore()"
        );
        assert!(
            scanner.previous.is_empty(),
            "targeted live edit must not permanently retain SessionHeads"
        );
        assert!(scanner.previous_identities.is_empty());
        cache
            .apply_checkpoint(
                &mut live.sessions,
                &live.removed,
                "claudecode",
                &live.checkpoint,
                live.complete,
            )
            .unwrap();
        live.on_reject.take();

        // Live deletion also works without full restore() or SessionHead retention.
        std::fs::remove_file(&paths[1]).unwrap();
        let mut deleted = scanner.refresh(Some(&paths[1..2])).unwrap();
        assert!(deleted.complete);
        assert!(deleted.sessions.is_empty());
        assert_eq!(deleted.removed.len(), 1);
        assert_eq!(deleted.removed[0].session_id, "sess-01");
        assert_eq!(scanner.restore_count, 1);
        assert!(scanner.previous.is_empty());
        assert_eq!(scanner.baseline.len(), 9);
        cache
            .apply_checkpoint(
                &mut deleted.sessions,
                &deleted.removed,
                "claudecode",
                &deleted.checkpoint,
                deleted.complete,
            )
            .unwrap();
        deleted.on_reject.take();
        assert_eq!(cache.snapshot().unwrap().len(), 9);
    }

    #[test]
    fn multipage_backfill_after_completion_skips_unchanged_cold_sessions_on_later_pages() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("claude");
        let project = root.join("projects/-work-pages");
        std::fs::create_dir_all(&project).unwrap();
        let write_claude = |id: &str, text: &str| {
            let path = project.join(format!("{id}.jsonl"));
            std::fs::write(
                &path,
                format!(
                    "{}\n",
                    serde_json::json!({
                        "type": "user",
                        "uuid": format!("{id}-u1"),
                        "timestamp": "2026-10-01T00:00:00.000Z",
                        "cwd": "/work/pages",
                        "sessionId": id,
                        "message": { "role": "user", "content": text }
                    })
                ),
            )
            .unwrap();
            path
        };

        let mut paths = Vec::new();
        for i in 0..80 {
            paths.push(write_claude(
                &format!("sess-{i:03}"),
                &format!("initial prompt {i}"),
            ));
        }
        let source = AgentSource {
            antigravity_profiles: None,
            claude_roots: None,
            agent: "claudecode".into(),
            data_root: root,
            scan_path: project.parent().unwrap().to_path_buf(),
        };
        let db = temp.path().join("cache.db");
        let pricing = Arc::new(Pricing::bundled());
        let mut cache = Cache::open(Some(&db)).unwrap();
        let mut scanner = AgentScanner::new(source, db, pricing);

        loop {
            let mut batch = scanner.refresh(None).unwrap();
            let done = batch.complete;
            cache
                .apply_checkpoint(
                    &mut batch.sessions,
                    &batch.removed,
                    "claudecode",
                    &batch.checkpoint,
                    batch.complete,
                )
                .unwrap();
            batch.on_reject.take();
            if done {
                break;
            }
        }
        assert!(scanner.identities_verified);
        assert!(!scanner.previous_complete);
        assert!(scanner.previous.is_empty());

        // Mutate 35 sessions (> BATCH_SIZE=32) so backfill spans at least 2 pages while 45 stay cold.
        for i in 0..35 {
            write_claude(&format!("sess-{i:03}"), &format!("updated prompt {i}"));
        }

        let inv_before = scanner.inventory_count;
        let mut total_reparsed = 0;
        let mut pages = 0;
        let mut dirty_target: Option<PathBuf> = None;
        let mut dirty_triggered = false;
        loop {
            let hint = if pages == 1 && !dirty_triggered {
                dirty_triggered = true;
                let target = dirty_target.clone().unwrap();
                let id = target.file_stem().unwrap().to_str().unwrap().to_owned();
                write_claude(&id, "dirty mid-backfill update");
                Some(vec![target])
            } else {
                None
            };
            let mut batch = scanner.refresh(hint.as_deref()).unwrap();
            if pages == 0 {
                dirty_target = Some(batch.sessions[0].source.clone());
            }
            pages += 1;
            total_reparsed += batch.sessions.len();
            assert!(
                scanner.previous.is_empty(),
                "baseline-only mode must not retain partial previous across pages"
            );
            assert!(scanner.previous_identities.is_empty());
            let done = batch.complete;
            cache
                .apply_checkpoint(
                    &mut batch.sessions,
                    &batch.removed,
                    "claudecode",
                    &batch.checkpoint,
                    batch.complete,
                )
                .unwrap();
            batch.on_reject.take();
            if done {
                break;
            }
        }
        // 35 mutated sessions + 1 mid-backfill dirty re-edit; 0 of the 45 cold sessions reparsed.
        assert_eq!(total_reparsed, 36);
        assert!(pages >= 3);
        // Only one full inventory at backfill start; targeted dirty tick must not re-walk.
        assert_eq!(scanner.inventory_count - inv_before, 1);

        // Escalation from read_live(Some([non-targeted dir])) must not call inventory() twice.
        for i in 35..70 {
            write_claude(&format!("sess-{i:03}"), &format!("escalated prompt {i}"));
        }
        let inv_before_escalation = scanner.inventory_count;
        let mut escalated = scanner
            .refresh(Some(std::slice::from_ref(&project)))
            .unwrap();
        assert!(!escalated.complete);
        assert_eq!(escalated.sessions.len(), BATCH_SIZE);
        assert_eq!(
            scanner.inventory_count - inv_before_escalation,
            1,
            "read_live escalation to page() must reuse its precomputed inventory"
        );
        cache
            .apply_checkpoint(
                &mut escalated.sessions,
                &escalated.removed,
                "claudecode",
                &escalated.checkpoint,
                escalated.complete,
            )
            .unwrap();
        escalated.on_reject.take();
        let mut rest = scanner.refresh(None).unwrap();
        assert!(rest.complete);
        assert_eq!(rest.sessions.len(), 3);
        cache
            .apply_checkpoint(
                &mut rest.sessions,
                &rest.removed,
                "claudecode",
                &rest.checkpoint,
                rest.complete,
            )
            .unwrap();
        rest.on_reject.take();
        assert_eq!(cache.snapshot().unwrap().len(), 80);
    }
}
