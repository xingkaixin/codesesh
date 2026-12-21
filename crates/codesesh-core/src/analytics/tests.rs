use super::*;
use crate::model::{ProjectIdentity, SessionReference, SessionStats};

fn head(id: &str, parent: Option<&str>, time: i64) -> SessionHead {
    SessionHead {
        version: None,
        summary_files: None,
        reference: SessionReference {
            source_node_id: crate::model::local_source_node_id(),
            agent_name: "codex".into(),
            session_id: id.into(),
        },
        title: id.into(),
        directory: "/project".into(),
        display_title: None,
        parent_reference: parent.map(|id| SessionReference {
            source_node_id: crate::model::local_source_node_id(),
            agent_name: "codex".into(),
            session_id: id.into(),
        }),
        project_identity: ProjectIdentity {
            kind: "path".into(),
            key: "/project".into(),
            display_name: "project".into(),
        },
        recorded_git_remotes: Vec::new(),
        project_identity_resolver_revision: None,
        project_identity_input_signature: None,
        time_created: time as f64,
        time_updated: time as f64,
        stats: SessionStats {
            message_count: 1,
            total_input_tokens: 10.0,
            total_output_tokens: 2.0,
            total_cost: 1.0,
            ..SessionStats::default()
        },
        model_usage: None,
        smart_tags: vec![],
        smart_tags_source_updated_at: None,
        smart_tags_classifier_revision: None,
    }
}

#[test]
fn descendants_follow_parent_window_and_cycle_becomes_orphans() {
    let sessions = vec![
        head("parent", None, 200),
        head("child", Some("parent"), 500),
        head("a", Some("b"), 100),
        head("b", Some("a"), 300),
    ];
    let filtered = crate::session_list::filter_activity_window(&sessions, Some(150.0), Some(250.0));
    assert_eq!(
        filtered
            .iter()
            .map(|s| s.title.as_str())
            .collect::<Vec<_>>(),
        vec!["parent", "child"]
    );
    let tree = SessionTree::new(&sessions);
    assert_eq!(tree.entries, vec![0, 2, 3]);
}

#[test]
fn dashboard_includes_descendants_but_counts_only_entries() {
    let sessions = vec![
        head("parent", None, 200),
        head("child", Some("parent"), 500),
    ];
    let names = vec!["codex".into()];
    let scope = DashboardScope::default();
    let result = dashboard(
        &sessions,
        &DashboardOptions {
            by_agent_names: &names,
            scope: &scope,
            from: Some(150.0),
            to: 250.0,
            agent_info: None,
            compare: None,
            cost_facts: None,
            time_zone: &"UTC".parse().unwrap(),
        },
    );
    assert_eq!(result["totals"]["sessions"], 1);
    assert_eq!(result["totals"]["messages"], 2);
    assert_eq!(result["totals"]["tokens"], 24.0);
    assert_eq!(result["totals"]["cost"], 2.0);
    assert_eq!(result["modelCost"], Value::Null);
}

#[test]
fn reconciled_messages_attribute_cost_to_message_time() {
    let mut session = head("parent", None, 500);
    session.stats.message_count = 1;
    let reference = session.reference.clone();
    let facts = DashboardCostFacts {
        messages: vec![MessageCostFact {
            reference: reference.clone(),
            time: 200.0,
            message_count: 1,
            model: Some("model".into()),
            input_tokens: 10.0,
            output_tokens: 2.0,
            reasoning_tokens: 0.0,
            cache_read_tokens: 0.0,
            cache_create_tokens: 0.0,
            cost: 1.0,
            cost_source: None,
        }],
        sessions: vec![SessionCostSummary {
            reference,
            message_count: 1,
            untimed_message_count: 0,
            input_tokens: 10.0,
            output_tokens: 2.0,
            reasoning_tokens: 0.0,
            cache_read_tokens: 0.0,
            cache_create_tokens: 0.0,
            untimed_input_tokens: 0.0,
            untimed_output_tokens: 0.0,
            untimed_reasoning_tokens: 0.0,
            untimed_cache_read_tokens: 0.0,
            untimed_cache_create_tokens: 0.0,
            message_cost: 1.0,
            untimed_message_cost: 0.0,
            model_costs: vec![],
        }],
    };
    let names = vec!["codex".into()];
    let scope = DashboardScope::default();
    let facts = CostFactsIndex::from(facts);
    let result = dashboard(
        &[session],
        &DashboardOptions {
            by_agent_names: &names,
            scope: &scope,
            from: Some(150.0),
            to: 250.0,
            agent_info: None,
            compare: None,
            cost_facts: Some(&facts),
            time_zone: &"UTC".parse().unwrap(),
        },
    );
    assert_eq!(result["totals"]["sessions"], 0);
    assert_eq!(result["totals"]["messages"], 1);
    assert_eq!(result["totals"]["tokens"], 12.0);
    assert_eq!(result["totals"]["cost"], 1.0);
    assert_eq!(result["modelCost"][0]["costRecorded"], 1.0);
}

fn dashboard(sessions: &[SessionHead], options: &DashboardOptions<'_>) -> Value {
    serde_json::to_value(build_dashboard(sessions, options).unwrap()).unwrap()
}

#[test]
fn sqlite_facts_and_active_hours_respect_effective_time_and_automation() {
    let time = chrono::DateTime::parse_from_rfc3339("2026-03-08T07:30:00Z")
        .unwrap()
        .timestamp_millis();
    let mut session = head("database", None, time);
    session.stats.message_count = 3;
    let message = json!({"id":"user","role":"user","agent":null,"time_created":time-500,"time_completed":time as f64+1000.25,"mode":null,"model":"model","provider":null,"tokens":{"input":10.8,"output":2},"cost":1,"parts":[]});
    let mut automated = message.clone();
    automated["id"] = json!("automated");
    automated["automated"] = json!(true);
    let mut assistant = message.clone();
    assistant["id"] = json!("assistant");
    assistant["role"] = json!("assistant");
    let detail=serde_json::from_value(json!({"reference":session.reference,"title":session.title,"directory":session.directory,"project_identity":session.project_identity,"time_created":time,"time_updated":time,"stats":session.stats,"smart_tags":[],"messages":[message,automated,assistant],"detail_freshness":"fresh","file_activity":[]})).unwrap();
    let mut parsed = vec![crate::agents::ParsedSession {
        head: session.clone(),
        source: "/fixture/not-required".into(),
        detail,
    }];
    let mut cache = crate::storage::Cache::open(None).unwrap();
    cache.publish(&mut parsed).unwrap();
    let facts = load_cost_facts(
        cache.connection(),
        Some(time as f64),
        Some((time + 1001) as f64),
        true,
    )
    .unwrap();
    assert_eq!(facts.messages.len(), 1);
    assert_eq!(facts.messages[0].time, time as f64);
    assert_eq!(facts.messages[0].message_count, 3);
    assert_eq!(facts.messages[0].input_tokens, 30.0);
    assert_eq!(facts.sessions[0].input_tokens, 30.0);
    let outside = load_cost_facts(cache.connection(), None, Some((time - 1) as f64), true).unwrap();
    assert!(outside.messages.is_empty());
    assert_eq!(outside.sessions.len(), 1);
    let hours = active_hours(
        cache.connection(),
        &[session],
        &DashboardScope::default(),
        None,
        (time + 1000) as f64,
        "America/New_York".parse().unwrap(),
    )
    .unwrap();
    assert_eq!(hours.counts[1], 1);
    assert_eq!(hours.counts.iter().sum::<usize>(), 1);
}

