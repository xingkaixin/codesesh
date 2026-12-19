use super::*;
use std::io::Write;

#[test]
fn checkpoints_resume_appends_and_match_full_parses() {
    let root = tempfile::tempdir().unwrap();
    let path = root
        .path()
        .join("rollout-2026-01-01T00-00-00-00000000-0000-0000-0000-000000000009.jsonl");
    let pricing = Pricing::bundled();
    let records = [
        serde_json::json!({"type":"session_meta","timestamp":1000,"payload":{"cwd":"/work","model":"gpt-5"}}),
        serde_json::json!({"type":"response_item","timestamp":2000,"payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Run the tests"}]}}),
        serde_json::json!({"type":"response_item","timestamp":3000,"payload":{"type":"function_call","name":"exec_command","call_id":"call-1","arguments":"{\"cmd\":\"cargo test\"}"}}),
        serde_json::json!({"type":"event_msg","timestamp":3500,"payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"output_tokens":20}}}}),
        serde_json::json!({"type":"response_item","timestamp":4000,"payload":{"type":"function_call_output","call_id":"call-1","output":"ok"}}),
        serde_json::json!({"type":"response_item","timestamp":5000,"payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Tests pass"}]}}),
    ];
    let mut checkpoints = Checkpoints::default();
    let mut file = File::create(&path).unwrap();
    for record in &records {
        let line = format!("{record}\n");
        let (head, rest) = line.split_at(line.len() / 2);
        for chunk in [head, rest] {
            file.write_all(chunk.as_bytes()).unwrap();
            file.flush().unwrap();
            assert_eq!(
                checkpoints.parse(&path, &HashMap::new(), &pricing).unwrap(),
                parse(&path, &HashMap::new(), &pricing).unwrap()
            );
        }
    }
    std::fs::write(&path, format!("{}\n{}\n", records[0], records[5])).unwrap();
    assert_eq!(
        checkpoints.parse(&path, &HashMap::new(), &pricing).unwrap(),
        parse(&path, &HashMap::new(), &pricing).unwrap()
    );
}

#[test]
fn recorded_service_tier_prices_following_usage() {
    let root = tempfile::tempdir().unwrap();
    let path = root
        .path()
        .join("sessions/rollout-2026-01-01T00-00-00-00000000-0000-0000-0000-000000000010.jsonl");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut lines = vec![
        serde_json::json!({"type":"session_meta","timestamp":1000,"payload":{"cwd":"/work","model":"gpt-5.5"}}),
    ];
    for (step, tier) in [None, Some("priority"), Some("flex"), None]
        .into_iter()
        .enumerate()
    {
        let time = 2000 + step as u64 * 1000;
        let settings = match tier {
            Some(tier) => serde_json::json!({"service_tier":tier}),
            None => serde_json::json!({}),
        };
        lines.extend([
            serde_json::json!({"type":"event_msg","timestamp":time,"payload":{"type":"thread_settings_applied","thread_settings":settings}}),
            serde_json::json!({"type":"response_item","timestamp":time + 1,"payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Next"}]}}),
            serde_json::json!({"type":"response_item","timestamp":time + 2,"payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Done"}]}}),
            serde_json::json!({"type":"event_msg","timestamp":time + 3,"payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":(step + 1) * 1100},"last_token_usage":{"input_tokens":1000,"output_tokens":100}}}}),
        ]);
    }
    std::fs::write(
        &path,
        lines
            .iter()
            .map(|line| format!("{line}\n"))
            .collect::<String>(),
    )
    .unwrap();
    let pricing = Pricing::bundled();
    let tokens = serde_json::from_value(serde_json::json!({"input":1000,"output":100})).unwrap();
    let standard = pricing.estimate(Some("gpt-5.5"), &tokens, 0.0).unwrap();
    let sessions = scan(root.path(), &pricing).unwrap();
    let costs = sessions[0]
        .detail
        .messages
        .iter()
        .filter(|message| message.role == Role::Assistant)
        .map(|message| message.cost.unwrap())
        .collect::<Vec<_>>();
    assert_eq!(costs.len(), 4);
    for (cost, multiplier) in costs.into_iter().zip([1.0, 2.5, 0.5, 0.5]) {
        assert!((cost - standard * multiplier).abs() < 1e-8);
    }
    assert!((sessions[0].head.stats.total_cost - standard * 4.5).abs() < 1e-8);
    crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
}

