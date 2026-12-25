use super::Runtime;
use anyhow::{Context, Result};
use notify::{EventKind, RecursiveMode, Watcher};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};
use tokio::sync::watch;

pub type WatchCallback = dyn Fn(usize, Option<Vec<PathBuf>>) + Send + Sync;

#[derive(Clone, Default)]
pub struct WatchHandle {
    #[cfg(target_os = "macos")]
    touched: Arc<std::sync::Mutex<std::collections::HashSet<PathBuf>>>,
}

impl WatchHandle {
    pub fn promote_paths(&self, paths: impl IntoIterator<Item = PathBuf>) {
        #[cfg(target_os = "macos")]
        if let Ok(mut touched) = self.touched.lock() {
            for path in paths {
                touched.insert(normalize_watch_path(&path));
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = paths;
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WatchRoot {
    pub path: PathBuf,
    pub recursive: bool,
    pub(crate) poll_sqlite: bool,
    pub(crate) max_depth: Option<usize>,
    pub(crate) nested_dir: Option<&'static str>,
}

impl WatchRoot {
    pub fn recursive(path: PathBuf) -> Self {
        Self {
            path,
            recursive: true,
            poll_sqlite: false,
            max_depth: None,
            nested_dir: None,
        }
    }

    pub fn shallow(path: PathBuf) -> Self {
        Self {
            path,
            recursive: false,
            poll_sqlite: false,
            max_depth: Some(1),
            nested_dir: None,
        }
    }

    pub(crate) fn with_sqlite_polling(mut self) -> Self {
        self.poll_sqlite = true;
        self
    }

    pub(crate) fn with_max_depth(mut self, depth: usize) -> Self {
        self.max_depth = Some(depth);
        self
    }

    pub(crate) fn with_nested_dir(mut self, name: &'static str) -> Self {
        self.nested_dir = Some(name);
        self
    }

    pub(crate) fn effective_max_depth(&self) -> usize {
        if !self.recursive {
            1
        } else {
            self.max_depth.unwrap_or(usize::MAX)
        }
    }

    fn matches_suffix(&self, suffix: &Path) -> bool {
        let depth = suffix.components().count();
        if depth > self.effective_max_depth() {
            return false;
        }
        if let Some(allowed) = self.nested_dir
            && depth >= 3
        {
            return suffix
                .components()
                .nth(1)
                .is_some_and(|component| component.as_os_str() == allowed);
        }
        true
    }

    fn matches_dir_suffix(&self, suffix: &Path) -> bool {
        let depth = suffix.components().count();
        if depth == 0 {
            return true;
        }
        if depth >= self.effective_max_depth() {
            return false;
        }
        if let Some(allowed) = self.nested_dir
            && depth >= 2
        {
            return suffix
                .components()
                .nth(1)
                .is_some_and(|component| component.as_os_str() == allowed);
        }
        true
    }
}

#[derive(Clone)]
pub enum WatchRoots {
    Static(Vec<WatchRoot>),
    Dynamic(Arc<dyn Fn() -> Vec<WatchRoot> + Send + Sync>),
}

impl WatchRoots {
    pub fn resolve(&self) -> Vec<WatchRoot> {
        match self {
            Self::Static(roots) => roots.clone(),
            Self::Dynamic(resolver) => resolver(),
        }
    }

    fn is_dynamic(&self) -> bool {
        matches!(self, Self::Dynamic(_))
    }
}

impl Default for WatchRoots {
    fn default() -> Self {
        Self::Static(Vec::new())
    }
}

impl From<Vec<PathBuf>> for WatchRoots {
    fn from(paths: Vec<PathBuf>) -> Self {
        Self::Static(paths.into_iter().map(WatchRoot::recursive).collect())
    }
}

impl Runtime {
    pub(super) fn watch_sources(&self) -> Result<(Duration, Duration)> {
        let weak = Arc::downgrade(&self.inner);
        watch_paths(
            self.inner
                .controls
                .iter()
                .map(|control| control.roots.clone())
                .collect(),
            Arc::new(move |index, paths| {
                if let Some(inner) = weak.upgrade()
                    && !inner.stopped.load(Ordering::Acquire)
                {
                    Self::invalidate(&inner.controls[index], paths, false);
                }
            }),
            self.inner.watch_handle.clone(),
            self.inner.shutdown.subscribe(),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NormalizedWatchRoot {
    root: WatchRoot,
    canonical: PathBuf,
    literal: PathBuf,
    symlink_ancestors: Vec<PathBuf>,
}

impl NormalizedWatchRoot {
    fn new(root: WatchRoot) -> Self {
        let canonical = normalize_watch_path(&root.path);
        let literal = normalize_link_path(&root.path);
        let mut symlink_ancestors = Vec::new();
        let mut ancestor = root.path.parent();
        while let Some(path) = ancestor {
            if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
                symlink_ancestors.push(normalize_link_path(path));
            }
            ancestor = path.parent();
        }
        Self {
            root,
            canonical,
            literal,
            symlink_ancestors,
        }
    }

    fn matches_structural_path(&self, normalized: &Path, literal: &Path) -> bool {
        self.canonical.starts_with(normalized)
            || self.literal.starts_with(literal)
            || self
                .symlink_ancestors
                .iter()
                .any(|ancestor| ancestor == literal)
            || (!self.root.recursive
                && (normalized
                    .strip_prefix(&self.canonical)
                    .is_ok_and(|suffix| suffix.components().count() <= 1)
                    || literal
                        .strip_prefix(&self.literal)
                        .is_ok_and(|suffix| suffix.components().count() <= 1)))
    }

    #[cfg(target_os = "macos")]
    fn matches_content_path(&self, normalized: &Path) -> bool {
        if ["-wal", "-journal"].iter().any(|suffix| {
            normalized.as_os_str()
                == format!("{}{suffix}", self.canonical.to_string_lossy()).as_str()
        }) {
            return true;
        }
        normalized
            .strip_prefix(&self.canonical)
            .is_ok_and(|suffix| self.root.matches_suffix(suffix))
    }
}

#[derive(Default)]
struct PendingReset {
    all: bool,
    roots: std::collections::BTreeSet<PathBuf>,
}

impl PendingReset {
    fn is_empty(&self) -> bool {
        !self.all && self.roots.is_empty()
    }

    fn merge(&mut self, other: Self) {
        if other.all {
            self.all = true;
            self.roots.clear();
        } else if !self.all {
            self.roots.extend(other.roots);
        }
    }
}

fn normalize_watch_roots(roots: Vec<WatchRoot>) -> Vec<NormalizedWatchRoot> {
    roots.into_iter().map(NormalizedWatchRoot::new).collect()
}

/// Reports changes under each source's roots as `(source index, paths)`; `None` asks for a full scan.
pub fn watch_paths(
    sources: Vec<WatchRoots>,
    on_change: Arc<WatchCallback>,
    handle: WatchHandle,
    mut shutdown: watch::Receiver<bool>,
) -> Result<(Duration, Duration)> {
    let started = Instant::now();
    let initial_sources: Vec<Vec<NormalizedWatchRoot>> = sources
        .iter()
        .map(|source| normalize_watch_roots(source.resolve()))
        .collect();
    let initial_roots: Vec<NormalizedWatchRoot> =
        initial_sources.iter().flatten().cloned().collect();
    #[cfg(target_os = "macos")]
    let mut poll_scope = poll_scope_for_sources(&initial_sources);
    let shared_sources = Arc::new(std::sync::Mutex::new(Arc::new(initial_sources)));
    let handler_sources = shared_sources.clone();
    let (reconcile, mut changes) = watch::channel(0_u64);
    let reset_watches = Arc::new(std::sync::Mutex::new(PendingReset::default()));
    let reset_requested = reset_watches.clone();
    #[cfg(target_os = "macos")]
    let touched = handle.touched;
    #[cfg(not(target_os = "macos"))]
    let _ = handle;
    #[cfg(target_os = "macos")]
    let touched_by_events = touched.clone();
    let dispatch_change = on_change.clone();
    let handle_event = move |event: notify::Result<notify::Event>, from_poll: bool| match event {
        Ok(event) if !matches!(event.kind, EventKind::Access(_)) => {
            let rescan = event.need_rescan();
            let non_shm: Vec<PathBuf> = event
                .paths
                .iter()
                .filter(|path| !is_shm(path))
                .cloned()
                .collect();
            if !rescan && !event.paths.is_empty() && non_shm.is_empty() {
                return;
            }
            let normalized_paths: Vec<PathBuf> = non_shm
                .iter()
                .map(|path| normalize_watch_path(path))
                .collect();
            let current = handler_sources
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            #[cfg(target_os = "macos")]
            if !from_poll
                && !normalized_paths.is_empty()
                && matches!(
                    event.kind,
                    EventKind::Create(_) | EventKind::Modify(_) | EventKind::Any
                )
                && let Ok(mut touched) = touched_by_events.lock()
            {
                // Native FSEvents wake cold files inside watched depth bounds so subsequent
                // open-handle appends enter fast polling without retaining out-of-scope caches.
                for path in &normalized_paths {
                    if current
                        .iter()
                        .flatten()
                        .any(|entry| entry.matches_content_path(path))
                    {
                        touched.insert(path.clone());
                    }
                }
            }
            #[cfg(not(target_os = "macos"))]
            let _ = from_poll;
            let literal_paths = (!is_data_or_metadata_modify(event.kind)).then(|| {
                non_shm
                    .iter()
                    .map(|path| normalize_link_path(path))
                    .collect::<Vec<_>>()
            });
            let literal_slice = literal_paths.as_deref().unwrap_or(&[]);
            let reset = affected_reset_roots(&current, &event, &normalized_paths, literal_slice);
            let has_reset = !reset.is_empty();
            if has_reset {
                reset_requested
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .merge(reset);
            }
            if has_reset || needs_reconcile(&current, &event, &normalized_paths, literal_slice) {
                reconcile.send_modify(|revision| *revision = revision.wrapping_add(1));
            }
            dispatch_normalized(
                &current,
                &event,
                &normalized_paths,
                dispatch_change.as_ref(),
            );
        }
        Err(_) => {
            reconcile.send_modify(|revision| *revision = revision.wrapping_add(1));
            let count = handler_sources
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .len();
            for index in 0..count {
                dispatch_change(index, None);
            }
        }
        _ => (),
    };
    let native_handler = handle_event.clone();
    let mut watcher = notify::recommended_watcher(move |event| native_handler(event, false))?;
    let mut watched = std::collections::BTreeMap::new();
    let _ = reconcile_watches(&mut watcher, &initial_roots, &mut watched, true)?;
    let registration = started.elapsed();
    #[cfg(target_os = "macos")]
    let registered_at = std::time::SystemTime::now();
    #[cfg(target_os = "macos")]
    let mut poll_roots = required_watch_targets(&initial_roots);
    #[cfg(target_os = "macos")]
    let mut observed = ObservedState::default();
    #[cfg(target_os = "macos")]
    let mut ticks = 0_u32;
    #[cfg(target_os = "macos")]
    let mut force_full_poll = false;
    #[cfg(target_os = "macos")]
    let mut dirty_poll_roots = std::collections::BTreeSet::<PathBuf>::new();
    #[cfg(target_os = "macos")]
    let mut reconcile_pending = false;
    // Initial macOS metadata_snapshot runs asynchronously inside the spawned task so startup
    // (HTTP bind / Worker connect) is never blocked by walking large source trees.
    let snapshot = Duration::ZERO;
    let mut polling = tokio::time::interval_at(
        tokio::time::Instant::now() + std::time::Duration::from_secs(2),
        std::time::Duration::from_secs(2),
    );
    polling.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    tokio::spawn(async move {
        #[cfg(target_os = "macos")]
        {
            let initial_paths = poll_roots.clone();
            let initial_scope = poll_scope.clone();
            let initial_touched = touched
                .lock()
                .map(|mut touched| std::mem::take(&mut *touched))
                .unwrap_or_default();
            let mut snapshot_task = tokio::task::spawn_blocking(move || {
                let current = metadata_snapshot(&initial_paths);
                let post_register: Vec<PathBuf> = current
                    .iter()
                    .filter(|(_, stamp)| {
                        !stamp.is_dir && stamp.modified.is_some_and(|m| m >= registered_at)
                    })
                    .map(|(path, _)| path.clone())
                    .collect();
                let mut discovered = Vec::new();
                let state = ObservedState::from_snapshot(
                    current,
                    &initial_scope,
                    &std::collections::HashMap::new(),
                    initial_touched
                        .iter()
                        .chain(post_register.iter())
                        .map(PathBuf::as_path),
                    Some(&mut discovered),
                );
                (state, post_register, discovered)
            });
            tokio::select! {
                result = shutdown.changed() => {
                    if result.is_err() || *shutdown.borrow() {
                        return;
                    }
                }
                result = &mut snapshot_task => {
                    if let Ok((state, post_register, discovered)) = result {
                        if !post_register.is_empty() {
                            handle_event(
                                Ok(notify::Event {
                                    kind: EventKind::Modify(notify::event::ModifyKind::Data(
                                        notify::event::DataChange::Any,
                                    )),
                                    paths: post_register,
                                    attrs: Default::default(),
                                }),
                                true,
                            );
                        }
                        if !discovered.is_empty() {
                            handle_event(
                                Ok(notify::Event {
                                    kind: EventKind::Create(notify::event::CreateKind::Any),
                                    paths: discovered,
                                    attrs: Default::default(),
                                }),
                                true,
                            );
                        }
                        observed = state;
                    }
                }
            }
        }
        loop {
            tokio::select! {
                result = shutdown.changed() => if result.is_err() || *shutdown.borrow() { break; },
                _ = polling.tick(), if cfg!(target_os = "macos") => {
                    #[cfg(target_os = "macos")]
                    {
                        if reconcile_pending {
                            let current = (**shared_sources
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner()))
                                .clone();
                            let roots: Vec<NormalizedWatchRoot> =
                                current.iter().flatten().cloned().collect();
                            let retry_handler = handle_event.clone();
                            if let Ok(mut rebuilt) =
                                notify::recommended_watcher(move |event| retry_handler(event, false))
                            {
                                let mut rebuilt_watched = std::collections::BTreeMap::new();
                                if reconcile_watches(&mut rebuilt, &roots, &mut rebuilt_watched, false)
                                    .is_ok()
                                {
                                    watcher = rebuilt;
                                    watched = rebuilt_watched;
                                    reconcile_pending = false;
                                    force_full_poll = true;
                                }
                            }
                        }
                        let paths = poll_roots.clone();
                        let mut state = std::mem::take(&mut observed);
                        let touched = touched.lock().map(|mut touched| std::mem::take(&mut *touched)).unwrap_or_default();
                        let poll_targets = poll_scope.clone();
                        ticks = ticks.wrapping_add(1);
                        let full = std::mem::take(&mut force_full_poll)
                            || ticks.is_multiple_of(FULL_POLL_TICKS)
                            || state.is_empty();
                        let scoped_dirty = if full {
                            dirty_poll_roots.clear();
                            std::collections::BTreeSet::new()
                        } else {
                            std::mem::take(&mut dirty_poll_roots)
                        };
                        let poll_cold_sqlite = ticks.is_multiple_of(COLD_SQLITE_POLL_TICKS);
                        if let Ok((state, events)) = tokio::task::spawn_blocking(move || {
                            let events = if full {
                                let current = metadata_snapshot(&paths);
                                let mut events = snapshot_changes(&state.known, &current);
                                let changed_paths: Vec<PathBuf> = events
                                    .iter()
                                    .filter(|(kind, _)| {
                                        matches!(
                                            kind,
                                            EventKind::Create(_) | EventKind::Modify(_)
                                        )
                                    })
                                    .flat_map(|(_, paths)| paths.iter().cloned())
                                    .collect();
                                let mut discovered = Vec::new();
                                state = ObservedState::from_snapshot(
                                    current,
                                    &poll_targets,
                                    &state.hot_files,
                                    touched
                                        .iter()
                                        .chain(changed_paths.iter())
                                        .map(PathBuf::as_path),
                                    Some(&mut discovered),
                                );
                                if !discovered.is_empty() {
                                    events.push((
                                        EventKind::Create(notify::event::CreateKind::Any),
                                        discovered,
                                    ));
                                }
                                events
                            } else if !scoped_dirty.is_empty() {
                                let scoped_paths: std::collections::BTreeMap<PathBuf, PollTarget> =
                                    paths
                                        .into_iter()
                                        .filter(|(root, _)| {
                                            scoped_dirty.iter().any(|dirty| {
                                                root == dirty
                                                    || root.starts_with(dirty)
                                                    || dirty.starts_with(root)
                                            })
                                        })
                                        .collect();
                                let mut events = refresh_scoped_roots(
                                    &mut state,
                                    &scoped_paths,
                                    &poll_targets,
                                );
                                events.extend(refresh_recent(
                                    &mut state,
                                    touched,
                                    &poll_targets,
                                    poll_cold_sqlite,
                                ));
                                events
                            } else {
                                refresh_recent(&mut state, touched, &poll_targets, poll_cold_sqlite)
                            };
                            (state, events)
                        }).await {
                            for (kind, paths) in events {
                                if !paths.is_empty() {
                                    handle_event(Ok(notify::Event { kind, paths, attrs: Default::default() }), true);
                                }
                            }
                            observed = state;
                        }
                    }
                },
                result = changes.changed() => {
                    if result.is_err() { break; }
                    let mut changed_sources = Vec::new();
                    let mut updated_sources = false;
                    let mut current = (**shared_sources
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()))
                        .clone();
                    for (index, source) in sources.iter().enumerate() {
                        if source.is_dynamic() {
                            let next = normalize_watch_roots(source.resolve());
                            if next != current[index] {
                                changed_sources.push(index);
                                current[index] = next;
                                updated_sources = true;
                            }
                        } else {
                            let mut target_changed = false;
                            for entry in &mut current[index] {
                                let next = NormalizedWatchRoot::new(entry.root.clone());
                                if next != *entry {
                                    if next.canonical != entry.canonical {
                                        target_changed = true;
                                    }
                                    *entry = next;
                                    updated_sources = true;
                                }
                            }
                            if target_changed {
                                changed_sources.push(index);
                            }
                        }
                    }
                    if updated_sources {
                        *shared_sources
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                            Arc::new(current.clone());
                    }
                    let reset = std::mem::take(
                        &mut *reset_watches
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()),
                    );
                    if reset.all {
                        for path in watched.keys() { let _ = watcher.unwatch(path); }
                        watched.clear();
                    } else if !reset.roots.is_empty() {
                        watched.retain(|path, _| {
                            let affected = reset
                                .roots
                                .iter()
                                .any(|target| path == target || path.starts_with(target));
                            if affected {
                                let _ = watcher.unwatch(path);
                                false
                            } else {
                                true
                            }
                        });
                    }
                    let roots: Vec<NormalizedWatchRoot> = current.iter().flatten().cloned().collect();
                    #[cfg(target_os = "macos")]
                    let needs_rebuild = reconcile_pending;
                    #[cfg(not(target_os = "macos"))]
                    let needs_rebuild = false;
                    let expanded = if !needs_rebuild
                        && let Ok(expanded) =
                            reconcile_watches(&mut watcher, &roots, &mut watched, true)
                    {
                        expanded
                    } else {
                        // Rebuild into a fresh watcher when reconciling fails or macOS FSEvents
                        // may be stopped; swap only on success so an exhausted Linux inotify quota
                        // never drops existing watches.
                        let retry_handler = handle_event.clone();
                        let recovered = notify::recommended_watcher(move |event| {
                            retry_handler(event, false)
                        })
                        .ok()
                        .and_then(|mut rebuilt| {
                            let mut rebuilt_watched = std::collections::BTreeMap::new();
                            reconcile_watches(&mut rebuilt, &roots, &mut rebuilt_watched, false)
                                .ok()
                                .map(|_| (rebuilt, rebuilt_watched))
                        });
                        if let Some((rebuilt, rebuilt_watched)) = recovered {
                            watcher = rebuilt;
                            watched = rebuilt_watched;
                            #[cfg(target_os = "macos")]
                            {
                                reconcile_pending = false;
                            }
                        } else {
                            #[cfg(target_os = "macos")]
                            {
                                reconcile_pending = true;
                            }
                        }
                        true
                    };
                    #[cfg(not(target_os = "macos"))]
                    let _ = expanded;
                    #[cfg(target_os = "macos")]
                    {
                        poll_roots = required_watch_targets(&roots);
                        if updated_sources || expanded {
                            poll_scope = poll_scope_for_sources(&current);
                        }
                        if !changed_sources.is_empty() || reset.all || (expanded && reset.roots.is_empty()) {
                            force_full_poll = true;
                        } else if !reset.roots.is_empty() {
                            dirty_poll_roots.extend(reset.roots);
                        }
                    }
                    for index in changed_sources {
                        on_change(index, None);
                    }
                }
            }
        }
    });
    Ok((registration, snapshot))
}

fn affected_reset_roots(
    sources: &[Vec<NormalizedWatchRoot>],
    event: &notify::Event,
    normalized_paths: &[PathBuf],
    literal_paths: &[PathBuf],
) -> PendingReset {
    if !matches!(
        event.kind,
        EventKind::Remove(notify::event::RemoveKind::Folder | notify::event::RemoveKind::Any)
            | EventKind::Modify(notify::event::ModifyKind::Name(_))
    ) {
        return PendingReset::default();
    }
    if event.paths.is_empty() {
        return PendingReset {
            all: true,
            roots: std::collections::BTreeSet::new(),
        };
    }
    if normalized_paths.is_empty() {
        return PendingReset::default();
    }
    let folder_removed = matches!(
        event.kind,
        EventKind::Remove(notify::event::RemoveKind::Folder)
    );
    let mut reset = PendingReset::default();
    for (path, literal) in normalized_paths.iter().zip(literal_paths) {
        let is_dir = folder_removed || path.is_dir();
        for entry in sources.iter().flatten() {
            if entry.matches_structural_path(path, literal) {
                reset.roots.insert(entry.canonical.clone());
                if let Some(parent) = entry.canonical.parent() {
                    reset.roots.insert(parent.to_path_buf());
                }
            } else if is_dir
                && entry.root.recursive
                && let Ok(suffix) = path.strip_prefix(&entry.canonical)
                && entry.root.matches_dir_suffix(suffix)
            {
                reset.roots.insert(entry.canonical.clone());
            }
        }
    }
    reset
}

#[cfg(test)]
fn needs_watch_reset(
    sources: &[Vec<NormalizedWatchRoot>],
    event: &notify::Event,
    normalized_paths: &[PathBuf],
    literal_paths: &[PathBuf],
) -> bool {
    !affected_reset_roots(sources, event, normalized_paths, literal_paths).is_empty()
}

fn needs_reconcile(
    sources: &[Vec<NormalizedWatchRoot>],
    event: &notify::Event,
    normalized_paths: &[PathBuf],
    literal_paths: &[PathBuf],
) -> bool {
    if event.need_rescan() {
        return true;
    }
    if is_data_or_metadata_modify(event.kind) {
        return false;
    }
    if event.paths.is_empty() {
        return true;
    }
    if normalized_paths.is_empty() {
        return false;
    }
    normalized_paths
        .iter()
        .zip(literal_paths)
        .any(|(path, literal)| {
            sources
                .iter()
                .flatten()
                .any(|entry| entry.matches_structural_path(path, literal))
        })
}

fn is_shm(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().ends_with("-shm"))
}

fn is_data_or_metadata_modify(kind: EventKind) -> bool {
    matches!(
        kind,
        EventKind::Modify(
            notify::event::ModifyKind::Data(_) | notify::event::ModifyKind::Metadata(_)
        )
    )
}

#[cfg(test)]
fn normalize_watch_sources(sources: &[Vec<WatchRoot>]) -> Vec<Vec<NormalizedWatchRoot>> {
    sources
        .iter()
        .map(|roots| normalize_watch_roots(roots.clone()))
        .collect()
}

#[cfg(test)]
fn dispatch(
    sources: &[Vec<WatchRoot>],
    event: &notify::Event,
    on_change: &(impl Fn(usize, Option<Vec<PathBuf>>) + ?Sized),
) {
    let normalized_sources = normalize_watch_sources(sources);
    let normalized_paths: Vec<PathBuf> = event
        .paths
        .iter()
        .filter(|path| !is_shm(path))
        .map(|path| normalize_watch_path(path))
        .collect();
    dispatch_normalized(&normalized_sources, event, &normalized_paths, on_change);
}

fn dispatch_normalized(
    sources: &[Vec<NormalizedWatchRoot>],
    event: &notify::Event,
    normalized_paths: &[PathBuf],
    on_change: &(impl Fn(usize, Option<Vec<PathBuf>>) + ?Sized),
) {
    // Dropped events (inotify overflow, FSEvents MustScanSubDirs) arrive as a rescan flag.
    let rescan = event.need_rescan();
    // Directory mtime/metadata updates (on watch roots, direct children, or ancestors) do not
    // carry content changes; create/remove/rename events still flow through.
    let skip_dirs = is_data_or_metadata_modify(event.kind);
    let filtered: Vec<PathBuf> = if skip_dirs {
        normalized_paths
            .iter()
            .filter(|path| {
                !std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_dir())
            })
            .cloned()
            .collect()
    } else {
        normalized_paths.to_vec()
    };
    if !rescan && filtered.is_empty() {
        return;
    }
    for (index, roots) in sources.iter().enumerate() {
        let paths = source_paths(roots, event.kind, &filtered);
        if rescan && (event.paths.is_empty() || !paths.is_empty()) {
            on_change(index, None);
        } else if !paths.is_empty() {
            on_change(index, Some(paths));
        }
    }
}

fn source_paths(
    roots: &[NormalizedWatchRoot],
    kind: EventKind,
    normalized_paths: &[PathBuf],
) -> Vec<PathBuf> {
    if normalized_paths.is_empty() {
        return Vec::new();
    }
    let ancestor_change = !is_data_or_metadata_modify(kind);
    normalized_paths
        .iter()
        .filter_map(|path| {
            roots.iter().find_map(|entry| {
                let root = &entry.root;
                let canonical = &entry.canonical;
                if ["-wal", "-journal"].iter().any(|suffix| {
                    path.as_os_str() == format!("{}{suffix}", canonical.to_string_lossy()).as_str()
                }) {
                    Some(path.clone())
                } else if let Ok(suffix) = path.strip_prefix(canonical) {
                    if root.matches_suffix(suffix) {
                        Some(root.path.join(suffix))
                    } else {
                        None
                    }
                } else if ancestor_change && canonical.starts_with(path) {
                    Some(root.path.clone())
                } else {
                    None
                }
            })
        })
        .collect()
}

fn existing_watch_root(path: &Path) -> Result<PathBuf> {
    let mut current = path;
    while !current.is_dir() {
        current = current.parent().context("no existing watch ancestor")?;
    }
    Ok(current.to_owned())
}

fn normalize_watch_path(path: &Path) -> PathBuf {
    let mut existing = path;
    let mut suffix = Vec::new();
    loop {
        if let Ok(mut canonical) = existing.canonicalize() {
            for component in suffix.into_iter().rev() {
                canonical.push(component);
            }
            return canonical;
        }
        if let Some(name) = existing.file_name() {
            suffix.push(name.to_owned());
        }
        let Some(parent) = existing.parent() else {
            return path.to_owned();
        };
        existing = parent;
    }
}

fn normalize_link_path(path: &Path) -> PathBuf {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => normalize_watch_path(parent).join(name),
        _ => normalize_watch_path(path),
    }
}

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PollTarget {
    max_depth: usize,
    nested_dir: Option<&'static str>,
}