#[test]
fn scoped_facts_preserve_descendants_and_reconciliation_without_reading_other_sources() {
    const BUCKET: i64 = 900_000;
    let mut parent = head("shared", None, 2 * BUCKET + 1_000);
    parent.reference.source_node_id = "worker-a".into();
    let mut child = head("child", None, 5 * BUCKET);
    child.reference.source_node_id = "worker-a".into();
    child.reference.agent_name = "claudecode".into();
    child.project_identity.key = "/child-project".into();
    child.parent_reference = Some(parent.reference.clone());
    let mut historical = head("historical", None, 9 * BUCKET);
    historical.reference.source_node_id = "worker-a".into();
    let local = head("shared", None, 2 * BUCKET + 1_000);
    let mut outside = head("outside", None, 2 * BUCKET + 1_000);
    outside.reference.source_node_id = "worker-a".into();
    outside.project_identity.key = "/other-project".into();
    let mut parsed: Vec<_> = [parent, child, historical, local, outside]
        .into_iter()
        .map(|mut head| {
            let times = if head.reference.session_id == "child" { vec![0] } else { vec![BUCKET, 2 * BUCKET] };
            head.stats.message_count = times.len();
            head.stats.total_input_tokens = times.len() as f64 * 10.0;
            head.stats.total_output_tokens = times.len() as f64 * 2.0;
            head.stats.total_cost = times.len() as f64;
            let messages: Vec<_> = times.into_iter().enumerate().map(|(index, time)| {
                json!({"id":format!("message-{index}"),"role":"user","agent":null,"time_created":time,"time_completed":null,"mode":null,"model":"model","provider":null,"tokens":{"input":10,"output":2},"cost":1,"parts":[]})
            }).collect();
            let mut detail = serde_json::to_value(&head).unwrap();
            detail["messages"] = json!(messages);
            detail["detail_freshness"] = json!("fresh");
            detail["file_activity"] = json!([]);
            crate::agents::ParsedSession {
                head,
                source: "/fixture/not-required".into(),
                detail: serde_json::from_value(detail).unwrap(),
            }
        }).collect();
    let mut cache = crate::storage::Cache::open(None).unwrap();
    cache.publish(&mut parsed).unwrap();
    let sessions: Vec<_> = cache
        .snapshot()
        .unwrap()
        .into_iter()
        .filter(|head| head.reference.source_node_id == "worker-a")
        .collect();
    let scope = DashboardScope {
        agent: Some("codex".into()),
        project_kind: Some("path".into()),
        project_key: Some("/project".into()),
    };
    let (from, to) = ((2 * BUCKET) as f64, (3 * BUCKET - 1) as f64);
    let all = load_cost_facts(cache.connection(), Some(BUCKET as f64), Some(to), true).unwrap();
    let scoped = load_scoped_cost_facts(
        cache.connection(),
        &sessions,
        &scope,
        Some(BUCKET as f64),
        Some(to),
        true,
    )
    .unwrap();
    assert_eq!(scoped.sessions.len(), 3);
    assert_eq!(scoped.messages.len(), 4);
    assert!(
        scoped
            .sessions
            .iter()
            .any(|summary| summary.reference.agent_name == "claudecode")
    );
    assert!(
        scoped
            .sessions
            .iter()
            .all(|summary| summary.reference.source_node_id == "worker-a")
    );
    let (all, scoped) = (CostFactsIndex::from(all), CostFactsIndex::from(scoped));
    let options = DashboardOptions {
        by_agent_names: &["codex".into(), "claudecode".into()],
        scope: &scope,
        from: Some(from),
        to,
        agent_info: None,
        compare: Some((BUCKET as f64, from - 1.0)),
        cost_facts: Some(&all),
        time_zone: &"UTC".parse().unwrap(),
    };
    let expected = dashboard(&sessions, &options);
    let actual = dashboard(
        &sessions,
        &DashboardOptions {
            cost_facts: Some(&scoped),
            ..options
        },
    );
    assert_eq!(actual, expected);
    assert_eq!(actual["totals"]["cost"], 3.0);
    let hours = active_hours(
        cache.connection(),
        &sessions,
        &scope,
        Some(from),
        to,
        "UTC".parse().unwrap(),
    )
    .unwrap();
    assert_eq!(hours.counts.iter().sum::<usize>(), 2);
    let empty = load_scoped_cost_facts(cache.connection(), &[], &scope, None, None, true).unwrap();
    assert!(empty.sessions.is_empty());
    assert!(empty.messages.is_empty());
}

#[test]
fn bucketed_facts_match_message_facts_on_aligned_windows() {
    const BUCKET: i64 = 900_000;
    const DAY: i64 = 86_400_000;
    let start = chrono::DateTime::parse_from_rfc3339("2026-03-08T00:00:00Z")
        .unwrap()
        .timestamp_millis();
    let spec = [
        (-1, "m1", "recorded", 7, 0, 0.5),
        (0, "m1", "recorded", 10, 4, 1.0),
        (10_000, "m2", "estimated", 3, 0, 0.25),
        (BUCKET - 1, "m1", "recorded", 5, 1, 0.125),
        (BUCKET, "m1", "", 6, 0, 0.0625),
        (DAY + 300_000, "m2", "recorded", 20, 8, 2.0),
        (2 * DAY, "m1", "estimated", 9, 0, 0.75),
    ];
    let mut session = head("buckets", None, start + DAY);
    session.stats = SessionStats {
        message_count: spec.len(),
        total_input_tokens: spec.iter().map(|m| m.3 as f64).sum(),
        total_output_tokens: 2.0 * spec.len() as f64,
        total_cache_read_tokens: Some(spec.iter().map(|m| m.4 as f64).sum()),
        total_cost: spec.iter().map(|m| m.5).sum(),
        ..SessionStats::default()
    };
    let messages: Vec<_> = spec.iter().enumerate().map(|(index, (offset, model, source, input, cache_read, cost))| {
        json!({"id":format!("m{index}"),"role":"assistant","agent":null,"time_created":start + offset,"time_completed":null,"mode":null,"model":model,"provider":null,"tokens":{"input":input,"output":2,"cache_read":cache_read},"cost":cost,"cost_source":(!source.is_empty()).then_some(source),"parts":[]})
    }).collect();
    let mut detail = serde_json::to_value(&session).unwrap();
    detail["messages"] = json!(messages);
    detail["detail_freshness"] = json!("fresh");
    detail["file_activity"] = json!([]);
    let mut cache = crate::storage::Cache::open(None).unwrap();
    cache
        .publish(&mut [crate::agents::ParsedSession {
            head: session.clone(),
            source: "/fixture/not-required".into(),
            detail: serde_json::from_value(detail).unwrap(),
        }])
        .unwrap();
    let stored = load_cost_facts(cache.connection(), None, None, true).unwrap();
    assert!(stored.messages.len() < spec.len());
    let per_message = CostFactsIndex::from(DashboardCostFacts {
        messages: spec
            .iter()
            .map(
                |(offset, model, source, input, cache_read, cost)| MessageCostFact {
                    reference: session.reference.clone(),
                    time: (start + offset) as f64,
                    message_count: 1,
                    model: Some(model.to_string()),
                    input_tokens: *input as f64,
                    output_tokens: 2.0,
                    reasoning_tokens: 0.0,
                    cache_read_tokens: *cache_read as f64,
                    cache_create_tokens: 0.0,
                    cost: *cost,
                    cost_source: match *source {
                        "recorded" => Some(crate::model::CostSource::Recorded),
                        "estimated" => Some(crate::model::CostSource::Estimated),
                        _ => None,
                    },
                },
            )
            .collect(),
        sessions: stored.sessions.clone(),
    });
    let bucketed = CostFactsIndex::from(stored);
    let sessions = cache.snapshot().unwrap();
    let names = vec!["codex".into()];
    let scope = DashboardScope::default();
    let projects = vec![json!({"identityKind":"path","identityKey":"/project"})];
    let utc = "UTC".parse().unwrap();
    for (from, to, compare) in [
        (
            Some(start as f64),
            (start + 2 * DAY - 1) as f64,
            Some(((start - 2 * DAY) as f64, (start - 1) as f64)),
        ),
        (None, (start + 3 * DAY) as f64, None),
    ] {
        let options = |facts| DashboardOptions {
            by_agent_names: &names,
            scope: &scope,
            from,
            to,
            agent_info: None,
            compare,
            cost_facts: Some(facts),
            time_zone: &utc,
        };
        assert_eq!(
            dashboard(&sessions, &options(&bucketed)),
            dashboard(&sessions, &options(&per_message))
        );
        assert_eq!(
            attach_project_metrics(&projects, &sessions, from, Some(to), Some(&bucketed)),
            attach_project_metrics(&projects, &sessions, from, Some(to), Some(&per_message))
        );
    }
}

