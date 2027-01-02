use super::{
    AgentSource, ScanOptions,
    backfill::{Item, database_stamp, inventory},
};
use crate::{
    agents::{self, ParsedSession, SessionRecord},
    model::{LOCAL_SOURCE_NODE_ID, ProjectIdentity, SessionHead, SessionIndex, SessionReference},
    pricing::Pricing,
    projects::{
        compute_identity_projection_with_context, create_project_scope_matcher,
        matches_project_scope,
    },
    session_list::filter_activity_window,
    storage::{
        Cache,
        source_fingerprints::{SourceFingerprints, SourceStateDelta},
    },
};
use anyhow::{Result, bail};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub(crate) struct AgentJsonInventory {
    pub fingerprint: String,
    pub database_stamp: Option<String>,
    pub parser_version: Option<String>,
    pub root: Option<String>,
    pub antigravity_profiles: Option<String>,
    pub claude_roots: Option<super::ClaudeRoots>,
    pub node: Option<String>,
    pub has_item_fingerprints: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct AgentSourceState {
    pub source_node_id: String,
    pub parser_version: String,
    pub root: String,
    pub antigravity_profiles: Option<String>,
    pub claude_roots: Option<super::ClaudeRoots>,
    pub database_stamp: Option<String>,
    pub history_complete: bool,
}

pub(crate) struct LightweightSessionRow {
    pub reference: SessionReference,
    pub parent_reference: Option<SessionReference>,
    pub source_path: Option<String>,
    pub directory: String,
    pub project_identity: ProjectIdentity,
    pub project_identity_resolver_revision: Option<String>,
    pub project_identity_input_signature: Option<String>,
    pub recorded_git_remotes: Vec<String>,
}

pub(crate) struct DistinctIdentityRow {
    pub directory: String,
    pub project_identity: ProjectIdentity,
    pub project_identity_resolver_revision: Option<String>,
    pub project_identity_input_signature: Option<String>,
    pub recorded_git_remotes: Vec<String>,
}

pub(crate) struct FastCheckBaseline {
    pub session_counts: HashMap<String, usize>,
    pub inventories: HashMap<String, AgentJsonInventory>,
    pub source_states: HashMap<String, AgentSourceState>,
    pub pending_reindex: HashSet<String>,
    pub distinct_identities: HashMap<String, Vec<DistinctIdentityRow>>,
}

pub(crate) struct JsonInventoryUpdate {
    pub agent: String,
    pub node: String,
    pub fingerprint: String,
    pub database_stamp: Option<String>,
    pub parser_version: String,
    pub root: String,
    pub antigravity_profiles: Option<String>,
    pub claude_roots: Option<super::ClaudeRoots>,
    pub has_item_fingerprints: bool,
    pub fingerprint_delta: Option<SourceStateDelta>,
    pub sync_existing_source_state: bool,
}

fn signature_from_inventory(source: &AgentSource, inventory_sig: &str) -> Result<String> {
    Ok(serde_json::to_string(&(
        "json-index-v1",
        env!("CARGO_PKG_VERSION"),
        agents::parser_version(&source.agent),
        &source.scan_path,
        &source.data_root,
        &source.antigravity_profiles,
        &source.claude_roots,
        inventory_sig,
    ))?)
}

fn items_signature(items: &[Item]) -> String {
    use sha2::{Digest, Sha256};
    let mut pairs: Vec<(&str, &str)> = items
        .iter()
        .map(|item| (item.key.as_str(), item.fingerprint.as_str()))
        .collect();
    pairs.sort_unstable();
    let mut hash = Sha256::new();
    for (key, fingerprint) in pairs {
        hash.update(key.as_bytes());
        hash.update(b"\0");
        hash.update(fingerprint.as_bytes());
        hash.update(b"\n");
    }
    crate::hash::hex(&hash.finalize())
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct IdentityKey {
    directory: String,
    remotes: Vec<String>,
    kind: String,
    key: String,
    display_name: String,
    resolver_revision: Option<String>,
    input_signature: Option<String>,
}

impl IdentityKey {
    fn matches(
        &self,
        directory: &str,
        remotes: &[String],
        identity: &ProjectIdentity,
        resolver_revision: Option<&str>,
        input_signature: Option<&str>,
    ) -> bool {
        self.directory == directory
            && self.remotes.as_slice() == remotes
            && self.kind == identity.kind
            && self.key == identity.key
            && self.display_name == identity.display_name
            && self.resolver_revision.as_deref() == resolver_revision
            && self.input_signature.as_deref() == input_signature
    }
}

struct IdentityChecker {
    last: Option<(IdentityKey, bool)>,
    results: HashMap<IdentityKey, bool>,
}

impl IdentityChecker {
    fn new() -> Self {
        Self {
            last: None,
            results: HashMap::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn is_current(
        &mut self,
        source_node_id: &str,
        directory: &str,
        recorded_git_remotes: &[String],
        project_identity: &ProjectIdentity,
        resolver_revision: Option<&str>,
        input_signature: Option<&str>,
    ) -> bool {
        let local_identity;
        let identity = if source_node_id == LOCAL_SOURCE_NODE_ID {
            project_identity
        } else {
            let prefix = format!("@{source_node_id}/");
            local_identity = ProjectIdentity {
                kind: project_identity.kind.clone(),
                key: project_identity
                    .key
                    .strip_prefix(&prefix)
                    .unwrap_or(&project_identity.key)
                    .to_owned(),
                display_name: project_identity.display_name.clone(),
            };
            &local_identity
        };
        if let Some((ref last_key, cached)) = self.last
            && last_key.matches(
                directory,
                recorded_git_remotes,
                identity,
                resolver_revision,
                input_signature,
            )
        {
            return cached;
        }
        let key = IdentityKey {
            directory: directory.to_owned(),
            remotes: recorded_git_remotes.to_vec(),
            kind: identity.kind.clone(),
            key: identity.key.clone(),
            display_name: identity.display_name.clone(),
            resolver_revision: resolver_revision.map(str::to_owned),
            input_signature: input_signature.map(str::to_owned),
        };
        if let Some(&cached) = self.results.get(&key) {
            self.last = Some((key, cached));
            return cached;
        }
        let projection = compute_identity_projection_with_context(
            directory,
            recorded_git_remotes,
            Some((identity, input_signature)),
        );
        let current = projection.identity == *identity
            && resolver_revision == Some(projection.resolver_revision.as_str())
            && input_signature == Some(projection.input_signature.as_str());
        self.results.insert(key.clone(), current);
        self.last = Some((key, current));
        current
    }
}

fn source_present(source: &AgentSource) -> Result<bool> {
    Ok(source.is_present()?)
}

fn inventory_matches_source(inv: &AgentJsonInventory, source: &AgentSource, node: &str) -> bool {
    inv.node.as_deref() == Some(node)
        && inv.parser_version.as_deref() == Some(agents::parser_version(&source.agent))
        && inv.root.as_deref() == source.scan_path.to_str()
        && inv.antigravity_profiles.as_deref()
            == source
                .antigravity_profiles
                .as_deref()
                .and_then(|path| path.to_str())
        && inv.claude_roots == source.claude_roots
}

fn source_state_matches_source(state: &AgentSourceState, source: &AgentSource, node: &str) -> bool {
    state.history_complete
        && state.source_node_id == node
        && state.parser_version == agents::parser_version(&source.agent)
        && state.root == source.scan_path.to_string_lossy()
        && state.antigravity_profiles.as_deref()
            == source
                .antigravity_profiles
                .as_deref()
                .and_then(|path| path.to_str())
        && state.claude_roots == source.claude_roots
}

fn output(mut heads: Vec<SessionHead>, options: &ScanOptions) -> SessionIndex {
    if let Some(cwd) = options.cwd.as_deref().filter(|cwd| !cwd.is_empty()) {
        let scope = create_project_scope_matcher(cwd);
        heads.retain(|head| matches_project_scope(head, &scope));
    }
    heads = filter_activity_window(&heads, options.from, options.to);
    heads.sort_by(|left, right| right.time_updated.total_cmp(&left.time_updated));
    for head in &mut heads {
        head.recorded_git_remotes.clear();
    }
    let mut counts = HashMap::new();
    for head in &heads {
        *counts.entry(head.reference.agent_name.clone()).or_default() += 1;
    }
    SessionIndex {
        agents: agents::catalog_counts(&counts),
        sessions: heads,
    }
}

struct CachedMeta<'a> {
    reference: &'a SessionReference,
    parent_reference: Option<&'a SessionReference>,
    source_path: Option<&'a str>,
    directory: &'a str,
    project_identity: &'a ProjectIdentity,
    project_identity_resolver_revision: Option<&'a str>,
    project_identity_input_signature: Option<&'a str>,
    recorded_git_remotes: &'a [String],
}

enum ExistingStore<'a> {
    Full {
        heads: &'a [SessionHead],
        source_paths: &'a HashMap<SessionReference, String>,
    },
    Lightweight {
        rows: &'a [LightweightSessionRow],
    },
}

impl<'a> ExistingStore<'a> {
    fn is_empty(&self) -> bool {
        match self {
            Self::Full { heads, .. } => heads.is_empty(),
            Self::Lightweight { rows } => rows.is_empty(),
        }
    }

    fn metas(&self) -> Vec<CachedMeta<'a>> {
        match self {
            Self::Full {
                heads,
                source_paths,
            } => heads
                .iter()
                .map(|head| CachedMeta {
                    reference: &head.reference,
                    parent_reference: head.parent_reference.as_ref(),
                    source_path: source_paths.get(&head.reference).map(String::as_str),
                    directory: &head.directory,
                    project_identity: &head.project_identity,
                    project_identity_resolver_revision: head
                        .project_identity_resolver_revision
                        .as_deref(),
                    project_identity_input_signature: head
                        .project_identity_input_signature
                        .as_deref(),
                    recorded_git_remotes: &head.recorded_git_remotes,
                })
                .collect(),
            Self::Lightweight { rows } => rows
                .iter()
                .map(|row| CachedMeta {
                    reference: &row.reference,
                    parent_reference: row.parent_reference.as_ref(),
                    source_path: row.source_path.as_deref(),
                    directory: &row.directory,
                    project_identity: &row.project_identity,
                    project_identity_resolver_revision: row
                        .project_identity_resolver_revision
                        .as_deref(),
                    project_identity_input_signature: row
                        .project_identity_input_signature
                        .as_deref(),
                    recorded_git_remotes: &row.recorded_git_remotes,
                })
                .collect(),
        }
    }

    fn load_head(
        &self,
        cache: &Cache,
        reference: &SessionReference,
    ) -> Result<Option<SessionHead>> {
        match self {
            Self::Full { heads, .. } => Ok(heads
                .iter()
                .find(|head| &head.reference == reference)
                .cloned()),
            Self::Lightweight { .. } => cache.head(reference),
        }
    }
}

fn local_identity_tuple(meta: &CachedMeta<'_>) -> (ProjectIdentity, Option<String>) {
    let identity = if meta.reference.source_node_id == LOCAL_SOURCE_NODE_ID {
        meta.project_identity.clone()
    } else {
        let prefix = format!("@{}/", meta.reference.source_node_id);
        ProjectIdentity {
            kind: meta.project_identity.kind.clone(),
            key: meta
                .project_identity
                .key
                .strip_prefix(&prefix)
                .unwrap_or(&meta.project_identity.key)
                .to_owned(),
            display_name: meta.project_identity.display_name.clone(),
        }
    };
    (
        identity,
        meta.project_identity_input_signature.map(str::to_owned),
    )
}

fn root_key_for_meta<'a>(
    agent: &str,
    meta: &'a CachedMeta<'a>,
    by_ref: &HashMap<&'a SessionReference, &'a CachedMeta<'a>>,
) -> &'a str {
    if matches!(agent, "deepchat" | "dim") {
        return meta.reference.session_id.as_str();
    }
    let mut current = meta;
    let mut seen = HashSet::new();
    while seen.insert(current.reference) {
        let Some(parent) = current.parent_reference else {
            break;
        };
        let Some(&next) = by_ref.get(parent) else {
            break;
        };
        current = next;
    }
    current.reference.session_id.as_str()
}

