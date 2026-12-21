use super::*;
fn reference(id: &str) -> SessionReference {
    SessionReference {
        source_node_id: crate::model::local_source_node_id(),
        agent_name: " CoDeX ".into(),
        session_id: id.into(),
    }
}

#[test]
fn source_nodes_keep_bookmarks_and_aliases_separate_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let local = reference("same");
    let mut remote = local.clone();
    remote.source_node_id = "worker-a".into();
    let state = StateStore::open(&path).unwrap();
    state.upsert_bookmark(&local).unwrap();
    state.upsert_bookmark(&remote).unwrap();
    state.upsert_alias(&local, "Local").unwrap();
    state.upsert_alias(&remote, "Remote").unwrap();
    drop(state);
    let state = StateStore::open(&path).unwrap();
    assert_eq!(state.list_bookmarks().unwrap().len(), 2);
    assert_eq!(state.list_aliases().unwrap().len(), 2);
    state.delete_bookmark(&remote).unwrap();
    state.delete_alias(&remote).unwrap();
    assert_eq!(
        state.list_bookmarks().unwrap()[0].reference,
        normalize_reference(&local)
    );
    assert_eq!(state.list_aliases().unwrap()[0].alias, "Local");
}

#[test]
fn facts_survive_restart_and_import_is_atomic() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let mut state = StateStore::open(&path).unwrap();
    let original = state.upsert_bookmark(&reference("one")).unwrap();
    assert_eq!(state.upsert_bookmark(&reference("one")).unwrap(), original);
    state
        .import_bookmarks(&[
            BookmarkRecord {
                reference: reference("one"),
                bookmarked_at: 10.0,
            },
            BookmarkRecord {
                reference: reference("two"),
                bookmarked_at: 20.5,
            },
            BookmarkRecord {
                reference: reference("two"),
                bookmarked_at: 30.0,
            },
        ])
        .unwrap();
    state.upsert_alias(&reference("one"), "  会话  ").unwrap();
    drop(state);
    let mut state = StateStore::open(&path).unwrap();
    assert_eq!(state.list_bookmarks().unwrap()[0], original);
    assert_eq!(state.list_bookmarks().unwrap()[1].bookmarked_at, 20.5);
    assert_eq!(state.list_aliases().unwrap()[0].alias, "会话");
    state.db.execute_batch("CREATE TRIGGER reject_bookmark BEFORE INSERT ON bookmarks WHEN NEW.session_id='bad' BEGIN SELECT RAISE(ABORT,'reject'); END;").unwrap();
    assert!(
        state
            .import_bookmarks(&[
                BookmarkRecord {
                    reference: reference("good"),
                    bookmarked_at: 1.0
                },
                BookmarkRecord {
                    reference: reference("bad"),
                    bookmarked_at: 1.0
                }
            ])
            .is_err()
    );
    assert_eq!(state.list_bookmarks().unwrap().len(), 2);
    state.delete_bookmark(&reference("one")).unwrap();
    state.delete_alias(&reference("one")).unwrap();
    assert_eq!(state.list_bookmarks().unwrap().len(), 1);
    assert!(state.list_aliases().unwrap().is_empty());
}

#[test]
fn legacy_snapshot_migration_backs_up_and_newer_schema_is_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE state_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL); INSERT INTO state_meta VALUES('version','1'); CREATE TABLE bookmarks(agent_name TEXT,session_id TEXT,bookmarked_at INTEGER,snapshot TEXT,PRIMARY KEY(agent_name,session_id)); INSERT INTO bookmarks VALUES('codex','old',12,'snapshot');").unwrap();
    drop(db);
    let state = StateStore::open(&path).unwrap();
    assert_eq!(state.list_bookmarks().unwrap()[0].bookmarked_at, 12.0);
    let backups: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|v| v == "bak"))
        .collect();
    assert_eq!(backups.len(), 1);
    let backup = Connection::open(backups[0].path()).unwrap();
    assert_eq!(
        backup
            .query_row("SELECT snapshot FROM bookmarks", [], |r| r
                .get::<_, String>(0))
            .unwrap(),
        "snapshot"
    );
    state.db.pragma_update(None, "user_version", 6).unwrap();
    drop(state);
    let state = StateStore::open(&path).unwrap();
    assert_eq!(
        state
            .db
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        6
    );
}

