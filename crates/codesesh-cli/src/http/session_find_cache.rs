use codesesh_core::{
    model::SessionReference,
    search::{SessionFindIndex, SessionFindVersion},
};
use std::{
    collections::HashMap,
    sync::{Arc, Condvar, Mutex},
};

pub(super) const DEFAULT_MAX_ENTRIES: usize = 8;
pub(super) const DEFAULT_MAX_BYTES: usize = 32 * 1024 * 1024;
pub(super) const DEFAULT_TTL_MS: i64 = 5 * 60_000;

#[cfg(test)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct SessionFindCacheStats {
    pub(super) hits: usize,
    pub(super) misses: usize,
    pub(super) coalesced: usize,
    pub(super) builds: usize,
    pub(super) extensions: usize,
    pub(super) fallbacks: usize,
}

pub(super) enum BuildOutcome {
    Built(Arc<SessionFindIndex>),
    Extended(Arc<SessionFindIndex>),
    Oversized,
}

enum InFlightState {
    Running,
    Ready(Option<Arc<SessionFindIndex>>),
    Failed(String),
}

struct InFlight {
    state: Mutex<InFlightState>,
    done: Condvar,
}

impl InFlight {
    fn new() -> Self {
        Self {
            state: Mutex::new(InFlightState::Running),
            done: Condvar::new(),
        }
    }
}

struct CachedSessionFindEntry {
    version: SessionFindVersion,
    index: Arc<SessionFindIndex>,
    bytes: usize,
    last_access_ms: i64,
    access_seq: u64,
}

pub(super) struct SessionFindCache {
    max_entries: usize,
    max_bytes: usize,
    ttl_ms: i64,
    total_bytes: usize,
    next_seq: u64,
    entries: HashMap<SessionReference, CachedSessionFindEntry>,
    in_flight: Vec<(SessionReference, SessionFindVersion, Arc<InFlight>)>,
    #[cfg(test)]
    stats: SessionFindCacheStats,
}

impl Default for SessionFindCache {
    fn default() -> Self {
        Self::with_limits(DEFAULT_MAX_ENTRIES, DEFAULT_MAX_BYTES, DEFAULT_TTL_MS)
    }
}

impl SessionFindCache {
    pub(super) fn with_limits(max_entries: usize, max_bytes: usize, ttl_ms: i64) -> Self {
        Self {
            max_entries,
            max_bytes,
            ttl_ms,
            total_bytes: 0,
            next_seq: 0,
            entries: HashMap::new(),
            in_flight: Vec::new(),
            #[cfg(test)]
            stats: SessionFindCacheStats::default(),
        }
    }

    pub(super) fn prune(&mut self, now_ms: i64) {
        let ttl_ms = self.ttl_ms;
        let mut retained_bytes = 0usize;
        self.entries.retain(|_, entry| {
            let alive = entry.last_access_ms.saturating_add(ttl_ms) > now_ms;
            if alive {
                retained_bytes = retained_bytes.saturating_add(entry.bytes);
            }
            alive
        });
        self.total_bytes = retained_bytes;
    }

    fn get(
        &mut self,
        reference: &SessionReference,
        version: &SessionFindVersion,
        now_ms: i64,
    ) -> Option<Arc<SessionFindIndex>> {
        self.prune(now_ms);
        let entry = self.entries.get_mut(reference)?;
        if entry.version != *version {
            return None;
        }
        self.next_seq = self.next_seq.saturating_add(1);
        entry.last_access_ms = now_ms;
        entry.access_seq = self.next_seq;
        Some(Arc::clone(&entry.index))
    }

    fn remove(&mut self, reference: &SessionReference) {
        if let Some(removed) = self.entries.remove(reference) {
            self.total_bytes = self.total_bytes.saturating_sub(removed.bytes);
        }
    }

    fn insert(
        &mut self,
        reference: SessionReference,
        version: SessionFindVersion,
        index: Arc<SessionFindIndex>,
        now_ms: i64,
    ) {
        self.prune(now_ms);
        let bytes = index.estimated_bytes();
        if self.max_entries == 0 || bytes > self.max_bytes {
            self.remove(&reference);
            return;
        }
        if let Some(existing) = self.entries.get(&reference)
            && existing.version.max_rowid > version.max_rowid
        {
            return;
        }
        self.remove(&reference);
        while !self.entries.is_empty()
            && (self.entries.len() >= self.max_entries
                || self.total_bytes.saturating_add(bytes) > self.max_bytes)
        {
            let Some(lru_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.access_seq)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.remove(&lru_key);
        }
        self.next_seq = self.next_seq.saturating_add(1);
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        self.entries.insert(
            reference,
            CachedSessionFindEntry {
                version,
                index,
                bytes,
                last_access_ms: now_ms,
                access_seq: self.next_seq,
            },
        );
    }

