use super::*;
use crate::{agents::codex, pricing::Pricing};
use std::{collections::HashMap, fs, path::Path};

fn write_source(path: &Path, text: &str) {
    fs::write(path, format!("{{\"timestamp\":\"2026-09-01T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"/fixture\"}}}}\n{{\"timestamp\":\"2026-09-01T10:00:01Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"text\":{}}}]}}}}\n", serde_json::to_string(text).unwrap())).unwrap();
}

fn batch(path: &Path) -> Result<ScanBatch> {
    let parsed = codex::parse(path, &HashMap::new(), &Pricing::bundled())?.unwrap();
    Ok(ScanBatch {
        source_presence: None,
        sessions: vec![ParsedSession {
            source: path.to_owned(),
            head: parsed.head.clone(),
            detail: parsed,
        }],
        removed: vec![],
        checkpoint: None,
        complete: true,
        completion: None,
        on_reject: None,
        pricing: None,
    })
}

async fn until(mut predicate: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !predicate() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn notify_rewrite_failure_delete_and_restore_publish_durable_snapshots() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("source");
    fs::create_dir(&root).unwrap();
    let path = root.join("rollout-fixture.jsonl");
    write_source(&path, "before");
    let fail = Arc::new(AtomicBool::new(false));
    let saw_incremental = Arc::new(AtomicBool::new(false));
    let scan_path = path.clone();
    let scan_fail = fail.clone();
    let incremental = saw_incremental.clone();
    let source = AgentSource {
        name: "codex".into(),
        roots: vec![root].into(),
        scan: Arc::new(move |request| {
            if request.changed_paths.is_some() {
                incremental.store(true, Ordering::Release);
            }
            if scan_fail.load(Ordering::Acquire) {
                bail!("injected source failure");
            }
            if scan_path.exists() {
                batch(&scan_path)
            } else {
                Ok(ScanBatch {
                    source_presence: None,
                    sessions: vec![],
                    removed: vec![SessionReference {
                        source_node_id: crate::model::local_source_node_id(),
                        agent_name: "codex".into(),
                        session_id: "rollout-fixture".into(),
                    }],
                    checkpoint: None,
                    complete: true,
                    completion: None,
                    on_reject: None,
                    pricing: None,
                })
            }
        }),
        release_idle: None,
    };
    let database = temporary.path().join("cache.db");
    let runtime = Runtime::start(database.clone(), vec![source], 2)
        .await
        .unwrap();
    until(|| runtime.status().completed_agents.len() == 1).await;
    assert_eq!(runtime.snapshot()[0].title, "before");
    let mut events = runtime.subscribe();
    write_source(&path, "after rewrite");
    until(|| {
        runtime
            .snapshot()
            .first()
            .is_some_and(|head| head.title == "after rewrite")
    })
    .await;
    assert!(saw_incremental.load(Ordering::Acquire));
    while let Ok(event) = events.try_recv() {
        if let Event::Sessions { changed, .. } = event {
            let expected = changed[0].title.clone();
            let actual: String = runtime
                .read(|connection| {
                    Ok(connection.query_row("SELECT title FROM sessions", [], |row| row.get(0))?)
                })
                .await
                .unwrap();
            assert_eq!(actual, expected);
        }
    }
    {
        use std::io::Write;
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(file, "{{\"timestamp\":\"2026-09-01T10:00:02Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"assistant\",\"content\":[{{\"text\":\"appended response\"}}]}}}}").unwrap();
    }
    until(|| runtime.snapshot()[0].stats.message_count == 2).await;
    fail.store(true, Ordering::Release);
    runtime.refresh("codex").unwrap();
    until(|| {
        runtime.status().agent_statuses["codex"].status == crate::wire::AgentScanPhase::Failed
    })
    .await;
    assert_eq!(runtime.snapshot()[0].title, "after rewrite");
    runtime.shutdown().await.unwrap();
    let restored = Runtime::start(database.clone(), vec![], 1).await.unwrap();
    assert_eq!(restored.snapshot()[0].title, "after rewrite");
    restored.shutdown().await.unwrap();
    fail.store(false, Ordering::Release);
    let scan_path = path.clone();
    let source = AgentSource {
        name: "codex".into(),
        roots: vec![path.parent().unwrap().to_owned()].into(),
        scan: Arc::new(move |_| {
            if scan_path.exists() {
                batch(&scan_path)
            } else {
                Ok(ScanBatch {
                    source_presence: None,
                    sessions: vec![],
                    removed: vec![SessionReference {
                        source_node_id: crate::model::local_source_node_id(),
                        agent_name: "codex".into(),
                        session_id: "rollout-fixture".into(),
                    }],
                    checkpoint: None,
                    complete: true,
                    completion: None,
                    on_reject: None,
                    pricing: None,
                })
            }
        }),
        release_idle: None,
    };
    let runtime = Runtime::start(database, vec![source], 1).await.unwrap();
    until(|| runtime.status().completed_agents.len() == 1).await;
    fs::remove_file(path).unwrap();
    until(|| runtime.snapshot().is_empty()).await;
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn writer_reprices_old_scan_inputs_before_committing_and_publishing() {
    use crate::{
        pricing::PricingController, state::ModelPriceOverrideRecord, wire::PricingOverrideKind,
    };
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("session.jsonl");
    let records = [
        serde_json::json!({"type":"session","id":"old-pricing","cwd":"/tmp/project","timestamp":1000}),
        serde_json::json!({"type":"message","id":"m","parentId":null,"timestamp":1001,"message":{"role":"assistant","model":"acme/alias@fast","content":[{"type":"text","text":"Answer"}],"usage":{"input":1000000,"output":0}}}),
    ];
    fs::write(
        &path,
        records
            .iter()
            .map(serde_json::Value::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let controller = PricingController::load(root.path());
    let old = controller.snapshot().unwrap();
    let source_path = root.path().to_owned();
    let source = AgentSource {
        name: "pi".into(),
        roots: vec![].into(),
        release_idle: None,
        scan: Arc::new(move |_| {
            let sessions = crate::agents::pi::scan(&source_path, &old.pricing)?;
            assert_eq!(sessions[0].detail.messages[0].cost, None);
            controller.replace_overrides(vec![ModelPriceOverrideRecord {
                model_key: "acme/alias".into(),
                display_model: "acme/alias".into(),
                kind: PricingOverrideKind::Remap,
                target_model: Some("gpt-5.4".into()),
                rates: None,
                acknowledged_official_hash: None,
                acknowledged_official_json: None,
                created_at: 1,
                updated_at: 1,
            }])?;
            Ok(ScanBatch {
                source_presence: None,
                sessions,
                removed: vec![],
                checkpoint: None,
                complete: true,
                completion: None,
                on_reject: None,
                pricing: Some(old.clone()),
            })
        }),
    };
    let database = root.path().join("cache.db");
    let runtime = Runtime::start(database.clone(), vec![source], 1)
        .await
        .unwrap();
    until(|| runtime.status().completed_agents.len() == 1).await;
    let head = runtime.snapshot()[0].clone();
    assert_eq!(head.stats.total_cost, 5.0);
    assert_eq!(
        head.stats.cost_source,
        Some(crate::model::CostSource::Estimated)
    );
    runtime.shutdown().await.unwrap();
    let cache = crate::storage::Cache::open_read_only(&database).unwrap();
    let stored = cache.head(&head.reference).unwrap().unwrap();
    assert_eq!(stored.stats.total_cost, 5.0);
    let detail = cache.detail(stored).unwrap().unwrap();
    assert_eq!(detail.messages[0].cost, Some(5.0));
    assert_eq!(
        detail.messages[0].cost_source,
        Some(crate::model::CostSource::Estimated)
    );
}

#[tokio::test]
async fn history_repricing_yields_to_hub_writes_and_recovers_from_a_partial_pass() {
    use crate::{model::MessageTokens, pricing::PricingController, storage::Cache};
    let root = tempfile::tempdir().unwrap();
    let database = root.path().join("cache.db");
    let controller = PricingController::load(root.path());
    let initial = controller.snapshot().unwrap();
    let path = root.path().join("rollout-price.jsonl");
    write_source(&path, "priced history");
    let mut session = batch(&path).unwrap().sessions.pop().unwrap();
    let stats = &mut session.head.stats;
    let tokens: MessageTokens =
        serde_json::from_value(serde_json::json!({"input":1000000})).unwrap();
    initial
        .pricing
        .estimate_tracked(Some("new-model"), &tokens, 0.0, &mut stats.cost_inputs);
    let mut sessions: Vec<_> = (0..70)
        .map(|i| {
            let mut row = session.clone();
            row.head.reference.session_id = format!("history-{i:02}");
            row.detail.head = row.head.clone();
            row
        })
        .collect();
    {
        let mut cache = Cache::open(Some(&database)).unwrap();
        cache.publish(&mut sessions).unwrap();
        cache.connection().execute_batch("CREATE TRIGGER reject_final_price BEFORE UPDATE OF total_cost ON sessions WHEN NEW.session_id='history-69' BEGIN SELECT RAISE(ABORT,'cost failure'); END").unwrap();
    }
    let runtime = Runtime::start_hub(database, vec![], 1).await.unwrap();
    runtime.reprice_all(initial.clone()).await.unwrap();
    let publish_rate = |input: u32| {
        controller.stage_remote(
            &serde_json::json!({"openai":{"models":{"new-model":{"cost":{"input":input,"output":4}}}}}),
        ).unwrap();
        controller.publish_pending().unwrap();
    };
    publish_rate(3);
    let (release, hold) = std::sync::mpsc::channel();
    let observer = runtime.clone();
    // Hold the writer until its queue contains the first price batch followed by the control request.
    let (held, pass, during, ()) = tokio::join!(biased;
        runtime.hub_control(move |_| Ok(hold.recv()?)),
        runtime.reprice_all(initial.clone()),
        runtime.hub_control(move |cache| {
            let committed = cache.connection().query_row(
                "SELECT count(*) FROM sessions WHERE total_cost=3", [], |row| row.get::<_, i64>(0)
            )?;
            let published = observer.snapshot().iter().filter(|head| head.stats.total_cost == 3.0).count();
            Ok((committed, published))
        }),
        async { release.send(()).unwrap() }
    );
    held.unwrap();
    assert_eq!(during.unwrap(), (32, 0));
    assert!(pass.is_err());
    let partial = runtime.snapshot();
    assert_eq!(partial[0].stats.total_cost, 3.0);
    assert_eq!(partial.last().unwrap().stats.total_cost, 0.0);
    runtime
        .hub_control(|cache| {
            Ok(cache
                .connection()
                .execute_batch("DROP TRIGGER reject_final_price")?)
        })
        .await
        .unwrap();
    publish_rate(7);
    runtime.reprice_all(initial).await.unwrap();
    assert!(
        runtime
            .snapshot()
            .iter()
            .all(|head| head.stats.total_cost == 7.0)
    );
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn failed_transaction_never_publishes_and_retries_from_last_good_state() {
    let temporary = tempfile::tempdir().unwrap();
    let path = temporary.path().join("rollout-fixture.jsonl");
    write_source(&path, "fixture");
    let database = temporary.path().join("cache.db");
    let cache = crate::storage::Cache::open(Some(&database)).unwrap();
    cache.connection().execute_batch("CREATE TRIGGER reject_write BEFORE INSERT ON messages BEGIN SELECT RAISE(ABORT, 'injected disk failure'); END").unwrap();
    drop(cache);
    let rejected = Arc::new(AtomicBool::new(false));
    let scan_rejected = rejected.clone();
    let source = AgentSource {
        name: "codex".into(),
        roots: vec![].into(),
        scan: Arc::new(move |_| {
            let mut value = batch(&path)?;
            let rejected = scan_rejected.clone();
            value.on_reject = Some(Box::new(move || {
                rejected.store(true, Ordering::Release);
            }));
            Ok(value)
        }),
        release_idle: None,
    };
    let runtime = Runtime::start(database.clone(), vec![source], 1)
        .await
        .unwrap();
    let mut events = runtime.subscribe();
    until(|| {
        runtime.status().agent_statuses["codex"].status == crate::wire::AgentScanPhase::Failed
    })
    .await;
    assert!(runtime.snapshot().is_empty());
    assert!(rejected.load(Ordering::Acquire));
    while let Ok(event) = events.try_recv() {
        assert!(!matches!(event, Event::Sessions { .. }));
    }
    let count: i64 = runtime
        .read(|connection| {
            Ok(connection.query_row("SELECT count(*) FROM sessions", [], |row| row.get(0))?)
        })
        .await
        .unwrap();
    assert_eq!(count, 0);
    Connection::open(database)
        .unwrap()
        .execute_batch("DROP TRIGGER reject_write")
        .unwrap();
    runtime.refresh("codex").unwrap();
    until(|| runtime.status().completed_agents.len() == 1).await;
    assert_eq!(runtime.snapshot().len(), 1);
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn backfill_resumes_a_durable_checkpoint_after_restart() {
    let temporary = tempfile::tempdir().unwrap();
    let first = temporary.path().join("rollout-first.jsonl");
    let second = temporary.path().join("rollout-second.jsonl");
    write_source(&first, "first");
    write_source(&second, "second");
    let database = temporary.path().join("cache.db");
    let source = AgentSource {
        name: "codex".into(),
        roots: vec![].into(),
        scan: Arc::new(move |request| {
            if request.checkpoint.is_some() {
                bail!("interrupted historical source");
            }
            let mut value = batch(&first)?;
            value.checkpoint = Some(serde_json::json!({"next":1}));
            value.complete = false;
            Ok(value)
        }),
        release_idle: None,
    };
    let runtime = Runtime::start(database.clone(), vec![source], 1)
        .await
        .unwrap();
    until(|| {
        runtime.status().agent_statuses["codex"].status == crate::wire::AgentScanPhase::Failed
    })
    .await;
    assert_eq!(runtime.snapshot().len(), 1);
    runtime.shutdown().await.unwrap();
    let source = AgentSource {
        name: "codex".into(),
        roots: vec![].into(),
        scan: Arc::new(move |request| {
            assert_eq!(request.checkpoint, Some(serde_json::json!({"next":1})));
            batch(&second)
        }),
        release_idle: None,
    };
    let runtime = Runtime::start(database, vec![source], 1).await.unwrap();
    until(|| runtime.status().completed_agents.len() == 1).await;
    assert_eq!(runtime.snapshot().len(), 2);
    let count: i64 = runtime
        .read(|connection| {
            Ok(connection.query_row(
                "SELECT count(*) FROM cache_meta WHERE key='rust_sync_checkpoint:codex'",
                [],
                |row| row.get(0),
            )?)
        })
        .await
        .unwrap();
    assert_eq!(count, 0);
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn removed_root_keeps_last_good_data_and_is_watched_after_recreation() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("source");
    fs::create_dir(&root).unwrap();
    let path = root.join("rollout-fixture.jsonl");
    write_source(&path, "before");
    let source_path = path.clone();
    let source = AgentSource {
        name: "codex".into(),
        roots: vec![root.clone()].into(),
        scan: Arc::new(move |_| batch(&source_path)),
        release_idle: None,
    };
    let runtime = Runtime::start(temporary.path().join("cache.db"), vec![source], 1)
        .await
        .unwrap();
    until(|| runtime.status().completed_agents.len() == 1).await;
    fs::remove_dir_all(&root).unwrap();
    until(|| {
        runtime.status().agent_statuses["codex"].status == crate::wire::AgentScanPhase::Failed
    })
    .await;
    assert_eq!(runtime.snapshot()[0].title, "before");
    fs::create_dir(&root).unwrap();
    write_source(&path, "recreated");
    until(|| runtime.snapshot()[0].title == "recreated").await;
    write_source(&path, "rewritten after recreation");
    until(|| runtime.snapshot()[0].title == "rewritten after recreation").await;
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn sqlite_wal_commits_are_observed_while_writer_stays_open() {
    let temporary = tempfile::tempdir().unwrap();
    let database = temporary.path().join("source.sqlite");
    let connection = Connection::open(&database).unwrap();
    connection.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE current_title(title TEXT); INSERT INTO current_title VALUES('before');").unwrap();
    let transcript = temporary.path().join("rollout-fixture.jsonl");
    write_source(&transcript, "fixture");
    let source = AgentSource {
        name: "codex".into(),
        roots: vec![database.clone()].into(),
        scan: Arc::new(move |_| {
            let connection =
                Connection::open_with_flags(&database, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let title: String =
                connection.query_row("SELECT title FROM current_title", [], |row| row.get(0))?;
            let mut batch = batch(&transcript)?;
            batch.sessions[0].head.title = title.clone();
            batch.sessions[0].detail.head.title = title;
            Ok(batch)
        }),
        release_idle: None,
    };
    let runtime = Runtime::start(temporary.path().join("cache.db"), vec![source], 1)
        .await
        .unwrap();
    until(|| {
        runtime
            .snapshot()
            .first()
            .is_some_and(|head| head.title == "before")
    })
    .await;
    for title in ["first WAL commit", "second WAL commit"] {
        connection
            .execute("UPDATE current_title SET title=?1", [title])
            .unwrap();
        until(|| runtime.snapshot()[0].title == title).await;
    }
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn collection_status_distinguishes_absent_empty_and_disappeared_sources() {
    use crate::discovery::{AgentScanner, SourcePresence};
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("sessions");
    fs::create_dir(&root).unwrap();
    let database = temporary.path().join("cache.db");
    let source = crate::discovery::AgentSource {
        antigravity_profiles: None,
        claude_roots: None,
        agent: "codex".into(),
        data_root: temporary.path().into(),
        scan_path: root.clone(),
    };
    let runtime = Runtime::start(
        database.clone(),
        vec![
            AgentScanner::new(source, database, Arc::new(Pricing::bundled())).into_runtime_source(),
        ],
        1,
    )
    .await
    .unwrap();
    until(|| runtime.status().sources["codex"].presence == SourcePresence::NotFound).await;
    assert!(runtime.snapshot().is_empty());
    let file = root.join("rollout-empty.jsonl");
    fs::write(&file, "").unwrap();
    runtime.refresh("codex").unwrap();
    until(|| runtime.status().sources["codex"].presence == SourcePresence::Available).await;
    assert!(runtime.snapshot().is_empty());
    fs::remove_file(&file).unwrap();
    runtime.refresh("codex").unwrap();
    until(|| runtime.status().sources["codex"].presence == SourcePresence::NotFound).await;

    write_source(&file, "Keep this session");
    runtime.refresh("codex").unwrap();
    until(|| runtime.status().sources["codex"].presence == SourcePresence::Available).await;
    assert_eq!(runtime.snapshot().len(), 1);
    fs::remove_dir_all(root).unwrap();
    runtime.refresh("codex").unwrap();
    until(|| runtime.status().sources["codex"].presence == SourcePresence::Missing).await;
    assert_eq!(runtime.snapshot().len(), 1);
    runtime.shutdown().await.unwrap();
}

#[test]
fn retry_backoff_doubles_and_caps() {
    let initial = Duration::from_secs(5);
    let max = Duration::from_secs(60);
    let mut current = None;
    let mut sequence = Vec::new();
    for _ in 0..6 {
        let next = next_retry_delay(current, initial, max);
        sequence.push(next);
        current = Some(next);
    }
    assert_eq!(
        sequence,
        [
            Duration::from_secs(5),
            Duration::from_secs(10),
            Duration::from_secs(20),
            Duration::from_secs(40),
            Duration::from_secs(60),
            Duration::from_secs(60),
        ]
    );
}

#[tokio::test]
async fn failed_scan_retries_automatically_and_recovers() {
    use std::sync::atomic::AtomicUsize;

    let temporary = tempfile::tempdir().unwrap();
    let path = temporary.path().join("rollout-transient.jsonl");
    write_source(&path, "recovered after transient failure");
    let attempts = Arc::new(AtomicUsize::new(0));
    let scan_attempts = attempts.clone();
    let scan_path = path.clone();
    let source = AgentSource {
        name: "codex".into(),
        roots: vec![].into(),
        scan: Arc::new(move |_| {
            let attempt = scan_attempts.fetch_add(1, Ordering::AcqRel);
            if attempt < 2 {
                bail!("transient source failure #{attempt}");
            }
            batch(&scan_path)
        }),
        release_idle: None,
    };
    let runtime = Runtime::start(temporary.path().join("cache.db"), vec![source], 1)
        .await
        .unwrap();
    until(|| {
        runtime.status().completed_agents.len() == 1
            && runtime.snapshot().len() == 1
            && runtime.snapshot()[0].title == "recovered after transient failure"
    })
    .await;
    assert_eq!(attempts.load(Ordering::Acquire), 3);
    assert_eq!(
        runtime.status().agent_statuses["codex"].status,
        crate::wire::AgentScanPhase::Complete
    );
    assert!(runtime.status().agent_statuses["codex"].error.is_none());
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn standalone_and_hub_configure_expected_sqlite_pragmas() {
    let dir = tempfile::tempdir().unwrap();
    let standalone = Runtime::start(dir.path().join("standalone.db"), vec![], 1)
        .await
        .unwrap();
    let standalone_sync: i64 = standalone
        .hub_control(|cache| {
            Ok(cache
                .connection()
                .pragma_query_value(None, "synchronous", |row| row.get(0))?)
        })
        .await
        .unwrap();
    // SQLite PRAGMA synchronous: 1 = NORMAL, 2 = FULL.
    assert_eq!(standalone_sync, 1);
    let writer_cache_size: i64 = standalone
        .hub_control(|cache| {
            Ok(cache
                .connection()
                .pragma_query_value(None, "cache_size", |row| row.get(0))?)
        })
        .await
        .unwrap();
    assert_eq!(writer_cache_size, -16384);
    let reader_cache_size: i64 = standalone
        .read(|conn| Ok(conn.pragma_query_value(None, "cache_size", |row| row.get(0))?))
        .await
        .unwrap();
    assert_eq!(reader_cache_size, -32768);
    standalone.shutdown().await.unwrap();

    let hub = Runtime::start_hub(dir.path().join("hub.db"), vec![], 1)
        .await
        .unwrap();
    let hub_sync: i64 = hub
        .hub_control(|cache| {
            Ok(cache
                .connection()
                .pragma_query_value(None, "synchronous", |row| row.get(0))?)
        })
        .await
        .unwrap();
    assert_eq!(hub_sync, 2);
    hub.shutdown().await.unwrap();
}

#[test]
fn release_unused_memory_succeeds_after_dropping_allocation() {
    let buffer = vec![1u8; 4 * 1024 * 1024];
    std::hint::black_box(&buffer);
    drop(buffer);
    release_unused_memory();
}
