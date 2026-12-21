mod active_hours;
mod attribution;
#[cfg(test)]
pub(crate) use active_hours::active_hours;
pub(crate) use active_hours::active_hours_with_tree;
mod facts;
mod projects;
mod read;
mod response;
mod time_zone;
mod unmatched;
mod usage;
pub use facts::*;
pub use projects::{
    ProjectSort, attach_project_metrics, attach_project_metrics_refs,
    build_project_list_for_snapshot, build_project_list_refs, sort_projects, summarize_projects,
};
pub(crate) use read::{
    encode_references, load_compact_cost_facts_for_tree, model_entry_refs, reference_condition,
};
pub use read::{load_compact_all_cost_facts, load_cost_facts, load_scoped_cost_facts};
pub use response::{
    DashboardResponseOptions, DashboardTimings, dashboard_response,
    dashboard_response_for_snapshot, dashboard_response_refs,
};
pub use time_zone::DashboardTimeZone;
pub use unmatched::query_unmatched_models;
pub use usage::{
    UsageBucket, UsageMode, UsageModelBreakdown, UsageOptions, UsageReport, UsageSessionEntry,
    UsageTotals, build_usage_report,
};

#[cfg(test)]
use crate::session_list::SessionTree;
use crate::{
    model::{CostSource, SessionHead, SmartTag},
    session_list::{SessionTreeView, in_window},
    wire::{
        DashboardAgentStat, DashboardAggregate, DashboardDailyBucket, DashboardPreviousTotals,
        DashboardProjectRollup, DashboardProjectStat, DashboardSmartTagStat, DashboardTotals,
        ModelCostEntry, ModelDistributionEntry, ScopeCounts, closed, referenced,
    },
};
use attribution::{ContributionModelCosts, ContributionModels, FactsSource};
use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use time_zone::DateCache;

#[derive(Clone, Default, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardScope {
    pub agent: Option<String>,
    pub project_kind: Option<String>,
    pub project_key: Option<String>,
}
impl DashboardScope {
    pub fn is_unfiltered(&self) -> bool {
        self.agent.is_none() && self.project_kind.is_none() && self.project_key.is_none()
    }

    pub(crate) fn matches_fields(
        &self,
        agent_name: &str,
        project_kind: &str,
        project_key: &str,
    ) -> bool {
        self.agent
            .as_ref()
            .is_none_or(|a| *a == agent_name.to_lowercase())
            && ((self.project_kind.is_none() && self.project_key.is_none())
                || (self.project_kind.as_deref() == Some(project_kind)
                    && self.project_key.as_deref() == Some(project_key)))
    }

    pub(crate) fn matches(&self, session: &SessionHead) -> bool {
        self.matches_fields(
            &session.reference.agent_name,
            &session.project_identity.kind,
            &session.project_identity.key,
        )
    }
}

pub struct DashboardOptions<'a> {
    pub by_agent_names: &'a [String],
    pub scope: &'a DashboardScope,
    pub from: Option<f64>,
    pub to: f64,
    pub agent_info: Option<&'a HashMap<String, Value>>,
    pub compare: Option<(f64, f64)>,
    pub cost_facts: Option<&'a CostFactsIndex>,
    pub time_zone: &'a DashboardTimeZone,
}

