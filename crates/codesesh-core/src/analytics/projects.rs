use super::{
    CompactCostFacts, CostFactsIndex, DashboardScope, Metrics,
    attribution::{self, FactsSource},
    load_compact_cost_facts_for_tree,
};
use crate::{
    model::{CostSource, SessionHead},
    session_list::{SessionTree, SessionTreeIndex, SessionTreeView, in_window},
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProjectSort {
    #[default]
    Latest,
    Sessions,
    Cost,
}

impl ProjectSort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Latest => "latest",
            Self::Sessions => "sessions",
            Self::Cost => "cost",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "latest" => Some(Self::Latest),
            "sessions" => Some(Self::Sessions),
            "cost" => Some(Self::Cost),
            _ => None,
        }
    }
}

pub fn sort_projects(projects: &mut [Value], sort: ProjectSort) {
    projects.sort_by(|a, b| {
        let a_loose = a["identityKind"].as_str() == Some("loose");
        let b_loose = b["identityKind"].as_str() == Some("loose");
        let a_latest = a["lastActivity"].as_f64().unwrap_or(0.0);
        let b_latest = b["lastActivity"].as_f64().unwrap_or(0.0);
        let a_sessions = a["sessionCount"].as_u64().unwrap_or(0);
        let b_sessions = b["sessionCount"].as_u64().unwrap_or(0);
        let a_cost = a["cost"].as_f64().unwrap_or(0.0);
        let b_cost = b["cost"].as_f64().unwrap_or(0.0);
        let tie_break = || {
            (
                a["identityKind"].as_str().unwrap_or(""),
                a["identityKey"].as_str().unwrap_or(""),
            )
                .cmp(&(
                    b["identityKind"].as_str().unwrap_or(""),
                    b["identityKey"].as_str().unwrap_or(""),
                ))
        };

        match sort {
            ProjectSort::Latest => a_loose
                .cmp(&b_loose)
                .then_with(|| b_latest.total_cmp(&a_latest))
                .then_with(|| b_sessions.cmp(&a_sessions))
                .then_with(|| b_cost.total_cmp(&a_cost))
                .then_with(tie_break),
            ProjectSort::Sessions => b_sessions
                .cmp(&a_sessions)
                .then_with(|| b_latest.total_cmp(&a_latest))
                .then_with(|| b_cost.total_cmp(&a_cost))
                .then_with(tie_break),
            ProjectSort::Cost => b_cost
                .total_cmp(&a_cost)
                .then_with(|| b_latest.total_cmp(&a_latest))
                .then_with(|| b_sessions.cmp(&a_sessions))
                .then_with(tie_break),
        }
    });
}

#[derive(Default)]
struct ProjectMetrics {
    total: Metrics,
    estimated: bool,
    agents: Vec<(String, Metrics)>,
}
impl ProjectMetrics {
    fn agent(&mut self, name: &str) -> &mut Metrics {
        let index = self
            .agents
            .iter()
            .position(|(n, _)| n == name)
            .unwrap_or_else(|| {
                self.agents.push((name.to_owned(), Metrics::default()));
                self.agents.len() - 1
            });
        &mut self.agents[index].1
    }
}

pub fn attach_project_metrics(
    projects: &[Value],
    sessions: &[SessionHead],
    from: Option<f64>,
    to: Option<f64>,
    facts: Option<&CostFactsIndex>,
) -> Vec<Value> {
    let refs: Vec<&SessionHead> = sessions.iter().collect();
    attach_project_metrics_refs(projects, &refs, from, to, facts)
}

pub fn attach_project_metrics_refs(
    projects: &[Value],
    sessions: &[&SessionHead],
    from: Option<f64>,
    to: Option<f64>,
    facts: Option<&CostFactsIndex>,
) -> Vec<Value> {
    let tree = SessionTree::from_refs(sessions.iter().copied());
    let view = tree.view();
    let facts_source = facts.map_or(FactsSource::None, FactsSource::Index);
    let mut metrics = collect_project_metrics(&view, from, to, facts_source);
    projects
        .iter()
        .map(|orig| {
            let mut p = orig.clone();
            let kind = orig["identityKind"].as_str().unwrap_or("");
            let key = orig["identityKey"].as_str().unwrap_or("");
            let mut empty = ProjectMetrics::default();
            let m = metrics.get_mut(&(kind, key)).unwrap_or(&mut empty);
            apply_project_metrics_value(&mut p, m);
            p
        })
        .collect()
}

