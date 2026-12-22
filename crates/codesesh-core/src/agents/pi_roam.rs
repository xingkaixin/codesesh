use super::{ParsedSession, claudecode::common::*, open_readonly_sqlite, pi};
use crate::{model::*, pricing::Pricing};
use anyhow::{Context, Result};
use rusqlite::Connection;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
};

mod transcript;

use transcript::{
    ConversationMeta, SubagentLinks, load_conversations, load_entries, parse_transcript,
};

const AGENTS_TABLE: &str = "pi.sessions.store:pi.sessions.agents";
const CONVERSATIONS_TABLE: &str = "pi.sessions.store:pi.sessions.conversations";
const SETTINGS_TABLE: &str = "pi.sessions.store:pi.sessions.settings";
const WORKSPACES_TABLE: &str = "pi.things.store:pi.things.workspaces";
const THINGS_TABLE: &str = "pi.things.store:pi.things.things";
const PLACES_TABLE: &str = "pi.things.store:pi.things.places";
const WIDGET_VERSIONS_TABLE: &str = "pi.html-widgets.store:pi.html-widgets.versions";
const SESSION_WORKSPACE_KIND: &str = "pi.sessions.session";
const PROJECT_WORKSPACE_KIND: &str = "pi.coding.project";
const WIDGET_THING_KIND: &str = "pi.html-widgets.widget";
const MAX_WIDGET_HTML_BYTES: usize = 256 * 1024;

#[derive(Clone, Default)]
struct WorkspaceRow {
    kind: String,
    name: String,
    parent: String,
    made_at: Option<i64>,
    touched_at: Option<i64>,
    archived: bool,
}

#[derive(Clone, Default)]
struct ConversationRow {
    conversation: String,
    name: String,
    directory: String,
    last_activity_at: Option<i64>,
    archived: bool,
    subagent: bool,
}

#[derive(Clone, Default)]
struct AgentRow {
    agent_thing: String,
    created_at: Option<i64>,
    last_message_at: Option<i64>,
    answered_at: Option<i64>,
    directory: String,
    stand_in: String,
    main: i64,
}

#[derive(Default)]
struct ServerCatalog {
    agents: HashMap<String, AgentRow>,
    workspaces: HashMap<String, WorkspaceRow>,
    conversations: HashMap<String, Vec<ConversationRow>>,
    things: HashMap<String, String>,
    session_widgets: HashMap<String, Vec<String>>,
    widget_versions: HashMap<String, Vec<(i64, String)>>,
}

pub(crate) fn is_pi_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    (1..=32).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-' || *b == b'_')
}

fn is_safe_session_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\', '\0']) && id != ".."
}

/// Identifies `<instance>/workers/<session_id>/store.sqlite` under either a multi-instance `pis/`
/// root or a single `--dir` instance root.
pub(crate) fn is_worker_store(root: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(root) else {
        return false;
    };
    let mut parts = Vec::with_capacity(4);
    for component in relative.components() {
        let std::path::Component::Normal(part) = component else {
            return false;
        };
        let Some(part) = part.to_str() else {
            return false;
        };
        parts.push(part);
        if parts.len() > 4 {
            return false;
        }
    }
    match parts.as_slice() {
        ["workers", session_id, "store.sqlite"] => {
            is_safe_session_id(session_id) && !root.join("workers/server/store.sqlite").is_file()
        }
        [instance, "workers", session_id, "store.sqlite"] => {
            is_pi_name(instance)
                && is_safe_session_id(session_id)
                && !root.join("server/store.sqlite").is_file()
        }
        _ => false,
    }
}

pub(crate) fn normalize_worker_store_path(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let normalized = if name == "store.sqlite" {
        path.to_path_buf()
    } else if matches!(name, "store.sqlite-wal" | "store.sqlite-journal") {
        path.with_file_name("store.sqlite")
    } else {
        return None;
    };
    Some(normalized)
}

