use super::*;
use std::{fs, path::PathBuf};

fn run_local(
    sources: &[AgentSource],
    options: &ScanOptions,
    pricing: &Pricing,
    path: &Path,
) -> Result<SessionIndex> {
    run(sources, options, pricing, path, "local", |_, _| {})
}

fn fixture() -> (tempfile::TempDir, AgentSource, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("codex");
    fs::create_dir_all(root.join("sessions")).unwrap();
    write(&root, "first", "first body");
    let cache = temp.path().join("cache.db");
    (
        temp,
        AgentSource {
            antigravity_profiles: None,
            claude_roots: None,
            agent: "codex".into(),
            scan_path: root.join("sessions"),
            data_root: root,
        },
        cache,
    )
}
fn write(root: &Path, id: &str, text: &str) {
    let lines = [
        serde_json::json!({"type":"session_meta","timestamp":"2026-09-01T10:00:00Z","payload":{"id":id,"cwd":root.to_string_lossy()}}),
        serde_json::json!({"type":"response_item","timestamp":"2026-09-01T10:00:01Z","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":text}]}}),
    ];
    fs::write(
        root.join("sessions").join(format!("rollout-{id}.jsonl")),
        lines
            .iter()
            .map(|line| line.to_string())
            .collect::<Vec<_>>()
            .join("\n")
            + "\n",
    )
    .unwrap();
}
#[test]
fn warm_json_does_not_rewrite_messages_and_detects_add_modify_delete() {
    let (_temp, source, path) = fixture();
    let options = ScanOptions::default();
    let pricing = Pricing::bundled();
    let first = run_local(std::slice::from_ref(&source), &options, &pricing, &path).unwrap();
    let cache = Cache::open(Some(&path)).unwrap();
    cache.connection().execute_batch("CREATE TRIGGER reject_json_write BEFORE INSERT ON messages BEGIN SELECT RAISE(ABORT,'warm JSON rewrote messages'); END").unwrap();
    drop(cache);
    let warm = run_local(std::slice::from_ref(&source), &options, &pricing, &path).unwrap();
    assert_eq!(
        serde_json::to_value(warm).unwrap(),
        serde_json::to_value(&first).unwrap()
    );
    let cache = Cache::open(Some(&path)).unwrap();
    cache
        .connection()
        .execute_batch("DROP TRIGGER reject_json_write")
        .unwrap();
    drop(cache);
    write(&source.data_root, "first", "changed body");
    write(&source.data_root, "second", "new body");
    let changed = run_local(std::slice::from_ref(&source), &options, &pricing, &path).unwrap();
    assert_eq!(changed.sessions.len(), 2);
    assert!(
        changed
            .sessions
            .iter()
            .any(|head| head.title == "changed body")
    );
    fs::remove_file(source.scan_path.join("rollout-first.jsonl")).unwrap();
    let deleted = run_local(std::slice::from_ref(&source), &options, &pricing, &path).unwrap();
    assert_eq!(deleted.sessions.len(), 1);
    fs::remove_file(source.scan_path.join("rollout-second.jsonl")).unwrap();
    assert!(
        run_local(std::slice::from_ref(&source), &options, &pricing, &path,)
            .unwrap()
            .sessions
            .is_empty()
    );
}
#[test]
fn filtered_json_keeps_full_cache_and_failures_preserve_last_good_data() {
    let (_temp, source, path) = fixture();
    let pricing = Pricing::bundled();
    let options = ScanOptions {
        from: Some(1_900_000_000_000.0),
        ..Default::default()
    };
    assert!(
        run_local(std::slice::from_ref(&source), &options, &pricing, &path,)
            .unwrap()
            .sessions
            .is_empty()
    );
    assert_eq!(
        run_local(
            std::slice::from_ref(&source),
            &ScanOptions::default(),
            &pricing,
            &path,
        )
        .unwrap()
        .sessions
        .len(),
        1
    );
    fs::write(source.scan_path.join("rollout-first.jsonl"), "not json").unwrap();
    let failed = run_local(
        std::slice::from_ref(&source),
        &ScanOptions::default(),
        &pricing,
        &path,
    );
    if failed.is_err() {
        assert_eq!(
            Cache::open_read_only(&path)
                .unwrap()
                .snapshot()
                .unwrap()
                .len(),
            1
        );
    } else {
        panic!("invalid source must not replace last-known-good data");
    }
}

