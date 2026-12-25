use super::{CACHE_SCHEMA_VERSION, Cache, WAL_JOURNAL_SIZE_LIMIT};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::{cell::Cell, time::Duration};

// Large documents can grow the retained FTS5 token table beyond the page cache.
const LARGE_INDEX_DOCUMENT_BYTES: i64 = 16 * 1024 * 1024;

pub(super) fn note_document_size(bytes: i64, reclaim: &Cell<bool>) {
    if bytes >= LARGE_INDEX_DOCUMENT_BYTES {
        reclaim.set(true);
    }
}

impl Cache {
    pub(crate) fn release_index_memory(&mut self) -> Result<bool> {
        if !self.reclaim_connection.get() || !self.connection.is_autocommit() {
            return Ok(false);
        }
        let Some(path) = self.connection.path().filter(|path| !path.is_empty()) else {
            self.reclaim_connection.set(false);
            return Ok(false);
        };
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        ensure!(
            version == CACHE_SCHEMA_VERSION,
            "Cache schema changed during connection replacement"
        );
        let synchronous = if self.synchronous_normal {
            "NORMAL"
        } else {
            "FULL"
        };
        connection.execute_batch(&format!(
            "PRAGMA foreign_keys=ON; PRAGMA temp_store=FILE; PRAGMA journal_mode=WAL; PRAGMA journal_size_limit={WAL_JOURNAL_SIZE_LIMIT}; PRAGMA synchronous={synchronous}; PRAGMA cache_size=-16384"
        ))?;
        let registry: Option<String> = self
            .connection
            .query_row(
                "SELECT file FROM pragma_database_list WHERE name='hub_control'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(registry) = registry {
            connection.execute("ATTACH DATABASE ? AS hub_control", [registry])?;
            connection.execute_batch("PRAGMA hub_control.synchronous=FULL")?;
        }
        let new_version: i64 =
            connection.pragma_query_value(None, "data_version", |row| row.get(0))?;
        let preserved_version = self.snapshot_data_version.get().and_then(|expected| {
            let current: i64 = self
                .connection
                .pragma_query_value(None, "data_version", |row| row.get(0))
                .ok()?;
            (current == expected).then_some(new_version)
        });
        // FTS5 retains its largest hash table until the owning connection closes.
        self.connection = connection;
        self.snapshot_data_version.set(preserved_version);
        self.reclaim_connection.set(false);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn release_index_memory_preserves_data_version_unless_external_writer_commits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache.db");
        let mut cache = Cache::open(Some(&path)).unwrap();
        let mut first = crate::storage::tests::source(dir.path(), "one");
        cache.publish(std::slice::from_mut(&mut first)).unwrap();
        let previous: Vec<_> = cache
            .snapshot()
            .unwrap()
            .into_iter()
            .map(Arc::new)
            .collect();

        cache.reclaim_connection.set(true);
        assert!(cache.release_index_memory().unwrap());
        assert!(cache.snapshot_data_version.get().is_some());

        let mut second = crate::storage::tests::source(dir.path(), "two");
        cache.publish(std::slice::from_mut(&mut second)).unwrap();
        let refreshed = cache
            .refresh_snapshot_delta(&previous, &[second.head.reference.clone()], &[])
            .unwrap();
        assert_eq!(refreshed.heads.len(), 2);
        assert_eq!(refreshed.changed.len(), 1);
        let unchanged = refreshed
            .heads
            .iter()
            .find(|head| head.reference == first.head.reference)
            .unwrap();
        assert!(Arc::ptr_eq(&previous[0], unchanged));

        // An external commit before release_index_memory must invalidate snapshot_data_version.
        let mut external = Cache::open(Some(&path)).unwrap();
        let mut third = crate::storage::tests::source(dir.path(), "three");
        external.publish(std::slice::from_mut(&mut third)).unwrap();
        drop(external);

        cache.reclaim_connection.set(true);
        assert!(cache.release_index_memory().unwrap());
        assert!(cache.snapshot_data_version.get().is_none());
        let reloaded = cache
            .refresh_snapshot_delta(&refreshed.heads, &[], &[])
            .unwrap();
        assert_eq!(reloaded.heads.len(), 3);
    }
}
