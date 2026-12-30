use super::*;

#[test]
fn pairing_is_one_time_and_revocation_keeps_history() {
    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub-fixture").unwrap();
    let token = cache.create_pairing_token().unwrap();
    assert!(cache.pairing_status(&token).unwrap().is_none());
    let stream = uuid::Uuid::new_v4().to_string();
    let grant = cache
        .pair_worker(&token, "Laptop", "1.1.1", &stream)
        .unwrap();
    assert_eq!(
        cache.pairing_status(&token).unwrap().as_deref(),
        Some(grant.node_id.as_str())
    );
    assert!(
        cache
            .pair_worker(&token, "Other", "1.1.1", &stream)
            .is_err()
    );
    assert_eq!(
        cache.authenticate_worker(&grant.credential).unwrap(),
        grant.node_id
    );
    assert!(cache.authenticate_worker("wrong").is_err());
    cache
        .request_rescan(std::slice::from_ref(&grant.node_id), &[], "manual")
        .unwrap();
    cache.revoke_worker(&grant.node_id).unwrap();
    assert!(cache.authenticate_worker(&grant.credential).is_err());
    assert!(cache.nodes().unwrap()[0].revoked);
    assert_eq!(
        cache.rescan_tasks().unwrap()[0].status,
        crate::sync::RescanStatus::Cancelled
    );
    assert!(cache.initialize_hub("different-hub").is_err());
}

#[test]
fn refreshing_pairing_token_revokes_previous_ordinary_token_only() {
    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub-fixture").unwrap();
    let first = cache.create_pairing_token().unwrap();
    let untouched = cache.create_pairing_token().unwrap();
    let refreshed = cache.replace_pairing_token(&first).unwrap();
    assert_ne!(refreshed, first);

    let stream = uuid::Uuid::new_v4().to_string();
    assert!(cache.pair_worker(&first, "Old", "1.1.1", &stream).is_err());
    let grant = cache
        .pair_worker(&refreshed, "Fresh", "1.1.1", &stream)
        .unwrap();
    let replacement = cache.create_replacement_token(&grant.node_id).unwrap();

    // Ordinary refresh never revokes a node's replacement token.
    let _ = cache.replace_pairing_token(&replacement).unwrap();
    assert!(
        cache
            .pair_worker(
                &replacement,
                "Fresh",
                "1.1.1",
                &uuid::Uuid::new_v4().to_string()
            )
            .is_ok()
    );
    assert!(
        cache
            .pair_worker(
                &untouched,
                "Other",
                "1.1.1",
                &uuid::Uuid::new_v4().to_string()
            )
            .is_ok()
    );
}

#[test]
fn cloned_worker_instances_cannot_share_an_active_node() {
    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub").unwrap();
    let token = cache.create_pairing_token().unwrap();
    let grant = cache
        .pair_worker(&token, "node", "1.1.1", &uuid::Uuid::new_v4().to_string())
        .unwrap();
    let first = uuid::Uuid::new_v4().to_string();
    let second = uuid::Uuid::new_v4().to_string();
    cache.claim_worker_instance(&grant.node_id, &first).unwrap();
    cache.claim_worker_instance(&grant.node_id, &first).unwrap();
    assert!(
        cache
            .claim_worker_instance(&grant.node_id, &second)
            .unwrap_err()
            .to_string()
            .contains("WORKER_INSTANCE_CONFLICT")
    );
    cache
        .release_worker_instance(&grant.node_id, &second)
        .unwrap();
    assert!(
        cache
            .claim_worker_instance(&grant.node_id, &second)
            .is_err()
    );
    cache
        .release_worker_instance(&grant.node_id, &first)
        .unwrap();
    cache
        .claim_worker_instance(&grant.node_id, &second)
        .unwrap();
    cache
        .release_worker_instance(&grant.node_id, &first)
        .unwrap();
    assert!(cache.claim_worker_instance(&grant.node_id, &first).is_err());
    cache
        .release_worker_instance(&grant.node_id, &second)
        .unwrap();
    cache.claim_worker_instance(&grant.node_id, &first).unwrap();
    let expiry = &mut cache.worker_leases.get_mut(&grant.node_id).unwrap().1;
    *expiry = std::time::Instant::now() + std::time::Duration::from_secs(45);
    let before_renewal = std::time::Instant::now();
    let changes = cache.connection.total_changes();
    cache.claim_worker_instance(&grant.node_id, &first).unwrap();
    assert!(
        cache.worker_leases[&grant.node_id].1
            >= before_renewal + std::time::Duration::from_secs(60)
    );
    assert_eq!(cache.connection.total_changes(), changes);
    cache.worker_leases.get_mut(&grant.node_id).unwrap().1 = std::time::Instant::now();
    cache
        .claim_worker_instance(&grant.node_id, &second)
        .unwrap();
    assert!(cache.claim_worker_instance(&grant.node_id, &first).is_err());
}