#[test]
fn price_changes_update_json_costs_without_invalidating_content_fingerprints() {
    let (temp, source, path) = fixture();
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(source.scan_path.join("rollout-first.jsonl"))
        .unwrap();
    for value in [
        serde_json::json!({"type":"turn_context","payload":{"model":"json-cost-model"}}),
        serde_json::json!({"type":"response_item","timestamp":"2026-09-01T10:00:02Z","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"unchanged response"}]}}),
        serde_json::json!({"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":1000000,"output_tokens":0},"total_token_usage":{"total_tokens":1000000,"input_tokens":1000000}}}}),
    ] {
        writeln!(file, "{value}").unwrap();
    }
    let options = ScanOptions::default();
    let first = run_local(
        std::slice::from_ref(&source),
        &options,
        &Pricing::bundled(),
        &path,
    )
    .unwrap();
    assert_eq!(first.sessions[0].stats.total_cost, 0.0);
    let mut cache = Cache::open(Some(&path)).unwrap();
    assert!(cache.reprice_batch(&Pricing::bundled()).unwrap().1);
    cache.connection().execute_batch("CREATE TRIGGER reject_json_reparse BEFORE INSERT ON messages BEGIN SELECT RAISE(ABORT,'price update reparsed history'); END").unwrap();
    let controller = crate::pricing::PricingController::load(temp.path());
    controller.stage_remote(&serde_json::json!({"openai":{"models":{"json-cost-model":{"cost":{"input":12,"output":8}}}}})).unwrap();
    controller.publish_pending().unwrap();
    let pricing = controller.snapshot().unwrap().pricing;
    let result = run_local(std::slice::from_ref(&source), &options, &pricing, &path).unwrap();
    assert_eq!(result.sessions[0].stats.total_cost, 12.0);
    let stable = run_local(std::slice::from_ref(&source), &options, &pricing, &path).unwrap();
    assert_eq!(stable.sessions[0].stats.total_cost, 12.0);
    // A later server using the original generation must still see the JSON run's changes.
    let (restored, complete) = cache.reprice_batch(&Pricing::bundled()).unwrap();
    assert!(complete);
    assert_eq!(restored, [stable.sessions[0].reference.clone()]);
    assert_eq!(
        cache.head(&restored[0]).unwrap().unwrap().stats.total_cost,
        0.0
    );
}
#[test]
fn sources_written_during_a_scan_are_output_and_scanned_again() {
    use std::{
        io::Write,
        sync::atomic::{AtomicBool, Ordering},
    };
    let (_temp, source, path) = fixture();
    let pricing = Pricing::bundled();
    let file = source.scan_path.join("rollout-first.jsonl");
    let stop = AtomicBool::new(false);
    let appended = std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            let mut appended = 0;
            while !stop.load(Ordering::Relaxed) {
                let line = serde_json::json!({"type":"response_item","timestamp":"2026-09-01T10:00:02Z","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":format!("more {appended}")}]}});
                let mut handle = fs::OpenOptions::new().append(true).open(&file).unwrap();
                writeln!(handle, "{line}").unwrap();
                appended += 1;
                std::thread::sleep(std::time::Duration::from_micros(200));
            }
            appended
        });
        let scans: Vec<_> = (0..5)
            .map(|_| {
                run_local(
                    std::slice::from_ref(&source),
                    &ScanOptions::default(),
                    &pricing,
                    &path,
                )
                .map(|_| ())
                .map_err(|error| error.to_string())
            })
            .collect();
        stop.store(true, Ordering::Relaxed);
        assert!(scans.iter().all(Result::is_ok), "{scans:?}");
        writer.join().unwrap()
    });
    let settled = run_local(
        std::slice::from_ref(&source),
        &ScanOptions::default(),
        &pricing,
        &path,
    )
    .unwrap();
    assert_eq!(settled.sessions[0].stats.message_count, 1 + appended);
}

#[test]
fn pi_subagent_replaces_legacy_session_id_in_warm_cache() {
    let (temp, mut source, cache) = fixture();
    source.agent = "pi".into();
    source.scan_path = temp.path().join("pi");
    let run = source.scan_path.join("parent/child/run-0");
    fs::create_dir_all(&run).unwrap();
    let scan = |id: &str| {
        let header = serde_json::json!({"type":"session","version":3,"id":id,"cwd":"/project","timestamp":1000});
        let message = serde_json::json!({"type":"message","id":"u","message":{"role":"user","content":"task"}});
        fs::write(run.join("session.jsonl"), format!("{header}\n{message}\n")).unwrap();
        run_local(
            std::slice::from_ref(&source),
            &ScanOptions::default(),
            &Pricing::bundled(),
            &cache,
        )
        .unwrap()
        .sessions
    };
    assert_eq!(scan("session")[0].reference.session_id, "session");
    let migrated = scan("unique-subagent-id");
    assert_eq!(migrated.len(), 1);
    assert_eq!(migrated[0].reference.session_id, "unique-subagent-id");
}