#[test]
fn reopening_a_session_does_not_advance_activity_time() {
    let root = tempfile::tempdir().unwrap();
    let sessions = root.path().join("sessions");
    std::fs::create_dir(&sessions).unwrap();
    let path = sessions.join("rollout-2026-01-01-00000000-0000-0000-0000-000000000001.jsonl");
    let mut file = File::create(&path).unwrap();
    for record in [
        serde_json::json!({"type":"session_meta","timestamp":1000,"payload":{"cwd":"/project"}}),
        serde_json::json!({"type":"response_item","timestamp":2000,"payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Done"}]}}),
        serde_json::json!({"type":"event_msg","timestamp":3000,"payload":{"type":"task_complete"}}),
    ] {
        writeln!(file, "{record}").unwrap();
    }
    let pricing = Pricing::bundled();
    let initial = scan(root.path(), &pricing).unwrap();
    assert_eq!(initial[0].head.time_updated, 3000.0);
    let previous = initial
        .iter()
        .map(crate::agents::SessionRecord::from)
        .collect::<Vec<_>>();
    for record in [
        serde_json::json!({"type":"event_msg","timestamp":4000,"payload":{"type":"thread_settings_applied"}}),
        serde_json::json!({"type":"turn_context","timestamp":5000,"payload":{"model":"gpt-5"}}),
        serde_json::json!({"type":"response_item","timestamp":6000,"payload":{"type":"message","role":"developer","content":[{"type":"input_text","text":"Environment settings"}]}}),
        serde_json::json!({"type":"world_state","timestamp":6001,"payload":{}}),
    ] {
        writeln!(file, "{record}").unwrap();
    }
    let full = scan(root.path(), &pricing).unwrap();
    let changed = scan_changed(
        root.path(),
        &pricing,
        std::slice::from_ref(&path),
        &previous,
        &mut Default::default(),
    )
    .unwrap();
    for result in [&full, &changed.upserts] {
        assert_eq!(result[0].head.time_updated, 3000.0);
        assert_eq!(result[0].head.smart_tags_source_updated_at, Some(3000.0));
        assert_eq!(result[0].detail.messages, initial[0].detail.messages);
    }
    writeln!(file, "{}", serde_json::json!({"type":"response_item","timestamp":7000,"payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Continue"}]}})).unwrap();
    let continued = scan_changed(
        root.path(),
        &pricing,
        &[path],
        &previous,
        &mut Default::default(),
    )
    .unwrap();
    assert_eq!(continued.upserts[0].head.time_updated, 7000.0);
    assert_eq!(continued.upserts[0].detail.messages.len(), 2);
}