fn supports_incremental_file_scan(agent: &str, has_deletions: bool) -> bool {
    match agent {
        "claudecode" | "qoder" | "qoder-cn" | "codex" | "pi" | "omp" | "gemini-cli" | "droid"
        | "antigravity" | "antigravity-cli" | "pi-roam" | "kimi" | "kimi-code" => true,
        // Grok parent deletions can clear inferred links on unchanged children; full scan handles that.
        "grok" => !has_deletions,
        _ => false,
    }
}

fn parse_changed_file_items(
    source: &AgentSource,
    pricing: &Pricing,
    changed_paths: &[PathBuf],
    previous: &[SessionRecord],
) -> Result<Vec<ParsedSession>> {
    let root = &source.scan_path;
    let upserts = match source.agent.as_str() {
        "claudecode" | "qoder" | "qoder-cn" => {
            let mut checkpoints = agents::claudecode::Checkpoints::default();
            let mut upserts = Vec::new();
            for scan_root in source.scan_roots()? {
                upserts.extend(
                    agents::claudecode::scan_changed_as(
                        &scan_root,
                        &source.agent,
                        pricing,
                        changed_paths,
                        previous,
                        &mut checkpoints,
                    )?
                    .upserts,
                );
            }
            upserts
        }
        "codex" => {
            let mut checkpoints = agents::codex::Checkpoints::default();
            agents::codex::scan_changed(
                &source.data_root,
                pricing,
                changed_paths,
                previous,
                &mut checkpoints,
            )?
            .upserts
        }
        "pi" => agents::pi::scan_changed(root, pricing, changed_paths, previous)?.upserts,
        "omp" => agents::omp::scan_changed(root, pricing, changed_paths, previous)?.upserts,
        "gemini-cli" => {
            agents::gemini_cli::scan_changed(root, pricing, changed_paths, previous)?.upserts
        }
        "droid" => agents::droid::scan_paths(&source.data_root, pricing, changed_paths)?,
        "antigravity" | "antigravity-cli" => {
            agents::antigravity::scan_paths(pricing, changed_paths, &source.agent)?
        }
        "pi-roam" => agents::pi_roam::scan_paths(pricing, changed_paths)?,
        "kimi" => {
            agents::kimi::scan_changed(root, &source.data_root, pricing, changed_paths, previous)?
                .upserts
        }
        "kimi-code" => {
            agents::kimi_code::scan_changed(root, pricing, changed_paths, previous)?.upserts
        }
        "grok" => agents::grok::scan_changed(root, pricing, changed_paths, previous)?.upserts,
        other => bail!("Incremental file scan unsupported for agent {other}"),
    };
    Ok(upserts)
}