#[derive(Default)]
struct Metrics {
    sessions: usize,
    messages: usize,
    tokens: f64,
    cost: f64,
}
impl Metrics {
    fn value(&self) -> Value {
        json!({"sessions":self.sessions,"messages":self.messages,"tokens":self.tokens,"cost":self.cost})
    }
}
struct Project {
    kind: String,
    key: String,
    name: String,
    metrics: Metrics,
    estimated: bool,
    agents: Vec<(String, usize)>,
    sparkline: Vec<f64>,
}
#[derive(Default)]
struct Daily {
    sessions: usize,
    messages: usize,
    cost: f64,
    input: f64,
    output: f64,
    cache_read: f64,
    cache_create: f64,
}
struct Acc<'a> {
    metrics: Metrics,
    recorded: f64,
    estimated: f64,
    cache_read: f64,
    agents: Vec<(String, Metrics)>,
    agent_indices: HashMap<String, usize>,
    agent_keys: HashSet<String>,
    daily: BTreeMap<NaiveDate, Daily>,
    models: Vec<(String, f64, HashSet<usize>)>,
    model_indices: HashMap<String, usize>,
    model_costs: Vec<SessionModelCostFact>,
    model_cost_indices: HashMap<String, usize>,
    projects: Vec<Project>,
    project_indices: HashMap<(&'a str, &'a str), usize>,
    project_keys: HashSet<(&'a str, &'a str)>,
    recent: Vec<usize>,
    sparkline: HashMap<NaiveDate, usize>,
    smart_tags: [(usize, f64); SmartTag::ALL.len()],
}
impl<'a> Acc<'a> {
    fn new(names: &[String], scope: &DashboardScope, end: NaiveDate) -> Self {
        let agents: Vec<_> = names
            .iter()
            .filter(|n| scope.agent.as_ref().is_none_or(|a| *a == n.to_lowercase()))
            .map(|n| (n.clone(), Metrics::default()))
            .collect();
        let mut agent_indices = HashMap::with_capacity(agents.len());
        for (i, (n, _)) in agents.iter().enumerate() {
            agent_indices.entry(n.to_lowercase()).or_insert(i);
        }
        let mut sparkline = HashMap::with_capacity(14);
        for slot in 0..14 {
            if let Some(d) = end.checked_sub_days(Days::new(13 - slot)) {
                sparkline.insert(d, slot as usize);
            }
        }
        Self {
            metrics: Metrics::default(),
            recorded: 0.0,
            estimated: 0.0,
            cache_read: 0.0,
            agents,
            agent_indices,
            agent_keys: HashSet::new(),
            daily: BTreeMap::new(),
            models: Vec::new(),
            model_indices: HashMap::new(),
            model_costs: Vec::new(),
            model_cost_indices: HashMap::new(),
            projects: Vec::new(),
            project_indices: HashMap::new(),
            project_keys: HashSet::new(),
            recent: Vec::with_capacity(11),
            sparkline,
            smart_tags: [(0, 0.0); SmartTag::ALL.len()],
        }
    }
    fn agent(&mut self, name: &str) -> &mut Metrics {
        let index = if let Some(&index) = self.agent_indices.get(name) {
            index
        } else {
            let index = self.agents.len();
            self.agents.push((name.to_owned(), Metrics::default()));
            self.agent_indices.insert(name.to_lowercase(), index);
            index
        };
        &mut self.agents[index].1
    }
    fn project(&mut self, s: &'a SessionHead) -> &mut Project {
        let key = (
            s.project_identity.kind.as_str(),
            s.project_identity.key.as_str(),
        );
        let index = if let Some(&index) = self.project_indices.get(&key) {
            index
        } else {
            let index = self.projects.len();
            self.project_indices.insert(key, index);
            self.projects.push(Project {
                kind: s.project_identity.kind.clone(),
                key: s.project_identity.key.clone(),
                name: s.project_identity.display_name.clone(),
                metrics: Metrics::default(),
                estimated: false,
                agents: Vec::new(),
                sparkline: vec![0.0; 14],
            });
            index
        };
        &mut self.projects[index]
    }
    fn add_model_tokens(&mut self, model: &str, tokens: f64, entry: usize) {
        if tokens <= 0.0 {
            return;
        }
        if let Some(&idx) = self.model_indices.get(model) {
            let (_, count, entries) = &mut self.models[idx];
            *count += tokens;
            entries.insert(entry);
        } else {
            let idx = self.models.len();
            self.model_indices.insert(model.to_owned(), idx);
            self.models
                .push((model.to_owned(), tokens, HashSet::from([entry])));
        }
    }
    fn add_model_cost(&mut self, model: &str, cost: f64, cost_recorded: f64) {
        if model.is_empty() || cost <= 0.0 {
            return;
        }
        let recorded = cost_recorded.clamp(0.0, cost);
        if let Some(&idx) = self.model_cost_indices.get(model) {
            let existing = &mut self.model_costs[idx];
            existing.cost += cost;
            existing.cost_recorded += recorded;
        } else {
            let idx = self.model_costs.len();
            self.model_cost_indices.insert(model.to_owned(), idx);
            self.model_costs.push(SessionModelCostFact {
                model: model.to_owned(),
                cost,
                cost_recorded: recorded,
            });
        }
    }
}