#[test]
fn child_returns_are_merged_chronologically_in_full_and_incremental_scans() {
    let root = tempfile::tempdir().unwrap();
    let sessions = root.path().join("sessions");
    std::fs::create_dir(&sessions).unwrap();
    let parent = "00000000-0000-0000-0000-000000000001";
    let child = "00000000-0000-0000-0000-000000000002";
    let mut parent_path = PathBuf::new();
    for (id, parent_id, messages) in [
        (
            parent,
            None,
            vec![(1000, "first"), (3000, "last"), (3000, "same-time")],
        ),
        (child, Some(parent), vec![(2000, "child result")]),
    ] {
        let mut records = vec![serde_json::json!({
            "type":"session_meta", "timestamp":500,
            "payload":{"id":id,"cwd":"/project","thread_source":parent_id.map(|_| "subagent"),"parent_thread_id":parent_id}
        })];
        for (time, text) in messages {
            records.push(serde_json::json!({
                "type":"response_item", "timestamp":time,
                "payload":{"type":"message","role":if parent_id.is_some() {"assistant"} else {"user"},"phase":"final_answer","content":[{"type":"output_text","text":text}]}
            }));
        }
        let path = sessions.join(format!("rollout-2026-01-01-{id}.jsonl"));
        let contents = records
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        std::fs::write(&path, contents).unwrap();
        if id == parent {
            parent_path = path;
        }
    }
    let pricing = Pricing::bundled();
    let full = scan(root.path(), &pricing).unwrap();
    let previous = full
        .iter()
        .map(crate::agents::SessionRecord::from)
        .collect::<Vec<_>>();
    for session in &full {
        let bytes = zstd::stream::encode_all(File::open(&session.source).unwrap(), 3).unwrap();
        std::fs::write(session.source.with_extension("jsonl.zst"), bytes).unwrap();
        std::fs::remove_file(&session.source).unwrap();
    }
    let compressed = scan(root.path(), &pricing).unwrap();
    let incremental = scan_changed(
        root.path(),
        &pricing,
        &[parent_path],
        &previous,
        &mut Default::default(),
    )
    .unwrap();
    for result in [&full, &compressed, &incremental.upserts] {
        let messages = &result
            .iter()
            .find(|session| session.head.reference.session_id == parent)
            .unwrap()
            .detail
            .messages;
        assert_eq!(
            messages
                .iter()
                .map(|message| message.time_created)
                .collect::<Vec<_>>(),
            [1000.0, 2000.0, 3000.0, 3000.0]
        );
        assert_eq!(messages[1].subagent_id.as_deref(), Some(child));
        let texts = messages
            .iter()
            .flat_map(|message| &message.parts)
            .filter_map(|part| match part {
                MessagePart::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(texts, ["first", "child result", "last", "same-time"]);
    }
}

#[test]
fn remote_compaction_usage_is_counted_once() {
    let root = tempfile::tempdir().unwrap();
    let path = root
        .path()
        .join("rollout-2026-01-01-00000000-0000-0000-0000-000000000001.jsonl");
    let count = |input: u64, total: u64| {
        serde_json::json!({"type":"event_msg","timestamp":900,"payload":{"type":"token_count","info":{
            "total_token_usage":{"input_tokens":total,"total_tokens":total},
            "last_token_usage":{"input_tokens":input,"total_tokens":input}
        }}})
    };
    let record = |id: &str, input: u64| serde_json::json!({"type":"token_usage_record","timestamp":900,"payload":{"response_id":id,"usage":{"input_tokens":input,"total_tokens":input}}});
    let compacted = |id: &str| serde_json::json!({"type":"compacted","timestamp":900,"payload":{"compaction_response_id":id,"replacement_history":[]}});
    let lines = [
        serde_json::json!({"type":"session_meta","timestamp":700,"payload":{"cwd":"/project"}}),
        serde_json::json!({"type":"turn_context","timestamp":800,"payload":{"model":"gpt-5"}}),
        record("normal", 10),
        count(10, 10),
        record("remote", 50),
        compacted("remote"),
        count(0, 10),
        record("local", 20),
        count(20, 30),
        compacted("local"),
    ];
    let contents = lines
        .iter()
        .map(|line| format!("{line}\n"))
        .collect::<String>();
    std::fs::write(&path, contents).unwrap();
    let detail = parse(&path, &HashMap::new(), &Pricing::bundled())
        .unwrap()
        .unwrap();
    assert_eq!(detail.head.stats.total_input_tokens, 80.0);
}

#[test]
fn forked_rollouts_do_not_count_replayed_parent_usage() {
    let root = tempfile::tempdir().unwrap();
    let sessions = root.path().join("sessions");
    std::fs::create_dir(&sessions).unwrap();
    let parent = "019e0000-0000-7000-8000-000000000001";
    let child = "019f0000-0000-7000-8000-000000000002";
    let usage = |input: u64, total: u64| {
        serde_json::json!({"type":"event_msg","timestamp":900,"payload":{"type":"token_count","info":{
            "total_token_usage":{"input_tokens":total,"total_tokens":total},
            "last_token_usage":{"input_tokens":input,"total_tokens":input}
        }}})
    };
    let parent_turn = serde_json::json!({"type":"turn_context","timestamp":800,"payload":{"turn_id":"019e0000-0001-7000-8000-000000000001","model":"gpt-5"}});
    let child_turn = serde_json::json!({"type":"turn_context","timestamp":900,"payload":{"turn_id":"019f0000-0001-7000-8000-000000000002","model":"gpt-5"}});
    for (id, lines) in [
        (
            parent,
            vec![
                serde_json::json!({"type":"session_meta","timestamp":700,"payload":{"id":parent,"cwd":"/project"}}),
                parent_turn.clone(),
                usage(100, 100),
            ],
        ),
        (
            child,
            vec![
                serde_json::json!({"type":"session_meta","timestamp":900,"payload":{"id":child,"forked_from_id":parent,"cwd":"/project","thread_source":"subagent","parent_thread_id":parent}}),
                parent_turn,
                usage(100, 100),
                child_turn,
                usage(7, 107),
            ],
        ),
    ] {
        let contents = lines
            .iter()
            .map(|line| format!("{line}\n"))
            .collect::<String>();
        std::fs::write(
            sessions.join(format!("rollout-2026-01-01-{id}.jsonl")),
            contents,
        )
        .unwrap();
    }
    let sessions = scan(root.path(), &Pricing::bundled()).unwrap();
    let input = |id: &str| {
        sessions
            .iter()
            .find(|session| session.head.reference.session_id == id)
            .unwrap()
            .detail
            .head
            .stats
            .total_input_tokens
    };
    assert_eq!(input(child), 7.0);
    assert_eq!(input(parent), 107.0);
}

#[test]
fn parent_refresh_sees_a_child_that_changed_since_the_last_refresh() {
    let root = tempfile::tempdir().unwrap();
    let sessions = root.path().join("sessions");
    std::fs::create_dir(&sessions).unwrap();
    let parent = "00000000-0000-0000-0000-000000000001";
    let child = "00000000-0000-0000-0000-000000000002";
    let write = |id: &str, parent_id: Option<&str>, text: &str| {
        let records = [
            serde_json::json!({"type":"session_meta","timestamp":500,"payload":{"id":id,"cwd":"/project","thread_source":parent_id.map(|_| "subagent"),"parent_thread_id":parent_id}}),
            serde_json::json!({"type":"response_item","timestamp":1000,"payload":{"type":"message","role":if parent_id.is_some() {"assistant"} else {"user"},"phase":"final_answer","content":[{"type":"output_text","text":text}]}}),
        ];
        let path = sessions.join(format!("rollout-2026-01-01-{id}.jsonl"));
        std::fs::write(&path, format!("{}\n{}\n", records[0], records[1])).unwrap();
        path
    };
    let parent_path = write(parent, None, "start");
    write(child, Some(parent), "child result");
    let pricing = Pricing::bundled();
    let previous = scan(root.path(), &pricing)
        .unwrap()
        .iter()
        .map(crate::agents::SessionRecord::from)
        .collect::<Vec<_>>();
    let mut checkpoints = Checkpoints::default();
    let mut child_text = || {
        scan_changed(
            root.path(),
            &pricing,
            std::slice::from_ref(&parent_path),
            &previous,
            &mut checkpoints,
        )
        .unwrap()
        .upserts[0]
            .detail
            .messages
            .iter()
            .filter(|message| message.subagent_id.as_deref() == Some(child))
            .flat_map(|message| &message.parts)
            .find_map(|part| match part {
                MessagePart::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
    };
    assert_eq!(child_text().as_deref(), Some("child result"));
    write(child, Some(parent), "child result, revised");
    assert_eq!(child_text().as_deref(), Some("child result, revised"));
}

#[test]
fn partial_existing_source_is_not_a_deletion() {
    let root = tempfile::tempdir().unwrap();
    let sessions = root.path().join("sessions");
    std::fs::create_dir(&sessions).unwrap();
    let path = sessions.join("rollout-2026-01-01-00000000-0000-0000-0000-000000000001.jsonl");
    std::fs::write(&path, concat!(
        "{\"type\":\"session_meta\",\"timestamp\":\"2026-01-01T00:00:00Z\",\"payload\":{\"cwd\":\"/project\"}}\n",
        "{\"type\":\"response_item\",\"timestamp\":\"2026-01-01T00:00:01Z\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"hello\"}]}}\n"
    )).unwrap();
    let pricing = Pricing::bundled();
    let previous = scan(root.path(), &pricing).unwrap();
    assert_eq!(previous.len(), 1);
    std::fs::write(&path, "{\"type\":").unwrap();
    assert!(
        scan_changed(
            root.path(),
            &pricing,
            std::slice::from_ref(&path),
            &previous
                .iter()
                .map(crate::agents::SessionRecord::from)
                .collect::<Vec<_>>(),
            &mut Default::default()
        )
        .is_err()
    );
    assert!(
        scan_changed(
            root.path(),
            &pricing,
            &[root.path().to_owned()],
            &previous
                .iter()
                .map(crate::agents::SessionRecord::from)
                .collect::<Vec<_>>(),
            &mut Default::default()
        )
        .is_err()
    );
    std::fs::remove_file(&path).unwrap();
    let deleted = scan_changed(
        root.path(),
        &pricing,
        &[path],
        &previous
            .iter()
            .map(crate::agents::SessionRecord::from)
            .collect::<Vec<_>>(),
        &mut Default::default(),
    )
    .unwrap();
    assert_eq!(deleted.removed, vec![previous[0].head.reference.clone()]);
    assert!(deleted.upserts.is_empty());
}

#[test]
fn plans_keep_their_turn_and_stay_pending_without_approval() {
    let root = tempfile::tempdir().unwrap();
    let path = root
        .path()
        .join("rollout-2026-01-01T00-00-00-00000000-0000-0000-0000-000000000011.jsonl");
    let say = |time: u64, role: &str, text: &str| {
        let kind = if role == "user" {
            "input_text"
        } else {
            "output_text"
        };
        serde_json::json!({"type":"response_item","timestamp":time,"payload":{"type":"message","role":role,"content":[{"type":kind,"text":text}]}})
    };
    let records = [
        serde_json::json!({"type":"session_meta","timestamp":1000,"payload":{"cwd":"/work"}}),
        say(2000, "user", "Plan it"),
        say(3000, "assistant", "<proposed_plan>A</proposed_plan>"),
        say(4000, "user", "PLEASE IMPLEMENT THIS PLAN:\nA"),
        say(5000, "assistant", "Done <proposed_plan>B</proposed_plan>"),
        say(6000, "user", "Try another approach"),
        say(7000, "assistant", "<proposed_plan>C</proposed_plan>"),
    ];
    std::fs::write(
        &path,
        records.iter().map(|r| format!("{r}\n")).collect::<String>(),
    )
    .unwrap();
    let detail = parse(&path, &HashMap::new(), &Pricing::bundled())
        .unwrap()
        .unwrap();
    let plans = detail
        .messages
        .iter()
        .enumerate()
        .flat_map(|(index, message)| message.parts.iter().map(move |part| (index, part)))
        .filter_map(|(index, part)| match part {
            MessagePart::Plan {
                text,
                approval_status,
                ..
            } => Some((index, text.as_str(), *approval_status)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let reply = detail
        .messages
        .iter()
        .position(|message| {
            matches!(&message.parts[0], MessagePart::Text { text, .. } if text == "Try another approach")
        })
        .unwrap();
    assert_eq!(
        plans
            .iter()
            .map(|(_, text, status)| (*text, *status))
            .collect::<Vec<_>>(),
        [
            ("A", PlanApprovalStatus::Success),
            ("B", PlanApprovalStatus::Pending),
            ("C", PlanApprovalStatus::Pending),
        ]
    );
    assert!(plans[1].0 < reply);
}

#[test]
fn extracts_own_recorded_git_remote_across_checkpoints_without_parent_replay_pollution() {
    let root = tempfile::tempdir().unwrap();
    let pricing = Pricing::bundled();

    let own = root
        .path()
        .join("rollout-2026-01-01T00-00-00-00000000-0000-0000-0000-000000000021.jsonl");
    let first_records = [
        serde_json::json!({
            "type": "session_meta",
            "timestamp": 1000,
            "payload": {
                "id": "00000000-0000-0000-0000-000000000021",
                "cwd": "/deleted/worktree",
                "git": {"repository_url": "git@github.com:xingkaixin/codesesh.git"}
            }
        }),
        serde_json::json!({
            "type": "response_item",
            "timestamp": 2000,
            "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "Hello"}]}
        }),
    ];
    let mut file = File::create(&own).unwrap();
    for record in &first_records {
        writeln!(file, "{record}").unwrap();
    }
    let mut checkpoints = Checkpoints::default();
    let initial = checkpoints
        .parse(&own, &HashMap::new(), &pricing)
        .unwrap()
        .unwrap();
    assert_eq!(
        initial.head.recorded_git_remotes,
        vec!["git@github.com:xingkaixin/codesesh.git"]
    );
    writeln!(
        file,
        "{}",
        serde_json::json!({
            "type": "response_item",
            "timestamp": 3000,
            "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "World"}]}
        })
    )
    .unwrap();
    let resumed = checkpoints
        .parse(&own, &HashMap::new(), &pricing)
        .unwrap()
        .unwrap();
    assert_eq!(
        resumed.head.recorded_git_remotes,
        vec!["git@github.com:xingkaixin/codesesh.git"]
    );

    let forked = root
        .path()
        .join("rollout-2026-01-01T00-00-00-00000000-0000-0000-0000-000000000022.jsonl");
    let forked_records = [
        serde_json::json!({
            "type": "session_meta",
            "timestamp": 1000,
            "payload": {"id": "00000000-0000-0000-0000-000000000022", "cwd": "/plain"}
        }),
        serde_json::json!({
            "type": "session_meta",
            "timestamp": 900,
            "payload": {
                "id": "parent",
                "cwd": "/parent",
                "git": {"repository_url": "git@github.com:other/parent.git"}
            }
        }),
        serde_json::json!({
            "type": "response_item",
            "timestamp": 2000,
            "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "Forked"}]}
        }),
    ];
    std::fs::write(
        &forked,
        forked_records
            .iter()
            .map(|r| format!("{r}\n"))
            .collect::<String>(),
    )
    .unwrap();
    let parsed_fork = parse(&forked, &HashMap::new(), &pricing).unwrap().unwrap();
    assert!(parsed_fork.head.recorded_git_remotes.is_empty());
}

#[test]
fn checkpoints_resume_lines_containing_invalid_utf8() {
    let root = tempfile::tempdir().unwrap();
    let path = root
        .path()
        .join("rollout-2026-01-01T00-00-00-00000000-0000-0000-0000-000000000033.jsonl");
    let pricing = Pricing::bundled();
    let titles = HashMap::new();
    let mut checkpoints = Checkpoints::default();

    // 51 raw bytes (< 64-byte tail window), 101 bytes after U+FFFD replacement.
    let mut first_line = b"{\"timestamp\":1000,\"x\":\"".to_vec();
    first_line.extend([0xff; 25]);
    first_line.extend_from_slice(b"\"}\n");
    let mut file = File::create(&path).unwrap();
    file.write_all(&first_line).unwrap();
    file.flush().unwrap();
    let initial = checkpoints.parse(&path, &titles, &pricing).unwrap();
    assert!(initial.is_some());
    assert_eq!(
        serde_json::to_value(&initial).unwrap(),
        serde_json::to_value(parse(&path, &titles, &pricing).unwrap()).unwrap()
    );

    let mut second_line =
        b"{\"type\":\"response_item\",\"timestamp\":2000,\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"Hello "
            .to_vec();
    second_line.extend([0xff; 12]);
    second_line.extend_from_slice(b"\"}]}}\n");
    file.write_all(&second_line).unwrap();
    file.flush().unwrap();

    let resumed = checkpoints.parse(&path, &titles, &pricing).unwrap();
    let full = parse(&path, &titles, &pricing).unwrap();
    assert_eq!(
        serde_json::to_value(&resumed).unwrap(),
        serde_json::to_value(&full).unwrap()
    );

    writeln!(
        file,
        "{}",
        serde_json::json!({
            "type": "response_item",
            "timestamp": 3000,
            "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "World"}]}
        })
    )
    .unwrap();
    file.flush().unwrap();
    let resumed_after_tail = checkpoints.parse(&path, &titles, &pricing).unwrap();
    let full_after_tail = parse(&path, &titles, &pricing).unwrap();
    assert_eq!(
        serde_json::to_value(&resumed_after_tail).unwrap(),
        serde_json::to_value(&full_after_tail).unwrap()
    );
}

#[test]
fn agent_message_extracts_plaintext_skips_encrypted_and_deduplicates_child_merge() {
    let root = tempfile::tempdir().unwrap();
    let sessions = root.path().join("sessions");
    std::fs::create_dir(&sessions).unwrap();
    let parent = "019e0000-0000-7000-8000-000000000011";
    let child = "019f0000-0000-7000-8000-000000000012";
    let child_intermediate = "019f0000-0000-7000-8000-000000000013";
    let child_same_text = "019f0000-0000-7000-8000-000000000014";

    let parent_lines = [
        serde_json::json!({"type":"session_meta","timestamp":1000,"payload":{"id":parent,"cwd":"/work"}}),
        serde_json::json!({"type":"turn_context","timestamp":1100,"payload":{"model":"gpt-5.5"}}),
        serde_json::json!({"type":"response_item","timestamp":1500,"payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Verify packs"}]}}),
        serde_json::json!({"type":"response_item","timestamp":1600,"payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Starting verification"}]}}),
        serde_json::json!({"type":"event_msg","timestamp":2000,"payload":{"type":"item_completed","item":{
            "type":"SubAgentActivity","id":"call-spawn-1","kind":"started",
            "agent_thread_id":child,"agent_path":"/root/check_packs"
        }}}),
        serde_json::json!({"type":"event_msg","timestamp":2010,"payload":{"type":"item_completed","item":{
            "type":"SubAgentActivity","id":"call-spawn-2","kind":"started",
            "agent_thread_id":child_intermediate,"agent_path":"/root/intermediate_worker"
        }}}),
        serde_json::json!({"type":"response_item","timestamp":2100,"payload":{
            "type":"agent_message","id":"amsg-enc","author":"/root/check_packs","recipient":"/root",
            "content":[
                {"type":"input_text","text":"Message Type: MESSAGE\nTask name: /root\nSender: /root/check_packs\nPayload:\n"},
                {"type":"encrypted_content","encrypted_content":"gAAAAABsecret"}
            ]
        }}),
        serde_json::json!({"type":"response_item","timestamp":2200,"payload":{
            "type":"agent_message","id":"amsg-plain","author":"/root/check_packs","recipient":"/root",
            "content":[
                {"type":"input_text","text":"Message Type: FINAL_ANSWER\nTask name: /root\nSender: /root/check_packs\nPayload:\nVerified all three packs."}
            ]
        }}),
        serde_json::json!({"type":"response_item","timestamp":2250,"payload":{
            "type":"agent_message","id":"amsg-progress","author":"/root/intermediate_worker","recipient":"/root",
            "content":[
                {"type":"input_text","text":"Message Type: MESSAGE\nTask name: /root\nSender: /root/intermediate_worker\nPayload:\nHalfway through."}
            ]
        }}),
        // Two back-to-back parent token_count events must never stamp model/tokens/cost onto automated peer messages.
        serde_json::json!({"type":"event_msg","timestamp":2300,"payload":{
            "type":"token_count","info":{"total_token_usage":{"total_tokens":1100},"last_token_usage":{"input_tokens":1000,"output_tokens":100}}
        }}),
        serde_json::json!({"type":"event_msg","timestamp":2350,"payload":{
            "type":"token_count","info":{"total_token_usage":{"total_tokens":2200},"last_token_usage":{"input_tokens":1000,"output_tokens":100}}
        }}),
    ];
    std::fs::write(
        sessions.join(format!("rollout-2026-01-01-{parent}.jsonl")),
        parent_lines
            .iter()
            .map(|r| format!("{r}\n"))
            .collect::<String>(),
    )
    .unwrap();

    for (cid, nick, final_text) in [
        (child, "Carson", "Verified all three packs."),
        (child_intermediate, "Dana", "Intermediate worker finished."),
        (child_same_text, "Evan", "Verified all three packs."),
    ] {
        let child_lines = [
            serde_json::json!({"type":"session_meta","timestamp":2000,"payload":{
                "id":cid,"cwd":"/work","thread_source":"subagent","parent_thread_id":parent,"agent_nickname":nick
            }}),
            serde_json::json!({"type":"response_item","timestamp":2280,"payload":{
                "type":"message","role":"assistant","phase":"final_answer",
                "content":[{"type":"output_text","text":final_text}]
            }}),
        ];
        std::fs::write(
            sessions.join(format!("rollout-2026-01-01-{cid}.jsonl")),
            child_lines
                .iter()
                .map(|r| format!("{r}\n"))
                .collect::<String>(),
        )
        .unwrap();
    }

    let pricing = Pricing::bundled();
    crate::pricing::assert_cached_repricing(|p| scan(root.path(), p).unwrap());
    let parsed = scan(root.path(), &pricing).unwrap();
    let parent_session = parsed
        .iter()
        .find(|s| s.head.reference.session_id == parent)
        .unwrap();
    let agent_msgs: Vec<&Message> = parent_session
        .detail
        .messages
        .iter()
        .filter(|m| m.automated == Some(true))
        .collect();
    assert_eq!(agent_msgs.len(), 2);
    assert_eq!(agent_msgs[0].role, Role::Assistant);
    assert_eq!(agent_msgs[0].nickname.as_deref(), Some("check_packs"));
    assert_eq!(agent_msgs[0].subagent_id.as_deref(), Some(child));
    assert!(matches!(
        &agent_msgs[0].parts[0],
        MessagePart::Text { text, .. } if text == "Verified all three packs."
    ));
    // Automated peer messages never receive parent usage/model/cost; parent assistant absorbs both deltas.
    for peer in &agent_msgs {
        assert_eq!(peer.tokens, None);
        assert_eq!(peer.model, None);
        assert_eq!(peer.cost, Some(0.0));
        assert_eq!(peer.cost_source, None);
        assert!(peer.cost_inputs.is_empty());
    }
    assert_eq!(parent_session.head.stats.total_input_tokens, 2000.0);
    assert_eq!(parent_session.head.stats.total_output_tokens, 200.0);
    assert_eq!(parent_session.head.stats.cost_inputs.len(), 2);

    // Child 1 is deduplicated (same subagent_id + same text), while child 3 (different subagent_id, same text) is kept.
    let final_occurrences = parent_session
        .detail
        .messages
        .iter()
        .filter(|m| {
            m.parts.iter().any(
                |p| matches!(p, MessagePart::Text { text, .. } if text == "Verified all three packs."),
            )
        })
        .count();
    assert_eq!(final_occurrences, 2);
    // Child 2's final summary is merged despite an earlier intermediate automated message with the same subagent_id.
    assert!(parent_session.detail.messages.iter().any(|m| {
        m.subagent_id.as_deref() == Some(child_intermediate)
            && m.parts.iter().any(
                |p| matches!(p, MessagePart::Text { text, .. } if text == "Intermediate worker finished."),
            )
    }));
}

#[test]
fn thread_settings_applied_updates_model_in_parser_and_child_summary() {
    let root = tempfile::tempdir().unwrap();
    let sessions = root.path().join("sessions");
    std::fs::create_dir(&sessions).unwrap();
    let parent = "019e0000-0000-7000-8000-000000000021";
    let child = "019f0000-0000-7000-8000-000000000022";

    let parent_lines = [
        serde_json::json!({"type":"session_meta","timestamp":1000,"payload":{"id":parent,"cwd":"/work"}}),
        serde_json::json!({"type":"event_msg","timestamp":1100,"payload":{
            "type":"thread_settings_applied","thread_settings":{"model":"gpt-5.5","service_tier":"priority"}
        }}),
        serde_json::json!({"type":"response_item","timestamp":1200,"payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Hi"}]}}),
        serde_json::json!({"type":"event_msg","timestamp":1300,"payload":{
            "type":"token_count","info":{"total_token_usage":{"total_tokens":1100},"last_token_usage":{"input_tokens":1000,"output_tokens":100}}
        }}),
    ];
    std::fs::write(
        sessions.join(format!("rollout-2026-01-01-{parent}.jsonl")),
        parent_lines
            .iter()
            .map(|r| format!("{r}\n"))
            .collect::<String>(),
    )
    .unwrap();

    let child_lines = [
        serde_json::json!({"type":"session_meta","timestamp":1500,"payload":{
            "id":child,"cwd":"/work","thread_source":"subagent","parent_thread_id":parent
        }}),
        serde_json::json!({"type":"event_msg","timestamp":1600,"payload":{
            "type":"thread_settings_applied","thread_settings":{"model":"gpt-5.5"}
        }}),
        serde_json::json!({"type":"event_msg","timestamp":1700,"payload":{
            "type":"token_count","info":{"total_token_usage":{"total_tokens":1100},"last_token_usage":{"input_tokens":1000,"output_tokens":100}}
        }}),
    ];
    std::fs::write(
        sessions.join(format!("rollout-2026-01-01-{child}.jsonl")),
        child_lines
            .iter()
            .map(|r| format!("{r}\n"))
            .collect::<String>(),
    )
    .unwrap();

    let pricing = Pricing::bundled();
    let tokens = serde_json::from_value(serde_json::json!({"input":1000,"output":100})).unwrap();
    let standard = pricing.estimate(Some("gpt-5.5"), &tokens, 0.0).unwrap();
    let scanned = scan(root.path(), &pricing).unwrap();
    let parent_session = scanned
        .iter()
        .find(|s| s.head.reference.session_id == parent)
        .unwrap();
    let child_session = scanned
        .iter()
        .find(|s| s.head.reference.session_id == child)
        .unwrap();
    assert_eq!(
        parent_session.head.model_usage.as_ref().unwrap()["gpt-5.5"],
        1100.0
    );
    assert_eq!(
        child_session.head.model_usage.as_ref().unwrap()["gpt-5.5"],
        1100.0
    );
    assert!((child_session.head.stats.total_cost - standard).abs() < 1e-8);
    // Parent priority (2.5x) + child standard (1.0x) merged into parent detail head.
    assert!((parent_session.detail.head.stats.total_cost - standard * 3.5).abs() < 1e-8);
}