#[test]
fn local_pairing_requires_bound_proof_and_preserves_existing_history() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = Cache::open(None).unwrap();
    let mut original = crate::storage::tests::source(dir.path(), "existing");
    let reference = original.head.reference.clone();
    let project = original.head.project_identity.clone();
    cache.publish(std::slice::from_mut(&mut original)).unwrap();
    cache.initialize_hub("hub").unwrap();
    cache.configure_local_worker("private-local-key").unwrap();
    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    let stream = worker.stream_id().unwrap();
    let token = cache.create_pairing_token().unwrap();
    let proof = crate::sync::local_worker_proof("private-local-key", "hub", &token, &stream);
    assert!(
        cache
            .pair_worker_with_origin(
                &token,
                "Local",
                "1.1.1",
                &stream,
                Some(("hub", "wrong-proof"))
            )
            .is_err()
    );
    let other_stream = uuid::Uuid::new_v4().to_string();
    assert!(
        cache
            .pair_worker_with_origin(
                &token,
                "Local",
                "1.1.1",
                &other_stream,
                Some(("hub", &proof))
            )
            .is_err()
    );
    let grant = cache
        .pair_worker_with_origin(&token, "Local", "1.1.1", &stream, Some(("hub", &proof)))
        .unwrap();
    assert_eq!(grant.node_id, "local");
    worker.bind("http://127.0.0.1/", &grant).unwrap();
    assert_eq!(worker.adopt_local_history(&cache, &grant).unwrap(), Some(1));
    assert_eq!(worker.queue_status().unwrap().batches, 0);
    assert_eq!(
        worker.baseline("codex").unwrap().sessions[0].head.reference,
        reference
    );
    original.head.title = "Updated locally".into();
    original.detail.head = original.head.clone();
    let mut batch = ScanBatch {
        source_presence: None,
        sessions: vec![original],
        removed: vec![],
        checkpoint: None,
        complete: true,
        completion: None,
        on_reject: None,
        pricing: None,
    };
    worker.save_batch("codex", &mut batch).unwrap();
    transfer(&mut cache, &mut worker, &grant);
    assert_eq!(cache.snapshot().unwrap().len(), 1);
    let head = cache.head(&reference).unwrap().unwrap();
    assert_eq!(head.title, "Updated locally");
    assert_eq!(head.project_identity, project);
    drop(worker);
    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    assert_eq!(worker.adopt_local_history(&cache, &grant).unwrap(), None);
    worker.save_batch("codex", &mut batch).unwrap();
    assert_eq!(worker.queue_status().unwrap().batches, 0);
    batch.sessions[0].head.title = "Changed after restart".into();
    worker.save_batch("codex", &mut batch).unwrap();
    let pending = worker.queue_status().unwrap().batches;
    assert!(pending > 0);
    assert_eq!(worker.adopt_local_history(&cache, &grant).unwrap(), None);
    assert_eq!(worker.queue_status().unwrap().batches, pending);
    transfer(&mut cache, &mut worker, &grant);
    assert_eq!(cache.snapshot().unwrap().len(), 1);
    assert_eq!(
        cache.head(&reference).unwrap().unwrap().title,
        "Changed after restart"
    );
    let token = cache.create_pairing_token().unwrap();
    let remote = cache
        .pair_worker(&token, "Remote", "1.1.1", &other_stream)
        .unwrap();
    assert_ne!(remote.node_id, "local");
    let mut stale = grant.clone();
    stale.epoch = "old-epoch".into();
    assert!(
        worker
            .adopt_local_history(&cache, &stale)
            .unwrap()
            .is_none()
    );
    cache.revoke_worker("local").unwrap();
    let token = cache.create_pairing_token().unwrap();
    let proof = crate::sync::local_worker_proof("private-local-key", "hub", &token, &other_stream);
    let repaired = cache
        .pair_worker_with_origin(
            &token,
            "Restored local",
            "1.1.1",
            &other_stream,
            Some(("hub", &proof)),
        )
        .unwrap();
    assert_eq!(repaired.node_id, "local");
    assert!(cache.authenticate_worker(&grant.credential).is_err());
    assert_eq!(
        cache.authenticate_worker(&repaired.credential).unwrap(),
        "local"
    );
    assert_eq!(cache.snapshot().unwrap().len(), 1);
}