fn parse_changed_database_items(
    source: &AgentSource,
    pricing: &Pricing,
    changed_items: &[&Item],
    had_existing: bool,
) -> Result<Vec<ParsedSession>> {
    let root = &source.scan_path;
    let ids: HashSet<String> = changed_items.iter().map(|item| item.key.clone()).collect();
    match source.agent.as_str() {
        "cursor" => {
            let keys: HashMap<String, String> = changed_items
                .iter()
                .map(|item| {
                    Ok((
                        item.key.clone(),
                        item.cursor_composer_key
                            .clone()
                            .ok_or_else(|| anyhow::anyhow!("missing Cursor composer key"))?,
                    ))
                })
                .collect::<Result<_>>()?;
            Ok(agents::cursor::scan_page(root, pricing, &keys)?.0)
        }
        "deepchat" => agents::deepchat::scan_selected(root, pricing, &ids),
        "cherrystudio" => agents::cherrystudio::scan_selected(root, pricing, &ids),
        "minimax-code" => agents::minimax_code::scan_selected(root, pricing, &ids),
        "dim" => agents::dim::scan_selected(root, pricing, &ids),
        "opencode" | "zcode" => {
            let db_path = if source.agent == "opencode" {
                root.clone()
            } else {
                root.join("cli/db/db.sqlite")
            };
            let snapshot = agents::opencode::scan_selected_snapshot(
                &db_path,
                &source.agent,
                source.agent == "opencode",
                pricing,
                &ids,
                None,
            )?;
            if !snapshot.present && had_existing {
                bail!("Agent database is unavailable; retaining cached sessions");
            }
            Ok(snapshot.upserts)
        }
        other => bail!("Incremental database scan unsupported for agent {other}"),
    }
}

struct AgentRefreshOutcome {
    upserts: Vec<ParsedSession>,
    removed: Vec<SessionReference>,
    update: Option<JsonInventoryUpdate>,
    hit_cache: bool,
}

fn build_full_fingerprint_delta(
    items: &[Item],
    sessions: &[ParsedSession],
    is_db: bool,
) -> SourceStateDelta {
    let parsed_paths: HashSet<&Path> = sessions.iter().map(|s| s.source.as_path()).collect();
    let parsed_ids: HashSet<&str> = sessions
        .iter()
        .map(|s| s.head.reference.session_id.as_str())
        .collect();
    let mut delta = SourceStateDelta {
        reset: true,
        ..Default::default()
    };
    for item in items {
        delta
            .file_upserts
            .insert(item.key.clone(), item.fingerprint.clone());
        if is_db {
            delta
                .database_upserts
                .insert(item.key.clone(), item.fingerprint.clone());
        }
        let produced = match &item.path {
            Some(path) => parsed_paths.contains(path.as_path()),
            None => parsed_ids.contains(item.key.as_str()),
        };
        if !produced {
            delta.empty_adds.insert(item.key.clone());
        }
    }
    delta
}

