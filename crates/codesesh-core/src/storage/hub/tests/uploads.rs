use super::*;

fn incompressible_text(len: usize) -> String {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut out = String::with_capacity(len);
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    for _ in 0..len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.push(ALPHABET[(state & 63) as usize] as char);
    }
    out
}

#[test]
fn receiver_deduplicates_and_metadata_does_not_rewrite_messages() {
    let dir = tempfile::tempdir().unwrap();
    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    let mut cache = Cache::open(Some(&dir.path().join("hub.db"))).unwrap();
    cache.initialize_hub("hub-fixture").unwrap();
    let token = cache.create_pairing_token().unwrap();
    let grant = cache
        .pair_worker(&token, "Laptop", "1.1.1", &worker.stream_id().unwrap())
        .unwrap();
    let session = crate::storage::tests::source(dir.path(), "shared");
    let mut batch = ScanBatch {
        source_presence: None,
        sessions: Vec::new(),
        removed: Vec::new(),
        checkpoint: None,
        complete: true,
        completion: None,
        on_reject: None,
        pricing: None,
    };
    batch.sessions.push(session.clone());
    worker.save_batch("codex", &mut batch).unwrap();
    transfer(&mut cache, &mut worker, &grant);
    assert!(cache.release_index_memory().unwrap());
    assert_eq!(
        cache.authenticate_worker(&grant.credential).unwrap(),
        grant.node_id
    );
    assert_eq!(cache.snapshot().unwrap().len(), 1);
    let head = cache.snapshot().unwrap().remove(0);
    assert_eq!(head.reference.source_node_id, grant.node_id);
    assert!(
        head.project_identity
            .key
            .starts_with(&format!("@{}/", grant.node_id))
    );
    let detail = cache.detail(head.clone()).unwrap().unwrap();
    cache.connection.execute_batch("CREATE TRIGGER forbid_message_rewrite BEFORE DELETE ON messages BEGIN SELECT RAISE(ABORT,'unexpected rewrite'); END;").unwrap();
    let source = &batch.sessions[0].source;
    let mut transcript = std::fs::read_to_string(source).unwrap();
    transcript.push_str(concat!(
        "{\"timestamp\":\"2026-09-01T10:00:02Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"text\":\"<environment_context>Updated environment</environment_context>\"}]}}\n",
        "{\"timestamp\":\"2026-09-01T10:00:03Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"developer\",\"content\":[{\"text\":\"Updated instructions\"}]}}\n"
    ));
    std::fs::write(source, transcript).unwrap();
    let updated = crate::agents::codex::parse(source, &Default::default(), &Pricing::bundled())
        .unwrap()
        .unwrap();
    assert_eq!(updated.messages, session.detail.messages);
    assert_eq!(
        updated.head.stats.message_count,
        head.stats.message_count + 2
    );
    batch.sessions[0].head = updated.head.clone();
    batch.sessions[0].detail = updated;
    cache.connection.execute_batch("CREATE TRIGGER forbid_index_rewrite BEFORE UPDATE OF title ON session_documents BEGIN SELECT RAISE(ABORT,'unexpected index rewrite'); END;").unwrap();
    worker.save_batch("codex", &mut batch).unwrap();
    transfer(&mut cache, &mut worker, &grant);
    assert_eq!(
        cache
            .head(&head.reference)
            .unwrap()
            .unwrap()
            .stats
            .message_count,
        head.stats.message_count + 2
    );
    cache
        .connection
        .execute_batch("DROP TRIGGER forbid_index_rewrite")
        .unwrap();
    batch.sessions[0].head.title = "Renamed".into();
    worker.save_batch("codex", &mut batch).unwrap();
    assert!(matches!(
        worker.next_upload().unwrap().unwrap().operation,
        Operation::Metadata { .. }
    ));
    drop(worker);
    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    transfer(&mut cache, &mut worker, &grant);
    assert_eq!(worker.queue_status().unwrap().batches, 0);
    let renamed = cache.head(&head.reference).unwrap().unwrap();
    assert_eq!(renamed.title, "Renamed");
    assert_eq!(renamed.stats.message_count, head.stats.message_count + 2);
    cache.rebuild_search_indexes().unwrap();
    assert!(cache.release_index_memory().unwrap());
    assert_eq!(
        crate::search::search_sessions(cache.connection(), "Renamed", &Default::default())
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        cache.detail(renamed).unwrap().unwrap().messages,
        detail.messages
    );
}