fn accumulate<'a>(
    tree: &SessionTreeView<'a>,
    options: &DashboardOptions<'_>,
    facts: FactsSource<'_>,
    from: Option<f64>,
    to: f64,
    fill_days: bool,
) -> Acc<'a> {
    let mut date_cache = DateCache::default();
    let end_date = date_cache.date(options.time_zone, to);
    let mut acc = Acc::new(options.by_agent_names, options.scope, end_date);
    let agents: Vec<String> = tree
        .sessions
        .iter()
        .map(|s| s.reference.agent_name.to_lowercase())
        .collect();
    if fill_days && let Some(from) = from {
        let mut current = options.time_zone.date(from);
        while current <= end_date {
            acc.daily.insert(current, Daily::default());
            let Some(next) = current.succ_opt() else {
                break;
            };
            current = next;
        }
    }
    for &entry in tree.entries {
        let session = tree.sessions[entry];
        if !options.scope.matches(session) || !in_window(session.time_updated, from, Some(to)) {
            continue;
        }
        let agent = agents[entry].as_str();
        acc.metrics.sessions += 1;
        if !acc.agent_keys.contains(agent) {
            acc.agent_keys.insert(agent.to_owned());
        }
        if let Some(&idx) = acc.agent_indices.get(agent) {
            acc.agents[idx].1.sessions += 1;
        }
        acc.daily
            .entry(date_cache.date(options.time_zone, session.time_updated))
            .or_default()
            .sessions += 1;
        acc.project_keys.insert((
            session.project_identity.kind.as_str(),
            session.project_identity.key.as_str(),
        ));
        let project = acc.project(session);
        project.metrics.sessions += 1;
        if let Some((_, count)) = project.agents.iter_mut().find(|(name, _)| name == agent) {
            *count += 1;
        } else {
            project.agents.push((agent.to_owned(), 1));
        }
        let index = acc
            .recent
            .iter()
            .position(|&other| session.time_updated > tree.sessions[other].time_updated)
            .unwrap_or(acc.recent.len());
        if index < 10 {
            acc.recent.insert(index, entry);
            acc.recent.truncate(10);
        }
        for_each_smart_tag(session, |tag| acc.smart_tags[tag].0 += 1);
    }
    attribution::visit_contributions(tree, options.scope, from, to, facts, |c| {
        let active_usage = !(c.messages == 0
            && c.tokens <= 0.0
            && c.input <= 0.0
            && c.output <= 0.0
            && c.cache_read <= 0.0
            && c.cache_create <= 0.0);
        let active_cost = c.cost > 0.0;
        if !active_usage && !active_cost {
            return;
        }
        let session = tree.sessions[c.entry];
        let agent = agents[c.entry].as_str();
        let day = date_cache.date(options.time_zone, c.time);
        if active_usage {
            acc.metrics.messages += c.messages;
            acc.metrics.tokens += c.tokens;
            acc.cache_read += c.cache_read;
            match c.models {
                ContributionModels::None => {}
                ContributionModels::Single(model, tokens) => {
                    acc.add_model_tokens(model, tokens, c.entry);
                }
                ContributionModels::Map(map) => {
                    for (model, &tokens) in map {
                        acc.add_model_tokens(model, tokens, c.entry);
                    }
                }
            }
            let metric = acc.agent(agent);
            metric.messages += c.messages;
            metric.tokens += c.tokens;
            let bucket = acc.daily.entry(day).or_default();
            bucket.messages += c.messages;
            bucket.input += (c.input - c.cache_read - c.cache_create).max(0.0);
            bucket.output += c.output;
            bucket.cache_read += c.cache_read;
            bucket.cache_create += c.cache_create;
            let project = acc.project(session);
            project.metrics.messages += c.messages;
            project.metrics.tokens += c.tokens;
        }
        if active_cost {
            let cost = c.cost;
            let estimated = c.source == CostSource::Estimated;
            acc.metrics.cost += cost;
            if estimated {
                acc.estimated += cost;
            } else {
                acc.recorded += cost;
            }
            acc.agent(agent).cost += cost;
            acc.daily.entry(day).or_default().cost += cost;
            let slot = acc.sparkline.get(&day).copied();
            let project = acc.project(session);
            project.metrics.cost += cost;
            project.estimated |= estimated;
            if let Some(slot) = slot {
                project.sparkline[slot] += cost;
            }
            if in_window(session.time_updated, from, Some(to)) {
                for_each_smart_tag(session, |tag| acc.smart_tags[tag].1 += cost);
            }
            match c.model_costs {
                ContributionModelCosts::None => {}
                ContributionModelCosts::Single(model, mc_cost, mc_rec) => {
                    acc.add_model_cost(model, mc_cost, mc_rec);
                }
                ContributionModelCosts::Slice(slice) => {
                    for model in slice {
                        acc.add_model_cost(&model.model, model.cost, model.cost_recorded);
                    }
                }
            }
        }
    });
    acc
}

