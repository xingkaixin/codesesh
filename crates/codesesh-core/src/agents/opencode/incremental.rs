use super::*;
use sha2::{Digest, Sha256};
use std::{
    path::PathBuf,
    sync::{LazyLock, Mutex},
};

type RootFingerprintCacheKey = (PathBuf, String, bool);
type RootFingerprintCacheEntry = (crate::agents::SqliteWalTableState, HashMap<String, String>);

static ROOT_FINGERPRINT_CACHE: LazyLock<
    Mutex<HashMap<RootFingerprintCacheKey, RootFingerprintCacheEntry>>,
> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn relevant_tables_for_layout(db: &Connection, layout: &Layout) -> Result<&'static [&'static str]> {
    Ok(match layout {
        Layout::V1 => &["session", "message", "part"],
        Layout::V2 => {
            if table(db, "session")? {
                &["session_v2", "session_message", "session_part", "kv"]
            } else {
                &["session_v2", "session_message", "session_part"]
            }
        }
        Layout::Migrating(_) => &[
            "session_v2",
            "session_message",
            "session_part",
            "session",
            "message",
            "part",
            "kv",
        ],
    })
}

#[derive(Default)]
pub struct DatabaseSnapshot {
    pub present: bool,
    pub sessions: Vec<ParsedSession>,
    pub upserts: Vec<ParsedSession>,
    pub removed: Vec<SessionReference>,
    #[cfg(test)]
    pub decoded: Vec<SessionReference>,
    pub(super) fingerprints: HashMap<String, String>,
    pub(super) base_details: HashMap<String, SessionDetail>,
    pub(super) raw_usage: HashMap<String, SessionStats>,
    compacted: bool,
    source_path: Option<PathBuf>,
    agent: String,
    supports_v2: bool,
    wal_state: Option<crate::agents::SqliteWalTableState>,
}

impl DatabaseSnapshot {
    pub fn release_bodies(&mut self) {
        for session in &mut self.sessions {
            session.detail.messages = Vec::new();
            session.detail.file_activity = Vec::new();
        }
        for detail in self.base_details.values_mut() {
            detail.messages = Vec::new();
            detail.file_activity = Vec::new();
        }
        self.upserts = Vec::new();
        self.compacted = true;
    }
}

#[cfg(test)]
pub fn refresh(
    root: &Path,
    pricing: &Pricing,
    previous: Option<&DatabaseSnapshot>,
) -> Result<DatabaseSnapshot> {
    refresh_database(
        &root.join("opencode.db"),
        "opencode",
        true,
        pricing,
        previous,
    )
}