#[test]
fn replacement_preserves_identity_history_and_name_and_revokes_old_credentials() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub").unwrap();
    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    let stream = worker.stream_id().unwrap();
    let token = cache.create_pairing_token().unwrap();
    let old = cache
        .pair_worker(&token, "Original", "1.1.1", &stream)
        .unwrap();
    worker
        .save_batch(
            "codex",
            &mut ScanBatch {
                source_presence: None,
                sessions: vec![crate::storage::tests::source(dir.path(), "retained")],
                removed: vec![],
                checkpoint: None,
                complete: true,
                completion: None,
                on_reject: None,
                pricing: None,
            },
        )
        .unwrap();
    transfer(&mut cache, &mut worker, &old);
    let reference = cache.snapshot().unwrap()[0].reference.clone();
    cache.rename_worker(&old.node_id, "Office").unwrap();
    let task = cache
        .request_rescan(std::slice::from_ref(&old.node_id), &[], "manual")
        .unwrap()
        .remove(0);
    cache
        .claim_worker_instance(&old.node_id, &uuid::Uuid::new_v4().to_string())
        .unwrap();
    let replaced_token = cache.create_replacement_token(&old.node_id).unwrap();
    let replacement = cache.create_replacement_token(&old.node_id).unwrap();
    assert!(
        cache
            .pair_worker(&replaced_token, "New", "1.1.1", &stream)
            .is_err()
    );
    assert!(cache.authenticate_worker(&old.credential).is_ok());
    let new = cache
        .pair_worker(&replacement, "New", "1.1.1", &stream)
        .unwrap();
    assert_eq!(new.node_id, old.node_id);
    assert_ne!(new.credential, old.credential);
    assert!(cache.authenticate_worker(&old.credential).is_err());
    assert_eq!(
        cache.authenticate_worker(&new.credential).unwrap(),
        old.node_id
    );
    assert_eq!(cache.nodes().unwrap().len(), 1);
    assert_eq!(cache.nodes().unwrap()[0].name, "Office");
    assert_eq!(cache.snapshot().unwrap()[0].reference, reference);
    assert!(
        cache
            .detail(cache.snapshot().unwrap()[0].clone())
            .unwrap()
            .is_some()
    );
    cache
        .claim_worker_instance(&new.node_id, &uuid::Uuid::new_v4().to_string())
        .unwrap();
    let tasks = cache.rescan_tasks().unwrap();
    assert!(
        tasks
            .iter()
            .any(|item| item.request.reason == "worker-replacement"
                && item.status == crate::sync::RescanStatus::Waiting)
    );
    assert!(
        tasks.iter().any(|item| item.request.id == task.id
            && item.status == crate::sync::RescanStatus::Superseded)
    );
    let revoked_token = cache.create_replacement_token(&new.node_id).unwrap();
    cache.revoke_worker(&new.node_id).unwrap();
    assert!(
        cache
            .pair_worker(&revoked_token, "New", "1.1.1", &stream)
            .is_err()
    );
    let restore = cache.create_replacement_token(&new.node_id).unwrap();
    assert_eq!(
        cache
            .pair_worker(&restore, "New", "1.1.1", &stream)
            .unwrap()
            .node_id,
        old.node_id
    );
    let ordinary = cache.create_pairing_token().unwrap();
    assert_ne!(
        cache
            .pair_worker(&ordinary, "Other", "1.1.1", &stream)
            .unwrap()
            .node_id,
        old.node_id
    );
}

#[test]
fn local_replacement_requires_installation_proof() {
    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub").unwrap();
    cache.configure_local_worker("local-key").unwrap();
    let stream = uuid::Uuid::new_v4().to_string();
    let token = cache.create_pairing_token().unwrap();
    let proof = crate::sync::local_worker_proof("local-key", "hub", &token, &stream);
    cache
        .pair_worker_with_origin(&token, "Local", "1.1.1", &stream, Some(("hub", &proof)))
        .unwrap();
    let token = cache.create_replacement_token("local").unwrap();
    assert!(
        cache
            .pair_worker(&token, "Impostor", "1.1.1", &stream)
            .is_err()
    );
    let proof = crate::sync::local_worker_proof("local-key", "hub", &token, &stream);
    assert_eq!(
        cache
            .pair_worker_with_origin(&token, "Local", "1.1.1", &stream, Some(("hub", &proof)))
            .unwrap()
            .node_id,
        "local"
    );
}

