use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

const BOOKMARKS: &str = "CREATE TABLE IF NOT EXISTS bookmarks(agent_name TEXT NOT NULL, session_id TEXT NOT NULL, bookmarked_at INTEGER NOT NULL, PRIMARY KEY(agent_name, session_id));";
const ALIASES: &str = "CREATE TABLE IF NOT EXISTS session_aliases(agent_name TEXT NOT NULL, session_id TEXT NOT NULL, alias TEXT NOT NULL, updated_at INTEGER NOT NULL, PRIMARY KEY(agent_name, session_id));";
const MODEL_PRICE_OVERRIDES: &str = "CREATE TABLE IF NOT EXISTS model_price_overrides(model_key TEXT PRIMARY KEY, display_model TEXT NOT NULL, rule_kind TEXT NOT NULL CHECK(rule_kind IN ('remap','manual')), target_model TEXT, input_per_1m REAL, output_per_1m REAL, cache_read_per_1m REAL, cache_write_per_1m REAL, acknowledged_official_hash TEXT, acknowledged_official_json TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);";
const SESSION_TAGS: &str = "CREATE TABLE IF NOT EXISTS session_tags(source_node_id TEXT NOT NULL DEFAULT 'local', agent_name TEXT NOT NULL, session_id TEXT NOT NULL, tag TEXT NOT NULL, created_at INTEGER NOT NULL, PRIMARY KEY(source_node_id, agent_name, session_id, tag)); CREATE INDEX IF NOT EXISTS idx_session_tags_tag ON session_tags(tag);";

pub fn state_directory(
    home: &Path,
    platform: &str,
    env: impl Fn(&str) -> Option<String>,
) -> PathBuf {
    if let Some(value) = env("CODESESH_STATE_DIR").filter(|v| !v.is_empty()) {
        return value.into();
    }
    let _ = platform;
    crate::app_paths::root(home)
}

pub(super) fn open(path: Option<&Path>) -> Result<Connection> {
    if let Some(parent) = path.and_then(Path::parent) {
        std::fs::create_dir_all(parent)?;
        private(parent, 0o700);
    }
    let mut db = match path {
        Some(path) => Connection::open(path),
        None => Connection::open_in_memory(),
    }
    .context("SQLite state database is unavailable")?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch(&format!(
        "PRAGMA journal_mode=WAL; PRAGMA journal_size_limit={}; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA temp_store=FILE;",
        crate::storage::WAL_JOURNAL_SIZE_LIMIT,
    ))?;
    if let Some(path) = path {
        private(path, 0o600);
        for suffix in ["-wal", "-shm", "-journal"] {
            private(Path::new(&format!("{}{suffix}", path.display())), 0o600);
        }
        if let Some(parent) = path.parent() {
            let prefix = format!(
                "{}.",
                path.file_name().unwrap_or_default().to_string_lossy()
            );
            for entry in std::fs::read_dir(parent)?.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with(&prefix) && name.ends_with(".bak") {
                    private(&entry.path(), 0o600);
                }
            }
        }
    }
    ensure_schema(&mut db, path)?;
    Ok(db)
}

pub(super) fn open_read_only(path: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .context("SQLite state database is unavailable")?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch("PRAGMA query_only=ON; PRAGMA temp_store=FILE;")?;
    Ok(db)
}

