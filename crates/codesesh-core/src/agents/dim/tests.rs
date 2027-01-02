use super::*;
use crate::discovery::{AgentScanner, PathEnvironment};
use rusqlite::Connection;
use serde_json::json;
use std::sync::Arc;

fn create_dim_db(path: &Path) -> Connection {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let db = Connection::open(path).unwrap();
    db.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE providers (
             provider_id TEXT NOT NULL PRIMARY KEY,
             version INTEGER NOT NULL,
             record TEXT NOT NULL
         );
         CREATE TABLE agent_sessions (
             session_id TEXT NOT NULL PRIMARY KEY,
             config TEXT NOT NULL,
             created_at_ms INTEGER NOT NULL,
             leader_session_id TEXT,
             origin TEXT NOT NULL DEFAULT 'client'
         );
         CREATE TABLE session_metadata (
             session_id TEXT NOT NULL PRIMARY KEY,
             revision INTEGER NOT NULL,
             title TEXT,
             title_source TEXT
         );
         CREATE TABLE session_catalog (
             session_id TEXT NOT NULL PRIMARY KEY,
             updated_at_ms INTEGER NOT NULL,
             preview TEXT,
             cwd TEXT NOT NULL
         );
         CREATE TABLE timeline_branches (
             session_id TEXT NOT NULL,
             branch_id TEXT NOT NULL,
             info TEXT NOT NULL,
             sequence INTEGER NOT NULL,
             PRIMARY KEY (session_id, branch_id)
         );
         CREATE TABLE timeline_events (
             session_id TEXT NOT NULL,
             branch_id TEXT NOT NULL,
             sequence INTEGER NOT NULL,
             last_sequence INTEGER NOT NULL,
             batch_end INTEGER NOT NULL,
             kind TEXT NOT NULL,
             body TEXT NOT NULL,
             has_user INTEGER NOT NULL DEFAULT 0,
             PRIMARY KEY (session_id, branch_id, sequence)
         );",
    )
    .unwrap();
    db
}

fn event_row(id: &str, seq: i64, create_at: i64, ev_type: &str, name: &str, data: Value) -> String {
    json!({
        "encoding": "event",
        "record": {
            "event": {
                "id": id,
                "sequence": seq,
                "create_at": create_at,
                "type": ev_type,
                "name": name,
                "data": data,
            },
            "refs": null,
            "trace": null,
            "batch_end": seq,
        }
    })
    .to_string()
}

fn output_row(
    turn_id: &str,
    request_id: &str,
    started_at: i64,
    ev_type: &str,
    name: &str,
    deltas: &[(i64, i64, &str)],
) -> String {
    let records: Vec<Value> = deltas
        .iter()
        .map(|(seq, ts, delta)| {
            json!({
                "event": {
                    "id": format!("ev-{seq}"),
                    "sequence": seq,
                    "create_at": ts,
                    "type": ev_type,
                    "name": name,
                    "data": {
                        "turn_id": turn_id,
                        "request_id": request_id,
                        "delta": delta,
                    }
                },
                "refs": null,
                "trace": null,
                "batch_end": seq,
            })
        })
        .collect();
    json!({
        "encoding": "output",
        "turn_id": turn_id,
        "request_id": request_id,
        "started_at": started_at,
        "records": records,
    })
    .to_string()
}

fn insert_event(
    db: &Connection,
    session_id: &str,
    seq: i64,
    last_seq: i64,
    kind: &str,
    body: &str,
    has_user: i64,
) {
    db.execute(
        "INSERT INTO timeline_events \
         (session_id, branch_id, sequence, last_sequence, batch_end, kind, body, has_user) \
         VALUES (?1, 'main', ?2, ?3, ?3, ?4, ?5, ?6)",
        rusqlite::params![session_id, seq, last_seq, kind, body, has_user],
    )
    .unwrap();
}