fn worker_parts(path: &Path) -> Option<(&Path, &str)> {
    if path.file_name().and_then(|n| n.to_str()) != Some("store.sqlite") {
        return None;
    }
    let session_dir = path.parent()?;
    let session_id = session_dir.file_name()?.to_str()?;
    if !is_safe_session_id(session_id) {
        return None;
    }
    let workers_dir = session_dir.parent()?;
    if workers_dir.file_name().and_then(|n| n.to_str()) != Some("workers") {
        return None;
    }
    let instance_dir = workers_dir.parent()?;
    Some((instance_dir, session_id))
}

pub(crate) fn instance_dirs(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    match std::fs::metadata(root) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => return Ok(Vec::new()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    }
    let single_instance = root.join("server/store.sqlite").is_file()
        || (root.join("workers").is_dir() && !root.join("workers/server/store.sqlite").is_file());
    if single_instance {
        return Ok(vec![root.to_path_buf()]);
    }
    let mut instances = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !is_pi_name(&name) {
            continue;
        }
        instances.push(entry.path());
    }
    instances.sort();
    Ok(instances)
}

pub(crate) fn worker_store_paths(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for instance in instance_dirs(root)? {
        let workers = instance.join("workers");
        let entries = match std::fs::read_dir(&workers) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for entry in entries {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !is_safe_session_id(&name) {
                continue;
            }
            let store = entry.path().join("store.sqlite");
            if store.is_file() {
                paths.push(store);
            }
        }
    }
    paths.sort();
    Ok(paths)
}

pub fn scan(root: &Path, pricing: &Pricing) -> Result<Vec<ParsedSession>> {
    match std::fs::metadata(root) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => anyhow::bail!("Agent source root is not a directory: {}", root.display()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    }
    let paths = worker_store_paths(root).context("enumerating Pi Roam sources")?;
    let mut sessions = scan_paths(pricing, &paths)?;
    sessions.sort_by(|a, b| {
        b.detail
            .head
            .time_updated
            .total_cmp(&a.detail.head.time_updated)
            .then_with(|| {
                a.detail
                    .head
                    .reference
                    .session_id
                    .cmp(&b.detail.head.reference.session_id)
            })
    });
    Ok(sessions)
}

pub fn scan_paths(pricing: &Pricing, paths: &[PathBuf]) -> Result<Vec<ParsedSession>> {
    let mut by_instance = BTreeMap::<PathBuf, BTreeSet<PathBuf>>::new();
    for raw in paths {
        let Some(path) = normalize_worker_store_path(raw) else {
            continue;
        };
        let Some((instance_dir, _)) = worker_parts(&path) else {
            continue;
        };
        by_instance
            .entry(instance_dir.to_path_buf())
            .or_default()
            .insert(path);
    }
    let mut sessions = Vec::new();
    for (instance_dir, worker_paths) in by_instance {
        let catalog = load_instance_catalog(&instance_dir)?;
        for worker_path in worker_paths {
            if !worker_path.try_exists()? {
                continue;
            }
            let Some((_, session_id)) = worker_parts(&worker_path) else {
                continue;
            };
            sessions.extend(parse_worker(&worker_path, session_id, &catalog, pricing)?);
        }
    }
    Ok(sessions)
}

#[derive(Default)]
pub(crate) struct ContextFingerprints {
    catalogs: HashMap<PathBuf, ServerCatalog>,
}

impl ContextFingerprints {
    pub(crate) fn fingerprint(&mut self, worker_path: &Path) -> Result<(f64, String, u64)> {
        let (instance_dir, session_id) = worker_parts(worker_path)
            .with_context(|| format!("invalid Pi Roam worker path: {}", worker_path.display()))?;
        if !self.catalogs.contains_key(instance_dir) {
            let catalog = load_instance_catalog(instance_dir)?;
            self.catalogs.insert(instance_dir.to_path_buf(), catalog);
        }
        let catalog = &self.catalogs[instance_dir];

        let mut hash = Sha256::new();
        let (mut activity, bytes) = hash_worker_files(&mut hash, worker_path)?;
        hash_session_catalog(&mut hash, catalog, session_id);
        if let Some(catalog_activity) = catalog_activity_ms(catalog, session_id) {
            activity = activity.max(catalog_activity);
        }
        Ok((activity, crate::hash::hex(&hash.finalize()), bytes))
    }
}