pub fn refresh_database(
    path: &Path,
    agent: &str,
    supports_v2: bool,
    pricing: &Pricing,
    previous: Option<&DatabaseSnapshot>,
) -> Result<DatabaseSnapshot> {
    refresh_scoped(path, agent, supports_v2, pricing, previous, None)
}
pub(super) fn refresh_scoped(
    path: &Path,
    agent: &str,
    supports_v2: bool,
    pricing: &Pricing,
    previous: Option<&DatabaseSnapshot>,
    selected: Option<&HashSet<String>>,
) -> Result<DatabaseSnapshot> {
    if selected.is_none()
        && let Some(prev) = previous
        && prev.agent == agent
        && prev.supports_v2 == supports_v2
        && prev.source_path.as_deref() == Some(path)
        && let Some(next_wal) = prev
            .wal_state
            .as_ref()
            .and_then(|wal| wal.check_unchanged(path))
    {
        return Ok(DatabaseSnapshot {
            present: true,
            sessions: prev.sessions.clone(),
            upserts: Vec::new(),
            removed: Vec::new(),
            #[cfg(test)]
            decoded: Vec::new(),
            fingerprints: prev.fingerprints.clone(),
            base_details: prev.base_details.clone(),
            raw_usage: prev.raw_usage.clone(),
            compacted: prev.compacted,
            source_path: prev.source_path.clone(),
            agent: prev.agent.clone(),
            supports_v2: prev.supports_v2,
            wal_state: Some(next_wal),
        });
    }
    if !path.exists() {
        return Ok(DatabaseSnapshot {
            removed: previous
                .into_iter()
                .flat_map(|p| p.sessions.iter().map(|s| s.head.reference.clone()))
                .collect(),
            ..Default::default()
        });
    }
    let wal_probe = selected
        .is_none()
        .then(|| crate::agents::SqliteWalProbe::before_read(path))
        .flatten();
    let db = open_readonly_sqlite(path)
        .with_context(|| format!("opening {agent} database {}", path.display()))?;
    db.execute_batch("BEGIN")?;
    let layout = layout(&db, supports_v2)?;
    let v2 = layout.v2();
    let scope = selected
        .map(|selected| paging::expanded_scope(&db, &layout, selected, previous))
        .transpose()?;
    let mut fingerprints = fingerprints(&db, &layout, scope.as_ref())?;
    if let (Some(scope), Some(previous)) = (&scope, previous) {
        fingerprints.extend(
            previous
                .fingerprints
                .iter()
                .filter(|(id, _)| !scope.contains(*id))
                .map(|(id, hash)| (id.clone(), hash.clone())),
        );
    }
    let reuse = previous;
    let mut changed: HashSet<_> = fingerprints
        .iter()
        .filter(|(id, hash)| reuse.and_then(|p| p.fingerprints.get(*id)) != Some(*hash))
        .map(|(id, _)| id.clone())
        .collect();
    if !v2 && reuse.is_some_and(|snapshot| snapshot.compacted) {
        let mut parents: HashMap<String, HashSet<String>> = HashMap::new();
        for row in paging::metadata(&db, &layout)? {
            if let Some(parent) = row["parent_id"].as_str() {
                parents
                    .entry(string(&row["id"]))
                    .or_default()
                    .insert(parent.into());
            }
        }
        if let Some(previous) = reuse {
            for (id, detail) in &previous.base_details {
                if let Some(parent) = &detail.head.parent_reference {
                    parents
                        .entry(id.clone())
                        .or_default()
                        .insert(parent.session_id.clone());
                }
            }
            let mut pending: Vec<_> = changed
                .iter()
                .cloned()
                .chain(
                    previous
                        .fingerprints
                        .keys()
                        .filter(|id| !fingerprints.contains_key(*id))
                        .cloned(),
                )
                .collect();
            while let Some(id) = pending.pop() {
                for parent in parents.get(&id).into_iter().flatten() {
                    if changed.insert(parent.clone()) {
                        pending.push(parent.clone());
                    }
                }
            }
        }
    }
    let mut details = match &layout {
        Layout::V1 => read_v1(
            &db,
            agent,
            &layout,
            pricing,
            reuse,
            &changed,
            scope.as_ref(),
        )?,
        Layout::V2 => read_v2(&db, pricing, reuse, &changed, scope.as_ref())?,
        Layout::Migrating(legacy) => {
            let mut details = read_v2(&db, pricing, reuse, &changed, scope.as_ref())?;
            details.extend(read_v1(
                &db,
                agent,
                &layout,
                pricing,
                reuse,
                &changed.intersection(legacy).cloned().collect(),
                layout.legacy_scope(scope.as_ref()).as_ref(),
            )?);
            details
        }
    };
    if let (Some(scope), Some(previous)) = (&scope, previous) {
        details.extend(
            previous
                .base_details
                .iter()
                .filter(|(id, _)| !scope.contains(*id))
                .map(|(_, detail)| detail.clone()),
        );
    }
    sort(&mut details);
    let raw_usage = if v2 {
        HashMap::new()
    } else {
        raw_usage(&db, pricing, reuse, &changed, &fingerprints)?
    };
    let child_usage = if v2 {
        HashMap::new()
    } else {
        descendant_usage(&db, &raw_usage)?
    };
    let base_details = details
        .iter()
        .map(|s| (s.head.reference.session_id.clone(), s.clone()))
        .collect();
    let sessions: Vec<_> = details
        .into_iter()
        .map(|mut detail| {
            let mut head = detail.head.clone();
            if !v2 {
                head.version = None;
                head.summary_files = None;
            }
            if let Some(children) = child_usage.get(&head.reference.session_id) {
                detail.head.stats.total_cost += children.total_cost;
                detail
                    .head
                    .stats
                    .cost_inputs
                    .extend(children.cost_inputs.iter().cloned());
                detail.head.stats.total_input_tokens += children.total_input_tokens;
                detail.head.stats.total_output_tokens += children.total_output_tokens;
                content::add_cache_tokens(
                    &mut detail.head.stats,
                    children.total_cache_read_tokens,
                    children.total_cache_create_tokens,
                );
                if detail.head.stats.total_cost > 0.0
                    || detail.head.stats.cost_source == Some(CostSource::Estimated)
                    || children.cost_source == Some(CostSource::Estimated)
                {
                    detail.head.stats.cost_source = Some(
                        if detail.head.stats.cost_source == Some(CostSource::Estimated)
                            || children.cost_source == Some(CostSource::Estimated)
                        {
                            CostSource::Estimated
                        } else {
                            CostSource::Recorded
                        },
                    );
                }
            }
            ParsedSession {
                source: path.into(),
                head,
                detail,
            }
        })
        .collect();
    let old: HashMap<_, _> = previous
        .into_iter()
        .flat_map(|p| {
            p.sessions
                .iter()
                .map(|session| (&session.head.reference, session))
        })
        .collect();
    let upserts = sessions
        .iter()
        .filter(|session| {
            old.get(&session.head.reference)
                .is_none_or(|before| before.head != session.head || before.detail != session.detail)
        })
        .cloned()
        .collect();
    let current: HashSet<_> = sessions.iter().map(|s| s.head.reference.clone()).collect();
    let removed = previous
        .into_iter()
        .flat_map(|p| {
            p.sessions
                .iter()
                .filter(|s| !current.contains(&s.head.reference))
                .map(|s| s.head.reference.clone())
        })
        .collect();
    #[cfg(test)]
    let decoded = changed.into_iter().map(|id| reference(agent, id)).collect();
    let wal_captured = if let Some(probe) = wal_probe {
        let tables = relevant_tables_for_layout(&db, &layout)?;
        probe.capture(&db, tables)
    } else {
        None
    };
    db.execute_batch("COMMIT")?;
    let wal_state = wal_captured.and_then(|captured| captured.verify_after_commit(path));
    Ok(DatabaseSnapshot {
        present: true,
        sessions,
        upserts,
        removed,
        #[cfg(test)]
        decoded,
        fingerprints,
        base_details,
        raw_usage,
        compacted: false,
        source_path: Some(path.to_path_buf()),
        agent: agent.to_owned(),
        supports_v2,
        wal_state,
    })
}