#[cfg(target_os = "macos")]
impl PollTarget {
    fn shallow() -> Self {
        Self {
            max_depth: 1,
            nested_dir: None,
        }
    }

    #[cfg(test)]
    fn recursive() -> Self {
        Self {
            max_depth: usize::MAX,
            nested_dir: None,
        }
    }

    fn from_watch_root(root: &WatchRoot) -> Self {
        Self {
            max_depth: root.effective_max_depth(),
            nested_dir: root.nested_dir,
        }
    }

    fn merge(&mut self, other: Self) {
        self.max_depth = self.max_depth.max(other.max_depth);
        if self.nested_dir != other.nested_dir {
            self.nested_dir = None;
        }
    }

    fn matches_path(&self, root: &Path, path: &Path) -> bool {
        let Ok(suffix) = path.strip_prefix(root) else {
            return false;
        };
        let depth = suffix.components().count();
        if depth > self.max_depth {
            return false;
        }
        if let Some(allowed) = self.nested_dir
            && depth >= 3
        {
            return suffix
                .components()
                .nth(1)
                .is_some_and(|component| component.as_os_str() == allowed);
        }
        true
    }
}

#[cfg(target_os = "macos")]
fn required_watch_targets(
    roots: &[NormalizedWatchRoot],
) -> std::collections::BTreeMap<PathBuf, PollTarget> {
    let mut required = std::collections::BTreeMap::<PathBuf, PollTarget>::new();
    let mut insert = |path: PathBuf, target: PollTarget| {
        required
            .entry(path)
            .and_modify(|existing| existing.merge(target))
            .or_insert(target);
    };
    for entry in roots {
        let root = &entry.root;
        if root.path.is_dir() {
            insert(entry.canonical.clone(), PollTarget::from_watch_root(root));
            if let Some(parent) = root.path.parent() {
                insert(normalize_watch_path(parent), PollTarget::shallow());
            }
        } else if let Ok(existing) = existing_watch_root(&root.path) {
            insert(normalize_watch_path(&existing), PollTarget::shallow());
        }
    }
    required
}