fn accumulate_totals(
    tree: &SessionTreeView<'_>,
    scope: &DashboardScope,
    facts: FactsSource<'_>,
    from: Option<f64>,
    to: f64,
) -> Metrics {
    let mut metrics = Metrics::default();
    for &entry in tree.entries {
        let session = tree.sessions[entry];
        if scope.matches(session) && in_window(session.time_updated, from, Some(to)) {
            metrics.sessions += 1;
        }
    }
    attribution::visit_contributions(tree, scope, from, to, facts, |c| {
        if !(c.messages == 0
            && c.tokens <= 0.0
            && c.input <= 0.0
            && c.output <= 0.0
            && c.cache_read <= 0.0
            && c.cache_create <= 0.0)
        {
            metrics.messages += c.messages;
            metrics.tokens += c.tokens;
        }
        if c.cost > 0.0 {
            metrics.cost += c.cost;
        }
    });
    metrics
}

#[cfg(test)]
pub(crate) fn build_dashboard(
    sessions: &[SessionHead],
    options: &DashboardOptions<'_>,
) -> anyhow::Result<DashboardAggregate> {
    let refs: Vec<&SessionHead> = sessions.iter().collect();
    let tree = crate::session_list::SessionTree::from_refs(refs.iter().copied());
    let view = tree.view();
    let facts = options
        .cost_facts
        .map_or(FactsSource::None, FactsSource::Index);
    build_dashboard_with_tree(&refs, &view, options, facts)
}

