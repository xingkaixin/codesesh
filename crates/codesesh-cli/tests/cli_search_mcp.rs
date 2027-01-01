use codesesh_core::{
    agents::ParsedSession,
    model::{
        CostSource, DetailFreshness, Message, MessagePart, ProjectIdentity, Role, SessionDetail,
        SessionFileActivity, SessionHead, SessionReference, SessionStats, ToolPartStatus,
        ToolState,
    },
    storage::Cache,
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

fn base_command(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codesesh"));
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("CODESESH_") {
            command.env_remove(&key);
        }
    }
    command
        .env_remove("CODEX_HOME")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CLAUDE_CONFIG_DIRS")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_CONFIG_HOME", home.join(".config"));
    command
}

fn run_cli(home: &Path, args: &[&str]) -> Output {
    base_command(home)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[allow(clippy::too_many_arguments)]
fn build_session(
    source_node_id: &str,
    agent_name: &str,
    session_id: &str,
    title: &str,
    directory: &str,
    project_name: &str,
    time_created: f64,
    time_updated: f64,
    cost: f64,
    cost_source: Option<CostSource>,
    smart_tags: &[&str],
    messages: Vec<Message>,
    file_activity: Vec<SessionFileActivity>,
) -> ParsedSession {
    let reference = SessionReference {
        source_node_id: source_node_id.into(),
        agent_name: agent_name.into(),
        session_id: session_id.into(),
    };
    let project_key = if source_node_id == "local" {
        directory.to_owned()
    } else {
        format!("@{source_node_id}/{directory}")
    };
    let head = SessionHead {
        version: None,
        summary_files: None,
        reference: reference.clone(),
        title: title.into(),
        directory: directory.into(),
        display_title: None,
        parent_reference: None,
        project_identity: ProjectIdentity {
            kind: "path".into(),
            key: project_key,
            display_name: project_name.into(),
        },
        recorded_git_remotes: Vec::new(),
        project_identity_resolver_revision: None,
        project_identity_input_signature: None,
        time_created,
        time_updated,
        stats: SessionStats {
            cost_inputs: Vec::new(),
            message_count: messages.len(),
            total_input_tokens: 1200.0,
            total_output_tokens: 300.0,
            total_cost: cost,
            cost_source,
            total_tokens: Some(1500.0),
            total_cache_read_tokens: None,
            total_cache_create_tokens: None,
        },
        model_usage: None,
        smart_tags: smart_tags.iter().map(|tag| (*tag).to_owned()).collect(),
        smart_tags_source_updated_at: None,
        smart_tags_classifier_revision: None,
    };
    let detail = SessionDetail {
        head: head.clone(),
        messages,
        detail_freshness: DetailFreshness::Fresh,
        message_cursor: None,
        message_update: None,
        file_activity,
    };
    ParsedSession {
        head,
        source: PathBuf::from(format!("/fixture/{agent_name}/{session_id}.jsonl")),
        detail,
    }
}

fn msg(
    id: &str,
    role: Role,
    time_created: f64,
    model: Option<&str>,
    parts: Vec<MessagePart>,
) -> Message {
    Message {
        cost_inputs: Vec::new(),
        id: id.into(),
        role,
        agent: None,
        time_created,
        time_completed: Some(time_created + 1000.0),
        mode: None,
        model: model.map(str::to_owned),
        provider: None,
        tokens: None,
        cost: None,
        cost_source: None,
        cost_breakdown: None,
        parts,
        subagent_id: None,
        nickname: None,
        automated: None,
    }
}

fn populate_fixture_cache(home: &Path) {
    let db_path = home.join(".codesesh/codesesh.db");
    let mut cache = Cache::open(Some(&db_path)).unwrap();
    let alpha_ref = SessionReference {
        source_node_id: "local".into(),
        agent_name: "codex".into(),
        session_id: "sess-alpha".into(),
    };
    let beta_ref = SessionReference {
        source_node_id: "local".into(),
        agent_name: "claudecode".into(),
        session_id: "sess-beta".into(),
    };
    let remote_ref = SessionReference {
        source_node_id: "worker-1".into(),
        agent_name: "codex".into(),
        session_id: "sess-remote".into(),
    };

    let t_alpha = 1_767_225_600_000.0; // 2026-01-01T00:00:00Z
    let t_beta = 1_767_312_000_000.0; // 2026-01-02T00:00:00Z
    let t_remote = 1_767_398_400_000.0; // 2026-01-03T00:00:00Z

    let mut sessions = vec![
        build_session(
            "local",
            "codex",
            "sess-alpha",
            "Fix widget timeout",
            "/work/widget-app",
            "widget-app",
            t_alpha,
            t_alpha + 5000.0,
            0.1234,
            Some(CostSource::Recorded),
            &["bugfix"],
            vec![
                msg(
                    "a0",
                    Role::User,
                    t_alpha,
                    None,
                    vec![MessagePart::Text {
                        text: "请修复数据库连接超时和 auth_token 问题".into(),
                        time_created: Some(t_alpha),
                    }],
                ),
                msg(
                    "a1",
                    Role::Assistant,
                    t_alpha + 1000.0,
                    Some("gpt-5"),
                    vec![
                        MessagePart::Text {
                            text: "Inspecting src/Widget.ts".into(),
                            time_created: Some(t_alpha + 1000.0),
                        },
                        MessagePart::Tool {
                            tool: "apply_patch".into(),
                            call_id: Some("call-1".into()),
                            state: Box::new(ToolState {
                                status: ToolPartStatus::Completed,
                                input: Some(json!({"file": "src/Widget.ts"})),
                                output: Some(json!("patched")),
                                error: None,
                                metadata: None,
                            }),
                            time_created: Some(t_alpha + 1500.0),
                            title: Some("Edit src/Widget.ts".into()),
                        },
                        MessagePart::Text {
                            text: "Timeout fixed.".into(),
                            time_created: Some(t_alpha + 2000.0),
                        },
                    ],
                ),
                msg(
                    "a2",
                    Role::Assistant,
                    t_alpha + 3000.0,
                    Some("gpt-5"),
                    vec![MessagePart::Tool {
                        tool: "bash".into(),
                        call_id: Some("call-2".into()),
                        state: Box::new(ToolState {
                            status: ToolPartStatus::Completed,
                            input: Some(json!({"cmd": "cargo test"})),
                            output: Some(json!("ok")),
                            error: None,
                            metadata: None,
                        }),
                        time_created: Some(t_alpha + 3000.0),
                        title: Some("Run tests".into()),
                    }],
                ),
                msg(
                    "a3",
                    Role::User,
                    t_alpha + 4000.0,
                    None,
                    vec![MessagePart::Text {
                        text: "Looks good, thanks!".into(),
                        time_created: Some(t_alpha + 4000.0),
                    }],
                ),
            ],
            vec![SessionFileActivity {
                reference: alpha_ref,
                project_identity_key: "/work/widget-app".into(),
                path: "src/Widget.ts".into(),
                kind: "edit".into(),
                count: 2,
                latest_time: t_alpha + 2000.0,
            }],
        ),
        build_session(
            "local",
            "claudecode",
            "sess-beta",
            "Refactor billing parser",
            "/work/billing",
            "billing",
            t_beta,
            t_beta + 4000.0,
            0.05,
            Some(CostSource::Estimated),
            &["refactoring"],
            vec![
                msg(
                    "b0",
                    Role::User,
                    t_beta,
                    None,
                    vec![MessagePart::Text {
                        text: "Refactor invoice parser".into(),
                        time_created: Some(t_beta),
                    }],
                ),
                msg(
                    "b1",
                    Role::Assistant,
                    t_beta + 2000.0,
                    Some("claude-sonnet-4"),
                    vec![MessagePart::Text {
                        text: "Refactored invoice parser.".into(),
                        time_created: Some(t_beta + 2000.0),
                    }],
                ),
            ],
            vec![SessionFileActivity {
                reference: beta_ref,
                project_identity_key: "/work/billing".into(),
                path: "src/billing.rs".into(),
                kind: "read".into(),
                count: 1,
                latest_time: t_beta + 1000.0,
            }],
        ),
        build_session(
            "worker-1",
            "codex",
            "sess-remote",
            "Remote worker build",
            "/srv/build",
            "build",
            t_remote,
            t_remote + 3000.0,
            0.0,
            None,
            &["build-deploy"],
            vec![msg(
                "r0",
                Role::User,
                t_remote,
                None,
                vec![MessagePart::Text {
                    text: "Inspect remote Widget build".into(),
                    time_created: Some(t_remote),
                }],
            )],
            vec![SessionFileActivity {
                reference: remote_ref,
                project_identity_key: "@worker-1//srv/build".into(),
                path: "src/Widget.ts".into(),
                kind: "read".into(),
                count: 3,
                latest_time: t_remote + 1000.0,
            }],
        ),
    ];
    cache.publish(&mut sessions).unwrap();
}

#[test]
fn cli_search_and_show_against_fixture_cache() {
    let home = tempfile::tempdir().unwrap();
    populate_fixture_cache(home.path());

    // Human-readable recent search lists all 3 sessions with recorded/estimated/unknown cost labels.
    let human = run_cli(home.path(), &["search"]);
    assert!(
        human.status.success(),
        "{}",
        String::from_utf8_lossy(&human.stderr)
    );
    let stdout = String::from_utf8(human.stdout).unwrap();
    assert!(stdout.contains("codex://sess-alpha"));
    assert!(stdout.contains("claudecode://sess-beta"));
    assert!(stdout.contains("worker-1:codex://sess-remote"));
    assert!(stdout.contains("(recorded)"));
    assert!(stdout.contains("(estimated)"));
    assert!(stdout.contains("cost unknown"));

    // CJK + structured filters + --json
    let cjk = run_cli(
        home.path(),
        &[
            "search",
            "数据库连接",
            "--agent",
            "codex",
            "--cwd",
            "/work/widget-app",
            "--tag",
            "bugfix",
            "--tool",
            "apply_patch",
            "--file-kind",
            "edit",
            "--from",
            "2025-12-31",
            "--to",
            "2026-01-02",
            "--limit",
            "5",
            "--json",
        ],
    );
    assert!(
        cjk.status.success(),
        "{}",
        String::from_utf8_lossy(&cjk.stderr)
    );
    let payload: Value = serde_json::from_slice(&cjk.stdout).unwrap();
    assert_eq!(payload["count"], 1);
    assert_eq!(payload["results"][0]["ref"], "codex://sess-alpha");
    assert_eq!(payload["results"][0]["costSource"], "recorded");
    assert_eq!(payload["results"][0]["messageIndex"], 0);
    assert!(
        payload["results"][0]["snippet"]
            .as_str()
            .unwrap()
            .contains("数据库连接")
    );

    // Explicit --days 1 excludes 2026-01-01..03 fixture sessions, whereas omitting --days searches all time.
    let recent_only = run_cli(home.path(), &["search", "--days", "1", "--json"]);
    assert!(recent_only.status.success());
    let recent_only_json: Value = serde_json::from_slice(&recent_only.stdout).unwrap();
    assert_eq!(recent_only_json["count"], 0);

    // Date window excluding 2026-01-01 leaves only newer sessions
    let windowed = run_cli(
        home.path(),
        &[
            "search",
            "--from",
            "2026-01-02T00:00:00Z",
            "--limit",
            "1",
            "--json",
        ],
    );
    assert!(windowed.status.success());
    let windowed_json: Value = serde_json::from_slice(&windowed.stdout).unwrap();
    assert_eq!(windowed_json["count"], 1);
    assert_eq!(
        windowed_json["results"][0]["ref"],
        "worker-1:codex://sess-remote"
    );

    // `codesesh show` human output
    let show_human = run_cli(home.path(), &["show", "codex://sess-alpha"]);
    assert!(
        show_human.status.success(),
        "{}",
        String::from_utf8_lossy(&show_human.stderr)
    );
    let show_text = String::from_utf8(show_human.stdout).unwrap();
    assert!(show_text.contains("Session: codex://sess-alpha"));
    assert!(show_text.contains("Fix widget timeout"));
    assert!(show_text.contains("[tool: apply_patch (completed)]"));

    // `codesesh show` pagination (--offset / --limit)
    let paged = run_cli(
        home.path(),
        &[
            "show",
            "codex://sess-alpha",
            "--offset",
            "1",
            "--limit",
            "1",
            "--json",
        ],
    );
    assert!(paged.status.success());
    let paged_json: Value = serde_json::from_slice(&paged.stdout).unwrap();
    assert_eq!(paged_json["totalMessages"], 4);
    assert_eq!(paged_json["matchedMessages"], 4);
    assert_eq!(paged_json["hasMore"], true);
    assert_eq!(paged_json["messages"].as_array().unwrap().len(), 1);
    assert_eq!(paged_json["messages"][0]["index"], 1);

    // `codesesh show --role user`
    let users_only = run_cli(
        home.path(),
        &["show", "codex://sess-alpha", "--role", "user", "--json"],
    );
    assert!(users_only.status.success());
    let users_json: Value = serde_json::from_slice(&users_only.stdout).unwrap();
    let user_indices: Vec<u64> = users_json["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["index"].as_u64().unwrap())
        .collect();
    assert_eq!(user_indices, vec![0, 3]);

    // `codesesh show --no-tools` strips tool parts and omits tool-only message #2
    let no_tools = run_cli(
        home.path(),
        &["show", "codex://sess-alpha", "--no-tools", "--json"],
    );
    assert!(no_tools.status.success());
    let no_tools_json: Value = serde_json::from_slice(&no_tools.stdout).unwrap();
    let indices: Vec<u64> = no_tools_json["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["index"].as_u64().unwrap())
        .collect();
    assert_eq!(indices, vec![0, 1, 3]);
    assert!(
        no_tools_json["messages"][1]["parts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|part| part["type"] != "tool")
    );

    // Remote reference `source_node_id:agent://session-id`
    let remote = run_cli(
        home.path(),
        &["show", "worker-1:codex://sess-remote", "--json"],
    );
    assert!(
        remote.status.success(),
        "{}",
        String::from_utf8_lossy(&remote.stderr)
    );
    let remote_json: Value = serde_json::from_slice(&remote.stdout).unwrap();
    assert_eq!(remote_json["ref"], "worker-1:codex://sess-remote");
    assert_eq!(remote_json["cost"], Value::Null);
    assert_eq!(remote_json["costSource"], Value::Null);

    // Missing session returns non-zero with error on stderr
    let missing = run_cli(home.path(), &["show", "codex://does-not-exist"]);
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("Session not found"));
}

#[test]
fn mcp_stdio_protocol_and_tools_against_fixture_cache() {
    let home = tempfile::tempdir().unwrap();
    populate_fixture_cache(home.path());

    let mut child = base_command(home.path())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());

    let mut send = |message: &Value| {
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
    };
    let mut recv = || -> Value {
        let mut line = String::new();
        let read = stdout.read_line(&mut line).unwrap();
        assert!(read > 0, "unexpected EOF from codesesh mcp");
        serde_json::from_str(line.trim()).unwrap()
    };

    // 1. initialize
    send(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "integration-test", "version": "0.1.0" }
        }
    }));
    let init = recv();
    assert_eq!(init["jsonrpc"], "2.0");
    assert_eq!(init["id"], 1);
    assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(init["result"]["serverInfo"]["name"], "codesesh");

    // 2. notifications/initialized (must not produce a response)
    send(&json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    }));

    // 3. ping
    send(&json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "ping"
    }));
    let ping = recv();
    assert_eq!(ping["id"], 2);
    assert_eq!(ping["result"], json!({}));

    // 4. tools/list
    send(&json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/list"
    }));
    let list = recv();
    assert_eq!(list["id"], 3);
    let tools = list["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        vec![
            "list_recent_sessions",
            "search_sessions",
            "get_session",
            "get_file_history",
        ]
    );
    assert!(
        tools
            .iter()
            .all(|tool| tool["annotations"]["readOnlyHint"] == true)
    );

    // 5. list_recent_sessions
    send(&json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": {
            "name": "list_recent_sessions",
            "arguments": { "agent": "claudecode", "project": "billing", "limit": 5 }
        }
    }));
    let recent = recv();
    assert_eq!(recent["id"], 4);
    assert!(recent["result"].get("isError").is_none());
    let recent_data: Value =
        serde_json::from_str(recent["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(recent_data["count"], 1);
    assert_eq!(recent_data["results"][0]["ref"], "claudecode://sess-beta");

    // 6. search_sessions
    send(&json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "tools/call",
        "params": {
            "name": "search_sessions",
            "arguments": {
                "query": "数据库连接",
                "agent": "codex",
                "tag": "bugfix",
                "tool": "apply_patch",
                "file_kind": "edit"
            }
        }
    }));
    let search = recv();
    assert_eq!(search["id"], 5);
    let search_data: Value =
        serde_json::from_str(search["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(search_data["count"], 1);
    assert_eq!(search_data["results"][0]["ref"], "codex://sess-alpha");

    // 7. get_session (with include_tools=false & pagination)
    send(&json!({
        "jsonrpc": "2.0",
        "id": 6,
        "method": "tools/call",
        "params": {
            "name": "get_session",
            "arguments": {
                "agent": "codex",
                "session_id": "sess-alpha",
                "offset": 0,
                "limit": 2,
                "include_tools": false
            }
        }
    }));
    let session = recv();
    assert_eq!(session["id"], 6);
    let session_data: Value =
        serde_json::from_str(session["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(session_data["totalMessages"], 4);
    assert_eq!(session_data["matchedMessages"], 3);
    assert_eq!(session_data["hasMore"], true);
    assert_eq!(session_data["messages"].as_array().unwrap().len(), 2);
    assert!(
        session_data["messages"][1]["parts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|part| part["type"] != "tool")
    );

    // 8. get_session with remote source_node_id
    send(&json!({
        "jsonrpc": "2.0",
        "id": 7,
        "method": "tools/call",
        "params": {
            "name": "get_session",
            "arguments": {
                "agent": "codex",
                "session_id": "sess-remote",
                "source_node_id": "worker-1"
            }
        }
    }));
    let remote = recv();
    assert_eq!(remote["id"], 7);
    let remote_data: Value =
        serde_json::from_str(remote["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(remote_data["ref"], "worker-1:codex://sess-remote");

    // 9. get_file_history
    send(&json!({
        "jsonrpc": "2.0",
        "id": 8,
        "method": "tools/call",
        "params": {
            "name": "get_file_history",
            "arguments": {
                "path": "Widget.ts",
                "kind": "edit",
                "limit": 10
            }
        }
    }));
    let history = recv();
    assert_eq!(history["id"], 8);
    let history_data: Value =
        serde_json::from_str(history["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(history_data["count"], 1);
    assert_eq!(history_data["activity"][0]["path"], "src/Widget.ts");
    assert_eq!(history_data["activity"][0]["kind"], "edit");
    assert_eq!(history_data["activity"][0]["ref"], "codex://sess-alpha");

    // 10. get_session missing returns isError=true
    send(&json!({
        "jsonrpc": "2.0",
        "id": 9,
        "method": "tools/call",
        "params": {
            "name": "get_session",
            "arguments": {
                "agent": "codex",
                "session_id": "missing"
            }
        }
    }));
    let missing = recv();
    assert_eq!(missing["id"], 9);
    assert_eq!(missing["result"]["isError"], true);

    drop(stdin);
    let mut trailing = String::new();
    assert_eq!(stdout.read_line(&mut trailing).unwrap(), 0);
    let status = child.wait().unwrap();
    assert!(status.success());
}

#[test]
fn cli_search_discovers_agent_files_read_only_when_cache_missing() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".codex/sessions/2026/01/01");
    std::fs::create_dir_all(&dir).unwrap();
    let source_path =
        dir.join("rollout-2026-01-01T00-00-00-00000000-0000-0000-0000-000000000042.jsonl");
    let now = chrono::Utc::now().timestamp_millis();
    let content = [
        json!({
            "type": "session_meta",
            "timestamp": now - 5_000,
            "payload": { "cwd": home.path(), "model": "gpt-5" }
        }),
        json!({
            "type": "response_item",
            "timestamp": now - 4_000,
            "payload": {
                "type": "message",
                "role": "user",
                "content": [{ "type": "input_text", "text": "Locate coldstart_needle in local cache" }]
            }
        }),
        json!({
            "type": "response_item",
            "timestamp": now - 2_000,
            "payload": {
                "type": "message",
                "role": "assistant",
                "content": [{ "type": "output_text", "text": "Found coldstart_needle." }]
            }
        }),
    ]
    .into_iter()
    .map(|line| line.to_string())
    .collect::<Vec<_>>()
    .join("\n")
        + "\n";
    std::fs::write(&source_path, &content).unwrap();

    // No codesesh.db exists yet -> incremental discovery indexes local Codex history read-only.
    let output = run_cli(home.path(), &["search", "coldstart_needle", "--json"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let payload: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(payload["count"], 1);
    let ref_str = payload["results"][0]["ref"].as_str().unwrap();
    assert!(ref_str.starts_with("codex://"));

    // Verify `show` reads the discovered session.
    let shown = run_cli(home.path(), &["show", ref_str, "--json"]);
    assert!(
        shown.status.success(),
        "{}",
        String::from_utf8_lossy(&shown.stderr)
    );
    let shown_json: Value = serde_json::from_slice(&shown.stdout).unwrap();
    assert_eq!(shown_json["ref"], ref_str);
    assert_eq!(shown_json["totalMessages"], 2);

    // Append a second Codex session after the cache already contains sessions, and verify
    // default incremental refresh indexes it without requiring --no-cache.
    let second_path =
        dir.join("rollout-2026-01-01T00-01-00-00000000-0000-0000-0000-000000000043.jsonl");
    let second_content = [
        json!({
            "type": "session_meta",
            "timestamp": now - 1_000,
            "payload": { "cwd": home.path(), "model": "gpt-5" }
        }),
        json!({
            "type": "response_item",
            "timestamp": now - 500,
            "payload": {
                "type": "message",
                "role": "user",
                "content": [{ "type": "input_text", "text": "Locate incremental_followup_needle" }]
            }
        }),
    ]
    .into_iter()
    .map(|line| line.to_string())
    .collect::<Vec<_>>()
    .join("\n")
        + "\n";
    std::fs::write(&second_path, &second_content).unwrap();

    let followup = run_cli(
        home.path(),
        &["search", "incremental_followup_needle", "--json"],
    );
    assert!(
        followup.status.success(),
        "{}",
        String::from_utf8_lossy(&followup.stderr)
    );
    let followup_json: Value = serde_json::from_slice(&followup.stdout).unwrap();
    assert_eq!(followup_json["count"], 1);

    // Agent source files must remain strictly untouched.
    assert_eq!(std::fs::read_to_string(&source_path).unwrap(), content);
    assert_eq!(
        std::fs::read_to_string(&second_path).unwrap(),
        second_content
    );
}