fn reconcile_watches(
    watcher: &mut notify::RecommendedWatcher,
    roots: &[NormalizedWatchRoot],
    watched: &mut std::collections::BTreeMap<PathBuf, RecursiveMode>,
    include_optional: bool,
) -> Result<bool> {
    let mut required = std::collections::BTreeMap::new();
    let mut optional = std::collections::BTreeSet::new();
    for entry in roots {
        let root = &entry.root;
        if root.path.is_dir() {
            if root.recursive {
                required.insert(entry.canonical.clone(), RecursiveMode::Recursive);
            } else {
                required
                    .entry(entry.canonical.clone())
                    .or_insert(RecursiveMode::NonRecursive);
            }
            if let Some(parent) = root.path.parent() {
                required
                    .entry(normalize_watch_path(parent))
                    .or_insert(RecursiveMode::NonRecursive);
            }
        } else {
            required
                .entry(normalize_watch_path(&existing_watch_root(&root.path)?))
                .or_insert(RecursiveMode::NonRecursive);
        }
        // Best-effort watch on parents of symlinked ancestors (e.g. CODEX_HOME symlink) so
        // retargeting reconciles without failing startup when a traverse-only parent returns EACCES.
        if include_optional {
            for ancestor in &entry.symlink_ancestors {
                if let Some(parent) = ancestor.parent()
                    && parent.parent().is_some()
                {
                    optional.insert(normalize_watch_path(parent));
                }
            }
        }
    }
    optional.retain(|path| !required.contains_key(path));
    watched.retain(|path, mode| {
        let keep = required.get(path) == Some(mode)
            || (optional.contains(path) && *mode == RecursiveMode::NonRecursive);
        if keep {
            true
        } else {
            let _ = watcher.unwatch(path);
            false
        }
    });
    let mut expanded = false;
    for (path, mode) in required {
        if let std::collections::btree_map::Entry::Vacant(entry) = watched.entry(path) {
            watcher
                .watch(entry.key(), mode)
                .with_context(|| format!("watch {}", entry.key().display()))?;
            entry.insert(mode);
            expanded = true;
        }
    }
    for path in optional {
        if let std::collections::btree_map::Entry::Vacant(entry) = watched.entry(path) {
            // Skip unreadable/vanished ancestor-symlink parents before touching the watcher so
            // traverse-only dirs do not fail startup, while still propagating backend failures.
            if std::fs::read_dir(entry.key()).is_err() {
                continue;
            }
            match watcher.watch(entry.key(), RecursiveMode::NonRecursive) {
                Ok(()) => {
                    entry.insert(RecursiveMode::NonRecursive);
                    expanded = true;
                }
                #[cfg(not(target_os = "macos"))]
                Err(_) => {}
                #[cfg(target_os = "macos")]
                Err(error) => {
                    return Err(error).with_context(|| format!("watch {}", entry.key().display()));
                }
            }
        }
    }
    Ok(expanded)
}

// FSEvents reports creates promptly but defers writes to open files until close, so live
// rollouts and explicit database/file watch roots are polled. Between full passes every 10
// minutes, only recently active files, explicit file roots (and SQLite sidecars), and
// natively touched/promoted paths are stat'ed every 2 seconds; cold files under `poll_sqlite`
// directories are swept every 30 seconds and promoted into hot polling on change.
#[cfg(target_os = "macos")]
const FULL_POLL_TICKS: u32 = 300;
#[cfg(all(target_os = "macos", not(test)))]
const COLD_SQLITE_POLL_TICKS: u32 = 15;
#[cfg(all(target_os = "macos", test))]
const COLD_SQLITE_POLL_TICKS: u32 = 1;
#[cfg(target_os = "macos")]
const HOT_FILE_WINDOW: Duration = Duration::from_secs(10 * 60);

#[cfg(target_os = "macos")]
#[derive(Clone, Default)]
struct PollScope {
    exact_files: std::collections::HashSet<PathBuf>,
    sqlite_dirs: Vec<(PathBuf, PollTarget)>,
}

#[cfg(target_os = "macos")]
impl PollScope {
    fn matches_sqlite_dir(&self, path: &Path) -> bool {
        !self.sqlite_dirs.is_empty()
            && is_sqlite_dir_file(path)
            && self
                .sqlite_dirs
                .iter()
                .any(|(dir, target)| target.matches_path(dir, path))
    }
}

#[cfg(target_os = "macos")]
#[derive(Default)]
struct ObservedState {
    known: std::collections::HashMap<PathBuf, FileStamp>,
    hot_files: std::collections::HashMap<PathBuf, std::time::SystemTime>,
    sqlite_files: std::collections::HashSet<PathBuf>,
}

#[cfg(target_os = "macos")]
impl ObservedState {
    fn from_snapshot<'a>(
        known: std::collections::HashMap<PathBuf, FileStamp>,
        poll_scope: &PollScope,
        previous_hot: &std::collections::HashMap<PathBuf, std::time::SystemTime>,
        touched: impl IntoIterator<Item = &'a Path>,
        mut created: Option<&mut Vec<PathBuf>>,
    ) -> Self {
        let now = std::time::SystemTime::now();
        let hot_since = now - HOT_FILE_WINDOW;
        let mut state = Self {
            known,
            hot_files: std::collections::HashMap::new(),
            sqlite_files: std::collections::HashSet::new(),
        };
        let mut initial_hot = Vec::new();
        for (path, stamp) in &state.known {
            if stamp.is_dir {
                continue;
            }
            if let Some(modified) = stamp.modified
                && modified >= hot_since
            {
                initial_hot.push((path.clone(), modified));
            }
            if poll_scope.matches_sqlite_dir(path) {
                state.sqlite_files.insert(path.clone());
            }
        }
        for (path, active_at) in initial_hot {
            state.promote_hot(&path, active_at, poll_scope, created.as_deref_mut());
        }
        for (path, &active_at) in previous_hot {
            if active_at >= hot_since {
                state.promote_hot(path, active_at, poll_scope, created.as_deref_mut());
            }
        }
        for path in touched {
            state.promote_hot(path, now, poll_scope, created.as_deref_mut());
        }
        state
    }

    fn promote_hot(
        &mut self,
        path: &Path,
        active_at: std::time::SystemTime,
        poll_scope: &PollScope,
        mut created: Option<&mut Vec<PathBuf>>,
    ) {
        let mut mark = |candidate: PathBuf, discover_missing: bool| {
            if !self.known.contains_key(&candidate)
                && discover_missing
                && let Ok(metadata) = std::fs::symlink_metadata(&candidate)
            {
                let stamp = FileStamp::new(&metadata);
                let is_dir = stamp.is_dir;
                self.known.insert(candidate.clone(), stamp);
                if !is_dir {
                    if poll_scope.matches_sqlite_dir(&candidate) {
                        self.sqlite_files.insert(candidate.clone());
                    }
                    if let Some(created) = created.as_deref_mut() {
                        created.push(candidate.clone());
                    }
                }
            }
            if self
                .known
                .get(&candidate)
                .is_some_and(|stamp| !stamp.is_dir)
            {
                self.hot_files
                    .entry(candidate)
                    .and_modify(|existing| {
                        if active_at > *existing {
                            *existing = active_at;
                        }
                    })
                    .or_insert(active_at);
            }
        };
        mark(path.to_path_buf(), false);
        if poll_scope.matches_sqlite_dir(path) {
            for sibling in sqlite_sibling_paths(path) {
                mark(sibling, true);
            }
        }
    }

    fn is_empty(&self) -> bool {
        self.known.is_empty()
    }
}

#[cfg(target_os = "macos")]
fn poll_scope_for_sources(sources: &[Vec<NormalizedWatchRoot>]) -> PollScope {
    let mut scope = PollScope::default();
    for entry in sources.iter().flatten() {
        if entry.root.poll_sqlite {
            scope.sqlite_dirs.push((
                entry.canonical.clone(),
                PollTarget::from_watch_root(&entry.root),
            ));
        } else if !entry.canonical.is_dir() {
            scope.exact_files.insert(entry.canonical.clone());
            for suffix in ["-wal", "-journal"] {
                let mut sidecar = entry.canonical.as_os_str().to_os_string();
                sidecar.push(suffix);
                scope.exact_files.insert(PathBuf::from(sidecar));
            }
        }
    }
    scope
}

#[cfg(target_os = "macos")]
fn sqlite_sibling_paths(path: &Path) -> [PathBuf; 3] {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    let bytes = path.as_os_str().as_bytes();
    let base_bytes = bytes
        .strip_suffix(b"-wal")
        .or_else(|| bytes.strip_suffix(b"-journal"))
        .unwrap_or(bytes);
    let base = PathBuf::from(std::ffi::OsString::from_vec(base_bytes.to_vec()));
    let mut wal = base.as_os_str().to_os_string();
    wal.push("-wal");
    let mut journal = base.as_os_str().to_os_string();
    journal.push("-journal");
    [base, PathBuf::from(wal), PathBuf::from(journal)]
}

#[cfg(target_os = "macos")]
fn is_sqlite_dir_file(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        let name = name.to_string_lossy();
        name.ends_with(".db")
            || name.ends_with(".db-wal")
            || name.ends_with(".db-journal")
            || name.ends_with(".sqlite")
            || name.ends_with(".sqlite-wal")
            || name.ends_with(".sqlite-journal")
            || name.ends_with(".vscdb")
            || name.ends_with(".vscdb-wal")
            || name.ends_with(".vscdb-journal")
    })
}