#[test]
fn invalid_state_is_not_silently_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    std::fs::write(&path, b"corrupt database").unwrap();
    assert!(StateStore::open(&path).is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"corrupt database");
}

#[test]
fn v4_migrates_to_v5_and_manages_model_price_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE TABLE state_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);
         INSERT INTO state_meta VALUES('version','4');
         CREATE TABLE bookmarks(source_node_id TEXT NOT NULL DEFAULT 'local',agent_name TEXT NOT NULL,session_id TEXT NOT NULL,bookmarked_at INTEGER NOT NULL,PRIMARY KEY(source_node_id,agent_name,session_id));
         CREATE TABLE session_aliases(source_node_id TEXT NOT NULL DEFAULT 'local',agent_name TEXT NOT NULL,session_id TEXT NOT NULL,alias TEXT NOT NULL,updated_at INTEGER NOT NULL,PRIMARY KEY(source_node_id,agent_name,session_id));
         INSERT INTO bookmarks VALUES('local','codex','s1',42);
         PRAGMA user_version=4;",
    )
    .unwrap();
    drop(db);

    let state = StateStore::open(&path).unwrap();
    assert_eq!(
        state
            .db
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        6
    );
    assert_eq!(state.list_bookmarks().unwrap().len(), 1);
    let backups: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|v| v == "bak"))
        .collect();
    assert_eq!(backups.len(), 1);

    assert!(
        state
            .upsert_model_price_override(UpsertModelPriceOverride {
                model_key: "bad-remap".into(),
                display_model: "bad-remap".into(),
                kind: PricingOverrideKind::Remap,
                target_model: Some("   ".into()),
                rates: None,
            })
            .is_err()
    );
    assert!(
        state
            .upsert_model_price_override(UpsertModelPriceOverride {
                model_key: "bad-rate".into(),
                display_model: "bad-rate".into(),
                kind: PricingOverrideKind::Manual,
                target_model: None,
                rates: Some(PricingRatePerMillion {
                    input: 1_000_000.1,
                    output: 0.0,
                    cache_read: 0.0,
                    cache_write: 0.0,
                }),
            })
            .is_err()
    );

    let created = state
        .upsert_model_price_override(UpsertModelPriceOverride {
            model_key: "  Custom_Model@fast ".into(),
            display_model: "Custom_Model".into(),
            kind: PricingOverrideKind::Manual,
            target_model: None,
            rates: Some(PricingRatePerMillion {
                input: 0.0,
                output: 0.0,
                cache_read: 0.0,
                cache_write: 0.0,
            }),
        })
        .unwrap();
    assert_eq!(created.model_key, "custom-model");
    state
        .db
        .execute(
            "UPDATE model_price_overrides SET created_at=100, updated_at=100 WHERE model_key=?",
            params![created.model_key],
        )
        .unwrap();
    assert!(
        state
            .acknowledge_official_price("custom-model", "hash-v1", "{\"input\":1}", 200)
            .unwrap()
    );

    let updated = state
        .upsert_model_price_override(UpsertModelPriceOverride {
            model_key: "custom_model".into(),
            display_model: "Custom Model".into(),
            kind: PricingOverrideKind::Remap,
            target_model: Some("Claude_Sonnet_4_5".into()),
            rates: None,
        })
        .unwrap();
    assert_eq!(updated.created_at, 100);
    assert!(updated.updated_at >= 200);
    assert_eq!(updated.target_model.as_deref(), Some("claude-sonnet-4-5"));
    assert_eq!(updated.rates, None);
    assert_eq!(
        updated.acknowledged_official_hash.as_deref(),
        Some("hash-v1")
    );

    let list = state.list_model_price_overrides().unwrap();
    assert_eq!(list.len(), 1);
    assert!(state.delete_model_price_override("custom-model").unwrap());
    assert!(!state.delete_model_price_override("custom-model").unwrap());
    assert!(state.list_model_price_overrides().unwrap().is_empty());
}