fn hash_str(hash: &mut Sha256, value: &str) {
    hash.update((value.len() as u64).to_le_bytes());
    hash.update(value.as_bytes());
}

fn hash_opt_i64(hash: &mut Sha256, value: Option<i64>) {
    match value {
        Some(v) => {
            hash.update([1]);
            hash.update(v.to_le_bytes());
        }
        None => hash.update([0]),
    }
}

fn hash_worker_files(hash: &mut Sha256, worker_path: &Path) -> Result<(f64, u64)> {
    let mut activity = 0.0_f64;
    let mut total_bytes = 0_u64;
    for suffix in ["", "-wal", "-journal"] {
        let path = if suffix.is_empty() {
            worker_path.to_path_buf()
        } else {
            PathBuf::from(format!("{}{suffix}", worker_path.to_string_lossy()))
        };
        let metadata = match path.metadata() {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        let (time, stamp) = crate::hash::file_stamp(&metadata)?;
        activity = activity.max(time);
        total_bytes = total_bytes.saturating_add(metadata.len());
        hash_str(hash, suffix);
        hash_str(hash, &stamp);
        #[cfg(windows)]
        {
            let handle = winapi_util::Handle::from_path(&path)?;
            let info = winapi_util::file::information(&handle)?;
            hash.update(info.volume_serial_number().to_le_bytes());
            hash.update(info.file_index().to_le_bytes());
        }
    }
    Ok((activity, total_bytes))
}

fn hash_session_catalog(hash: &mut Sha256, catalog: &ServerCatalog, session_id: &str) {
    match catalog.agents.get(session_id) {
        Some(agent) => {
            hash.update([1]);
            hash_str(hash, &agent.agent_thing);
            hash_opt_i64(hash, agent.created_at);
            hash_opt_i64(hash, agent.last_message_at);
            hash_opt_i64(hash, agent.answered_at);
            hash_str(hash, &agent.directory);
            hash_str(hash, &agent.stand_in);
            hash.update(agent.main.to_le_bytes());
            if let Some(convs) = catalog.conversations.get(&agent.agent_thing) {
                let mut sorted: Vec<&ConversationRow> = convs.iter().collect();
                sorted.sort_by(|a, b| a.conversation.cmp(&b.conversation));
                hash.update((sorted.len() as u64).to_le_bytes());
                for conv in sorted {
                    hash_str(hash, &conv.conversation);
                    hash_str(hash, &conv.name);
                    hash_str(hash, &conv.directory);
                    hash_opt_i64(hash, conv.last_activity_at);
                    hash.update([u8::from(conv.archived), u8::from(conv.subagent)]);
                }
            }
        }
        None => hash.update([0]),
    }
    match catalog
        .workspaces
        .get(session_id)
        .filter(|ws| ws.kind == SESSION_WORKSPACE_KIND)
    {
        Some(ws) => {
            hash.update([1]);
            hash_str(hash, &ws.name);
            hash_str(hash, &ws.parent);
            hash_opt_i64(hash, ws.made_at);
            hash_opt_i64(hash, ws.touched_at);
            hash.update([u8::from(ws.archived)]);
        }
        None => hash.update([0]),
    }
    if let Some(project) = project_name(&catalog.workspaces, session_id) {
        hash.update([1]);
        hash_str(hash, &project);
    } else {
        hash.update([0]);
    }
    if let Some(widgets) = catalog.session_widgets.get(session_id) {
        let mut sorted: Vec<&str> = widgets.iter().map(String::as_str).collect();
        sorted.sort_unstable();
        hash.update((sorted.len() as u64).to_le_bytes());
        for widget_id in sorted {
            hash_str(hash, widget_id);
            hash_str(
                hash,
                catalog.things.get(widget_id).map_or("", String::as_str),
            );
            let latest_version = catalog
                .widget_versions
                .get(widget_id)
                .and_then(|versions| versions.last())
                .map(|(version, _)| *version);
            hash_opt_i64(hash, latest_version);
        }
    } else {
        hash.update([0]);
    }
}

fn catalog_activity_ms(catalog: &ServerCatalog, session_id: &str) -> Option<f64> {
    let agent = catalog.agents.get(session_id);
    let workspace = catalog
        .workspaces
        .get(session_id)
        .filter(|ws| ws.kind == SESSION_WORKSPACE_KIND);
    let conv_activity = agent
        .and_then(|a| catalog.conversations.get(&a.agent_thing))
        .into_iter()
        .flatten()
        .filter_map(|c| c.last_activity_at)
        .max();
    [
        agent.and_then(|a| a.last_message_at),
        agent.and_then(|a| a.answered_at),
        agent.and_then(|a| a.created_at),
        workspace.and_then(|w| w.touched_at),
        workspace.and_then(|w| w.made_at),
        conv_activity,
    ]
    .into_iter()
    .flatten()
    .max()
    .map(|ms| ms as f64)
}

pub(super) fn has_table(db: &Connection, name: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        [name],
        |row| row.get(0),
    )?)
}

