pub(crate) fn parser_version(agent: &str) -> &'static str {
    if matches!(agent, "antigravity" | "antigravity-cli") {
        "rust-parser-v15"
    } else if agent == "grok" {
        "rust-parser-v13"
    } else if agent == "codex" {
        "rust-parser-v12"
    } else if agent == "pi" {
        "rust-parser-v11"
    } else if agent == "opencode" {
        "rust-parser-v9"
    } else if matches!(agent, "omp" | "claudecode" | "kimi-code") {
        "rust-parser-v8"
    } else if matches!(
        agent,
        "kimi" | "pi-roam" | "cursor" | "deepchat" | "dsh" | "droid"
    ) {
        "rust-parser-v7"
    } else {
        "rust-parser-v6"
    }
}

pub(crate) mod antigravity;
pub(crate) mod cherrystudio;
pub(crate) mod claudecode;
pub(crate) mod codex;
pub(crate) mod cursor;
pub(crate) mod deepchat;
pub(crate) mod dim;
pub(crate) mod droid;
pub(crate) mod dsh;
pub(crate) mod gemini_cli;
pub(crate) mod grok;
pub(crate) mod jsonl;
pub(crate) mod kimi;
pub(crate) mod kimi_code;
mod message_text;
pub(crate) mod minimax_code;
pub(crate) mod omp;
pub(crate) mod opencode;
pub(crate) mod parallel;
pub(crate) mod pi;
pub(crate) mod pi_roam;
mod tool_calls;
pub(crate) mod zcode;

pub use codex::parse as parse_codex;

use crate::{
    model::{AgentInfo, SessionDetail, SessionHead},
    pricing::Pricing,
};

#[derive(Clone, Debug)]
pub struct ParsedSession {
    pub head: SessionHead,
    pub source: std::path::PathBuf,
    pub detail: SessionDetail,
}