pub(crate) fn build_dashboard_with_tree(
    sessions: &[&SessionHead],
    tree: &SessionTreeView<'_>,
    options: &DashboardOptions<'_>,
    facts: FactsSource<'_>,
) -> anyhow::Result<DashboardAggregate> {
    let project_names = crate::projects::preferred_project_display_names_borrowed(sessions);
    let mut acc = accumulate(tree, options, facts, options.from, options.to, true);
    let latest = acc.recent.first().map(|&i| tree.sessions[i]);
    let source = |estimated| {
        if estimated {
            CostSource::Estimated
        } else {
            CostSource::Recorded
        }
    };
    let totals = DashboardTotals {
        sessions: acc.metrics.sessions,
        messages: acc.metrics.messages,
        tokens: acc.metrics.tokens,
        cost: acc.metrics.cost,
        cost_recorded: acc.recorded,
        cost_estimated: acc.estimated,
        cache_read_tokens: acc.cache_read,
        cost_source: (acc.metrics.cost > 0.0).then(|| source(acc.estimated > 0.0)),
        latest_activity: latest.map(|s| s.time_updated).filter(|&time| time != 0.0),
        latest_activity_project: latest.map(|s| {
            project_names
                .get(&(
                    s.project_identity.kind.as_str(),
                    s.project_identity.key.as_str(),
                ))
                .map(|name| (*name).to_owned())
                .unwrap_or_else(|| s.project_identity.display_name.clone())
        }),
        latest_activity_agent: latest.map(|s| s.reference.agent_name.to_lowercase()),
        previous: options.compare.map(|(from, to)| {
            let m = accumulate_totals(tree, options.scope, facts, Some(from), to);
            DashboardPreviousTotals {
                sessions: m.sessions,
                messages: m.messages,
                tokens: m.tokens,
                cost: m.cost,
            }
        }),
    };
    acc.agents
        .retain(|(_, m)| m.sessions > 0 || m.messages > 0 || m.tokens > 0.0 || m.cost > 0.0);
    acc.agents
        .sort_by(|(_, a), (_, b)| b.sessions.cmp(&a.sessions).then(b.cost.total_cmp(&a.cost)));
    let per_agent = acc
        .agents
        .iter()
        .map(|(name, m)| {
            let info = options.agent_info.and_then(|map| map.get(name));
            let field = |key| info.and_then(|i| i.get(key));
            DashboardAgentStat {
                sessions: m.sessions,
                messages: m.messages,
                tokens: m.tokens,
                cost: m.cost,
                name: name.clone(),
                display_name: field("displayName")
                    .and_then(Value::as_str)
                    .unwrap_or(name)
                    .to_owned(),
                icon: field("icon")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                icon_colored: field("iconColored").and_then(Value::as_bool),
            }
        })
        .collect();
    let daily_activity = acc
        .daily
        .iter()
        .map(|(date, b)| DashboardDailyBucket {
            date: date.format("%Y-%m-%d").to_string(),
            sessions: b.sessions,
            messages: b.messages,
            cost: b.cost,
            input: b.input,
            output: b.output,
            cache_read: b.cache_read,
            cache_create: b.cache_create,
        })
        .collect();
    acc.models.sort_by(|a, b| b.1.total_cmp(&a.1));
    let model_distribution = acc
        .models
        .iter()
        .map(|(model, tokens, sessions)| ModelDistributionEntry {
            model: model.clone(),
            tokens: *tokens,
            sessions: sessions.len(),
        })
        .collect();
    acc.model_costs.sort_by(|a, b| b.cost.total_cmp(&a.cost));
    let has_facts = !matches!(facts, FactsSource::None);
    let model_cost = has_facts.then(|| {
        acc.model_costs
            .iter()
            .take(20)
            .map(|m| ModelCostEntry {
                model: m.model.clone(),
                cost: m.cost,
                cost_recorded: m.cost_recorded,
                cost_estimated: m.cost - m.cost_recorded,
            })
            .collect()
    });
    acc.projects
        .sort_by(|a, b| b.metrics.cost.total_cmp(&a.metrics.cost));
    let per_project = acc
        .projects
        .iter_mut()
        .take(12)
        .map(|p| {
            p.agents.sort_by(|a, b| b.1.cmp(&a.1));
            Ok(DashboardProjectStat {
                sessions: p.metrics.sessions,
                messages: p.metrics.messages,
                tokens: p.metrics.tokens,
                cost: p.metrics.cost,
                identity_kind: closed(p.kind.clone())?,
                identity_key: p.key.clone(),
                display_name: project_names
                    .get(&(p.kind.as_str(), p.key.as_str()))
                    .map(|name| (*name).to_owned())
                    .unwrap_or_else(|| p.name.clone()),
                agents: p.agents.iter().map(|(name, _)| name.clone()).collect(),
                sparkline: p.sparkline.clone(),
                cost_source: (p.metrics.cost > 0.0).then(|| source(p.estimated)),
            })
        })
        .collect::<Result<_, serde::de::value::Error>>()?;
    let remainder = &acc.projects[acc.projects.len().min(12)..];
    // Float Sum uses negative zero for an empty iterator; the wire contract uses positive zero.
    let project_rollup = DashboardProjectRollup {
        projects: remainder.len(),
        sessions: remainder.iter().map(|p| p.metrics.sessions).sum(),
        tokens: remainder.iter().fold(0.0, |sum, p| sum + p.metrics.tokens),
        cost: remainder.iter().fold(0.0, |sum, p| sum + p.metrics.cost),
    };
    let recent_sessions = acc
        .recent
        .iter()
        .map(|&i| referenced(tree.sessions[i].clone()))
        .collect::<Result<_, _>>()?;
    let mut smart_tag_distribution: Vec<DashboardSmartTagStat> = SmartTag::ALL
        .into_iter()
        .filter_map(|tag| {
            let (sessions, cost) = acc.smart_tags[tag.index()];
            (sessions > 0).then_some(DashboardSmartTagStat {
                tag,
                sessions,
                cost,
            })
        })
        .collect();
    smart_tag_distribution.sort_by(|a, b| {
        b.cost
            .total_cmp(&a.cost)
            .then_with(|| b.sessions.cmp(&a.sessions))
            .then_with(|| a.tag.index().cmp(&b.tag.index()))
    });
    Ok(DashboardAggregate {
        totals,
        scope_counts: ScopeCounts {
            projects: acc.project_keys.len(),
            agents: acc.agent_keys.len(),
        },
        per_agent,
        daily_activity,
        model_distribution,
        model_cost,
        per_project,
        project_rollup,
        recent_sessions,
        smart_tag_distribution,
    })
}

fn for_each_smart_tag(session: &SessionHead, mut f: impl FnMut(usize)) {
    let mut seen = 0u16;
    for raw in &session.smart_tags {
        if let Some(tag) = SmartTag::parse(raw) {
            let index = tag.index();
            let bit = 1u16 << index;
            if seen & bit == 0 {
                seen |= bit;
                f(index);
            }
        }
    }
}

#[cfg(test)]
mod tests;