#[test]
fn snapshot_validation_preserves_chunks_for_a_valid_retry() {
    let dir = tempfile::tempdir().unwrap();
    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub-fixture").unwrap();
    let token = cache.create_pairing_token().unwrap();
    let stream = worker.stream_id().unwrap();
    let grant = cache
        .pair_worker(&token, "Laptop", "1.1.1", &stream)
        .unwrap();
    let mut session = crate::storage::tests::source(dir.path(), "chunked");
    session.detail.messages[0].parts = vec![crate::model::MessagePart::Text {
        text: format!("中文 🔎{}", incompressible_text(512 * 1024)),
        time_created: None,
    }];
    let mut batch = ScanBatch {
        source_presence: None,
        sessions: vec![session],
        removed: Vec::new(),
        checkpoint: None,
        complete: true,
        completion: None,
        on_reject: None,
        pricing: None,
    };
    worker.save_batch("codex", &mut batch).unwrap();
    let commit = loop {
        let pending = worker.next_upload().unwrap().unwrap();
        let upload = Upload {
            epoch: grant.epoch.clone(),
            stream_id: stream.clone(),
            sequence: pending.sequence,
            payload_version: pending.payload_version,
            digest: pending.digest,
            operation: pending.operation,
        };
        if matches!(upload.operation, Operation::SnapshotCommit { .. }) {
            break upload;
        }
        let receipt = cache
            .receive_upload(&grant.node_id, &upload, &Pricing::bundled())
            .unwrap();
        worker
            .acknowledge(&stream, receipt.sequence, &receipt.digest)
            .unwrap();
    };
    let Operation::SnapshotCommit {
        transfer_id,
        chunks,
        bytes,
        digest: expected,
        ..
    } = &commit.operation
    else {
        panic!("expected snapshot commit");
    };
    assert!(*chunks > 1);
    for (count, length, checksum, error) in [
        (chunks + 1, *bytes, expected.clone(), "SNAPSHOT_INCOMPLETE"),
        (
            *chunks,
            u64::MAX,
            expected.clone(),
            "SNAPSHOT_CHECKSUM_MISMATCH",
        ),
        (
            *chunks,
            *bytes,
            "0".repeat(64),
            "SNAPSHOT_CHECKSUM_MISMATCH",
        ),
    ] {
        let mut invalid = commit.clone();
        invalid.operation = Operation::SnapshotCommit {
            transfer_id: transfer_id.clone(),
            chunks: count,
            bytes: length,
            digest: checksum,
            data: None,
            base: None,
            messages: None,
            compression: Some(crate::sync::SnapshotCompression::Zstd),
        };
        invalid.digest = digest(&serde_json::to_vec(&invalid.operation).unwrap());
        assert_eq!(
            cache
                .receive_upload(&grant.node_id, &invalid, &Pricing::bundled())
                .unwrap_err()
                .to_string(),
            error
        );
        assert!(cache.snapshot().unwrap().is_empty());
        assert_eq!(
            cache
                .connection
                .query_row("SELECT COUNT(*) FROM hub_chunks", [], |row| row
                    .get::<_, u32>(0))
                .unwrap(),
            *chunks
        );
    }
    transfer(&mut cache, &mut worker, &grant);
    let head = cache.snapshot().unwrap().remove(0);
    assert_eq!(
        cache.detail(head).unwrap().unwrap().messages[0].parts,
        batch.sessions[0].detail.messages[0].parts
    );
    assert_eq!(
        cache
            .connection
            .query_row("SELECT COUNT(*) FROM hub_chunks", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert!(worker.next_upload().unwrap().is_none());
}

#[test]
fn failed_commit_rolls_back_content_and_receipt_and_retries() {
    let dir = tempfile::tempdir().unwrap();
    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub-fixture").unwrap();
    let token = cache.create_pairing_token().unwrap();
    let grant = cache
        .pair_worker(&token, "Laptop", "1.1.1", &worker.stream_id().unwrap())
        .unwrap();
    let mut session = crate::storage::tests::source(dir.path(), "shared");
    session.detail.messages[0].parts = vec![crate::model::MessagePart::Text {
        text: incompressible_text(512 * 1024),
        time_created: None,
    }];
    let mut batch = ScanBatch {
        source_presence: None,
        sessions: vec![session],
        removed: Vec::new(),
        checkpoint: None,
        complete: true,
        completion: None,
        on_reject: None,
        pricing: None,
    };
    worker.save_batch("codex", &mut batch).unwrap();
    let stream = worker.stream_id().unwrap();
    let mut staged_chunks = 0;
    let commit = loop {
        let pending = worker.next_upload().unwrap().unwrap();
        if matches!(pending.operation, Operation::SnapshotCommit { .. }) {
            break pending;
        }
        let upload = Upload {
            epoch: grant.epoch.clone(),
            stream_id: stream.clone(),
            sequence: pending.sequence,
            payload_version: pending.payload_version,
            digest: pending.digest,
            operation: pending.operation,
        };
        cache
            .receive_upload(&grant.node_id, &upload, &Pricing::bundled())
            .unwrap();
        worker
            .acknowledge(&upload.stream_id, upload.sequence, &upload.digest)
            .unwrap();
        staged_chunks += 1;
    };
    assert!(staged_chunks > 1);
    cache.connection.execute_batch("CREATE TRIGGER reject_receipt BEFORE UPDATE OF confirmed_sequence ON hub_nodes BEGIN SELECT RAISE(ABORT,'disk failure'); END;").unwrap();
    let upload = Upload {
        epoch: grant.epoch.clone(),
        stream_id: stream,
        sequence: commit.sequence,
        payload_version: commit.payload_version,
        digest: commit.digest,
        operation: commit.operation,
    };
    assert!(
        cache
            .receive_upload(&grant.node_id, &upload, &Pricing::bundled())
            .is_err()
    );
    assert!(cache.snapshot().unwrap().is_empty());
    assert_eq!(
        cache
            .connection
            .query_row("SELECT COUNT(*) FROM hub_chunks", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        staged_chunks
    );
    cache
        .connection
        .execute_batch("DROP TRIGGER reject_receipt")
        .unwrap();
    transfer(&mut cache, &mut worker, &grant);
    assert_eq!(cache.snapshot().unwrap().len(), 1);
    assert_eq!(
        cache
            .connection
            .query_row("SELECT COUNT(*) FROM hub_chunks", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn local_worker_resume_drains_pending_content_without_changing_source_identity() {
    let dir = tempfile::tempdir().unwrap();
    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub").unwrap();
    let token = cache.create_pairing_token().unwrap();
    let grant = cache
        .pair_worker(&token, "Local", "1.1.1", &worker.stream_id().unwrap())
        .unwrap();
    worker.bind("https://hub.example/", &grant).unwrap();
    let mut batch = ScanBatch {
        source_presence: None,
        sessions: vec![crate::storage::tests::source(dir.path(), "shared")],
        removed: vec![],
        checkpoint: None,
        complete: true,
        completion: None,
        on_reject: None,
        pricing: None,
    };
    worker.save_batch("codex", &mut batch).unwrap();
    assert!(worker.queue_status().unwrap().batches > 0);
    assert!(
        cache
            .resume_local_worker(&mut worker, "other-hub", &Pricing::bundled())
            .unwrap()
            .is_none()
    );
    assert!(worker.queue_status().unwrap().batches > 0);
    assert_eq!(
        cache
            .resume_local_worker(&mut worker, "hub", &Pricing::bundled())
            .unwrap(),
        Some(grant.node_id.clone())
    );
    assert_eq!(worker.queue_status().unwrap().batches, 0);
    let snapshot = cache.snapshot().unwrap();
    assert_eq!(snapshot.len(), 1);
    assert_eq!(snapshot[0].reference.source_node_id, grant.node_id);
    cache
        .resume_local_worker(&mut worker, "hub", &Pricing::bundled())
        .unwrap();
    assert_eq!(cache.snapshot().unwrap().len(), 1);
}

#[test]
fn deltas_rebuild_the_full_session_and_fall_back_to_a_rescan() {
    let dir = tempfile::tempdir().unwrap();
    let save = |worker: &mut WorkerStore, session: &crate::agents::ParsedSession| {
        let mut batch = ScanBatch {
            source_presence: None,
            sessions: vec![session.clone()],
            removed: Vec::new(),
            checkpoint: None,
            complete: true,
            completion: None,
            on_reject: None,
            pricing: None,
        };
        worker.save_batch("codex", &mut batch).unwrap();
    };
    let connect = |name: &str| {
        let worker = WorkerStore::open(&dir.path().join(format!("{name}-worker.db"))).unwrap();
        let mut hub = Cache::open(Some(&dir.path().join(format!("{name}-hub.db")))).unwrap();
        hub.initialize_hub("hub-fixture").unwrap();
        let token = hub.create_pairing_token().unwrap();
        let grant = hub
            .pair_worker(&token, "Laptop", "1.1.1", &worker.stream_id().unwrap())
            .unwrap();
        (worker, hub, grant)
    };
    let append = |session: &crate::agents::ParsedSession, id: &str| {
        let mut next = session.clone();
        let mut message = next.detail.messages[0].clone();
        message.id = id.into();
        next.detail.messages.push(message);
        next.head.stats.message_count = next.detail.messages.len();
        next.detail.head = next.head.clone();
        next
    };
    let messages = |hub: &Cache, grant: &PairingGrant| {
        let mut reference = hub.snapshot().unwrap()[0].reference.clone();
        reference.source_node_id = grant.node_id.clone();
        let head = hub.head(&reference).unwrap().unwrap();
        serde_json::to_value(hub.detail(head).unwrap().unwrap().messages).unwrap()
    };
    let first = crate::storage::tests::source(dir.path(), "shared");
    let second = append(&first, "second");

    let (mut worker, mut delta_hub, delta_grant) = connect("delta");
    save(&mut worker, &first);
    transfer(&mut delta_hub, &mut worker, &delta_grant);
    save(&mut worker, &second);
    let mut commits = Vec::new();
    while let Some(pending) = worker.next_upload().unwrap() {
        if let Operation::SnapshotCommit { base, .. } = &pending.operation {
            commits.push(base.clone());
        }
        let upload = Upload {
            epoch: delta_grant.epoch.clone(),
            stream_id: worker.stream_id().unwrap(),
            sequence: pending.sequence,
            payload_version: pending.payload_version,
            digest: pending.digest,
            operation: pending.operation,
        };
        let receipt = delta_hub
            .receive_upload(&delta_grant.node_id, &upload, &Pricing::bundled())
            .unwrap();
        worker
            .acknowledge(&receipt.stream_id, receipt.sequence, &receipt.digest)
            .unwrap();
    }
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].as_ref().map(|base| base.keep), Some(1));

    let (mut full_worker, mut full_hub, full_grant) = connect("full");
    save(&mut full_worker, &second);
    transfer(&mut full_hub, &mut full_worker, &full_grant);
    assert_eq!(
        messages(&delta_hub, &delta_grant),
        messages(&full_hub, &full_grant)
    );

    delta_hub
        .connection()
        .execute("UPDATE hub_message_bases SET digest='stale'", [])
        .unwrap();
    save(&mut worker, &append(&second, "third"));
    transfer(&mut delta_hub, &mut worker, &delta_grant);
    assert_eq!(
        messages(&delta_hub, &delta_grant).as_array().unwrap().len(),
        2
    );
    let rescans = delta_hub.rescan_tasks().unwrap();
    assert_eq!(rescans.len(), 1);
    assert_eq!(rescans[0].request.agents, ["codex"]);
    assert_eq!(delta_hub.nodes().unwrap()[0].incomplete_sessions, 1);
    worker
        .begin_rescan(&rescans[0].request, &["codex".into()])
        .unwrap();
    save(&mut worker, &append(&second, "third"));
    transfer(&mut delta_hub, &mut worker, &delta_grant);
    assert_eq!(delta_hub.nodes().unwrap()[0].incomplete_sessions, 0);
}

#[test]
fn identity_recovery_moves_file_activity_and_stats_and_metadata_preserves_recorded_remotes() {
    let dir = tempfile::tempdir().unwrap();
    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    let mut cache = Cache::open(Some(&dir.path().join("hub.db"))).unwrap();
    cache.initialize_hub("hub-fixture").unwrap();
    let token = cache.create_pairing_token().unwrap();
    let grant = cache
        .pair_worker(&token, "Laptop", "1.1.1", &worker.stream_id().unwrap())
        .unwrap();

    let mut session = crate::storage::tests::source(dir.path(), "recovery");
    session.detail.messages.push(crate::model::Message {
        cost_inputs: Vec::new(),
        id: "tool-1".into(),
        role: crate::model::Role::Assistant,
        time_created: 2000.0,
        time_completed: Some(2100.0),
        agent: None,
        mode: None,
        model: Some("gpt-5".into()),
        provider: Some("openai".into()),
        tokens: None,
        cost: Some(0.25),
        cost_source: Some(crate::model::CostSource::Recorded),
        cost_breakdown: None,
        parts: vec![crate::model::MessagePart::Tool {
            tool: "read".into(),
            call_id: Some("call-read".into()),
            time_created: Some(2000.0),
            state: Box::new(crate::model::ToolState {
                status: crate::model::ToolPartStatus::Completed,
                input: Some(serde_json::json!({"file_path": "/fixture/src/main.rs"})),
                output: None,
                error: None,
                metadata: None,
            }),
            title: None,
        }],
        subagent_id: None,
        nickname: None,
        automated: None,
    });
    session.head.stats.message_count = session.detail.messages.len();
    session.head.stats.total_cost = 0.25;
    session.head.stats.cost_source = Some(crate::model::CostSource::Recorded);
    session.detail.head = session.head.clone();
    crate::agents::complete_projections(&mut session);
    assert_eq!(session.detail.file_activity.len(), 1);

    let mut batch = ScanBatch {
        source_presence: None,
        sessions: vec![session.clone()],
        removed: Vec::new(),
        checkpoint: None,
        complete: true,
        completion: None,
        on_reject: None,
        pricing: None,
    };
    worker.save_batch("codex", &mut batch).unwrap();
    transfer(&mut cache, &mut worker, &grant);

    let mut recovered = session;
    recovered.head.recorded_git_remotes = vec!["git@github.com:acme/app.git".into()];
    crate::agents::complete_projections(&mut recovered);
    batch.sessions = vec![recovered];
    worker.save_batch("codex", &mut batch).unwrap();
    transfer(&mut cache, &mut worker, &grant);

    let snapshot = cache.snapshot().unwrap();
    assert_eq!(snapshot.len(), 1);
    let hub_head = &snapshot[0];
    assert_eq!(hub_head.project_identity.kind, "git_remote");
    assert_eq!(
        hub_head.project_identity.key,
        format!("@{}/github.com/acme/app", grant.node_id)
    );
    assert_eq!(hub_head.recorded_git_remotes, vec!["github.com/acme/app"]);

    let activity_key: String = cache
        .connection
        .query_row(
            "SELECT project_identity_key FROM session_file_activity",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(activity_key, hub_head.project_identity.key);

    let facts = crate::analytics::CostFactsIndex::from(
        crate::analytics::load_cost_facts(cache.connection(), None, None, true).unwrap(),
    );
    let scope = crate::analytics::DashboardScope::default();
    let time_zone = "UTC".parse().unwrap();
    let dashboard = crate::analytics::build_dashboard(
        &snapshot,
        &crate::analytics::DashboardOptions {
            from: None,
            to: 9_999_999_999_999.0,
            compare: None,
            scope: &scope,
            time_zone: &time_zone,
            cost_facts: Some(&facts),
            by_agent_names: &[],
            agent_info: None,
        },
    )
    .unwrap();
    assert_eq!(dashboard.totals.sessions, 1);
    assert!((dashboard.totals.cost - 0.25).abs() < 1e-9);
    assert_eq!(dashboard.per_project.len(), 1);
    assert_eq!(
        dashboard.per_project[0].identity_kind,
        crate::model::ProjectIdentityKind::GitRemote
    );
    assert_eq!(
        dashboard.per_project[0].identity_key,
        hub_head.project_identity.key
    );

    batch.sessions[0].head.title = "Metadata Only".into();
    batch.sessions[0].detail.head = batch.sessions[0].head.clone();
    worker.save_batch("codex", &mut batch).unwrap();
    assert!(matches!(
        worker.next_upload().unwrap().unwrap().operation,
        Operation::Metadata { .. }
    ));
    transfer(&mut cache, &mut worker, &grant);
    let updated = cache.head(&hub_head.reference).unwrap().unwrap();
    assert_eq!(updated.title, "Metadata Only");
    assert_eq!(updated.recorded_git_remotes, vec!["github.com/acme/app"]);
}

#[test]
fn inline_single_chunk_commit_round_trips_without_hub_chunks_and_respects_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub-fixture").unwrap();
    let token = cache.create_pairing_token().unwrap();
    let grant = cache
        .pair_worker(&token, "Laptop", "1.5.0", &worker.stream_id().unwrap())
        .unwrap();
    cache
        .connection
        .execute_batch(
            "CREATE TRIGGER forbid_hub_chunks BEFORE INSERT ON hub_chunks BEGIN SELECT RAISE(ABORT,'unexpected chunk'); END;",
        )
        .unwrap();

    let session = crate::storage::tests::source(dir.path(), "inline");
    let mut batch = ScanBatch {
        source_presence: None,
        sessions: vec![session.clone()],
        removed: Vec::new(),
        checkpoint: None,
        complete: true,
        completion: None,
        on_reject: None,
        pricing: None,
    };
    worker.save_batch("codex", &mut batch).unwrap();
    assert_eq!(worker.queue_status().unwrap().batches, 1);
    let pending = worker.next_upload().unwrap().unwrap();
    assert!(matches!(
        pending.operation,
        Operation::SnapshotCommit {
            chunks: 0,
            data: Some(_),
            ..
        }
    ));
    transfer(&mut cache, &mut worker, &grant);
    assert_eq!(worker.queue_status().unwrap().batches, 0);
    let head = cache.snapshot().unwrap().remove(0);
    assert_eq!(
        cache.detail(head).unwrap().unwrap().messages,
        session.detail.messages
    );

    // Repetitive 256 KiB+ payload compresses into a single inline SnapshotCommit;
    // incompressible >256 KiB compressed payload spills into SnapshotChunk.
    let mut exact = session;
    let crate::model::MessagePart::Text { text, .. } = &mut exact.detail.messages[0].parts[0]
    else {
        panic!("expected text part");
    };
    let chunk_bytes = 256 * 1024;
    text.push_str(&"a".repeat(chunk_bytes));
    batch.sessions = vec![exact.clone()];
    worker.save_batch("codex", &mut batch).unwrap();
    assert_eq!(worker.queue_status().unwrap().batches, 1);
    assert!(matches!(
        worker.next_upload().unwrap().unwrap().operation,
        Operation::SnapshotCommit {
            chunks: 0,
            bytes,
            data: Some(_),
            compression: Some(crate::sync::SnapshotCompression::Zstd),
            ..
        } if bytes < chunk_bytes as u64
    ));
    transfer(&mut cache, &mut worker, &grant);

    cache
        .connection
        .execute_batch("DROP TRIGGER forbid_hub_chunks")
        .unwrap();
    let crate::model::MessagePart::Text { text, .. } = &mut exact.detail.messages[0].parts[0]
    else {
        panic!("expected text part");
    };
    *text = incompressible_text(chunk_bytes * 2);
    batch.sessions = vec![exact];
    worker.save_batch("codex", &mut batch).unwrap();
    assert!(worker.queue_status().unwrap().batches >= 3);
    assert!(matches!(
        worker.next_upload().unwrap().unwrap().operation,
        Operation::SnapshotChunk { index: 0, .. }
    ));
    transfer(&mut cache, &mut worker, &grant);
    assert_eq!(
        cache
            .connection
            .query_row("SELECT COUNT(*) FROM hub_chunks", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn hub_accepts_legacy_chunked_single_snapshot_and_validates_inline_integrity() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub-fixture").unwrap();
    let token = cache.create_pairing_token().unwrap();
    let stream = uuid::Uuid::new_v4().to_string();
    let grant = cache
        .pair_worker(&token, "Legacy", "1.1.1", &stream)
        .unwrap();

    let session = crate::storage::tests::source(dir.path(), "legacy");
    let payload = serde_json::to_vec(&CapturedSession::from_parsed(session.clone())).unwrap();
    let encoded = STANDARD.encode(&payload);
    let transfer_id = uuid::Uuid::new_v4().to_string();
    let make_upload = |sequence: i64, operation: Operation| Upload {
        epoch: grant.epoch.clone(),
        stream_id: stream.clone(),
        sequence,
        payload_version: PAYLOAD_VERSION,
        digest: digest(&serde_json::to_vec(&operation).unwrap()),
        operation,
    };

    // Legacy Worker (v1.1.1-v1.5.0) sends SnapshotChunk + SnapshotCommit without `data`.
    let chunk_op = Operation::SnapshotChunk {
        transfer_id: transfer_id.clone(),
        index: 0,
        data: encoded.clone(),
    };
    cache
        .receive_upload(
            &grant.node_id,
            &make_upload(1, chunk_op),
            &Pricing::bundled(),
        )
        .unwrap();

    // Valid legacy commit deserialized without the optional `data` field succeeds.
    let legacy_commit: Operation = serde_json::from_value(serde_json::json!({
        "type": "snapshot-commit",
        "transfer_id": transfer_id,
        "chunks": 1,
        "bytes": payload.len(),
        "digest": digest(&payload),
    }))
    .unwrap();
    cache
        .receive_upload(
            &grant.node_id,
            &make_upload(2, legacy_commit),
            &Pricing::bundled(),
        )
        .unwrap();
    assert_eq!(cache.snapshot().unwrap().len(), 1);
    assert_eq!(
        cache
            .connection
            .query_row("SELECT COUNT(*) FROM hub_chunks", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        0
    );

    // Inline SnapshotCommit integrity rejections.
    let oversized_payload = vec![b'x'; crate::sync::worker_store::CHUNK_BYTES + 1];
    let oversized_encoded = STANDARD.encode(&oversized_payload);
    let fresh_id = uuid::Uuid::new_v4().to_string();
    for (op, expected_error) in [
        (
            Operation::SnapshotCommit {
                transfer_id: fresh_id.clone(),
                chunks: 1,
                bytes: payload.len() as u64,
                digest: digest(&payload),
                data: Some(encoded.clone()),
                base: None,
                messages: None,
                compression: None,
            },
            "SNAPSHOT_INCOMPLETE",
        ),
        (
            Operation::SnapshotCommit {
                transfer_id: fresh_id.clone(),
                chunks: 0,
                bytes: 0,
                digest: digest(b""),
                data: Some(String::new()),
                base: None,
                messages: None,
                compression: None,
            },
            "SNAPSHOT_INCOMPLETE",
        ),
        (
            Operation::SnapshotCommit {
                transfer_id: fresh_id.clone(),
                chunks: 0,
                bytes: payload.len() as u64 + 1,
                digest: digest(&payload),
                data: Some(encoded.clone()),
                base: None,
                messages: None,
                compression: None,
            },
            "SNAPSHOT_CHECKSUM_MISMATCH",
        ),
        (
            Operation::SnapshotCommit {
                transfer_id: fresh_id.clone(),
                chunks: 0,
                bytes: payload.len() as u64,
                digest: "0".repeat(64),
                data: Some(encoded),
                base: None,
                messages: None,
                compression: None,
            },
            "SNAPSHOT_CHECKSUM_MISMATCH",
        ),
        (
            Operation::SnapshotCommit {
                transfer_id: fresh_id.clone(),
                chunks: 0,
                bytes: oversized_payload.len() as u64,
                digest: digest(&oversized_payload),
                data: Some(oversized_encoded),
                base: None,
                messages: None,
                compression: None,
            },
            "Snapshot chunk exceeds transport limit",
        ),
        (
            Operation::SnapshotCommit {
                transfer_id: fresh_id,
                chunks: 0,
                bytes: 350_001,
                digest: "0".repeat(64),
                data: Some("A".repeat(350_001)),
                base: None,
                messages: None,
                compression: None,
            },
            "Snapshot chunk exceeds transport limit",
        ),
    ] {
        assert_eq!(
            cache
                .receive_upload(&grant.node_id, &make_upload(3, op), &Pricing::bundled())
                .unwrap_err()
                .to_string(),
            expected_error
        );
    }
}

#[test]
fn delta_fast_path_preserves_prefix_and_matches_full_upload_on_append_truncate_and_reprice() {
    use crate::model::{
        CostSource, Message, MessagePart, MessageTokens, Role, ToolPartStatus, ToolState,
    };
    use crate::pricing::PricingController;
    use serde_json::json;

    let dir = tempfile::tempdir().unwrap();
    let controller = PricingController::load(dir.path());
    controller
        .stage_remote(&json!({
            "openai": { "models": { "delta-m1": { "cost": { "input": 2, "output": 4 } } } }
        }))
        .unwrap();
    controller.publish_pending().unwrap();
    let pricing_v1 = controller.snapshot().unwrap().pricing;

    let make_msg = |id: &str, time: f64, model: &str, tool: &str, pricing: &Pricing| -> Message {
        let tokens = MessageTokens {
            input: Some(500_000.0),
            output: Some(250_000.0),
            reasoning: Some(100.0),
            cache_read: Some(50.0),
            cache_create: Some(25.0),
            cache_create_1h: None,
        };
        let mut msg = Message {
            cost_inputs: Vec::new(),
            cost_breakdown: None,
            id: id.into(),
            role: Role::Assistant,
            agent: Some("codex".into()),
            time_created: time,
            time_completed: Some(time + 500.0),
            mode: None,
            model: Some(model.into()),
            provider: Some("openai".into()),
            tokens: Some(tokens),
            cost: None,
            cost_source: None,
            parts: vec![MessagePart::Tool {
                tool: tool.into(),
                call_id: Some(format!("call-{id}")),
                state: Box::new(ToolState {
                    status: ToolPartStatus::Completed,
                    input: Some(json!({"file_path": format!("/fixture/{id}.rs")})),
                    output: Some(json!({"ok": true})),
                    error: None,
                    metadata: Some(json!({"ms": 5})),
                }),
                time_created: Some(time),
                title: Some(format!("{tool} {id}")),
            }],
            subagent_id: None,
            nickname: None,
            automated: None,
        };
        pricing.apply_message_cost(&mut msg);
        msg
    };

    let sync_head = |session: &mut crate::agents::ParsedSession| {
        session.head.stats.message_count = session.detail.messages.len();
        session.head.stats.cost_inputs = session
            .detail
            .messages
            .iter()
            .flat_map(|m| m.cost_inputs.iter().cloned())
            .collect();
        session.head.stats.total_cost = session.detail.messages.iter().filter_map(|m| m.cost).sum();
        session.head.stats.cost_source = Some(CostSource::Estimated);
        session.detail.head = session.head.clone();
        crate::agents::complete_projections(session);
    };

    let save = |worker: &mut WorkerStore, session: &crate::agents::ParsedSession| {
        let mut batch = ScanBatch {
            source_presence: None,
            sessions: vec![session.clone()],
            removed: Vec::new(),
            checkpoint: None,
            complete: true,
            completion: None,
            on_reject: None,
            pricing: None,
        };
        worker.save_batch("codex", &mut batch).unwrap();
    };

    let send_with_pricing =
        |hub: &mut Cache, worker: &mut WorkerStore, grant: &PairingGrant, pricing: &Pricing| {
            while let Some(pending) = worker.next_upload().unwrap() {
                let upload = Upload {
                    epoch: grant.epoch.clone(),
                    stream_id: worker.stream_id().unwrap(),
                    sequence: pending.sequence,
                    payload_version: pending.payload_version,
                    digest: pending.digest,
                    operation: pending.operation,
                };
                let receipt = hub
                    .receive_upload(&grant.node_id, &upload, pricing)
                    .unwrap();
                worker
                    .acknowledge(&receipt.stream_id, receipt.sequence, &receipt.digest)
                    .unwrap();
            }
        };

    let assert_hub_parity = |delta_hub: &Cache,
                             delta_grant: &PairingGrant,
                             session: &crate::agents::ParsedSession,
                             pricing: &Pricing| {
        let mut full_worker =
            WorkerStore::open(&dir.path().join(format!("full-{}.db", uuid::Uuid::new_v4())))
                .unwrap();
        let mut full_hub = Cache::open(None).unwrap();
        full_hub.initialize_hub("hub-parity").unwrap();
        let token = full_hub.create_pairing_token().unwrap();
        let full_grant = full_hub
            .pair_worker(&token, "Laptop", "1.5.5", &full_worker.stream_id().unwrap())
            .unwrap();
        save(&mut full_worker, session);
        send_with_pricing(&mut full_hub, &mut full_worker, &full_grant, pricing);

        let delta_head = delta_hub.snapshot().unwrap().remove(0);
        let full_head = full_hub.snapshot().unwrap().remove(0);
        let delta_detail = delta_hub.detail(delta_head.clone()).unwrap().unwrap();
        let full_detail = full_hub.detail(full_head.clone()).unwrap().unwrap();
        assert_eq!(
            serde_json::to_value(&delta_detail.messages).unwrap(),
            serde_json::to_value(&full_detail.messages).unwrap()
        );
        assert_eq!(delta_head.stats.total_cost, full_head.stats.total_cost);
        assert_eq!(delta_head.stats.cost_source, full_head.stats.cost_source);

        let flags = |hub: &Cache| -> (bool, bool, bool, String) {
            hub.connection()
                .query_row(
                    "SELECT has_unmatched_pricing_meta,has_merged_pricing_models,has_head_pricing_inputs,meta_json FROM sessions",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap()
        };
        assert_eq!(flags(delta_hub), flags(&full_hub));

        let tools = |hub: &Cache| -> Vec<(i64, String)> {
            hub.connection()
                .prepare("SELECT message_index, tool_name FROM message_tools ORDER BY message_index, tool_name")
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        assert_eq!(tools(delta_hub), tools(&full_hub));

        let summary = |hub: &Cache| -> Vec<i64> {
            hub.connection()
                .query_row(
                    "SELECT message_count,untimed_message_count,input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,cache_create_tokens FROM session_cost_summary",
                    [],
                    |r| Ok(vec![r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?]),
                )
                .unwrap()
        };
        assert_eq!(summary(delta_hub), summary(&full_hub));

        let buckets = |hub: &Cache| -> Vec<(i64, String, String, i64, i64, f64)> {
            hub.connection()
                .prepare("SELECT bucket_start,model,cost_source,message_count,input_tokens,cost FROM session_usage_bucket ORDER BY bucket_start,model,cost_source")
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        assert_eq!(buckets(delta_hub), buckets(&full_hub));

        let model_costs = |hub: &Cache| -> Vec<(String, f64, f64)> {
            hub.connection()
                .prepare("SELECT model,cost,cost_recorded FROM session_model_cost ORDER BY model")
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        assert_eq!(model_costs(delta_hub), model_costs(&full_hub));

        // Verify cursor chain digests match by encoding a fresh session under the same node ID.
        let mut expected_session = session.clone();
        expected_session.head.set_source_node(&delta_grant.node_id);
        expected_session.detail.head = expected_session.head.clone();
        for a in &mut expected_session.detail.file_activity {
            a.reference = expected_session.head.reference.clone();
            a.project_identity_key = expected_session.head.project_identity.key.clone();
        }
        crate::storage::reprice::reprice_session(&mut expected_session, pricing);
        let mut same_node_hub = Cache::open(None).unwrap();
        same_node_hub
            .publish(std::slice::from_mut(&mut expected_session))
            .unwrap();
        let digests = |hub: &Cache| -> Vec<Option<String>> {
            hub.connection()
                .prepare("SELECT content_chain_digest FROM messages ORDER BY message_index")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        assert_eq!(digests(delta_hub), digests(&same_node_hub));
    };

    let mut worker = WorkerStore::open(&dir.path().join("delta-worker.db")).unwrap();
    let mut hub = Cache::open(Some(&dir.path().join("delta-hub.db"))).unwrap();
    hub.initialize_hub("hub-delta-fast").unwrap();
    let token = hub.create_pairing_token().unwrap();
    let grant = hub
        .pair_worker(&token, "Laptop", "1.5.5", &worker.stream_id().unwrap())
        .unwrap();

    let mut session = crate::storage::tests::source(dir.path(), "delta-fast");
    let t0 = 1_790_326_800_000.0;
    session
        .detail
        .messages
        .push(make_msg("m1", t0, "delta-m1", "Read", &pricing_v1));
    session.detail.messages.push(make_msg(
        "m2",
        t0 + 10_000.0,
        "delta-m1",
        "Edit",
        &pricing_v1,
    ));
    sync_head(&mut session);
    save(&mut worker, &session);
    send_with_pricing(&mut hub, &mut worker, &grant, &pricing_v1);
    assert_hub_parity(&hub, &grant, &session, &pricing_v1);

    // 1. Pure append delta: prefix rows 0..3 must never be inserted, updated, or deleted.
    let hits_before = super::super::delta_fast_path_hits();
    hub.connection()
        .execute_batch(
            "CREATE TRIGGER protect_delta_ins BEFORE INSERT ON messages WHEN new.message_index<3 BEGIN SELECT RAISE(ABORT,'prefix inserted'); END;
             CREATE TRIGGER protect_delta_upd BEFORE UPDATE ON messages WHEN old.message_index<3 BEGIN SELECT RAISE(ABORT,'prefix updated'); END;
             CREATE TRIGGER protect_delta_del BEFORE DELETE ON messages WHEN old.message_index<3 BEGIN SELECT RAISE(ABORT,'prefix deleted'); END;",
        )
        .unwrap();
    session.detail.messages.push(make_msg(
        "m3",
        t0 + 900_000.0,
        "delta-m1",
        "Write",
        &pricing_v1,
    ));
    sync_head(&mut session);
    save(&mut worker, &session);
    send_with_pricing(&mut hub, &mut worker, &grant, &pricing_v1);
    assert_eq!(super::super::delta_fast_path_hits(), hits_before + 1);
    assert_hub_parity(&hub, &grant, &session, &pricing_v1);

    // 2. Truncate & replace tail (keep=2): prefix 0..2 must remain untouched.
    let hits_before = super::super::delta_fast_path_hits();
    hub.connection()
        .execute_batch(
            "DROP TRIGGER protect_delta_ins; DROP TRIGGER protect_delta_upd; DROP TRIGGER protect_delta_del;
             CREATE TRIGGER protect_delta_ins BEFORE INSERT ON messages WHEN new.message_index<2 BEGIN SELECT RAISE(ABORT,'prefix inserted'); END;
             CREATE TRIGGER protect_delta_upd BEFORE UPDATE ON messages WHEN old.message_index<2 BEGIN SELECT RAISE(ABORT,'prefix updated'); END;
             CREATE TRIGGER protect_delta_del BEFORE DELETE ON messages WHEN old.message_index<2 BEGIN SELECT RAISE(ABORT,'prefix deleted'); END;",
        )
        .unwrap();
    session.detail.messages.truncate(2);
    session.detail.messages.push(make_msg(
        "m2-new",
        t0 + 20_000.0,
        "delta-m1",
        "Bash",
        &pricing_v1,
    ));
    sync_head(&mut session);
    save(&mut worker, &session);
    send_with_pricing(&mut hub, &mut worker, &grant, &pricing_v1);
    assert_eq!(super::super::delta_fast_path_hits(), hits_before + 1);
    assert_hub_parity(&hub, &grant, &session, &pricing_v1);

    // 3. Pricing generation mismatch: Hub updates pricing table; delta falls back cleanly & reprices prefix.
    let hits_before = super::super::delta_fast_path_hits();
    hub.connection()
        .execute_batch(
            "DROP TRIGGER protect_delta_ins; DROP TRIGGER protect_delta_upd; DROP TRIGGER protect_delta_del;",
        )
        .unwrap();
    controller
        .stage_remote(&json!({
            "openai": { "models": { "delta-m1": { "cost": { "input": 10, "output": 20 } } } }
        }))
        .unwrap();
    controller.publish_pending().unwrap();
    let pricing_v2 = controller.snapshot().unwrap().pricing;
    session.detail.messages.push(make_msg(
        "m3-v1",
        t0 + 30_000.0,
        "delta-m1",
        "Glob",
        &pricing_v1,
    ));
    sync_head(&mut session);
    save(&mut worker, &session);
    send_with_pricing(&mut hub, &mut worker, &grant, &pricing_v2);
    assert_eq!(super::super::delta_fast_path_hits(), hits_before);
    assert_hub_parity(&hub, &grant, &session, &pricing_v2);

    // 4. Fractional cost parity ([0.1, 0.2, 0.3]) across full publish, incremental append,
    // and legacy SQLite SUM(), plus JS-style `meta_json` number formatting (`"cost":0`).
    let mut frac_session = crate::storage::tests::source(dir.path(), "frac-costs");
    frac_session.detail.messages.clear();
    let make_cost_msg = |id: &str, cost: f64| crate::model::Message {
        cost_inputs: Vec::new(),
        cost_breakdown: None,
        id: id.into(),
        role: crate::model::Role::Assistant,
        agent: Some("codex".into()),
        time_created: t0,
        time_completed: Some(t0 + 1_000.0),
        mode: None,
        model: Some("frac-model".into()),
        provider: None,
        tokens: Some(crate::model::MessageTokens {
            input: Some(10.0),
            output: Some(5.0),
            ..Default::default()
        }),
        cost: Some(cost),
        cost_source: Some(crate::model::CostSource::Recorded),
        parts: vec![crate::model::MessagePart::Text {
            text: id.into(),
            time_created: Some(t0),
        }],
        subagent_id: None,
        nickname: None,
        automated: None,
    };
    frac_session.detail.messages.push(make_cost_msg("f0", 0.1));
    sync_head(&mut frac_session);
    let mut inc_cache = Cache::open(None).unwrap();
    inc_cache
        .publish(std::slice::from_mut(&mut frac_session))
        .unwrap();
    // Verify meta_json uses JS number formatting (`0`, not `0.0`).
    let frac_sid = frac_session.head.reference.session_id.clone();
    let meta_json: String = inc_cache
        .connection()
        .query_row(
            "SELECT meta_json FROM sessions WHERE session_id=?",
            [&frac_sid],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        meta_json.contains("\"cost\":0"),
        "expected JS-formatted integer zero in meta_json, got: {meta_json}"
    );
    assert!(
        !meta_json.contains("\"cost\":0.0"),
        "unexpected float .0 in meta_json: {meta_json}"
    );
    let reparsed_meta: serde_json::Value = serde_json::from_str(&meta_json).unwrap();
    assert_eq!(
        meta_json,
        crate::storage::json::stringify(&reparsed_meta).unwrap()
    );
    for (idx, cost) in [(1, 0.2), (2, 0.3)] {
        frac_session
            .detail
            .messages
            .push(make_cost_msg(&format!("f{idx}"), cost));
        sync_head(&mut frac_session);
        inc_cache
            .publish(std::slice::from_mut(&mut frac_session))
            .unwrap();
    }
    let mut full_cache = Cache::open(None).unwrap();
    full_cache
        .publish(std::slice::from_mut(&mut frac_session))
        .unwrap();
    let sql_sum: f64 = full_cache
        .connection()
        .query_row(
            "SELECT SUM(COALESCE(cost,0)) FROM messages WHERE session_id=?",
            [&frac_sid],
            |r| r.get(0),
        )
        .unwrap();
    for cache in [&inc_cache, &full_cache] {
        let model_cost: (f64, f64) = cache
            .connection()
            .query_row(
                "SELECT cost, cost_recorded FROM session_model_cost WHERE session_id=?",
                [&frac_sid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let summary_cost: f64 = cache
            .connection()
            .query_row(
                "SELECT message_cost FROM session_cost_summary WHERE session_id=?",
                [&frac_sid],
                |r| r.get(0),
            )
            .unwrap();
        let bucket_cost: f64 = cache
            .connection()
            .query_row(
                "SELECT cost FROM session_usage_bucket WHERE session_id=?",
                [&frac_sid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(model_cost.0.to_bits(), sql_sum.to_bits());
        assert_eq!(model_cost.1.to_bits(), sql_sum.to_bits());
        assert_eq!(summary_cost.to_bits(), sql_sum.to_bits());
        assert_eq!(bucket_cost.to_bits(), sql_sum.to_bits());
    }
    crate::storage::facts::replace_from_db(full_cache.connection(), &frac_session.head.reference)
        .unwrap();
    let db_summary_cost: f64 = full_cache
        .connection()
        .query_row(
            "SELECT message_cost FROM session_cost_summary WHERE session_id=?",
            [&frac_sid],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(db_summary_cost.to_bits(), sql_sum.to_bits());
}

#[test]
fn snapshot_chunk_enforces_decoded_and_transfer_limits_with_idempotent_retry() {
    use super::super::receive::{MAX_SNAPSHOT_CHUNK_BYTES, MAX_SNAPSHOT_CHUNKS};

    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub-fixture").unwrap();
    let token = cache.create_pairing_token().unwrap();
    let stream = uuid::Uuid::new_v4().to_string();
    let grant = cache
        .pair_worker(&token, "Laptop", "1.5.5", &stream)
        .unwrap();

    let make_upload = |sequence: i64, operation: Operation| Upload {
        epoch: grant.epoch.clone(),
        stream_id: stream.clone(),
        sequence,
        payload_version: PAYLOAD_VERSION,
        digest: digest(&serde_json::to_vec(&operation).unwrap()),
        operation,
    };

    // Decoded payload of CHUNK_BYTES + 1 fits within 350,000 base64 chars but must be rejected.
    let transfer_id = uuid::Uuid::new_v4().to_string();
    let oversized_chunk = STANDARD.encode(vec![b'a'; MAX_SNAPSHOT_CHUNK_BYTES + 1]);
    assert!(oversized_chunk.len() <= 350_000);
    let err = cache
        .receive_upload(
            &grant.node_id,
            &make_upload(
                1,
                Operation::SnapshotChunk {
                    transfer_id: transfer_id.clone(),
                    index: 0,
                    data: oversized_chunk,
                },
            ),
            &Pricing::bundled(),
        )
        .unwrap_err();
    assert_eq!(err.to_string(), "Snapshot chunk exceeds transport limit");
    let stored: i64 = cache
        .connection
        .query_row("SELECT COUNT(*) FROM hub_chunks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(stored, 0);

    // Fill one transfer to MAX_SNAPSHOT_CHUNKS full chunks (64 MiB).
    let full_chunk = STANDARD.encode(vec![b'A'; MAX_SNAPSHOT_CHUNK_BYTES]);
    let mut last_upload = None;
    for index in 0..MAX_SNAPSHOT_CHUNKS {
        let upload = make_upload(
            index + 1,
            Operation::SnapshotChunk {
                transfer_id: transfer_id.clone(),
                index: u32::try_from(index).unwrap(),
                data: full_chunk.clone(),
            },
        );
        cache
            .receive_upload(&grant.node_id, &upload, &Pricing::bundled())
            .unwrap();
        last_upload = Some(upload);
    }

    // Idempotent retry of the last confirmed sequence must still succeed at the quota boundary.
    let retry = last_upload.unwrap();
    let receipt = cache
        .receive_upload(&grant.node_id, &retry, &Pricing::bundled())
        .unwrap();
    assert_eq!(receipt.sequence, MAX_SNAPSHOT_CHUNKS);
    assert_eq!(receipt.digest, retry.digest);

    // The next chunk in the same transfer exceeds MAX_SNAPSHOT_CHUNKS and is rejected.
    let err = cache
        .receive_upload(
            &grant.node_id,
            &make_upload(
                MAX_SNAPSHOT_CHUNKS + 1,
                Operation::SnapshotChunk {
                    transfer_id,
                    index: u32::try_from(MAX_SNAPSHOT_CHUNKS).unwrap(),
                    data: full_chunk,
                },
            ),
            &Pricing::bundled(),
        )
        .unwrap_err();
    assert_eq!(err.to_string(), "Snapshot transfer exceeds chunk limit");
    let stored: i64 = cache
        .connection
        .query_row("SELECT COUNT(*) FROM hub_chunks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(stored, MAX_SNAPSHOT_CHUNKS);
}

#[test]
fn snapshot_chunks_enforce_per_node_transfer_and_pending_byte_quotas() {
    use super::super::receive::{
        MAX_PENDING_BYTES_PER_NODE, MAX_PENDING_TRANSFERS_PER_NODE, MAX_SNAPSHOT_CHUNK_BYTES,
    };

    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub-fixture").unwrap();

    let token_a = cache.create_pairing_token().unwrap();
    let stream_a = uuid::Uuid::new_v4().to_string();
    let grant_a = cache
        .pair_worker(&token_a, "Worker A", "1.5.5", &stream_a)
        .unwrap();

    let token_b = cache.create_pairing_token().unwrap();
    let stream_b = uuid::Uuid::new_v4().to_string();
    let grant_b = cache
        .pair_worker(&token_b, "Worker B", "1.5.5", &stream_b)
        .unwrap();

    let make_upload =
        |grant: &PairingGrant, stream: &str, sequence: i64, operation: Operation| Upload {
            epoch: grant.epoch.clone(),
            stream_id: stream.to_owned(),
            sequence,
            payload_version: PAYLOAD_VERSION,
            digest: digest(&serde_json::to_vec(&operation).unwrap()),
            operation,
        };

    // Abandoned transfers on Worker A hit MAX_PENDING_TRANSFERS_PER_NODE.
    let small_chunk = STANDARD.encode(b"x");
    for seq in 1..=MAX_PENDING_TRANSFERS_PER_NODE {
        let upload = make_upload(
            &grant_a,
            &stream_a,
            seq,
            Operation::SnapshotChunk {
                transfer_id: uuid::Uuid::new_v4().to_string(),
                index: 0,
                data: small_chunk.clone(),
            },
        );
        cache
            .receive_upload(&grant_a.node_id, &upload, &Pricing::bundled())
            .unwrap();
    }
    let err = cache
        .receive_upload(
            &grant_a.node_id,
            &make_upload(
                &grant_a,
                &stream_a,
                MAX_PENDING_TRANSFERS_PER_NODE + 1,
                Operation::SnapshotChunk {
                    transfer_id: uuid::Uuid::new_v4().to_string(),
                    index: 0,
                    data: small_chunk.clone(),
                },
            ),
            &Pricing::bundled(),
        )
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "Worker has too many pending snapshot transfers"
    );

    // Worker B has its own quota and can fill MAX_PENDING_BYTES_PER_NODE across two transfers.
    let full_chunk = STANDARD.encode(vec![b'B'; MAX_SNAPSHOT_CHUNK_BYTES]);
    let chunks_per_half =
        (MAX_PENDING_BYTES_PER_NODE / i64::try_from(MAX_SNAPSHOT_CHUNK_BYTES).unwrap()) / 2;
    let mut seq_b = 0_i64;
    let mut second_transfer = String::new();
    for half in 0..2 {
        let transfer_id = uuid::Uuid::new_v4().to_string();
        if half == 1 {
            second_transfer = transfer_id.clone();
        }
        for index in 0..chunks_per_half {
            seq_b += 1;
            let upload = make_upload(
                &grant_b,
                &stream_b,
                seq_b,
                Operation::SnapshotChunk {
                    transfer_id: transfer_id.clone(),
                    index: u32::try_from(index).unwrap(),
                    data: full_chunk.clone(),
                },
            );
            cache
                .receive_upload(&grant_b.node_id, &upload, &Pricing::bundled())
                .unwrap();
        }
    }

    // One more byte on either an existing or new transfer exceeds MAX_PENDING_BYTES_PER_NODE.
    for (transfer_id, index) in [
        (second_transfer, u32::try_from(chunks_per_half).unwrap()),
        (uuid::Uuid::new_v4().to_string(), 0),
    ] {
        let err = cache
            .receive_upload(
                &grant_b.node_id,
                &make_upload(
                    &grant_b,
                    &stream_b,
                    seq_b + 1,
                    Operation::SnapshotChunk {
                        transfer_id,
                        index,
                        data: small_chunk.clone(),
                    },
                ),
                &Pricing::bundled(),
            )
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Worker pending snapshot storage exceeds limit"
        );
    }
}

#[test]
fn snapshot_commit_rejects_oversized_stored_transfers_before_allocation() {
    use super::super::receive::{MAX_SNAPSHOT_BYTES, MAX_SNAPSHOT_CHUNKS};

    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub-fixture").unwrap();
    let token = cache.create_pairing_token().unwrap();
    let stream = uuid::Uuid::new_v4().to_string();
    let grant = cache
        .pair_worker(&token, "Laptop", "1.5.5", &stream)
        .unwrap();

    let make_upload = |sequence: i64, operation: Operation| Upload {
        epoch: grant.epoch.clone(),
        stream_id: stream.clone(),
        sequence,
        payload_version: PAYLOAD_VERSION,
        digest: digest(&serde_json::to_vec(&operation).unwrap()),
        operation,
    };

    // Case 1: Stored chunk count exceeds MAX_SNAPSHOT_CHUNKS.
    let too_many_chunks_id = uuid::Uuid::new_v4().to_string();
    let extra_chunks = MAX_SNAPSHOT_CHUNKS + 1;
    for index in 0..extra_chunks {
        cache
            .connection
            .execute(
                "INSERT INTO hub_chunks VALUES(?,?,?,?,?)",
                params![
                    grant.node_id,
                    stream,
                    too_many_chunks_id,
                    index,
                    b"a".as_slice()
                ],
            )
            .unwrap();
    }
    let err = cache
        .receive_upload(
            &grant.node_id,
            &make_upload(
                1,
                Operation::SnapshotCommit {
                    transfer_id: too_many_chunks_id,
                    chunks: u32::try_from(extra_chunks).unwrap(),
                    bytes: u64::try_from(extra_chunks).unwrap(),
                    digest: "0".repeat(64),
                    data: None,
                    base: None,
                    messages: None,
                    compression: None,
                },
            ),
            &Pricing::bundled(),
        )
        .unwrap_err();
    assert_eq!(err.to_string(), "Snapshot transfer exceeds chunk limit");

    // Case 2: Stored byte count exceeds MAX_SNAPSHOT_BYTES across <= MAX_SNAPSHOT_CHUNKS rows.
    let too_many_bytes_id = uuid::Uuid::new_v4().to_string();
    let half_plus_one = MAX_SNAPSHOT_BYTES / 2 + 1;
    for index in 0..2_i64 {
        cache
            .connection
            .execute(
                "INSERT INTO hub_chunks VALUES(?,?,?,?,zeroblob(?))",
                params![
                    grant.node_id,
                    stream,
                    too_many_bytes_id,
                    index,
                    half_plus_one
                ],
            )
            .unwrap();
    }
    let err = cache
        .receive_upload(
            &grant.node_id,
            &make_upload(
                1,
                Operation::SnapshotCommit {
                    transfer_id: too_many_bytes_id,
                    chunks: 2,
                    bytes: u64::try_from(half_plus_one * 2).unwrap(),
                    digest: "0".repeat(64),
                    data: None,
                    base: None,
                    messages: None,
                    compression: None,
                },
            ),
            &Pricing::bundled(),
        )
        .unwrap_err();
    assert_eq!(err.to_string(), "Snapshot transfer exceeds size limit");
}

#[test]
fn priced_appends_update_facts_incrementally_bit_exact_and_metadata_skips_facts_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    let mut hub = Cache::open(Some(&dir.path().join("hub.db"))).unwrap();
    hub.initialize_hub("hub-facts-inc").unwrap();
    let token = hub.create_pairing_token().unwrap();
    let grant = hub
        .pair_worker(&token, "Laptop", "1.6.0", &worker.stream_id().unwrap())
        .unwrap();

    let t0 = 1_790_326_800_000.0;
    let make_msg =
        |id: &str, cost: Option<f64>, model: Option<&str>, offset_ms: f64| crate::model::Message {
            cost_inputs: Vec::new(),
            cost_breakdown: None,
            id: id.into(),
            role: if cost.is_some() {
                crate::model::Role::Assistant
            } else {
                crate::model::Role::User
            },
            agent: Some("codex".into()),
            time_created: t0 + offset_ms,
            time_completed: Some(t0 + offset_ms + 500.0),
            mode: None,
            model: model.map(str::to_owned),
            provider: None,
            tokens: Some(crate::model::MessageTokens {
                input: Some(100.0),
                output: Some(50.0),
                ..Default::default()
            }),
            cost,
            cost_source: cost.map(|_| crate::model::CostSource::Recorded),
            parts: vec![crate::model::MessagePart::Text {
                text: id.into(),
                time_created: Some(t0 + offset_ms),
            }],
            subagent_id: None,
            nickname: None,
            automated: None,
        };

    let mut session = crate::storage::tests::source(dir.path(), "priced-inc");
    session.detail.messages = vec![make_msg("m0", Some(0.1), Some("gpt-5"), 0.0)];
    session.head.stats.message_count = 1;
    session.head.stats.total_cost = 0.1;
    session.detail.head = session.head.clone();

    let save_and_send = |worker: &mut WorkerStore,
                         hub: &mut Cache,
                         grant: &PairingGrant,
                         session: &crate::agents::ParsedSession| {
        let mut batch = ScanBatch {
            source_presence: None,
            sessions: vec![session.clone()],
            removed: Vec::new(),
            checkpoint: None,
            complete: true,
            completion: None,
            on_reject: None,
            pricing: None,
        };
        worker.save_batch("codex", &mut batch).unwrap();
        transfer(hub, worker, grant);
    };

    save_and_send(&mut worker, &mut hub, &grant, &session);

    // Forbid full facts rebuilds (DELETE on any aggregate table) during incremental appends.
    hub.connection
        .execute_batch(
            "CREATE TRIGGER forbid_del_model_cost BEFORE DELETE ON session_model_cost BEGIN SELECT RAISE(ABORT,'rebuilt model_cost'); END;
             CREATE TRIGGER forbid_del_cost_summary BEFORE DELETE ON session_cost_summary BEGIN SELECT RAISE(ABORT,'rebuilt cost_summary'); END;
             CREATE TRIGGER forbid_del_usage_bucket BEFORE DELETE ON session_usage_bucket BEGIN SELECT RAISE(ABORT,'rebuilt usage_bucket'); END;",
        )
        .unwrap();

    let hits_before =
        crate::storage::facts::INCREMENTAL_PRICED_FACTS_HITS.with(std::cell::Cell::get);

    // Interleave unpriced user turns and priced fractional turns across buckets & models.
    for (idx, (cost, model, offset)) in [
        (None, None, 1_000.0),
        (Some(0.2), Some("gpt-5"), 2_000.0),
        (Some(0.3), Some("gpt-5"), 3_000.0),
        (Some(0.07), Some("claude-4"), 900_000.0),
        (Some(0.13), Some("gpt-5"), 905_000.0),
    ]
    .into_iter()
    .enumerate()
    {
        session
            .detail
            .messages
            .push(make_msg(&format!("m{}", idx + 1), cost, model, offset));
        session.head.stats.message_count = session.detail.messages.len();
        session.head.stats.total_cost = session.detail.messages.iter().filter_map(|m| m.cost).sum();
        session.detail.head = session.head.clone();
        save_and_send(&mut worker, &mut hub, &grant, &session);
    }

    let hits_after =
        crate::storage::facts::INCREMENTAL_PRICED_FACTS_HITS.with(std::cell::Cell::get);
    assert_eq!(hits_after - hits_before, 4);

    // Metadata-only update must not touch any facts aggregate table at all.
    hub.connection
        .execute_batch(
            "CREATE TRIGGER forbid_upd_cost_summary BEFORE UPDATE ON session_cost_summary BEGIN SELECT RAISE(ABORT,'updated cost_summary'); END;",
        )
        .unwrap();
    session.head.title = "Metadata-only rename".into();
    session.detail.head = session.head.clone();
    save_and_send(&mut worker, &mut hub, &grant, &session);

    // Verify bit-for-bit parity against a fresh SQLite SUM() and full replace_from_db.
    let head = hub.snapshot().unwrap().remove(0);
    assert_eq!(head.title, "Metadata-only rename");
    let expected_total: f64 = hub
        .connection
        .query_row(
            "SELECT SUM(COALESCE(cost,0)) FROM messages WHERE session_id=?",
            [&head.reference.session_id],
            |r| r.get(0),
        )
        .unwrap();
    let inc_summary: (i64, i64, i64, f64) = hub
        .connection
        .query_row(
            "SELECT message_count,input_tokens,output_tokens,message_cost FROM session_cost_summary",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(inc_summary.0, 6);
    assert_eq!(inc_summary.1, 600);
    assert_eq!(inc_summary.2, 300);
    assert_eq!(inc_summary.3.to_bits(), expected_total.to_bits());

    let inc_models: Vec<(String, u64, u64)> = hub
        .connection
        .prepare("SELECT model,cost,cost_recorded FROM session_model_cost ORDER BY model")
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get::<_, f64>(1)?.to_bits(),
                r.get::<_, f64>(2)?.to_bits(),
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let inc_buckets: Vec<(i64, String, String, i64, i64, u64)> = hub
        .connection
        .prepare("SELECT bucket_start,model,cost_source,message_count,input_tokens,cost FROM session_usage_bucket ORDER BY bucket_start,model,cost_source")
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get::<_, f64>(5)?.to_bits(),
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();

    hub.connection
        .execute_batch(
            "DROP TRIGGER forbid_del_model_cost; DROP TRIGGER forbid_del_cost_summary; DROP TRIGGER forbid_del_usage_bucket; DROP TRIGGER forbid_upd_cost_summary;",
        )
        .unwrap();
    crate::storage::facts::replace_from_db(hub.connection(), &head.reference).unwrap();

    let full_models: Vec<(String, u64, u64)> = hub
        .connection
        .prepare("SELECT model,cost,cost_recorded FROM session_model_cost ORDER BY model")
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get::<_, f64>(1)?.to_bits(),
                r.get::<_, f64>(2)?.to_bits(),
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let full_buckets: Vec<(i64, String, String, i64, i64, u64)> = hub
        .connection
        .prepare("SELECT bucket_start,model,cost_source,message_count,input_tokens,cost FROM session_usage_bucket ORDER BY bucket_start,model,cost_source")
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get::<_, f64>(5)?.to_bits(),
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(inc_models, full_models);
    assert_eq!(inc_buckets, full_buckets);
}

#[test]
fn zstd_snapshot_zip_bomb_is_rejected_without_oom_and_batch_upload_is_atomic_and_idempotent() {
    use super::super::receive::MAX_SNAPSHOT_BYTES;

    let dir = tempfile::tempdir().unwrap();
    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    let mut hub = Cache::open(Some(&dir.path().join("hub.db"))).unwrap();
    hub.initialize_hub("hub-batch").unwrap();
    let token = hub.create_pairing_token().unwrap();
    let stream = worker.stream_id().unwrap();
    let grant = hub.pair_worker(&token, "Laptop", "1.6.0", &stream).unwrap();

    // 1. Zip bomb: tiny zstd payload expanding beyond MAX_SNAPSHOT_BYTES (64 MiB + 1 KiB).
    let mut bomb = Vec::new();
    {
        use std::io::Write;
        let mut enc = zstd::stream::write::Encoder::new(&mut bomb, 3).unwrap();
        let zeros = vec![b'0'; 1024 * 1024];
        for _ in 0..65 {
            enc.write_all(&zeros).unwrap();
        }
        enc.finish().unwrap();
    }
    assert!(bomb.len() < crate::sync::worker_store::CHUNK_BYTES);
    let bomb_op = Operation::SnapshotCommit {
        transfer_id: uuid::Uuid::new_v4().to_string(),
        chunks: 0,
        bytes: bomb.len() as u64,
        digest: digest(&bomb),
        data: Some(STANDARD.encode(&bomb)),
        base: None,
        messages: None,
        compression: Some(crate::sync::SnapshotCompression::Zstd),
    };
    let bomb_upload = Upload {
        epoch: grant.epoch.clone(),
        stream_id: stream.clone(),
        sequence: 1,
        payload_version: PAYLOAD_VERSION,
        digest: digest(&serde_json::to_vec(&bomb_op).unwrap()),
        operation: bomb_op,
    };
    let err = hub
        .receive_upload(&grant.node_id, &bomb_upload, &Pricing::bundled())
        .unwrap_err();
    assert_eq!(err.to_string(), "Snapshot transfer exceeds size limit");
    assert_eq!(MAX_SNAPSHOT_BYTES, 64 * 1024 * 1024);

    // 2. Batch upload: enqueue 5 sessions, send 3 in batch 1, retry overlapping [1..=5] after "dropped response".
    let sessions: Vec<_> = (0..5)
        .map(|i| crate::storage::tests::source(dir.path(), &format!("batch-{i}")))
        .collect();
    let mut scan = ScanBatch {
        source_presence: None,
        sessions,
        removed: Vec::new(),
        checkpoint: None,
        complete: true,
        completion: None,
        on_reject: None,
        pricing: None,
    };
    worker.save_batch("codex", &mut scan).unwrap();
    assert_eq!(worker.queue_status().unwrap().batches, 5);

    let all_raw = worker.next_upload_batch(10, 4 * 1024 * 1024).unwrap();
    assert_eq!(all_raw.len(), 5);
    let all_items: Vec<crate::sync::BatchUploadItem> = all_raw
        .iter()
        .map(|item| crate::sync::BatchUploadItem {
            sequence: item.sequence,
            payload_version: item.payload_version,
            digest: item.digest.clone(),
            operation: serde_json::from_str(item.operation_json.get()).unwrap(),
        })
        .collect();

    // Commit first 3 atomically.
    let (receipt1, changed1) = hub
        .receive_upload_batch(
            &grant.node_id,
            &grant.epoch,
            &stream,
            &all_items[..3],
            &Pricing::bundled(),
        )
        .unwrap();
    assert_eq!(receipt1.sequence, 3);
    assert_eq!(changed1.len(), 3);
    assert_eq!(hub.snapshot().unwrap().len(), 3);

    // Idempotent exact retry of [1..=3] returns same receipt and zero new changes.
    let (retry_receipt, retry_changed) = hub
        .receive_upload_batch(
            &grant.node_id,
            &grant.epoch,
            &stream,
            &all_items[..3],
            &Pricing::bundled(),
        )
        .unwrap();
    assert_eq!(retry_receipt.sequence, 3);
    assert_eq!(retry_receipt.digest, receipt1.digest);
    assert!(retry_changed.is_empty());

    // Overlapping retry [1..=5] skips already-confirmed [1..=3] after verifying seq 3 digest, applies [4..=5].
    let (receipt2, changed2) = hub
        .receive_upload_batch(
            &grant.node_id,
            &grant.epoch,
            &stream,
            &all_items,
            &Pricing::bundled(),
        )
        .unwrap();
    assert_eq!(receipt2.sequence, 5);
    assert_eq!(changed2.len(), 2);
    assert_eq!(hub.snapshot().unwrap().len(), 5);

    // Worker reconciles via HubHello confirmed_sequence + confirmed_digest in one step.
    assert!(
        worker
            .reconcile_confirmed(&stream, receipt2.sequence, Some(&receipt2.digest))
            .unwrap()
    );
    assert_eq!(worker.queue_status().unwrap().batches, 0);
    assert_eq!(worker.confirmed_sequence().unwrap(), 5);
}

#[test]
fn hub_defensively_strips_inline_images_from_legacy_worker_snapshots_and_deltas() {
    let dir = tempfile::tempdir().unwrap();
    let worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    let mut hub = Cache::open(Some(&dir.path().join("hub.db"))).unwrap();
    hub.initialize_hub("hub-legacy-img").unwrap();
    let token = hub.create_pairing_token().unwrap();
    let stream = worker.stream_id().unwrap();
    let grant = hub
        .pair_worker(&token, "OldWorker", "1.6.0", &stream)
        .unwrap();
    let pricing = Pricing::bundled();

    // Simulate an un-upgraded Worker uploading a raw CapturedSession containing inline base64 images.
    let mut session = crate::storage::tests::source(dir.path(), "legacy-worker-img");
    let big_b64 = format!("iVBORw0KGgo{}", "A".repeat(2048));
    let mut first = session.detail.messages[0].clone();
    first.parts.push(crate::model::MessagePart::Image {
        url: None,
        data: Some(big_b64.clone()),
        mime_type: Some("image/png".into()),
        time_created: Some(100.0),
    });
    first.parts.push(crate::model::MessagePart::Image {
        url: Some("https://tracker.invalid/pic.png".into()),
        data: None,
        mime_type: Some("image/png".into()),
        time_created: Some(101.0),
    });
    first.parts.push(crate::model::MessagePart::Text {
        text: format!("before data:image/png;base64,{big_b64} after"),
        time_created: Some(102.0),
    });
    session.detail.messages = vec![first];
    session.head.stats.message_count = 1;
    session.detail.head.stats.message_count = 1;

    let captured = crate::sync::CapturedSession::from_parsed(session.clone());
    let raw_bytes = serde_json::to_vec(&captured).unwrap();
    let base_digest = "worker-base-digest-1".to_owned();
    let op1 = Operation::SnapshotCommit {
        transfer_id: uuid::Uuid::new_v4().to_string(),
        chunks: 0,
        bytes: raw_bytes.len() as u64,
        digest: digest(&raw_bytes),
        data: Some(STANDARD.encode(&raw_bytes)),
        base: None,
        messages: Some(crate::sync::MessageState {
            count: 1,
            digest: base_digest.clone(),
        }),
        compression: None,
    };
    let upload1 = Upload {
        epoch: grant.epoch.clone(),
        stream_id: stream.clone(),
        sequence: 1,
        payload_version: PAYLOAD_VERSION,
        digest: digest(&serde_json::to_vec(&op1).unwrap()),
        operation: op1,
    };
    let receipt1 = hub
        .receive_upload(&grant.node_id, &upload1, &pricing)
        .unwrap();
    let stored_ref = receipt1.changed.unwrap();

    // Now simulate a legacy Worker sending a delta appending a message with nested tool images.
    let mut delta_session = session.clone();
    let mut appended = session.detail.messages[0].clone();
    appended.id = "m-delta".into();
    appended.parts = vec![crate::model::MessagePart::Tool {
        tool: "read_file".into(),
        call_id: Some("c-img".into()),
        state: Box::new(crate::model::ToolState {
            status: crate::model::ToolPartStatus::Completed,
            input: None,
            output: Some(serde_json::json!({
                "ImageContent": {"data": big_b64, "mimeType": "image/png"}
            })),
            error: None,
            metadata: Some(serde_json::json!({
                "display": {"images": [{"base64": "Z".repeat(256), "width": 100}]}
            })),
        }),
        time_created: Some(200.0),
        title: None,
    }];
    delta_session.detail.messages = vec![appended];
    delta_session.head.stats.message_count = 2;
    delta_session.detail.head.stats.message_count = 2;

    let delta_captured = crate::sync::CapturedSession::from_parsed(delta_session);
    let delta_bytes = serde_json::to_vec(&delta_captured).unwrap();
    let op2 = Operation::SnapshotCommit {
        transfer_id: uuid::Uuid::new_v4().to_string(),
        chunks: 0,
        bytes: delta_bytes.len() as u64,
        digest: digest(&delta_bytes),
        data: Some(STANDARD.encode(&delta_bytes)),
        base: Some(crate::sync::SnapshotBase {
            previous: crate::sync::MessageState {
                count: 1,
                digest: base_digest,
            },
            keep: 1,
        }),
        messages: Some(crate::sync::MessageState {
            count: 2,
            digest: "worker-base-digest-2".into(),
        }),
        compression: None,
    };
    let upload2 = Upload {
        epoch: grant.epoch.clone(),
        stream_id: stream.clone(),
        sequence: 2,
        payload_version: PAYLOAD_VERSION,
        digest: digest(&serde_json::to_vec(&op2).unwrap()),
        operation: op2,
    };
    hub.receive_upload(&grant.node_id, &upload2, &pricing)
        .unwrap();

    let head = hub.head(&stored_ref).unwrap().unwrap();
    let detail = hub.detail(head).unwrap().unwrap();
    assert_eq!(detail.messages.len(), 2);
    assert_eq!(
        detail.messages[0].parts[1],
        crate::model::MessagePart::Image {
            url: None,
            data: None,
            mime_type: Some("image/png".into()),
            time_created: Some(100.0),
        }
    );
    assert_eq!(
        detail.messages[0].parts[2],
        crate::model::MessagePart::Image {
            url: Some("https://tracker.invalid/pic.png".into()),
            data: None,
            mime_type: Some("image/png".into()),
            time_created: Some(101.0),
        }
    );
    assert_eq!(
        detail.messages[0].parts[3],
        crate::model::MessagePart::Text {
            text: "before [inline image omitted] after".into(),
            time_created: Some(102.0),
        }
    );
    let crate::model::MessagePart::Tool { state, .. } = &detail.messages[1].parts[0] else {
        panic!("expected tool part");
    };
    assert_eq!(
        state.output,
        Some(serde_json::json!({"ImageContent": {"mimeType": "image/png"}}))
    );
    assert_eq!(
        state.metadata,
        Some(serde_json::json!({"display": {"images": [{"width": 100}]}}))
    );
}