#[test]
fn adopted_history_is_incomplete_while_a_backfill_is_in_flight() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = Cache::open(None).unwrap();
    let mut session = crate::storage::tests::source(dir.path(), "existing");
    cache
        .apply_checkpoint(
            std::slice::from_mut(&mut session),
            &[],
            "codex",
            &None,
            true,
        )
        .unwrap();
    cache
        .apply_checkpoint(
            &mut [],
            &[],
            "codex",
            &Some(serde_json::json!({"offset": 1, "total": 2})),
            false,
        )
        .unwrap();
    cache.initialize_hub("hub").unwrap();
    cache.configure_local_worker("private-local-key").unwrap();
    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    let stream = worker.stream_id().unwrap();
    let token = cache.create_pairing_token().unwrap();
    let proof = crate::sync::local_worker_proof("private-local-key", "hub", &token, &stream);
    let grant = cache
        .pair_worker_with_origin(&token, "Local", "1.1.1", &stream, Some(("hub", &proof)))
        .unwrap();
    worker.bind("http://127.0.0.1/", &grant).unwrap();

    assert_eq!(worker.adopt_local_history(&cache, &grant).unwrap(), Some(1));

    assert!(!worker.collection_complete(&["codex".into()]).unwrap());
    assert!(worker.checkpoint("codex").unwrap().is_some());
}

#[test]
fn adopt_local_history_and_resume_local_worker_preserve_source_fingerprints() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = Cache::open(None).unwrap();
    let mut session = crate::storage::tests::source(dir.path(), "existing");
    let initial_checkpoint = serde_json::json!({
        "sourceState": {
            "version": 1,
            "sourceNodeId": "local",
            "historyComplete": true,
            "parserVersion": crate::agents::parser_version("codex"),
            "root": dir.path(),
        },
        "sourceStateDelta": {
            "reset": true,
            "fileUpserts": {"/path/a.jsonl": "fp-a"},
            "databaseUpserts": {"db-1": "fp-db-1"},
            "emptyAdds": ["/path/empty.jsonl"],
        }
    });
    cache
        .apply_checkpoint(
            std::slice::from_mut(&mut session),
            &[],
            "codex",
            &Some(initial_checkpoint),
            true,
        )
        .unwrap();
    cache.initialize_hub("hub").unwrap();
    cache.configure_local_worker("private-local-key").unwrap();

    let mut worker = WorkerStore::open(&dir.path().join("worker.db")).unwrap();
    let stream = worker.stream_id().unwrap();
    let token = cache.create_pairing_token().unwrap();
    let proof = crate::sync::local_worker_proof("private-local-key", "hub", &token, &stream);
    let grant = cache
        .pair_worker_with_origin(&token, "Local", "1.1.1", &stream, Some(("hub", &proof)))
        .unwrap();
    worker.bind("http://127.0.0.1/", &grant).unwrap();

    assert_eq!(worker.adopt_local_history(&cache, &grant).unwrap(), Some(1));
    let adopted = worker.baseline("codex").unwrap().fingerprints;
    assert_eq!(
        adopted.files.get("/path/a.jsonl").map(String::as_str),
        Some("fp-a")
    );
    assert_eq!(
        adopted.database_sessions.get("db-1").map(String::as_str),
        Some("fp-db-1")
    );
    assert!(adopted.empty_sources.contains("/path/empty.jsonl"));

    // Update a fingerprint on the worker and resume back into standalone Cache.
    let mut batch = crate::runtime::ScanBatch {
        source_presence: None,
        sessions: Vec::new(),
        removed: Vec::new(),
        checkpoint: Some(serde_json::json!({
            "sourceState": {
                "version": 1,
                "sourceNodeId": "local",
                "historyComplete": true,
                "parserVersion": crate::agents::parser_version("codex"),
                "root": dir.path(),
            },
            "sourceStateDelta": {
                "fileUpserts": {"/path/b.jsonl": "fp-b"},
                "emptyRemoves": ["/path/empty.jsonl"],
            }
        })),
        complete: true,
        completion: None,
        on_reject: None,
        pricing: None,
    };
    worker.save_batch("codex", &mut batch).unwrap();

    cache
        .connection()
        .execute(
            "DELETE FROM cache_meta WHERE key='local_worker_baseline'",
            [],
        )
        .unwrap();
    cache
        .resume_local_worker(&mut worker, "hub", &Pricing::bundled())
        .unwrap();

    let resumed = crate::storage::source_fingerprints::load(
        cache.connection(),
        "source_fingerprints",
        "agent_name",
        "codex",
    )
    .unwrap();
    assert_eq!(
        resumed.files.get("/path/a.jsonl").map(String::as_str),
        Some("fp-a")
    );
    assert_eq!(
        resumed.files.get("/path/b.jsonl").map(String::as_str),
        Some("fp-b")
    );
    assert_eq!(
        resumed.database_sessions.get("db-1").map(String::as_str),
        Some("fp-db-1")
    );
    assert!(!resumed.empty_sources.contains("/path/empty.jsonl"));
}