    #[cfg(test)]
    pub(super) fn stats(&self) -> SessionFindCacheStats {
        self.stats
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    pub(super) fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    #[cfg(test)]
    pub(super) fn contains(&self, reference: &SessionReference) -> bool {
        self.entries.contains_key(reference)
    }
}

struct InFlightGuard<'a> {
    cache: &'a Mutex<SessionFindCache>,
    reference: SessionReference,
    version: SessionFindVersion,
    slot: Arc<InFlight>,
    completed: bool,
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        if let Ok(mut guard) = self.cache.lock() {
            guard
                .in_flight
                .retain(|(r, v, _)| r != &self.reference || v != &self.version);
        }
        if let Ok(mut state) = self.slot.state.lock() {
            *state = InFlightState::Failed("session find index computation aborted".into());
            self.slot.done.notify_all();
        }
    }
}

enum FlightRole {
    Hit(Arc<SessionFindIndex>),
    Leader {
        slot: Arc<InFlight>,
        previous: Option<(SessionFindVersion, Arc<SessionFindIndex>)>,
        max_bytes: usize,
    },
    Follower(Arc<InFlight>),
}

pub(super) fn get_or_build(
    cache: &Mutex<SessionFindCache>,
    reference: &SessionReference,
    version: &SessionFindVersion,
    now_ms: i64,
    build: impl FnOnce(
        Option<(SessionFindVersion, Arc<SessionFindIndex>)>,
        usize,
    ) -> anyhow::Result<BuildOutcome>,
) -> anyhow::Result<Option<Arc<SessionFindIndex>>> {
    let role = {
        let mut guard = cache
            .lock()
            .map_err(|_| anyhow::anyhow!("session find cache poisoned"))?;
        if let Some(index) = guard.get(reference, version, now_ms) {
            #[cfg(test)]
            {
                guard.stats.hits += 1;
            }
            FlightRole::Hit(index)
        } else if let Some(existing) = guard
            .in_flight
            .iter()
            .find(|(r, v, _)| r == reference && v == version)
            .map(|(_, _, slot)| Arc::clone(slot))
        {
            #[cfg(test)]
            {
                guard.stats.coalesced += 1;
            }
            FlightRole::Follower(existing)
        } else {
            #[cfg(test)]
            {
                guard.stats.misses += 1;
            }
            let previous = guard
                .entries
                .get(reference)
                .map(|entry| (entry.version.clone(), Arc::clone(&entry.index)));
            let max_bytes = guard.max_bytes;
            let slot = Arc::new(InFlight::new());
            guard
                .in_flight
                .push((reference.clone(), version.clone(), Arc::clone(&slot)));
            FlightRole::Leader {
                slot,
                previous,
                max_bytes,
            }
        }
    };

    let (slot, previous, max_bytes) = match role {
        FlightRole::Hit(index) => return Ok(Some(index)),
        FlightRole::Follower(existing) => {
            let mut state = existing
                .state
                .lock()
                .map_err(|_| anyhow::anyhow!("session find flight poisoned"))?;
            while matches!(*state, InFlightState::Running) {
                state = existing
                    .done
                    .wait(state)
                    .map_err(|_| anyhow::anyhow!("session find flight poisoned"))?;
            }
            return match &*state {
                InFlightState::Ready(index) => Ok(index.clone()),
                InFlightState::Failed(message) => anyhow::bail!("{message}"),
                InFlightState::Running => unreachable!(),
            };
        }
        FlightRole::Leader {
            slot,
            previous,
            max_bytes,
        } => (slot, previous, max_bytes),
    };

    let mut guard = InFlightGuard {
        cache,
        reference: reference.clone(),
        version: version.clone(),
        slot: Arc::clone(&slot),
        completed: false,
    };

    let outcome = build(previous, max_bytes);
    let resolved: anyhow::Result<Option<Arc<SessionFindIndex>>> = match outcome {
        Ok(BuildOutcome::Built(index)) => {
            let mut cache_guard = cache
                .lock()
                .map_err(|_| anyhow::anyhow!("session find cache poisoned"))?;
            cache_guard
                .in_flight
                .retain(|(r, v, _)| r != reference || v != version);
            #[cfg(test)]
            {
                cache_guard.stats.builds += 1;
            }
            cache_guard.insert(
                reference.clone(),
                version.clone(),
                Arc::clone(&index),
                now_ms,
            );
            Ok(Some(index))
        }
        Ok(BuildOutcome::Extended(index)) => {
            let mut cache_guard = cache
                .lock()
                .map_err(|_| anyhow::anyhow!("session find cache poisoned"))?;
            cache_guard
                .in_flight
                .retain(|(r, v, _)| r != reference || v != version);
            #[cfg(test)]
            {
                cache_guard.stats.extensions += 1;
            }
            cache_guard.insert(
                reference.clone(),
                version.clone(),
                Arc::clone(&index),
                now_ms,
            );
            Ok(Some(index))
        }
        Ok(BuildOutcome::Oversized) => {
            let mut cache_guard = cache
                .lock()
                .map_err(|_| anyhow::anyhow!("session find cache poisoned"))?;
            cache_guard
                .in_flight
                .retain(|(r, v, _)| r != reference || v != version);
            #[cfg(test)]
            {
                cache_guard.stats.fallbacks += 1;
            }
            cache_guard.remove(reference);
            Ok(None)
        }
        Err(error) => {
            if let Ok(mut cache_guard) = cache.lock() {
                cache_guard
                    .in_flight
                    .retain(|(r, v, _)| r != reference || v != version);
            }
            Err(error)
        }
    };

    if let Ok(mut state) = slot.state.lock() {
        *state = match &resolved {
            Ok(index) => InFlightState::Ready(index.clone()),
            Err(error) => InFlightState::Failed(error.to_string()),
        };
        slot.done.notify_all();
    }
    guard.completed = true;
    resolved
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Barrier,
        atomic::{AtomicUsize, Ordering},
    };

    fn make_ref(id: &str) -> SessionReference {
        SessionReference {
            source_node_id: "local".into(),
            agent_name: "codex".into(),
            session_id: id.into(),
        }
    }

    fn make_version(count: usize, rowid: i64, digest: &str) -> SessionFindVersion {
        SessionFindVersion {
            message_count: count,
            max_message_index: Some(count as i64 - 1),
            max_rowid: Some(rowid),
            tail_digest: Some(digest.into()),
        }
    }

    fn build_index_with_body(body: &str) -> Arc<SessionFindIndex> {
        let cache = codesesh_core::storage::Cache::open(None).unwrap();
        let db = cache.connection();
        let reference = make_ref("tmp");
        db.execute(
            "INSERT INTO sessions(source_node_id,agent_name,session_id,title,directory,project_identity_kind,project_identity_key,project_display_name,time_created,time_updated,activity_time,message_count,total_input_tokens,total_output_tokens,total_cost) VALUES('local','codex','tmp','title','/repo','path','/repo','repo',1,2,2,1,0,0,0)",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO messages(source_node_id,agent_name,session_id,message_index,message_id,role,time_created,parts_json,parts_format_version,content_chain_digest,content_text) VALUES('local','codex','tmp',0,'m0','assistant',1,json_array(json_object('type','text','text',?)),1,'d0','')",
            [body],
        )
        .unwrap();
        Arc::new(
            codesesh_core::search::build_session_find_index(db, &reference, 32 * 1024 * 1024)
                .unwrap()
                .unwrap(),
        )
    }

    #[test]
    fn evicts_lru_by_entry_count() {
        let cache = Mutex::new(SessionFindCache::with_limits(2, 1024 * 1024, 60_000));
        let ra = make_ref("a");
        let rb = make_ref("b");
        let rc = make_ref("c");
        let va = make_version(1, 1, "da");
        let vb = make_version(1, 2, "db");
        let vc = make_version(1, 3, "dc");

        get_or_build(&cache, &ra, &va, 1_000, |_, _| {
            Ok(BuildOutcome::Built(build_index_with_body("alpha")))
        })
        .unwrap();
        get_or_build(&cache, &rb, &vb, 1_000, |_, _| {
            Ok(BuildOutcome::Built(build_index_with_body("beta")))
        })
        .unwrap();
        // Touch `a` so `b` becomes least-recently-used.
        get_or_build(&cache, &ra, &va, 1_000, |_, _| {
            panic!("expected cache hit for a")
        })
        .unwrap();
        get_or_build(&cache, &rc, &vc, 1_000, |_, _| {
            Ok(BuildOutcome::Built(build_index_with_body("gamma")))
        })
        .unwrap();

        let guard = cache.lock().unwrap();
        assert_eq!(guard.len(), 2);
        assert!(guard.contains(&ra));
        assert!(!guard.contains(&rb));
        assert!(guard.contains(&rc));
        assert_eq!(guard.stats().hits, 1);
        assert_eq!(guard.stats().builds, 3);
    }

    #[test]
    fn evicts_lru_by_byte_budget_and_skips_oversized() {
        let sample = build_index_with_body(&"x".repeat(400));
        let one_size = sample.estimated_bytes();
        // Allow ~1.5 entries so inserting a second entry evicts the first.
        let cache = Mutex::new(SessionFindCache::with_limits(
            8,
            one_size + one_size / 2,
            60_000,
        ));
        let ra = make_ref("a");
        let rb = make_ref("b");
        let rc = make_ref("c");
        let va = make_version(1, 1, "da");
        let vb = make_version(1, 2, "db");
        let vc = make_version(1, 3, "dc");

        get_or_build(&cache, &ra, &va, 1_000, |_, _| {
            Ok(BuildOutcome::Built(Arc::clone(&sample)))
        })
        .unwrap();
        get_or_build(&cache, &rb, &vb, 1_000, |_, _| {
            Ok(BuildOutcome::Built(Arc::clone(&sample)))
        })
        .unwrap();
        {
            let guard = cache.lock().unwrap();
            assert_eq!(guard.len(), 1);
            assert!(!guard.contains(&ra));
            assert!(guard.contains(&rb));
            assert!(guard.total_bytes() <= one_size + one_size / 2);
        }

        let oversized =
            get_or_build(&cache, &rc, &vc, 1_000, |_, _| Ok(BuildOutcome::Oversized)).unwrap();
        assert!(oversized.is_none());
        let guard = cache.lock().unwrap();
        assert!(!guard.contains(&rc));
        assert_eq!(guard.stats().fallbacks, 1);
    }

    #[test]
    fn expires_entries_after_inactivity_ttl() {
        let cache = Mutex::new(SessionFindCache::with_limits(8, 1024 * 1024, 5_000));
        let ra = make_ref("a");
        let va = make_version(1, 1, "da");

        get_or_build(&cache, &ra, &va, 1_000, |_, _| {
            Ok(BuildOutcome::Built(build_index_with_body("alpha")))
        })
        .unwrap();
        // Access at t=4_000 refreshes inactivity TTL to t=9_000.
        get_or_build(&cache, &ra, &va, 4_000, |_, _| panic!("should hit")).unwrap();
        {
            let mut guard = cache.lock().unwrap();
            guard.prune(8_999);
            assert_eq!(guard.len(), 1);
            guard.prune(9_000);
            assert_eq!(guard.len(), 0);
            assert_eq!(guard.total_bytes(), 0);
        }
    }

    #[test]
    fn coalesces_concurrent_cold_misses_into_single_build() {
        let cache = Arc::new(Mutex::new(SessionFindCache::default()));
        let reference = make_ref("shared");
        let version = make_version(1, 10, "d10");
        let build_calls = Arc::new(AtomicUsize::new(0));
        let threads = 6usize;
        let start_barrier = Arc::new(Barrier::new(threads));

        let handles: Vec<_> = (0..threads)
            .map(|_| {
                let cache = Arc::clone(&cache);
                let reference = reference.clone();
                let version = version.clone();
                let build_calls = Arc::clone(&build_calls);
                let start_barrier = Arc::clone(&start_barrier);
                std::thread::spawn(move || {
                    start_barrier.wait();
                    get_or_build(&cache, &reference, &version, 1_000, |_, _| {
                        build_calls.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(40));
                        Ok(BuildOutcome::Built(build_index_with_body("shared needle")))
                    })
                    .unwrap()
                    .unwrap()
                })
            })
            .collect();

        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        for result in &results {
            assert_eq!(result.search("needle"), vec![0]);
            assert!(Arc::ptr_eq(&results[0], result));
        }
        assert_eq!(build_calls.load(Ordering::SeqCst), 1);
        let stats = cache.lock().unwrap().stats();
        assert_eq!(stats.builds, 1);
        assert_eq!(stats.misses, 1);
        assert_eq!(stats.coalesced + stats.hits, threads - 1);
    }
}