pub(super) fn exists(db: &Connection, name: &str) -> Result<bool> {
    Ok(db
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE name=? AND type IN ('table','view')",
            [name],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

fn ensure_schema(db: &mut Connection, path: Option<&Path>) -> Result<()> {
    let mut version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let meta = exists(db, "state_meta")?;
    let bookmarks = exists(db, "bookmarks")?;
    if version == 0 && meta {
        let columns = db
            .prepare("PRAGMA table_info(state_meta)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if columns.iter().any(|v| v == "key") && columns.iter().any(|v| v == "value") {
            version = db
                .query_row(
                    "SELECT value FROM state_meta WHERE key='version'",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
        }
    }
    if version == 0 && bookmarks {
        version = 1;
    }
    if version > 6 {
        bail!("Unsupported future state schema {version}");
    }
    if version == 6 {
        return Ok(());
    }
    if version < 0 {
        bail!("state-migration current version must be a non-negative safe integer");
    }
    if version == 4 {
        backup_populated(db, path)?;
        migrate_v4_to_v5(db)?;
        return migrate_v5_to_v6(db);
    }
    if version == 5 {
        backup_populated(db, path)?;
        return migrate_v5_to_v6(db);
    }
    if version == 0 && !meta && !bookmarks {
        return set_schema(db);
    }
    for next in version + 1..=3 {
        if next == 3 {
            backup_populated(db, path)?;
        }
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        match next {
            1 => tx.execute_batch(BOOKMARKS)?,
            2 => tx.execute_batch(ALIASES)?,
            3 => {
                tx.execute_batch("ALTER TABLE bookmarks RENAME TO bookmarks_with_snapshots;")?;
                tx.execute_batch(BOOKMARKS)?;
                tx.execute_batch("INSERT INTO bookmarks(agent_name,session_id,bookmarked_at) SELECT agent_name,session_id,bookmarked_at FROM bookmarks_with_snapshots; DROP TABLE bookmarks_with_snapshots;")?;
            }
            _ => unreachable!(),
        }
        tx.pragma_update(None, "user_version", next)?;
        tx.commit()?;
    }
    if version == 3 {
        backup_populated(db, path)?;
    }
    set_schema(db)
}

fn migrate_v4_to_v5(db: &mut Connection) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(MODEL_PRICE_OVERRIDES)?;
    tx.execute(
        "INSERT INTO state_meta(key,value) VALUES ('version','5') ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [],
    )?;
    tx.pragma_update(None, "user_version", 5)?;
    tx.commit()?;
    Ok(())
}

fn migrate_v5_to_v6(db: &mut Connection) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(SESSION_TAGS)?;
    tx.execute(
        "INSERT INTO state_meta(key,value) VALUES ('version','6') ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [],
    )?;
    tx.pragma_update(None, "user_version", 6)?;
    tx.commit()?;
    Ok(())
}

fn set_schema(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS state_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);",
    )?;
    db.execute_batch(BOOKMARKS)?;
    db.execute_batch(ALIASES)?;
    let tx = db.unchecked_transaction()?;
    for (table, fields) in [
        ("bookmarks", "bookmarked_at INTEGER NOT NULL"),
        (
            "session_aliases",
            "alias TEXT NOT NULL, updated_at INTEGER NOT NULL",
        ),
    ] {
        let values = if table == "bookmarks" {
            "bookmarked_at"
        } else {
            "alias,updated_at"
        };
        tx.execute_batch(&format!(
            "ALTER TABLE {table} RENAME TO local_{table};
             CREATE TABLE {table}(source_node_id TEXT NOT NULL DEFAULT 'local',agent_name TEXT NOT NULL,session_id TEXT NOT NULL,{fields},PRIMARY KEY(source_node_id,agent_name,session_id));
             INSERT INTO {table}(agent_name,session_id,{values}) SELECT agent_name,session_id,{values} FROM local_{table};
             DROP TABLE local_{table};"
        ))?;
    }
    tx.execute_batch(MODEL_PRICE_OVERRIDES)?;
    tx.execute_batch(SESSION_TAGS)?;
    tx.execute("INSERT INTO state_meta(key,value) VALUES ('version','6') ON CONFLICT(key) DO UPDATE SET value=excluded.value", [])?;
    tx.pragma_update(None, "user_version", 6)?;
    tx.commit()?;
    Ok(())
}

fn backup_populated(db: &Connection, path: Option<&Path>) -> Result<()> {
    let Some(path) = path else {
        return Ok(());
    };
    let mut populated = false;
    for table in [
        "bookmarks",
        "session_aliases",
        "model_price_overrides",
        "session_tags",
    ] {
        if exists(db, table)?
            && db
                .query_row(&format!("SELECT 1 FROM {table} LIMIT 1"), [], |_| Ok(()))
                .optional()?
                .is_some()
        {
            populated = true;
        }
    }
    if !populated {
        return Ok(());
    }
    let stamp = chrono::Utc::now()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        .replace(':', "")
        .replace('.', "-");
    let base = format!("{}.{stamp}.state-migration", path.display());
    let mut backup = PathBuf::from(format!("{base}.bak"));
    let mut counter = 1;
    while backup.exists() {
        backup = PathBuf::from(format!("{base}.{counter}.bak"));
        counter += 1;
    }
    db.execute("VACUUM INTO ?", [backup.to_string_lossy().as_ref()])?;
    private(&backup, 0o600);
    Ok(())
}

fn private(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if path.exists() {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
        }
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
}