#[cfg(target_os = "macos")]
type PollEvents = Vec<(EventKind, Vec<PathBuf>)>;

// Retain nanoseconds so same-second WAL commits are visible.
#[cfg(target_os = "macos")]
#[derive(PartialEq)]
struct FileStamp {
    length: u64,
    modified: Option<std::time::SystemTime>,
    inode: u64,
    changed: (i64, i64),
    is_dir: bool,
}

#[cfg(target_os = "macos")]
fn metadata_snapshot(
    roots: &std::collections::BTreeMap<PathBuf, PollTarget>,
) -> std::collections::HashMap<PathBuf, FileStamp> {
    let mut snapshot = std::collections::HashMap::new();
    for (root, target) in roots {
        let max_depth = target.max_depth;
        let nested_dir = target.nested_dir;
        let iter = walkdir::WalkDir::new(root)
            .max_depth(max_depth)
            .into_iter()
            .filter_entry(move |entry| {
                if let Some(allowed) = nested_dir
                    && entry.depth() == 2
                    && entry.file_type().is_dir()
                    && entry.file_name() != allowed
                {
                    return false;
                }
                true
            });
        for entry in iter.filter_map(Result::ok) {
            if is_shm(entry.path()) {
                continue;
            }
            // Skip leaf directories right at a bounded depth (e.g. Cursor extension caches
            // under workspaceStorage/<hash>/) so they are never tracked in ObservedState::known.
            if max_depth < usize::MAX && entry.depth() == max_depth && entry.file_type().is_dir() {
                continue;
            }
            if let Ok(metadata) = entry.metadata() {
                snapshot.insert(entry.into_path(), FileStamp::from_walkdir(&metadata));
            }
        }
    }
    snapshot
}

#[cfg(target_os = "macos")]
fn refresh_scoped_roots(
    state: &mut ObservedState,
    scoped_paths: &std::collections::BTreeMap<PathBuf, PollTarget>,
    poll_scope: &PollScope,
) -> PollEvents {
    let current = metadata_snapshot(scoped_paths);
    let now = std::time::SystemTime::now();
    let mut created = Vec::new();
    let mut modified = Vec::new();
    let mut removed = Vec::new();

    for (path, stamp) in &current {
        match state.known.get(path) {
            None => created.push(path.clone()),
            Some(old) if !(stamp.is_dir && old.is_dir) && old != stamp => {
                modified.push(path.clone());
            }
            Some(_) => {}
        }
    }
    for path in state.known.keys() {
        if !current.contains_key(path)
            && scoped_paths
                .iter()
                .any(|(root, target)| target.matches_path(root, path))
        {
            removed.push(path.clone());
        }
    }
    for path in &removed {
        state.known.remove(path);
        state.hot_files.remove(path);
        state.sqlite_files.remove(path);
    }
    for (path, stamp) in current {
        let is_dir = stamp.is_dir;
        state.known.insert(path.clone(), stamp);
        if !is_dir && poll_scope.matches_sqlite_dir(&path) {
            state.sqlite_files.insert(path);
        }
    }
    let mut discovered = Vec::new();
    for path in created.iter().chain(modified.iter()) {
        state.promote_hot(path, now, poll_scope, Some(&mut discovered));
    }
    created.extend(discovered);
    vec![
        (EventKind::Create(notify::event::CreateKind::Any), created),
        (EventKind::Remove(notify::event::RemoveKind::Any), removed),
        (
            EventKind::Modify(notify::event::ModifyKind::Data(
                notify::event::DataChange::Any,
            )),
            modified,
        ),
    ]
}

#[cfg(target_os = "macos")]
impl FileStamp {
    fn new(metadata: &std::fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        Self {
            length: metadata.len(),
            modified: metadata.modified().ok(),
            inode: metadata.ino(),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
            is_dir: metadata.is_dir(),
        }
    }

    fn from_walkdir(metadata: &walkdir::Metadata) -> Self {
        use walkdir::os::unix::MetadataExt;
        Self {
            length: metadata.len(),
            modified: metadata.modified().ok(),
            inode: metadata.ino(),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
            is_dir: metadata.is_dir(),
        }
    }
}

#[cfg(target_os = "macos")]
fn snapshot_changes(
    previous: &std::collections::HashMap<PathBuf, FileStamp>,
    current: &std::collections::HashMap<PathBuf, FileStamp>,
) -> PollEvents {
    let created = current
        .keys()
        .filter(|path| !previous.contains_key(*path))
        .cloned()
        .collect();
    let removed = previous
        .keys()
        .filter(|path| !current.contains_key(*path))
        .cloned()
        .collect();
    let modified = current
        .iter()
        .filter(|(path, stamp)| {
            previous
                .get(*path)
                .is_some_and(|old| !(stamp.is_dir && old.is_dir) && old != *stamp)
        })
        .map(|(path, _)| path.clone())
        .collect();
    vec![
        (EventKind::Create(notify::event::CreateKind::Any), created),
        (EventKind::Remove(notify::event::RemoveKind::Any), removed),
        (
            EventKind::Modify(notify::event::ModifyKind::Data(
                notify::event::DataChange::Any,
            )),
            modified,
        ),
    ]
}

#[cfg(target_os = "macos")]
enum PollStat {
    Missing,
    Dir,
    Changed,
    Unchanged,
    Removed,
}

#[cfg(target_os = "macos")]
fn poll_tracked_file(
    known: &mut std::collections::HashMap<PathBuf, FileStamp>,
    path: &Path,
    modified: &mut Vec<PathBuf>,
    removed: &mut Vec<PathBuf>,
) -> PollStat {
    let Some(stamp) = known.get_mut(path) else {
        return PollStat::Missing;
    };
    if stamp.is_dir {
        return PollStat::Dir;
    }
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => {
            let current = FileStamp::new(&metadata);
            let changed = current != *stamp;
            if changed {
                *stamp = current;
                modified.push(path.to_path_buf());
            }
            if stamp.is_dir {
                PollStat::Dir
            } else if changed {
                PollStat::Changed
            } else {
                PollStat::Unchanged
            }
        }
        Err(_) => {
            removed.push(path.to_path_buf());
            PollStat::Removed
        }
    }
}

#[cfg(target_os = "macos")]
fn refresh_recent(
    state: &mut ObservedState,
    touched: std::collections::HashSet<PathBuf>,
    poll_scope: &PollScope,
    poll_cold_sqlite: bool,
) -> PollEvents {
    refresh_recent_at(
        state,
        touched,
        poll_scope,
        poll_cold_sqlite,
        std::time::SystemTime::now(),
    )
}

