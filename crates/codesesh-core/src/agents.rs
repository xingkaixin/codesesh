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

/// The SQLite file of a database-backed source; `None` for file-backed sources.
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
    complete_projections_with_previous(session, None);
}

pub(crate) fn complete_projections_with_previous(
    session: &mut ParsedSession,
    previous: Option<(&crate::model::ProjectIdentity, Option<&str>)>,
) {
    let source_updated_at = session.head.time_updated;
    let ignore_automated = matches!(
        session.head.reference.agent_name.as_str(),
        "antigravity" | "antigravity-cli" | "pi-roam"
    );
    tool_calls::settle_interrupted(&mut session.detail.messages, ignore_automated);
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
    session.detail.file_activity =
        file_activity::summarize(&session.detail.head, &session.detail.messages);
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
}