fn load_instance_catalog(instance_dir: &Path) -> Result<ServerCatalog> {
    let server_db = instance_dir.join("server/store.sqlite");
    if !server_db.try_exists()? {
        return Ok(ServerCatalog::default());
    }
    load_server_catalog(&server_db)
        .with_context(|| format!("reading Pi Roam server catalog {}", server_db.display()))
}

fn load_server_catalog(path: &Path) -> Result<ServerCatalog> {
    let db = open_readonly_sqlite(path)?;
    db.execute_batch("BEGIN")?;
    let mut catalog = ServerCatalog::default();

    if has_table(&db, AGENTS_TABLE)? {
        let sql = format!(
            "SELECT agentThing, session, createdAt, location, \
             lastMessageAt, answeredAt, standIn, main FROM \"{AGENTS_TABLE}\""
        );
        let mut stmt = db.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let session: String = row.get(1)?;
            let main_raw = row.get::<_, Option<String>>(7)?.unwrap_or_default();
            let main = main_raw.trim().parse::<i64>().unwrap_or(1).max(1);
            catalog.agents.insert(
                session,
                AgentRow {
                    agent_thing: row.get(0)?,
                    created_at: positive_i64(row.get(2)?),
                    directory: json_location_folder(
                        &row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    ),
                    last_message_at: positive_i64(row.get(4)?),
                    answered_at: positive_i64(row.get(5)?),
                    stand_in: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    main,
                },
            );
        }
    }

    if has_table(&db, WORKSPACES_TABLE)? {
        let sql = format!(
            "SELECT workspace, kind, name, parent, madeAt, touchedAt, archived \
             FROM \"{WORKSPACES_TABLE}\""
        );
        let mut stmt = db.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let workspace: String = row.get(0)?;
            let archived: i64 = row.get(6)?;
            catalog.workspaces.insert(
                workspace,
                WorkspaceRow {
                    kind: row.get(1)?,
                    name: row.get(2)?,
                    parent: row.get(3)?,
                    made_at: positive_i64(row.get(4)?),
                    touched_at: positive_i64(row.get(5)?),
                    archived: archived != 0,
                },
            );
        }
    }

    if has_table(&db, CONVERSATIONS_TABLE)? {
        let sql = format!(
            "SELECT agentThing, conversation, name, location, \
             lastActivityAt, archived, subagent \
             FROM \"{CONVERSATIONS_TABLE}\""
        );
        let mut stmt = db.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let agent_thing: String = row.get(0)?;
            let conv = ConversationRow {
                conversation: row.get(1)?,
                name: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                directory: json_location_folder(
                    &row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                ),
                last_activity_at: positive_i64(row.get(4)?),
                archived: row.get::<_, i64>(5)? != 0,
                subagent: row.get::<_, i64>(6)? != 0,
            };
            catalog
                .conversations
                .entry(agent_thing)
                .or_default()
                .push(conv);
        }
    }

    if has_table(&db, SETTINGS_TABLE)? {
        let sql = format!("SELECT agentThing, conversation, name FROM \"{SETTINGS_TABLE}\"");
        let mut stmt = db.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let agent_thing: String = row.get(0)?;
            let conversation: String = row.get(1)?;
            let name = row.get::<_, Option<String>>(2)?.unwrap_or_default();
            if !name.trim().is_empty()
                && let Some(list) = catalog.conversations.get_mut(&agent_thing)
                && let Some(item) = list.iter_mut().find(|c| c.conversation == conversation)
                && item.name.trim().is_empty()
            {
                item.name = name;
            }
        }
    }

    if has_table(&db, THINGS_TABLE)? {
        let sql = format!("SELECT thing, name FROM \"{THINGS_TABLE}\"");
        let mut stmt = db.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let thing: String = row.get(0)?;
            let name = row.get::<_, Option<String>>(1)?.unwrap_or_default();
            if !name.trim().is_empty() {
                catalog.things.insert(thing, name.trim().to_owned());
            }
        }
    }

    if has_table(&db, PLACES_TABLE)? {
        let sql = format!("SELECT workspace, thing FROM \"{PLACES_TABLE}\" WHERE kind = ?1");
        let mut stmt = db.prepare(&sql)?;
        let mut rows = stmt.query([WIDGET_THING_KIND])?;
        while let Some(row) = rows.next()? {
            let workspace: String = row.get(0)?;
            let thing: String = row.get(1)?;
            catalog
                .session_widgets
                .entry(workspace)
                .or_default()
                .push(thing);
        }
    }

    if has_table(&db, WIDGET_VERSIONS_TABLE)? {
        let sql = format!(
            "SELECT widget, version, html FROM \"{WIDGET_VERSIONS_TABLE}\" ORDER BY widget, version ASC"
        );
        let mut stmt = db.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let widget: String = row.get(0)?;
            let version: i64 = row.get(1)?;
            let html = row.get::<_, Option<String>>(2)?.unwrap_or_default();
            if !html.is_empty() && html.len() <= MAX_WIDGET_HTML_BYTES {
                catalog
                    .widget_versions
                    .entry(widget)
                    .or_default()
                    .push((version, html));
            }
        }
    }

    Ok(catalog)
}

