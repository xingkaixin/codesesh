use super::{
    CompactCostFacts, DashboardOptions, active_hours_with_tree, attribution::FactsSource,
    build_dashboard_with_tree, load_compact_cost_facts_for_tree,
};
use crate::{
    model::SessionHead,
    search::{FileActivityOptions, QueryScope, list_file_activity},
    session_list::{SessionTree, SessionTreeIndex, SessionTreeView},
    wire::{DashboardData, DashboardWindow},
};
use rusqlite::Connection;
use std::{sync::Arc, time::Instant};

#[derive(Default, serde::Serialize)]
pub struct DashboardTimings {
    pub aggregate_ms: f64,
    pub active_hours_ms: f64,
    pub file_activity_ms: f64,
}

pub struct DashboardResponseOptions<'a> {
    pub aggregate: DashboardOptions<'a>,
    pub days: i64,
    pub query_scope: Option<QueryScope>,
    pub include_all_model_costs: bool,
}

pub fn dashboard_response(
    connection: &Connection,
    sessions: &[SessionHead],
    options: &DashboardResponseOptions<'_>,
) -> anyhow::Result<(DashboardData, DashboardTimings)> {
    let refs: Vec<&SessionHead> = sessions.iter().collect();
    dashboard_response_refs(connection, &refs, options)
}

pub fn dashboard_response_refs(
    connection: &Connection,
    sessions: &[&SessionHead],
    options: &DashboardResponseOptions<'_>,
) -> anyhow::Result<(DashboardData, DashboardTimings)> {
    let tree = SessionTree::from_refs(sessions.iter().copied());
    let view = tree.view();
    let (data, timings, _) =
        dashboard_response_with_tree(connection, sessions, &view, options, None)?;
    Ok((data, timings))
}

pub fn dashboard_response_for_snapshot(
    connection: &Connection,
    heads: &[Arc<SessionHead>],
    tree_index: &SessionTreeIndex,
    options: &DashboardResponseOptions<'_>,
    preloaded_facts: Option<&CompactCostFacts>,
) -> anyhow::Result<(DashboardData, DashboardTimings, f64)> {
    let view = tree_index.view(heads);
    dashboard_response_with_tree(connection, &view.sessions, &view, options, preloaded_facts)
}

fn dashboard_response_with_tree(
    connection: &Connection,
    sessions: &[&SessionHead],
    tree: &SessionTreeView<'_>,
    options: &DashboardResponseOptions<'_>,
    preloaded_facts: Option<&CompactCostFacts>,
) -> anyhow::Result<(DashboardData, DashboardTimings, f64)> {
    let mut timings = DashboardTimings::default();
    let aggregate = &options.aggregate;
    let loaded_compact;
    let phase = Instant::now();
    let facts_source = if let Some(compact) = preloaded_facts {
        FactsSource::Compact(compact)
    } else if let Some(facts) = aggregate.cost_facts {
        FactsSource::Index(facts)
    } else {
        loaded_compact = load_compact_cost_facts_for_tree(
            connection,
            tree,
            aggregate.scope,
            aggregate.compare.map(|(from, _)| from).or(aggregate.from),
            Some(aggregate.to),
            true,
        )?;
        FactsSource::Compact(&loaded_compact)
    };
    let cost_facts_ms = phase.elapsed().as_secs_f64() * 1000.0;
    let phase = Instant::now();
    let model_cost_limit = (!options.include_all_model_costs).then_some(20);
    let dashboard =
        build_dashboard_with_tree(sessions, tree, aggregate, facts_source, model_cost_limit)?;
    timings.aggregate_ms = phase.elapsed().as_secs_f64() * 1000.0;
    let phase = Instant::now();
    let hours = active_hours_with_tree(
        connection,
        tree,
        aggregate.scope,
        aggregate.from,
        aggregate.to,
        aggregate.time_zone.clone(),
    )?;
    timings.active_hours_ms = phase.elapsed().as_secs_f64() * 1000.0;
    let phase = Instant::now();
    let recent_file_activities = list_file_activity(
        connection,
        &FileActivityOptions {
            agent: aggregate.scope.agent.clone(),
            project_kind: aggregate.scope.project_kind.clone(),
            project_key: aggregate.scope.project_key.clone(),
            from: aggregate.from,
            to: Some(aggregate.to),
            limit: Some(12),
            query_scope: options.query_scope.clone(),
            ..FileActivityOptions::default()
        },
    )?;
    timings.file_activity_ms = phase.elapsed().as_secs_f64() * 1000.0;
    let window = DashboardWindow {
        to: aggregate.to,
        days: Some(options.days),
        from: aggregate.from,
        compare_from: aggregate.compare.map(|(from, _)| from),
        compare_to: aggregate.compare.map(|(_, to)| to),
    };
    Ok((
        DashboardData {
            aggregate: dashboard,
            active_hours: Some(hours),
            recent_file_activities,
            window,
        },
        timings,
        cost_facts_ms,
    ))
}
