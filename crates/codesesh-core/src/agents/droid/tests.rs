use super::*;
use crate::discovery::{AgentScanner, PathEnvironment};
use std::{collections::HashMap, sync::Arc};

const MAIN: &str = "d0000000-0000-4000-8000-00000000000a";
const SUBAGENT: &str = "d0000000-0000-4000-8000-00000000000b";

fn write(path: &Path, records: &[Value]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let lines: Vec<_> = records.iter().map(Value::to_string).collect();
    fs::write(path, lines.join("\n") + "\n").unwrap();
}

fn record(id: &str, time: &str, role: &str, content: Value) -> Value {
    json!({"type":"message","id":id,"timestamp":time,"message":{"role":role,"content":content}})
}

fn fixture(factory: &Path) -> PathBuf {
    write(
        &factory.join("settings.json"),
        &[
            json!({"customModels":[{"id":"custom:Sonnet-[Proxy]-0","model":"claude-sonnet-4-5","displayName":"Sonnet [Proxy]"}]}),
        ],
    );
    let main = factory.join(format!("sessions/-tmp-droid/{MAIN}.jsonl"));
    let mut hidden = record(
        "m2",
        "2026-09-27T08:00:01.000Z",
        "user",
        json!([{"type":"text","text":"Hidden context"}]),
    );
    hidden["message"]["visibility"] = "llm_only".into();
    write(
        &main,
        &[
            json!({"type":"session_start","id":MAIN,"title":"New Session","owner":"me","cwd":"/tmp/droid","lastCwd":"/tmp/droid/app"}),
            record(
                "m1",
                "2026-09-27T08:00:00.000Z",
                "user",
                json!([{"type":"text","text":"<system-reminder>Environment</system-reminder>"},{"type":"text","text":"Fix the build"}]),
            ),
            hidden,
            record(
                "m3",
                "2026-09-27T08:00:05.000Z",
                "assistant",
                json!([
                    {"type":"thinking","thinking":"Check the logs","signature":"s"},
                    {"type":"text","text":"Running checks"},
                    {"type":"tool_use","id":"t1","name":"Execute","input":{"command":"make"}},
                    {"type":"tool_use","id":"t2","name":"Read","input":{"file_path":"/tmp/droid/app/main.rs"}}
                ]),
            ),
            record(
                "m4",
                "2026-09-27T08:00:09.000Z",
                "user",
                json!([
                    {"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"Error: make failed"},
                    {"type":"tool_result","tool_use_id":"t2","content":[{"type":"text","text":"fn main() {}"}]}
                ]),
            ),
            json!({"type":"todo_state","id":"todo","timestamp":"2026-09-27T08:00:10.000Z","todos":[]}),
            record(
                "m5",
                "2026-09-27T08:01:00.000Z",
                "assistant",
                json!("Fixed"),
            ),
        ],
    );
    write(
        &main.with_extension("settings.json"),
        &[
            json!({"model":"custom:Sonnet-[Proxy]-0","tokenUsage":{"inputTokens":100,"outputTokens":50,"cacheCreationTokens":10,"cacheReadTokens":1000,"thinkingTokens":20}}),
        ],
    );
    write(
        &factory.join(format!("sessions/{SUBAGENT}.jsonl")),
        &[
            json!({"type":"session_start","id":SUBAGENT,"title":"Explore","owner":"me","callingSessionId":MAIN}),
            record(
                "s1",
                "2026-09-27T08:00:06.000Z",
                "user",
                json!("Look around"),
            ),
        ],
    );
    main
}

#[test]
fn reads_transcript_tools_and_session_usage() {
    let temp = tempfile::tempdir().unwrap();
    let factory = temp.path().join(".factory");
    fixture(&factory);
    let scan_root = factory.join("sessions");
    let sessions = scan(&scan_root, &factory, &Pricing::bundled()).unwrap();
    crate::pricing::assert_cached_repricing(|pricing| scan(&scan_root, &factory, pricing).unwrap());
    assert_eq!(sessions.len(), 2);
    let main = sessions
        .iter()
        .find(|session| session.head.reference.session_id == MAIN)
        .unwrap();
    assert_eq!(main.head.title, "Fix the build");
    assert_eq!(main.head.directory, "/tmp/droid/app");
    assert_eq!(main.head.time_created, 1790496000000.0);
    assert_eq!(main.head.time_updated, 1790496060000.0);
    let messages = &main.detail.messages;
    assert_eq!(messages.len(), 3);
    assert!(
        matches!(&messages[0].parts[..], [MessagePart::Text { text, .. }] if text == "Fix the build")
    );
    assert!(
        matches!(&messages[1].parts[0], MessagePart::Reasoning { text, .. } if text == "Check the logs")
    );
    let MessagePart::Tool { state, .. } = &messages[1].parts[2] else {
        panic!()
    };
    assert_eq!(state.status, crate::model::ToolPartStatus::Error);
    assert_eq!(
        state.output.as_ref().unwrap()[0]["text"],
        "Error: make failed"
    );
    let MessagePart::Tool { state, .. } = &messages[1].parts[3] else {
        panic!()
    };
    assert_eq!(state.status, crate::model::ToolPartStatus::Completed);
    assert_eq!(state.output.as_ref().unwrap()[0]["text"], "fn main() {}");
    assert!(matches!(&messages[2].parts[..], [MessagePart::Text { text, .. }] if text == "Fixed"));

    let stats = &main.head.stats;
    assert_eq!(stats.total_input_tokens, 1110.0);
    assert_eq!(stats.total_output_tokens, 50.0);
    assert_eq!(stats.total_cache_read_tokens, Some(1000.0));
    assert_eq!(stats.total_cache_create_tokens, Some(10.0));
    assert!((stats.total_cost - 0.0013875).abs() < 1e-12);
    assert_eq!(stats.cost_source, Some(CostSource::Estimated));
    assert!(stats.cost_inputs[0].aggregate);
    assert_eq!(
        main.head.model_usage,
        Some(BTreeMap::from([("claude-sonnet-4-5".into(), 1160.0)]))
    );

    let subagent = sessions
        .iter()
        .find(|session| session.head.reference.session_id == SUBAGENT)
        .unwrap();
    assert_eq!(subagent.head.title, "Explore");
    assert_eq!(
        subagent.head.parent_reference.as_ref().unwrap().session_id,
        MAIN
    );
    assert_eq!(subagent.head.stats.total_input_tokens, 0.0);
    assert_eq!(subagent.head.stats.cost_source, None);
}

#[test]
fn scanner_follows_settings_corruption_and_deletion() {
    let temp = tempfile::tempdir().unwrap();
    let mut environment = PathEnvironment {
        home: temp.path().into(),
        cwd: temp.path().into(),
        platform: "darwin".into(),
        variables: HashMap::new(),
    };
    assert_eq!(
        environment.source("droid").unwrap().scan_path,
        temp.path().join(".factory/sessions")
    );
    environment
        .variables
        .insert("FACTORY_HOME_OVERRIDE".into(), "~/moved".into());
    let source = environment.source("droid").unwrap();
    assert_eq!(source.data_root, temp.path().join("moved/.factory"));
    let main = fixture(&source.data_root);
    fs::remove_file(source.scan_path.join(format!("{SUBAGENT}.jsonl"))).unwrap();
    let mut scanner = AgentScanner::new(
        source,
        temp.path().join("cache.db"),
        Arc::new(Pricing::bundled()),
    );
    let mut initial = scanner.refresh(None).unwrap();
    assert_eq!(initial.sessions.len(), 1);
    let reference = initial.sessions[0].head.reference.clone();
    initial.on_reject.take();

    let settings = main.with_extension("settings.json");
    write(
        &settings,
        &[
            json!({"model":"claude-sonnet-4-5","tokenUsage":{"inputTokens":2000,"outputTokens":300,"cacheCreationTokens":0,"cacheReadTokens":0,"thinkingTokens":0}}),
        ],
    );
    let mut changed = scanner.refresh(Some(&[settings])).unwrap();
    assert!(changed.removed.is_empty());
    assert_eq!(changed.sessions[0].head.stats.total_input_tokens, 2000.0);
    changed.on_reject.take();

    fs::write(&main, "broken\n").unwrap();
    assert!(scanner.refresh(Some(std::slice::from_ref(&main))).is_err());
    fs::remove_file(&main).unwrap();
    let removed = scanner.refresh(Some(&[main])).unwrap();
    assert_eq!(removed.removed, [reference]);
}

#[test]
fn reads_agent_turn_figures_by_model_and_ignores_child_usage() {
    let temp = tempfile::tempdir().unwrap();
    let factory = temp.path().join(".factory");
    write(
        &factory.join("settings.json"),
        &[json!({
            "customModels": [
                {"id": "custom:Sonnet-[Proxy]-0", "model": "claude-sonnet-4-5"}
            ]
        })],
    );
    let scan_root = factory.join("sessions");

    let by_model_id = "d0000000-0000-4000-8000-00000000001a";
    write(
        &scan_root.join(format!("-tmp-droid/{by_model_id}.jsonl")),
        &[
            json!({"type":"session_start","id":by_model_id,"cwd":"/tmp/droid"}),
            record("u1", "2026-12-20T08:00:00.000Z", "user", json!("Ship it")),
            record(
                "a1",
                "2026-12-20T08:00:05.000Z",
                "assistant",
                json!("Working"),
            ),
            json!({
                "type": "agent_turn_figures",
                "turnId": "turn-1",
                "figures": {
                    "tokenUsage": {
                        "inputTokens": 9999,
                        "outputTokens": 9999,
                        "byModel": {
                            "custom:Sonnet-[Proxy]-0": {
                                "inputTokens": 100,
                                "outputTokens": 50,
                                "cacheCreationTokens": 10,
                                "cacheReadTokens": 1000,
                                "thinkingTokens": 20
                            },
                            "gpt-5": {
                                "inputTokens": 200,
                                "outputTokens": 40,
                                "cacheReadTokens": 100,
                                "thinkingTokens": 10
                            }
                        }
                    },
                    "childTokenUsage": {
                        "inputTokens": 50000,
                        "outputTokens": 10000,
                        "byModel": {
                            "gpt-5": {"inputTokens": 50000, "outputTokens": 10000}
                        }
                    }
                }
            }),
            json!({
                "type": "agent_turn_figures",
                "turnId": "turn-2",
                "figures": {
                    "tokenUsage": {
                        "byModel": {
                            "custom:Sonnet-[Proxy]-0": {
                                "inputTokens": 50,
                                "outputTokens": 25,
                                "cacheReadTokens": 500,
                                "thinkingTokens": 5
                            }
                        }
                    },
                    "childTokenUsage": {"inputTokens": 9999, "outputTokens": 9999}
                }
            }),
        ],
    );

    let fallback_id = "d0000000-0000-4000-8000-00000000001b";
    let fallback_path = scan_root.join(format!("-tmp-droid/{fallback_id}.jsonl"));
    write(
        &fallback_path,
        &[
            json!({"type":"session_start","id":fallback_id,"cwd":"/tmp/droid"}),
            record("u1", "2026-12-20T09:00:00.000Z", "user", json!("Fallback")),
            json!({
                "type": "agent_turn_figures",
                "turnId": "turn-1",
                "figures": {
                    "tokenUsage": {
                        "inputTokens": 80,
                        "outputTokens": 20,
                        "cacheReadTokens": 40,
                        "cacheCreationTokens": 10,
                        "thinkingTokens": 5,
                        "byModel": {}
                    },
                    "childTokenUsage": {"inputTokens": 4000, "outputTokens": 1000}
                }
            }),
        ],
    );
    write(
        &fallback_path.with_extension("settings.json"),
        &[
            json!({"model": "custom:Sonnet-[Proxy]-0", "tokenUsage": {"inputTokens": 0, "outputTokens": 0}}),
        ],
    );

    let pricing = Pricing::bundled();
    let sessions = scan(&scan_root, &factory, &pricing).unwrap();
    crate::pricing::assert_cached_repricing(|p| scan(&scan_root, &factory, p).unwrap());

    let by_model = sessions
        .iter()
        .find(|s| s.head.reference.session_id == by_model_id)
        .unwrap();
    // Sonnet: input = (100+1000+10) + (50+500) = 1660, output = 75 (total = 1735)
    // GPT-5:  input = 200+100 = 300, output = 40 (total = 340)
    assert_eq!(by_model.head.stats.total_input_tokens, 1960.0);
    assert_eq!(by_model.head.stats.total_output_tokens, 115.0);
    assert_eq!(by_model.head.stats.total_cache_read_tokens, Some(1600.0));
    assert_eq!(by_model.head.stats.total_cache_create_tokens, Some(10.0));
    assert_eq!(by_model.head.stats.cost_source, Some(CostSource::Estimated));
    assert_eq!(by_model.head.stats.cost_inputs.len(), 2);
    assert!(by_model.head.stats.cost_inputs.iter().all(|i| i.aggregate));
    assert!(by_model.head.stats.total_cost > 0.0);
    assert_eq!(
        by_model.head.model_usage,
        Some(BTreeMap::from([
            ("claude-sonnet-4-5".into(), 1735.0),
            ("gpt-5".into(), 340.0),
        ]))
    );

    let fallback = sessions
        .iter()
        .find(|s| s.head.reference.session_id == fallback_id)
        .unwrap();
    assert_eq!(fallback.head.stats.total_input_tokens, 130.0);
    assert_eq!(fallback.head.stats.total_output_tokens, 20.0);
    assert_eq!(fallback.head.stats.total_cache_read_tokens, Some(40.0));
    assert_eq!(fallback.head.stats.total_cache_create_tokens, Some(10.0));
    assert_eq!(
        fallback.head.model_usage,
        Some(BTreeMap::from([("claude-sonnet-4-5".into(), 150.0)]))
    );
    assert_eq!(fallback.head.stats.cost_source, Some(CostSource::Estimated));
}

#[test]
fn prefers_settings_token_usage_over_agent_turn_figures() {
    let temp = tempfile::tempdir().unwrap();
    let factory = temp.path().join(".factory");
    let scan_root = factory.join("sessions");
    let path = scan_root.join(format!("-tmp-droid/{MAIN}.jsonl"));
    write(
        &path,
        &[
            json!({"type":"session_start","id":MAIN,"cwd":"/tmp/droid"}),
            record("u1", "2026-12-20T08:00:00.000Z", "user", json!("Check")),
            json!({
                "type": "agent_turn_figures",
                "turnId": "turn-1",
                "figures": {
                    "tokenUsage": {
                        "byModel": {
                            "gpt-5": {"inputTokens": 9000, "outputTokens": 1000}
                        }
                    }
                }
            }),
        ],
    );
    write(
        &path.with_extension("settings.json"),
        &[json!({
            "model": "claude-sonnet-4-5",
            "tokenUsage": {
                "inputTokens": 100,
                "outputTokens": 50,
                "cacheCreationTokens": 10,
                "cacheReadTokens": 1000,
                "thinkingTokens": 20
            }
        })],
    );

    let sessions = scan(&scan_root, &factory, &Pricing::bundled()).unwrap();
    assert_eq!(sessions.len(), 1);
    let stats = &sessions[0].head.stats;
    assert_eq!(stats.total_input_tokens, 1110.0);
    assert_eq!(stats.total_output_tokens, 50.0);
    assert_eq!(
        sessions[0].head.model_usage,
        Some(BTreeMap::from([("claude-sonnet-4-5".into(), 1160.0)]))
    );
}

#[test]
fn parses_header_aliases_stream_json_and_tool_records() {
    let temp = tempfile::tempdir().unwrap();
    let factory = temp.path().join(".factory");
    let scan_root = factory.join("sessions");

    let stream_id = "d0000000-0000-4000-8000-00000000002a";
    write(
        &scan_root.join(format!("{stream_id}.jsonl")),
        &[
            json!({"type":"system","session_id":stream_id,"working_directory":"/work/stream"}),
            json!({"type":"message","id":"sys1","timestamp":"2026-12-20T10:00:00.000Z","role":"SYSTEM","text":"Internal prompt"}),
            json!({"type":"message","id":"u1","timestamp":"2026-12-20T10:00:01.000Z","role":"USER","text":"Run checks"}),
            json!({"type":"tool_call","id":"tc1","timestamp":"2026-12-20T10:00:02.000Z","toolName":"Execute","parameters":{"command":"cargo test"}}),
            json!({"type":"tool_result","id":"tr1","toolCallId":"tc1","timestamp":"2026-12-20T10:00:03.000Z","value":{"stderr":"boom","exitCode":2}}),
            json!({"type":"toolCall","tool_call_id":"tc2","timestamp":"2026-12-20T10:00:04.000Z","name":"Read","input":{"file_path":"/work/stream/a.rs"}}),
            json!({"type":"toolResult","tool_call_id":"tc2","timestamp":"2026-12-20T10:00:05.000Z","isError":"true","value":"denied"}),
            json!({"type":"tool_call","toolCallID":"tc3","timestamp":"2026-12-20T10:00:06.000Z","tool_name":"Execute","input":{"command":"echo ok"}}),
            json!({"type":"tool_result","toolCallID":"tc3","timestamp":"2026-12-20T10:00:07.000Z","exit_code":0,"value":"Error: prose is not an error"}),
            json!({"type":"message","id":"a1","timestamp":"2026-12-20T10:00:08.000Z","role":"ASSISTANT","text":"Finished"}),
        ],
    );

    let camel_id = "d0000000-0000-4000-8000-00000000002b";
    write(
        &scan_root.join(format!("{camel_id}.jsonl")),
        &[
            json!({"type":"session_start","id":camel_id,"workingDirectory":"/work/camel"}),
            record("u1", "2026-12-20T11:00:00.000Z", "User", json!("Inspect")),
            record(
                "a1",
                "2026-12-20T11:00:01.000Z",
                "Assistant",
                json!([
                    {"type":"toolCall","id":"c1","name":"Execute","arguments":{"command":"ls"}},
                    {"type":"toolCall","id":"c2","name":"Execute","arguments":{"command":"pwd"}}
                ]),
            ),
            json!({
                "type":"message",
                "id":"tr1",
                "timestamp":"2026-12-20T11:00:02.000Z",
                "message":{"role":"toolResult","toolCallId":"c1","content":"failed","exit_code":1}
            }),
            json!({
                "type":"message",
                "id":"tr2",
                "timestamp":"2026-12-20T11:00:03.000Z",
                "message":{"role":"TOOL_RESULT","tool_call_id":"c2","content":"ok","exitCode":1.5}
            }),
        ],
    );

    // Non-Droid JSONL and system records without session_id/sessionId must be ignored.
    write(
        &scan_root.join("system-without-id.jsonl"),
        &[
            json!({"type":"system","content":"generic system line"}),
            record("u1", "2026-12-20T12:00:00.000Z", "user", json!("Ignored")),
        ],
    );
    write(
        &scan_root.join("arbitrary.jsonl"),
        &[record(
            "u1",
            "2026-12-20T12:00:00.000Z",
            "user",
            json!("Not droid"),
        )],
    );

    let sessions = scan(&scan_root, &factory, &Pricing::bundled()).unwrap();
    assert_eq!(sessions.len(), 2);

    let stream = sessions
        .iter()
        .find(|s| s.head.reference.session_id == stream_id)
        .unwrap();
    assert_eq!(stream.head.directory, "/work/stream");
    assert_eq!(stream.head.title, "Run checks");
    assert_eq!(stream.detail.messages.len(), 3);
    assert_eq!(stream.detail.messages[1].parts.len(), 3);
    let statuses: Vec<_> = stream.detail.messages[1]
        .parts
        .iter()
        .map(|part| match part {
            MessagePart::Tool { tool, state, .. } => (tool.as_str(), state.status),
            _ => panic!("expected tool part"),
        })
        .collect();
    assert_eq!(
        statuses,
        vec![
            ("Execute", ToolPartStatus::Error),
            ("Read", ToolPartStatus::Error),
            ("Execute", ToolPartStatus::Completed),
        ]
    );

    let camel = sessions
        .iter()
        .find(|s| s.head.reference.session_id == camel_id)
        .unwrap();
    assert_eq!(camel.head.directory, "/work/camel");
    assert_eq!(camel.detail.messages.len(), 2);
    let camel_statuses: Vec<_> = camel.detail.messages[1]
        .parts
        .iter()
        .map(|part| match part {
            MessagePart::Tool { state, .. } => state.status,
            _ => panic!("expected tool part"),
        })
        .collect();
    assert_eq!(
        camel_statuses,
        vec![ToolPartStatus::Error, ToolPartStatus::Completed]
    );
}