/// Folds each session fingerprint into its top-level ancestor, the key `enumerate_session_keys` pages.
pub fn root_fingerprints(
    path: &Path,
    agent: &str,
    supports_v2: bool,
) -> Result<HashMap<String, String>> {
    if !path.exists() {
        return Ok(HashMap::new());
    }
    let cache_key = (path.to_path_buf(), agent.to_owned(), supports_v2);
    if let Ok(mut cache) = ROOT_FINGERPRINT_CACHE.lock()
        && let Some((wal_state, cached_fps)) = cache.get_mut(&cache_key)
        && let Some(next_wal) = wal_state.check_unchanged(path)
    {
        *wal_state = next_wal;
        return Ok(cached_fps.clone());
    }
    let wal_probe = crate::agents::SqliteWalProbe::before_read(path);
    let db = open_readonly_sqlite(path)
        .with_context(|| format!("fingerprinting {agent} database {}", path.display()))?;
    db.execute_batch("BEGIN")?;
    let layout = layout(&db, supports_v2)?;
    let sessions = fingerprints(&db, &layout, None)?;
    let parents: HashMap<_, _> = paging::metadata(&db, &layout)?
        .iter()
        .filter_map(|row| Some((string(&row["id"]), row["parent_id"].as_str()?.to_owned())))
        .collect();
    let wal_captured = if let Some(probe) = wal_probe {
        let tables = relevant_tables_for_layout(&db, &layout)?;
        probe.capture(&db, tables)
    } else {
        None
    };
    db.execute_batch("COMMIT")?;
    let mut trees: HashMap<&str, BTreeMap<&str, &str>> = HashMap::new();
    for (id, fingerprint) in &sessions {
        let mut root = id;
        let mut seen = HashSet::new();
        while let Some(parent) = parents
            .get(root)
            .filter(|parent| sessions.contains_key(*parent))
            && seen.insert(root)
        {
            root = parent;
        }
        trees.entry(root).or_default().insert(id, fingerprint);
    }
    let result: HashMap<String, String> = trees
        .into_iter()
        .map(|(root, tree)| {
            let mut hash = Sha256::new();
            for (id, fingerprint) in tree {
                hash.update(id);
                hash.update([0]);
                hash.update(fingerprint);
                hash.update([0]);
            }
            (root.to_owned(), crate::hash::hex(&hash.finalize()))
        })
        .collect();
    if let Some(wal_state) = wal_captured.and_then(|captured| captured.verify_after_commit(path))
        && let Ok(mut cache) = ROOT_FINGERPRINT_CACHE.lock()
    {
        if cache.len() >= 16 && !cache.contains_key(&cache_key) {
            cache.clear();
        }
        cache.insert(cache_key, (wal_state, result.clone()));
    }
    Ok(result)
}
fn fingerprints(
    db: &Connection,
    layout: &Layout,
    scope: Option<&HashSet<String>>,
) -> Result<HashMap<String, String>> {
    let mut hashes = if layout.v2() {
        table_fingerprints(db, true, true, scope)?
    } else {
        HashMap::new()
    };
    if !matches!(layout, Layout::V2) {
        hashes.extend(table_fingerprints(
            db,
            false,
            layout.v2(),
            layout.legacy_scope(scope).as_ref(),
        )?);
    }
    Ok(hashes)
}
fn value_as_opt_string(value: ValueRef<'_>) -> Option<String> {
    match value {
        ValueRef::Text(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        _ => None,
    }
}

fn hash_row(
    hash: &mut Sha256,
    tag: u8,
    names: &[String],
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<()> {
    hash.update([tag]);
    hash.update((names.len() as u64).to_le_bytes());
    for (index, name) in names.iter().enumerate() {
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        match row.get_ref(index)? {
            ValueRef::Null => hash.update([0]),
            ValueRef::Integer(value) => {
                hash.update([1]);
                hash.update(value.to_le_bytes());
            }
            ValueRef::Real(value) => {
                hash.update([2]);
                hash.update(value.to_bits().to_le_bytes());
            }
            ValueRef::Text(bytes) => {
                hash.update([3]);
                hash.update((bytes.len() as u64).to_le_bytes());
                hash.update(bytes);
            }
            ValueRef::Blob(bytes) => {
                hash.update([4]);
                hash.update((bytes.len() as u64).to_le_bytes());
                hash.update(bytes);
            }
        }
    }
    Ok(())
}

fn table_fingerprints(
    db: &Connection,
    v2: bool,
    v2_selection: bool,
    scope: Option<&HashSet<String>>,
) -> Result<HashMap<String, String>> {
    let mut hashes = HashMap::new();
    let session_table = if v2 { "session_v2" } else { "session" };
    let mut session_meta = Vec::new();
    let mut parent_column = false;
    let mut session_columns: Option<(Option<usize>, Option<usize>, Option<usize>)> = None;
    paging::scoped_query(
        db,
        &format!("SELECT * FROM {session_table} ORDER BY id"),
        "id",
        scope,
        |names, row| {
            let (id_index, parent_index, task_type_index) =
                *session_columns.get_or_insert_with(|| {
                    let parent_index = names.iter().rposition(|name| name == "parent_id");
                    parent_column = parent_index.is_some();
                    (
                        names.iter().rposition(|name| name == "id"),
                        parent_index,
                        names.iter().rposition(|name| name == "task_type"),
                    )
                });
            let id = id_index
                .map(|index| {
                    Ok::<_, rusqlite::Error>(value_as_cow(row.get_ref(index)?).into_owned())
                })
                .transpose()?
                .unwrap_or_default();
            let parent = parent_index
                .map(|index| Ok::<_, rusqlite::Error>(value_as_opt_string(row.get_ref(index)?)))
                .transpose()?
                .flatten();
            let is_subagent_child = task_type_index
                .map(|index| {
                    Ok::<_, rusqlite::Error>(matches!(
                        row.get_ref(index)?,
                        ValueRef::Text(b"subagent_child")
                    ))
                })
                .transpose()?
                .unwrap_or(false);
            let mut hash = Sha256::new();
            hash.update(if v2 {
                b"opencode-v2".as_slice()
            } else {
                b"opencode-v1".as_slice()
            });
            hash_row(&mut hash, 0, names, row)?;
            hashes.insert(id.clone(), hash);
            session_meta.push(SessionSelectionRow {
                id,
                parent_id: parent,
                is_subagent_child,
            });
            Ok(())
        },
    )?;
    let selected = selected_ids_from_rows(&session_meta, v2_selection, parent_column);
    hashes.retain(|id, _| selected.contains(id));
    let message_table = if v2 { "session_message" } else { "message" };
    if table(db, message_table)? {
        let order = if v2 {
            "session_id,seq"
        } else {
            "session_id,time_created,id"
        };
        let mut message_sessions = HashMap::new();
        let mut message_columns: Option<(Option<usize>, Option<usize>)> = None;
        paging::scoped_query(
            db,
            &format!("SELECT * FROM {message_table} ORDER BY {order}"),
            "session_id",
            scope,
            |names, row| {
                let (session_index, id_index) = *message_columns.get_or_insert_with(|| {
                    (
                        names.iter().rposition(|name| name == "session_id"),
                        names.iter().rposition(|name| name == "id"),
                    )
                });
                let session_id = match session_index {
                    Some(index) => value_as_cow(row.get_ref(index)?),
                    None => std::borrow::Cow::Borrowed(""),
                };
                if let Some(hash) = hashes.get_mut(session_id.as_ref()) {
                    hash_row(hash, 1, names, row)?;
                    if !v2 {
                        let message_id = id_index
                            .map(|index| {
                                Ok::<_, rusqlite::Error>(
                                    value_as_cow(row.get_ref(index)?).into_owned(),
                                )
                            })
                            .transpose()?
                            .unwrap_or_default();
                        message_sessions.insert(message_id, session_id.into_owned());
                    }
                }
                Ok(())
            },
        )?;
        if !v2 {
            let mut part_column: Option<Option<usize>> = None;
            paging::scoped_query(
                db,
                "SELECT * FROM part ORDER BY message_id,time_created,id",
                "part",
                scope,
                |names, row| {
                    let message_id_index = *part_column
                        .get_or_insert_with(|| names.iter().rposition(|name| name == "message_id"));
                    let message_id = match message_id_index {
                        Some(index) => value_as_cow(row.get_ref(index)?),
                        None => std::borrow::Cow::Borrowed(""),
                    };
                    if let Some(id) = message_sessions.get(message_id.as_ref())
                        && let Some(hash) = hashes.get_mut(id)
                    {
                        hash_row(hash, 2, names, row)?;
                    }
                    Ok(())
                },
            )?;
        } else if table(db, "session_part")? {
            let mut part_column: Option<Option<usize>> = None;
            paging::scoped_query(
                db,
                "SELECT * FROM session_part ORDER BY session_id,message_id,ordinal",
                "session_id",
                scope,
                |names, row| {
                    let session_index = *part_column
                        .get_or_insert_with(|| names.iter().rposition(|name| name == "session_id"));
                    let session_id = match session_index {
                        Some(index) => value_as_cow(row.get_ref(index)?),
                        None => std::borrow::Cow::Borrowed(""),
                    };
                    if let Some(hash) = hashes.get_mut(session_id.as_ref()) {
                        hash_row(hash, 2, names, row)?;
                    }
                    Ok(())
                },
            )?;
        }
    }
    Ok(hashes
        .into_iter()
        .map(|(id, hash)| (id, crate::hash::hex(&hash.finalize())))
        .collect())
}
fn raw_usage(
    db: &Connection,
    pricing: &Pricing,
    previous: Option<&DatabaseSnapshot>,
    changed: &HashSet<String>,
    fingerprints: &HashMap<String, String>,
) -> Result<HashMap<String, SessionStats>> {
    let mut usage = previous.map(|p| p.raw_usage.clone()).unwrap_or_default();
    usage.retain(|id, _| fingerprints.contains_key(id) && !changed.contains(id));
    if !table(db, "message")? {
        return Ok(usage);
    }
    let mut by_session: HashMap<String, Vec<Message>> = HashMap::new();
    for row in paging::scoped_rows(
        db,
        "SELECT * FROM message ORDER BY session_id,time_created,id",
        "session_id",
        Some(changed),
    )? {
        let id = string(&row["session_id"]);
        if !changed.contains(&id) {
            continue;
        }
        let raw = data(&row)?;
        if !content::internal(&raw["type"]) {
            by_session.entry(id).or_default().push(content::v1_message(
                &row,
                &raw,
                Vec::new(),
                pricing,
            ));
        }
    }
    for (id, messages) in by_session {
        usage.insert(id, content::stats(&messages));
    }
    Ok(usage)
}