fn collect_project_metrics<'a>(
    tree: &SessionTreeView<'a>,
    from: Option<f64>,
    to: Option<f64>,
    facts: FactsSource<'_>,
) -> HashMap<(&'a str, &'a str), ProjectMetrics> {
    let agents: Vec<String> = tree
        .sessions
        .iter()
        .map(|s| s.reference.agent_name.to_lowercase())
        .collect();
    let mut metrics = HashMap::<(&'a str, &'a str), ProjectMetrics>::new();
    for &entry in tree.entries {
        let s = tree.sessions[entry];
        if !in_window(s.time_updated, from, to) {
            continue;
        }
        let key = (
            s.project_identity.kind.as_str(),
            s.project_identity.key.as_str(),
        );
        let m = metrics.entry(key).or_default();
        m.total.sessions += 1;
        m.agent(agents[entry].as_str()).sessions += 1;
    }
    attribution::visit_contributions(
        tree,
        &DashboardScope::default(),
        from,
        to.unwrap_or(f64::INFINITY),
        facts,
        |c| {
            let s = tree.sessions[c.entry];
            let key = (
                s.project_identity.kind.as_str(),
                s.project_identity.key.as_str(),
            );
            if c.has_usage {
                let m = metrics.entry(key).or_default();
                m.total.messages += c.messages;
                m.total.tokens += c.tokens;
                let a = m.agent(agents[c.entry].as_str());
                a.messages += c.messages;
                a.tokens += c.tokens;
            }
            if c.cost > 0.0 {
                let m = metrics.entry(key).or_default();
                m.total.cost += c.cost;
                if c.source == CostSource::Estimated {
                    m.estimated = true;
                }
                m.agent(agents[c.entry].as_str()).cost += c.cost;
            }
        },
    );
    metrics
}

fn apply_project_metrics_value(p: &mut Value, m: &mut ProjectMetrics) {
    p["sessionCount"] = json!(m.total.sessions);
    p["messages"] = json!(m.total.messages);
    p["tokens"] = json!(m.total.tokens);
    p["cost"] = json!(m.total.cost);
    if m.total.cost > 0.0 {
        p["cost_source"] = json!(if m.estimated { "estimated" } else { "recorded" });
    } else if let Some(p) = p.as_object_mut() {
        p.remove("cost_source");
    }
    m.agents.sort_by(|a, b| b.1.sessions.cmp(&a.1.sessions));
    p["agentStats"] = json!(
        m.agents
            .iter()
            .map(|(name, m)| {
                let mut a = m.value();
                a["name"] = json!(name);
                a
            })
            .collect::<Vec<_>>()
    );
}

struct TypedProjectRow<'a> {
    identity_kind: &'a str,
    identity_key: &'a str,
    display_name: &'a str,
    sources: BTreeSet<String>,
    last_activity: Option<f64>,
    metrics: ProjectMetrics,
}

