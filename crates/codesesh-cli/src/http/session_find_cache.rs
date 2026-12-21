use codesesh_core::{
    model::SessionReference,
    search::{SessionFindIndex, SessionFindVersion},
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::sync::watch;

pub(super) const DEFAULT_MAX_ENTRIES: usize = 8;
pub(super) const DEFAULT_MAX_BYTES: usize = 32 * 1024 * 1024;
pub(super) const DEFAULT_TTL_MS: i64 = 5 * 60_000;

#[derive(Clone)]
pub(super) enum CachedFindValue {
    Index(Arc<SessionFindIndex>),
    Oversized,
}

impl CachedFindValue {
    fn estimated_bytes(&self) -> usize {
        match self {
            Self::Index(index) => index.estimated_bytes(),
            Self::Oversized => 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum FlightError {
    Busy,
    Failed,
}

pub(super) type FlightResult = Result<CachedFindValue, FlightError>;
type FlightSender = watch::Sender<Option<FlightResult>>;
pub(super) type FlightReceiver = watch::Receiver<Option<FlightResult>>;

/// Monotonic ordering stamp `(snapshot_revision, flight_seq)` so truncation, rewind,
/// or SQLite `VACUUM` (where `max_rowid` decreases) always replaces older entries while
/// stale concurrent builds cannot overwrite newer snapshots.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct CacheStamp(u64, u64);

struct CachedSessionFindEntry {
    version: SessionFindVersion,
    stamp: CacheStamp,
    value: CachedFindValue,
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
    in_flight: Vec<(SessionReference, SessionFindVersion, FlightReceiver)>,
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

    pub(super) fn lookup(
        &mut self,
        reference: &SessionReference,
        version: &SessionFindVersion,
        now_ms: i64,
    ) -> Option<CachedFindValue> {
        self.prune(now_ms);
        let entry = self.entries.get_mut(reference)?;
        if entry.version != *version {
            return None;
        }
        self.next_seq = self.next_seq.saturating_add(1);
        entry.last_access_ms = now_ms;
        entry.access_seq = self.next_seq;
        Some(entry.value.clone())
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
        stamp: CacheStamp,
        value: CachedFindValue,
        now_ms: i64,
    ) {
        self.prune(now_ms);
        let bytes = value.estimated_bytes();
        if self.max_entries == 0 || bytes > self.max_bytes {
            self.remove(&reference);
            return;
        }
        if let Some(existing) = self.entries.get(&reference)
            && existing.stamp > stamp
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
                stamp,
                value,
                bytes,
                last_access_ms: now_ms,
                access_seq: self.next_seq,
            },
        );
    }
}

pub(super) struct FlightLeader {
    cache: Arc<Mutex<SessionFindCache>>,
    reference: SessionReference,
    version: SessionFindVersion,
    stamp: CacheStamp,
    tx: FlightSender,
    completed: bool,
    pub(super) previous: Option<(SessionFindVersion, Arc<SessionFindIndex>)>,
    pub(super) max_bytes: usize,
}

impl FlightLeader {
    pub(super) fn complete(mut self, result: FlightResult, now_ms: i64) {
        if let Ok(mut guard) = self.cache.lock() {
            guard
                .in_flight
                .retain(|(r, v, _)| r != &self.reference || v != &self.version);
            if let Ok(value) = &result {
                guard.insert(
                    self.reference.clone(),
                    self.version.clone(),
                    self.stamp,
                    value.clone(),
                    now_ms,
                );
            }
        }
        let _ = self.tx.send(Some(result));
        self.completed = true;
    }
}

impl Drop for FlightLeader {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        if let Ok(mut guard) = self.cache.lock() {
            guard
                .in_flight
                .retain(|(r, v, _)| r != &self.reference || v != &self.version);
        }
        let _ = self.tx.send(Some(Err(FlightError::Failed)));
    }
}

pub(super) enum Flight {
    Ready(CachedFindValue),
    Leader(Box<FlightLeader>),
    Follower(FlightReceiver),
}

pub(super) fn acquire_flight(
    cache: &Arc<Mutex<SessionFindCache>>,
    reference: &SessionReference,
    version: &SessionFindVersion,
    snapshot_revision: u64,
    now_ms: i64,
) -> anyhow::Result<Flight> {
    let mut guard = cache
        .lock()
        .map_err(|_| anyhow::anyhow!("session find cache poisoned"))?;
    if let Some(value) = guard.lookup(reference, version, now_ms) {
        return Ok(Flight::Ready(value));
    }
    if let Some(rx) = guard
        .in_flight
        .iter()
        .find(|(r, v, _)| r == reference && v == version)
        .map(|(_, _, rx)| rx.clone())
    {
        return Ok(Flight::Follower(rx));
    }
    guard.next_seq = guard.next_seq.saturating_add(1);
    let stamp = CacheStamp(snapshot_revision, guard.next_seq);
    let previous = guard
        .entries
        .get(reference)
        .and_then(|entry| match &entry.value {
            CachedFindValue::Index(index) => Some((entry.version.clone(), Arc::clone(index))),
            CachedFindValue::Oversized => None,
        });
    let max_bytes = guard.max_bytes;
    let (tx, rx) = watch::channel(None);
    guard
        .in_flight
        .push((reference.clone(), version.clone(), rx));
    Ok(Flight::Leader(Box::new(FlightLeader {
        cache: Arc::clone(cache),
        reference: reference.clone(),
        version: version.clone(),
        stamp,
        tx,
        completed: false,
        previous,
        max_bytes,
    })))
}

pub(super) async fn wait_flight(mut rx: FlightReceiver) -> FlightResult {
    loop {
        if let Some(outcome) = rx.borrow_and_update().clone() {
            return outcome;
        }
        if rx.changed().await.is_err() {
            return Err(FlightError::Failed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            codesesh_core::search::build_session_find_index(db, &reference, DEFAULT_MAX_BYTES)
                .unwrap()
                .unwrap(),
        )
    }

    #[test]
    fn replaces_entry_on_truncation_or_vacuum_and_rejects_stale_concurrent_insert() {
        let cache = Arc::new(Mutex::new(SessionFindCache::default()));
        let r = make_ref("s1");
        let v_initial = make_version(10, 500, "d10");
        let v_rewound = make_version(3, 12, "d3");

        // Initial build at revision 1.
        let Flight::Leader(l1) = acquire_flight(&cache, &r, &v_initial, 1, 1_000).unwrap() else {
            panic!("expected leader");
        };
        l1.complete(
            Ok(CachedFindValue::Index(build_index_with_body(
                "before rewind",
            ))),
            1_000,
        );

        // Concurrent older flight started at revision 1, while revision 2 rewinds with lower rowid.
        let v_stale = make_version(11, 600, "d11");
        let Flight::Leader(stale_leader) = acquire_flight(&cache, &r, &v_stale, 1, 1_010).unwrap()
        else {
            panic!("expected leader for stale flight");
        };
        let Flight::Leader(rewound_leader) =
            acquire_flight(&cache, &r, &v_rewound, 2, 1_020).unwrap()
        else {
            panic!("expected leader for rewound flight");
        };
        rewound_leader.complete(
            Ok(CachedFindValue::Index(build_index_with_body(
                "after rewind",
            ))),
            1_020,
        );
        // Stale flight completes afterwards; must NOT overwrite the rewound revision-2 entry.
        stale_leader.complete(
            Ok(CachedFindValue::Index(build_index_with_body("stale"))),
            1_030,
        );

        let hit = cache.lock().unwrap().lookup(&r, &v_rewound, 1_040);
        match hit {
            Some(CachedFindValue::Index(idx)) => {
                assert_eq!(idx.search("after rewind"), vec![0]);
            }
            _ => panic!("expected rewound entry to remain cached"),
        }
    }

    #[test]
    fn negatively_caches_oversized_until_version_changes() {
        let cache = Arc::new(Mutex::new(SessionFindCache::default()));
        let r = make_ref("huge");
        let v1 = make_version(100, 100, "d100");
        let v2 = make_version(10, 10, "d10");

        let Flight::Leader(leader) = acquire_flight(&cache, &r, &v1, 1, 1_000).unwrap() else {
            panic!("expected leader");
        };
        leader.complete(Ok(CachedFindValue::Oversized), 1_000);

        // Same version returns Ready(Oversized) immediately without rebuilding.
        assert!(matches!(
            acquire_flight(&cache, &r, &v1, 1, 2_000).unwrap(),
            Flight::Ready(CachedFindValue::Oversized)
        ));
        // Version change invalidates the negative cache entry.
        assert!(matches!(
            acquire_flight(&cache, &r, &v2, 2, 3_000).unwrap(),
            Flight::Leader(_)
        ));
    }

    #[test]
    fn enforces_lru_entry_byte_budget_and_ttl() {
        let sample = build_index_with_body(&"x".repeat(400));
        let one_size = sample.estimated_bytes();
        let cache = Arc::new(Mutex::new(SessionFindCache::with_limits(
            2,
            one_size + one_size / 2,
            5_000,
        )));
        let ra = make_ref("a");
        let rb = make_ref("b");
        let va = make_version(1, 1, "da");
        let vb = make_version(1, 2, "db");

        let Flight::Leader(la) = acquire_flight(&cache, &ra, &va, 1, 1_000).unwrap() else {
            panic!("expected leader");
        };
        la.complete(Ok(CachedFindValue::Index(Arc::clone(&sample))), 1_000);

        // Inserting `b` exceeds byte budget and evicts `a`.
        let Flight::Leader(lb) = acquire_flight(&cache, &rb, &vb, 1, 1_000).unwrap() else {
            panic!("expected leader");
        };
        lb.complete(Ok(CachedFindValue::Index(Arc::clone(&sample))), 1_000);

        assert!(cache.lock().unwrap().lookup(&ra, &va, 2_000).is_none());
        assert!(cache.lock().unwrap().lookup(&rb, &vb, 2_000).is_some());
        // Expires after 5_000ms of inactivity from last access at 2_000.
        assert!(cache.lock().unwrap().lookup(&rb, &vb, 7_000).is_none());
    }
}