#[test]
fn forked_subagent_title_prefers_child_prompt_and_falls_back_gracefully() {
    let root = tempfile::tempdir().unwrap();
    let parent = "019e0000-0000-7000-8000-000000000031";
    let child_with_prompt = "019f0000-0000-7000-8000-000000000032";
    let child_encrypted_only = "019f0000-0000-7000-8000-000000000033";

    let mut lines_with_prompt = vec![
        serde_json::json!({"type":"session_meta","timestamp":2000,"payload":{
            "id":child_with_prompt,"forked_from_id":parent,"cwd":"/work",
            "thread_source":"subagent","parent_thread_id":parent,"subagent_history_start_ordinal":25
        }}),
        serde_json::json!({"type":"turn_context","timestamp":1000,"payload":{"turn_id":"019e0000-0001-7000-8000-000000000031","model":"gpt-5"}}),
        serde_json::json!({"type":"response_item","timestamp":1001,"payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Parent prompt"}]}}),
    ];
    // Pad past line_index 20 to verify child prompt works beyond the 20-line window.
    for i in 0..22 {
        lines_with_prompt.push(serde_json::json!({
            "type":"response_item","timestamp":1100 + i,"payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Parent turn"}]}
        }));
    }
    lines_with_prompt.extend([
        serde_json::json!({"type":"turn_context","timestamp":2100,"payload":{"turn_id":"019f0000-0001-7000-8000-000000000032","model":"gpt-5"}}),
        serde_json::json!({"type":"response_item","timestamp":2101,"payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Child specific task"}]}}),
    ]);
    let p1 = root
        .path()
        .join(format!("rollout-2026-01-01-{child_with_prompt}.jsonl"));
    std::fs::write(
        &p1,
        lines_with_prompt
            .iter()
            .map(|r| format!("{r}\n"))
            .collect::<String>(),
    )
    .unwrap();
    let d1 = parse(&p1, &HashMap::new(), &Pricing::bundled())
        .unwrap()
        .unwrap();
    assert_eq!(d1.head.title, "Child specific task");

    let lines_encrypted = [
        serde_json::json!({"type":"session_meta","timestamp":2000,"payload":{
            "id":child_encrypted_only,"forked_from_id":parent,"cwd":"/work",
            "thread_source":"subagent","parent_thread_id":parent,"subagent_history_start_ordinal":3
        }}),
        serde_json::json!({"type":"turn_context","timestamp":1000,"payload":{"turn_id":"019e0000-0001-7000-8000-000000000031","model":"gpt-5"}}),
        serde_json::json!({"type":"response_item","timestamp":1001,"payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Parent prompt fallback"}]}}),
        serde_json::json!({"type":"turn_context","timestamp":2100,"payload":{"turn_id":"019f0000-0001-7000-8000-000000000033","model":"gpt-5"}}),
        serde_json::json!({"type":"response_item","timestamp":2101,"payload":{
            "type":"agent_message","author":"/root","recipient":"/root/sub",
            "content":[
                {"type":"input_text","text":"Message Type: NEW_TASK\nTask name: /root/sub\nSender: /root\nPayload:\n"},
                {"type":"encrypted_content","encrypted_content":"gAAAAAB"}
            ]
        }}),
    ];
    let p2 = root
        .path()
        .join(format!("rollout-2026-01-01-{child_encrypted_only}.jsonl"));
    std::fs::write(
        &p2,
        lines_encrypted
            .iter()
            .map(|r| format!("{r}\n"))
            .collect::<String>(),
    )
    .unwrap();
    let d2 = parse(&p2, &HashMap::new(), &Pricing::bundled())
        .unwrap()
        .unwrap();
    assert_eq!(d2.head.title, "Parent prompt fallback");
}