#[test]
fn dashboard_prefers_non_fallback_project_name_outside_requested_window() {
    let mut older_named = head("older", None, 100);
    older_named.project_identity = ProjectIdentity {
        kind: "git_remote".into(),
        key: "github.com/xingkaixin/codesesh".into(),
        display_name: "codesesh-monorepo".into(),
    };
    let mut newer_fallback = head("newer", None, 500);
    newer_fallback.project_identity = ProjectIdentity {
        kind: "git_remote".into(),
        key: "github.com/xingkaixin/codesesh".into(),
        display_name: "codesesh".into(),
    };

    let scope = DashboardScope::default();
    let utc = "UTC".parse().unwrap();
    let options = DashboardOptions {
        by_agent_names: &["codex".into()],
        scope: &scope,
        from: Some(400.0),
        to: 600.0,
        agent_info: None,
        compare: None,
        cost_facts: None,
        time_zone: &utc,
    };
    let result = dashboard(&[older_named, newer_fallback], &options);
    assert_eq!(
        result["totals"]["latestActivityProject"],
        "codesesh-monorepo"
    );
    assert_eq!(result["perProject"][0]["displayName"], "codesesh-monorepo");
}

#[test]
fn load_scoped_cost_facts_matches_unfiltered_and_filtered_scopes() {
    const BUCKET: i64 = 900_000;
    let first = head("first", None, 2 * BUCKET);
    let mut second = head("second", None, 3 * BUCKET);
    second.reference.agent_name = "claudecode".into();
    second.project_identity.key = "/other".into();
    let mut parsed: Vec<_> = [first, second]
        .into_iter()
        .map(|mut head| {
            head.stats.message_count = 1;
            head.stats.total_input_tokens = 10.0;
            head.stats.total_output_tokens = 2.0;
            head.stats.total_cost = 1.5;
            let time = head.time_updated as i64;
            let mut detail = serde_json::to_value(&head).unwrap();
            detail["messages"] = json!([{
                "id": "m1",
                "role": "assistant",
                "agent": null,
                "time_created": time,
                "time_completed": null,
                "mode": null,
                "model": "model-a",
                "provider": null,
                "tokens": { "input": 10, "output": 2 },
                "cost": 1.5,
                "parts": []
            }]);
            detail["detail_freshness"] = json!("fresh");
            detail["file_activity"] = json!([]);
            crate::agents::ParsedSession {
                head,
                source: "/fixture/not-required".into(),
                detail: serde_json::from_value(detail).unwrap(),
            }
        })
        .collect();
    let mut cache = crate::storage::Cache::open(None).unwrap();
    cache.publish(&mut parsed).unwrap();
    let all_sessions = cache.snapshot().unwrap();
    let unfiltered = DashboardScope::default();
    let expected = load_cost_facts(cache.connection(), None, None, true).unwrap();

    // The scoped and unrestricted APIs agree on a complete snapshot.
    let actual = load_scoped_cost_facts(
        cache.connection(),
        &all_sessions,
        &unfiltered,
        None,
        None,
        true,
    )
    .unwrap();
    assert_eq!(actual.sessions.len(), expected.sessions.len());
    assert_eq!(actual.messages.len(), expected.messages.len());
    assert_eq!(
        serde_json::to_value(&actual.sessions).unwrap(),
        serde_json::to_value(&expected.sessions).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&actual.messages).unwrap(),
        serde_json::to_value(&expected.messages).unwrap()
    );

    // Duplicate entries in an unfiltered snapshot still match full cost facts.
    let duplicated = vec![
        all_sessions[0].clone(),
        all_sessions[0].clone(),
        all_sessions[1].clone(),
    ];
    let dup_actual = load_scoped_cost_facts(
        cache.connection(),
        &duplicated,
        &unfiltered,
        None,
        None,
        true,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(&dup_actual.sessions).unwrap(),
        serde_json::to_value(&expected.sessions).unwrap()
    );

    // Subsetted snapshot (e.g. query_scope filter) with unfiltered DashboardScope stays restricted.
    let codex_only: Vec<_> = all_sessions
        .iter()
        .filter(|s| s.reference.agent_name == "codex")
        .cloned()
        .collect();
    let subset_actual = load_scoped_cost_facts(
        cache.connection(),
        &codex_only,
        &unfiltered,
        None,
        None,
        true,
    )
    .unwrap();
    assert_eq!(subset_actual.sessions.len(), 1);
    assert_eq!(subset_actual.sessions[0].reference.agent_name, "codex");
    assert_eq!(subset_actual.messages.len(), 1);

    let mut absent = codex_only[0].clone();
    absent.reference.session_id = "absent".into();
    let stale = [codex_only[0].clone(), absent];
    for scope in [
        &unfiltered,
        &DashboardScope {
            agent: Some("codex".into()),
            ..Default::default()
        },
    ] {
        let facts =
            load_scoped_cost_facts(cache.connection(), &stale, scope, None, None, true).unwrap();
        assert_eq!(facts.sessions.len(), 1);
        assert_eq!(facts.sessions[0].reference, codex_only[0].reference);
    }

    // Filtered DashboardScope on full snapshot matches the same codex-only subset.
    let agent_scope = DashboardScope {
        agent: Some("codex".into()),
        ..DashboardScope::default()
    };
    let filtered_actual = load_scoped_cost_facts(
        cache.connection(),
        &all_sessions,
        &agent_scope,
        None,
        None,
        true,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(&filtered_actual.sessions).unwrap(),
        serde_json::to_value(&subset_actual.sessions).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&filtered_actual.messages).unwrap(),
        serde_json::to_value(&subset_actual.messages).unwrap()
    );

    // Non-matching scope and empty snapshot both return empty cost facts.
    let empty_scope = DashboardScope {
        agent: Some("missing".into()),
        ..DashboardScope::default()
    };
    let no_match = load_scoped_cost_facts(
        cache.connection(),
        &all_sessions,
        &empty_scope,
        None,
        None,
        true,
    )
    .unwrap();
    assert!(no_match.sessions.is_empty());
    assert!(no_match.messages.is_empty());

    let empty_slice =
        load_scoped_cost_facts(cache.connection(), &[], &unfiltered, None, None, true).unwrap();
    assert!(empty_slice.sessions.is_empty());
    assert!(empty_slice.messages.is_empty());
}