#[allow(clippy::too_many_arguments)]
fn refresh_single_agent(
    cache: &Cache,
    source: &AgentSource,
    node: &str,
    pricing: &Pricing,
    existing: &ExistingStore<'_>,
    inventory_meta: Option<&AgentJsonInventory>,
    source_state: Option<&AgentSourceState>,
    pending_reindex: bool,
    precomputed_items: Option<Vec<Item>>,
    record: &mut impl FnMut(String, Duration),
) -> Result<AgentRefreshOutcome> {
    let agent_started = Instant::now();
    let metas = existing.metas();
    if !existing.is_empty() && !source_present(source)? {
        bail!("Agent source is unavailable; retaining cached sessions");
    }

    let is_db = source.is_database_source();
    let mut checker = IdentityChecker::new();
    let all_identities_current = |checker: &mut IdentityChecker| {
        metas.iter().all(|meta| {
            checker.is_current(
                &meta.reference.source_node_id,
                meta.directory,
                meta.recorded_git_remotes,
                meta.project_identity,
                meta.project_identity_resolver_revision,
                meta.project_identity_input_signature,
            )
        })
    };

    let inv_matches = inventory_meta.is_some_and(|inv| inventory_matches_source(inv, source, node));
    let state_matches =
        source_state.is_some_and(|state| source_state_matches_source(state, source, node));

    // Fast path for DB-backed sources: stat the DB + sidecars before opening/hashing multi-GB DBs.
    let db_stamp = if is_db {
        database_stamp(source)?.filter(|stamp| !stamp.is_empty())
    } else {
        None
    };
    if is_db
        && !pending_reindex
        && let Some(current_db_stamp) = db_stamp.as_deref()
    {
        let cached_db_stamp = inventory_meta
            .filter(|_| inv_matches)
            .and_then(|inv| inv.database_stamp.as_deref())
            .or_else(|| {
                source_state
                    .filter(|_| state_matches)
                    .and_then(|state| state.database_stamp.as_deref())
            });
        if cached_db_stamp == Some(current_db_stamp) && all_identities_current(&mut checker) {
            record(
                format!("agent:{}:cache", source.agent),
                agent_started.elapsed(),
            );
            return Ok(AgentRefreshOutcome {
                upserts: Vec::new(),
                removed: Vec::new(),
                update: None,
                hit_cache: true,
            });
        }
    }

    let (items, before) = if node == LOCAL_SOURCE_NODE_ID {
        let items = match precomputed_items {
            Some(items) => items,
            None => inventory(source)?,
        };
        let before = format!(
            "{node}:{}",
            signature_from_inventory(source, &items_signature(&items))?
        );
        (Some(items), before)
    } else {
        let before = format!(
            "{node}:{}",
            signature_from_inventory(source, &super::source_inventory_signature(source)?)?
        );
        (None, before)
    };
    if !pending_reindex
        && inventory_meta.is_some_and(|inv| inv.fingerprint == before)
        && all_identities_current(&mut checker)
    {
        record(
            format!("agent:{}:cache", source.agent),
            agent_started.elapsed(),
        );
        return Ok(AgentRefreshOutcome {
            upserts: Vec::new(),
            removed: Vec::new(),
            update: None,
            hit_cache: true,
        });
    }

    let can_use_fingerprints = node == LOCAL_SOURCE_NODE_ID
        && !pending_reindex
        && ((inv_matches && inventory_meta.is_some_and(|inv| inv.has_item_fingerprints))
            || state_matches);

    if can_use_fingerprints && let Some(items) = items.as_deref() {
        let persisted = cache.load_source_fingerprints(&source.agent)?;
        if let Some(outcome) = try_incremental_refresh(
            cache,
            source,
            node,
            pricing,
            existing,
            &metas,
            items,
            &persisted,
            &before,
            db_stamp.as_deref(),
            state_matches,
            is_db,
            &mut checker,
            agent_started,
            record,
        )? {
            return Ok(outcome);
        }
    }

    // Full scan fallback (cold cache, legacy DB without item fingerprints, dsh, or grok deletion).
    let scan_started = Instant::now();
    let cached_sources = agents::jsonl::CachedSources {
        paths: metas
            .iter()
            .filter_map(|meta| meta.source_path.map(Path::new))
            .collect(),
        damaged: Some(Default::default()),
    };
    let scanned = super::scan_source_raw(source, pricing, &cached_sources);
    record(
        format!("agent:{}:scan", source.agent),
        scan_started.elapsed(),
    );
    let mut scanned = scanned?;
    let damaged = cached_sources.damaged.unwrap().into_inner();
    let previous_identities: HashMap<_, _> = metas
        .iter()
        .map(|meta| {
            let mut local_ref = meta.reference.clone();
            local_ref.source_node_id = LOCAL_SOURCE_NODE_ID.into();
            (local_ref, local_identity_tuple(meta))
        })
        .collect();
    for session in &mut scanned.sessions {
        let previous = previous_identities
            .get(&session.head.reference)
            .map(|(identity, signature)| (identity, signature.as_deref()));
        agents::complete_projections_with_previous(session, previous);
        session.set_source_node(node);
    }
    let mut references: HashSet<_> = scanned
        .sessions
        .iter()
        .map(|session| session.head.reference.clone())
        .collect();
    if !damaged.is_empty() {
        let scanned_by_id: HashMap<_, _> = scanned
            .sessions
            .iter()
            .map(|session| (session.head.reference.session_id.as_str(), session))
            .collect();
        for meta in metas
            .iter()
            .filter(|meta| damaged.contains(&meta.reference.session_id))
        {
            let id = &meta.reference.session_id;
            let Some(session) = scanned_by_id.get(id.as_str()) else {
                bail!("Malformed JSONL in session {id}; retaining cached messages");
            };
            let head = existing
                .load_head(cache, meta.reference)?
                .ok_or_else(|| anyhow::anyhow!("Cached session head is unavailable"))?;
            let previous = cache
                .detail(head)?
                .ok_or_else(|| anyhow::anyhow!("Cached session body is unavailable"))?;
            // Cold scans accept good records around a bad line. Compare published
            // messages after the same normalization used to create the cached body.
            let next = &session.detail.messages;
            anyhow::ensure!(
                next.len() >= previous.messages.len()
                    && previous
                        .messages
                        .iter()
                        .zip(next)
                        .all(|(old, new)| old.id == new.id
                            && old.role == new.role
                            && old.parts == new.parts),
                "Malformed JSONL in {}; retaining cached messages",
                session.source.display()
            );
        }
    }
    if !is_db {
        let scan_roots = source.scan_roots()?;
        for meta in &metas {
            if references.contains(meta.reference) {
                continue;
            }
            let Some(path) = meta.source_path.map(Path::new) else {
                continue;
            };
            let in_active_roots = scan_roots.iter().any(|root| path.starts_with(root))
                || (source.agent == "codex" && path.starts_with(&source.data_root));
            if source.retains_missing_source(path)? {
                references.insert(meta.reference.clone());
            } else if source.agent == "pi"
                && meta.reference.session_id == "session"
                && scanned
                    .sessions
                    .iter()
                    .any(|session| session.source == path)
            {
                // Older Pi parsers keyed every run-N/session.jsonl transcript as "session".
                continue;
            } else if in_active_roots && path.try_exists()? {
                bail!(
                    "Previously cached session could not be parsed from {}; retaining cached sessions",
                    path.display()
                );
            }
        }
    }
    let removed: Vec<SessionReference> = metas
        .iter()
        .filter(|meta| !references.contains(meta.reference))
        .map(|meta| meta.reference.clone())
        .collect();
    let fingerprint_delta = items
        .as_deref()
        .filter(|_| node == LOCAL_SOURCE_NODE_ID)
        .map(|items| build_full_fingerprint_delta(items, &scanned.sessions, is_db));
    let update = JsonInventoryUpdate {
        agent: source.agent.clone(),
        node: node.to_owned(),
        fingerprint: before,
        database_stamp: db_stamp,
        parser_version: agents::parser_version(&source.agent).to_owned(),
        root: source.scan_path.to_string_lossy().into_owned(),
        antigravity_profiles: source
            .antigravity_profiles
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        claude_roots: source.claude_roots.clone(),
        has_item_fingerprints: fingerprint_delta.is_some(),
        fingerprint_delta,
        sync_existing_source_state: state_matches,
    };
    Ok(AgentRefreshOutcome {
        upserts: scanned.sessions,
        removed,
        update: Some(update),
        hit_cache: false,
    })
}