#[test]
fn checkpoints_match_full_parse_across_item_completed_and_async_cells() {
    let root = tempfile::tempdir().unwrap();
    let path = root
        .path()
        .join("rollout-2026-01-01T00-00-00-00000000-0000-0000-0000-000000000044.jsonl");
    let pricing = Pricing::bundled();
    let records = [
        serde_json::json!({"type":"session_meta","timestamp":1000,"payload":{"cwd":"/work"}}),
        serde_json::json!({"type":"event_msg","timestamp":1100,"payload":{"type":"thread_settings_applied","thread_settings":{"model":"gpt-5"}}}),
        serde_json::json!({"type":"response_item","timestamp":2000,"payload":{"type":"custom_tool_call","name":"exec","call_id":"e1","input":"await eval(load('cmd'))('ls');"}}),
        serde_json::json!({"type":"event_msg","timestamp":2100,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-1","command":["/bin/zsh","-lc","ls"],"cwd":"file:///work","status":"completed","aggregated_output":"a.rs","exit_code":0}}}),
        serde_json::json!({"type":"response_item","timestamp":2200,"payload":{"type":"custom_tool_call_output","call_id":"e1","output":"Script completed\nWall time 0.1 seconds\nOutput:\na.rs"}}),
        serde_json::json!({"type":"response_item","timestamp":3000,"payload":{"type":"custom_tool_call","name":"exec","call_id":"e2","input":"await bg();"}}),
        serde_json::json!({"type":"response_item","timestamp":3100,"payload":{"type":"custom_tool_call_output","call_id":"e2","output":"Script running with cell ID 5\nWall time 1.0 seconds\nOutput:\n"}}),
        serde_json::json!({"type":"response_item","timestamp":3200,"payload":{"type":"function_call","name":"wait","call_id":"w1","arguments":"{\"cell_id\":\"5\"}"}}),
        serde_json::json!({"type":"response_item","timestamp":3300,"payload":{"type":"function_call_output","call_id":"w1","output":"Script completed\nWall time 0.0 seconds\nOutput:\ndone"}}),
    ];
    let mut checkpoints = Checkpoints::default();
    let mut file = File::create(&path).unwrap();
    for record in &records {
        writeln!(file, "{record}").unwrap();
        file.flush().unwrap();
        assert_eq!(
            checkpoints.parse(&path, &HashMap::new(), &pricing).unwrap(),
            parse(&path, &HashMap::new(), &pricing).unwrap()
        );
    }
}

fn zstd_rle_bomb(blocks: usize, fill: u8) -> Vec<u8> {
    // Valid RFC 8878 Zstd frame with `blocks` RLE blocks of 128 KiB each.
    let mut out = vec![0x28, 0xb5, 0x2f, 0xfd, 0x00, 0x50];
    for i in 0..blocks {
        let last = u32::from(i + 1 == blocks);
        let header: u32 = (131_072 << 3) | (1 << 1) | last;
        out.extend_from_slice(&header.to_le_bytes()[..3]);
        out.push(fill);
    }
    out
}

#[test]
fn rejects_zstd_decompression_bombs_and_enforces_bounded_reader() {
    use std::io::Read;

    // Unit-check BoundedReader exact boundary vs limit + 1.
    let mut exact = rollout::BoundedReader::new(std::io::Cursor::new(b"hello".to_vec()), 5);
    let mut buf = Vec::new();
    exact.read_to_end(&mut buf).unwrap();
    assert_eq!(buf, b"hello");

    let mut over = rollout::BoundedReader::new(std::io::Cursor::new(b"hello!".to_vec()), 5);
    let mut over_buf = Vec::new();
    let err = over.read_to_end(&mut over_buf).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);

    let root = tempfile::tempdir().unwrap();
    let pricing = Pricing::bundled();

    // 1. Single-line RLE bomb (2048 * 128 KiB = 256 MiB of spaces, 8198 bytes on disk):
    // rejected by jsonl::read_line single-line byte cap.
    let space_bomb = zstd_rle_bomb(2048, b' ');
    assert_eq!(space_bomb.len(), 8198);
    let space_path = root
        .path()
        .join("rollout-2026-09-01T00-00-00-00000000-0000-0000-0000-000000000098.jsonl.zst");
    std::fs::write(&space_path, &space_bomb).unwrap();
    let space_err = parse(&space_path, &HashMap::new(), &pricing)
        .expect_err("newline-free Zstd bomb must be rejected");
    assert!(
        space_err.to_string().contains("byte limit"),
        "unexpected error: {space_err}"
    );

    // 2. Multi-line RLE bomb (valid session_meta + 17 lines of 16 MiB each = 272 MiB):
    // every line is under MAX_LINE_BYTES (32 MiB), so line limit does not trigger;
    // rejected by BoundedReader once total decompressed bytes exceed 256 MiB.
    let mut multi_line_bomb = zstd::stream::encode_all(
        b"{\"type\":\"session_meta\",\"timestamp\":1000,\"payload\":{\"cwd\":\"/work\"}}\n"
            .as_slice(),
        1,
    )
    .unwrap();
    let line_chunk = zstd_rle_bomb(128, b' '); // 16 MiB
    let newline_frame = zstd::stream::encode_all(b"\n".as_slice(), 1).unwrap();
    for _ in 0..17 {
        multi_line_bomb.extend_from_slice(&line_chunk);
        multi_line_bomb.extend_from_slice(&newline_frame);
    }
    let newline_path = root
        .path()
        .join("rollout-2026-09-01T00-00-00-00000000-0000-0000-0000-000000000099.jsonl.zst");
    std::fs::write(&newline_path, &multi_line_bomb).unwrap();
    let newline_err = parse(&newline_path, &HashMap::new(), &pricing)
        .expect_err("multi-line Zstd bomb exceeding 256 MiB must be rejected");
    assert!(
        newline_err.to_string().contains("decompressed limit"),
        "unexpected error: {newline_err}"
    );
}