#[test]
fn count_agents_in_activity_window_matches_filter_activity_window() {
    let parent = head("parent", None, 200);
    let mut child = head("child", Some("parent"), 500);
    child.reference.agent_name = "claudecode".into();
    child.parent_reference = Some(parent.reference.clone());
    let mut orphan = head("orphan", None, 900);
    orphan.reference.agent_name = "claudecode".into();
    let cycle_a = head("a", Some("b"), 100);
    let cycle_b = head("b", Some("a"), 220);
    let sessions = vec![parent, child, orphan, cycle_a, cycle_b];

    for (from, to) in [
        (None, None),
        (Some(150.0), Some(250.0)),
        (Some(800.0), None),
    ] {
        let mut expected = HashMap::new();
        for s in crate::session_list::filter_activity_window(&sessions, from, to) {
            *expected.entry(s.reference.agent_name).or_insert(0) += 1;
        }
        let actual = crate::session_list::count_agents_in_activity_window(&sessions, from, to);
        assert_eq!(actual, expected, "window=({from:?}, {to:?})");
    }
}

#[test]
fn smart_tag_distribution_aggregates_and_sorts_by_cost_then_sessions() {
    let mut s1 = head("s1", None, 200);
    s1.stats.total_cost = 2.0;
    s1.smart_tags = vec!["bugfix".into(), "testing".into(), "bugfix".into()];

    let mut s2 = head("s2", None, 210);
    s2.stats.total_cost = 1.5;
    s2.smart_tags = vec!["feature-dev".into(), "testing".into()];

    let mut s3 = head("s3", None, 220);
    s3.stats.total_cost = 0.0;
    s3.smart_tags = vec!["docs".into()];

    let mut s4 = head("s4", None, 230);
    s4.stats.total_cost = 0.0;
    s4.smart_tags = vec!["docs".into(), "planning".into()];

    let mut out_of_window = head("old", None, 50);
    out_of_window.stats.total_cost = 99.0;
    out_of_window.smart_tags = vec!["refactoring".into()];

    let mut continued_later = head("continued", None, 500);
    continued_later.stats.message_count = 1;
    continued_later.smart_tags = vec!["git-ops".into(), "bugfix".into()];
    let continued_ref = continued_later.reference.clone();
    let facts = CostFactsIndex::from(DashboardCostFacts {
        messages: vec![MessageCostFact {
            reference: continued_ref.clone(),
            time: 200.0,
            message_count: 1,
            model: Some("model".into()),
            input_tokens: 10.0,
            output_tokens: 2.0,
            reasoning_tokens: 0.0,
            cache_read_tokens: 0.0,
            cache_create_tokens: 0.0,
            cost: 1.0,
            cost_source: None,
        }],
        sessions: vec![SessionCostSummary {
            reference: continued_ref,
            message_count: 1,
            untimed_message_count: 0,
            input_tokens: 10.0,
            output_tokens: 2.0,
            reasoning_tokens: 0.0,
            cache_read_tokens: 0.0,
            cache_create_tokens: 0.0,
            untimed_input_tokens: 0.0,
            untimed_output_tokens: 0.0,
            untimed_reasoning_tokens: 0.0,
            untimed_cache_read_tokens: 0.0,
            untimed_cache_create_tokens: 0.0,
            message_cost: 1.0,
            untimed_message_cost: 0.0,
            model_costs: vec![],
        }],
    });

    let names = vec!["codex".into()];
    let scope = DashboardScope::default();
    let result = build_dashboard(
        &[s1, s2, s3, s4, out_of_window, continued_later],
        &DashboardOptions {
            by_agent_names: &names,
            scope: &scope,
            from: Some(150.0),
            to: 250.0,
            agent_info: None,
            compare: None,
            cost_facts: Some(&facts),
            time_zone: &"UTC".parse().unwrap(),
        },
    )
    .unwrap();

    assert!((result.totals.cost - 4.5).abs() < 1e-9);

    assert_eq!(
        result.smart_tag_distribution,
        vec![
            DashboardSmartTagStat {
                tag: SmartTag::Testing,
                sessions: 2,
                cost: 3.5,
            },
            DashboardSmartTagStat {
                tag: SmartTag::Bugfix,
                sessions: 1,
                cost: 2.0,
            },
            DashboardSmartTagStat {
                tag: SmartTag::FeatureDev,
                sessions: 1,
                cost: 1.5,
            },
            DashboardSmartTagStat {
                tag: SmartTag::Docs,
                sessions: 2,
                cost: 0.0,
            },
            DashboardSmartTagStat {
                tag: SmartTag::Planning,
                sessions: 1,
                cost: 0.0,
            },
        ]
    );
}

struct TraceResetGuard(*mut rusqlite::ffi::sqlite3);

impl Drop for TraceResetGuard {
    fn drop(&mut self) {
        unsafe {
            rusqlite::ffi::sqlite3_trace_v2(self.0, 0, None, std::ptr::null_mut());
        }
    }
}

fn count_select_statements<T>(
    connection: &rusqlite::Connection,
    run: impl FnOnce() -> T,
) -> (T, usize) {
    use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
    use std::sync::atomic::{AtomicUsize, Ordering};

    unsafe extern "C" fn trace_cb(
        mask: c_uint,
        ctx: *mut c_void,
        _p: *mut c_void,
        x: *mut c_void,
    ) -> c_int {
        if mask == rusqlite::ffi::SQLITE_TRACE_STMT && !ctx.is_null() && !x.is_null() {
            let sql = unsafe { CStr::from_ptr(x.cast::<c_char>()) }.to_string_lossy();
            if sql.trim_start().to_ascii_uppercase().starts_with("SELECT") {
                let counter = unsafe { &*(ctx.cast::<AtomicUsize>()) };
                counter.fetch_add(1, Ordering::Relaxed);
            }
        }
        0
    }

    let count = AtomicUsize::new(0);
    let handle = unsafe { connection.handle() };
    let _guard = TraceResetGuard(handle);
    unsafe {
        rusqlite::ffi::sqlite3_trace_v2(
            handle,
            rusqlite::ffi::SQLITE_TRACE_STMT,
            Some(trace_cb),
            (&raw const count).cast_mut().cast::<c_void>(),
        );
    }
    let result = run();
    drop(_guard);
    (result, count.load(Ordering::Relaxed))
}

fn parsed_session_with_messages(
    session: SessionHead,
    messages: Vec<Value>,
) -> crate::agents::ParsedSession {
    let detail = serde_json::from_value(json!({
        "reference": session.reference,
        "title": session.title,
        "directory": session.directory,
        "project_identity": session.project_identity,
        "time_created": session.time_created,
        "time_updated": session.time_updated,
        "stats": session.stats,
        "smart_tags": [],
        "messages": messages,
        "detail_freshness": "fresh",
        "file_activity": []
    }))
    .unwrap();
    crate::agents::ParsedSession {
        head: session,
        source: "/fixture/not-required".into(),
        detail,
    }
}