#[allow(clippy::too_many_arguments)]
fn try_incremental_refresh(
    cache: &Cache,
    source: &AgentSource,
    node: &str,
    pricing: &Pricing,
    existing: &ExistingStore<'_>,
    metas: &[CachedMeta<'_>],
    items: &[Item],
    persisted: &SourceFingerprints,
    before: &str,
    db_stamp: Option<&str>,
    state_matches: bool,
    is_db: bool,
    checker: &mut IdentityChecker,
    agent_started: Instant,
    record: &mut impl FnMut(String, Duration),
) -> Result<Option<AgentRefreshOutcome>> {
    if !is_db && metas.iter().any(|meta| meta.source_path.is_none()) {
        return Ok(None);
    }

    let mut by_path: HashMap<&Path, Vec<&CachedMeta<'_>>> = HashMap::new();
    let mut by_key: HashMap<&str, Vec<&CachedMeta<'_>>> = HashMap::new();
    let by_ref: HashMap<&SessionReference, &CachedMeta<'_>> =
        metas.iter().map(|meta| (meta.reference, meta)).collect();
    if is_db {
        for meta in metas {
            let root_key = root_key_for_meta(&source.agent, meta, &by_ref);
            by_key.entry(root_key).or_default().push(meta);
        }
    } else {
        for meta in metas {
            if let Some(path) = meta.source_path {
                by_path.entry(Path::new(path)).or_default().push(meta);
            }
        }
    }

    let mut changed_items: Vec<&Item> = Vec::new();
    for item in items {
        let matched = match &item.path {
            Some(path) => by_path.get(path.as_path()),
            None => by_key.get(item.key.as_str()),
        };
        let persisted_fp = persisted.files.get(&item.key).map(String::as_str);
        let unchanged = (matched.is_some() || persisted.empty_sources.contains(&item.key))
            && persisted_fp == Some(item.fingerprint.as_str())
            && matched.into_iter().flatten().all(|meta| {
                checker.is_current(
                    &meta.reference.source_node_id,
                    meta.directory,
                    meta.recorded_git_remotes,
                    meta.project_identity,
                    meta.project_identity_resolver_revision,
                    meta.project_identity_input_signature,
                )
            });
        if !unchanged {
            changed_items.push(item);
        }
    }

    let present_keys: HashSet<&str> = items.iter().map(|item| item.key.as_str()).collect();
    let present_paths: HashSet<&Path> = items
        .iter()
        .filter_map(|item| item.path.as_deref())
        .collect();

    let mut missing_removed: Vec<SessionReference> = Vec::new();
    if is_db {
        for meta in metas {
            let root_key = root_key_for_meta(&source.agent, meta, &by_ref);
            if !present_keys.contains(root_key) {
                missing_removed.push(meta.reference.clone());
            }
        }
    } else {
        for meta in metas {
            let Some(path) = meta.source_path.map(Path::new) else {
                continue;
            };
            if present_paths.contains(path) {
                continue;
            }
            if source.retains_missing_source(path)? {
                continue;
            }
            if path.try_exists()? {
                bail!(
                    "Previously cached session could not be parsed from {}; retaining cached sessions",
                    path.display()
                );
            }
            missing_removed.push(meta.reference.clone());
        }
    }

    // Zero session changes (e.g. first CLI/MCP run right after Web/Hub synced this agent):
    // record rust_json_inventory so the next call hits the whole-source signature check directly.
    if changed_items.is_empty() && missing_removed.is_empty() {
        let mut fp_delta = SourceStateDelta::default();
        for key in persisted.files.keys() {
            if !present_keys.contains(key.as_str()) {
                fp_delta.file_removes.insert(key.clone());
            }
        }
        for key in persisted.database_sessions.keys() {
            if !present_keys.contains(key.as_str()) {
                fp_delta.database_removes.insert(key.clone());
            }
        }
        for key in &persisted.empty_sources {
            if !present_keys.contains(key.as_str()) {
                fp_delta.empty_removes.insert(key.clone());
            }
        }
        record(
            format!("agent:{}:cache", source.agent),
            agent_started.elapsed(),
        );
        return Ok(Some(AgentRefreshOutcome {
            upserts: Vec::new(),
            removed: Vec::new(),
            update: Some(JsonInventoryUpdate {
                agent: source.agent.clone(),
                node: node.to_owned(),
                fingerprint: before.to_owned(),
                database_stamp: db_stamp.map(str::to_owned),
                parser_version: agents::parser_version(&source.agent).to_owned(),
                root: source.scan_path.to_string_lossy().into_owned(),
                antigravity_profiles: source
                    .antigravity_profiles
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                claude_roots: source.claude_roots.clone(),
                has_item_fingerprints: true,
                fingerprint_delta: (!fp_delta.is_empty()).then_some(fp_delta),
                sync_existing_source_state: false,
            }),
            hit_cache: true,
        }));
    }

    if !is_db && !supports_incremental_file_scan(&source.agent, !missing_removed.is_empty()) {
        return Ok(None);
    }

    let scan_started = Instant::now();
    let mut upserts = if changed_items.is_empty() {
        Vec::new()
    } else if is_db {
        parse_changed_database_items(source, pricing, &changed_items, !existing.is_empty())?
    } else {
        let changed_paths: Vec<PathBuf> = changed_items
            .iter()
            .filter_map(|item| item.path.clone())
            .collect();
        let changed_path_set: HashSet<&Path> = changed_paths.iter().map(PathBuf::as_path).collect();
        let mut needed_refs: HashSet<&SessionReference> = HashSet::new();
        let mut related_ids: HashSet<&str> = HashSet::new();
        for path in &changed_path_set {
            for meta in by_path.get(path).into_iter().flatten() {
                needed_refs.insert(meta.reference);
                related_ids.insert(meta.reference.session_id.as_str());
                if let Some(parent) = meta.parent_reference {
                    related_ids.insert(parent.session_id.as_str());
                }
            }
        }
        if matches!(
            source.agent.as_str(),
            "claudecode" | "qoder" | "qoder-cn" | "codex"
        ) && !related_ids.is_empty()
        {
            for meta in metas {
                if related_ids.contains(meta.reference.session_id.as_str())
                    || meta
                        .parent_reference
                        .is_some_and(|parent| related_ids.contains(parent.session_id.as_str()))
                {
                    needed_refs.insert(meta.reference);
                }
            }
        }
        let mut previous_records = Vec::with_capacity(needed_refs.len());
        for reference in needed_refs {
            let Some(meta) = by_ref.get(reference) else {
                continue;
            };
            let Some(path) = meta.source_path else {
                continue;
            };
            let Some(mut head) = existing.load_head(cache, reference)? else {
                continue;
            };
            head.set_source_node(LOCAL_SOURCE_NODE_ID);
            previous_records.push(SessionRecord {
                head,
                source: PathBuf::from(path),
                attachments: Default::default(),
            });
        }
        parse_changed_file_items(source, pricing, &changed_paths, &previous_records)?
    };
    record(
        format!("agent:{}:scan", source.agent),
        scan_started.elapsed(),
    );

    let previous_identities: HashMap<SessionReference, (ProjectIdentity, Option<String>)> = upserts
        .iter()
        .filter_map(|session| {
            let mut lookup = session.head.reference.clone();
            lookup.source_node_id = node.to_owned();
            let meta = by_ref.get(&lookup)?;
            Some((session.head.reference.clone(), local_identity_tuple(meta)))
        })
        .collect();
    for session in &mut upserts {
        let previous = previous_identities
            .get(&session.head.reference)
            .map(|(identity, signature)| (identity, signature.as_deref()));
        agents::complete_projections_with_previous(session, previous);
        session.set_source_node(node);
    }

    let upserted_refs: HashSet<&SessionReference> = upserts
        .iter()
        .map(|session| &session.head.reference)
        .collect();
    let mut removed = missing_removed;
    if is_db {
        let changed_key_set: HashSet<&str> =
            changed_items.iter().map(|item| item.key.as_str()).collect();
        for meta in metas {
            let root_key = root_key_for_meta(&source.agent, meta, &by_ref);
            if changed_key_set.contains(root_key) && !upserted_refs.contains(meta.reference) {
                removed.push(meta.reference.clone());
            }
        }
    } else {
        let changed_path_set: HashSet<&Path> = changed_items
            .iter()
            .filter_map(|item| item.path.as_deref())
            .collect();
        for path in &changed_path_set {
            for meta in by_path.get(path).into_iter().flatten() {
                if upserted_refs.contains(meta.reference) {
                    continue;
                }
                if source.retains_missing_source(path)? {
                    continue;
                }
                if source.agent == "pi"
                    && meta.reference.session_id == "session"
                    && upserts.iter().any(|session| session.source == *path)
                {
                    removed.push(meta.reference.clone());
                    continue;
                }
                if path.try_exists()? {
                    bail!(
                        "Previously cached session could not be parsed from {}; retaining cached sessions",
                        path.display()
                    );
                }
                removed.push(meta.reference.clone());
            }
        }
    }

    let parsed_paths: HashSet<&Path> = upserts.iter().map(|s| s.source.as_path()).collect();
    let parsed_ids: HashSet<&str> = upserts
        .iter()
        .map(|s| s.head.reference.session_id.as_str())
        .collect();
    let mut fp_delta = SourceStateDelta::default();
    for item in &changed_items {
        fp_delta
            .file_upserts
            .insert(item.key.clone(), item.fingerprint.clone());
        if is_db {
            fp_delta
                .database_upserts
                .insert(item.key.clone(), item.fingerprint.clone());
        }
        let produced = match &item.path {
            Some(path) => parsed_paths.contains(path.as_path()),
            None => parsed_ids.contains(item.key.as_str()),
        };
        if produced {
            if persisted.empty_sources.contains(&item.key) {
                fp_delta.empty_removes.insert(item.key.clone());
            }
        } else if !persisted.empty_sources.contains(&item.key) {
            fp_delta.empty_adds.insert(item.key.clone());
        }
    }
    for key in persisted.files.keys() {
        if !present_keys.contains(key.as_str()) {
            fp_delta.file_removes.insert(key.clone());
        }
    }
    for key in persisted.database_sessions.keys() {
        if !present_keys.contains(key.as_str()) {
            fp_delta.database_removes.insert(key.clone());
        }
    }
    for key in &persisted.empty_sources {
        if !present_keys.contains(key.as_str()) {
            fp_delta.empty_removes.insert(key.clone());
        }
    }

    let update = JsonInventoryUpdate {
        agent: source.agent.clone(),
        node: node.to_owned(),
        fingerprint: before.to_owned(),
        database_stamp: db_stamp.map(str::to_owned),
        parser_version: agents::parser_version(&source.agent).to_owned(),
        root: source.scan_path.to_string_lossy().into_owned(),
        antigravity_profiles: source
            .antigravity_profiles
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        claude_roots: source.claude_roots.clone(),
        has_item_fingerprints: true,
        fingerprint_delta: (!fp_delta.is_empty()).then_some(fp_delta),
        sync_existing_source_state: state_matches,
    };

    Ok(Some(AgentRefreshOutcome {
        upserts,
        removed,
        update: Some(update),
        hit_cache: false,
    }))
}

fn check_fresh_on_reader(
    cache: &Cache,
    sources: &[AgentSource],
    pricing: &Pricing,
    node: &str,
) -> Result<(bool, HashMap<String, Vec<Item>>)> {
    let mut precomputed = HashMap::new();
    if sources.is_empty() {
        return Ok((true, precomputed));
    }
    for source in sources {
        if !cache.is_repriced(&source.agent, pricing)? {
            return Ok((false, precomputed));
        }
    }
    let agent_names: Vec<&str> = sources.iter().map(|source| source.agent.as_str()).collect();
    let baseline = cache.source_fast_check_for_agents(node, &agent_names)?;
    let mut checker = IdentityChecker::new();
    let mut all_fresh = true;
    for source in sources {
        if baseline.pending_reindex.contains(&source.agent) {
            all_fresh = false;
            continue;
        }
        let has_existing = baseline
            .session_counts
            .get(&source.agent)
            .copied()
            .unwrap_or(0)
            > 0;
        if has_existing && !source_present(source)? {
            all_fresh = false;
            continue;
        }
        let identities_current = baseline
            .distinct_identities
            .get(&source.agent)
            .into_iter()
            .flatten()
            .all(|row| {
                checker.is_current(
                    node,
                    &row.directory,
                    &row.recorded_git_remotes,
                    &row.project_identity,
                    row.project_identity_resolver_revision.as_deref(),
                    row.project_identity_input_signature.as_deref(),
                )
            });
        if !identities_current {
            all_fresh = false;
            continue;
        }
        let inv = baseline.inventories.get(&source.agent);
        let inv_matches = inv.is_some_and(|inv| inventory_matches_source(inv, source, node));
        let state = baseline.source_states.get(&source.agent);
        let state_matches =
            state.is_some_and(|state| source_state_matches_source(state, source, node));
        if source.is_database_source() {
            let db_stamp = database_stamp(source)?.filter(|s| !s.is_empty());
            if let Some(current_stamp) = db_stamp.as_deref() {
                let cached_stamp = inv
                    .filter(|_| inv_matches)
                    .and_then(|inv| inv.database_stamp.as_deref())
                    .or_else(|| {
                        state
                            .filter(|_| state_matches)
                            .and_then(|state| state.database_stamp.as_deref())
                    });
                if cached_stamp == Some(current_stamp) {
                    continue;
                }
            }
            all_fresh = false;
            continue;
        }
        let Some(inv) = inv else {
            all_fresh = false;
            continue;
        };
        let items = inventory(source)?;
        let before = format!(
            "{node}:{}",
            signature_from_inventory(source, &items_signature(&items))?
        );
        if inv.fingerprint != before {
            all_fresh = false;
        }
        // Retain the already-walked inventory so a writable refresh pass never re-walks any agent.
        if node == LOCAL_SOURCE_NODE_ID {
            precomputed.insert(source.agent.clone(), items);
        }
    }
    Ok((all_fresh, precomputed))
}

/// Refreshes `sources` in the cache at `path` without loading full `SessionHead`s or building a
/// `SessionIndex`. When `reader` is already open, checks freshness read-only first and reuses any
/// walked file inventory if a write pass is needed. Returns `true` when the writable pass ran.
pub fn refresh_with_reader(
    reader: Option<&Cache>,
    sources: &[AgentSource],
    pricing: &Pricing,
    path: &Path,
    node: &str,
) -> Result<bool> {
    let mut precomputed = if let Some(reader) = reader {
        match check_fresh_on_reader(reader, sources, pricing, node) {
            Ok((true, _)) => return Ok(false),
            Ok((false, items)) => items,
            Err(_) => HashMap::new(),
        }
    } else {
        HashMap::new()
    };
    let mut cache = Cache::open(Some(path))?;
    for source in sources {
        cache.reprice(&source.agent, pricing)?;
    }
    let agent_names: Vec<&str> = sources.iter().map(|source| source.agent.as_str()).collect();
    for attempt in 0..3 {
        let baseline = cache.source_lightweight_baseline_for_agents(node, &agent_names)?;
        let mut previous = HashMap::<String, Vec<LightweightSessionRow>>::new();
        for row in baseline.rows {
            previous
                .entry(row.reference.agent_name.clone())
                .or_default()
                .push(row);
        }
        let mut sessions = Vec::new();
        let mut removed = Vec::new();
        let mut updates = Vec::new();
        let mut failures = Vec::new();
        let mut needs_publication = false;
        let mut noop_record = |_: String, _: Duration| {};
        for source in sources {
            let old = previous.remove(&source.agent).unwrap_or_default();
            let store = ExistingStore::Lightweight { rows: &old };
            let cached_items = if attempt == 0 {
                precomputed.remove(&source.agent)
            } else {
                None
            };
            match refresh_single_agent(
                &cache,
                source,
                node,
                pricing,
                &store,
                baseline.inventories.get(&source.agent),
                baseline.source_states.get(&source.agent),
                baseline.pending_reindex.contains(&source.agent),
                cached_items,
                &mut noop_record,
            ) {
                Ok(outcome) => {
                    if !outcome.upserts.is_empty()
                        || !outcome.removed.is_empty()
                        || outcome.update.is_some()
                    {
                        needs_publication = true;
                    }
                    sessions.extend(outcome.upserts);
                    removed.extend(outcome.removed);
                    if let Some(update) = outcome.update {
                        updates.push(update);
                    }
                }
                Err(error) => {
                    failures.push(format!(
                        "[{}] Scan failed at {}: {error:#}",
                        source.agent,
                        source.scan_path.display()
                    ));
                }
            }
        }
        if needs_publication
            && !cache.apply_json_index_updates(
                &mut sessions,
                &removed,
                &updates,
                &baseline.revision,
            )?
        {
            continue;
        }
        if !failures.is_empty() {
            bail!("{}", failures.join("\n"));
        }
        return Ok(true);
    }
    bail!(
        "Cache changed repeatedly during the JSON scan; retry after the active publication completes"
    )
}

#[cfg(test)]
pub fn refresh(sources: &[AgentSource], pricing: &Pricing, path: &Path, node: &str) -> Result<()> {
    refresh_with_reader(None, sources, pricing, path, node).map(|_| ())
}

/// Scans `sources` into the cache at `path` and returns the filtered index, reusing cached
/// sessions of sources whose inventory is unchanged. `record` receives per-agent timings.
pub fn run(
    sources: &[AgentSource],
    options: &ScanOptions,
    pricing: &Pricing,
    path: &Path,
    node: &str,
    mut record: impl FnMut(String, Duration),
) -> Result<SessionIndex> {
    let mut cache = Cache::open(Some(path))?;
    for source in sources {
        cache.reprice(&source.agent, pricing)?;
    }
    let agent_names: Vec<&str> = sources.iter().map(|source| source.agent.as_str()).collect();
    for _ in 0..3 {
        let baseline = cache.source_json_baseline_for_agents(node, &agent_names)?;
        let mut previous = HashMap::<String, Vec<SessionHead>>::new();
        for head in baseline.heads {
            previous
                .entry(head.reference.agent_name.clone())
                .or_default()
                .push(head);
        }
        let mut heads = Vec::new();
        let mut sessions = Vec::new();
        let mut removed = Vec::new();
        let mut updates = Vec::new();
        let mut failures = Vec::new();
        let mut needs_publication = false;
        for source in sources {
            let old = previous.remove(&source.agent).unwrap_or_default();
            let store = ExistingStore::Full {
                heads: &old,
                source_paths: &baseline.source_paths,
            };
            match refresh_single_agent(
                &cache,
                source,
                node,
                pricing,
                &store,
                baseline.inventories.get(&source.agent),
                baseline.source_states.get(&source.agent),
                baseline.pending_reindex.contains(&source.agent),
                None,
                &mut record,
            ) {
                Ok(outcome) => {
                    if outcome.hit_cache {
                        heads.extend(old);
                    } else {
                        let replaced: HashSet<SessionReference> = outcome
                            .upserts
                            .iter()
                            .map(|session| session.head.reference.clone())
                            .chain(outcome.removed.iter().cloned())
                            .collect();
                        heads.extend(
                            old.into_iter()
                                .filter(|head| !replaced.contains(&head.reference)),
                        );
                        heads.extend(outcome.upserts.iter().map(|session| session.head.clone()));
                    }
                    if !outcome.upserts.is_empty()
                        || !outcome.removed.is_empty()
                        || outcome.update.is_some()
                    {
                        needs_publication = true;
                    }
                    sessions.extend(outcome.upserts);
                    removed.extend(outcome.removed);
                    if let Some(update) = outcome.update {
                        updates.push(update);
                    }
                }
                Err(error) => {
                    failures.push(format!(
                        "[{}] Scan failed at {}: {error:#}",
                        source.agent,
                        source.scan_path.display()
                    ));
                }
            }
        }
        if needs_publication
            && !cache.apply_json_index_updates(
                &mut sessions,
                &removed,
                &updates,
                &baseline.revision,
            )?
        {
            continue;
        }
        if !failures.is_empty() {
            bail!("{}", failures.join("\n"));
        }
        return Ok(output(heads, options));
    }
    bail!(
        "Cache changed repeatedly during the JSON scan; retry after the active publication completes"
    )
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod incremental_tests {
    use super::*;
    use std::fs;

    fn claude_source(root: &Path) -> AgentSource {
        AgentSource {
            antigravity_profiles: None,
            claude_roots: None,
            agent: "claudecode".into(),
            data_root: root.join("claude"),
            scan_path: root.join("claude/projects"),
        }
    }

    fn write_claude(project: &Path, id: &str, text: &str) -> PathBuf {
        fs::create_dir_all(project).unwrap();
        let path = project.join(format!("{id}.jsonl"));
        fs::write(
            &path,
            format!(
                "{}\n",
                serde_json::json!({
                    "type": "user",
                    "uuid": format!("{id}-u1"),
                    "timestamp": "2026-10-01T00:00:00.000Z",
                    "cwd": "/work/demo",
                    "sessionId": id,
                    "message": { "role": "user", "content": text }
                })
            ),
        )
        .unwrap();
        path
    }

    fn write_codex(root: &Path, id: &str, text: &str) -> PathBuf {
        let dir = root.join("codex/sessions");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("rollout-{id}.jsonl"));
        fs::write(
            &path,
            format!(
                "{}\n{}\n",
                serde_json::json!({"type":"session_meta","timestamp":"2026-09-01T10:00:00Z","payload":{"id":id,"cwd":root.to_string_lossy()}}),
                serde_json::json!({"type":"response_item","timestamp":"2026-09-01T10:00:01Z","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":text}]}}),
            ),
        )
        .unwrap();
        path
    }

    #[test]
    fn single_file_edit_reparses_only_changed_file_and_keeps_other_agents_valid() {
        let temp = tempfile::tempdir().unwrap();
        let claude = claude_source(temp.path());
        let project = claude.scan_path.join("-work-demo");
        for i in 0..5 {
            write_claude(&project, &format!("s-{i}"), &format!("prompt {i}"));
        }
        let codex = AgentSource {
            antigravity_profiles: None,
            claude_roots: None,
            agent: "codex".into(),
            data_root: temp.path().join("codex"),
            scan_path: temp.path().join("codex/sessions"),
        };
        write_codex(temp.path(), "c-0", "codex prompt");

        let db = temp.path().join("cache.db");
        let pricing = Pricing::bundled();
        let initial = run(
            &[claude.clone(), codex.clone()],
            &ScanOptions::default(),
            &pricing,
            &db,
            LOCAL_SOURCE_NODE_ID,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(initial.sessions.len(), 6);

        // Edit 1 Claude file and run scoped single-agent refresh; untouched Claude sessions
        // must not rewrite messages, and Codex's inventory must stay valid afterward.
        let cache = Cache::open(Some(&db)).unwrap();
        cache
            .connection()
            .execute_batch(
                "CREATE TRIGGER reject_untouched_claude BEFORE INSERT ON messages \
                 WHEN NEW.agent_name='claudecode' AND NEW.session_id<>'s-0' \
                 BEGIN SELECT RAISE(ABORT, 'reparsed untouched claude session'); END; \
                 CREATE TRIGGER reject_codex_write BEFORE INSERT ON messages \
                 WHEN NEW.agent_name='codex' \
                 BEGIN SELECT RAISE(ABORT, 'reparsed untouched codex session'); END;",
            )
            .unwrap();
        drop(cache);

        write_claude(&project, "s-0", "updated prompt 0");
        let scoped = run(
            std::slice::from_ref(&claude),
            &ScanOptions::default(),
            &pricing,
            &db,
            LOCAL_SOURCE_NODE_ID,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(scoped.sessions.len(), 5);
        assert!(
            scoped
                .sessions
                .iter()
                .any(|head| head.reference.session_id == "s-0" && head.title == "updated prompt 0")
        );

        // Running across both agents must hit cache for both (zero cross-agent invalidation).
        let mut events = Vec::new();
        let both = run(
            &[claude, codex],
            &ScanOptions::default(),
            &pricing,
            &db,
            LOCAL_SOURCE_NODE_ID,
            |label, _| events.push(label),
        )
        .unwrap();
        assert_eq!(both.sessions.len(), 6);
        assert!(
            events.iter().all(|label| label.ends_with(":cache")),
            "{events:?}"
        );
    }

    #[test]
    fn corrupted_or_unreadable_file_during_incremental_refresh_retains_cached_sessions() {
        let temp = tempfile::tempdir().unwrap();
        let claude = claude_source(temp.path());
        let project = claude.scan_path.join("-work-demo");
        let f0 = write_claude(&project, "s-0", "good session zero");
        let _f1 = write_claude(&project, "s-1", "good session one");

        let db = temp.path().join("cache.db");
        let pricing = Pricing::bundled();
        let initial = run(
            std::slice::from_ref(&claude),
            &ScanOptions::default(),
            &pricing,
            &db,
            LOCAL_SOURCE_NODE_ID,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(initial.sessions.len(), 2);

        // Corrupt s-0 on disk: incremental refresh must fail and retain both cached sessions.
        fs::write(&f0, "not valid json\n").unwrap();
        let err = run(
            std::slice::from_ref(&claude),
            &ScanOptions::default(),
            &pricing,
            &db,
            LOCAL_SOURCE_NODE_ID,
            |_, _| {},
        );
        assert!(err.is_err());
        let cached = Cache::open_read_only(&db).unwrap().snapshot().unwrap();
        assert_eq!(cached.len(), 2);
        assert!(
            cached
                .iter()
                .any(|head| head.reference.session_id == "s-0" && head.title == "good session zero")
        );

        // Also verify `refresh()` retains cached sessions on unreadable files.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            write_claude(&project, "s-0", "good session zero");
            fs::set_permissions(&f0, fs::Permissions::from_mode(0o000)).unwrap();
            let unreadable = refresh(
                std::slice::from_ref(&claude),
                &pricing,
                &db,
                LOCAL_SOURCE_NODE_ID,
            );
            fs::set_permissions(&f0, fs::Permissions::from_mode(0o644)).unwrap();
            assert!(unreadable.is_err());
            assert_eq!(
                Cache::open_read_only(&db)
                    .unwrap()
                    .snapshot()
                    .unwrap()
                    .len(),
                2
            );
        }
    }

    #[test]
    fn reuses_web_agent_scanner_source_state_and_database_stamp_without_rescanning() {
        let temp = tempfile::tempdir().unwrap();
        let source = AgentSource {
            antigravity_profiles: None,
            claude_roots: None,
            agent: "cursor".into(),
            data_root: temp.path().join("cursor"),
            scan_path: temp.path().join("cursor"),
        };
        fs::create_dir_all(source.scan_path.join("globalStorage")).unwrap();
        let cursor_db =
            rusqlite::Connection::open(source.scan_path.join("globalStorage/state.vscdb")).unwrap();
        cursor_db
            .execute_batch("CREATE TABLE cursorDiskKV(key TEXT PRIMARY KEY, value TEXT NOT NULL)")
            .unwrap();
        cursor_db
            .execute(
                "INSERT INTO cursorDiskKV VALUES('composerData:c1', ?1)",
                [
                    serde_json::json!({"composerId":"c1","createdAt":1000,"lastSendTime":2000})
                        .to_string(),
                ],
            )
            .unwrap();
        cursor_db
            .execute(
                "INSERT INTO cursorDiskKV VALUES('bubbleId:c1:u', ?1)",
                [serde_json::json!({"type":1,"text":"Hello Cursor"}).to_string()],
            )
            .unwrap();
        drop(cursor_db);

        let db = temp.path().join("cache.db");
        let pricing = std::sync::Arc::new(Pricing::bundled());
        let mut cache = Cache::open(Some(&db)).unwrap();
        let mut scanner =
            crate::discovery::AgentScanner::new(source.clone(), db.clone(), pricing.clone());
        let mut batch = scanner.refresh(None).unwrap();
        cache
            .apply_checkpoint(
                &mut batch.sessions,
                &batch.removed,
                "cursor",
                &batch.checkpoint,
                batch.complete,
            )
            .unwrap();
        batch.on_reject.take();
        cache
            .connection()
            .execute_batch(
                "CREATE TRIGGER reject_cursor_reparse BEFORE INSERT ON messages \
                 BEGIN SELECT RAISE(ABORT, 'cursor database was rescanned'); END;",
            )
            .unwrap();
        drop(cache);

        // First CLI json_scan after Web AgentScanner must hit database_stamp immediately.
        let mut events = Vec::new();
        let index = run(
            std::slice::from_ref(&source),
            &ScanOptions::default(),
            &pricing,
            &db,
            LOCAL_SOURCE_NODE_ID,
            |label, _| events.push(label),
        )
        .unwrap();
        assert_eq!(index.sessions.len(), 1);
        assert_eq!(events, vec!["agent:cursor:cache"]);
    }
}