#[cfg(target_os = "macos")]
fn refresh_recent_at(
    state: &mut ObservedState,
    touched: std::collections::HashSet<PathBuf>,
    poll_scope: &PollScope,
    poll_cold_sqlite: bool,
    now: std::time::SystemTime,
) -> PollEvents {
    let mut created = Vec::new();
    for path in &touched {
        if !state.known.contains_key(path) {
            if let Ok(metadata) = std::fs::symlink_metadata(path) {
                let stamp = FileStamp::new(&metadata);
                let is_dir = stamp.is_dir;
                state.known.insert(path.clone(), stamp);
                if !is_dir {
                    created.push(path.clone());
                    state.promote_hot(path, now, poll_scope, Some(&mut created));
                    if poll_scope.matches_sqlite_dir(path) {
                        state.sqlite_files.insert(path.clone());
                    }
                }
            }
        } else if state.known.get(path).is_some_and(|stamp| !stamp.is_dir) {
            state.promote_hot(path, now, poll_scope, Some(&mut created));
            if poll_scope.matches_sqlite_dir(path) {
                state.sqlite_files.insert(path.clone());
            }
        }
    }
    for path in &poll_scope.exact_files {
        if !state.known.contains_key(path)
            && let Ok(metadata) = std::fs::symlink_metadata(path)
            && !metadata.is_dir()
        {
            state.known.insert(path.clone(), FileStamp::new(&metadata));
            if poll_scope.matches_sqlite_dir(path) {
                state.sqlite_files.insert(path.clone());
            }
            created.push(path.clone());
        }
    }
    let hot_since = now - HOT_FILE_WINDOW;
    let mut modified = Vec::new();
    let mut removed = Vec::new();
    let mut drop_sqlite = Vec::new();
    let mut evict_hot = Vec::new();
    let mut promote_hot = Vec::new();

    for path in &poll_scope.exact_files {
        if created.contains(path) {
            continue;
        }
        match poll_tracked_file(&mut state.known, path, &mut modified, &mut removed) {
            PollStat::Dir => {
                drop_sqlite.push(path.clone());
                evict_hot.push(path.clone());
            }
            PollStat::Changed => {
                if let Some(active_at) = state.hot_files.get_mut(path) {
                    *active_at = now;
                }
            }
            PollStat::Missing | PollStat::Unchanged | PollStat::Removed => {}
        }
    }

    if poll_cold_sqlite {
        for path in &state.sqlite_files {
            if poll_scope.exact_files.contains(path) || state.hot_files.contains_key(path) {
                continue;
            }
            match poll_tracked_file(&mut state.known, path, &mut modified, &mut removed) {
                PollStat::Missing | PollStat::Dir => {
                    drop_sqlite.push(path.clone());
                }
                PollStat::Changed => {
                    promote_hot.push(path.clone());
                }
                PollStat::Unchanged | PollStat::Removed => {}
            }
        }
    }

    for (path, active_at) in &mut state.hot_files {
        if poll_scope.exact_files.contains(path) {
            if *active_at < hot_since
                && state.known.get(path).is_none_or(|stamp| {
                    stamp.is_dir || stamp.modified.is_none_or(|time| time < hot_since)
                })
            {
                evict_hot.push(path.clone());
            }
            continue;
        }
        match poll_tracked_file(&mut state.known, path, &mut modified, &mut removed) {
            PollStat::Missing | PollStat::Dir => {
                drop_sqlite.push(path.clone());
                evict_hot.push(path.clone());
            }
            PollStat::Changed => {
                *active_at = now;
                if poll_scope.matches_sqlite_dir(path) {
                    promote_hot.push(path.clone());
                }
            }
            PollStat::Unchanged => {
                if *active_at < hot_since
                    && state
                        .known
                        .get(path)
                        .is_none_or(|stamp| stamp.modified.is_none_or(|time| time < hot_since))
                {
                    evict_hot.push(path.clone());
                }
            }
            PollStat::Removed => {}
        }
    }

    for path in &removed {
        state.known.remove(path);
        state.hot_files.remove(path);
        state.sqlite_files.remove(path);
    }
    for path in &drop_sqlite {
        state.sqlite_files.remove(path);
    }
    for path in &evict_hot {
        state.hot_files.remove(path);
    }
    for path in promote_hot {
        state.promote_hot(&path, now, poll_scope, Some(&mut created));
    }
    vec![
        (EventKind::Create(notify::event::CreateKind::Any), created),
        (EventKind::Remove(notify::event::RemoveKind::Any), removed),
        (
            EventKind::Modify(notify::event::ModifyKind::Data(
                notify::event::DataChange::Any,
            )),
            modified,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_events_request_full_scans() {
        let root = tempfile::tempdir().unwrap();
        let sources = vec![
            vec![WatchRoot::recursive(root.path().join("first"))],
            vec![WatchRoot::recursive(root.path().join("second"))],
        ];
        let calls = std::sync::Mutex::new(Vec::new());
        let record = |index, paths: Option<Vec<PathBuf>>| {
            calls.lock().unwrap().push((index, paths.is_none()));
        };
        let changed = root.path().join("second/session.jsonl");
        let take = |event: &notify::Event| {
            dispatch(&sources, event, &record);
            std::mem::take(&mut *calls.lock().unwrap())
        };
        let modified = notify::Event::new(EventKind::Any).add_path(changed.clone());
        assert_eq!(take(&modified), [(1, false)]);
        let dropped = modified.set_flag(notify::event::Flag::Rescan);
        assert_eq!(take(&dropped), [(1, true)]);
        let overflow = notify::Event::new(EventKind::Other).set_flag(notify::event::Flag::Rescan);
        assert_eq!(take(&overflow), [(0, true), (1, true)]);
    }

    #[test]
    fn file_renames_and_journal_removals_do_not_reset_all_watches() {
        let temp = tempfile::tempdir().unwrap();
        let sessions = temp.path().join("sessions");
        let db = temp.path().join("globalStorage/state.vscdb");
        let sibling_dir = temp.path().join("globalStorage/brain");
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::create_dir_all(&sibling_dir).unwrap();
        let transcript = sessions.join("session.jsonl");
        let tmp_file = sessions.join("session.jsonl.tmp");
        std::fs::write(&transcript, "{}\n").unwrap();
        let subdir = sessions.join("nested");
        std::fs::create_dir(&subdir).unwrap();
        let sources = normalize_watch_sources(&[vec![
            WatchRoot::recursive(sessions.clone()),
            WatchRoot::recursive(db.clone()),
        ]]);
        let normalize = |event: &notify::Event| -> (Vec<PathBuf>, Vec<PathBuf>) {
            let non_shm: Vec<PathBuf> = event
                .paths
                .iter()
                .filter(|path| !is_shm(path))
                .cloned()
                .collect();
            let normalized = non_shm
                .iter()
                .map(|path| normalize_watch_path(path))
                .collect();
            let literal = non_shm
                .iter()
                .map(|path| normalize_link_path(path))
                .collect();
            (normalized, literal)
        };

        let atomic_rename = notify::Event::new(EventKind::Modify(notify::event::ModifyKind::Name(
            notify::event::RenameMode::Both,
        )))
        .add_path(tmp_file)
        .add_path(transcript);
        let (norm, lit) = normalize(&atomic_rename);
        assert!(!needs_watch_reset(&sources, &atomic_rename, &norm, &lit));

        let journal_removed = notify::Event::new(EventKind::Remove(notify::event::RemoveKind::Any))
            .add_path(PathBuf::from(format!("{}-journal", db.display())));
        let (norm, lit) = normalize(&journal_removed);
        assert!(!needs_watch_reset(&sources, &journal_removed, &norm, &lit));

        // Renaming or removing an unrelated sibling directory or -shm file must not reset or reconcile.
        let sibling_renamed = notify::Event::new(EventKind::Modify(
            notify::event::ModifyKind::Name(notify::event::RenameMode::To),
        ))
        .add_path(sibling_dir.clone());
        let (sibling_norm, sibling_lit) = normalize(&sibling_renamed);
        assert!(!needs_watch_reset(
            &sources,
            &sibling_renamed,
            &sibling_norm,
            &sibling_lit
        ));
        assert!(!needs_reconcile(
            &sources,
            &sibling_renamed,
            &sibling_norm,
            &sibling_lit
        ));

        let shm_created = notify::Event::new(EventKind::Create(notify::event::CreateKind::File))
            .add_path(PathBuf::from(format!("{}-shm", db.display())));
        let (shm_norm, shm_lit) = normalize(&shm_created);
        assert!(!needs_watch_reset(
            &sources,
            &shm_created,
            &shm_norm,
            &shm_lit
        ));
        assert!(!needs_reconcile(
            &sources,
            &shm_created,
            &shm_norm,
            &shm_lit
        ));

        let dir_rename = notify::Event::new(EventKind::Modify(notify::event::ModifyKind::Name(
            notify::event::RenameMode::To,
        )))
        .add_path(subdir);
        let (norm, lit) = normalize(&dir_rename);
        assert!(needs_watch_reset(&sources, &dir_rename, &norm, &lit));

        let root_removed = notify::Event::new(EventKind::Remove(notify::event::RemoveKind::Any))
            .add_path(sessions);
        let (norm, lit) = normalize(&root_removed);
        assert!(needs_watch_reset(&sources, &root_removed, &norm, &lit));

        let ancestor_renamed = notify::Event::new(EventKind::Modify(
            notify::event::ModifyKind::Name(notify::event::RenameMode::Any),
        ))
        .add_path(db.parent().unwrap().to_path_buf());
        let (norm, lit) = normalize(&ancestor_renamed);
        assert!(needs_watch_reset(&sources, &ancestor_renamed, &norm, &lit));
    }

    #[test]
    fn shallow_roots_ignore_nested_siblings_and_ancestor_data_writes() {
        let temp = tempfile::tempdir().unwrap();
        let profiles = temp.path().join("profiles");
        let profile = profiles.join("account-a");
        let acp = profile.join("antigravity-acp");
        let conversations = acp.join("conversations");
        let brain_output = acp.join("brain/session/output.txt");
        let log_file = acp.join("log/acp-server.log");
        let session_wal = conversations.join("s1.db-wal");
        let summary_wal = acp.join("conversation_summaries.db-wal");
        std::fs::create_dir_all(&conversations).unwrap();
        std::fs::create_dir_all(brain_output.parent().unwrap()).unwrap();
        std::fs::create_dir_all(log_file.parent().unwrap()).unwrap();
        std::fs::write(&brain_output, "noise").unwrap();
        std::fs::write(&log_file, "log").unwrap();
        std::fs::write(&session_wal, "wal").unwrap();
        std::fs::write(&summary_wal, "summary").unwrap();

        let sources = vec![vec![
            WatchRoot::shallow(profiles.clone()),
            WatchRoot::recursive(conversations.clone()),
            WatchRoot::recursive(acp.join("conversation_summaries.db")),
            WatchRoot::recursive(acp.join("history.jsonl")),
        ]];
        let calls = std::sync::Mutex::new(Vec::<Option<Vec<PathBuf>>>::new());
        let record = |_: usize, paths: Option<Vec<PathBuf>>| {
            calls.lock().unwrap().push(paths);
        };
        let take = |event: &notify::Event| {
            dispatch(&sources, event, &record);
            std::mem::take(&mut *calls.lock().unwrap())
        };

        // Unrelated nested files and directory mtime/metadata updates (including watch roots
        // and direct shallow children) must never dispatch.
        for kind in [
            EventKind::Modify(notify::event::ModifyKind::Data(
                notify::event::DataChange::Any,
            )),
            EventKind::Modify(notify::event::ModifyKind::Metadata(
                notify::event::MetadataKind::WriteTime,
            )),
        ] {
            assert!(
                take(
                    &notify::Event::new(kind)
                        .add_path(brain_output.clone())
                        .add_path(log_file.clone())
                        .add_path(acp.join("jetbox_summaries_proto.pb"))
                        .add_path(acp.clone())
                        .add_path(profile.clone())
                        .add_path(profiles.clone())
                        .add_path(conversations.clone())
                )
                .is_empty()
            );
        }

        // Creating a new direct child profile triggers reconciliation and dispatch.
        let new_profile = profiles.join("account-b");
        assert_eq!(
            take(
                &notify::Event::new(EventKind::Create(notify::event::CreateKind::Folder))
                    .add_path(new_profile.clone())
            ),
            vec![Some(vec![new_profile])]
        );

        // Removing an ancestor directory still dispatches the affected child roots.
        assert!(
            !take(
                &notify::Event::new(EventKind::Remove(notify::event::RemoveKind::Folder))
                    .add_path(acp.clone())
            )
            .is_empty()
        );

        // Session WAL and summary WAL dispatch targeted paths.
        assert_eq!(
            take(
                &notify::Event::new(EventKind::Modify(notify::event::ModifyKind::Data(
                    notify::event::DataChange::Any,
                )))
                .add_path(session_wal.clone())
            ),
            vec![Some(vec![session_wal])]
        );
        assert_eq!(
            take(
                &notify::Event::new(EventKind::Modify(notify::event::ModifyKind::Data(
                    notify::event::DataChange::Any,
                )))
                .add_path(summary_wal.clone())
            ),
            vec![Some(vec![normalize_watch_path(&summary_wal)])]
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_snapshot_skips_shm_and_suppresses_directory_data_modifications() {
        let temp = tempfile::tempdir().unwrap();
        let profiles = temp.path().join("profiles");
        let acp = profiles.join("account-a/antigravity-acp");
        let conversations = acp.join("conversations");
        let brain = acp.join("brain/steps/0");
        std::fs::create_dir_all(&conversations).unwrap();
        std::fs::create_dir_all(&brain).unwrap();
        let db = conversations.join("s1.db");
        let shm = conversations.join("s1.db-shm");
        let brain_file = brain.join("output.txt");
        std::fs::write(&db, "v1").unwrap();
        std::fs::write(&shm, "shm").unwrap();
        std::fs::write(&brain_file, "noise").unwrap();

        let mut watched = std::collections::BTreeMap::new();
        watched.insert(normalize_watch_path(&profiles), PollTarget::shallow());
        watched.insert(normalize_watch_path(&acp), PollTarget::shallow());
        watched.insert(
            normalize_watch_path(&conversations),
            PollTarget::recursive(),
        );

        let before = metadata_snapshot(&watched);
        assert!(before.contains_key(&normalize_watch_path(&db)));
        assert!(!before.contains_key(&normalize_watch_path(&shm)));
        assert!(!before.contains_key(&normalize_watch_path(&brain_file)));

        // Touching a directory mtime via an ignored sibling file must not emit Modify(Data) for the dir.
        std::fs::write(conversations.join("tmp.db-shm"), "shm").unwrap();
        let after = metadata_snapshot(&watched);
        let events = snapshot_changes(&before, &after);
        let modified: Vec<_> = events
            .iter()
            .filter(|(kind, _)| matches!(kind, EventKind::Modify(_)))
            .flat_map(|(_, paths)| paths)
            .collect();
        assert!(!modified.contains(&&normalize_watch_path(&conversations)));

        // Updating a real file still triggers Modify(Data) via refresh_recent.
        std::fs::write(&db, "v2-longer").unwrap();
        let mut observed = ObservedState::from_snapshot(
            before,
            &PollScope::default(),
            &std::collections::HashMap::new(),
            std::iter::empty(),
            None,
        );
        let recent = refresh_recent(
            &mut observed,
            std::collections::HashSet::new(),
            &PollScope::default(),
            false,
        );
        let recent_modified: Vec<_> = recent
            .iter()
            .filter(|(kind, _)| matches!(kind, EventKind::Modify(_)))
            .flat_map(|(_, paths)| paths)
            .collect();
        assert_eq!(recent_modified, vec![&normalize_watch_path(&db)]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_refresh_recent_polls_explicit_roots_sqlite_dirs_and_touched_files_while_skipping_cold_other_dirs()
     {
        let temp = tempfile::tempdir().unwrap();
        let custom_db = temp.path().join("opencode_store");
        let custom_wal = temp.path().join("opencode_store-wal");
        let ag_dir = temp.path().join("conversations");
        let cursor_ws = temp.path().join("workspaceStorage/w1");
        let plain_dir = temp.path().join("sessions");
        std::fs::create_dir_all(&ag_dir).unwrap();
        std::fs::create_dir_all(&cursor_ws).unwrap();
        std::fs::create_dir_all(&plain_dir).unwrap();
        let ag_db = ag_dir.join("conv.db");
        let ag_wal = ag_dir.join("conv.db-wal");
        let cursor_db = cursor_ws.join("state.vscdb");
        let cursor_wal = cursor_ws.join("state.vscdb-wal");
        let cold_plain_db = plain_dir.join("ignored.db");
        let cold_jsonl = plain_dir.join("cold.jsonl");

        let cold_time = std::time::SystemTime::now() - HOT_FILE_WINDOW - Duration::from_secs(60);
        for path in [
            &custom_db,
            &custom_wal,
            &ag_db,
            &ag_wal,
            &cursor_db,
            &cursor_wal,
            &cold_plain_db,
            &cold_jsonl,
        ] {
            std::fs::write(path, "v1").unwrap();
            std::fs::OpenOptions::new()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(cold_time)
                .unwrap();
        }

        let sources = normalize_watch_sources(&[vec![
            WatchRoot::recursive(custom_db.clone()),
            WatchRoot::recursive(ag_dir.clone()).with_sqlite_polling(),
            WatchRoot::recursive(temp.path().join("workspaceStorage")).with_sqlite_polling(),
            WatchRoot::recursive(plain_dir.clone()),
        ]]);
        let poll_scope = poll_scope_for_sources(&sources);

        let mut watched = std::collections::BTreeMap::new();
        watched.insert(normalize_watch_path(temp.path()), PollTarget::shallow());
        watched.insert(normalize_watch_path(&ag_dir), PollTarget::recursive());
        watched.insert(
            normalize_watch_path(&temp.path().join("workspaceStorage")),
            PollTarget::recursive(),
        );
        watched.insert(normalize_watch_path(&plain_dir), PollTarget::recursive());
        let mut observed = ObservedState::from_snapshot(
            metadata_snapshot(&watched),
            &poll_scope,
            &std::collections::HashMap::new(),
            std::iter::empty(),
            None,
        );
        assert!(
            observed.hot_files.is_empty(),
            "cold snapshot should not seed hot_files: {:?}",
            observed.hot_files
        );

        for path in [
            &custom_db,
            &custom_wal,
            &ag_db,
            &cursor_db,
            &cursor_wal,
            &cold_plain_db,
            &cold_jsonl,
        ] {
            std::fs::write(path, "v2-updated").unwrap();
        }

        // Normal 2s tick (`poll_cold_sqlite = false`) polls only exact_files and skips cold sqlite_dirs.
        let events = refresh_recent(
            &mut observed,
            std::collections::HashSet::new(),
            &poll_scope,
            false,
        );
        let modified: std::collections::BTreeSet<PathBuf> = events
            .into_iter()
            .filter(|(kind, _)| matches!(kind, EventKind::Modify(_)))
            .flat_map(|(_, paths)| paths)
            .collect();
        for expected in [&custom_db, &custom_wal] {
            assert!(
                modified.contains(&normalize_watch_path(expected)),
                "expected exact file {} to be polled on 2s tick",
                expected.display()
            );
        }
        for skipped in [
            &ag_db,
            &ag_wal,
            &cursor_db,
            &cursor_wal,
            &cold_plain_db,
            &cold_jsonl,
        ] {
            assert!(
                !modified.contains(&normalize_watch_path(skipped)),
                "expected cold {} to be skipped on non-sweep 2s tick",
                skipped.display()
            );
        }

        // Periodic cold sqlite_dirs sweep (`poll_cold_sqlite = true`) detects cold DB/WAL writes
        // and promotes the whole SQLite file family (main DB + existing WAL/journal) into hot_files.
        let events = refresh_recent(
            &mut observed,
            std::collections::HashSet::new(),
            &poll_scope,
            true,
        );
        let modified: std::collections::BTreeSet<PathBuf> = events
            .into_iter()
            .filter(|(kind, _)| matches!(kind, EventKind::Modify(_)))
            .flat_map(|(_, paths)| paths)
            .collect();
        for expected in [&ag_db, &cursor_db, &cursor_wal] {
            assert!(
                modified.contains(&normalize_watch_path(expected)),
                "expected {} to be polled on cold sqlite sweep",
                expected.display()
            );
        }
        for expected in [&ag_db, &ag_wal, &cursor_db, &cursor_wal] {
            assert!(
                observed
                    .hot_files
                    .contains_key(&normalize_watch_path(expected)),
                "expected {} (or its sibling) to be promoted to hot_files",
                expected.display()
            );
        }
        assert!(
            !modified.contains(&normalize_watch_path(&cold_plain_db)),
            "cold .db under non-sqlite directory root should be skipped between full polls"
        );
        assert!(
            !modified.contains(&normalize_watch_path(&cold_jsonl)),
            "cold jsonl should be skipped between full polls"
        );

        // Once promoted to hot_files, subsequent writes on ag_wal are caught on normal 2s ticks.
        std::fs::write(&ag_wal, "v3-hot-wal").unwrap();
        let events = refresh_recent(
            &mut observed,
            std::collections::HashSet::new(),
            &poll_scope,
            false,
        );
        let modified: Vec<PathBuf> = events
            .into_iter()
            .filter(|(kind, _)| matches!(kind, EventKind::Modify(_)))
            .flat_map(|(_, paths)| paths)
            .collect();
        assert_eq!(modified, vec![normalize_watch_path(&ag_wal)]);

        // Hot main DB checkpoint also re-promotes a cooled sibling WAL on both hot poll and full snapshot.
        let canonical_ag_wal = normalize_watch_path(&ag_wal);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&ag_wal)
            .unwrap()
            .set_modified(cold_time)
            .unwrap();
        let _ = refresh_recent(
            &mut observed,
            std::collections::HashSet::new(),
            &poll_scope,
            false,
        );
        observed.hot_files.remove(&canonical_ag_wal);
        std::fs::write(&ag_db, "v3-checkpoint").unwrap();
        let _ = refresh_recent(
            &mut observed,
            std::collections::HashSet::new(),
            &poll_scope,
            false,
        );
        assert!(
            observed.hot_files.contains_key(&canonical_ag_wal),
            "expected hot main DB change to re-promote sibling WAL"
        );
        let full_rebuilt = ObservedState::from_snapshot(
            metadata_snapshot(&watched),
            &poll_scope,
            &std::collections::HashMap::new(),
            std::iter::empty(),
            None,
        );
        assert!(
            full_rebuilt.hot_files.contains_key(&canonical_ag_wal),
            "expected full snapshot with hot main DB to promote cold sibling WAL"
        );

        // Full snapshot change on a main DB that keeps a cold mtime still promotes its cold WAL,
        // and a cold sweep on a main DB discovers & promotes a post-snapshot WAL sidecar.
        let late_db = ag_dir.join("late.db");
        let late_wal = ag_dir.join("late.db-wal");
        std::fs::write(&late_db, "v1").unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&late_db)
            .unwrap()
            .set_modified(cold_time)
            .unwrap();
        let mut late_state = ObservedState::from_snapshot(
            metadata_snapshot(&watched),
            &poll_scope,
            &std::collections::HashMap::new(),
            std::iter::empty(),
            None,
        );
        let canonical_late_wal = normalize_watch_path(&late_wal);
        assert!(!late_state.known.contains_key(&canonical_late_wal));
        std::fs::write(&late_db, "v2-checkpoint-and-new-wal").unwrap();
        std::fs::write(&late_wal, "wal-v1").unwrap();
        let sweep_events = refresh_recent(
            &mut late_state,
            std::collections::HashSet::new(),
            &poll_scope,
            true,
        );
        let sweep_created: Vec<PathBuf> = sweep_events
            .into_iter()
            .filter(|(kind, _)| matches!(kind, EventKind::Create(_)))
            .flat_map(|(_, paths)| paths)
            .collect();
        assert_eq!(
            sweep_created,
            vec![canonical_late_wal.clone()],
            "expected newly discovered WAL sibling to emit Create event"
        );
        assert!(late_state.known.contains_key(&canonical_late_wal));
        assert!(late_state.sqlite_files.contains(&canonical_late_wal));
        assert!(late_state.hot_files.contains_key(&canonical_late_wal));
        std::fs::write(&late_wal, "wal-v2-followup").unwrap();
        let events = refresh_recent(
            &mut late_state,
            std::collections::HashSet::new(),
            &poll_scope,
            false,
        );
        let modified: Vec<PathBuf> = events
            .into_iter()
            .filter(|(kind, _)| matches!(kind, EventKind::Modify(_)))
            .flat_map(|(_, paths)| paths)
            .collect();
        assert_eq!(modified, vec![canonical_late_wal.clone()]);

        // Full snapshot change with preserved cold mtime on main DB promotes cold sibling WAL.
        for path in [&late_db, &late_wal] {
            std::fs::OpenOptions::new()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(cold_time)
                .unwrap();
        }
        let cold_before = metadata_snapshot(&watched);
        std::fs::write(&late_db, "v3-longer-still-cold-mtime").unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&late_db)
            .unwrap()
            .set_modified(cold_time)
            .unwrap();
        let cold_after = metadata_snapshot(&watched);
        // Simulate a sibling journal appearing between metadata_snapshot and from_snapshot.
        let late_journal = ag_dir.join("late.db-journal");
        std::fs::write(&late_journal, "journal-v1").unwrap();
        let canonical_late_journal = normalize_watch_path(&late_journal);
        let snap_events = snapshot_changes(&cold_before, &cold_after);
        let snap_changed: Vec<&Path> = snap_events
            .iter()
            .filter(|(kind, _)| matches!(kind, EventKind::Create(_) | EventKind::Modify(_)))
            .flat_map(|(_, paths)| paths.iter().map(PathBuf::as_path))
            .collect();
        let mut snap_discovered = Vec::new();
        let rebuilt = ObservedState::from_snapshot(
            cold_after,
            &poll_scope,
            &std::collections::HashMap::new(),
            snap_changed,
            Some(&mut snap_discovered),
        );
        assert!(
            rebuilt.hot_files.contains_key(&canonical_late_wal),
            "expected full snapshot change on cold-mtime main DB to promote sibling WAL"
        );
        assert_eq!(
            snap_discovered,
            vec![canonical_late_journal.clone()],
            "expected post-snapshot sibling discovered in from_snapshot to be reported as Create"
        );
        let _ = std::fs::remove_file(&late_journal);

        // First-time promotion of a brand-new DB via touched emits Create for both the DB and its WAL.
        let fresh_db = ag_dir.join("fresh.db");
        let fresh_wal = ag_dir.join("fresh.db-wal");
        std::fs::write(&fresh_db, "fresh-v1").unwrap();
        std::fs::write(&fresh_wal, "fresh-wal-v1").unwrap();
        let canonical_fresh_db = normalize_watch_path(&fresh_db);
        let canonical_fresh_wal = normalize_watch_path(&fresh_wal);
        let touched_events = refresh_recent(
            &mut late_state,
            std::collections::HashSet::from([canonical_fresh_db.clone()]),
            &poll_scope,
            false,
        );
        let touched_created: std::collections::BTreeSet<PathBuf> = touched_events
            .into_iter()
            .filter(|(kind, _)| matches!(kind, EventKind::Create(_)))
            .flat_map(|(_, paths)| paths)
            .collect();
        assert_eq!(
            touched_created,
            std::collections::BTreeSet::from([
                canonical_fresh_db.clone(),
                canonical_fresh_wal.clone(),
            ]),
            "expected first-time touched DB and sibling WAL to emit Create events"
        );
        let _ = std::fs::remove_file(&fresh_db);
        let _ = std::fs::remove_file(&fresh_wal);

        // A native modify event on a cold jsonl promotes it to hot so later writes are polled.
        let canonical_cold_jsonl = normalize_watch_path(&cold_jsonl);
        let events = refresh_recent(
            &mut observed,
            std::collections::HashSet::from([canonical_cold_jsonl.clone()]),
            &poll_scope,
            false,
        );
        let modified: Vec<PathBuf> = events
            .into_iter()
            .filter(|(kind, _)| matches!(kind, EventKind::Modify(_)))
            .flat_map(|(_, paths)| paths)
            .collect();
        assert_eq!(modified, vec![canonical_cold_jsonl.clone()]);
        assert!(observed.hot_files.contains_key(&canonical_cold_jsonl));

        std::fs::write(&cold_jsonl, "v3-open-handle-append").unwrap();
        let events = refresh_recent(
            &mut observed,
            std::collections::HashSet::new(),
            &poll_scope,
            false,
        );
        let modified: Vec<PathBuf> = events
            .into_iter()
            .filter(|(kind, _)| matches!(kind, EventKind::Modify(_)))
            .flat_map(|(_, paths)| paths)
            .collect();
        assert_eq!(modified, vec![canonical_cold_jsonl.clone()]);

        // Once the file ages out of HOT_FILE_WINDOW, refresh_recent evicts it from hot_files.
        let future = std::time::SystemTime::now() + HOT_FILE_WINDOW + Duration::from_secs(60);
        let _ = refresh_recent_at(
            &mut observed,
            std::collections::HashSet::new(),
            &poll_scope,
            false,
            future,
        );
        assert!(!observed.hot_files.contains_key(&canonical_cold_jsonl));

        // Removing a tracked sqlite file clears it from known and sqlite_files on sweep.
        let canonical_cursor_wal = normalize_watch_path(&cursor_wal);
        assert!(observed.sqlite_files.contains(&canonical_cursor_wal));
        std::fs::remove_file(&cursor_wal).unwrap();
        let events = refresh_recent(
            &mut observed,
            std::collections::HashSet::new(),
            &poll_scope,
            true,
        );
        let removed: Vec<PathBuf> = events
            .into_iter()
            .filter(|(kind, _)| matches!(kind, EventKind::Remove(_)))
            .flat_map(|(_, paths)| paths)
            .collect();
        assert_eq!(removed, vec![canonical_cursor_wal.clone()]);
        assert!(!observed.known.contains_key(&canonical_cursor_wal));
        assert!(!observed.sqlite_files.contains(&canonical_cursor_wal));
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn macos_static_root_moved_in_with_open_wal_and_symlink_root_changes_are_observed() {
        let temp = tempfile::tempdir().unwrap();
        let watched_dir = temp.path().join("watched");
        let moved_root = watched_dir.join("db-dir");
        let staging_dir = temp.path().join("staging-db");
        let symlink_root = watched_dir.join("linked-sessions");
        let ancestor_parent = temp.path().join("isolated-codex-parent");
        let ancestor_link = ancestor_parent.join("codex-home");
        let ancestor_sessions = ancestor_link.join("sessions");
        let target_a = temp.path().join("target-a");
        let target_b = temp.path().join("target-b");
        let home_a = temp.path().join("home-a");
        let home_b = temp.path().join("home-b");
        let ag_conversations = watched_dir.join("conversations");
        std::fs::create_dir_all(&watched_dir).unwrap();
        std::fs::create_dir_all(&ancestor_parent).unwrap();
        std::fs::create_dir_all(&staging_dir).unwrap();
        std::fs::create_dir_all(&target_a).unwrap();
        std::fs::create_dir_all(&target_b).unwrap();
        std::fs::create_dir_all(home_a.join("sessions")).unwrap();
        std::fs::create_dir_all(home_b.join("sessions")).unwrap();
        std::fs::create_dir_all(&ag_conversations).unwrap();
        std::os::unix::fs::symlink(&home_a, &ancestor_link).unwrap();

        let staging_db = staging_dir.join("app.db");
        let conn = rusqlite::Connection::open(&staging_db).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        conn.execute("CREATE TABLE items (id INTEGER PRIMARY KEY, val TEXT)", [])
            .unwrap();
        conn.execute("INSERT INTO items (val) VALUES ('initial')", [])
            .unwrap();

        // Prepare a cold Antigravity DB + WAL kept open across watcher startup.
        let cold_ag_db = ag_conversations.join("cold.db");
        let cold_conn = rusqlite::Connection::open(&cold_ag_db).unwrap();
        cold_conn
            .pragma_update(None, "journal_mode", "WAL")
            .unwrap();
        cold_conn
            .execute("CREATE TABLE steps (id INTEGER PRIMARY KEY, val TEXT)", [])
            .unwrap();
        cold_conn
            .execute("INSERT INTO steps (val) VALUES ('init')", [])
            .unwrap();
        let cold_time = std::time::SystemTime::now() - HOT_FILE_WINDOW - Duration::from_secs(60);
        for path in [
            cold_ag_db.clone(),
            PathBuf::from(format!("{}-wal", cold_ag_db.display())),
        ] {
            std::fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(cold_time)
                .unwrap();
        }

        let events = Arc::new(std::sync::Mutex::new(
            Vec::<(usize, Option<Vec<PathBuf>>)>::new(),
        ));
        let recorded = events.clone();
        let (stop, shutdown) = watch::channel(false);
        watch_paths(
            vec![
                WatchRoots::from(vec![moved_root.clone()]),
                WatchRoots::from(vec![symlink_root.clone()]),
                WatchRoots::from(vec![ancestor_sessions.clone()]),
                WatchRoots::Static(vec![
                    WatchRoot::recursive(ag_conversations.clone()).with_sqlite_polling(),
                ]),
            ],
            Arc::new(move |index, paths| {
                recorded.lock().unwrap().push((index, paths));
            }),
            WatchHandle::default(),
            shutdown,
        )
        .unwrap();

        // Commit to cold Antigravity WAL while keeping connection open.
        cold_conn
            .execute("INSERT INTO steps (val) VALUES ('cold-commit')", [])
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if events.lock().unwrap().iter().any(|(index, _)| *index == 3) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            events.lock().unwrap().iter().any(|(index, _)| *index == 3),
            "expected open-handle commit to cold Antigravity WAL to emit callback"
        );
        drop(cold_conn);
        events.lock().unwrap().clear();

        // Retarget symlinked ancestor (CODEX_HOME) in an isolated parent and verify home_b/sessions is observed.
        let ancestor_tmp = ancestor_parent.join("codex-home.tmp");
        std::os::unix::fs::symlink(&home_b, &ancestor_tmp).unwrap();
        std::fs::rename(&ancestor_tmp, &ancestor_link).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if events
                .lock()
                .unwrap()
                .iter()
                .any(|(index, paths)| *index == 2 && paths.is_none())
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .any(|(index, paths)| *index == 2 && paths.is_none()),
            "expected retargeting ancestor symlink to trigger refresh"
        );
        events.lock().unwrap().clear();
        std::fs::write(home_b.join("sessions/switched.jsonl"), "{}\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if events.lock().unwrap().iter().any(|(index, _)| *index == 2) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            events.lock().unwrap().iter().any(|(index, _)| *index == 2),
            "expected file in switched ancestor symlink target to be observed"
        );
        events.lock().unwrap().clear();

        // Move a directory with an open SQLite DB + WAL into a static watch root.
        std::fs::rename(&staging_dir, &moved_root).unwrap();
        tokio::time::sleep(Duration::from_millis(2500)).await;
        events.lock().unwrap().clear();

        for step in ["commit-1", "commit-2"] {
            conn.execute("INSERT INTO items (val) VALUES (?1)", [step])
                .unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                if events.lock().unwrap().iter().any(|(index, _)| *index == 0) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            assert!(
                events.lock().unwrap().iter().any(|(index, _)| *index == 0),
                "expected open-handle WAL {step} to emit callback for moved-in static root"
            );
            events.lock().unwrap().clear();
        }
        drop(conn);

        // Create symlink at watch root and verify writes inside target_a are observed.
        std::os::unix::fs::symlink(&target_a, &symlink_root).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if events
                .lock()
                .unwrap()
                .iter()
                .any(|(index, paths)| *index == 1 && paths.is_none())
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .any(|(index, paths)| *index == 1 && paths.is_none()),
            "expected creating symlink watch root to trigger refresh"
        );
        events.lock().unwrap().clear();
        std::fs::write(target_a.join("a.jsonl"), "{}\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if events.lock().unwrap().iter().any(|(index, _)| *index == 1) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            events.lock().unwrap().iter().any(|(index, _)| *index == 1),
            "expected file in symlink target_a to be observed"
        );
        events.lock().unwrap().clear();

        // Replace symlink at watch root to target_b and verify target_b is observed.
        let replacement = watched_dir.join("linked-sessions.tmp");
        std::os::unix::fs::symlink(&target_b, &replacement).unwrap();
        std::fs::rename(&replacement, &symlink_root).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if events
                .lock()
                .unwrap()
                .iter()
                .any(|(index, paths)| *index == 1 && paths.is_none())
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .any(|(index, paths)| *index == 1 && paths.is_none()),
            "expected replacing symlink watch root to trigger refresh"
        );
        events.lock().unwrap().clear();
        std::fs::write(target_b.join("b.jsonl"), "{}\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if events.lock().unwrap().iter().any(|(index, _)| *index == 1) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            events.lock().unwrap().iter().any(|(index, _)| *index == 1),
            "expected file in replaced symlink target_b to be observed"
        );
        let _ = stop.send(true);
    }

    #[tokio::test]
    async fn dynamic_watch_roots_discover_new_profiles_without_watching_siblings() {
        let temp = tempfile::tempdir().unwrap();
        let env = crate::discovery::PathEnvironment {
            home: temp.path().to_path_buf(),
            cwd: temp.path().to_path_buf(),
            platform: "darwin".into(),
            variables: std::collections::HashMap::new(),
        };
        let antigravity = env.source("antigravity-cli").unwrap();
        let profiles = antigravity.antigravity_profiles.clone().unwrap();
        std::fs::create_dir_all(&profiles).unwrap();
        let codex_sessions = temp.path().join("codex-sessions");
        std::fs::create_dir_all(&codex_sessions).unwrap();
        std::fs::write(codex_sessions.join("existing.jsonl"), "{}\n").unwrap();

        let events = Arc::new(std::sync::Mutex::new(
            Vec::<(usize, Option<Vec<PathBuf>>)>::new(),
        ));
        let recorded = events.clone();
        let (stop, shutdown) = watch::channel(false);
        watch_paths(
            vec![
                antigravity.watch_spec(),
                WatchRoots::from(vec![codex_sessions.clone()]),
            ],
            Arc::new(move |index, paths| {
                recorded.lock().unwrap().push((index, paths));
            }),
            WatchHandle::default(),
            shutdown,
        )
        .unwrap();

        let new_acp = profiles.join("account-new/antigravity-acp");
        let new_conversations = new_acp.join("conversations");
        let new_brain = new_acp.join("brain/session");
        std::fs::create_dir_all(&new_conversations).unwrap();
        std::fs::create_dir_all(&new_brain).unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if events
                .lock()
                .unwrap()
                .iter()
                .any(|(index, paths)| *index == 0 && paths.is_none())
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .any(|(index, paths)| *index == 0 && paths.is_none()),
            "expected dynamic profile creation to reconcile and request a full refresh"
        );
        events.lock().unwrap().clear();

        // Writes under brain/ must not trigger any events, while a .db write under conversations/ must.
        std::fs::write(new_brain.join("output.txt"), "unrelated").unwrap();
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert!(
            events.lock().unwrap().is_empty(),
            "unexpected events for brain/: {:?}",
            *events.lock().unwrap()
        );

        let session_db = new_conversations.join("live.db");
        std::fs::write(&session_db, "sqlite").unwrap();
        let canonical_db = normalize_watch_path(&session_db);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let saw_db = events.lock().unwrap().iter().any(|(index, entry)| {
                *index == 0
                    && entry.as_ref().is_some_and(|paths| {
                        paths
                            .iter()
                            .any(|path| normalize_watch_path(path) == canonical_db)
                    })
            });
            if saw_db {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            events.lock().unwrap().iter().any(|(index, entry)| {
                *index == 0
                    && entry.as_ref().is_some_and(|paths| {
                        paths
                            .iter()
                            .any(|path| normalize_watch_path(path) == canonical_db)
                    })
            }),
            "expected newly discovered profile conversations/ write to dispatch: {:?}",
            *events.lock().unwrap()
        );
        #[cfg(target_os = "macos")]
        tokio::time::sleep(Duration::from_millis(2200)).await;
        assert!(
            events.lock().unwrap().iter().all(|(index, _)| *index == 0),
            "profile change must not emit spurious events for untouched sibling sources: {:?}",
            *events.lock().unwrap()
        );
        let _ = stop.send(true);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_antigravity_promotion_handles_backfill_overflow_reconcile_and_hot_wal_polling() {
        let cold_time = std::time::SystemTime::now() - HOT_FILE_WINDOW - Duration::from_secs(60);
        let age_file = |path: &Path| {
            std::fs::OpenOptions::new()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(cold_time)
                .unwrap();
        };

        let temp = tempfile::tempdir().unwrap();
        let env = crate::discovery::PathEnvironment {
            home: temp.path().to_path_buf(),
            cwd: temp.path().to_path_buf(),
            platform: "darwin".into(),
            variables: std::collections::HashMap::new(),
        };
        let source = env.source("antigravity").unwrap();
        std::fs::create_dir_all(&source.scan_path).unwrap();

        let summary_db = source.data_root.join("conversation_summaries.db");
        let summary_wal = PathBuf::from(format!("{}-wal", summary_db.display()));
        let summary_conn = rusqlite::Connection::open(&summary_db).unwrap();
        summary_conn
            .pragma_update(None, "journal_mode", "WAL")
            .unwrap();
        summary_conn
            .execute(
                "CREATE TABLE conversation_summaries (
                    conversation_id TEXT PRIMARY KEY,
                    title TEXT,
                    workspace_uris TEXT,
                    last_modified_time TEXT,
                    parent_conversation_id TEXT,
                    agent_name TEXT
                )",
                [],
            )
            .unwrap();

        // Seed 33 cold sessions (> BATCH_SIZE=32) so initial backfill spans 2 pages.
        let mut conns = Vec::new();
        let mut dbs = Vec::new();
        let mut wals = Vec::new();
        for i in 0..33 {
            let id = format!("cold-{i:02}");
            let db = source.scan_path.join(format!("{id}.db"));
            let wal = PathBuf::from(format!("{}-wal", db.display()));
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.pragma_update(None, "journal_mode", "WAL").unwrap();
            conn.execute_batch(include_str!("../agents/antigravity/fixture.sql"))
                .unwrap();
            summary_conn
                .execute(
                    "INSERT INTO conversation_summaries VALUES (?1, 'Old', '[]', '2026-01-01T00:00:00Z', NULL, NULL)",
                    [&id],
                )
                .unwrap();
            age_file(&db);
            age_file(&wal);
            conns.push(conn);
            dbs.push(db);
            wals.push(wal);
        }
        age_file(&summary_db);
        age_file(&summary_wal);

        let cache_path = temp.path().join("cache.db");
        let mut cache = crate::storage::Cache::open(Some(&cache_path)).unwrap();
        let mut scanner = crate::discovery::AgentScanner::new(
            source.clone(),
            cache_path,
            Arc::new(crate::pricing::Pricing::bundled()),
        );
        let mut pages = 0;
        let mut checkpoint = None;
        let mut tested_dirty = false;
        let mut dirty_db = None;
        loop {
            let mut batch = scanner
                .refresh_with_checkpoint(None, checkpoint.as_ref())
                .unwrap();
            cache
                .apply_checkpoint(
                    &mut batch.sessions,
                    &batch.removed,
                    "antigravity",
                    &batch.checkpoint,
                    batch.complete,
                )
                .unwrap();
            batch.on_reject.take();
            pages += 1;
            assert!(
                scanner.take_hot_paths().is_empty(),
                "initial backfill page {pages} must not promote cold historical sessions"
            );
            checkpoint = batch.checkpoint.clone();
            if !tested_dirty && !batch.complete {
                // Mid-backfill live summary update on an already-scanned session triggers
                // `read_dirty`, which must promote that changed session DB without promoting
                // subsequent cold backfill pages.
                tested_dirty = true;
                let scanned_id = batch.sessions[0].head.reference.session_id.clone();
                let scanned_db = batch.sessions[0].source.clone();
                summary_conn
                    .execute(
                        "UPDATE conversation_summaries SET title = 'MidBackfill' WHERE conversation_id = ?1",
                        [&scanned_id],
                    )
                    .unwrap();
                let mut dirty_batch = scanner
                    .refresh_with_checkpoint(
                        Some(std::slice::from_ref(&summary_wal)),
                        checkpoint.as_ref(),
                    )
                    .unwrap();
                cache
                    .apply_checkpoint(
                        &mut dirty_batch.sessions,
                        &dirty_batch.removed,
                        "antigravity",
                        &dirty_batch.checkpoint,
                        dirty_batch.complete,
                    )
                    .unwrap();
                dirty_batch.on_reject.take();
                let dirty_hot = scanner.take_hot_paths();
                assert_eq!(
                    dirty_hot,
                    vec![scanned_db.clone()],
                    "expected read_dirty during initial backfill to promote only the updated session DB"
                );
                dirty_db = Some(scanned_db);
                checkpoint = dirty_batch.checkpoint.clone();
                if dirty_batch.complete {
                    break;
                }
                continue;
            }
            if batch.complete {
                break;
            }
        }
        assert!(pages >= 2, "expected multi-page initial backfill");
        assert!(
            dirty_db.is_some(),
            "expected mid-backfill read_dirty path to run"
        );

        // Build ObservedState from the real watch_spec() and verify summary-promoted WAL is
        // polled on `poll_cold_sqlite = false` while an unpromoted cold sibling WAL is skipped.
        let normalized_sources = vec![normalize_watch_roots(source.watch_spec().resolve())];
        let initial_roots: Vec<NormalizedWatchRoot> =
            normalized_sources.iter().flatten().cloned().collect();
        let poll_scope = poll_scope_for_sources(&normalized_sources);
        let poll_roots = required_watch_targets(&initial_roots);
        // Re-age summary DB after the mid-backfill dirty test so the snapshot starts completely cold.
        age_file(&summary_db);
        age_file(&summary_wal);
        let mut observed = ObservedState::from_snapshot(
            metadata_snapshot(&poll_roots),
            &poll_scope,
            &std::collections::HashMap::new(),
            std::iter::empty(),
            None,
        );
        assert!(observed.hot_files.is_empty());

        summary_conn
            .execute(
                "UPDATE conversation_summaries SET last_modified_time = '2026-01-02T00:00:00Z' WHERE conversation_id = 'cold-00'",
                [],
            )
            .unwrap();
        let mut refreshed = scanner
            .refresh(Some(std::slice::from_ref(&summary_wal)))
            .unwrap();
        cache
            .apply_checkpoint(
                &mut refreshed.sessions,
                &refreshed.removed,
                "antigravity",
                &refreshed.checkpoint,
                refreshed.complete,
            )
            .unwrap();
        refreshed.on_reject.take();
        let promoted = scanner.take_hot_paths();
        assert_eq!(promoted, vec![dbs[0].clone()]);

        let handle = WatchHandle::default();
        handle.promote_paths(promoted);
        let touched = std::mem::take(&mut *handle.touched.lock().unwrap());
        let _ = refresh_recent(&mut observed, touched, &poll_scope, false);

        // Commit standalone WAL rows on both promoted cold-00 and unpromoted cold-01.
        for conn in [&conns[0], &conns[1]] {
            conn.execute(
                "INSERT INTO steps (idx, step_type, status, step_payload) VALUES (6, 999, 3, X'a00601')",
                [],
            )
            .unwrap();
        }
        let events = refresh_recent(
            &mut observed,
            std::collections::HashSet::new(),
            &poll_scope,
            false,
        );
        let modified: std::collections::BTreeSet<PathBuf> = events
            .into_iter()
            .filter(|(kind, _)| matches!(kind, EventKind::Modify(_)))
            .flat_map(|(_, paths)| paths)
            .collect();
        assert!(
            modified.contains(&normalize_watch_path(&wals[0])),
            "expected promoted cold-00 WAL to be polled with poll_cold_sqlite = false"
        );
        assert!(
            !modified.contains(&normalize_watch_path(&wals[1])),
            "expected unpromoted cold-01 WAL to be skipped with poll_cold_sqlite = false"
        );

        // Live full reconcile (`refresh(None)`) also promotes changed sessions.
        summary_conn
            .execute(
                "UPDATE conversation_summaries SET title = 'Retitled' WHERE conversation_id = 'cold-02'",
                [],
            )
            .unwrap();
        let mut reconciled = scanner.refresh(None).unwrap();
        cache
            .apply_checkpoint(
                &mut reconciled.sessions,
                &reconciled.removed,
                "antigravity",
                &reconciled.checkpoint,
                reconciled.complete,
            )
            .unwrap();
        reconciled.on_reject.take();
        assert!(scanner.take_hot_paths().contains(&dbs[2]));

        // Live summary overflow (>32 changed summaries) enters pagination and promotes page 1 + page 2.
        summary_conn
            .execute(
                "UPDATE conversation_summaries SET last_modified_time = '2026-01-03T00:00:00Z'",
                [],
            )
            .unwrap();
        let mut overflow_promoted = std::collections::HashSet::new();
        let mut first = scanner
            .refresh(Some(std::slice::from_ref(&summary_wal)))
            .unwrap();
        cache
            .apply_checkpoint(
                &mut first.sessions,
                &first.removed,
                "antigravity",
                &first.checkpoint,
                first.complete,
            )
            .unwrap();
        first.on_reject.take();
        assert!(!first.complete, "expected >32 summary updates to paginate");
        let page1_hot = scanner.take_hot_paths();
        assert!(
            !page1_hot.is_empty(),
            "expected overflow page 1 to promote changed sessions"
        );
        overflow_promoted.extend(page1_hot);
        let mut next_ckpt = first.checkpoint.clone();
        loop {
            let mut page = scanner
                .refresh_with_checkpoint(None, next_ckpt.as_ref())
                .unwrap();
            cache
                .apply_checkpoint(
                    &mut page.sessions,
                    &page.removed,
                    "antigravity",
                    &page.checkpoint,
                    page.complete,
                )
                .unwrap();
            page.on_reject.take();
            overflow_promoted.extend(scanner.take_hot_paths());
            next_ckpt = page.checkpoint.clone();
            if page.complete {
                break;
            }
        }
        for db in &dbs {
            assert!(
                overflow_promoted.contains(db),
                "expected overflow pagination to promote {}",
                db.display()
            );
        }

        // Warm restart from completed cache promotes only sessions whose source fingerprint changed,
        // ignoring sessions re-emitted solely due to a stale project identity resolver revision.
        summary_conn
            .execute(
                "UPDATE conversation_summaries SET title = 'Restarted' WHERE conversation_id = 'cold-05'",
                [],
            )
            .unwrap();
        let cache_conn = rusqlite::Connection::open(temp.path().join("cache.db")).unwrap();
        cache_conn
            .execute(
                "UPDATE sessions SET project_identity_resolver_revision = 'stale-rev' WHERE session_id = 'cold-06'",
                [],
            )
            .unwrap();
        drop(cache_conn);
        let mut restarted = crate::discovery::AgentScanner::new(
            source,
            temp.path().join("cache.db"),
            Arc::new(crate::pricing::Pricing::bundled()),
        );
        let mut warm_batch = restarted.refresh(None).unwrap();
        warm_batch.on_reject.take();
        assert!(
            warm_batch
                .sessions
                .iter()
                .any(|s| s.head.reference.session_id == "cold-06"),
            "expected stale identity revision to re-emit cold-06 in upserts"
        );
        let warm_promoted = restarted.take_hot_paths();
        assert!(
            warm_promoted.contains(&dbs[5]),
            "expected warm restart to promote changed cold-05 DB: {warm_promoted:?}"
        );
        assert!(
            !warm_promoted.contains(&dbs[6]),
            "expected warm restart not to promote unchanged cold-06 DB: {warm_promoted:?}"
        );
    }

    #[test]
    fn bounded_watch_roots_ignore_cursor_extensions_and_gemini_non_chat_subtrees() {
        let temp = tempfile::tempdir().unwrap();
        let ws = temp.path().join("workspaceStorage");
        let ws_hash = ws.join("hash1");
        let ws_ext = ws_hash.join("ms-python.python/cache/deep");
        std::fs::create_dir_all(&ws_ext).unwrap();
        let ws_json = ws_hash.join("workspace.json");
        let ws_db = ws_hash.join("state.vscdb");
        let ws_ext_file = ws_ext.join("noise.db");
        std::fs::write(&ws_json, "{}").unwrap();
        std::fs::write(&ws_db, "db").unwrap();
        std::fs::write(&ws_ext_file, "noise").unwrap();

        let gemini = temp.path().join("gemini-tmp");
        let gemini_hash = gemini.join("projhash");
        let gemini_chats = gemini_hash.join("chats");
        let gemini_subagent = gemini_chats.join("sess-1");
        let gemini_deep = gemini_subagent.join("too-deep");
        let gemini_cache = gemini_hash.join("checkpoints/sub");
        std::fs::create_dir_all(&gemini_deep).unwrap();
        std::fs::create_dir_all(&gemini_cache).unwrap();
        let project_root = gemini_hash.join(".project_root");
        let chat_file = gemini_chats.join("chat.json");
        let sub_file = gemini_subagent.join("sub.json");
        let too_deep_file = gemini_deep.join("extra.json");
        let cache_file = gemini_cache.join("checkpoint.json");
        for f in [
            &project_root,
            &chat_file,
            &sub_file,
            &too_deep_file,
            &cache_file,
        ] {
            std::fs::write(f, "{}").unwrap();
        }

        let sources = vec![
            vec![
                WatchRoot::recursive(ws.clone())
                    .with_sqlite_polling()
                    .with_max_depth(2),
            ],
            vec![
                WatchRoot::recursive(gemini.clone())
                    .with_max_depth(4)
                    .with_nested_dir("chats"),
            ],
        ];
        let calls = std::sync::Mutex::new(Vec::<(usize, Option<Vec<PathBuf>>)>::new());
        let record = |index: usize, paths: Option<Vec<PathBuf>>| {
            calls.lock().unwrap().push((index, paths));
        };
        let take = |event: &notify::Event| {
            dispatch(&sources, event, &record);
            std::mem::take(&mut *calls.lock().unwrap())
        };

        // In-scope files dispatch; extension caches and non-chats subtrees do not.
        for path in [&ws_json, &ws_db] {
            assert_eq!(
                take(
                    &notify::Event::new(EventKind::Modify(notify::event::ModifyKind::Data(
                        notify::event::DataChange::Any,
                    )))
                    .add_path(path.clone())
                )
                .len(),
                1
            );
        }
        assert!(
            take(
                &notify::Event::new(EventKind::Modify(notify::event::ModifyKind::Data(
                    notify::event::DataChange::Any,
                )))
                .add_path(ws_ext_file.clone())
            )
            .is_empty()
        );
        for path in [&project_root, &chat_file, &sub_file] {
            assert_eq!(
                take(
                    &notify::Event::new(EventKind::Modify(notify::event::ModifyKind::Data(
                        notify::event::DataChange::Any,
                    )))
                    .add_path(path.clone())
                )
                .len(),
                1
            );
        }
        for path in [&too_deep_file, &cache_file] {
            assert!(
                take(
                    &notify::Event::new(EventKind::Modify(notify::event::ModifyKind::Data(
                        notify::event::DataChange::Any,
                    )))
                    .add_path(path.clone())
                )
                .is_empty()
            );
        }

        // Removing a deep extension directory inside workspaceStorage must not reset watches,
        // and removing a workspace dir must only scope the reset to workspaceStorage (not gemini).
        let normalized = normalize_watch_sources(&sources);
        let ext_removed = notify::Event::new(EventKind::Remove(notify::event::RemoveKind::Folder))
            .add_path(ws_ext.clone());
        let ext_norm = vec![normalize_watch_path(&ws_ext)];
        let ext_lit = vec![normalize_link_path(&ws_ext)];
        assert!(affected_reset_roots(&normalized, &ext_removed, &ext_norm, &ext_lit).is_empty());

        let ws_removed = notify::Event::new(EventKind::Remove(notify::event::RemoveKind::Folder))
            .add_path(ws_hash.clone());
        let ws_norm = vec![normalize_watch_path(&ws_hash)];
        let ws_lit = vec![normalize_link_path(&ws_hash)];
        let scoped = affected_reset_roots(&normalized, &ws_removed, &ws_norm, &ws_lit);
        assert!(!scoped.all);
        assert!(scoped.roots.contains(&normalize_watch_path(&ws)));
        assert!(!scoped.roots.contains(&normalize_watch_path(&gemini)));

        #[cfg(target_os = "macos")]
        {
            let roots: Vec<_> = normalized.iter().flatten().cloned().collect();
            let poll_roots = required_watch_targets(&roots);
            let snap = metadata_snapshot(&poll_roots);
            assert!(snap.contains_key(&normalize_watch_path(&ws_json)));
            assert!(snap.contains_key(&normalize_watch_path(&ws_db)));
            assert!(!snap.contains_key(&normalize_watch_path(&ws_ext_file)));
            assert!(!snap.contains_key(&normalize_watch_path(&ws_hash.join("ms-python.python"))));
            assert!(snap.contains_key(&normalize_watch_path(&project_root)));
            assert!(snap.contains_key(&normalize_watch_path(&chat_file)));
            assert!(snap.contains_key(&normalize_watch_path(&sub_file)));
            assert!(!snap.contains_key(&normalize_watch_path(&too_deep_file)));
            assert!(!snap.contains_key(&normalize_watch_path(&cache_file)));

            let poll_scope = poll_scope_for_sources(&normalized);
            assert!(poll_scope.matches_sqlite_dir(&normalize_watch_path(&ws_db)));
            assert!(!poll_scope.matches_sqlite_dir(&normalize_watch_path(&ws_ext_file)));
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn macos_watch_paths_returns_without_blocking_on_initial_snapshot() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("sessions");
        std::fs::create_dir_all(&root).unwrap();
        for i in 0..200 {
            std::fs::write(root.join(format!("s-{i}.jsonl")), "{}\n").unwrap();
        }
        let (stop, shutdown) = watch::channel(false);
        let (_registration, snapshot) = watch_paths(
            vec![WatchRoots::from(vec![root])],
            Arc::new(|_, _| {}),
            WatchHandle::default(),
            shutdown,
        )
        .unwrap();
        assert_eq!(snapshot, Duration::ZERO);
        let _ = stop.send(true);
    }
}