fn assert_compact_matches_scoped(
    compact: &CompactCostFacts,
    sessions: &[SessionHead],
    scoped: &DashboardCostFacts,
    include_model_costs: bool,
    expect_fallback_models: impl Fn(&SessionHead) -> bool,
) {
    assert_eq!(compact.has_model_costs, include_model_costs);
    if !include_model_costs {
        assert!(compact.models.is_empty());
    }
    let index = CostFactsIndex::from(scoped.clone());
    assert_eq!(compact.sessions.len(), sessions.len());
    for (idx, session) in sessions.iter().enumerate() {
        let actual = &compact.sessions[idx];
        assert!(
            actual.messages.is_sorted_by(|a, b| a.time <= b.time),
            "session {} messages must be sorted by ascending time",
            session.reference.session_id
        );
        let expected = index.sessions.get(&session.reference);
        match (&actual.summary, expected.and_then(|e| e.summary.as_ref())) {
            (Some(a), Some(e)) => {
                assert_eq!(a.message_count, e.message_count);
                assert_eq!(a.untimed_message_count, e.untimed_message_count);
                assert!((a.input_tokens - e.input_tokens).abs() < 1e-9);
                assert!((a.output_tokens - e.output_tokens).abs() < 1e-9);
                assert!((a.reasoning_tokens - e.reasoning_tokens).abs() < 1e-9);
                assert!((a.cache_read_tokens - e.cache_read_tokens).abs() < 1e-9);
                assert!((a.cache_create_tokens - e.cache_create_tokens).abs() < 1e-9);
                assert!((a.message_cost - e.message_cost).abs() < 1e-9);
                assert!((a.untimed_message_cost - e.untimed_message_cost).abs() < 1e-9);
                if include_model_costs && expect_fallback_models(session) {
                    assert_eq!(a.model_costs.len(), e.model_costs.len());
                    for (am, em) in a.model_costs.iter().zip(&e.model_costs) {
                        assert_eq!(am.model, em.model);
                        assert!((am.cost - em.cost).abs() < 1e-9);
                        assert!((am.cost_recorded - em.cost_recorded).abs() < 1e-9);
                    }
                } else {
                    assert!(a.model_costs.is_empty());
                }
            }
            (None, None) => {}
            (a, e) => panic!(
                "summary mismatch for {}: actual={a:?}, expected={e:?}",
                session.reference.session_id
            ),
        }

        let expected_msgs = expected.map_or(&[][..], |e| e.messages.as_slice());
        assert_eq!(
            actual.messages.len(),
            expected_msgs.len(),
            "bucket count mismatch for {}",
            session.reference.session_id
        );
        for (a, e) in actual.messages.iter().zip(expected_msgs) {
            assert!((a.time - e.time).abs() < 1e-9);
            assert_eq!(a.message_count, e.message_count);
            assert!((a.input_tokens - e.input_tokens).abs() < 1e-9);
            assert!((a.output_tokens - e.output_tokens).abs() < 1e-9);
            assert!((a.cost - e.cost).abs() < 1e-9);
            assert_eq!(a.cost_source, e.cost_source);
            if include_model_costs {
                assert_eq!(compact.model(a.model_id), e.model.as_deref());
            } else {
                assert_eq!(a.model_id, NO_MODEL_ID);
            }
        }
    }
}

#[test]
fn narrow_scope_compact_facts_match_scoped_facts_across_modes() {
    let t0 = chrono::DateTime::parse_from_rfc3339("2026-03-08T06:00:00Z")
        .unwrap()
        .timestamp_millis();
    let t1 = t0 + 900_000;
    let t2 = t0 + 1_800_000;

    // Reconciled session with multiple buckets in reverse insertion order to verify ascending order.
    let mut reconciled = head("reconciled", None, t2);
    reconciled.stats.message_count = 3;
    reconciled.stats.total_cost = 3.0;
    let reconciled_msgs = vec![
        json!({"id":"m3","role":"assistant","time_created":t2,"model":"gpt-5","tokens":{"input":30,"output":6},"cost":1.5,"parts":[]}),
        json!({"id":"m1","role":"assistant","time_created":t0,"model":"gpt-5","tokens":{"input":10,"output":2},"cost":0.5,"parts":[]}),
        json!({"id":"m2","role":"assistant","time_created":t1,"model":"gpt-5-mini","tokens":{"input":20,"output":4},"cost":1.0,"parts":[]}),
    ];

    // Fallback session: head total_cost differs from message_cost so session_model_cost is needed.
    let mut fallback = head("fallback", None, t1);
    fallback.reference.agent_name = "claudecode".into();
    fallback.stats.message_count = 2;
    fallback.stats.total_cost = 5.0;
    let fallback_msgs = vec![
        json!({"id":"f1","role":"assistant","time_created":t0,"model":"claude-sonnet","tokens":{"input":15,"output":5},"cost":1.0,"parts":[]}),
        json!({"id":"f2","role":"assistant","time_created":t1,"model":"claude-opus","tokens":{"input":25,"output":10},"cost":2.0,"parts":[]}),
    ];

    // Empty-model bucket session.
    let mut unmodeled = head("unmodeled", None, t0);
    unmodeled.stats.message_count = 1;
    unmodeled.stats.total_cost = 0.25;
    let unmodeled_msgs = vec![
        json!({"id":"u1","role":"assistant","time_created":t0,"model":null,"tokens":{"input":5,"output":1},"cost":0.25,"parts":[]}),
    ];

    let mut parsed = vec![
        parsed_session_with_messages(reconciled.clone(), reconciled_msgs),
        parsed_session_with_messages(fallback.clone(), fallback_msgs),
        parsed_session_with_messages(unmodeled.clone(), unmodeled_msgs),
    ];
    let mut cache = crate::storage::Cache::open(None).unwrap();
    cache.publish(&mut parsed).unwrap();

    let sessions = vec![reconciled.clone(), fallback.clone(), unmodeled.clone()];
    let tree = SessionTree::new(&sessions);
    let view = tree.view();
    let unfiltered = DashboardScope::default();
    let claude_scope = DashboardScope {
        agent: Some("claudecode".into()),
        ..DashboardScope::default()
    };

    // Unfiltered, include_model_costs = true & false, and time-windowed cases.
    let cases = [
        (&unfiltered, None, None, true),
        (&unfiltered, None, None, false),
        (&unfiltered, Some(t1 as f64), None, true),
        (&unfiltered, None, Some(t1 as f64), true),
        (&unfiltered, Some(t0 as f64), Some(t1 as f64), true),
        (&claude_scope, None, None, true),
    ];
    for (scope, from, to, include_model_costs) in cases {
        let compact = load_compact_cost_facts_for_tree(
            cache.connection(),
            &view,
            scope,
            from,
            to,
            include_model_costs,
        )
        .unwrap();
        let scoped =
            load_scoped_cost_facts(cache.connection(), &sessions, scope, from, to, true).unwrap();
        assert_compact_matches_scoped(&compact, &sessions, &scoped, include_model_costs, |s| {
            s.reference.session_id == "fallback"
                && crate::session_list::in_window(s.time_updated, from, to)
        });
    }

    // Window outside all buckets returns empty messages while preserving summaries.
    let outside = load_compact_cost_facts_for_tree(
        cache.connection(),
        &view,
        &unfiltered,
        Some((t2 + 900_000) as f64),
        Some((t2 + 1_800_000) as f64),
        true,
    )
    .unwrap();
    for entry in &outside.sessions {
        assert!(entry.summary.is_some());
        assert!(entry.messages.is_empty());
    }

    // Non-matching scope and empty tree both return empty CompactCostFacts.
    let missing_scope = DashboardScope {
        agent: Some("missing".into()),
        ..DashboardScope::default()
    };
    let no_match = load_compact_cost_facts_for_tree(
        cache.connection(),
        &view,
        &missing_scope,
        None,
        None,
        true,
    )
    .unwrap();
    assert!(no_match.sessions.is_empty());
    assert!(no_match.models.is_empty());

    let empty_tree = SessionTree::new(&[]);
    let empty_view = empty_tree.view();
    let empty_facts = load_compact_cost_facts_for_tree(
        cache.connection(),
        &empty_view,
        &unfiltered,
        None,
        None,
        true,
    )
    .unwrap();
    assert!(empty_facts.sessions.is_empty());
    assert!(empty_facts.models.is_empty());
}