#[allow(clippy::too_many_arguments)]
fn build_project_list_with_tree(
    connection: &Connection,
    sessions: &[&SessionHead],
    tree: &SessionTreeView<'_>,
    identity: Option<&(String, String)>,
    from: Option<f64>,
    to: Option<f64>,
    sort: ProjectSort,
    preloaded_facts: Option<&CompactCostFacts>,
) -> anyhow::Result<(Vec<Value>, f64, f64)> {
    let phase = std::time::Instant::now();
    let loaded_facts;
    let facts = if let Some(facts) = preloaded_facts {
        facts
    } else {
        let facts_scope = DashboardScope {
            agent: None,
            project_kind: identity.map(|(kind, _)| kind.clone()),
            project_key: identity.map(|(_, key)| key.clone()),
        };
        loaded_facts =
            load_compact_cost_facts_for_tree(connection, tree, &facts_scope, from, to, false)?;
        &loaded_facts
    };
    let cost_facts_ms = phase.elapsed().as_secs_f64() * 1000.0;

    let phase = std::time::Instant::now();
    let preferred_names = crate::projects::preferred_project_display_names_borrowed(sessions);
    let mut metrics = collect_project_metrics(tree, from, to, FactsSource::Compact(facts));

    let mut row_indices = HashMap::<(&str, &str), usize>::new();
    let mut rows: Vec<TypedProjectRow<'_>> = Vec::new();
    for &entry in tree.entries {
        let session = tree.sessions[entry];
        let id = &session.project_identity;
        if let Some((kind, key)) = identity
            && (id.kind != *kind || id.key != *key)
        {
            continue;
        }
        let key = (id.kind.as_str(), id.key.as_str());
        let agent = session.reference.agent_name.trim().to_lowercase();
        if let Some(&idx) = row_indices.get(&key) {
            let row = &mut rows[idx];
            row.last_activity = Some(row.last_activity.unwrap_or(0.0).max(session.time_updated));
            row.sources.insert(agent);
        } else {
            let display_name = preferred_names
                .get(&key)
                .copied()
                .unwrap_or(id.display_name.as_str());
            row_indices.insert(key, rows.len());
            rows.push(TypedProjectRow {
                identity_kind: id.kind.as_str(),
                identity_key: id.key.as_str(),
                display_name,
                sources: BTreeSet::from([agent]),
                last_activity: Some(session.time_updated),
                metrics: ProjectMetrics::default(),
            });
        }
    }
    for row in &mut rows {
        if row.last_activity == Some(0.0) {
            row.last_activity = None;
        }
        if let Some(m) = metrics.remove(&(row.identity_kind, row.identity_key)) {
            row.metrics = m;
        }
    }
    rows.retain(|r| {
        r.metrics.total.sessions > 0
            || r.metrics.total.messages > 0
            || r.metrics.total.tokens > 0.0
            || r.metrics.total.cost > 0.0
    });
    rows.sort_by(|a, b| {
        let a_loose = a.identity_kind == "loose";
        let b_loose = b.identity_kind == "loose";
        let a_latest = a.last_activity.unwrap_or(0.0);
        let b_latest = b.last_activity.unwrap_or(0.0);
        let a_sessions = a.metrics.total.sessions;
        let b_sessions = b.metrics.total.sessions;
        let a_cost = a.metrics.total.cost;
        let b_cost = b.metrics.total.cost;
        let tie_break =
            || (a.identity_kind, a.identity_key).cmp(&(b.identity_kind, b.identity_key));
        match sort {
            ProjectSort::Latest => a_loose
                .cmp(&b_loose)
                .then_with(|| b_latest.total_cmp(&a_latest))
                .then_with(|| b_sessions.cmp(&a_sessions))
                .then_with(|| b_cost.total_cmp(&a_cost))
                .then_with(tie_break),
            ProjectSort::Sessions => b_sessions
                .cmp(&a_sessions)
                .then_with(|| b_latest.total_cmp(&a_latest))
                .then_with(|| b_cost.total_cmp(&a_cost))
                .then_with(tie_break),
            ProjectSort::Cost => b_cost
                .total_cmp(&a_cost)
                .then_with(|| b_latest.total_cmp(&a_latest))
                .then_with(|| b_sessions.cmp(&a_sessions))
                .then_with(tie_break),
        }
    });
    let values = rows
        .into_iter()
        .map(|mut r| {
            r.metrics
                .agents
                .sort_by(|a, b| b.1.sessions.cmp(&a.1.sessions));
            let sources: Vec<String> = r.sources.into_iter().collect();
            let agent_stats: Vec<Value> = r
                .metrics
                .agents
                .iter()
                .map(|(name, m)| {
                    json!({
                        "name": name,
                        "sessions": m.sessions,
                        "messages": m.messages,
                        "tokens": m.tokens,
                        "cost": m.cost,
                    })
                })
                .collect();
            let mut obj = serde_json::Map::with_capacity(11);
            obj.insert("identityKind".into(), json!(r.identity_kind));
            obj.insert("identityKey".into(), json!(r.identity_key));
            obj.insert("displayName".into(), json!(r.display_name));
            obj.insert("sources".into(), json!(sources));
            obj.insert("sessionCount".into(), json!(r.metrics.total.sessions));
            obj.insert("lastActivity".into(), json!(r.last_activity));
            obj.insert("messages".into(), json!(r.metrics.total.messages));
            obj.insert("tokens".into(), json!(r.metrics.total.tokens));
            obj.insert("cost".into(), json!(r.metrics.total.cost));
            if r.metrics.total.cost > 0.0 {
                obj.insert(
                    "cost_source".into(),
                    json!(if r.metrics.estimated {
                        "estimated"
                    } else {
                        "recorded"
                    }),
                );
            }
            obj.insert("agentStats".into(), Value::Array(agent_stats));
            Value::Object(obj)
        })
        .collect();
    let build_ms = phase.elapsed().as_secs_f64() * 1000.0;
    Ok((values, cost_facts_ms, build_ms))
}

#[allow(clippy::too_many_arguments)]
pub fn build_project_list_for_snapshot(
    connection: &Connection,
    heads: &[Arc<SessionHead>],
    tree_index: &SessionTreeIndex,
    identity: Option<&(String, String)>,
    from: Option<f64>,
    to: Option<f64>,
    sort: ProjectSort,
    preloaded_facts: Option<&CompactCostFacts>,
) -> anyhow::Result<(Vec<Value>, f64, f64)> {
    let view = tree_index.view(heads);
    build_project_list_with_tree(
        connection,
        &view.sessions,
        &view,
        identity,
        from,
        to,
        sort,
        preloaded_facts,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_project_list_refs(
    connection: &Connection,
    sessions: &[&SessionHead],
    identity: Option<&(String, String)>,
    from: Option<f64>,
    to: Option<f64>,
    sort: ProjectSort,
) -> anyhow::Result<(Vec<Value>, f64, f64)> {
    let tree = SessionTree::from_refs(sessions.iter().copied());
    let view = tree.view();
    build_project_list_with_tree(connection, sessions, &view, identity, from, to, sort, None)
}

pub fn summarize_projects(projects: &[Value]) -> Value {
    let mut sessions = 0_u64;
    let mut tokens = 0.0;
    let mut cost = 0.0;
    let mut latest = None;
    for project in projects {
        sessions += project["sessionCount"].as_u64().unwrap_or(0);
        tokens += project["tokens"].as_f64().unwrap_or(0.0);
        cost += project["cost"].as_f64().unwrap_or(0.0);
        if let Some(time) = project["lastActivity"].as_f64() {
            latest = Some(latest.map_or(time, |old: f64| old.max(time)));
        }
    }
    json!({"projects":projects.len(),"sessions":sessions,"tokens":tokens,"cost":cost,"latestActivity":latest})
}
