use chrono::DateTime;
use codesesh_core::{
    agents::ParsedSession,
    model::{
        CostSource, DetailFreshness, Message, MessagePart, MessageTokens, ProjectIdentity, Role,
        SessionDetail, SessionHead, SessionReference, SessionStats,
    },
    storage::Cache,
};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

fn ts(rfc3339: &str) -> f64 {
    DateTime::parse_from_rfc3339(rfc3339)
        .unwrap()
        .timestamp_millis() as f64
}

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
fn assistant_msg(
    id: &str,
    time_created: f64,
    model: &str,
    input: f64,
    output: f64,
    cache_read: f64,
    cache_create: f64,
    cost: f64,
    cost_source: CostSource,
) -> Message {
    Message {
        cost_inputs: Vec::new(),
        id: id.into(),
        role: Role::Assistant,
        agent: None,
        time_created,
        time_completed: Some(time_created + 1000.0),
        mode: None,
        model: Some(model.into()),
        provider: None,
        tokens: Some(MessageTokens {
            input: Some(input),
            output: Some(output),
            reasoning: None,
            cache_read: (cache_read > 0.0).then_some(cache_read),
            cache_create: (cache_create > 0.0).then_some(cache_create),
            cache_create_1h: None,
        }),
        cost: Some(cost),
        cost_source: Some(cost_source),
        cost_breakdown: None,
        parts: vec![MessagePart::Text {
            text: "ok".into(),
            time_created: Some(time_created),
        }],
        subagent_id: None,
        nickname: None,
        automated: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_session(
    agent_name: &str,
    session_id: &str,
    title: &str,
    directory: &str,
    time_created: f64,
    time_updated: f64,
    messages: Vec<Message>,
) -> ParsedSession {
    let mut input = 0.0;
    let mut output = 0.0;
    let mut cache_read = 0.0;
    let mut cache_create = 0.0;
    let mut total_cost = 0.0;
    let mut has_estimated = false;
    for msg in &messages {
        if let Some(tokens) = &msg.tokens {
            input += tokens.input.unwrap_or(0.0);
            output += tokens.output.unwrap_or(0.0);
            cache_read += tokens.cache_read.unwrap_or(0.0);
            cache_create += tokens.cache_create.unwrap_or(0.0);
        }
        if let Some(cost) = msg.cost {
            total_cost += cost;
            if msg.cost_source == Some(CostSource::Estimated) {
                has_estimated = true;
            }
        }
    }
    let cost_source = (total_cost > 0.0).then_some(if has_estimated {
        CostSource::Estimated
    } else {
        CostSource::Recorded
    });
    let reference = SessionReference {
        source_node_id: "local".into(),
        agent_name: agent_name.into(),
        session_id: session_id.into(),
    };
    let head = SessionHead {
        version: None,
        summary_files: None,
        reference,
        title: title.into(),
        directory: directory.into(),
        display_title: None,
        parent_reference: None,
        project_identity: ProjectIdentity {
            kind: "path".into(),
            key: directory.into(),
            display_name: directory.rsplit('/').next().unwrap_or(directory).into(),
        },
        recorded_git_remotes: Vec::new(),
        project_identity_resolver_revision: None,
        project_identity_input_signature: None,
        time_created,
        time_updated,
        stats: SessionStats {
            cost_inputs: Vec::new(),
            message_count: messages.len(),
            total_input_tokens: input,
            total_output_tokens: output,
            total_cost,
            cost_source,
            total_tokens: Some(input + output),
            total_cache_read_tokens: (cache_read > 0.0).then_some(cache_read),
            total_cache_create_tokens: (cache_create > 0.0).then_some(cache_create),
        },
        model_usage: None,
        smart_tags: Vec::new(),
        smart_tags_source_updated_at: None,
        smart_tags_classifier_revision: None,
    };
    let detail = SessionDetail {
        head: head.clone(),
        messages,
        detail_freshness: DetailFreshness::Fresh,
        message_cursor: None,
        message_update: None,
        file_activity: Vec::new(),
    };
    ParsedSession {
        head,
        source: PathBuf::from(format!("/fixture/{agent_name}/{session_id}.jsonl")),
        detail,
    }
}

fn populate_usage_cache(home: &Path) {
    let db_path = home.join(".codesesh/codesesh.db");
    let mut cache = Cache::open(Some(&db_path)).unwrap();

    // Session 1: claudecode in /work/alpha, two messages across UTC day/week boundary:
    // 2026-03-01T23:30:00Z (Sunday W09 in UTC, Monday W10 in Asia/Tokyo)
    // 2026-03-02T10:00:00Z (Monday W10 in both)
    let s1 = build_session(
        "claudecode",
        "claude-1",
        "Refactor parser",
        "/work/alpha",
        ts("2026-03-01T23:00:00Z"),
        ts("2026-03-02T10:05:00Z"),
        vec![
            assistant_msg(
                "m1",
                ts("2026-03-01T23:30:00Z"),
                "claude-sonnet-4",
                1000.0,
                200.0,
                600.0,
                100.0,
                0.20,
                CostSource::Recorded,
            ),
            assistant_msg(
                "m2",
                ts("2026-03-02T10:00:00Z"),
                "claude-opus-4",
                500.0,
                100.0,
                200.0,
                0.0,
                0.30,
                CostSource::Recorded,
            ),
        ],
    );

    // Session 2: codex in /work/beta, April 2026, estimated cost
    let s2 = build_session(
        "codex",
        "codex-1",
        "Add tests",
        "/work/beta",
        ts("2026-04-05T11:55:00Z"),
        ts("2026-04-05T12:00:00Z"),
        vec![assistant_msg(
            "m3",
            ts("2026-04-05T12:00:00Z"),
            "gpt-5",
            800.0,
            150.0,
            300.0,
            0.0,
            0.12,
            CostSource::Estimated,
        )],
    );

    let mut sessions = vec![s1, s2];
    cache.publish(&mut sessions).unwrap();
}

#[test]
fn usage_modes_tables_breakdown_and_json() {
    let dir = tempfile::tempdir().unwrap();
    populate_usage_cache(dir.path());

    // Default mode (daily) plain text table
    let default_out = run_cli(
        dir.path(),
        &[
            "usage",
            "--timezone",
            "UTC",
            "--from",
            "2026-03-01",
            "--to",
            "2026-04-30",
        ],
    );
    assert!(
        default_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&default_out.stderr)
    );
    let stdout = String::from_utf8(default_out.stdout).unwrap();
    assert!(stdout.contains("Date"));
    assert!(stdout.contains("2026-03-01"));
    assert!(stdout.contains("2026-03-02"));
    assert!(stdout.contains("2026-04-05"));
    assert!(stdout.contains("Total"));
    assert!(stdout.contains("$0.5000"));
    assert!(stdout.contains("~$0.1200"));
    assert!(stdout.contains("~$0.6200"));
    assert!(stdout.contains("Note: ~ indicates estimated cost."));

    // Daily with --breakdown and --json
    let daily_json_out = run_cli(
        dir.path(),
        &[
            "usage",
            "daily",
            "--breakdown",
            "--timezone",
            "UTC",
            "--from",
            "2026-03-01",
            "--to",
            "2026-04-30",
            "--json",
        ],
    );
    assert!(daily_json_out.status.success());
    let daily_json: Value = serde_json::from_slice(&daily_json_out.stdout).unwrap();
    assert_eq!(daily_json["mode"], "daily");
    assert_eq!(daily_json["timeZone"], "UTC");
    assert_eq!(daily_json["totals"]["sessions"], 2);
    assert!((daily_json["totals"]["costRecorded"].as_f64().unwrap() - 0.50).abs() < 1e-9);
    assert!((daily_json["totals"]["costEstimated"].as_f64().unwrap() - 0.12).abs() < 1e-9);
    assert!((daily_json["totals"]["totalCost"].as_f64().unwrap() - 0.62).abs() < 1e-9);
    let buckets = daily_json["buckets"].as_array().unwrap();
    assert_eq!(buckets.len(), 3);
    assert_eq!(buckets[0]["period"], "2026-03-01");
    assert_eq!(buckets[0]["models"][0]["model"], "claude-sonnet-4");
    assert_eq!(buckets[1]["period"], "2026-03-02");
    assert_eq!(buckets[1]["models"][0]["model"], "claude-opus-4");
    assert_eq!(buckets[2]["period"], "2026-04-05");
    assert_eq!(buckets[2]["models"][0]["model"], "gpt-5");

    // Weekly with timezone shift: UTC has W09 + W10 + W14; Asia/Tokyo merges Mar 1 23:30Z into W10
    let utc_weekly: Value = serde_json::from_slice(
        &run_cli(
            dir.path(),
            &[
                "usage",
                "weekly",
                "--timezone",
                "UTC",
                "--from",
                "2026-03-01",
                "--to",
                "2026-04-30",
                "--json",
            ],
        )
        .stdout,
    )
    .unwrap();
    let utc_weeks: Vec<&str> = utc_weekly["buckets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["period"].as_str().unwrap())
        .collect();
    assert_eq!(utc_weeks, vec!["2026-W09", "2026-W10", "2026-W14"]);

    let tokyo_weekly: Value = serde_json::from_slice(
        &run_cli(
            dir.path(),
            &[
                "usage",
                "weekly",
                "--timezone",
                "Asia/Tokyo",
                "--from",
                "2026-03-01",
                "--to",
                "2026-04-30",
                "--json",
            ],
        )
        .stdout,
    )
    .unwrap();
    let tokyo_weeks: Vec<&str> = tokyo_weekly["buckets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["period"].as_str().unwrap())
        .collect();
    assert_eq!(tokyo_weeks, vec!["2026-W10", "2026-W14"]);

    // Monthly
    let monthly_out = run_cli(
        dir.path(),
        &[
            "usage",
            "monthly",
            "--timezone",
            "UTC",
            "--from",
            "2026-03-01",
            "--to",
            "2026-04-30",
            "--json",
        ],
    );
    assert!(monthly_out.status.success());
    let monthly_json: Value = serde_json::from_slice(&monthly_out.stdout).unwrap();
    let months: Vec<&str> = monthly_json["buckets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["period"].as_str().unwrap())
        .collect();
    assert_eq!(months, vec!["2026-03", "2026-04"]);

    // Session mode with --limit 1 and --breakdown (table + JSON)
    let session_table = run_cli(
        dir.path(),
        &[
            "usage",
            "session",
            "--limit",
            "1",
            "--timezone",
            "UTC",
            "--from",
            "2026-03-01",
            "--to",
            "2026-04-30",
        ],
    );
    assert!(session_table.status.success());
    let session_stdout = String::from_utf8(session_table.stdout).unwrap();
    assert!(session_stdout.contains("1/2 sessions"));
    assert!(
        session_stdout
            .contains("Note: Showing top 1 of 2 sessions; totals reflect all 2 sessions.")
    );

    let session_out = run_cli(
        dir.path(),
        &[
            "usage",
            "session",
            "--limit",
            "1",
            "--breakdown",
            "--timezone",
            "UTC",
            "--from",
            "2026-03-01",
            "--to",
            "2026-04-30",
            "--json",
        ],
    );
    assert!(session_out.status.success());
    let session_json: Value = serde_json::from_slice(&session_out.stdout).unwrap();
    assert_eq!(session_json["mode"], "session");
    assert!(session_json.get("buckets").is_none());
    let sessions = session_json["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0]["ref"], "claudecode://claude-1");
    assert_eq!(sessions[0]["models"].as_array().unwrap().len(), 2);

    // TZ environment variable aligns window resolution and period bucketing when --timezone is omitted
    let tz_env_out = base_command(dir.path())
        .env("TZ", "Asia/Tokyo")
        .args([
            "usage",
            "weekly",
            "--from",
            "2026-03-01",
            "--to",
            "2026-04-30",
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(tz_env_out.status.success());
    let tz_env_json: Value = serde_json::from_slice(&tz_env_out.stdout).unwrap();
    assert_eq!(tz_env_json["timeZone"], "Asia/Tokyo");
    let tz_env_weeks: Vec<&str> = tz_env_json["buckets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["period"].as_str().unwrap())
        .collect();
    assert_eq!(tz_env_weeks, vec!["2026-W10", "2026-W14"]);

    // Filter by --agent and --cwd
    let filtered_out = run_cli(
        dir.path(),
        &[
            "usage",
            "daily",
            "--agent",
            "codex",
            "--cwd",
            "/work/beta",
            "--timezone",
            "UTC",
            "--from",
            "2026-03-01",
            "--to",
            "2026-04-30",
            "--json",
        ],
    );
    assert!(filtered_out.status.success());
    let filtered_json: Value = serde_json::from_slice(&filtered_out.stdout).unwrap();
    assert_eq!(filtered_json["totals"]["sessions"], 1);
    assert!((filtered_json["totals"]["totalCost"].as_f64().unwrap() - 0.12).abs() < 1e-9);
}

#[test]
fn empty_cache_and_no_cache_and_legacy_json_scan() {
    let dir = tempfile::tempdir().unwrap();

    // Empty cache: plain text table exits 0 with unknown total cost rendered as "-"
    let empty_table = run_cli(dir.path(), &["usage", "daily", "--timezone", "UTC"]);
    assert!(empty_table.status.success());
    let stdout = String::from_utf8(empty_table.stdout).unwrap();
    assert!(stdout.contains("Date"));
    assert!(stdout.contains("Total"));
    assert!(!stdout.contains("$0.0000"));

    // Empty cache: --json exits 0 with empty sessions and null totalCost
    let empty_json_out = run_cli(
        dir.path(),
        &[
            "usage",
            "session",
            "--no-cache",
            "--timezone",
            "UTC",
            "--json",
        ],
    );
    assert!(empty_json_out.status.success());
    let empty_json: Value = serde_json::from_slice(&empty_json_out.stdout).unwrap();
    assert_eq!(empty_json["mode"], "session");
    assert_eq!(empty_json["totals"]["sessions"], 0);
    assert!(empty_json["totals"]["totalCost"].is_null());
    assert!(empty_json["sessions"].as_array().unwrap().is_empty());
    // --no-cache must not create persistent cache
    assert!(!dir.path().join(".codesesh/codesesh.db").exists());

    // Existing `codesesh --json` behavior preserved (returns raw scan JSON with `agents` and `sessions`)
    let legacy_out = run_cli(dir.path(), &["--json", "--no-cache"]);
    assert!(legacy_out.status.success());
    let legacy_json: Value = serde_json::from_slice(&legacy_out.stdout).unwrap();
    assert!(legacy_json.get("agents").is_some());
    assert!(legacy_json.get("sessions").is_some());
    assert!(legacy_json.get("totals").is_none());
}