#[test]
fn narrow_scope_256_sessions_batches_sqlite_selects_and_preserves_order() {
    let t0 = chrono::DateTime::parse_from_rfc3339("2026-03-08T06:00:00Z")
        .unwrap()
        .timestamp_millis();
    let t1 = t0 + 900_000;
    let t2 = t0 + 1_800_000;

    let mut parsed = Vec::with_capacity(256);
    let mut reconciled_heads = Vec::with_capacity(256);
    for i in 0..256 {
        let mut s = head(&format!("s-{i:03}"), None, t2);
        s.stats.message_count = 3;
        s.stats.total_cost = 3.0;
        let msgs = vec![
            json!({"id":"b3","role":"assistant","time_created":t2,"model":"gpt-5","tokens":{"input":30,"output":6},"cost":1.5,"parts":[]}),
            json!({"id":"b1","role":"assistant","time_created":t0,"model":"gpt-5","tokens":{"input":10,"output":2},"cost":0.5,"parts":[]}),
            json!({"id":"b2","role":"assistant","time_created":t1,"model":"gpt-5-mini","tokens":{"input":20,"output":4},"cost":1.0,"parts":[]}),
        ];
        reconciled_heads.push(std::sync::Arc::new(s.clone()));
        parsed.push(parsed_session_with_messages(s, msgs));
    }

    let mut cache = crate::storage::Cache::open(None).unwrap();
    cache.publish(&mut parsed).unwrap();

    // Reconciled path: 256 sessions -> 3 summary chunks + 0 fallback + 3 bucket chunks = 6 SELECTs.
    let tree_index = crate::session_list::SessionTreeIndex::build(&reconciled_heads);
    let (reconciled_facts, reconciled_selects) =
        count_select_statements(cache.connection(), || {
            load_compact_all_cost_facts(cache.connection(), &reconciled_heads, &tree_index).unwrap()
        });
    assert!(
        reconciled_selects <= 6,
        "expected <= 6 SELECT statements on 256-session reconciled path, got {reconciled_selects}"
    );
    assert_eq!(reconciled_facts.sessions.len(), 256);
    for entry in &reconciled_facts.sessions {
        let summary = entry.summary.as_ref().expect("summary loaded");
        assert!(summary.model_costs.is_empty());
        assert_eq!(entry.messages.len(), 3);
        assert!(entry.messages.is_sorted_by(|a, b| a.time <= b.time));
        assert_eq!(entry.messages_in(Some(t1 as f64), t2 as f64).len(), 2);
    }

    // Fallback path: force all 256 sessions to need fallback model costs -> <= 9 SELECTs.
    let fallback_heads: Vec<std::sync::Arc<SessionHead>> = reconciled_heads
        .iter()
        .map(|h| {
            let mut copy = (**h).clone();
            copy.stats.total_cost = 9.0;
            std::sync::Arc::new(copy)
        })
        .collect();
    let fallback_index = crate::session_list::SessionTreeIndex::build(&fallback_heads);
    let (fallback_facts, fallback_selects) = count_select_statements(cache.connection(), || {
        load_compact_all_cost_facts(cache.connection(), &fallback_heads, &fallback_index).unwrap()
    });
    assert!(
        fallback_selects <= 9,
        "expected <= 9 SELECT statements on 256-session fallback path, got {fallback_selects}"
    );
    assert_eq!(fallback_facts.sessions.len(), 256);
    for entry in &fallback_facts.sessions {
        let summary = entry.summary.as_ref().expect("summary loaded");
        assert_eq!(summary.model_costs.len(), 2);
        assert_eq!(entry.messages.len(), 3);
        assert!(entry.messages.is_sorted_by(|a, b| a.time <= b.time));
    }

    // Time-windowed narrow scope on 256 sessions stays <= 9 SELECTs and filters buckets accurately.
    let view = fallback_index.view(&fallback_heads);
    let (windowed_facts, windowed_selects) = count_select_statements(cache.connection(), || {
        load_compact_cost_facts_for_tree(
            cache.connection(),
            &view,
            &DashboardScope::default(),
            Some(t1 as f64),
            Some(t2 as f64),
            true,
        )
        .unwrap()
    });
    assert!(
        windowed_selects <= 9,
        "expected <= 9 SELECT statements on 256-session windowed path, got {windowed_selects}"
    );
    for entry in &windowed_facts.sessions {
        assert_eq!(entry.messages.len(), 2);
        assert!(entry.messages.is_sorted_by(|a, b| a.time <= b.time));
        assert!((entry.messages[0].time - t1 as f64).abs() < 1e-9);
        assert!((entry.messages[1].time - t2 as f64).abs() < 1e-9);
    }
}