#[test]
fn scans_multi_channel_roots_and_projects_timeline_tools_usage_and_lineage() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();

    // Beta store (~/.dimcode) holds a child session linked to a leader in alpha,
    // plus an older schema without archived_at_ms.
    let beta_db = create_dim_db(&home.join(".dimcode/rust/dimcode.sqlite"));
    beta_db
        .execute(
            "INSERT INTO agent_sessions VALUES ('child-1', ?1, 2000, 'alpha-1', 'internal')",
            [json!({
                "cwd": "/work/codesesh",
                "model": { "providerId": "openai", "modelId": "gpt-5" }
            })
            .to_string()],
        )
        .unwrap();
    beta_db
        .execute(
            "INSERT INTO session_catalog VALUES ('child-1', 2200, 'Subtask', '/work/codesesh')",
            [],
        )
        .unwrap();
    beta_db
        .execute(
            "INSERT INTO timeline_branches VALUES ('child-1', 'main', '{\"id\":\"main\"}', 2)",
            [],
        )
        .unwrap();
    insert_event(
        &beta_db,
        "child-1",
        1,
        1,
        "input/message",
        &event_row(
            "u-child",
            1,
            2050,
            "input",
            "message",
            json!({ "user": { "content": [{ "type": "text", "text": "Inspect build" }] } }),
        ),
        1,
    );
    // Non-streamed fallback via step/model-content only.
    insert_event(
        &beta_db,
        "child-1",
        2,
        2,
        "step/model-content",
        &event_row(
            "mc-child",
            2,
            2150,
            "step",
            "model-content",
            json!({
                "turn_id": "t-c1",
                "request_id": "r-c1",
                "content": [{ "type": "text", "text": "Build passes." }]
            }),
        ),
        0,
    );

    // Alpha store (~/.dimcode-alpha) holds the main session with T3 wrappers,
    // streaming deltas, tool use/call dedup, structuredContent, reasoning usage, and custom provider.
    let alpha_db = create_dim_db(&home.join(".dimcode-alpha/rust/dimcode.sqlite"));
    alpha_db
        .execute(
            "INSERT INTO providers VALUES ('prov-uuid', 1, ?1)",
            [
                json!({ "displayName": "Volcengine Ark", "credential": "secret-do-not-expose" })
                    .to_string(),
            ],
        )
        .unwrap();
    alpha_db
        .execute(
            "INSERT INTO agent_sessions VALUES ('alpha-1', ?1, 1000, NULL, 'acp')",
            [json!({
                "cwd": "/work/codesesh",
                "model": { "providerId": "prov-uuid", "modelId": "gpt-5" }
            })
            .to_string()],
        )
        .unwrap();
    alpha_db
        .execute(
            "INSERT INTO session_metadata VALUES ('alpha-1', 1, ?1, 'auto')",
            ["<user_request> Check PRs </user_request> <t3_code_instructions> ## T3 C"],
        )
        .unwrap();
    alpha_db
        .execute(
            "INSERT INTO session_catalog VALUES ('alpha-1', 1500, 'Check PRs', '/work/codesesh')",
            [],
        )
        .unwrap();
    alpha_db
        .execute(
            "INSERT INTO timeline_branches VALUES ('alpha-1', 'main', '{\"id\":\"main\"}', 15)",
            [],
        )
        .unwrap();

    // Runtime-only injection (has_user=0, no user field) must be skipped.
    insert_event(
        &alpha_db,
        "alpha-1",
        1,
        1,
        "input/message",
        &event_row(
            "sys-1",
            1,
            1001,
            "input",
            "message",
            json!({ "blocks": [{ "type": "raw", "text": "<dim-state source=\"dim/environment/date\">2027-01-02</dim-state>" }] }),
        ),
        0,
    );
    // User prompt wrapped in T3 tags + Dim runtime hook block at index 1.
    insert_event(
        &alpha_db,
        "alpha-1",
        2,
        2,
        "input/message",
        &event_row(
            "u-1",
            2,
            1010,
            "input",
            "message",
            json!({
                "user": {
                    "content": [
                        { "type": "text", "text": "<user_request>\nCheck PRs\n</user_request>\n\n<t3_code_instructions>\nIgnore me\n</t3_code_instructions>" },
                        { "type": "text", "text": "<dim-hooks kind=\"prompt-submit\">hook payload</dim-hooks>" },
                        { "type": "text", "text": "<runtime_info>runtime details</runtime_info>" }
                    ]
                }
            }),
        ),
        1,
    );
    insert_event(
        &alpha_db,
        "alpha-1",
        3,
        3,
        "model/call",
        &event_row(
            "mc-1",
            3,
            1020,
            "model",
            "call",
            json!({
                "turn_id": "t-1",
                "request_id": "r-1",
                "request": { "providerId": "prov-uuid", "modelId": "gpt-5" }
            }),
        ),
        0,
    );
    insert_event(
        &alpha_db,
        "alpha-1",
        4,
        5,
        "step/thinking",
        &output_row(
            "t-1",
            "r-1",
            1030,
            "step",
            "thinking",
            &[(4, 1030, "Check "), (5, 1035, "repo")],
        ),
        0,
    );
    insert_event(
        &alpha_db,
        "alpha-1",
        6,
        6,
        "step/tool-use",
        &event_row(
            "tu-1",
            6,
            1040,
            "step",
            "tool-use",
            json!({
                "turn_id": "t-1",
                "request_id": "r-1",
                "call": {
                    "id": "call-exec",
                    "name": "exec",
                    "input": { "command": "git status", "title": "Git status" }
                }
            }),
        ),
        0,
    );
    // step/tool-call repeats call-exec (must dedup) and adds call-agent.
    insert_event(
        &alpha_db,
        "alpha-1",
        7,
        7,
        "step/tool-call",
        &event_row(
            "tc-1",
            7,
            1045,
            "step",
            "tool-call",
            json!({
                "turn_id": "t-1",
                "request_id": "r-1",
                "calls": [
                    { "id": "call-exec", "name": "exec", "input": { "command": "git status", "title": "Git status" } },
                    { "id": "call-agent", "name": "agent", "input": { "action": "request", "title": "Check build" } }
                ]
            }),
        ),
        0,
    );
    insert_event(
        &alpha_db,
        "alpha-1",
        8,
        8,
        "step/text",
        &output_row(
            "t-1",
            "r-1",
            1050,
            "step",
            "text",
            &[(8, 1050, "All clean.")],
        ),
        0,
    );
    // step/model-content repeats text and tool_use (must NOT duplicate streamed output).
    insert_event(
        &alpha_db,
        "alpha-1",
        9,
        9,
        "step/model-content",
        &event_row(
            "mcont-1",
            9,
            1055,
            "step",
            "model-content",
            json!({
                "turn_id": "t-1",
                "request_id": "r-1",
                "content": [
                    { "type": "thinking", "thinking": "" },
                    { "type": "text", "text": "All clean." },
                    { "type": "tool_use", "id": "call-exec", "name": "exec", "input": { "command": "git status" } }
                ]
            }),
        ),
        0,
    );
    insert_event(
        &alpha_db,
        "alpha-1",
        10,
        10,
        "model/usage",
        &event_row(
            "usage-1",
            10,
            1060,
            "model",
            "usage",
            json!({
                "turn_id": "t-1",
                "request_id": "r-1",
                "usage": {
                    "promptTokens": 1000.0,
                    "completionTokens": 200.0,
                    "totalTokens": 1200.0,
                    "cacheReadTokens": 400.0,
                    "reasoningTokens": 50.0
                }
            }),
        ),
        0,
    );
    insert_event(
        &alpha_db,
        "alpha-1",
        11,
        11,
        "step/model-output-end",
        &event_row(
            "end-1",
            11,
            1065,
            "step",
            "model-output-end",
            json!({
                "turn_id": "t-1",
                "request_id": "r-1",
                "status": "completed",
                "finish_reason": "tool_use"
            }),
        ),
        0,
    );
    insert_event(
        &alpha_db,
        "alpha-1",
        12,
        12,
        "step/tool-result",
        &event_row(
            "tr-1",
            12,
            1090,
            "step",
            "tool-result",
            json!({
                "turn_id": "t-1",
                "request_id": "r-1",
                "results": [
                    {
                        "call_id": "call-exec",
                        "result": {
                            "content": "On branch main\n",
                            "structuredContent": { "exitCode": 0, "wallTimeMs": 42, "cwd": "/work/codesesh" }
                        }
                    },
                    {
                        "call_id": "call-agent",
                        "result": {
                            "content": "Dispatched",
                            "structuredContent": { "sessionId": "child-1", "status": "completed" }
                        }
                    }
                ]
            }),
        ),
        0,
    );

    let env = PathEnvironment {
        home: home.to_path_buf(),
        cwd: home.to_path_buf(),
        platform: "darwin".into(),
        variables: HashMap::new(),
    };
    let source = env.source("dim").expect("dim source");
    assert!(source.is_present().unwrap());
    let pricing = Pricing::bundled();
    let sessions = scan(&source.scan_path, &pricing).unwrap();
    assert_eq!(sessions.len(), 2);

    let alpha = sessions
        .iter()
        .find(|s| s.head.reference.session_id == "alpha-1")
        .unwrap();
    assert_eq!(alpha.head.title, "Check PRs");
    assert_eq!(alpha.head.directory, "/work/codesesh");
    assert_eq!(alpha.head.stats.total_input_tokens, 1000.0);
    assert_eq!(alpha.head.stats.total_output_tokens, 200.0);
    assert_eq!(alpha.head.stats.total_cache_read_tokens, Some(400.0));
    assert_eq!(alpha.head.stats.total_tokens, Some(1200.0));
    assert_eq!(alpha.head.stats.cost_source, Some(CostSource::Estimated));
    assert_eq!(alpha.detail.messages.len(), 2);

    let user_msg = &alpha.detail.messages[0];
    assert_eq!(user_msg.role, Role::User);
    assert_eq!(user_msg.parts.len(), 1);
    assert!(matches!(&user_msg.parts[0], MessagePart::Text { text, .. } if text == "Check PRs"));

    let assistant_msg = &alpha.detail.messages[1];
    assert_eq!(assistant_msg.provider.as_deref(), Some("Volcengine Ark"));
    assert_eq!(assistant_msg.model.as_deref(), Some("gpt-5"));
    assert_eq!(assistant_msg.subagent_id.as_deref(), Some("child-1"));
    assert_eq!(assistant_msg.time_completed, Some(1065.0));
    let tokens = assistant_msg.tokens.as_ref().unwrap();
    assert_eq!(tokens.input, Some(1000.0));
    // completionTokens (200) minus reasoningTokens (50) prevents double-billing reasoning.
    assert_eq!(tokens.output, Some(150.0));
    assert_eq!(tokens.reasoning, Some(50.0));
    assert_eq!(tokens.cache_read, Some(400.0));
    assert_eq!(assistant_msg.parts.len(), 4);
    assert!(
        matches!(&assistant_msg.parts[0], MessagePart::Reasoning { text, .. } if text == "Check repo")
    );
    assert!(
        matches!(&assistant_msg.parts[1], MessagePart::Tool { tool, state, .. }
            if tool == "exec"
                && state.status == ToolPartStatus::Completed
                && state.metadata.as_ref().and_then(|m| m["exitCode"].as_i64()) == Some(0))
    );
    assert!(matches!(&assistant_msg.parts[2], MessagePart::Tool { tool, .. } if tool == "agent"));
    assert!(
        matches!(&assistant_msg.parts[3], MessagePart::Text { text, .. } if text == "All clean.")
    );

    let child = sessions
        .iter()
        .find(|s| s.head.reference.session_id == "child-1")
        .unwrap();
    assert_eq!(
        child
            .head
            .parent_reference
            .as_ref()
            .map(|r| r.session_id.as_str()),
        Some("alpha-1")
    );
    assert!(
        matches!(&child.detail.messages[1].parts[0], MessagePart::Text { text, .. } if text == "Build passes.")
    );

    // Verify repricing parity across capture_only -> reprice_session.
    crate::pricing::assert_cached_repricing(|p| scan(&source.scan_path, p).unwrap());

    // Explicit DIMCODE_HOME isolates to that single home and ignores sibling channel directories.
    let explicit_env = PathEnvironment {
        home: home.to_path_buf(),
        cwd: home.to_path_buf(),
        platform: "darwin".into(),
        variables: HashMap::from([(
            "DIMCODE_HOME".into(),
            home.join(".dimcode-alpha").to_string_lossy().into_owned(),
        )]),
    };
    let explicit_source = explicit_env.source("dim").unwrap();
    let explicit_sessions = scan(&explicit_source.scan_path, &pricing).unwrap();
    assert_eq!(explicit_sessions.len(), 1);
    assert_eq!(explicit_sessions[0].head.reference.session_id, "alpha-1");
}

