use super::*;
use crate::discovery::{AgentScanner, PathEnvironment, SourcePresence};
use rusqlite::Connection;
use serde_json::json;
use std::sync::Arc;

fn create_server_db(path: &Path) -> Connection {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let db = Connection::open(path).unwrap();
    db.execute_batch(&format!(
        r#"
        PRAGMA journal_mode=WAL;
        CREATE TABLE "{AGENTS_TABLE}" (
            agentThing TEXT PRIMARY KEY,
            session TEXT NOT NULL,
            createdAt INTEGER,
            location TEXT,
            lastMessageAt INTEGER,
            answeredAt INTEGER,
            standIn TEXT,
            main TEXT
        );
        CREATE TABLE "{WORKSPACES_TABLE}" (
            workspace TEXT PRIMARY KEY,
            kind TEXT NOT NULL,
            name TEXT NOT NULL,
            parent TEXT NOT NULL,
            madeAt INTEGER,
            touchedAt INTEGER,
            archived INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE "{CONVERSATIONS_TABLE}" (
            agentThing TEXT NOT NULL,
            conversation TEXT NOT NULL,
            name TEXT,
            location TEXT,
            lastActivityAt INTEGER,
            archived INTEGER NOT NULL DEFAULT 0,
            subagent INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE "{SETTINGS_TABLE}" (
            agentThing TEXT NOT NULL,
            conversation TEXT NOT NULL,
            name TEXT
        );
        CREATE TABLE "{THINGS_TABLE}" (
            thing TEXT PRIMARY KEY,
            name TEXT
        );
        CREATE TABLE "{PLACES_TABLE}" (
            thing TEXT NOT NULL,
            workspace TEXT NOT NULL,
            kind TEXT NOT NULL
        );
        CREATE TABLE "{WIDGET_VERSIONS_TABLE}" (
            widget TEXT NOT NULL,
            version INTEGER NOT NULL,
            html TEXT NOT NULL
        );
        "#
    ))
    .unwrap();
    db
}

fn create_worker_db(path: &Path) -> Connection {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let db = Connection::open(path).unwrap();
    db.execute_batch(
        r#"
        PRAGMA journal_mode=WAL;
        CREATE TABLE "pi.harness.durable:conversations" (
            id INTEGER PRIMARY KEY,
            owner_conversation_id INTEGER NOT NULL DEFAULT 0,
            record TEXT NOT NULL
        );
        CREATE TABLE "pi.harness.durable:entries" (
            id INTEGER PRIMARY KEY,
            conversation_id INTEGER NOT NULL,
            record TEXT NOT NULL
        );
        "#,
    )
    .unwrap();
    db
}

fn insert_entry(db: &Connection, id: i64, conversation_id: i64, record: Value) {
    db.execute(
        r#"INSERT INTO "pi.harness.durable:entries" (id, conversation_id, record) VALUES (?1, ?2, ?3)"#,
        rusqlite::params![id, conversation_id, record.to_string()],
    )
    .unwrap();
}

#[test]
fn parses_branched_main_subagents_codemode_usage_and_diagnostics() {
    let temp = tempfile::tempdir().unwrap();
    let instance = temp.path().join("default");
    let server = create_server_db(&instance.join("server/store.sqlite"));

    let sid = "01a29b99-ccff-719b-938b-2e95f1cdd531";
    let empty_sid = "01a29b95-1121-719b-938b-2b73a2c8dd22";

    server
        .execute(
            &format!(r#"INSERT INTO "{WORKSPACES_TABLE}" VALUES (?1,?2,?3,?4,?5,?6,?7)"#),
            rusqlite::params![
                "proj-1",
                PROJECT_WORKSPACE_KIND,
                "bot",
                "",
                1_797_900_000_000_i64,
                1_797_900_000_000_i64,
                0
            ],
        )
        .unwrap();
    server
        .execute(
            &format!(r#"INSERT INTO "{WORKSPACES_TABLE}" VALUES (?1,?2,?3,?4,?5,?6,?7)"#),
            rusqlite::params![
                sid,
                SESSION_WORKSPACE_KIND,
                "My first session",
                "proj-1",
                1_797_906_800_000_i64,
                1_797_906_999_000_i64,
                1
            ],
        )
        .unwrap();
    server
        .execute(
            &format!(r#"INSERT INTO "{AGENTS_TABLE}" VALUES (?1,?2,?3,?4,?5,?6,?7,?8)"#),
            rusqlite::params![
                "agent-1",
                sid,
                1_797_906_800_000_i64,
                r#"{"folder":"/work/bot"}"#,
                1_797_906_950_000_i64,
                1_797_906_950_000_i64,
                "My first session",
                "2"
            ],
        )
        .unwrap();
    server
        .execute(
            &format!(r#"INSERT INTO "{CONVERSATIONS_TABLE}" VALUES (?1,?2,?3,?4,?5,?6,?7)"#),
            rusqlite::params![
                "agent-1",
                "2",
                "main",
                r#"{"folder":"/work/bot"}"#,
                1_797_906_950_000_i64,
                0,
                0
            ],
        )
        .unwrap();
    server
        .execute(
            &format!(r#"INSERT INTO "{CONVERSATIONS_TABLE}" VALUES (?1,?2,?3,?4,?5,?6,?7)"#),
            rusqlite::params![
                "agent-1",
                "3",
                "",
                r#"{"folder":"/work/bot"}"#,
                1_797_906_940_000_i64,
                0,
                1
            ],
        )
        .unwrap();
    server
        .execute(
            &format!(r#"INSERT INTO "{SETTINGS_TABLE}" VALUES (?1,?2,?3)"#),
            rusqlite::params!["agent-1", "3", "reviewer"],
        )
        .unwrap();
    server
        .execute(
            &format!(r#"INSERT INTO "{CONVERSATIONS_TABLE}" VALUES (?1,?2,?3,?4,?5,?6,?7)"#),
            rusqlite::params![
                "agent-1",
                "4",
                "nested",
                r#"{"folder":"/work/bot"}"#,
                1_797_906_945_000_i64,
                0,
                1
            ],
        )
        .unwrap();

    server
        .execute(
            &format!(r#"INSERT INTO "{THINGS_TABLE}" VALUES (?1,?2)"#),
            rusqlite::params!["widget-1", "Gomoku"],
        )
        .unwrap();
    server
        .execute(
            &format!(r#"INSERT INTO "{PLACES_TABLE}" VALUES (?1,?2,?3)"#),
            rusqlite::params!["widget-1", sid, WIDGET_THING_KIND],
        )
        .unwrap();
    server
        .execute(
            &format!(r#"INSERT INTO "{WIDGET_VERSIONS_TABLE}" VALUES (?1,?2,?3)"#),
            rusqlite::params!["widget-1", 1_i64, "<!doctype html><h1>Gomoku</h1>"],
        )
        .unwrap();

    // Empty worker (0 messages) should be skipped.
    let empty_worker =
        create_worker_db(&instance.join(format!("workers/{empty_sid}/store.sqlite")));
    empty_worker
        .execute(
            r#"INSERT INTO "pi.harness.durable:conversations" VALUES (1, 0, '{}')"#,
            [],
        )
        .unwrap();
    insert_entry(
        &empty_worker,
        1,
        1,
        json!({"kind":"pi.system","model":[{"role":"system","content":"sys","timestamp":1_797_906_000_000_i64}]}),
    );

    // Main worker: conversation 2 branched from conversation 1 at entry 2;
    // conversation 3 is a forked subagent of main (conv 2);
    // conversation 4 is a nested subagent owned by conversation 3.
    let worker = create_worker_db(&instance.join(format!("workers/{sid}/store.sqlite")));
    worker
        .execute(
            r#"INSERT INTO "pi.harness.durable:conversations" VALUES (1, 0, '{}')"#,
            [],
        )
        .unwrap();
    worker
        .execute(
            r#"INSERT INTO "pi.harness.durable:conversations" VALUES (2, 0, '{"parent":{"conversationId":1,"at":2}}')"#,
            [],
        )
        .unwrap();
    worker
        .execute(
            r#"INSERT INTO "pi.harness.durable:conversations" VALUES (3, 2, '{"parent":{"conversationId":2,"at":5}}')"#,
            [],
        )
        .unwrap();
    worker
        .execute(
            r#"INSERT INTO "pi.harness.durable:conversations" VALUES (4, 3, '{}')"#,
            [],
        )
        .unwrap();

    // Ancestor conversation 1 entries (entry 3 is after parent.at=2 and must be excluded).
    insert_entry(
        &worker,
        1,
        1,
        json!({"kind":"pi.system","model":[{"role":"system","content":"sys","timestamp":1_797_906_801_000_i64}]}),
    );
    insert_entry(
        &worker,
        2,
        1,
        json!({
            "kind":"pi.harness.input",
            "data":{
                "author":{"kind":"person","name":"Kevin"},
                "chat":{"digest":true},
                "mentions":[{"blocks":3}]
            },
            "model":[{
                "role":"user",
                "content":[
                    {"type":"text","text":"<sender kind=\"person\" name=\"Kevin\"/>"},
                    {"type":"text","text":"<chat-digest/>"},
                    {"type":"text","text":"Build a parser"},
                    {"type":"text","text":"<mention n=\"1\">"},
                    {"type":"image","data":"AAAA","mimeType":"image/png"},
                    {"type":"text","text":"</mention>"}
                ],
                "timestamp":1_797_906_810_000_i64
            }]
        }),
    );
    insert_entry(
        &worker,
        3,
        1,
        json!({"kind":"pi.user","model":[{"role":"user","content":"Should not appear in branch 2","timestamp":1_797_906_815_000_i64}]}),
    );

    // Main conversation 2 entries: assistant with thinking + codemode spawning subagent 3.
    insert_entry(
        &worker,
        4,
        2,
        json!({
            "kind":"pi.assistant",
            "model":[{
                "role":"assistant",
                "provider":"openai",
                "model":"gpt-5.4",
                "content":[
                    {"type":"thinking","thinking":"Inspecting files"},
                    {"type":"toolCall","id":"call-cm","name":"codemode","arguments":{"code":"spawn()"}}
                ],
                "usage":{
                    "input": -20,
                    "output": 120,
                    "reasoning": 40,
                    "cacheRead": 100,
                    "cacheWrite": 20,
                    "totalTokens": 220,
                    "cost":{"total":0.05}
                },
                "stopReason":"toolUse",
                "timestamp":1_797_906_820_000_i64
            }]
        }),
    );
    insert_entry(
        &worker,
        5,
        2,
        json!({
            "kind":"pi.tool-result",
            "data":{"diagnostics":[{"code":"warn","severity":"warning","message":"rendered diag"}]},
            "model":[{
                "role":"toolResult",
                "toolCallId":"call-cm",
                "toolName":"codemode",
                "content":[
                    {"type":"text","text":"Script completed\nWall time 0.2 seconds\nOutput:\nok"},
                    {"type":"text","text":"[diagnostic tail to strip]"}
                ],
                "details":{
                    "calls":[
                        {
                            "id":1,
                            "name":"pi__subagents__tools__spawn",
                            "args":"{\"name\":\"reviewer\",\"task\":\"Review diff\"}",
                            "status":"ok",
                            "durationMs":120,
                            "subject":{"conversation":"3"}
                        },
                        {
                            "id":2,
                            "name":"read",
                            "args":"{\"path\":\"/work/bot/src/lib.rs\"}",
                            "status":"ok"
                        },
                        {
                            "id":3,
                            "name":"pi__html_widgets__widget__make",
                            "args":"{\"name\":\"Gomoku\",\"html\":\"<!doctype...",
                            "status":"ok"
                        },
                        {
                            "id":4,
                            "name":"pi__things__workspace__open",
                            "args":"{\"thing\":\"widget-1\"}",
                            "status":"ok"
                        }
                    ]
                },
                "isError":false,
                "timestamp":1_797_906_830_000_i64
            }]
        }),
    );
    // Subagent report back to main.
    insert_entry(
        &worker,
        6,
        2,
        json!({
            "kind":"pi.harness.input",
            "data":{"author":{"kind":"subagent","conversation":"3","name":"reviewer"}},
            "model":[{
                "role":"user",
                "content":[
                    {"type":"text","text":"<sender kind=\"subagent\"/>"},
                    {"type":"text","text":"Looks good"}
                ],
                "timestamp":1_797_906_860_000_i64
            }]
        }),
    );
    // Compaction entry.
    insert_entry(
        &worker,
        7,
        2,
        json!({
            "kind":"pi.compaction",
            "model":[{
                "role":"user",
                "content":"The conversation history before this point was compacted into the following summary:\n\n<summary>\nBuilt the parser\n</summary>",
                "timestamp":1_797_906_870_000_i64
            }]
        }),
    );
    // Widget send entry with structured drawn payload.
    insert_entry(
        &worker,
        8,
        2,
        json!({
            "kind":"pi.html-widgets.send",
            "data":{
                "harness":"drawn",
                "author":{"kind":"person","name":"Kevin"},
                "drawn":{
                    "widget":"widget-1",
                    "name":"Gomoku",
                    "version":1,
                    "json":"{\"moves\":[\"H8\"]}"
                }
            },
            "model":[{
                "role":"user",
                "content":[
                    {"type":"text","text":"<sender kind=\"person\"/>"},
                    {"type":"text","text":"<widget-send widget=\"widget-1\" name=\"Gomoku\" version=\"1\">{\"moves\":[\"H8\"]}</widget-send>"}
                ],
                "timestamp":1_797_906_880_000_i64
            }]
        }),
    );
    // Interrupted tool call + diagnostics error.
    insert_entry(
        &worker,
        9,
        2,
        json!({
            "kind":"pi.assistant",
            "model":[{
                "role":"assistant",
                "provider":"openai",
                "model":"gpt-5.4",
                "content":[{"type":"toolCall","id":"call-bash","name":"bash","arguments":{"command":"sleep 10"}}],
                "usage":{"input":10,"output":5,"cacheRead":0,"cacheWrite":0,"cost":{"total":0}},
                "timestamp":1_797_906_890_000_i64
            }]
        }),
    );
    insert_entry(
        &worker,
        10,
        2,
        json!({
            "kind":"pi.tool-result",
            "data":{"diagnostics":[{"code":"interrupted","severity":"error","message":"Timed out"}]},
            "model":[{
                "role":"toolResult",
                "toolCallId":"call-bash",
                "toolName":"bash",
                "content":[{"type":"text","text":"[diag]"}],
                "isError":false,
                "timestamp":1_797_906_900_000_i64
            }]
        }),
    );

    // Forked subagent conversation 3: only its own entries should be read (no main prefix!).
    insert_entry(
        &worker,
        11,
        3,
        json!({
            "kind":"pi.harness.input",
            "data":{"author":{"kind":"conversation","name":"main"}},
            "model":[{
                "role":"user",
                "content":[
                    {"type":"text","text":"<sender/>"},
                    {"type":"text","text":"Review diff"}
                ],
                "timestamp":1_797_906_825_000_i64
            }]
        }),
    );
    insert_entry(
        &worker,
        12,
        3,
        json!({
            "kind":"pi.assistant",
            "model":[{
                "role":"assistant",
                "provider":"openai",
                "model":"gpt-5.4",
                "content":[{"type":"text","text":"LGTM"}],
                "usage":{"input":50,"output":10,"cacheRead":0,"cacheWrite":0,"cost":{"total":0.01}},
                "timestamp":1_797_906_840_000_i64
            }]
        }),
    );

    // Nested subagent conversation 4 owned by conversation 3.
    insert_entry(
        &worker,
        13,
        4,
        json!({
            "kind":"pi.user",
            "model":[{"role":"user","content":"Check edge cases","timestamp":1_797_906_835_000_i64}]
        }),
    );

    let pricing = Pricing::bundled();
    let sessions = scan(temp.path(), &pricing).unwrap();
    assert_eq!(sessions.len(), 3);

    let main = sessions
        .iter()
        .find(|s| s.head.reference.session_id == sid)
        .unwrap();
    assert_eq!(main.head.reference.agent_name, "pi-roam");
    // Stand-in title "My first session" yields to first prompt.
    assert_eq!(main.head.title, "Build a parser");
    assert_eq!(main.head.directory, "/work/bot");
    assert_eq!(main.head.parent_reference, None);
    // Input: (-20 + 100 + 20) + 10 = 110; Output: (80 visible + 40 reasoning) + 5 = 125.
    assert_eq!(main.head.stats.total_input_tokens, 110.0);
    assert_eq!(main.head.stats.total_output_tokens, 125.0);
    assert_eq!(main.head.stats.total_cache_read_tokens, Some(100.0));
    assert_eq!(main.head.stats.total_cache_create_tokens, Some(20.0));
    // Message 0 is from ancestor conv 1 with sender, chat digest, and mention text stripped,
    // while retaining the image block inside the mention expansion.
    assert_eq!(main.detail.messages.len(), 6);
    assert_eq!(
        main.detail.messages[0].parts,
        vec![
            MessagePart::Text {
                text: "Build a parser".into(),
                time_created: Some(1_797_906_810_000.0)
            },
            MessagePart::Image {
                url: None,
                data: Some("AAAA".into()),
                mime_type: Some("image/png".into()),
                time_created: Some(1_797_906_810_000.0)
            },
        ]
    );
    // Message 1 is assistant with thinking + codemode + 4 expanded nested tool calls + subagent link.
    let assistant = &main.detail.messages[1];
    assert_eq!(assistant.agent.as_deref(), Some("pi-roam"));
    assert_eq!(assistant.subagent_id.as_deref(), Some(&*format!("{sid}.3")));
    assert_eq!(assistant.tokens.as_ref().unwrap().output, Some(80.0));
    assert_eq!(assistant.tokens.as_ref().unwrap().reasoning, Some(40.0));
    assert_eq!(assistant.parts.len(), 6);
    assert!(matches!(assistant.parts[0], MessagePart::Reasoning { .. }));
    let MessagePart::Tool { tool, state, .. } = &assistant.parts[1] else {
        panic!("expected codemode tool");
    };
    assert_eq!(tool, "codemode");
    assert_eq!(state.status, ToolPartStatus::Completed);
    // Diagnostic tail block must have been stripped.
    assert_eq!(state.output.as_ref().unwrap().as_array().unwrap().len(), 1);
    let MessagePart::Tool {
        tool: nested_name,
        title: nested_title,
        ..
    } = &assistant.parts[2]
    else {
        panic!("expected expanded subagent tool");
    };
    assert_eq!(nested_name, "pi__subagents__tools__spawn");
    assert_eq!(nested_title.as_deref(), Some("Tool: subagent · spawn"));
    // Widget make recovers full HTML & metadata from server/store.sqlite.
    let MessagePart::Tool {
        tool: make_tool,
        title: make_title,
        state: make_state,
        ..
    } = &assistant.parts[4]
    else {
        panic!("expected widget make tool");
    };
    assert_eq!(make_tool, "pi__html_widgets__widget__make");
    assert_eq!(make_title.as_deref(), Some("Tool: widget · make"));
    let make_meta = make_state.metadata.as_ref().unwrap();
    assert_eq!(make_meta["widgetId"], "widget-1");
    assert_eq!(make_meta["widgetName"], "Gomoku");
    assert_eq!(make_meta["version"], 1);
    assert_eq!(make_meta["html"], "<!doctype html><h1>Gomoku</h1>");
    // Workspace open resolves thing name.
    let MessagePart::Tool {
        state: open_state, ..
    } = &assistant.parts[5]
    else {
        panic!("expected workspace open tool");
    };
    assert_eq!(open_state.metadata.as_ref().unwrap()["thingName"], "Gomoku");
    // File activity picks up the expanded `read` tool call inside codemode.
    assert!(
        main.detail
            .file_activity
            .iter()
            .any(|a| a.path == "/work/bot/src/lib.rs" && a.kind == "read")
    );
    // Message 2 is subagent report.
    assert_eq!(
        main.detail.messages[2].subagent_id.as_deref(),
        Some(&*format!("{sid}.3"))
    );
    assert_eq!(
        main.detail.messages[2].nickname.as_deref(),
        Some("reviewer")
    );
    assert_eq!(main.detail.messages[2].automated, Some(true));
    // Message 3 is compaction with <summary> unwrapped.
    assert_eq!(main.detail.messages[3].mode.as_deref(), Some("compaction"));
    assert_eq!(
        main.detail.messages[3].parts,
        vec![MessagePart::Text {
            text: "Built the parser".into(),
            time_created: Some(1_797_906_870_000.0)
        }]
    );
    // Message 4 is structured widget send instead of raw <widget-send> XML.
    assert_eq!(main.detail.messages[4].role, Role::User);
    assert_eq!(main.detail.messages[4].mode.as_deref(), Some("widget"));
    let MessagePart::Tool {
        tool: send_tool,
        title: send_title,
        state: send_state,
        ..
    } = &main.detail.messages[4].parts[0]
    else {
        panic!("expected structured widget send tool");
    };
    assert_eq!(send_tool, "pi__html_widgets__send");
    assert_eq!(send_title.as_deref(), Some("Tool: widget · send"));
    assert_eq!(
        send_state.input.as_ref().unwrap(),
        &json!({"widget":"widget-1","name":"Gomoku","version":1})
    );
    assert_eq!(
        send_state.output.as_ref().unwrap(),
        &json!({"moves":["H8"]})
    );
    // Message 5 is interrupted bash tool with error from diagnostic.
    let MessagePart::Tool {
        state: bash_state, ..
    } = &main.detail.messages[5].parts[0]
    else {
        panic!("expected bash tool");
    };
    assert_eq!(bash_state.status, ToolPartStatus::Error);
    assert_eq!(bash_state.error, Some(json!("Timed out")));

    // Forked subagent 3 has ONLY its own 2 messages and usage (no main prefix!).
    let child = sessions
        .iter()
        .find(|s| s.head.reference.session_id == format!("{sid}.3"))
        .unwrap();
    assert_eq!(child.head.title, "reviewer");
    assert_eq!(
        child
            .head
            .parent_reference
            .as_ref()
            .map(|r| r.session_id.as_str()),
        Some(sid)
    );
    assert_eq!(child.detail.messages.len(), 2);
    assert_eq!(child.head.stats.total_input_tokens, 50.0);
    assert_eq!(child.head.stats.total_output_tokens, 10.0);
    assert_eq!(child.head.stats.total_cost, 0.01);
    assert_eq!(child.head.stats.cost_source, Some(CostSource::Recorded));

    // Nested subagent 4 links to conversation 3.
    let nested = sessions
        .iter()
        .find(|s| s.head.reference.session_id == format!("{sid}.4"))
        .unwrap();
    assert_eq!(nested.head.title, "nested");
    assert_eq!(
        nested
            .head
            .parent_reference
            .as_ref()
            .map(|r| r.session_id.as_str()),
        Some(format!("{sid}.3").as_str())
    );
}

#[test]
fn resolves_platform_roots_and_incremental_wal_updates_and_deletions() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    let xdg = temp.path().join("xdg");
    let mut env = PathEnvironment {
        home: home.clone(),
        cwd: temp.path().to_path_buf(),
        platform: "darwin".into(),
        variables: HashMap::from([("XDG_DATA_HOME".into(), xdg.to_string_lossy().into_owned())]),
    };
    assert_eq!(
        env.source("pi-roam").unwrap().scan_path,
        home.join("Library/Application Support/Pi/pis")
    );

    env.platform = "linux".into();
    assert_eq!(env.source("pi-roam").unwrap().scan_path, xdg.join("pi/pis"));
    env.variables
        .insert("XDG_DATA_HOME".into(), "relative/ignored".into());
    assert_eq!(
        env.source("pi-roam").unwrap().scan_path,
        home.join(".local/share/pi/pis")
    );

    env.platform = "win32".into();
    env.variables.insert(
        "LOCALAPPDATA".into(),
        home.join("Local").to_string_lossy().into_owned(),
    );
    assert_eq!(
        env.source("pi-roam").unwrap().scan_path,
        home.join("Local/Pi/pis")
    );

    // Override pointing directly to a single `--dir` instance.
    let single = temp.path().join("single-instance");
    env.variables.insert(
        "PI_ROAM_DATA_DIR".into(),
        single.to_string_lossy().into_owned(),
    );
    let source = env.source("pi-roam").unwrap();
    assert_eq!(source.scan_path, single);

    let server = create_server_db(&single.join("server/store.sqlite"));
    let sid_a = "session-a";
    let sid_b = "session-b";
    for (sid, name) in [(sid_a, "Title A"), (sid_b, "Title B")] {
        server
            .execute(
                &format!(r#"INSERT INTO "{WORKSPACES_TABLE}" VALUES (?1,?2,?3,'',1000,1000,0)"#),
                rusqlite::params![sid, SESSION_WORKSPACE_KIND, name],
            )
            .unwrap();
        let w = create_worker_db(&single.join(format!("workers/{sid}/store.sqlite")));
        w.execute(
            r#"INSERT INTO "pi.harness.durable:conversations" VALUES (1, 0, '{}')"#,
            [],
        )
        .unwrap();
        insert_entry(
            &w,
            1,
            1,
            json!({"kind":"pi.user","model":[{"role":"user","content":format!("Hello {sid}"),"timestamp":1_797_900_000_000_i64}]}),
        );
    }

    let watch_roots = source.watch_roots();
    assert!(watch_roots.contains(&crate::runtime::WatchRoot::recursive(
        single.join("server/store.sqlite")
    )));
    assert!(watch_roots.contains(
        &crate::runtime::WatchRoot::recursive(single.join("workers")).with_sqlite_polling()
    ));

    let cache_path = temp.path().join("cache.db");
    let pricing = Arc::new(Pricing::bundled());
    let mut cache = crate::storage::Cache::open(Some(&cache_path)).unwrap();
    let mut scanner = AgentScanner::new(source.clone(), cache_path, pricing);

    let mut initial = scanner.refresh(None).unwrap();
    assert_eq!(initial.source_presence, Some(SourcePresence::Available));
    assert_eq!(initial.sessions.len(), 2);
    cache
        .apply_checkpoint(
            &mut initial.sessions,
            &initial.removed,
            "pi-roam",
            &initial.checkpoint,
            initial.complete,
        )
        .unwrap();
    initial.on_reject.take();

    // Live WAL write to session A only refreshes session A.
    let worker_a_path = single.join(format!("workers/{sid_a}/store.sqlite"));
    let worker_a = Connection::open(&worker_a_path).unwrap();
    insert_entry(
        &worker_a,
        2,
        1,
        json!({"kind":"pi.assistant","model":[{"role":"assistant","content":[{"type":"text","text":"Reply A"}],"timestamp":1_797_900_005_000_i64}]}),
    );
    let wal_a = PathBuf::from(format!("{}-wal", worker_a_path.display()));
    let mut updated_a = scanner.refresh(Some(&[wal_a])).unwrap();
    assert_eq!(updated_a.sessions.len(), 1);
    assert_eq!(updated_a.sessions[0].head.reference.session_id, sid_a);
    assert_eq!(updated_a.sessions[0].detail.messages.len(), 2);
    cache
        .apply_checkpoint(
            &mut updated_a.sessions,
            &updated_a.removed,
            "pi-roam",
            &updated_a.checkpoint,
            updated_a.complete,
        )
        .unwrap();
    updated_a.on_reject.take();

    // Updating session B title in server/store.sqlite only refreshes session B.
    server
        .execute(
            &format!(r#"UPDATE "{WORKSPACES_TABLE}" SET name = 'Title B v2' WHERE workspace = ?1"#),
            [sid_b],
        )
        .unwrap();
    let server_wal = single.join("server/store.sqlite-wal");
    let mut renamed_b = scanner.refresh(Some(&[server_wal])).unwrap();
    assert_eq!(renamed_b.sessions.len(), 1);
    assert_eq!(renamed_b.sessions[0].head.reference.session_id, sid_b);
    assert_eq!(renamed_b.sessions[0].head.title, "Title B v2");
    cache
        .apply_checkpoint(
            &mut renamed_b.sessions,
            &renamed_b.removed,
            "pi-roam",
            &renamed_b.checkpoint,
            renamed_b.complete,
        )
        .unwrap();
    renamed_b.on_reject.take();

    // Deleting session B under an existing workers/ dir removes only session B.
    drop(worker_a);
    std::fs::remove_dir_all(single.join(format!("workers/{sid_b}"))).unwrap();
    let mut deleted_b = scanner
        .refresh(Some(
            &[single.join(format!("workers/{sid_b}/store.sqlite"))],
        ))
        .unwrap();
    assert_eq!(deleted_b.removed.len(), 1);
    assert_eq!(deleted_b.removed[0].session_id, sid_b);
    cache
        .apply_checkpoint(
            &mut deleted_b.sessions,
            &deleted_b.removed,
            "pi-roam",
            &deleted_b.checkpoint,
            deleted_b.complete,
        )
        .unwrap();
    deleted_b.on_reject.take();

    // Removing the entire workers/ dir retains remaining cached session A.
    drop(server);
    std::fs::remove_dir_all(single.join("workers")).unwrap();
    let mut missing = scanner.refresh(Some(&[single.join("workers")])).unwrap();
    assert!(missing.removed.is_empty());
    cache
        .apply_checkpoint(
            &mut missing.sessions,
            &missing.removed,
            "pi-roam",
            &missing.checkpoint,
            missing.complete,
        )
        .unwrap();
    missing.on_reject.take();
    assert_eq!(cache.snapshot().unwrap().len(), 1);
}