#[test]
fn remove_worker_only_deletes_revoked_empty_remote_nodes() {
    use crate::sync::NodeRemovalError;

    let dir = tempfile::tempdir().unwrap();
    let mut cache = Cache::open(None).unwrap();
    cache.initialize_hub("hub-fixture").unwrap();
    cache.configure_local_worker("local-key").unwrap();

    assert_eq!(
        cache
            .remove_worker("missing")
            .unwrap_err()
            .downcast_ref::<NodeRemovalError>(),
        Some(&NodeRemovalError::NotFound)
    );

    // Local source can never be removed even when revoked and empty.
    let local_stream = uuid::Uuid::new_v4().to_string();
    let local_token = cache.create_pairing_token().unwrap();
    let local_proof =
        crate::sync::local_worker_proof("local-key", "hub-fixture", &local_token, &local_stream);
    cache
        .pair_worker_with_origin(
            &local_token,
            "Local",
            "1.1.1",
            &local_stream,
            Some(("hub-fixture", &local_proof)),
        )
        .unwrap();
    cache.revoke_worker("local").unwrap();
    assert_eq!(
        cache
            .remove_worker("local")
            .unwrap_err()
            .downcast_ref::<NodeRemovalError>(),
        Some(&NodeRemovalError::LocalSource)
    );

    // A revoked node with archived sessions cannot be removed.
    let token_with_history = cache.create_pairing_token().unwrap();
    let with_history = cache
        .pair_worker(
            &token_with_history,
            "WithHistory",
            "1.1.1",
            &uuid::Uuid::new_v4().to_string(),
        )
        .unwrap();
    let mut session = crate::storage::tests::source(dir.path(), "archived-1");
    session.head.reference.source_node_id = with_history.node_id.clone();
    session.detail.head.reference.source_node_id = with_history.node_id.clone();
    cache.publish(std::slice::from_mut(&mut session)).unwrap();
    cache.revoke_worker(&with_history.node_id).unwrap();
    assert_eq!(
        cache
            .remove_worker(&with_history.node_id)
            .unwrap_err()
            .downcast_ref::<NodeRemovalError>(),
        Some(&NodeRemovalError::HasHistory)
    );

    // An active empty node must be revoked first, then can be removed cleanly.
    let token_empty = cache.create_pairing_token().unwrap();
    let empty = cache
        .pair_worker(
            &token_empty,
            "Empty",
            "1.1.1",
            &uuid::Uuid::new_v4().to_string(),
        )
        .unwrap();
    cache
        .request_rescan(std::slice::from_ref(&empty.node_id), &[], "manual")
        .unwrap();
    cache
        .set_source_ignored(&empty.node_id, "codex", true)
        .unwrap();
    assert_eq!(
        cache
            .remove_worker(&empty.node_id)
            .unwrap_err()
            .downcast_ref::<NodeRemovalError>(),
        Some(&NodeRemovalError::NotRevoked)
    );

    cache.revoke_worker(&empty.node_id).unwrap();
    cache.remove_worker(&empty.node_id).unwrap();

    // Removed node stays gone after hub re-initialization (deleted from hub_control.nodes too).
    cache.initialize_hub("hub-fixture").unwrap();
    assert!(!cache.nodes().unwrap().iter().any(|n| n.id == empty.node_id));
    assert!(
        !cache
            .rescan_tasks()
            .unwrap()
            .iter()
            .any(|t| t.node_id == empty.node_id)
    );
    assert!(cache.pairing_status(&token_empty).unwrap().is_none());
    assert!(
        cache
            .nodes()
            .unwrap()
            .iter()
            .any(|n| n.id == with_history.node_id)
    );
}