impl ParsedSession {
    pub(crate) fn set_source_node(&mut self, node: &str) {
        self.head.set_source_node(node);
        self.detail.head = self.head.clone();
        for activity in &mut self.detail.file_activity {
            activity.reference = self.head.reference.clone();
            activity.project_identity_key = self.head.project_identity.key.clone();
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SessionRecord {
    pub head: crate::model::SessionHead,
    pub source: std::path::PathBuf,
    pub attachments: dsh::AttachmentReferences,
}
impl From<&ParsedSession> for SessionRecord {
    fn from(session: &ParsedSession) -> Self {
        let mut head = session.head.clone();
        // Records outlive the batch as the scan baseline, which never reads the per-request
        // cost inputs; a Worker keeps every record for the life of the process.
        head.stats.cost_inputs = Vec::new();
        Self {
            head,
            source: session.source.clone(),
            attachments: if session.head.reference.agent_name == "dsh" {
                dsh::AttachmentReferences::from_messages(&session.detail.messages)
            } else {
                Default::default()
            },
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ScanDelta {
    pub upserts: Vec<ParsedSession>,
    pub removed: Vec<crate::model::SessionReference>,
    pub complete: bool,
}
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

pub fn catalog(count: usize) -> Vec<AgentInfo> {
    catalog_counts(&HashMap::from([("codex".into(), count)]))
}

pub(crate) fn catalog_counts(counts: &HashMap<String, usize>) -> Vec<AgentInfo> {
    let entries: Vec<serde_json::Value> = serde_json::from_str(include_str!("agents/catalog.json"))
        .expect("valid bundled agent catalog");
    entries
        .into_iter()
        .map(|entry| {
            let name = entry["name"].as_str().unwrap().to_owned();
            let count = counts.get(&name).copied().unwrap_or(0);
            AgentInfo {
                name,
                display_name: entry["displayName"].as_str().unwrap().into(),
                count,
                available: count > 0,
            }
        })
        .collect()
}

pub(crate) fn scan_agent(
    agent: &str,
    scan_path: &Path,
    data_root: &Path,
    pricing: &Pricing,
    cached_sources: &jsonl::CachedSources<'_>,
) -> anyhow::Result<Vec<ParsedSession>> {
    match agent {
        "antigravity" | "antigravity-cli" => antigravity::scan(scan_path, pricing, agent),
        "gemini-cli" => gemini_cli::scan(scan_path, pricing),
        "claudecode" | "qoder" | "qoder-cn" => claudecode::scan_as(scan_path, agent, pricing),
        "codex" => codex::scan(data_root, pricing),
        "cursor" => cursor::scan(scan_path, pricing),
        "droid" => droid::scan(scan_path, data_root, pricing),
        "kimi" => kimi::scan_cached(scan_path, data_root, pricing, cached_sources),
        "kimi-code" => kimi_code::scan_cached(scan_path, pricing, cached_sources),
        "grok" => grok::scan_cached(scan_path, pricing, cached_sources),
        "pi" => pi::scan(scan_path, pricing),
        "pi-roam" => pi_roam::scan(scan_path, pricing),
        "omp" => omp::scan(scan_path, pricing),
        "opencode" => opencode::scan_database(scan_path, "opencode", true, pricing),
        "zcode" => zcode::scan(scan_path, pricing),
        "minimax-code" => minimax_code::scan(scan_path, pricing),
        "dim" => dim::scan(scan_path, pricing),
        "dsh" => dsh::scan(scan_path, pricing),
        "deepchat" => deepchat::scan(scan_path, pricing),
        "cherrystudio" => cherrystudio::scan(scan_path, pricing),
        _ => anyhow::bail!("Unknown agent: {agent}"),
    }
}

pub(crate) fn open_readonly_sqlite(
    path: impl AsRef<Path>,
) -> rusqlite::Result<rusqlite::Connection> {
    let db =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(db)
}

#[derive(Clone, Debug)]
enum WalCycle {
    Empty,
    Active {
        ckpt: u32,
        salt1: u32,
        salt2: u32,
        offset: u64,
    },
}

/// Tracks SQLite WAL frames against the exact B-tree pages belonging to a set of relevant tables,
/// allowing read-only fast-skip on unrelated table writes without missing any DML or DDL.
#[derive(Clone, Debug)]
pub(crate) struct SqliteWalTableState {
    main_stamp: String,
    page_size: u32,
    schema_cookie: u32,
    relevant_pages: std::collections::HashSet<u32>,
    wal: WalCycle,
}

pub(crate) struct SqliteWalProbe {
    main_stamp: String,
    wal_stamp: Option<String>,
    wal_page_size: Option<u32>,
    wal: WalCycle,
}

pub(crate) struct SqliteWalCaptured {
    probe: SqliteWalProbe,
    page_size: u32,
    schema_cookie: u32,
    relevant_pages: std::collections::HashSet<u32>,
}

const WAL_HEADER_SIZE: u64 = 32;
const WAL_FRAME_HEADER_SIZE: u64 = 24;
const WAL_FORMAT_VERSION: u32 = 3_007_000;
const SQLITE_SCHEMA_COOKIE_OFFSET: u64 = 40;

fn sqlite_sidecar_path(db_path: &Path, suffix: &str) -> PathBuf {
    let mut raw = db_path.as_os_str().to_owned();
    raw.push(suffix);
    PathBuf::from(raw)
}

fn read_wal_header(file: &mut std::fs::File) -> Option<(u32, u32, u32, u32)> {
    use std::io::{Read, Seek, SeekFrom};
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut hdr = [0u8; 32];
    file.read_exact(&mut hdr).ok()?;
    let magic = u32::from_be_bytes(hdr[0..4].try_into().ok()?);
    if magic != 0x377f_0682 && magic != 0x377f_0683 {
        return None;
    }
    let version = u32::from_be_bytes(hdr[4..8].try_into().ok()?);
    if version != WAL_FORMAT_VERSION {
        return None;
    }
    let page_size = u32::from_be_bytes(hdr[8..12].try_into().ok()?);
    if !(512..=65536).contains(&page_size) || !page_size.is_power_of_two() {
        return None;
    }
    let ckpt = u32::from_be_bytes(hdr[12..16].try_into().ok()?);
    let salt1 = u32::from_be_bytes(hdr[16..20].try_into().ok()?);
    let salt2 = u32::from_be_bytes(hdr[20..24].try_into().ok()?);
    Some((page_size, ckpt, salt1, salt2))
}

fn scan_wal_last_commit(
    file: &mut std::fs::File,
    file_len: u64,
    page_size: u32,
    salt1: u32,
    salt2: u32,
) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};
    let frame_size = WAL_FRAME_HEADER_SIZE + u64::from(page_size);
    let mut pos = WAL_HEADER_SIZE;
    let mut last_commit = WAL_HEADER_SIZE;
    let mut fh = [0u8; 24];
    while pos.saturating_add(frame_size) <= file_len {
        file.seek(SeekFrom::Start(pos)).ok()?;
        file.read_exact(&mut fh).ok()?;
        let db_size = u32::from_be_bytes(fh[4..8].try_into().ok()?);
        let fs1 = u32::from_be_bytes(fh[8..12].try_into().ok()?);
        let fs2 = u32::from_be_bytes(fh[12..16].try_into().ok()?);
        if fs1 != salt1 || fs2 != salt2 {
            break;
        }
        pos += frame_size;
        if db_size > 0 {
            last_commit = pos;
        }
    }
    Some(last_commit)
}

impl SqliteWalProbe {
    pub(crate) fn before_read(db_path: &Path) -> Option<Self> {
        if sqlite_sidecar_path(db_path, "-journal").try_exists().ok()? {
            return None;
        }
        let main_stamp = crate::hash::file_stamp(&std::fs::metadata(db_path).ok()?)
            .ok()?
            .1;
        let wal_path = sqlite_sidecar_path(db_path, "-wal");
        match std::fs::metadata(&wal_path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(Self {
                main_stamp,
                wal_stamp: None,
                wal_page_size: None,
                wal: WalCycle::Empty,
            }),
            Ok(meta) if meta.len() == 0 => Some(Self {
                main_stamp,
                wal_stamp: Some(crate::hash::file_stamp(&meta).ok()?.1),
                wal_page_size: None,
                wal: WalCycle::Empty,
            }),
            Ok(meta) if meta.len() >= WAL_HEADER_SIZE => {
                let wal_stamp = crate::hash::file_stamp(&meta).ok()?.1;
                let mut file = std::fs::File::open(&wal_path).ok()?;
                let (page_size, ckpt, salt1, salt2) = read_wal_header(&mut file)?;
                let offset = scan_wal_last_commit(&mut file, meta.len(), page_size, salt1, salt2)?;
                let wal = if offset > WAL_HEADER_SIZE {
                    WalCycle::Active {
                        ckpt,
                        salt1,
                        salt2,
                        offset,
                    }
                } else {
                    WalCycle::Empty
                };
                Some(Self {
                    main_stamp,
                    wal_stamp: Some(wal_stamp),
                    wal_page_size: Some(page_size),
                    wal,
                })
            }
            _ => None,
        }
    }

    pub(crate) fn capture(
        self,
        db: &rusqlite::Connection,
        tables: &[&str],
    ) -> Option<SqliteWalCaptured> {
        let page_size: u32 = db
            .pragma_query_value(None, "page_size", |row| row.get(0))
            .ok()?;
        if self.wal_page_size.is_some_and(|wal_ps| wal_ps != page_size) {
            return None;
        }
        let schema_cookie: u32 = db
            .pragma_query_value(None, "schema_version", |row| row.get(0))
            .ok()?;
        let mut placeholders = Vec::with_capacity(tables.len() + 1);
        placeholders.push("'sqlite_schema'".to_owned());
        for table in tables {
            placeholders.push(format!("'{}'", table.replace('\'', "''")));
        }
        let sql = format!(
            "SELECT DISTINCT pageno FROM dbstat WHERE name IN ({})",
            placeholders.join(",")
        );
        let mut stmt = db.prepare(&sql).ok()?;
        let mut relevant_pages = std::collections::HashSet::new();
        let mut rows = stmt.query([]).ok()?;
        while let Some(row) = rows.next().ok()? {
            let pageno: i64 = row.get(0).ok()?;
            if let Ok(pgno) = u32::try_from(pageno)
                && pgno > 1
            {
                relevant_pages.insert(pgno);
            }
        }
        Some(SqliteWalCaptured {
            probe: self,
            page_size,
            schema_cookie,
            relevant_pages,
        })
    }
}

impl SqliteWalCaptured {
    pub(crate) fn verify_after_commit(self, db_path: &Path) -> Option<SqliteWalTableState> {
        if sqlite_sidecar_path(db_path, "-journal").try_exists().ok()? {
            return None;
        }
        let post_main = crate::hash::file_stamp(&std::fs::metadata(db_path).ok()?)
            .ok()?
            .1;
        if post_main != self.probe.main_stamp {
            return None;
        }
        let wal_path = sqlite_sidecar_path(db_path, "-wal");
        let post_wal = match std::fs::metadata(&wal_path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Ok(meta) => Some(crate::hash::file_stamp(&meta).ok()?.1),
            Err(_) => return None,
        };
        if post_wal != self.probe.wal_stamp {
            return None;
        }
        Some(SqliteWalTableState {
            main_stamp: self.probe.main_stamp,
            page_size: self.page_size,
            schema_cookie: self.schema_cookie,
            relevant_pages: self.relevant_pages,
            wal: self.probe.wal,
        })
    }
}

impl SqliteWalTableState {
    pub(crate) fn check_unchanged(&self, db_path: &Path) -> Option<Self> {
        use std::io::{Read, Seek, SeekFrom};
        if sqlite_sidecar_path(db_path, "-journal").try_exists().ok()? {
            return None;
        }
        let main_stamp = crate::hash::file_stamp(&std::fs::metadata(db_path).ok()?)
            .ok()?
            .1;
        if main_stamp != self.main_stamp {
            return None;
        }
        let wal_path = sqlite_sidecar_path(db_path, "-wal");
        let wal_meta = match std::fs::metadata(&wal_path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return matches!(self.wal, WalCycle::Empty).then(|| self.clone());
            }
            Ok(meta) if meta.len() == 0 => {
                return matches!(self.wal, WalCycle::Empty).then(|| self.clone());
            }
            Ok(meta) if meta.len() >= WAL_HEADER_SIZE => meta,
            _ => return None,
        };
        let mut file = std::fs::File::open(&wal_path).ok()?;
        let (page_size, ckpt, salt1, salt2) = read_wal_header(&mut file)?;
        if page_size != self.page_size {
            return None;
        }
        let start_offset = match self.wal {
            WalCycle::Empty => WAL_HEADER_SIZE,
            WalCycle::Active {
                ckpt: prev_ckpt,
                salt1: prev_s1,
                salt2: prev_s2,
                offset,
            } => {
                if ckpt != prev_ckpt
                    || salt1 != prev_s1
                    || salt2 != prev_s2
                    || wal_meta.len() < offset
                {
                    return None;
                }
                offset
            }
        };
        let frame_size = WAL_FRAME_HEADER_SIZE + u64::from(self.page_size);
        let mut pos = start_offset;
        let mut last_commit = start_offset;
        let mut fh = [0u8; 24];
        while pos.saturating_add(frame_size) <= wal_meta.len() {
            file.seek(SeekFrom::Start(pos)).ok()?;
            file.read_exact(&mut fh).ok()?;
            let pgno = u32::from_be_bytes(fh[0..4].try_into().ok()?);
            let db_size = u32::from_be_bytes(fh[4..8].try_into().ok()?);
            let fs1 = u32::from_be_bytes(fh[8..12].try_into().ok()?);
            let fs2 = u32::from_be_bytes(fh[12..16].try_into().ok()?);
            if fs1 != salt1 || fs2 != salt2 {
                break;
            }
            if pgno == 1 {
                // Page 1 is written on every commit for file_change_counter; only schema_cookie signals DDL.
                file.seek(SeekFrom::Start(
                    pos + WAL_FRAME_HEADER_SIZE + SQLITE_SCHEMA_COOKIE_OFFSET,
                ))
                .ok()?;
                let mut sc_bytes = [0u8; 4];
                file.read_exact(&mut sc_bytes).ok()?;
                if u32::from_be_bytes(sc_bytes) != self.schema_cookie {
                    return None;
                }
            } else if self.relevant_pages.contains(&pgno) {
                return None;
            }
            pos += frame_size;
            if db_size > 0 {
                last_commit = pos;
            }
        }
        // Re-verify WAL header and main DB stamp after scanning so a concurrent checkpoint/reset cannot slip through.
        let (post_ps, post_ckpt, post_s1, post_s2) = read_wal_header(&mut file)?;
        if (post_ps, post_ckpt, post_s1, post_s2) != (page_size, ckpt, salt1, salt2) {
            return None;
        }
        if sqlite_sidecar_path(db_path, "-journal").try_exists().ok()? {
            return None;
        }
        let post_main = crate::hash::file_stamp(&std::fs::metadata(db_path).ok()?)
            .ok()?
            .1;
        if post_main != self.main_stamp {
            return None;
        }
        let next_wal = if last_commit > WAL_HEADER_SIZE {
            WalCycle::Active {
                ckpt,
                salt1,
                salt2,
                offset: last_commit,
            }
        } else {
            self.wal.clone()
        };
        Some(Self {
            main_stamp: self.main_stamp.clone(),
            page_size: self.page_size,
            schema_cookie: self.schema_cookie,
            relevant_pages: self.relevant_pages.clone(),
            wal: next_wal,
        })
    }
}

/// The SQLite file of a single-database-backed source; `None` for file-backed or multi-database sources.
pub(crate) fn database_path(agent: &str, scan_path: &Path) -> Option<PathBuf> {
    match agent {
        "cursor" => Some(scan_path.join("globalStorage/state.vscdb")),
        "opencode" => Some(scan_path.to_owned()),
        "zcode" => Some(scan_path.join("cli/db/db.sqlite")),
        "deepchat" => Some(scan_path.join("app_db/agent.db")),
        "cherrystudio" => Some(scan_path.join("Data/cherrystudio.sqlite")),
        "minimax-code" => Some(scan_path.join("v2/sqlite/runtime-state.sqlite")),
        _ => None,
    }
}

/// All candidate SQLite database files of a database-backed source; `None` for file-backed sources.
pub(crate) fn database_paths(agent: &str, scan_path: &Path) -> Option<Vec<PathBuf>> {
    if agent == "dim" {
        return Some(dim::database_paths(scan_path));
    }
    database_path(agent, scan_path).map(|path| vec![path])
}

/// The directory a file-backed source walks for session files.
pub(crate) fn session_root(agent: &str, scan_path: &Path) -> PathBuf {
    if agent == "dsh" {
        scan_path.join("sessions")
    } else {
        scan_path.to_owned()
    }
}

/// Whether a file found while walking `root` is a session source the adapter reads.
pub(crate) fn is_session_file(
    agent: &str,
    root: &Path,
    entry: &walkdir::DirEntry,
) -> std::io::Result<bool> {
    let name = entry.file_name().to_string_lossy();
    let path = entry.path();
    Ok(match agent {
        "claudecode" | "qoder" | "qoder-cn" => {
            name.ends_with(".jsonl")
                && name != "journal.jsonl"
                && (entry.depth() == 2 || claudecode::subagents_dir(path).is_some())
        }
        "pi" | "omp" => name.ends_with(".jsonl"),
        "pi-roam" => pi_roam::is_worker_store(root, path),
        "antigravity" | "antigravity-cli" => name.ends_with(".db"),
        "gemini-cli" => gemini_cli::is_source(root, path),
        "grok" => name == "summary.json",
        "droid" => entry.depth() <= 2 && name.ends_with(".jsonl"),
        "dsh" => entry.depth() == 3 && dsh::generation(&name).is_some(),
        "kimi" => {
            let Some(session) = kimi::helpers::session_directory(root, path) else {
                return Ok(false);
            };
            let sources = ["state.json", "metadata.json", "context.jsonl", "wire.jsonl"];
            let Some(index) = sources
                .iter()
                .position(|suffix| session.join(suffix) == path)
            else {
                return Ok(false);
            };
            for preferred in &sources[..index] {
                if session.join(preferred).try_exists()? {
                    return Ok(false);
                }
            }
            true
        }
        "kimi-code" => {
            let Some(session) = kimi::helpers::session_directory(root, path) else {
                return Ok(false);
            };
            let state = session.join("state.json");
            if path == state {
                true
            } else if !kimi_code::is_agent_wire_path(&session, path) || state.try_exists()? {
                false
            } else {
                kimi_code::agent_wires(&session)?
                    .first()
                    .is_some_and(|(_, wire)| wire == path)
            }
        }
        _ => false,
    })
}

// The only place smart tags are derived; parsers leave them empty for this pass to fill.
pub(crate) fn complete_projections(session: &mut ParsedSession) {
    complete_projections_inner(session, None, true);
}

pub(crate) fn complete_projections_with_previous(
    session: &mut ParsedSession,
    previous: Option<(&crate::model::ProjectIdentity, Option<&str>)>,
) {
    complete_projections_inner(session, previous, false);
}

fn complete_projections_inner(
    session: &mut ParsedSession,
    previous: Option<(&crate::model::ProjectIdentity, Option<&str>)>,
    recompute_file_activity: bool,
) {
    let source_updated_at = session.head.time_updated;
    let ignore_automated = matches!(
        session.head.reference.agent_name.as_str(),
        "antigravity" | "antigravity-cli" | "pi-roam"
    );
    tool_calls::settle_interrupted(&mut session.detail.messages, ignore_automated);
    crate::inline_images::strip_from_messages(&mut session.detail.messages);
    let smart_tags = smart_tags::classify(&session.detail.messages);
    let remotes = crate::projects::normalize_git_remotes(&session.head.recorded_git_remotes);
    let projection = crate::projects::compute_identity_projection_with_context(
        &session.head.directory,
        &remotes,
        previous,
    );
    for head in [&mut session.head, &mut session.detail.head] {
        head.recorded_git_remotes = remotes.clone();
        head.project_identity = projection.identity.clone();
        head.project_identity_resolver_revision = Some(projection.resolver_revision.clone());
        head.project_identity_input_signature = Some(projection.input_signature.clone());
        head.smart_tags = smart_tags.clone();
        head.smart_tags_source_updated_at = Some(source_updated_at);
        head.smart_tags_classifier_revision = Some("smart-tags-v1".into());
    }
    if recompute_file_activity {
        session.detail.file_activity =
            file_activity::summarize(&session.detail.head, &session.detail.messages);
    } else {
        for activity in &mut session.detail.file_activity {
            activity.reference = session.detail.head.reference.clone();
            activity.project_identity_key = session.detail.head.project_identity.key.clone();
        }
    }
}

mod smart_tags;

mod file_activity;

#[cfg(test)]
mod tests {
    use super::open_readonly_sqlite;
    use rusqlite::Connection;
    use std::{sync::mpsc, thread, time::Duration};

    #[test]
    fn open_readonly_sqlite_waits_for_concurrent_writer_lock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("external.db");
        let writer = Connection::open(&path).unwrap();
        writer
            .execute_batch(
                "CREATE TABLE items (id INTEGER PRIMARY KEY); INSERT INTO items VALUES (1);",
            )
            .unwrap();

        let (locked_tx, locked_rx) = mpsc::channel();
        let writer_handle = thread::spawn(move || {
            writer.execute_batch("BEGIN EXCLUSIVE").unwrap();
            locked_tx.send(()).unwrap();
            thread::sleep(Duration::from_millis(80));
            writer
                .execute_batch("INSERT INTO items VALUES (2); COMMIT;")
                .unwrap();
        });
        locked_rx.recv().unwrap();

        let reader = open_readonly_sqlite(&path).unwrap();
        let timeout_ms: i64 = reader
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .unwrap();
        assert_eq!(timeout_ms, 5_000);
        let count: i64 = reader
            .query_row("SELECT COUNT(*) FROM items", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 2);
        writer_handle.join().unwrap();
    }

    #[test]
    fn sqlite_wal_table_state_skips_unrelated_writes_and_catches_all_relevant_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wal.db");
        let writer = Connection::open(&path).unwrap();
        writer
            .execute_batch(
                "PRAGMA journal_mode=WAL;
                 CREATE TABLE relevant (id TEXT PRIMARY KEY, data TEXT);
                 CREATE TABLE unrelated (id INTEGER PRIMARY KEY, payload TEXT);
                 INSERT INTO relevant VALUES ('r1', 'aaaa');",
            )
            .unwrap();

        let capture_state = || {
            let probe = super::SqliteWalProbe::before_read(&path).unwrap();
            let reader = open_readonly_sqlite(&path).unwrap();
            reader.execute_batch("BEGIN").unwrap();
            let captured = probe.capture(&reader, &["relevant"]).unwrap();
            reader.execute_batch("COMMIT").unwrap();
            captured.verify_after_commit(&path).unwrap()
        };

        let mut state = capture_state();

        // 1. Unrelated inserts, updates, and deletes fast-skip.
        writer
            .execute_batch(
                "BEGIN;
                 INSERT INTO unrelated VALUES (1, 'noise-1'), (2, 'noise-2');
                 UPDATE unrelated SET payload = 'noise-3' WHERE id = 1;
                 DELETE FROM unrelated WHERE id = 2;
                 COMMIT;",
            )
            .unwrap();
        state = state
            .check_unchanged(&path)
            .expect("unrelated WAL writes must fast-skip");

        // 2. Same-length in-place UPDATE on relevant table invalidates.
        writer
            .execute("UPDATE relevant SET data = 'bbbb' WHERE id = 'r1'", [])
            .unwrap();
        assert!(state.check_unchanged(&path).is_none());

        state = capture_state();

        // 3. DDL (CREATE TABLE) invalidates via page-1 schema_cookie.
        writer
            .execute("CREATE TABLE live_delegations (id TEXT PRIMARY KEY)", [])
            .unwrap();
        assert!(state.check_unchanged(&path).is_none());

        state = capture_state();

        // 4. INSERT with overflow pages on relevant table invalidates.
        let big = "z".repeat(16 * 1024);
        writer
            .execute("INSERT INTO relevant VALUES ('r2', ?1)", [&big])
            .unwrap();
        assert!(state.check_unchanged(&path).is_none());

        state = capture_state();

        // 5. WAL checkpoint/truncate invalidates safely.
        writer
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        assert!(state.check_unchanged(&path).is_none());
    }
}
