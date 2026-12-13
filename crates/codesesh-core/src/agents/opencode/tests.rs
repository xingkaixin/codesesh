use super::*;
use serde_json::json;
use tempfile::TempDir;

const V1_TABLES: &str = "CREATE TABLE session(id TEXT PRIMARY KEY,parent_id TEXT,title TEXT,time_created INTEGER,time_updated INTEGER,directory TEXT,version TEXT,summary_files TEXT,slug TEXT); CREATE TABLE message(id TEXT PRIMARY KEY,session_id TEXT,data TEXT,time_created INTEGER); CREATE TABLE part(id TEXT PRIMARY KEY,message_id TEXT,data TEXT,time_created INTEGER);";

fn database(v2: bool) -> (TempDir, Connection) {
    let temp = TempDir::new().unwrap();
    let db = Connection::open(temp.path().join("opencode.db")).unwrap();
    if v2 {
        db.execute_batch("CREATE TABLE session_v2(id TEXT PRIMARY KEY,parent_id TEXT,fork_session_id TEXT,title TEXT,directory TEXT DEFAULT '/project',path TEXT,version TEXT DEFAULT '2.0.15',summary_files INTEGER DEFAULT 0,time_created INTEGER DEFAULT 1000,time_updated INTEGER DEFAULT 2000,cost REAL DEFAULT 0,tokens_input INTEGER DEFAULT 0,tokens_output INTEGER DEFAULT 0,tokens_reasoning INTEGER DEFAULT 0,tokens_cache_read INTEGER DEFAULT 0,tokens_cache_write INTEGER DEFAULT 0); CREATE TABLE session_message(id TEXT PRIMARY KEY,session_id TEXT,type TEXT,seq INTEGER,time_created INTEGER DEFAULT 1000,time_updated INTEGER DEFAULT 2000,data TEXT);").unwrap();
    } else {
        db.execute_batch(V1_TABLES).unwrap();
    }
    (temp, db)
}
fn message(db: &Connection, id: &str, session: &str, kind: &str, seq: i64, data: Value) {
    db.execute(
        "INSERT INTO session_message(id,session_id,type,seq,data) VALUES(?1,?2,?3,?4,?5)",
        rusqlite::params![id, session, kind, seq, data.to_string()],
    )
    .unwrap();
}
#[test]
fn v2_preserves_sequence_tools_tokens_children_and_source() {
    let (temp, db) = database(true);
    db.execute_batch("INSERT INTO session_v2(id)VALUES('root'); INSERT INTO session_v2(id,parent_id)VALUES('child','root'),('cycle-a','cycle-b'),('cycle-b','cycle-a'); UPDATE session_v2 SET tokens_input=10,tokens_output=3,tokens_reasoning=2,tokens_cache_read=4,tokens_cache_write=1,cost=0.25 WHERE id='root';").unwrap();
    message(
        &db,
        "assistant",
        "root",
        "assistant",
        2,
        json!({"agent":"build","model":{"id":"test-model","providerID":"test"},"time":{"completed":2500},"tokens":{"input":10,"output":3,"reasoning":2,"cache":{"read":4,"write":1}},"cost":0.25,"content":[{"type":"reasoning","text":"Think"},{"type":"tool","name":"subagent","id":"tool-1","state":{"status":"completed","input":{"path":"src/lib.rs"},"content":[{"type":"text","text":"done"}],"metadata":{"sessionID":"child"}}},{"type":"text","text":"Done"}]}),
    );
    message(
        &db,
        "user",
        "root",
        "user",
        1,
        json!({"text":"Implement parser"}),
    );
    message(
        &db,
        "child-user",
        "child",
        "user",
        1,
        json!({"text":"Child"}),
    );
    message(&db, "hidden", "cycle-a", "user", 1, json!({"text":"Cycle"}));
    drop(db);
    let path = temp.path().join("opencode.db");
    let before = std::fs::read(&path).unwrap();
    let sessions = scan(temp.path(), &Pricing::bundled()).unwrap();
    assert_eq!(sessions.len(), 2);
    let session = sessions
        .iter()
        .find(|s| s.head.reference.session_id == "root")
        .unwrap();
    assert_eq!(session.head.title, "Implement parser");
    assert_eq!(
        session
            .detail
            .messages
            .iter()
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>(),
        ["user", "assistant"]
    );
    assert_eq!(session.head.stats.total_tokens, Some(20.0));
    assert_eq!(
        (
            session.detail.messages[1].tokens.as_ref().unwrap().input,
            session.head.stats.total_input_tokens,
            session.head.stats.total_output_tokens
        ),
        (Some(15.0), 15.0, 5.0)
    );
    assert_eq!(
        session.head.model_usage.as_ref().unwrap()["test-model"],
        20.0
    );
    assert_eq!(
        session.detail.messages[1].subagent_id.as_deref(),
        Some("child")
    );
    assert_eq!(session.detail.messages[1].time_completed, Some(2500.0));
    assert_eq!(session.detail.head.version.as_deref(), Some("2.0.15"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}
#[test]
fn v2_links_only_unambiguous_task_children() {
    let tool = |name: &str, metadata: Value| json!({"type":"tool","name":name,"state":{"status":"completed","metadata":metadata}});
    for (content, child) in [
        (
            vec![tool("task", json!({"sessionId":"child"}))],
            Some("child"),
        ),
        (
            vec![tool("task", json!({"sessionID":"child"}))],
            Some("child"),
        ),
        (
            vec![tool("subagent", json!({"sessionId":"child"}))],
            Some("child"),
        ),
        (
            vec![tool("subagent", json!({"sessionID":"child"}))],
            Some("child"),
        ),
        (
            vec![
                tool("task", json!({"sessionId":"child"})),
                tool("subagent", json!({"sessionID":"child"})),
            ],
            Some("child"),
        ),
        (
            vec![
                tool("task", json!({"sessionId":"child"})),
                tool("task", json!({"sessionId":"other"})),
            ],
            None,
        ),
        (
            vec![tool(
                "task",
                json!({"sessionId":"child","sessionID":"other"}),
            )],
            None,
        ),
        (vec![tool("task", json!({"sessionId":""}))], None),
        (vec![tool("read", json!({"sessionId":"child"}))], None),
    ] {
        let message = content::v2_message(
            &json!({
                "id":"assistant", "type":"assistant", "data":json!({"content":content}).to_string()
            }),
            &[],
        )
        .unwrap()
        .unwrap();
        assert_eq!(message.subagent_id.as_deref(), child);
    }
}

#[test]
fn v2_invalid_input_error_is_a_failure_without_guessing_other_tool_results() {
    let error = "Invalid input for tool edit: JSON parsing failed";
    let parsed = content::v2_message(
        &json!({
            "id":"assistant", "type":"assistant", "data":json!({"content":[
                {"type":"tool","name":"invalid","state":{"status":"completed","input":{"tool":"edit","error":error},"content":[{"type":"text","text":"[Old tool result content cleared]"}],"metadata":{"truncated":false}}},
                {"type":"tool","name":"edit","state":{"status":"completed","input":{"error":error},"content":[{"type":"text","text":"error mentioned in output"}]}},
                {"type":"tool","name":"invalid","state":{"status":"completed","input":{"tool":"edit"},"content":[]}}
            ]}).to_string()
        }),
        &[],
    )
    .unwrap()
    .unwrap();
    let MessagePart::Tool { state, .. } = &parsed.parts[0] else {
        panic!("expected tool");
    };
    assert_eq!(state.status, ToolPartStatus::Error);
    assert_eq!(state.error, Some(json!(error)));
    assert_eq!(state.input.as_ref().unwrap()["error"], error);
    assert_eq!(
        state.output,
        Some(json!("[Old tool result content cleared]"))
    );
    for part in &parsed.parts[1..] {
        let MessagePart::Tool { state, .. } = part else {
            panic!("expected tool");
        };
        assert_eq!(state.status, ToolPartStatus::Completed);
        assert_eq!(state.error, None);
    }
}

#[test]
fn v2_estimates_unrecorded_message_costs_outside_forks() {
    let (temp, db) = database(true);
    db.execute_batch("INSERT INTO session_v2(id,cost) VALUES('root',0.5);INSERT INTO session_v2(id,fork_session_id) VALUES('fork','root');").unwrap();
    for session in ["root", "fork"] {
        message(
            &db,
            &format!("{session}-recorded"),
            session,
            "assistant",
            1,
            json!({"model":{"id":"gpt-4o"},"cost":0.5,"tokens":{"input":10,"output":1,"reasoning":0,"cache":{"read":0,"write":0}},"content":[{"type":"text","text":"Recorded"}]}),
        );
        message(
            &db,
            &format!("{session}-subscription"),
            session,
            "assistant",
            2,
            json!({"model":{"id":"gpt-4o"},"cost":0,"tokens":{"input":1000,"output":100,"reasoning":0,"cache":{"read":200,"write":0}},"content":[{"type":"text","text":"Free"}]}),
        );
    }
    let pricing = Pricing::bundled();
    let expected = pricing
        .estimate(
            Some("gpt-4o"),
            &MessageTokens {
                input: Some(1200.0),
                output: Some(100.0),
                cache_read: Some(200.0),
                ..Default::default()
            },
            0.0,
        )
        .unwrap();
    let sessions = scan(temp.path(), &pricing).unwrap();
    let session = |id: &str| {
        sessions
            .iter()
            .find(|s| s.head.reference.session_id == id)
            .unwrap()
    };
    let root = session("root");
    let estimated = &root.detail.messages[1];
    assert_eq!(estimated.cost, Some(expected));
    assert_eq!(estimated.cost_source, Some(CostSource::Estimated));
    assert_eq!(root.head.stats.total_cost, 0.5 + expected);
    assert_eq!(root.head.stats.cost_source, Some(CostSource::Estimated));
    assert_eq!(session("fork").head.stats.total_cost, 0.0);
    crate::pricing::assert_cached_repricing(|pricing| scan(temp.path(), pricing).unwrap());
}
#[test]
fn v2_reads_sessions_not_yet_migrated_and_rejects_corruption() {
    let (temp, db) = database(true);
    db.execute_batch(V1_TABLES).unwrap();
    db.execute_batch("INSERT INTO session_v2(id,title) VALUES('ses_c','Copied');INSERT INTO session(id,parent_id,title,time_created,time_updated,directory) VALUES('ses_d',NULL,'Deleted after copy',1000,2000,'/project'),('ses_c',NULL,'Stale',1000,2000,'/project'),('ses_b','ses_c','Pending child',1000,2000,'/project'),('ses_a',NULL,'Pending',1000,2000,'/project');CREATE TABLE kv(key TEXT,value TEXT);INSERT INTO kv VALUES('migration.v1-v2','{\"phase\":\"sessions\",\"cursor\":\"ses_c\"}');").unwrap();
    message(&db, "copied", "ses_c", "user", 1, json!({"text":"Copied"}));
    for id in ["ses_d", "ses_c", "ses_b", "ses_a"] {
        db.execute("INSERT INTO message VALUES(?1,?1,'{}',1000)", [id])
            .unwrap();
        db.execute(
            "INSERT INTO part VALUES(?1,?1,'{\"type\":\"text\",\"text\":\"Legacy\"}',1000)",
            [id],
        )
        .unwrap();
    }
    let sessions = scan(temp.path(), &Pricing::bundled()).unwrap();
    let mut merged: Vec<_> = sessions
        .iter()
        .map(|s| {
            (
                s.head.reference.session_id.as_str(),
                s.head.title.as_str(),
                s.head
                    .parent_reference
                    .as_ref()
                    .map(|p| p.session_id.as_str()),
            )
        })
        .collect();
    merged.sort();
    assert_eq!(
        merged,
        [
            ("ses_a", "Pending", None),
            ("ses_b", "Pending child", Some("ses_c")),
            ("ses_c", "Copied", None),
        ]
    );
    let mut roots: Vec<_> =
        enumerate_session_keys(&temp.path().join("opencode.db"), "opencode", true)
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
    roots.sort();
    assert_eq!(roots, ["ses_a", "ses_c"]);
    db.execute("UPDATE kv SET value=?1", ["{\"phase\":\"completed\"}"])
        .unwrap();
    message(&db, "bad", "ses_c", "assistant", 0, json!({}));
    assert!(
        scan(temp.path(), &Pricing::bundled())
            .err()
            .unwrap()
            .to_string()
            .contains("Invalid OpenCode V2 content")
    );
}
#[test]
fn v1_normalizes_legacy_tool_state_and_hides_internal_parts() {
    let (temp, db) = database(false);
    db.execute_batch("INSERT INTO session(id,parent_id,title,time_created,time_updated,directory,version,summary_files) VALUES('root',NULL,'',1000,2000,'/project','1.0',NULL);")
        .unwrap();
    db.execute(
        "INSERT INTO message VALUES('m1','root',?1,1100)",
        [json!({"role":"user","cost":0.5,"tokens":{"input":15,"output":8}}).to_string()],
    )
    .unwrap();
    for (id, data) in [
        (
            "p1",
            json!({"type":"text","text":"<system-reminder>secret</system-reminder>"}),
        ),
        ("p2", json!({"type":"text","text":"Implement fixture"})),
        (
            "p3",
            json!({"type":"tool","title":"tool: edit","callID":"call1","state":{"status":"success","arguments":{"path":"a.rs","text":"<command-args>visible</command-args>"},"result":"done","duration":12}}),
        ),
    ] {
        db.execute(
            "INSERT INTO part VALUES(?1,'m1',?2,1100)",
            rusqlite::params![id, data.to_string()],
        )
        .unwrap();
    }
    let sessions = scan(temp.path(), &Pricing::bundled()).unwrap();
    let session = &sessions[0];
    assert_eq!(session.head.title, "Implement fixture");
    assert_eq!(session.head.stats.total_cost, 0.5);
    assert_eq!(session.detail.messages[0].parts.len(), 2);
    match &session.detail.messages[0].parts[1] {
        MessagePart::Tool { tool, state, .. } => {
            assert_eq!(tool, "edit");
            assert_eq!(state.status, crate::model::ToolPartStatus::Completed);
            assert_eq!(state.metadata.as_ref().unwrap()["duration"], 12);
            assert_eq!(state.input.as_ref().unwrap()["text"], "visible");
        }
        _ => panic!("expected tool"),
    }
    db.execute(
        "INSERT INTO message VALUES('m2','root',?1,1200)",
        [
            json!({"role":"assistant","modelID":"gpt-4o","tokens":{"input":1000000,"output":0}})
                .to_string(),
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO part VALUES('p4','m2',?1,1200)",
        [json!({"type":"text","text":"Estimated answer"}).to_string()],
    )
    .unwrap();
    crate::pricing::assert_cached_repricing(|pricing| scan(temp.path(), pricing).unwrap());
}

#[test]
fn v1_usage_keeps_reasoning_and_cache_tokens() {
    let (temp, db) = database(false);
    db.execute_batch("INSERT INTO session(id,parent_id,title,time_created,time_updated,directory,version,summary_files) VALUES('root',NULL,'Root',1000,2000,'/project','1.2.15',NULL);")
        .unwrap();
    db.execute(
        "INSERT INTO message VALUES('m1','root',?1,1100)",
        [json!({"role":"assistant","modelID":"gpt-4o","cost":0,"tokens":{"input":10,"output":25,"reasoning":20,"cache":{"read":100,"write":50}}}).to_string()],
    )
    .unwrap();
    db.execute(
        "INSERT INTO part VALUES('p1','m1',?1,1100)",
        [json!({"type":"text","text":"Answer"}).to_string()],
    )
    .unwrap();
    let pricing = Pricing::bundled();
    let sessions = scan(temp.path(), &pricing).unwrap();
    let detail = &sessions[0].detail;
    let tokens = MessageTokens {
        input: Some(160.0),
        output: Some(25.0),
        reasoning: Some(20.0),
        cache_read: Some(100.0),
        cache_create: Some(50.0),
        cache_create_1h: None,
    };
    assert_eq!(detail.messages[0].tokens.as_ref(), Some(&tokens));
    assert_eq!(
        detail.messages[0].cost,
        pricing.estimate(Some("gpt-4o"), &tokens, 0.0)
    );
    let stats = &detail.head.stats;
    assert_eq!(
        (stats.total_input_tokens, stats.total_output_tokens),
        (160.0, 45.0)
    );
    assert_eq!(
        (
            stats.total_cache_read_tokens,
            stats.total_cache_create_tokens
        ),
        (Some(100.0), Some(50.0))
    );
}

#[test]
fn child_usage_only_changes_detail_and_counts_invisible_child_usage() {
    let (temp, db) = database(false);
    db.execute_batch("INSERT INTO session(id,parent_id,title,time_created,time_updated,directory,version,summary_files) VALUES('root',NULL,'Root',1000,2000,'/project',NULL,NULL),('child','root','Child',1000,2000,'/project',NULL,NULL),('grandchild','child','Grandchild',1000,2000,'/project',NULL,NULL);").unwrap();
    for (id, session, cost) in [
        ("root-message", "root", 1.0),
        ("child-message", "child", 2.0),
        ("grandchild-message", "grandchild", 4.0),
    ] {
        db.execute(
            "INSERT INTO message VALUES(?1,?2,?3,1100)",
            rusqlite::params![
                id,
                session,
                json!({"role":"assistant","cost":cost,"tokens":{"input":10,"output":3}})
                    .to_string()
            ],
        )
        .unwrap();
        if session != "grandchild" {
            db.execute(
                "INSERT INTO part VALUES(?1,?1,?2,1100)",
                rusqlite::params![id, json!({"type":"text","text":"visible"}).to_string()],
            )
            .unwrap();
        }
    }
    let sessions = scan(temp.path(), &Pricing::bundled()).unwrap();
    let root = sessions
        .iter()
        .find(|s| s.head.reference.session_id == "root")
        .unwrap();
    assert_eq!(root.head.stats.total_cost, 1.0);
    assert_eq!(root.detail.head.stats.total_cost, 7.0);
    assert_eq!(root.head.stats.message_count, 1);
    assert_eq!(root.detail.head.stats.message_count, 1);
    assert_eq!(root.detail.head.stats.total_input_tokens, 30.0);
    let pricing = Pricing::bundled();
    let mut first = refresh(temp.path(), &pricing, None).unwrap();
    first.release_bodies();
    assert!(
        refresh(temp.path(), &pricing, Some(&first))
            .unwrap()
            .upserts
            .is_empty()
    );
    db.execute(
        "UPDATE message SET data=?1 WHERE session_id='child'",
        [json!({"role":"assistant","cost":8,"tokens":{"input":20,"output":4}}).to_string()],
    )
    .unwrap();
    let next = refresh(temp.path(), &pricing, Some(&first)).unwrap();
    assert_eq!(next.decoded.len(), 2);
    assert_eq!(next.upserts.len(), 2);
    let root = next
        .sessions
        .iter()
        .find(|s| s.head.reference.session_id == "root")
        .unwrap();
    assert_eq!(root.head.stats.total_cost, 1.0);
    assert_eq!(root.detail.head.stats.total_cost, 13.0);
    assert_eq!(root.detail.messages.len(), 1);
    let mut next = next;
    next.release_bodies();
    db.execute("DELETE FROM session WHERE id='child'", [])
        .unwrap();
    let deleted = refresh(temp.path(), &pricing, Some(&next)).unwrap();
    let root = deleted
        .upserts
        .iter()
        .find(|s| s.head.reference.session_id == "root")
        .unwrap();
    assert_eq!(root.detail.messages.len(), 1);
}

#[test]
fn incremental_reuses_unchanged_sessions_and_handles_wal_edits_and_deletions() {
    let (temp, db) = database(true);
    db.execute_batch("PRAGMA journal_mode=WAL;INSERT INTO session_v2(id)VALUES('one'),('two');")
        .unwrap();
    message(&db, "one-user", "one", "user", 1, json!({"text":"aaaa"}));
    message(&db, "two-user", "two", "user", 1, json!({"text":"keep"}));
    let pricing = Pricing::bundled();
    let mut first = refresh(temp.path(), &pricing, None).unwrap();
    assert_eq!(first.decoded.len(), 2);
    assert_eq!(first.upserts.len(), 2);
    first.release_bodies();
    let mut unchanged = refresh(temp.path(), &pricing, Some(&first)).unwrap();
    assert!(unchanged.decoded.is_empty());
    assert!(unchanged.upserts.is_empty());
    let home = tempfile::tempdir().unwrap();
    let controller = crate::pricing::PricingController::load(home.path());
    controller
        .stage_remote(&json!({"openai":{"models":{"gpt-4o":{"cost":{"input":123,"output":8}}}}}))
        .unwrap();
    controller.publish_pending().unwrap();
    let repriced = refresh(
        temp.path(),
        &controller.snapshot().unwrap().pricing,
        Some(&unchanged),
    )
    .unwrap();
    assert!(repriced.decoded.is_empty());
    assert!(repriced.upserts.is_empty());
    db.execute(
        "UPDATE session_message SET data=?1 WHERE id='one-user'",
        [json!({"text":"bbbb"}).to_string()],
    )
    .unwrap();
    unchanged.release_bodies();
    let mut changed = refresh(temp.path(), &pricing, Some(&unchanged)).unwrap();
    assert_eq!(changed.decoded.len(), 1);
    assert_eq!(changed.decoded[0].session_id, "one");
    assert_eq!(changed.upserts.len(), 1);
    assert_eq!(changed.upserts[0].head.title, "bbbb");
    db.execute("DELETE FROM session_message WHERE session_id='one'", [])
        .unwrap();
    changed.release_bodies();
    let removed = refresh(temp.path(), &pricing, Some(&changed)).unwrap();
    assert_eq!(removed.removed, [reference("opencode", "one".into())]);
    assert_eq!(removed.sessions.len(), 1);
    db.execute(
        "UPDATE session_message SET data='broken' WHERE session_id='two'",
        [],
    )
    .unwrap();
    assert!(refresh(temp.path(), &pricing, Some(&removed)).is_err());
    assert_eq!(removed.sessions[0].head.title, "keep");
}

#[test]
fn pages_database_subtrees_without_decoding_unselected_history() {
    let (temp, db) = database(true);
    db.execute_batch("INSERT INTO session_v2(id,time_updated)VALUES('hot',3000.5),('cold',1000.25);INSERT INTO session_v2(id,parent_id,time_updated)VALUES('child','hot',2000.5)").unwrap();
    message(
        &db,
        "hot-message",
        "hot",
        "user",
        1,
        json!({"text":"Recent"}),
    );
    message(
        &db,
        "child-message",
        "child",
        "user",
        1,
        json!({"text":"Related"}),
    );
    message(
        &db,
        "cold-message",
        "cold",
        "assistant",
        1,
        json!({"content":"malformed"}),
    );
    let path = temp.path().join("opencode.db");
    let pricing = Pricing::bundled();
    assert_eq!(
        enumerate_session_keys(&path, "opencode", true).unwrap(),
        vec![("hot".into(), 3000.5), ("cold".into(), 1000.25)]
    );
    let first = scan_selected_snapshot(
        &path,
        "opencode",
        true,
        &pricing,
        &HashSet::from(["hot".into()]),
        None,
    )
    .unwrap();
    assert_eq!(first.sessions.len(), 2);
    assert_eq!(first.decoded.len(), 2);
    assert!(
        scan_selected_snapshot(
            &path,
            "opencode",
            true,
            &pricing,
            &HashSet::from(["cold".into()]),
            Some(&first)
        )
        .is_err()
    );
    assert_eq!(first.sessions.len(), 2);
    db.execute(
        "UPDATE session_message SET data=?1,type='user' WHERE session_id='cold'",
        [json!({"text":"History"}).to_string()],
    )
    .unwrap();
    let complete = scan_selected_snapshot(
        &path,
        "opencode",
        true,
        &pricing,
        &HashSet::from(["cold".into()]),
        Some(&first),
    )
    .unwrap();
    assert_eq!(complete.sessions.len(), 3);
    assert_eq!(complete.upserts.len(), 1);
    assert_eq!(complete.decoded, [reference("opencode", "cold".into())]);
    let refresh = refresh_database(&path, "opencode", true, &pricing, Some(&complete)).unwrap();
    assert!(refresh.decoded.is_empty());
    assert!(refresh.upserts.is_empty());
    db.execute_batch("DELETE FROM session_message WHERE session_id IN ('hot','child');DELETE FROM session_v2 WHERE id IN ('hot','child')").unwrap();
    let removed = scan_selected_snapshot(
        &path,
        "opencode",
        true,
        &pricing,
        &HashSet::from(["hot".into()]),
        Some(&complete),
    )
    .unwrap();
    assert_eq!(removed.removed.len(), 2);
    assert_eq!(removed.sessions.len(), 1);
    assert_eq!(removed.sessions[0].head.reference.session_id, "cold");
}

#[test]
fn refreshes_eligible_roots_without_touching_pending_cold_history() {
    let (temp, db) = database(true);
    db.execute_batch("INSERT INTO session_v2(id,time_updated)VALUES('hot',3000),('cold',1000)")
        .unwrap();
    message(
        &db,
        "hot-message",
        "hot",
        "user",
        1,
        json!({"text":"Recent"}),
    );
    message(
        &db,
        "cold-message",
        "cold",
        "assistant",
        1,
        json!({"content":"malformed"}),
    );
    let path = temp.path().join("opencode.db");
    let pricing = Pricing::bundled();
    let initial = scan_selected_snapshot(
        &path,
        "opencode",
        true,
        &pricing,
        &HashSet::from(["hot".into()]),
        None,
    )
    .unwrap();
    db.execute(
        "UPDATE session_message SET data=?1 WHERE session_id='hot'",
        [json!({"text":"Changed"}).to_string()],
    )
    .unwrap();
    db.execute_batch("INSERT INTO session_v2(id,time_updated)VALUES('new',4000)")
        .unwrap();
    message(
        &db,
        "new-message",
        "new",
        "user",
        1,
        json!({"text":"New session"}),
    );
    let eligible = HashSet::from(["hot".into(), "new".into()]);
    let changed =
        refresh_selected_database(&path, "opencode", true, &pricing, &eligible, Some(&initial))
            .unwrap();
    assert_eq!(changed.sessions.len(), 2);
    assert_eq!(changed.upserts.len(), 2);
    assert_eq!(changed.decoded.len(), 2);
    assert!(
        changed
            .sessions
            .iter()
            .all(|session| session.head.reference.session_id != "cold")
    );
    let unchanged =
        refresh_selected_database(&path, "opencode", true, &pricing, &eligible, Some(&changed))
            .unwrap();
    assert!(unchanged.decoded.is_empty());
    assert!(unchanged.upserts.is_empty());
    db.execute_batch(
        "DELETE FROM session_v2 WHERE id='hot';DELETE FROM session_message WHERE session_id='hot'",
    )
    .unwrap();
    let removed = refresh_selected_database(
        &path,
        "opencode",
        true,
        &pricing,
        &eligible,
        Some(&unchanged),
    )
    .unwrap();
    assert_eq!(removed.removed, [reference("opencode", "hot".into())]);
    assert_eq!(removed.sessions.len(), 1);
    assert_eq!(removed.sessions[0].head.reference.session_id, "new");
}

fn create_session_part_table(db: &Connection) {
    db.execute_batch(
        "CREATE TABLE session_part(message_id TEXT NOT NULL,session_id TEXT NOT NULL,ordinal INTEGER NOT NULL,type TEXT NOT NULL,call_id TEXT,time_created INTEGER NOT NULL DEFAULT 1000,time_updated INTEGER NOT NULL DEFAULT 2000,data TEXT NOT NULL,PRIMARY KEY(message_id,ordinal));",
    )
    .unwrap();
}

fn session_part(
    db: &Connection,
    message_id: &str,
    session_id: &str,
    ordinal: i64,
    kind: &str,
    call_id: Option<&str>,
    data: Value,
) {
    db.execute(
        "INSERT INTO session_part(message_id,session_id,ordinal,type,call_id,data) VALUES(?1,?2,?3,?4,?5,?6)",
        rusqlite::params![message_id, session_id, ordinal, kind, call_id, data.to_string()],
    )
    .unwrap();
}

#[test]
fn v2_reads_session_part_rows_and_tracks_incremental_changes() {
    let (temp, db) = database(true);
    let path = temp.path().join("opencode.db");
    let pricing = Pricing::bundled();

    db.execute_batch("INSERT INTO session_v2(id) VALUES('legacy');")
        .unwrap();
    message(
        &db,
        "legacy-assistant",
        "legacy",
        "assistant",
        1,
        json!({"content":[{"type":"text","text":"Inline legacy"}]}),
    );
    assert!(
        root_fingerprints(&path, "opencode", true)
            .unwrap()
            .contains_key("legacy")
    );
    assert_eq!(scan(temp.path(), &pricing).unwrap().len(), 1);

    create_session_part_table(&db);
    db.execute_batch(
        "INSERT INTO session_v2(id,version) VALUES('root','2.4.6');INSERT INTO session_v2(id,parent_id,version) VALUES('child','root','2.4.6');",
    )
    .unwrap();
    message(
        &db,
        "root-user",
        "root",
        "user",
        1,
        json!({"text":"Check file"}),
    );
    message(
        &db,
        "root-assistant",
        "root",
        "assistant",
        2,
        json!({"agent":"build","model":{"id":"test-model","providerID":"test"},"content":[]}),
    );
    message(
        &db,
        "child-user",
        "child",
        "user",
        1,
        json!({"text":"Child"}),
    );

    session_part(
        &db,
        "root-assistant",
        "root",
        3,
        "text",
        None,
        json!({"type":"text","text":"All done"}),
    );
    session_part(
        &db,
        "root-assistant",
        "root",
        0,
        "reasoning",
        None,
        json!({"type":"reasoning","text":"Inspecting source"}),
    );
    session_part(
        &db,
        "root-assistant",
        "root",
        2,
        "tool",
        Some("call-sub"),
        json!({"type":"tool","id":"call-sub","name":"subagent","time":{"created":1600},"state":{"status":"completed","input":{"prompt":"check"},"content":[{"type":"text","text":"ok"}],"metadata":{"sessionID":"child"}}}),
    );
    session_part(
        &db,
        "root-assistant",
        "root",
        1,
        "tool",
        Some("call-read"),
        json!({"type":"tool","id":"call-read","name":"read","time":{"created":1500},"state":{"status":"completed","input":{"path":"src/lib.rs"},"content":[{"type":"text","text":"fn main() {}"}]}}),
    );

    let mut first = refresh(temp.path(), &pricing, None).unwrap();
    let root = first
        .sessions
        .iter()
        .find(|s| s.head.reference.session_id == "root")
        .unwrap();
    let assistant = &root.detail.messages[1];
    assert_eq!(assistant.parts.len(), 4);
    assert!(matches!(
        &assistant.parts[0],
        MessagePart::Reasoning { text, .. } if text == "Inspecting source"
    ));
    assert!(matches!(
        &assistant.parts[1],
        MessagePart::Tool { tool, call_id, .. } if tool == "read" && call_id.as_deref() == Some("call-read")
    ));
    assert!(matches!(
        &assistant.parts[2],
        MessagePart::Tool { tool, .. } if tool == "subagent"
    ));
    assert!(matches!(
        &assistant.parts[3],
        MessagePart::Text { text, .. } if text == "All done"
    ));
    assert_eq!(assistant.subagent_id.as_deref(), Some("child"));
    assert_eq!(root.detail.file_activity.len(), 1);
    assert_eq!(root.detail.file_activity[0].kind, "read");
    assert_eq!(root.detail.file_activity[0].path, "src/lib.rs");
    assert_eq!(root.detail.file_activity[0].latest_time, 1500.0);

    let legacy = first
        .sessions
        .iter()
        .find(|s| s.head.reference.session_id == "legacy")
        .unwrap();
    assert!(matches!(
        &legacy.detail.messages[0].parts[0],
        MessagePart::Text { text, .. } if text == "Inline legacy"
    ));

    let before_fp = root_fingerprints(&path, "opencode", true).unwrap();
    first.release_bodies();
    let mut unchanged = refresh(temp.path(), &pricing, Some(&first)).unwrap();
    assert!(unchanged.decoded.is_empty());
    assert!(unchanged.upserts.is_empty());

    db.execute(
        "UPDATE session_part SET data=?1 WHERE message_id='root-assistant' AND ordinal=3",
        [json!({"type":"text","text":"Updated done"}).to_string()],
    )
    .unwrap();
    let after_fp = root_fingerprints(&path, "opencode", true).unwrap();
    assert_ne!(before_fp["root"], after_fp["root"]);
    assert_eq!(before_fp["legacy"], after_fp["legacy"]);

    unchanged.release_bodies();
    let changed = refresh(temp.path(), &pricing, Some(&unchanged)).unwrap();
    assert_eq!(changed.decoded, [reference("opencode", "root".into())]);
    assert_eq!(changed.upserts.len(), 1);
    assert!(matches!(
        &changed.upserts[0].detail.messages[1].parts[3],
        MessagePart::Text { text, .. } if text == "Updated done"
    ));
}

#[test]
fn v2_skips_model_switched_messages() {
    let (temp, db) = database(true);
    db.execute_batch("INSERT INTO session_v2(id) VALUES('root');")
        .unwrap();
    message(&db, "u1", "root", "user", 1, json!({"text":"Hello"}));
    message(
        &db,
        "switch",
        "root",
        "model-switched",
        2,
        json!({
            "time": {"created": 1500},
            "model": {"id": "glm-5.2", "providerID": "zhipuai-coding-plan", "variant": "high"},
            "previous": {"id": "glm-5.2", "providerID": "zai-coding-plan", "variant": "high"}
        }),
    );
    message(
        &db,
        "a1",
        "root",
        "assistant",
        3,
        json!({"content":[{"type":"text","text":"Hi"}]}),
    );
    let sessions = scan(temp.path(), &Pricing::bundled()).unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(
        sessions[0]
            .detail
            .messages
            .iter()
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>(),
        ["u1", "a1"]
    );
}

#[test]
fn v2_skips_instruction_notices_and_strips_t3_user_wrappers() {
    let (temp, db) = database(true);
    db.execute_batch("INSERT INTO session_v2(id) VALUES('root');")
        .unwrap();
    message(
        &db,
        "u1",
        "root",
        "user",
        1,
        json!({"text":"<t3_code_instructions>mode</t3_code_instructions>\n\n<user_request>\nClean prompt\n</user_request><runtime_info>info</runtime_info>"}),
    );
    message(
        &db,
        "sys-inst",
        "root",
        "system",
        2,
        json!({
            "metadata": {"notice": "instructions", "instructionSources": ["api/t3-code"]},
            "description": "Instructions updated: api/t3-code",
            "text": "The context under \"t3-code\" changed:\n<context key=\"t3-code\">\n<runtime_info>info</runtime_info>\n</context>"
        }),
    );
    message(
        &db,
        "sys-other",
        "root",
        "system",
        3,
        json!({
            "metadata": {"notice": "instructions", "instructionSources": ["AGENTS.md"]},
            "description": "Instructions updated: AGENTS.md",
            "text": "Project instructions updated"
        }),
    );
    let reply = "Keep <runtime_info>literal</runtime_info> in assistant output";
    message(
        &db,
        "a1",
        "root",
        "assistant",
        4,
        json!({"content":[{"type":"text","text":reply}]}),
    );
    let sessions = scan(temp.path(), &Pricing::bundled()).unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].head.title, "Clean prompt");
    assert_eq!(
        sessions[0]
            .detail
            .messages
            .iter()
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>(),
        ["u1", "sys-other", "a1"]
    );
    assert!(matches!(
        &sessions[0].detail.messages[0].parts[0],
        MessagePart::Text { text, .. } if text == "Clean prompt"
    ));
    assert!(matches!(
        &sessions[0].detail.messages[1].parts[0],
        MessagePart::Text { text, .. } if text == "[system] Instructions updated: AGENTS.md"
    ));
    assert!(matches!(
        &sessions[0].detail.messages[1].parts[1],
        MessagePart::Text { text, .. } if text == "Project instructions updated"
    ));
    assert!(matches!(
        &sessions[0].detail.messages[2].parts[0],
        MessagePart::Text { text, .. } if text == reply
    ));
}