fn positive_i64(value: Option<i64>) -> Option<i64> {
    value.filter(|v| *v > 0)
}

fn json_location_folder(raw: &str) -> String {
    serde_json::from_str::<Value>(raw)
        .ok()
        .and_then(|v| v["folder"].as_str().map(str::trim).map(str::to_owned))
        .unwrap_or_default()
}

fn project_name(workspaces: &HashMap<String, WorkspaceRow>, session_id: &str) -> Option<String> {
    let mut current = workspaces.get(session_id)?.parent.as_str();
    let mut hops = 0;
    while !current.is_empty() && hops < 16 {
        let ws = workspaces.get(current)?;
        if ws.kind == PROJECT_WORKSPACE_KIND {
            return title(&ws.name);
        }
        current = ws.parent.as_str();
        hops += 1;
    }
    None
}

fn build_subagent_links(
    session_id: &str,
    current_conversation: i64,
    convs: &[ConversationRow],
) -> SubagentLinks {
    let mut name_to_conv = HashMap::new();
    let mut active_names = HashMap::new();
    for conv in convs {
        if !conv.subagent {
            continue;
        }
        let name = conv.name.trim();
        if name.is_empty() {
            continue;
        }
        if conv.archived {
            name_to_conv
                .entry(name.to_owned())
                .or_insert_with(|| conv.conversation.clone());
        } else {
            active_names.insert(name.to_owned(), conv.conversation.clone());
        }
    }
    name_to_conv.extend(active_names);
    SubagentLinks {
        session_id: session_id.to_owned(),
        current_conversation,
        name_to_conv,
    }
}