#[test]
fn v5_migrates_to_v6_with_backup_and_session_tags_index() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE TABLE state_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);
         INSERT INTO state_meta VALUES('version','5');
         CREATE TABLE bookmarks(source_node_id TEXT NOT NULL DEFAULT 'local',agent_name TEXT NOT NULL,session_id TEXT NOT NULL,bookmarked_at INTEGER NOT NULL,PRIMARY KEY(source_node_id,agent_name,session_id));
         CREATE TABLE session_aliases(source_node_id TEXT NOT NULL DEFAULT 'local',agent_name TEXT NOT NULL,session_id TEXT NOT NULL,alias TEXT NOT NULL,updated_at INTEGER NOT NULL,PRIMARY KEY(source_node_id,agent_name,session_id));
         CREATE TABLE model_price_overrides(model_key TEXT PRIMARY KEY, display_model TEXT NOT NULL, rule_kind TEXT NOT NULL CHECK(rule_kind IN ('remap','manual')), target_model TEXT, input_per_1m REAL, output_per_1m REAL, cache_read_per_1m REAL, cache_write_per_1m REAL, acknowledged_official_hash TEXT, acknowledged_official_json TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
         INSERT INTO bookmarks VALUES('local','codex','s1',42);
         PRAGMA user_version=5;",
    )
    .unwrap();
    drop(db);

    let mut state = StateStore::open(&path).unwrap();
    assert_eq!(
        state
            .db
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        6
    );
    assert_eq!(
        state
            .db
            .query_row(
                "SELECT value FROM state_meta WHERE key='version'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
        "6"
    );
    assert!(
        state
            .db
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type='index' AND name='idx_session_tags_tag'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .is_ok()
    );
    let backups: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|v| v == "bak"))
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(state.list_bookmarks().unwrap().len(), 1);

    let saved = state
        .set_session_tags(&reference("s1"), &["Jira-482", "acme"])
        .unwrap();
    assert_eq!(saved, vec!["jira-482", "acme"]);
}

#[test]
fn custom_tags_normalize_deduplicate_isolate_nodes_and_count() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let mut state = StateStore::open(&path).unwrap();

    assert_eq!(
        normalize_session_tag("  Jira-482  ").as_deref(),
        Some("jira-482")
    );
    assert_eq!(normalize_session_tag("   "), None);
    assert_eq!(
        normalize_session_tag(&"a".repeat(200)).map(|v| v.len()),
        Some(200)
    );
    assert_eq!(normalize_session_tag(&"a".repeat(201)), None);
    assert_eq!(normalize_session_tag("foo,bar"), None);
    assert_eq!(normalize_session_tag("bugfix"), None);
    assert_eq!(normalize_session_tag("Testing"), None);

    let local = reference("s1");
    let mut remote = local.clone();
    remote.source_node_id = "worker-a".into();

    assert!(state.set_session_tags(&local, &["   "]).is_err());
    assert!(state.set_session_tags(&local, &[&"x".repeat(201)]).is_err());
    assert!(state.set_session_tags(&local, &["foo,bar"]).is_err());
    assert!(state.set_session_tags(&local, &["bugfix"]).is_err());

    let local_tags = state
        .set_session_tags(&local, &[" Jira-482 ", "ACME", "jira-482"])
        .unwrap();
    assert_eq!(local_tags, vec!["jira-482", "acme"]);

    let remote_tags = state.set_session_tags(&remote, &["jira-482"]).unwrap();
    assert_eq!(remote_tags, vec!["jira-482"]);

    drop(state);
    let mut state = StateStore::open(&path).unwrap();
    assert_eq!(
        state.list_session_tags(&local).unwrap(),
        vec!["jira-482", "acme"]
    );
    assert_eq!(state.list_session_tags(&remote).unwrap(), vec!["jira-482"]);
    assert_eq!(
        state.list_tag_counts().unwrap(),
        vec![
            CustomTagSummary {
                tag: "jira-482".into(),
                count: 2,
            },
            CustomTagSummary {
                tag: "acme".into(),
                count: 1,
            },
        ]
    );

    assert!(state.delete_session_tag(&local, " ACME ").unwrap());
    assert!(!state.delete_session_tag(&local, "acme").unwrap());
    assert_eq!(state.list_session_tags(&local).unwrap(), vec!["jira-482"]);
    assert_eq!(state.list_session_tags(&remote).unwrap(), vec!["jira-482"]);

    assert!(
        state
            .set_session_tags(&local, &[] as &[&str])
            .unwrap()
            .is_empty()
    );
    assert!(state.list_session_tags(&local).unwrap().is_empty());
    assert_eq!(state.list_session_tags(&remote).unwrap(), vec!["jira-482"]);
}