#[test]
fn model_bucket_query_uses_covering_model_index_without_scan_or_sort() {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("../storage/schema.sql"))
        .unwrap();
    for (sql, params) in [
        (
            read::MODEL_BUCKET_QUERY_FROM_TO,
            vec![
                rusqlite::types::Value::Text("claude-opus-4-6".into()),
                rusqlite::types::Value::Real(100.0),
                rusqlite::types::Value::Real(500.0),
            ],
        ),
        (
            read::MODEL_BUCKET_QUERY_TO_ONLY,
            vec![
                rusqlite::types::Value::Text("claude-opus-4-6".into()),
                rusqlite::types::Value::Real(500.0),
            ],
        ),
    ] {
        let mut stmt = db.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let details: Vec<String> = stmt
            .query_map(rusqlite::params_from_iter(params), |row| {
                row.get::<_, String>(3)
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        let joined = details.join(" | ");
        assert!(
            joined.contains(
                "SEARCH session_usage_bucket USING COVERING INDEX idx_session_usage_bucket_model (model=?"
            ),
            "expected covering model index seek, got: {joined}"
        );
        assert!(
            !joined.contains("SCAN "),
            "unexpected full table scan in plan: {joined}"
        );
        assert!(
            !joined.contains("TEMP B-TREE"),
            "unexpected temp B-tree sort in plan: {joined}"
        );
    }
}

#[test]
fn model_entry_refs_matches_visit_contributions_across_mixed_fixtures() {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("../storage/schema.sql"))
        .unwrap();

    #[allow(clippy::too_many_arguments)]
    fn insert_session(
        db: &rusqlite::Connection,
        node: &str,
        agent: &str,
        id: &str,
        parent: Option<(&str, &str)>,
        project_key: &str,
        time_updated: i64,
        input: i64,
        output: i64,
        total_tokens: Option<i64>,
        cache_read: Option<i64>,
        cache_create: Option<i64>,
        model_usage_json: Option<&str>,
        publication_id: Option<&str>,
    ) {
        db.execute(
            "INSERT INTO sessions(source_node_id,agent_name,session_id,title,directory,parent_agent_name,parent_session_id,project_identity_kind,project_identity_key,project_display_name,time_created,time_updated,activity_time,message_count,total_input_tokens,total_output_tokens,total_tokens,total_cache_read_tokens,total_cache_create_tokens,total_cost,model_usage_json,publication_id) \
             VALUES(?,?,?,?,'/work',?,?,'path',?,?,100,?,?,1,?,?,?,?,?,0.5,?,?)",
            rusqlite::params![
                node,
                agent,
                id,
                id,
                parent.map(|(a, _)| a),
                parent.map(|(_, s)| s),
                project_key,
                project_key,
                time_updated,
                time_updated,
                input,
                output,
                total_tokens,
                cache_read,
                cache_create,
                model_usage_json,
                publication_id,
            ],
        )
        .unwrap();
    }

    let now = chrono::Utc::now().timestamp_millis();
    let future = now + 86_400_000;

    // 1. Reconciled normal bucket hit.
    insert_session(
        &db,
        "local",
        "codex",
        "rec-hit",
        None,
        "/proj-a",
        500,
        10,
        5,
        None,
        None,
        None,
        Some(r#"{"other":15}"#),
        None,
    );
    db.execute(
        "INSERT INTO session_cost_summary(source_node_id,agent_name,session_id,input_tokens,output_tokens,message_cost,untimed_message_cost) VALUES('local','codex','rec-hit',10,5,0,0)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO session_usage_bucket VALUES(200,'local','codex','rec-hit','target','',1,10,5,0,0,0,0)",
        [],
    )
    .unwrap();

    // 2. Reconciled with reasoning included: reasoning-only bucket MUST match.
    insert_session(
        &db,
        "local",
        "codex",
        "rec-reason-inc",
        None,
        "/proj-a",
        500,
        0,
        7,
        None,
        None,
        None,
        None,
        None,
    );
    db.execute(
        "INSERT INTO session_cost_summary(source_node_id,agent_name,session_id,input_tokens,output_tokens,reasoning_tokens,message_cost,untimed_message_cost) VALUES('local','codex','rec-reason-inc',0,0,7,0,0)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO session_usage_bucket VALUES(210,'local','codex','rec-reason-inc','target','',1,0,0,7,0,0,0)",
        [],
    )
    .unwrap();

    // 3. Reconciled with reasoning NOT included (output already matches): reasoning-only bucket MUST NOT match.
    insert_session(
        &db,
        "local",
        "codex",
        "rec-reason-exc",
        None,
        "/proj-a",
        500,
        10,
        5,
        None,
        None,
        None,
        Some(r#"{"target":15}"#),
        None,
    );
    db.execute(
        "INSERT INTO session_cost_summary(source_node_id,agent_name,session_id,input_tokens,output_tokens,reasoning_tokens,message_cost,untimed_message_cost) VALUES('local','codex','rec-reason-exc',10,5,7,0,0)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO session_usage_bucket VALUES(215,'local','codex','rec-reason-exc','target','',1,0,0,7,0,0,0),(215,'local','codex','rec-reason-exc','other','',1,10,5,0,0,0,0)",
        [],
    )
    .unwrap();

    // 4. Reconciled bucket precedence over model_usage_json (bucket has 'other', fallback JSON has 'target' -> must NOT match).
    insert_session(
        &db,
        "local",
        "codex",
        "rec-precedence",
        None,
        "/proj-a",
        220,
        10,
        5,
        None,
        None,
        None,
        Some(r#"{"target":15}"#),
        None,
    );
    db.execute(
        "INSERT INTO session_cost_summary(source_node_id,agent_name,session_id,input_tokens,output_tokens,message_cost,untimed_message_cost) VALUES('local','codex','rec-precedence',10,5,0,0)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO session_usage_bucket VALUES(220,'local','codex','rec-precedence','other','',1,10,5,0,0,0,0)",
        [],
    )
    .unwrap();

    // 5. Fallback: missing summary.
    insert_session(
        &db,
        "local",
        "claude",
        "fb-missing",
        None,
        "/proj-b",
        230,
        10,
        5,
        None,
        None,
        None,
        Some(r#"{"target":15}"#),
        None,
    );

    // 6. Fallback: untimed tokens > 0.
    insert_session(
        &db,
        "local",
        "codex",
        "fb-untimed",
        None,
        "/proj-a",
        240,
        10,
        5,
        None,
        None,
        None,
        Some(r#"{"target":10}"#),
        None,
    );
    db.execute(
        "INSERT INTO session_cost_summary(source_node_id,agent_name,session_id,input_tokens,output_tokens,untimed_input_tokens,message_cost,untimed_message_cost) VALUES('local','codex','fb-untimed',10,5,1,0,0)",
        [],
    )
    .unwrap();

    // 7. Fallback: mismatched totals, but model_usage sum > tokens (must NOT match).
    insert_session(
        &db,
        "local",
        "codex",
        "fb-overflow",
        None,
        "/proj-a",
        250,
        10,
        5,
        None,
        None,
        None,
        Some(r#"{"target":20}"#),
        None,
    );

    // 8. Nested sub-session rollup: grandchild (different agent/project!) -> child -> root (codex, /proj-a).
    insert_session(
        &db,
        "local",
        "codex",
        "tree-root",
        None,
        "/proj-a",
        400,
        1,
        0,
        None,
        None,
        None,
        None,
        None,
    );
    insert_session(
        &db,
        "local",
        "claude",
        "tree-child",
        Some(("codex", "tree-root")),
        "/proj-b",
        900,
        1,
        0,
        None,
        None,
        None,
        None,
        None,
    );
    insert_session(
        &db,
        "local",
        "claude",
        "tree-grandchild",
        Some(("claude", "tree-child")),
        "/proj-b",
        900,
        10,
        5,
        None,
        None,
        None,
        None,
        None,
    );
    db.execute(
        "INSERT INTO session_cost_summary(source_node_id,agent_name,session_id,input_tokens,output_tokens,message_cost,untimed_message_cost) VALUES('local','claude','tree-grandchild',10,5,0,0)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO session_usage_bucket VALUES(260,'local','claude','tree-grandchild','target','',1,10,5,0,0,0,0)",
        [],
    )
    .unwrap();

    // 9. Sub-session fallback uses ROOT's time_updated (root=270 in [200,300], child=900 outside).
    insert_session(
        &db,
        "local",
        "codex",
        "fb-tree-root",
        None,
        "/proj-a",
        270,
        1,
        0,
        None,
        None,
        None,
        None,
        None,
    );
    insert_session(
        &db,
        "local",
        "codex",
        "fb-tree-child",
        Some(("codex", "fb-tree-root")),
        "/proj-b",
        900,
        10,
        5,
        None,
        None,
        None,
        Some(r#"{"target":15}"#),
        None,
    );

    // 10. Cyclic parent links + tail into cycle (all become orphan entry sessions).
    insert_session(
        &db,
        "local",
        "codex",
        "cyc-a",
        Some(("codex", "cyc-b")),
        "/proj-a",
        280,
        10,
        5,
        None,
        None,
        None,
        Some(r#"{"target":15}"#),
        None,
    );
    insert_session(
        &db,
        "local",
        "codex",
        "cyc-b",
        Some(("codex", "cyc-a")),
        "/proj-a",
        600,
        1,
        0,
        None,
        None,
        None,
        None,
        None,
    );
    insert_session(
        &db,
        "local",
        "codex",
        "cyc-tail",
        Some(("codex", "cyc-a")),
        "/proj-a",
        285,
        10,
        5,
        None,
        None,
        None,
        Some(r#"{"target":15}"#),
        None,
    );

    // 11. Future-dated bucket (excluded when to is None).
    insert_session(
        &db,
        "local",
        "codex",
        "future-only",
        None,
        "/proj-a",
        290,
        10,
        5,
        None,
        None,
        None,
        None,
        None,
    );
    db.execute(
        "INSERT INTO session_cost_summary(source_node_id,agent_name,session_id,input_tokens,output_tokens,message_cost,untimed_message_cost) VALUES('local','codex','future-only',10,5,0,0)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO session_usage_bucket VALUES(?,'local','codex','future-only','target','',1,10,5,0,0,0,0)",
        [future],
    )
    .unwrap();

    // 12. Published/hidden session (must never appear).
    insert_session(
        &db,
        "local",
        "codex",
        "hidden-pub",
        None,
        "/proj-a",
        250,
        10,
        5,
        None,
        None,
        None,
        Some(r#"{"target":15}"#),
        Some("pub-1"),
    );

    // Helper: compute reference entry set using attribution::visit_contributions directly.
    let expected_via_attribution = |query_scope_where: &str,
                                    query_scope_params: &[rusqlite::types::Value],
                                    scope: &DashboardScope,
                                    model: &str,
                                    from: Option<f64>,
                                    to: Option<f64>|
     -> HashSet<SessionReference> {
        let to = to.unwrap_or_else(|| chrono::Utc::now().timestamp_millis() as f64);
        let mut stmt = db
            .prepare(&format!(
                "SELECT s.source_node_id,s.agent_name,s.session_id,s.title,s.directory,s.parent_agent_name,s.parent_session_id,s.project_identity_kind,s.project_identity_key,s.project_display_name,s.time_created,s.time_updated,s.message_count,s.total_input_tokens,s.total_output_tokens,s.total_cost,s.total_cache_read_tokens,s.total_cache_create_tokens,s.total_tokens,s.cost_source,s.model_usage_json \
                 FROM sessions s WHERE s.publication_id IS NULL {query_scope_where}"
            ))
            .unwrap();
        let sessions: Vec<SessionHead> = stmt
            .query_map(
                rusqlite::params_from_iter(query_scope_params.iter()),
                |row| {
                    let source_node_id: String = row.get(0)?;
                    let parent_agent: Option<String> = row.get(5)?;
                    let parent_id: Option<String> = row.get(6)?;
                    let usage: Option<String> = row.get(20)?;
                    Ok(SessionHead {
                        version: None,
                        summary_files: None,
                        reference: SessionReference {
                            source_node_id: source_node_id.clone(),
                            agent_name: row.get(1)?,
                            session_id: row.get(2)?,
                        },
                        title: row.get(3)?,
                        directory: row.get(4)?,
                        display_title: None,
                        parent_reference: parent_agent.zip(parent_id).map(
                            |(agent_name, session_id)| SessionReference {
                                source_node_id,
                                agent_name,
                                session_id,
                            },
                        ),
                        project_identity: ProjectIdentity {
                            kind: row.get(7)?,
                            key: row.get(8)?,
                            display_name: row.get(9)?,
                        },
                        recorded_git_remotes: Vec::new(),
                        project_identity_resolver_revision: None,
                        project_identity_input_signature: None,
                        time_created: row.get(10)?,
                        time_updated: row.get::<_, Option<f64>>(11)?.unwrap_or_default(),
                        stats: SessionStats {
                            cost_inputs: Vec::new(),
                            message_count: row.get::<_, i64>(12)? as usize,
                            total_input_tokens: row.get(13)?,
                            total_output_tokens: row.get(14)?,
                            total_cost: row.get(15)?,
                            total_cache_read_tokens: row.get(16)?,
                            total_cache_create_tokens: row.get(17)?,
                            total_tokens: row.get(18)?,
                            cost_source: None,
                        },
                        model_usage: usage.and_then(|s| serde_json::from_str(&s).ok()),
                        smart_tags: Vec::new(),
                        smart_tags_source_updated_at: None,
                        smart_tags_classifier_revision: None,
                    })
                },
            )
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        let facts = CostFactsIndex::from(
            load_scoped_cost_facts(&db, &sessions, scope, from, Some(to), false).unwrap(),
        );
        let tree = SessionTree::new(&sessions);
        let view = tree.view();
        let mut entries = HashSet::new();
        attribution::visit_contributions(
            &view,
            scope,
            from,
            to,
            attribution::FactsSource::Index(&facts),
            |c| {
                let matched = match c.models {
                    attribution::ContributionModels::None => false,
                    attribution::ContributionModels::Single(m, tokens) => {
                        m == model && tokens > 0.0
                    }
                    attribution::ContributionModels::Map(map) => {
                        map.get(model).is_some_and(|tokens| *tokens > 0.0)
                    }
                };
                if matched {
                    entries.insert(tree.sessions[c.entry].reference.clone());
                }
            },
        );
        entries
    };

    let scopes = vec![
        DashboardScope::default(),
        DashboardScope {
            agent: Some("codex".into()),
            ..Default::default()
        },
        DashboardScope {
            project_kind: Some("path".into()),
            project_key: Some("/proj-a".into()),
            ..Default::default()
        },
        DashboardScope {
            agent: Some("claude".into()),
            project_kind: Some("path".into()),
            project_key: Some("/proj-b".into()),
        },
    ];
    let windows = vec![
        (None, None),
        (Some(200.0), Some(300.0)),
        (Some(200.0), Some(245.0)),
        (Some(500.0), Some(100.0)),
        (Some(1000.0), Some(2000.0)),
    ];
    let query_scopes: Vec<(&str, Vec<rusqlite::types::Value>)> = vec![
        ("", vec![]),
        (
            " AND s.agent_name IN (?)",
            vec![rusqlite::types::Value::Text("claude".into())],
        ),
        (
            " AND s.agent_name IN (?)",
            vec![rusqlite::types::Value::Text("codex".into())],
        ),
    ];

    for (qs_where, qs_params) in &query_scopes {
        for scope in &scopes {
            for &(from, to) in &windows {
                let actual: HashSet<SessionReference> =
                    model_entry_refs(&db, qs_where, qs_params, scope, "target", from, to)
                        .unwrap()
                        .into_iter()
                        .collect();
                let expected =
                    expected_via_attribution(qs_where, qs_params, scope, "target", from, to);
                assert_eq!(
                    actual, expected,
                    "parity mismatch for qs={qs_where:?} scope={scope:?} window=({from:?}, {to:?})"
                );
            }
        }
    }

    // Spot-check key invariants directly on the unfiltered full window.
    let all: HashSet<String> = model_entry_refs(
        &db,
        "",
        &[],
        &DashboardScope::default(),
        "target",
        None,
        None,
    )
    .unwrap()
    .into_iter()
    .map(|r| r.session_id)
    .collect();
    assert!(all.contains("rec-hit"));
    assert!(all.contains("rec-reason-inc"));
    assert!(!all.contains("rec-reason-exc"));
    assert!(!all.contains("rec-precedence"));
    assert!(all.contains("fb-missing"));
    assert!(all.contains("fb-untimed"));
    assert!(!all.contains("fb-overflow"));
    assert!(all.contains("tree-root"));
    assert!(!all.contains("tree-grandchild"));
    assert!(all.contains("fb-tree-root"));
    assert!(all.contains("cyc-a"));
    assert!(all.contains("cyc-tail"));
    assert!(!all.contains("future-only"));
    assert!(!all.contains("hidden-pub"));

    // Query-scope boundary: restricting query_scope to claude excludes tree-root (codex),
    // so tree-child becomes the root for tree-grandchild!
    let claude_only: HashSet<String> = model_entry_refs(
        &db,
        " AND s.agent_name IN (?)",
        &[rusqlite::types::Value::Text("claude".into())],
        &DashboardScope::default(),
        "target",
        None,
        None,
    )
    .unwrap()
    .into_iter()
    .map(|r| r.session_id)
    .collect();
    assert!(claude_only.contains("tree-child"));
    assert!(claude_only.contains("fb-missing"));
    assert!(!claude_only.contains("tree-root"));
}