#[test]
fn incremental_scanner_handles_alpha_only_root_updates_and_deletions() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    // Only ~/.dimcode-alpha exists (~/.dimcode does NOT exist at all).
    let alpha_path = home.join(".dimcode-alpha/rust/dimcode.sqlite");
    let alpha_db = create_dim_db(&alpha_path);
    alpha_db
        .execute(
            "INSERT INTO agent_sessions VALUES ('s1', '{\"cwd\":\"/work/app\"}', 1000, NULL, 'client')",
            [],
        )
        .unwrap();
    alpha_db
        .execute(
            "INSERT INTO session_catalog VALUES ('s1', 1010, 'Hello', '/work/app')",
            [],
        )
        .unwrap();
    alpha_db
        .execute(
            "INSERT INTO timeline_branches VALUES ('s1', 'main', '{\"id\":\"main\"}', 1)",
            [],
        )
        .unwrap();
    insert_event(
        &alpha_db,
        "s1",
        1,
        1,
        "input/message",
        &event_row(
            "u1",
            1,
            1010,
            "input",
            "message",
            json!({ "user": { "content": [{ "type": "text", "text": "Hello" }] } }),
        ),
        1,
    );

    let env = PathEnvironment {
        home: home.to_path_buf(),
        cwd: home.to_path_buf(),
        platform: "darwin".into(),
        variables: HashMap::new(),
    };
    let source = env.source("dim").unwrap();
    let cache_db = temp.path().join("cache.db");
    let mut cache = crate::storage::Cache::open(Some(&cache_db)).unwrap();
    let mut scanner = AgentScanner::new(source, cache_db, Arc::new(Pricing::bundled()));

    let mut initial = scanner.refresh(None).unwrap();
    assert!(initial.complete);
    assert_eq!(initial.sessions.len(), 1);
    assert_eq!(initial.sessions[0].head.title, "Hello");
    cache
        .apply_checkpoint(
            &mut initial.sessions,
            &initial.removed,
            "dim",
            &initial.checkpoint,
            initial.complete,
        )
        .unwrap();
    initial.on_reject.take();

    // Update session in place via WAL write.
    insert_event(
        &alpha_db,
        "s1",
        2,
        2,
        "step/text",
        &output_row("t1", "r1", 1020, "step", "text", &[(2, 1020, "Hi there")]),
        0,
    );
    let mut updated = scanner
        .refresh(Some(std::slice::from_ref(&alpha_path)))
        .unwrap();
    assert_eq!(updated.sessions.len(), 1);
    assert_eq!(updated.sessions[0].detail.messages.len(), 2);
    cache
        .apply_checkpoint(
            &mut updated.sessions,
            &updated.removed,
            "dim",
            &updated.checkpoint,
            updated.complete,
        )
        .unwrap();
    updated.on_reject.take();

    // Delete session rows -> scanner detects explicit removal.
    alpha_db
        .execute_batch(
            "DELETE FROM timeline_events WHERE session_id='s1';
             DELETE FROM timeline_branches WHERE session_id='s1';
             DELETE FROM session_catalog WHERE session_id='s1';
             DELETE FROM agent_sessions WHERE session_id='s1';",
        )
        .unwrap();
    let deleted = scanner.refresh(Some(&[alpha_path])).unwrap();
    assert!(deleted.sessions.is_empty());
    assert_eq!(deleted.removed.len(), 1);
    assert_eq!(deleted.removed[0].session_id, "s1");
}