fn subagent_conversation_ids(
    main_conv: i64,
    server_convs: &[ConversationRow],
    durable_convs: &HashMap<i64, ConversationMeta>,
) -> Vec<i64> {
    let mut ids = BTreeSet::new();
    for conv in server_convs {
        if conv.subagent
            && let Ok(id) = conv.conversation.trim().parse::<i64>()
            && id > 0
            && id != main_conv
        {
            ids.insert(id);
        }
    }
    for meta in durable_convs.values() {
        if meta.id > 0
            && meta.id != main_conv
            && (meta.owner_conversation_id != 0 || meta.parent_conversation_id.is_some())
        {
            ids.insert(meta.id);
        }
    }
    ids.into_iter().collect()
}

fn parse_worker(
    worker_path: &Path,
    session_id: &str,
    catalog: &ServerCatalog,
    pricing: &Pricing,
) -> Result<Vec<ParsedSession>> {
    let db = open_readonly_sqlite(worker_path)
        .with_context(|| format!("opening Pi Roam worker {}", worker_path.display()))?;
    db.execute_batch("BEGIN")?;

    let durable_convs = load_conversations(&db)?;
    let agent = catalog.agents.get(session_id);
    let workspace = catalog
        .workspaces
        .get(session_id)
        .filter(|ws| ws.kind == SESSION_WORKSPACE_KIND);
    let server_convs = agent
        .and_then(|a| catalog.conversations.get(&a.agent_thing))
        .map_or(&[][..], Vec::as_slice);
    let main_conv = agent.map_or(1, |a| a.main);
    let fallback_time = mtime(worker_path)?;

    let session_widgets = catalog
        .session_widgets
        .get(session_id)
        .map_or(&[][..], Vec::as_slice);
    let catalog_ctx = transcript::CatalogContext {
        things: &catalog.things,
        session_widgets,
        widget_versions: &catalog.widget_versions,
    };

    let child_conv_ids = subagent_conversation_ids(main_conv, server_convs, &durable_convs);
    let mut parsed_children = Vec::new();
    let mut non_empty_children = HashSet::new();
    for conv_id in child_conv_ids {
        // Forked subagents read only their own entries so prefix messages and token usage are
        // not double-counted against the main conversation.
        let entries = load_entries(&db, conv_id, false, &durable_convs)?;
        let links = build_subagent_links(session_id, conv_id, server_convs);
        let parsed = parse_transcript(&entries, &links, &catalog_ctx, pricing)?;
        if parsed.messages.is_empty() {
            continue;
        }
        non_empty_children.insert(conv_id);
        parsed_children.push((conv_id, parsed));
    }

    let mut out = Vec::with_capacity(parsed_children.len() + 1);

    let main_entries = load_entries(&db, main_conv, true, &durable_convs)?;
    let main_links = build_subagent_links(session_id, main_conv, server_convs);
    let main_parsed = parse_transcript(&main_entries, &main_links, &catalog_ctx, pricing)?;
    if !main_parsed.messages.is_empty() {
        let main_conv_key = main_conv.to_string();
        let main_conv_row = server_convs
            .iter()
            .find(|c| c.conversation == main_conv_key);
        let created = workspace
            .and_then(|w| w.made_at)
            .or_else(|| agent.and_then(|a| a.created_at))
            .or(main_parsed.first_time)
            .map(|ms| ms as f64)
            .unwrap_or(fallback_time);
        let updated = [
            main_parsed.last_time.map(|ms| ms as f64),
            agent.and_then(|a| a.last_message_at).map(|ms| ms as f64),
            agent.and_then(|a| a.answered_at).map(|ms| ms as f64),
            workspace.and_then(|w| w.touched_at).map(|ms| ms as f64),
            Some(created),
        ]
        .into_iter()
        .flatten()
        .fold(created, f64::max);

        let directory = main_conv_row
            .map(|c| c.directory.as_str())
            .filter(|d| !d.is_empty())
            .or_else(|| {
                agent
                    .map(|a| a.directory.as_str())
                    .filter(|d| !d.is_empty())
            })
            .unwrap_or_default()
            .to_owned();

        let stand_in = agent.map(|a| a.stand_in.trim()).filter(|s| !s.is_empty());
        let ws_title = workspace
            .map(|w| w.name.trim())
            .filter(|name| !name.is_empty())
            .filter(|name| stand_in != Some(*name) || main_parsed.first_prompt.is_none())
            .and_then(title);
        let session_title = ws_title
            .or(main_parsed.first_prompt)
            .or_else(|| {
                (!directory.is_empty())
                    .then(|| {
                        Path::new(&directory)
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    })
                    .and_then(|name| title(&name))
            })
            .unwrap_or_else(|| "Untitled Session".into());

        let mut session_detail = detail(
            SessionReference {
                source_node_id: local_source_node_id(),
                agent_name: "pi-roam".into(),
                session_id: session_id.to_owned(),
            },
            directory,
            session_title,
            created,
            updated,
            main_parsed.messages,
            main_parsed.models,
        );
        pi::apply_pi_stats(&mut session_detail, main_parsed.pruned);
        out.push(ParsedSession {
            source: worker_path.to_path_buf(),
            head: session_detail.head.clone(),
            detail: session_detail,
        });
    }

    for (conv_id, parsed) in parsed_children {
        let conv_key = conv_id.to_string();
        let conv_row = server_convs.iter().find(|c| c.conversation == conv_key);
        let created = parsed
            .first_time
            .or_else(|| agent.and_then(|a| a.created_at))
            .map(|ms| ms as f64)
            .unwrap_or(fallback_time);
        let updated = [
            parsed.last_time.map(|ms| ms as f64),
            conv_row
                .and_then(|c| c.last_activity_at)
                .map(|ms| ms as f64),
            Some(created),
        ]
        .into_iter()
        .flatten()
        .fold(created, f64::max);

        let directory = conv_row
            .map(|c| c.directory.as_str())
            .filter(|d| !d.is_empty())
            .or_else(|| {
                agent
                    .map(|a| a.directory.as_str())
                    .filter(|d| !d.is_empty())
            })
            .unwrap_or_default()
            .to_owned();
        let subagent_name = conv_row
            .map(|c| c.name.trim())
            .filter(|name| !name.is_empty())
            .and_then(title);
        let child_title = subagent_name
            .or(parsed.first_prompt)
            .unwrap_or_else(|| format!("Subagent {conv_id}"));
        let parent_id = durable_convs
            .get(&conv_id)
            .map(|meta| meta.owner_conversation_id)
            .filter(|&owner| {
                owner > 0
                    && owner != main_conv
                    && owner != conv_id
                    && non_empty_children.contains(&owner)
            })
            .map(|owner| format!("{session_id}.{owner}"))
            .unwrap_or_else(|| session_id.to_owned());

        let mut session_detail = detail(
            SessionReference {
                source_node_id: local_source_node_id(),
                agent_name: "pi-roam".into(),
                session_id: format!("{session_id}.{conv_id}"),
            },
            directory,
            child_title,
            created,
            updated,
            parsed.messages,
            parsed.models,
        );
        session_detail.head.parent_reference = Some(SessionReference {
            source_node_id: local_source_node_id(),
            agent_name: "pi-roam".into(),
            session_id: parent_id,
        });
        pi::apply_pi_stats(&mut session_detail, parsed.pruned);
        out.push(ParsedSession {
            source: worker_path.to_path_buf(),
            head: session_detail.head.clone(),
            detail: session_detail,
        });
    }

    Ok(out)
}

#[cfg(test)]
mod tests;
