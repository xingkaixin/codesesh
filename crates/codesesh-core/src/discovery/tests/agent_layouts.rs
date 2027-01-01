use super::*;

#[test]
fn qoder_cn_reads_claude_layout_from_its_override_and_reports_deleted_subagents() {
    let temporary = tempfile::tempdir().unwrap();
    let mut env = environment(temporary.path());
    let root = temporary.path().join("qcn");
    env.variables.insert(
        "QODERCN_CONFIG_DIR".into(),
        root.to_string_lossy().into_owned(),
    );
    assert_eq!(
        env.source("qoder").unwrap().scan_path,
        env.home.join(".qoder/projects")
    );
    let source = env.source("qoder-cn").unwrap();
    assert_eq!(source.scan_path, root.join("projects"));
    let id = "11111111-aaaa-4bbb-8ccc-000000000002";
    let session = source.scan_path.join(format!("-work-q/{id}.jsonl"));
    let child = source
        .scan_path
        .join(format!("-work-q/{id}/subagents/agent-a1.jsonl"));
    let write = |path: &Path, records: &[serde_json::Value]| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let lines: Vec<_> = records.iter().map(serde_json::Value::to_string).collect();
        std::fs::write(path, lines.join("\n")).unwrap();
    };
    write(
        &session,
        &[
            serde_json::json!({"type":"user","uuid":"u1","timestamp":"2026-09-27T09:00:00.000Z","cwd":"/work/q","sessionId":id,"message":{"role":"user","content":"Explain the cache"}}),
            serde_json::json!({"type":"assistant","uuid":"a1","timestamp":"2026-09-27T09:00:30.000Z","cwd":"/work/q","sessionId":id,"message":{"model":"glm-5","id":"m1","role":"assistant","content":[{"type":"tool_use","id":"call","name":"Task","input":{"description":"Inspect"}}],"usage":{"input_tokens":40,"cache_creation_input_tokens":0,"cache_read_input_tokens":300,"output_tokens":25}}}),
            serde_json::json!({"type":"user","uuid":"u2","timestamp":"2026-09-27T09:00:40.000Z","cwd":"/work/q","sessionId":id,"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"call","content":"Done"}]}}),
        ],
    );
    write(
        &child,
        &[
            serde_json::json!({"isSidechain":true,"type":"assistant","uuid":"a2","timestamp":"2026-09-27T09:00:20.000Z","cwd":"/work/q","sessionId":id,"message":{"model":"glm-5","id":"m2","role":"assistant","content":[{"type":"text","text":"Inspected"}],"usage":{"input_tokens":5,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":5}}}),
        ],
    );
    let db = temporary.path().join("cache.db");
    let mut scanner = AgentScanner::new(
        source.clone(),
        db.clone(),
        std::sync::Arc::new(Pricing::bundled()),
    );
    let mut batch = scanner.refresh(None).unwrap();
    let parent = batch
        .sessions
        .iter()
        .find(|s| s.head.reference.session_id == id)
        .unwrap();
    let reference = parent.head.reference.clone();
    assert_eq!(reference.agent_name, "qoder-cn");
    assert_eq!(parent.head.title, "Explain the cache");
    assert_eq!(parent.head.directory, "/work/q");
    assert_eq!(parent.head.stats.total_input_tokens, 340.0);
    assert_eq!(parent.head.stats.total_output_tokens, 25.0);
    let message = &parent.detail.messages[1];
    assert_eq!(message.agent.as_deref(), Some("qoder-cn"));
    let crate::model::MessagePart::Tool { state, .. } = &message.parts[0] else {
        panic!()
    };
    assert_eq!(state.status, crate::model::ToolPartStatus::Completed);
    let subagent = batch
        .sessions
        .iter()
        .find(|s| s.head.reference.session_id == "a1")
        .unwrap();
    assert_eq!(subagent.head.parent_reference.as_ref(), Some(&reference));
    assert_eq!(subagent.head.stats.total_output_tokens, 5.0);
    let removed = subagent.head.reference.clone();
    let mut cache = crate::storage::Cache::open(Some(&db)).unwrap();
    cache.publish(&mut batch.sessions).unwrap();
    batch.on_reject.take();
    std::fs::remove_file(&child).unwrap();
    let deleted = scanner.refresh(Some(&[child])).unwrap();
    assert_eq!(deleted.removed, [removed]);
}

#[test]
fn omp_reads_xdg_sessions_with_nested_subagents_and_reports_deleted_advisors() {
    let temporary = tempfile::tempdir().unwrap();
    let mut env = environment(temporary.path());
    let default = env.home.join(".omp/agent/sessions");
    let xdg = temporary.path().join("xdg");
    env.variables
        .insert("XDG_DATA_HOME".into(), xdg.to_string_lossy().into_owned());
    assert_eq!(env.source("omp").unwrap().scan_path, default);
    std::fs::create_dir_all(xdg.join("omp")).unwrap();
    let source = env.source("omp").unwrap();
    assert_eq!(source.scan_path, xdg.join("omp/sessions"));
    let mut windows = env.clone();
    windows.platform = "win32".into();
    assert_eq!(windows.source("omp").unwrap().scan_path, default);
    let stem = "2026-09-28T08-00-00-000Z_019a0000-0000-7000-8000-00000000000a";
    let project = source.scan_path.join("--work-omp--");
    let main = project.join(format!("{stem}.jsonl"));
    let artifacts = project.join(stem);
    let explore = artifacts.join("0-Explore.jsonl");
    let find = artifacts.join("0-Explore/0-Find.jsonl");
    let advisor = artifacts.join("__advisor.jsonl");
    let write = |path: &Path, records: &[serde_json::Value]| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let lines: Vec<_> = records.iter().map(serde_json::Value::to_string).collect();
        std::fs::write(path, lines.join("\n")).unwrap();
    };
    write(
        &main,
        &[
            serde_json::json!({"type":"title","v":1,"title":"Port the parser to omp","source":"auto"}),
            serde_json::json!({"type":"session","version":3,"id":"019a0000-0000-7000-8000-00000000000a","title":"Port the parser","timestamp":"2026-09-28T08:00:00.000Z","cwd":"/work/omp"}),
            serde_json::json!({"type":"message","id":"a1","parentId":null,"timestamp":"2026-09-28T08:00:01.000Z","message":{"role":"user","content":[{"type":"text","text":"Port the parser"}]}}),
            serde_json::json!({"type":"message","id":"a2","parentId":"a1","timestamp":"2026-09-28T08:00:05.000Z","message":{"role":"assistant","content":[{"type":"toolCall","id":"toolu_1","name":"task","arguments":{"agent":"explore"}}],"provider":"anthropic","model":"claude-opus-5-5","usage":{"input":100,"output":50,"cacheRead":1000,"cacheWrite":200,"totalTokens":1350,"cost":{"total":0}}}}),
            serde_json::json!({"type":"model_usage","id":"a3","parentId":"a2","timestamp":"2026-09-28T08:00:06.000Z","model":"claude-haiku-5","usage":{"input":20,"output":5,"cacheRead":0,"cacheWrite":0,"totalTokens":25}}),
            serde_json::json!({"type":"message","id":"a4","parentId":"a2","timestamp":"2026-09-28T08:00:50.000Z","message":{"role":"toolResult","toolCallId":"toolu_1","toolName":"task","content":[{"type":"text","text":"done"}],"isError":false}}),
            serde_json::json!({"type":"message","id":"a5","parentId":"a4","timestamp":"2026-09-28T08:01:00.000Z","message":{"role":"assistant","content":[{"type":"text","text":"ok"}],"provider":"anthropic","model":"claude-opus-5-5","usage":{"input":10,"output":5,"cacheRead":500,"cacheWrite":0,"totalTokens":515,"cost":{"total":0}}}}),
            serde_json::json!({"type":"title_change","id":"a6","parentId":"a5","timestamp":"2026-09-28T08:01:10.000Z","title":"Port the parser to omp","previousTitle":"Port the parser"}),
        ],
    );
    let child = |path: &Path, id: &str, parent: &Path, text: &str| {
        write(
            path,
            &[
                serde_json::json!({"type":"session","version":3,"id":id,"timestamp":"2026-09-28T08:00:10.000Z","cwd":"/work/omp","parentSession":parent}),
                serde_json::json!({"type":"message","id":"b1","parentId":null,"timestamp":"2026-09-28T08:00:11.000Z","message":{"role":"user","content":[{"type":"text","text":text}]}}),
            ],
        )
    };
    child(
        &explore,
        "019a0000-0000-7000-8000-00000000001a",
        &main,
        "Find the parser",
    );
    child(
        &find,
        "019a0000-0000-7000-8000-00000000002a",
        &explore,
        "Grep for parse",
    );
    child(
        &advisor,
        "019a0000-0000-7000-8000-00000000003a",
        &main,
        "Review the plan",
    );
    std::fs::create_dir_all(artifacts.join("btw-history")).unwrap();
    std::fs::write(artifacts.join("btw-history/1790582450000.json"), "{}").unwrap();
    let db = temporary.path().join("cache.db");
    let mut scanner = AgentScanner::new(
        source.clone(),
        db.clone(),
        std::sync::Arc::new(Pricing::bundled()),
    );
    let mut batch = scanner.refresh(None).unwrap();
    assert_eq!(batch.sessions.len(), 4);
    let session = |id: &str| {
        batch
            .sessions
            .iter()
            .find(|s| {
                s.head.reference.session_id == format!("019a0000-0000-7000-8000-00000000{id}")
            })
            .unwrap()
    };
    let parent = session("000a");
    assert_eq!(parent.head.reference.agent_name, "omp");
    assert_eq!(parent.head.title, "Port the parser to omp");
    assert_eq!(parent.head.parent_reference, None);
    assert_eq!(parent.head.stats.total_input_tokens, 1810.0);
    assert_eq!(parent.head.stats.total_output_tokens, 55.0);
    let message = &parent.detail.messages[1];
    assert_eq!(message.agent.as_deref(), Some("omp"));
    let crate::model::MessagePart::Tool { state, .. } = &message.parts[0] else {
        panic!()
    };
    assert_eq!(state.status, crate::model::ToolPartStatus::Completed);
    let reference = |id: &str| Some(session(id).head.reference.clone());
    assert_eq!(session("001a").head.parent_reference, reference("000a"));
    assert_eq!(session("002a").head.parent_reference, reference("001a"));
    assert_eq!(session("003a").head.parent_reference, reference("000a"));
    let removed = session("003a").head.reference.clone();
    let mut cache = crate::storage::Cache::open(Some(&db)).unwrap();
    cache.publish(&mut batch.sessions).unwrap();
    batch.on_reject.take();
    std::fs::remove_file(&advisor).unwrap();
    let deleted = scanner.refresh(Some(&[advisor])).unwrap();
    assert_eq!(deleted.removed, [removed]);
}

#[test]
fn claude_workflow_agents_are_nested_under_their_session() {
    let temporary = tempfile::tempdir().unwrap();
    let source = AgentSource {
        antigravity_profiles: None,
        claude_roots: None,
        agent: "claudecode".into(),
        data_root: temporary.path().to_owned(),
        scan_path: temporary.path().join("projects"),
    };
    let run = source
        .scan_path
        .join("project/parent/subagents/workflows/wf_run");
    std::fs::create_dir_all(&run).unwrap();
    let user = |text: &str| {
        serde_json::json!({"type":"user","message":{"role":"user","content":text}}).to_string()
    };
    std::fs::write(
        source.scan_path.join("project/parent.jsonl"),
        user("Parent"),
    )
    .unwrap();
    std::fs::write(run.join("agent-worker.jsonl"), user("Workflow step")).unwrap();
    std::fs::write(
        run.join("journal.jsonl"),
        serde_json::json!({"type":"started","key":"step","agentId":"worker"}).to_string(),
    )
    .unwrap();
    let pricing = std::sync::Arc::new(Pricing::bundled());
    let full = scan_source(&source, &pricing).unwrap().sessions;
    let mut scanner = AgentScanner::new(source, temporary.path().join("cache.db"), pricing);
    let mut paged = scanner.refresh(None).unwrap();
    for sessions in [&full, &paged.sessions] {
        let mut nested: Vec<_> = sessions
            .iter()
            .map(|s| {
                (
                    s.head.reference.session_id.as_str(),
                    s.head
                        .parent_reference
                        .as_ref()
                        .map(|r| r.session_id.as_str()),
                )
            })
            .collect();
        nested.sort();
        assert_eq!(nested, [("parent", None), ("worker", Some("parent"))]);
    }
    paged.on_reject.take();
}

fn write_claude_transcript(path: &Path, records: &[serde_json::Value]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let lines: Vec<_> = records.iter().map(serde_json::Value::to_string).collect();
    std::fs::write(path, format!("{}\n", lines.join("\n"))).unwrap();
}

fn claude_user_record(id: &str, text: &str) -> serde_json::Value {
    serde_json::json!({
        "type": "user",
        "uuid": format!("{id}-u1"),
        "timestamp": "2026-10-01T00:00:00.000Z",
        "cwd": "/work/claude",
        "sessionId": id,
        "message": { "role": "user", "content": text }
    })
}

#[test]
fn claude_config_env_overrides_isolate_and_normalize_projects_roots() {
    let temporary = tempfile::tempdir().unwrap();
    let mut env = environment(temporary.path());
    env.platform = "darwin".into();

    // Populate default locations so we can prove env overrides stay isolated.
    write_claude_transcript(
        &env.home.join(".claude/projects/p/default.jsonl"),
        &[claude_user_record("default", "Default root")],
    );
    write_claude_transcript(
        &env.home.join(".claude-work/projects/p/sibling.jsonl"),
        &[claude_user_record("sibling", "Sibling root")],
    );
    write_claude_transcript(
        &env.home.join(".config/claude/projects/p/xdg.jsonl"),
        &[claude_user_record("xdg", "XDG root")],
    );
    write_claude_transcript(
        &env.home.join(
            "Library/Application Support/Claude/local-agent-mode-sessions/acc/org/local_d1/.claude/projects/p/desk.jsonl",
        ),
        &[claude_user_record("desk", "Desktop root")],
    );

    // 1. CLAUDE_CONFIG_DIR ending in `/projects` uses it directly without `projects/projects`.
    env.variables
        .insert("CLAUDE_CONFIG_DIR".into(), "~/isolated/projects".into());
    let single = env.source("claudecode").unwrap();
    let isolated_projects = env.home.join("isolated/projects");
    assert_eq!(single.scan_path, isolated_projects);
    assert_eq!(
        single.scan_roots().unwrap(),
        vec![isolated_projects.clone()]
    );
    write_claude_transcript(
        &isolated_projects.join("p/only.jsonl"),
        &[claude_user_record("only", "Isolated only")],
    );
    let pricing = Pricing::bundled();
    let scanned = scan_source(&single, &pricing).unwrap();
    assert_eq!(
        scanned
            .sessions
            .iter()
            .map(|s| s.head.reference.session_id.as_str())
            .collect::<Vec<_>>(),
        vec!["only"]
    );

    // 2. CLAUDE_CONFIG_DIRS supports multiple paths (~, relative, and trailing `/projects`).
    env.variables.remove("CLAUDE_CONFIG_DIR");
    let abs_dir = temporary.path().join("abs-claude");
    let joined = std::env::join_paths([
        std::path::PathBuf::from("~/multi-a"),
        std::path::PathBuf::from("rel-b/projects"),
        abs_dir.clone(),
    ])
    .unwrap()
    .into_string()
    .unwrap();
    env.variables.insert("CLAUDE_CONFIG_DIRS".into(), joined);

    let multi = env.source("claudecode").unwrap();
    let root_a = env.home.join("multi-a/projects");
    let root_b = env.cwd.join("rel-b/projects");
    let root_c = abs_dir.join("projects");
    assert_eq!(
        multi.scan_roots().unwrap(),
        vec![root_a.clone(), root_b.clone(), root_c.clone()]
    );
    let watch = multi.watch_roots();
    for root in [&root_a, &root_b, &root_c] {
        assert!(watch.contains(&crate::runtime::WatchRoot::recursive(root.clone())));
    }
    assert!(!watch.iter().any(|w| {
        w.path
            .to_string_lossy()
            .contains("local-agent-mode-sessions")
    }));

    write_claude_transcript(
        &root_a.join("p/s-a.jsonl"),
        &[claude_user_record("s-a", "Multi A")],
    );
    write_claude_transcript(
        &root_b.join("p/s-b.jsonl"),
        &[claude_user_record("s-b", "Multi B")],
    );
    write_claude_transcript(
        &root_c.join("p/s-c.jsonl"),
        &[claude_user_record("s-c", "Multi C")],
    );

    let db = temporary.path().join("cache.db");
    let index = json_scan::run(
        std::slice::from_ref(&multi),
        &ScanOptions::default(),
        &pricing,
        &db,
        "local",
        |_, _| {},
    )
    .unwrap();
    let mut ids: Vec<_> = index
        .sessions
        .iter()
        .map(|s| s.reference.session_id.as_str())
        .collect();
    ids.sort();
    assert_eq!(ids, vec!["s-a", "s-b", "s-c"]);

    // Changing an extra root while keeping scan_path identical must invalidate cached inventory.
    let abs_dir_2 = temporary.path().join("abs-claude-2");
    let root_d = abs_dir_2.join("projects");
    write_claude_transcript(
        &root_d.join("p/s-d.jsonl"),
        &[claude_user_record("s-d", "Multi D")],
    );
    let updated_dirs = std::env::join_paths([std::path::PathBuf::from("~/multi-a"), abs_dir_2])
        .unwrap()
        .into_string()
        .unwrap();
    env.variables
        .insert("CLAUDE_CONFIG_DIRS".into(), updated_dirs);
    let multi_updated = env.source("claudecode").unwrap();
    let index_updated = json_scan::run(
        std::slice::from_ref(&multi_updated),
        &ScanOptions::default(),
        &pricing,
        &db,
        "local",
        |_, _| {},
    )
    .unwrap();
    let mut updated_ids: Vec<_> = index_updated
        .sessions
        .iter()
        .map(|s| s.reference.session_id.as_str())
        .collect();
    updated_ids.sort();
    assert_eq!(updated_ids, vec!["s-a", "s-d"]);
}

#[test]
fn claude_default_multi_root_discovers_siblings_xdg_and_desktop_sidecar_titles() {
    let temporary = tempfile::tempdir().unwrap();
    let mut env = environment(temporary.path());
    env.platform = "darwin".into();
    // Relative XDG_CONFIG_HOME must be ignored in favor of ~/.config/claude/projects.
    env.variables
        .insert("XDG_CONFIG_HOME".into(), "relative/ignored".into());

    let primary_path = env.home.join(".claude/projects/p/primary.jsonl");
    let sibling_work_path = env.home.join(".claude-work/projects/p/work.jsonl");
    let sibling_alpha_path = env.home.join(".claude-alpha/projects/p/alpha.jsonl");
    let xdg_path = env.home.join(".config/claude/projects/p/xdg.jsonl");
    let desktop_base = env
        .home
        .join("Library/Application Support/Claude/local-agent-mode-sessions");
    let desktop_org = desktop_base.join("acc-1/org-1");
    let desktop_s1 = desktop_org.join("local_s1/.claude/projects/-tmp-app/cli-1.jsonl");
    let desktop_s1_other = desktop_org.join("local_s1/.claude/projects/-tmp-app/cli-other.jsonl");
    let desktop_s1_sidecar = desktop_org.join("local_s1.json");
    let desktop_s2 = desktop_org.join("local_s2/.claude/projects/-tmp-app/cli-2.jsonl");
    let desktop_s2_sidecar = desktop_org.join("local_s2.json");

    write_claude_transcript(
        &primary_path,
        &[claude_user_record("primary", "Primary prompt")],
    );
    write_claude_transcript(
        &sibling_work_path,
        &[claude_user_record("work", "Work prompt")],
    );
    write_claude_transcript(
        &sibling_alpha_path,
        &[claude_user_record("alpha", "Alpha prompt")],
    );
    // Non-directory `.claude*` entry in home must be skipped.
    std::fs::write(env.home.join(".claude-lock"), "not a dir").unwrap();
    write_claude_transcript(&xdg_path, &[claude_user_record("xdg", "XDG prompt")]);
    write_claude_transcript(
        &desktop_s1,
        &[claude_user_record("cli-1", "Prompt fallback 1")],
    );
    write_claude_transcript(
        &desktop_s1_other,
        &[claude_user_record("cli-other", "Other CLI prompt")],
    );
    std::fs::write(
        &desktop_s1_sidecar,
        serde_json::json!({
            "sessionId": "local_s1",
            "cliSessionId": "cli-1",
            "title": "Cowork Sidecar Title"
        })
        .to_string(),
    )
    .unwrap();
    write_claude_transcript(
        &desktop_s2,
        &[
            claude_user_record("cli-2", "Prompt fallback 2"),
            serde_json::json!({"type": "custom-title", "customTitle": "Explicit Custom Title", "sessionId": "cli-2"}),
        ],
    );
    std::fs::write(
        &desktop_s2_sidecar,
        serde_json::json!({
            "sessionId": "local_s2",
            "cliSessionId": "cli-2",
            "title": "Overridden Sidecar Title"
        })
        .to_string(),
    )
    .unwrap();
    // Unrelated Desktop subdirs and journal.jsonl files must be ignored.
    write_claude_transcript(
        &desktop_org.join("local_s1/outputs/unrelated.jsonl"),
        &[claude_user_record("unrelated", "Should not be walked")],
    );
    write_claude_transcript(
        &desktop_org.join("local_s1/.claude/projects/-tmp-app/journal.jsonl"),
        &[claude_user_record("journal", "Project journal")],
    );
    write_claude_transcript(
        &desktop_org.join("local_s1/.claude/projects/-tmp-app/cli-1/subagents/journal.jsonl"),
        &[claude_user_record("sub-journal", "Subagent journal")],
    );

    let source = env.source("claudecode").unwrap();
    assert_eq!(
        source.scan_roots().unwrap(),
        vec![
            env.home.join(".claude/projects"),
            env.home.join(".claude-alpha/projects"),
            env.home.join(".claude-work/projects"),
            env.home.join(".config/claude/projects"),
            desktop_org.join("local_s1/.claude/projects"),
            desktop_org.join("local_s2/.claude/projects"),
        ]
    );

    let watch = source.watch_roots();
    assert!(watch.contains(&crate::runtime::WatchRoot::shallow(desktop_base.clone())));
    assert!(watch.contains(&crate::runtime::WatchRoot::shallow(desktop_org.clone())));
    assert!(watch.contains(&crate::runtime::WatchRoot::recursive(
        desktop_org.join("local_s1/.claude/projects")
    )));
    assert!(
        !watch
            .iter()
            .any(|w| w.path.starts_with(desktop_org.join("local_s1/outputs")))
    );

    // Non-macOS platform must not include macOS Desktop sessions.
    let mut linux_env = env.clone();
    linux_env.platform = "linux".into();
    let linux_roots = linux_env
        .source("claudecode")
        .unwrap()
        .scan_roots()
        .unwrap();
    assert!(!linux_roots.iter().any(|r| r.starts_with(&desktop_base)));

    // Absolute XDG_CONFIG_HOME overrides ~/.config/claude/projects.
    let mut custom_xdg_env = env.clone();
    let custom_xdg = temporary.path().join("custom-xdg");
    custom_xdg_env.variables.insert(
        "XDG_CONFIG_HOME".into(),
        custom_xdg.to_string_lossy().into_owned(),
    );
    let custom_xdg_roots = custom_xdg_env
        .source("claudecode")
        .unwrap()
        .scan_roots()
        .unwrap();
    assert!(custom_xdg_roots.contains(&custom_xdg.join("claude/projects")));
    assert!(!custom_xdg_roots.contains(&env.home.join(".config/claude/projects")));

    // Backfill + incremental live updates across all roots and sidecar edits.
    let db = temporary.path().join("cache.db");
    let pricing = std::sync::Arc::new(Pricing::bundled());
    let mut cache = crate::storage::Cache::open(Some(&db)).unwrap();
    let mut scanner = AgentScanner::new(source.clone(), db.clone(), pricing.clone());
    let commit = |cache: &mut crate::storage::Cache, batch: &mut crate::runtime::ScanBatch| {
        cache
            .apply_checkpoint(
                &mut batch.sessions,
                &batch.removed,
                "claudecode",
                &batch.checkpoint,
                batch.complete,
            )
            .unwrap();
        batch.on_reject.take();
    };

    let mut initial = scanner.refresh(None).unwrap();
    assert!(initial.complete);
    let titles: std::collections::BTreeMap<String, String> = initial
        .sessions
        .iter()
        .map(|s| (s.head.reference.session_id.clone(), s.head.title.clone()))
        .collect();
    assert_eq!(
        titles,
        std::collections::BTreeMap::from([
            ("alpha".to_owned(), "Alpha prompt".to_owned()),
            ("cli-1".to_owned(), "Cowork Sidecar Title".to_owned()),
            ("cli-2".to_owned(), "Explicit Custom Title".to_owned()),
            ("cli-other".to_owned(), "Other CLI prompt".to_owned()),
            ("primary".to_owned(), "Primary prompt".to_owned()),
            ("work".to_owned(), "Work prompt".to_owned()),
            ("xdg".to_owned(), "XDG prompt".to_owned()),
        ])
    );
    commit(&mut cache, &mut initial);

    // Targeted live update in sibling root refreshes only that session.
    write_claude_transcript(
        &sibling_work_path,
        &[claude_user_record("work", "Work updated")],
    );
    let mut work_update = scanner
        .refresh(Some(std::slice::from_ref(&sibling_work_path)))
        .unwrap();
    assert_eq!(work_update.sessions.len(), 1);
    assert_eq!(work_update.sessions[0].head.reference.session_id, "work");
    assert_eq!(work_update.sessions[0].head.title, "Work updated");
    commit(&mut cache, &mut work_update);

    // Updating the Desktop sidecar JSON refreshes only the matching Desktop session's title.
    std::fs::write(
        &desktop_s1_sidecar,
        serde_json::json!({
            "sessionId": "local_s1",
            "cliSessionId": "cli-1",
            "title": "Renamed Cowork Title"
        })
        .to_string(),
    )
    .unwrap();
    let mut sidecar_update = scanner
        .refresh(Some(std::slice::from_ref(&desktop_s1_sidecar)))
        .unwrap();
    assert_eq!(sidecar_update.sessions.len(), 1);
    assert_eq!(
        sidecar_update.sessions[0].head.reference.session_id,
        "cli-1"
    );
    assert_eq!(
        sidecar_update.sessions[0].head.title,
        "Renamed Cowork Title"
    );
    commit(&mut cache, &mut sidecar_update);

    // Warm restart parses nothing across all roots.
    let mut warm_scanner = AgentScanner::new(source.clone(), db.clone(), pricing.clone());
    let mut warm = warm_scanner.refresh(None).unwrap();
    assert!(warm.sessions.is_empty());
    assert!(warm.removed.is_empty());
    commit(&mut cache, &mut warm);

    // Deleting a Desktop session transcript removes only that session.
    std::fs::remove_file(&desktop_s2).unwrap();
    let mut deleted = warm_scanner
        .refresh(Some(std::slice::from_ref(&desktop_s2)))
        .unwrap();
    assert_eq!(deleted.removed.len(), 1);
    assert_eq!(deleted.removed[0].session_id, "cli-2");
    commit(&mut cache, &mut deleted);
    assert_eq!(cache.snapshot().unwrap().len(), 6);
}

#[test]
fn droid_discovers_factory_projects_alongside_and_without_sessions() {
    let temp = tempfile::tempdir().unwrap();
    let env = environment(temp.path());
    let source = env.source("droid").unwrap();
    let sessions_root = source.data_root.join("sessions");
    let projects_root = source.data_root.join("projects");
    assert_eq!(
        source.scan_roots().unwrap(),
        vec![sessions_root.clone(), projects_root.clone()]
    );
    let watch_roots = source.watch_roots();
    assert!(watch_roots.contains(&crate::runtime::WatchRoot::recursive(sessions_root.clone())));
    assert!(watch_roots.contains(&crate::runtime::WatchRoot::recursive(projects_root.clone())));
    assert!(watch_roots.contains(&crate::runtime::WatchRoot::recursive(
        source.data_root.join("settings.json")
    )));

    let write_droid = |path: &Path, records: &[serde_json::Value]| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let lines: Vec<_> = records.iter().map(serde_json::Value::to_string).collect();
        std::fs::write(path, lines.join("\n") + "\n").unwrap();
    };

    // Only ~/.factory/projects exists (sessions does not exist).
    let project_id = "d0000000-0000-4000-8000-00000000003a";
    let project_file = projects_root.join(format!("-tmp-proj/{project_id}.jsonl"));
    write_droid(
        &project_file,
        &[
            serde_json::json!({"type":"session_start","id":project_id,"workingDirectory":"/tmp/proj"}),
            serde_json::json!({"type":"message","id":"p1","timestamp":"2026-12-20T08:00:00.000Z","message":{"role":"user","content":"From projects"}}),
        ],
    );
    assert!(source.is_present().unwrap());
    let inv = super::super::backfill::inventory(&source).unwrap();
    assert_eq!(inv.len(), 1);
    assert_eq!(inv[0].path.as_deref(), Some(project_file.as_path()));

    let cache_path = temp.path().join("cache.db");
    let mut cache = crate::storage::Cache::open(Some(&cache_path)).unwrap();
    let pricing = std::sync::Arc::new(Pricing::bundled());
    let mut scanner = AgentScanner::new(source.clone(), cache_path, pricing.clone());
    let mut initial = scanner.refresh(None).unwrap();
    assert_eq!(initial.sessions.len(), 1);
    assert_eq!(initial.sessions[0].head.reference.session_id, project_id);
    assert_eq!(initial.sessions[0].head.directory, "/tmp/proj");
    cache
        .apply_checkpoint(
            &mut initial.sessions,
            &initial.removed,
            "droid",
            &initial.checkpoint,
            initial.complete,
        )
        .unwrap();
    initial.on_reject.take();

    // Add a session under ~/.factory/sessions as well; both roots are discovered without duplicates.
    let session_id = "d0000000-0000-4000-8000-00000000003b";
    let session_file = sessions_root.join(format!("-tmp-sess/{session_id}.jsonl"));
    write_droid(
        &session_file,
        &[
            serde_json::json!({"type":"session_start","id":session_id,"cwd":"/tmp/sess"}),
            serde_json::json!({"type":"message","id":"s1","timestamp":"2026-12-20T09:00:00.000Z","message":{"role":"user","content":"From sessions"}}),
        ],
    );
    let inv = super::super::backfill::inventory(&source).unwrap();
    assert_eq!(inv.len(), 2);

    let mut added = scanner
        .refresh(Some(std::slice::from_ref(&session_file)))
        .unwrap();
    assert_eq!(added.sessions.len(), 1);
    assert_eq!(added.sessions[0].head.reference.session_id, session_id);
    cache
        .apply_checkpoint(
            &mut added.sessions,
            &added.removed,
            "droid",
            &added.checkpoint,
            added.complete,
        )
        .unwrap();
    added.on_reject.take();

    // json_scan discovers both sessions across sessions/ and projects/.
    let json_db = temp.path().join("json.db");
    let index = json_scan::run(
        std::slice::from_ref(&source),
        &ScanOptions::default(),
        &pricing,
        &json_db,
        crate::model::LOCAL_SOURCE_NODE_ID,
        |_, _| {},
    )
    .unwrap();
    let mut ids: Vec<_> = index
        .sessions
        .iter()
        .map(|head| head.reference.session_id.as_str())
        .collect();
    ids.sort();
    assert_eq!(ids, vec![project_id, session_id]);

    // Deleting the file under projects/ while projects/ still exists confirms deletion
    // even if sessions/ is removed.
    std::fs::remove_dir_all(&sessions_root).unwrap();
    std::fs::remove_file(&project_file).unwrap();
    let deleted = scanner.refresh(Some(&[project_file])).unwrap();
    let mut removed_ids: Vec<_> = deleted
        .removed
        .iter()
        .map(|r| r.session_id.as_str())
        .collect();
    removed_ids.sort();
    assert_eq!(removed_ids, vec![project_id, session_id]);
}
