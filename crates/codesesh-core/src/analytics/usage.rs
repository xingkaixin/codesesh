use super::{
    DashboardScope,
    attribution::{self, ContributionModelCosts, ContributionModels, FactsSource},
    load_compact_cost_facts_for_tree,
    time_zone::{DashboardTimeZone, DateCache},
};
use crate::{
    model::{CostSource, SessionHead, SessionReference},
    projects::{
        ProjectScopeMatcher, create_project_scope_matcher, matches_project_scope,
        preferred_project_display_names_borrowed,
    },
    session_list::{SessionTree, SessionTreeView, in_window},
};
use anyhow::Result;
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UsageMode {
    Daily,
    Weekly,
    Monthly,
    Session,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageModelBreakdown {
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_read_tokens: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_create_tokens: Option<f64>,
    pub total_tokens: f64,
    pub cost_recorded: f64,
    pub cost_estimated: f64,
    pub total_cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_source: Option<CostSource>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageTotals {
    pub sessions: usize,
    pub messages: usize,
    pub input_tokens: f64,
    pub output_tokens: f64,
    pub cache_read_tokens: f64,
    pub cache_create_tokens: f64,
    pub total_tokens: f64,
    pub cost_recorded: f64,
    pub cost_estimated: f64,
    pub total_cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_source: Option<CostSource>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageBucket {
    pub period: String,
    pub sessions: usize,
    pub messages: usize,
    pub input_tokens: f64,
    pub output_tokens: f64,
    pub cache_read_tokens: f64,
    pub cache_create_tokens: f64,
    pub total_tokens: f64,
    pub cost_recorded: f64,
    pub cost_estimated: f64,
    pub total_cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_source: Option<CostSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub models: Option<Vec<UsageModelBreakdown>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSessionEntry {
    pub reference: SessionReference,
    #[serde(rename = "ref")]
    pub ref_str: String,
    pub agent: String,
    pub title: String,
    pub project: String,
    pub time_updated: f64,
    pub messages: usize,
    pub input_tokens: f64,
    pub output_tokens: f64,
    pub cache_read_tokens: f64,
    pub cache_create_tokens: f64,
    pub total_tokens: f64,
    pub cost_recorded: f64,
    pub cost_estimated: f64,
    pub total_cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_source: Option<CostSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub models: Option<Vec<UsageModelBreakdown>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageReport {
    pub mode: UsageMode,
    pub time_zone: String,
    pub from: Option<f64>,
    pub to: f64,
    pub totals: UsageTotals,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buckets: Option<Vec<UsageBucket>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sessions: Option<Vec<UsageSessionEntry>>,
}

pub struct UsageOptions<'a> {
    pub mode: UsageMode,
    pub agents: &'a [String],
    pub cwd: Option<&'a str>,
    pub from: Option<f64>,
    pub to: f64,
    pub time_zone: &'a DashboardTimeZone,
    pub breakdown: bool,
    pub limit: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PeriodKey {
    Day(NaiveDate),
    Week(NaiveDate),
    Month(i32, u32),
}

impl PeriodKey {
    fn from_date(mode: UsageMode, date: NaiveDate) -> Self {
        match mode {
            UsageMode::Daily | UsageMode::Session => Self::Day(date),
            UsageMode::Weekly => {
                let offset = i64::from(date.weekday().num_days_from_monday());
                Self::Week(date - Duration::days(offset))
            }
            UsageMode::Monthly => Self::Month(date.year(), date.month()),
        }
    }

    fn label(self) -> String {
        match self {
            Self::Day(date) => date.format("%Y-%m-%d").to_string(),
            Self::Week(monday) => {
                let iso = monday.iso_week();
                format!("{:04}-W{:02}", iso.year(), iso.week())
            }
            Self::Month(year, month) => format!("{year:04}-{month:02}"),
        }
    }
}

#[derive(Default)]
struct ModelAcc {
    input: f64,
    output: f64,
    cache_read: f64,
    cache_create: f64,
    total_tokens: f64,
    has_split_tokens: bool,
    has_unsplit_tokens: bool,
    cost_recorded: f64,
    cost_estimated: f64,
}

impl ModelAcc {
    fn total_cost(&self) -> f64 {
        self.cost_recorded + self.cost_estimated
    }

    fn add_cost(&mut self, cost: f64, cost_recorded: f64) {
        if cost <= 0.0 {
            return;
        }
        let recorded = cost_recorded.clamp(0.0, cost);
        self.cost_recorded += recorded;
        self.cost_estimated += cost - recorded;
    }

    fn into_breakdown(self, model: String) -> UsageModelBreakdown {
        let total_cost = self.total_cost();
        let cost_source = resolved_cost_source(total_cost, self.cost_estimated);
        let split_known = self.has_split_tokens && !self.has_unsplit_tokens;
        UsageModelBreakdown {
            model,
            input_tokens: split_known.then_some(self.input),
            output_tokens: split_known.then_some(self.output),
            cache_read_tokens: split_known.then_some(self.cache_read),
            cache_create_tokens: split_known.then_some(self.cache_create),
            total_tokens: self.total_tokens,
            cost_recorded: self.cost_recorded,
            cost_estimated: self.cost_estimated,
            total_cost: cost_source.is_some().then_some(total_cost),
            cost_source,
        }
    }
}

#[derive(Default)]
struct MetricAcc {
    sessions: usize,
    messages: usize,
    input: f64,
    output: f64,
    cache_read: f64,
    cache_create: f64,
    total_tokens: f64,
    cost_recorded: f64,
    cost_estimated: f64,
    models: HashMap<String, ModelAcc>,
}

impl MetricAcc {
    fn total_cost(&self) -> f64 {
        self.cost_recorded + self.cost_estimated
    }

    fn is_active(&self) -> bool {
        self.sessions > 0
            || self.messages > 0
            || self.total_tokens > 0.0
            || self.input > 0.0
            || self.output > 0.0
            || self.cache_read > 0.0
            || self.cache_create > 0.0
            || self.total_cost() > 0.0
    }

    fn record_contribution(
        &mut self,
        c: &attribution::ContributionRef<'_>,
        active_usage: bool,
        active_cost: bool,
        track_models: bool,
    ) {
        let non_cache_input = (c.input - c.cache_read - c.cache_create).max(0.0);
        if active_usage {
            self.messages += c.messages;
            self.input += non_cache_input;
            self.output += c.output;
            self.cache_read += c.cache_read;
            self.cache_create += c.cache_create;
            self.total_tokens += c.tokens;
            if track_models {
                match c.models {
                    ContributionModels::None => {}
                    ContributionModels::Single(model, tokens) => {
                        if !model.is_empty() && tokens > 0.0 {
                            let entry = self.models.entry(model.to_owned()).or_default();
                            entry.input += non_cache_input;
                            entry.output += c.output;
                            entry.cache_read += c.cache_read;
                            entry.cache_create += c.cache_create;
                            entry.total_tokens += tokens;
                            entry.has_split_tokens = true;
                        }
                    }
                    ContributionModels::Map(map) => {
                        for (model, &tokens) in map {
                            if !model.is_empty() && tokens > 0.0 {
                                let entry = self.models.entry(model.clone()).or_default();
                                entry.total_tokens += tokens;
                                entry.has_unsplit_tokens = true;
                            }
                        }
                    }
                }
            }
        }
        if active_cost {
            if c.source == CostSource::Estimated {
                self.cost_estimated += c.cost;
            } else {
                self.cost_recorded += c.cost;
            }
            if track_models {
                match c.model_costs {
                    ContributionModelCosts::None => {}
                    ContributionModelCosts::Single(model, cost, cost_recorded) => {
                        if !model.is_empty() && cost > 0.0 {
                            self.models
                                .entry(model.to_owned())
                                .or_default()
                                .add_cost(cost, cost_recorded);
                        }
                    }
                    ContributionModelCosts::Slice(slice) => {
                        for model in slice {
                            if !model.model.is_empty() && model.cost > 0.0 {
                                self.models
                                    .entry(model.model.clone())
                                    .or_default()
                                    .add_cost(model.cost, model.cost_recorded);
                            }
                        }
                    }
                }
            }
        }
    }

    fn take_models(&mut self) -> Vec<UsageModelBreakdown> {
        let mut models: Vec<UsageModelBreakdown> = self
            .models
            .drain()
            .filter(|(_, acc)| acc.total_tokens > 0.0 || acc.total_cost() > 0.0)
            .map(|(name, acc)| acc.into_breakdown(name))
            .collect();
        models.sort_by(|a, b| {
            b.total_cost
                .unwrap_or(0.0)
                .total_cmp(&a.total_cost.unwrap_or(0.0))
                .then_with(|| b.total_tokens.total_cmp(&a.total_tokens))
                .then_with(|| a.model.cmp(&b.model))
        });
        models
    }
}

fn resolved_cost_source(total_cost: f64, cost_estimated: f64) -> Option<CostSource> {
    (total_cost > 0.0).then_some(if cost_estimated > 0.0 {
        CostSource::Estimated
    } else {
        CostSource::Recorded
    })
}

fn matches_usage_filter(
    session: &SessionHead,
    agents: &[String],
    cwd_matcher: Option<&ProjectScopeMatcher>,
) -> bool {
    let agent_ok = agents.is_empty()
        || agents
            .iter()
            .any(|agent| session.reference.agent_name.eq_ignore_ascii_case(agent));
    let cwd_ok = cwd_matcher.is_none_or(|matcher| matches_project_scope(session, matcher));
    agent_ok && cwd_ok
}

pub fn build_usage_report(
    connection: &Connection,
    sessions: &[SessionHead],
    options: &UsageOptions<'_>,
) -> Result<UsageReport> {
    let cwd_matcher = options
        .cwd
        .filter(|cwd| !cwd.is_empty())
        .map(create_project_scope_matcher);
    let scoped_refs: Vec<&SessionHead> = if options.agents.is_empty() && cwd_matcher.is_none() {
        sessions.iter().collect()
    } else {
        let full_tree = SessionTree::from_refs(sessions.iter());
        let full_view = full_tree.view();
        let mut stack = Vec::new();
        let mut selected = Vec::new();
        for &entry in full_view.entries {
            if matches_usage_filter(
                full_view.sessions[entry],
                options.agents,
                cwd_matcher.as_ref(),
            ) {
                full_view.visit_descendants(entry, &mut stack, |idx| {
                    selected.push(full_tree.sessions[idx]);
                });
            }
        }
        selected
    };
    let tree = SessionTree::from_refs(scoped_refs.iter().copied());
    let view = tree.view();
    let scope = DashboardScope {
        agent: (options.agents.len() == 1).then(|| options.agents[0].to_ascii_lowercase()),
        project_kind: None,
        project_key: None,
    };
    let compact = load_compact_cost_facts_for_tree(
        connection,
        &view,
        &scope,
        options.from,
        Some(options.to),
        true,
    )?;
    Ok(build_usage_report_with_facts(
        &scoped_refs,
        &view,
        &scope,
        options,
        FactsSource::Compact(&compact),
    ))
}

pub(crate) fn build_usage_report_with_facts(
    sessions: &[&SessionHead],
    tree: &SessionTreeView<'_>,
    scope: &DashboardScope,
    options: &UsageOptions<'_>,
    facts: FactsSource<'_>,
) -> UsageReport {
    let cwd_matcher = options
        .cwd
        .filter(|cwd| !cwd.is_empty())
        .map(create_project_scope_matcher);
    let mut date_cache = DateCache::default();
    let mut totals = MetricAcc::default();
    let mut buckets: BTreeMap<PeriodKey, MetricAcc> = BTreeMap::new();
    let mut session_rows: HashMap<usize, MetricAcc> = HashMap::new();

    for &entry in tree.entries {
        let session = tree.sessions[entry];
        if !matches_usage_filter(session, options.agents, cwd_matcher.as_ref())
            || !in_window(session.time_updated, options.from, Some(options.to))
        {
            continue;
        }
        totals.sessions += 1;
        if options.mode == UsageMode::Session {
            session_rows.entry(entry).or_default().sessions += 1;
        } else {
            let date = date_cache.date(options.time_zone, session.time_updated);
            let key = PeriodKey::from_date(options.mode, date);
            buckets.entry(key).or_default().sessions += 1;
        }
    }

    attribution::visit_contributions(tree, scope, options.from, options.to, facts, |c| {
        if !matches_usage_filter(tree.sessions[c.entry], options.agents, cwd_matcher.as_ref()) {
            return;
        }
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
        totals.record_contribution(&c, active_usage, active_cost, false);
        if options.mode == UsageMode::Session {
            session_rows
                .entry(c.entry)
                .or_default()
                .record_contribution(&c, active_usage, active_cost, options.breakdown);
        } else {
            let date = date_cache.date(options.time_zone, c.time);
            let key = PeriodKey::from_date(options.mode, date);
            buckets.entry(key).or_default().record_contribution(
                &c,
                active_usage,
                active_cost,
                options.breakdown,
            );
        }
    });

    let total_cost = totals.total_cost();
    let totals_cost_source = resolved_cost_source(total_cost, totals.cost_estimated);
    let report_totals = UsageTotals {
        sessions: totals.sessions,
        messages: totals.messages,
        input_tokens: totals.input,
        output_tokens: totals.output,
        cache_read_tokens: totals.cache_read,
        cache_create_tokens: totals.cache_create,
        total_tokens: totals.total_tokens,
        cost_recorded: totals.cost_recorded,
        cost_estimated: totals.cost_estimated,
        total_cost: totals_cost_source.is_some().then_some(total_cost),
        cost_source: totals_cost_source,
    };

    if options.mode == UsageMode::Session {
        let project_names = preferred_project_display_names_borrowed(sessions);
        let mut entries: Vec<UsageSessionEntry> = session_rows
            .into_iter()
            .filter(|(_, acc)| acc.is_active())
            .map(|(entry_idx, mut acc)| {
                let head = tree.sessions[entry_idx];
                let project = project_names
                    .get(&(
                        head.project_identity.kind.as_str(),
                        head.project_identity.key.as_str(),
                    ))
                    .map(|name| (*name).to_owned())
                    .filter(|name| !name.is_empty())
                    .or_else(|| {
                        (!head.project_identity.display_name.is_empty())
                            .then(|| head.project_identity.display_name.clone())
                    })
                    .unwrap_or_else(|| head.directory.clone());
                let cost = acc.total_cost();
                let cost_source = resolved_cost_source(cost, acc.cost_estimated);
                let models = options.breakdown.then(|| acc.take_models());
                UsageSessionEntry {
                    ref_str: head.reference.format_cli_ref(),
                    agent: head.reference.agent_name.to_lowercase(),
                    title: head
                        .display_title
                        .clone()
                        .unwrap_or_else(|| head.title.clone()),
                    project,
                    time_updated: head.time_updated,
                    reference: head.reference.clone(),
                    messages: acc.messages,
                    input_tokens: acc.input,
                    output_tokens: acc.output,
                    cache_read_tokens: acc.cache_read,
                    cache_create_tokens: acc.cache_create,
                    total_tokens: acc.total_tokens,
                    cost_recorded: acc.cost_recorded,
                    cost_estimated: acc.cost_estimated,
                    total_cost: cost_source.is_some().then_some(cost),
                    cost_source,
                    models,
                }
            })
            .collect();
        entries.sort_by(|a, b| {
            b.total_cost
                .unwrap_or(0.0)
                .total_cmp(&a.total_cost.unwrap_or(0.0))
                .then_with(|| b.time_updated.total_cmp(&a.time_updated))
                .then_with(|| a.ref_str.cmp(&b.ref_str))
        });
        if let Some(limit) = options.limit {
            entries.truncate(limit);
        }
        UsageReport {
            mode: options.mode,
            time_zone: options.time_zone.name().to_owned(),
            from: options.from,
            to: options.to,
            totals: report_totals,
            buckets: None,
            sessions: Some(entries),
        }
    } else {
        let report_buckets: Vec<UsageBucket> = buckets
            .into_iter()
            .filter(|(_, acc)| acc.is_active())
            .map(|(key, mut acc)| {
                let cost = acc.total_cost();
                let cost_source = resolved_cost_source(cost, acc.cost_estimated);
                let models = options.breakdown.then(|| acc.take_models());
                UsageBucket {
                    period: key.label(),
                    sessions: acc.sessions,
                    messages: acc.messages,
                    input_tokens: acc.input,
                    output_tokens: acc.output,
                    cache_read_tokens: acc.cache_read,
                    cache_create_tokens: acc.cache_create,
                    total_tokens: acc.total_tokens,
                    cost_recorded: acc.cost_recorded,
                    cost_estimated: acc.cost_estimated,
                    total_cost: cost_source.is_some().then_some(cost),
                    cost_source,
                    models,
                }
            })
            .collect();
        UsageReport {
            mode: options.mode,
            time_zone: options.time_zone.name().to_owned(),
            from: options.from,
            to: options.to,
            totals: report_totals,
            buckets: Some(report_buckets),
            sessions: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        analytics::{
            CostFactsIndex, DashboardCostFacts, DashboardOptions, MessageCostFact,
            SessionCostSummary, build_dashboard_with_tree,
        },
        model::{LOCAL_SOURCE_NODE_ID, ProjectIdentity, SessionStats},
    };
    use chrono::DateTime;

    fn ts(rfc3339: &str) -> f64 {
        DateTime::parse_from_rfc3339(rfc3339)
            .unwrap()
            .timestamp_millis() as f64
    }

    #[allow(clippy::too_many_arguments)]
    fn make_head(
        agent: &str,
        id: &str,
        dir: &str,
        updated: f64,
        messages: usize,
        input: f64,
        output: f64,
        cache_read: f64,
        cache_create: f64,
        cost: f64,
        cost_source: Option<CostSource>,
    ) -> SessionHead {
        SessionHead {
            version: None,
            summary_files: None,
            reference: SessionReference {
                source_node_id: LOCAL_SOURCE_NODE_ID.into(),
                agent_name: agent.into(),
                session_id: id.into(),
            },
            title: format!("Session {id}"),
            directory: dir.into(),
            display_title: None,
            parent_reference: None,
            project_identity: ProjectIdentity {
                kind: "path".into(),
                key: dir.into(),
                display_name: dir.rsplit('/').next().unwrap_or(dir).into(),
            },
            recorded_git_remotes: Vec::new(),
            project_identity_resolver_revision: None,
            project_identity_input_signature: None,
            time_created: updated - 1000.0,
            time_updated: updated,
            stats: SessionStats {
                cost_inputs: Vec::new(),
                message_count: messages,
                total_input_tokens: input,
                total_output_tokens: output,
                total_cost: cost,
                cost_source,
                total_tokens: Some(input + output),
                total_cache_read_tokens: (cache_read > 0.0).then_some(cache_read),
                total_cache_create_tokens: (cache_create > 0.0).then_some(cache_create),
            },
            model_usage: None,
            smart_tags: Vec::new(),
            smart_tags_source_updated_at: None,
            smart_tags_classifier_revision: None,
        }
    }

    fn make_index(head: &SessionHead, messages: Vec<MessageCostFact>) -> DashboardCostFacts {
        let mut summary = SessionCostSummary {
            reference: head.reference.clone(),
            message_count: 0,
            untimed_message_count: 0,
            input_tokens: 0.0,
            output_tokens: 0.0,
            reasoning_tokens: 0.0,
            cache_read_tokens: 0.0,
            cache_create_tokens: 0.0,
            untimed_input_tokens: 0.0,
            untimed_output_tokens: 0.0,
            untimed_reasoning_tokens: 0.0,
            untimed_cache_read_tokens: 0.0,
            untimed_cache_create_tokens: 0.0,
            message_cost: 0.0,
            untimed_message_cost: 0.0,
            model_costs: Vec::new(),
        };
        for m in &messages {
            summary.message_count += m.message_count;
            summary.input_tokens += m.input_tokens;
            summary.output_tokens += m.output_tokens;
            summary.reasoning_tokens += m.reasoning_tokens;
            summary.cache_read_tokens += m.cache_read_tokens;
            summary.cache_create_tokens += m.cache_create_tokens;
            summary.message_cost += m.cost;
        }
        DashboardCostFacts {
            messages,
            sessions: vec![summary],
        }
    }

    #[test]
    fn daily_weekly_monthly_session_and_dashboard_parity() {
        // Sunday 2026-03-01T23:30:00Z and Monday 2026-03-02T10:00:00Z, plus April 2026-04-05T12:00:00Z
        let s1 = make_head(
            "claudecode",
            "s1",
            "/work/alpha",
            ts("2026-03-01T23:30:00Z"),
            2,
            1000.0,
            200.0,
            600.0,
            100.0,
            0.35,
            Some(CostSource::Recorded),
        );
        let s2 = make_head(
            "codex",
            "s2",
            "/work/beta",
            ts("2026-04-05T12:00:00Z"),
            1,
            500.0,
            100.0,
            100.0,
            0.0,
            0.15,
            Some(CostSource::Estimated),
        );
        let mut facts = make_index(
            &s1,
            vec![
                MessageCostFact {
                    reference: s1.reference.clone(),
                    time: ts("2026-03-01T23:30:00Z"),
                    message_count: 1,
                    model: Some("claude-sonnet-4".into()),
                    input_tokens: 600.0,
                    output_tokens: 120.0,
                    reasoning_tokens: 0.0,
                    cache_read_tokens: 400.0,
                    cache_create_tokens: 50.0,
                    cost: 0.20,
                    cost_source: Some(CostSource::Recorded),
                },
                MessageCostFact {
                    reference: s1.reference.clone(),
                    time: ts("2026-03-02T10:00:00Z"),
                    message_count: 1,
                    model: Some("claude-opus-4".into()),
                    input_tokens: 400.0,
                    output_tokens: 80.0,
                    reasoning_tokens: 0.0,
                    cache_read_tokens: 200.0,
                    cache_create_tokens: 50.0,
                    cost: 0.15,
                    cost_source: Some(CostSource::Recorded),
                },
            ],
        );
        let f2 = make_index(
            &s2,
            vec![MessageCostFact {
                reference: s2.reference.clone(),
                time: ts("2026-04-05T12:00:00Z"),
                message_count: 1,
                model: Some("gpt-5".into()),
                input_tokens: 500.0,
                output_tokens: 100.0,
                reasoning_tokens: 0.0,
                cache_read_tokens: 100.0,
                cache_create_tokens: 0.0,
                cost: 0.15,
                cost_source: Some(CostSource::Estimated),
            }],
        );
        facts.messages.extend(f2.messages);
        facts.sessions.extend(f2.sessions);
        let index = CostFactsIndex::from(facts);

        let heads = vec![s1, s2];
        let refs: Vec<&SessionHead> = heads.iter().collect();
        let tree = SessionTree::from_refs(refs.iter().copied());
        let view = tree.view();
        let scope = DashboardScope::default();
        let utc: DashboardTimeZone = "UTC".parse().unwrap();
        let from = Some(ts("2026-03-01T00:00:00Z"));
        let to = ts("2026-04-30T23:59:59Z");

        // Compare totals against build_dashboard_with_tree
        let dashboard = build_dashboard_with_tree(
            &refs,
            &view,
            &DashboardOptions {
                by_agent_names: &["claudecode".into(), "codex".into()],
                scope: &scope,
                from,
                to,
                agent_info: None,
                compare: None,
                cost_facts: Some(&index),
                time_zone: &utc,
            },
            FactsSource::Index(&index),
        )
        .unwrap();

        let daily = build_usage_report_with_facts(
            &refs,
            &view,
            &scope,
            &UsageOptions {
                mode: UsageMode::Daily,
                agents: &[],
                cwd: None,
                from,
                to,
                time_zone: &utc,
                breakdown: true,
                limit: None,
            },
            FactsSource::Index(&index),
        );
        assert_eq!(daily.totals.sessions, dashboard.totals.sessions);
        assert_eq!(daily.totals.messages, dashboard.totals.messages);
        assert!((daily.totals.total_tokens - dashboard.totals.tokens).abs() < 1e-9);
        assert!((daily.totals.cache_read_tokens - dashboard.totals.cache_read_tokens).abs() < 1e-9);
        assert!((daily.totals.total_cost.unwrap() - dashboard.totals.cost).abs() < 1e-9);
        assert!((daily.totals.cost_recorded - dashboard.totals.cost_recorded).abs() < 1e-9);
        assert!((daily.totals.cost_estimated - dashboard.totals.cost_estimated).abs() < 1e-9);
        assert_eq!(daily.totals.cost_source, Some(CostSource::Estimated));

        let buckets = daily.buckets.as_ref().unwrap();
        assert_eq!(
            buckets
                .iter()
                .map(|b| b.period.as_str())
                .collect::<Vec<_>>(),
            vec!["2026-03-01", "2026-03-02", "2026-04-05"]
        );
        assert_eq!(
            buckets[0].models.as_ref().unwrap()[0].model,
            "claude-sonnet-4"
        );
        assert!((buckets[0].input_tokens - 150.0).abs() < 1e-9);
        assert!((buckets[0].cache_read_tokens - 400.0).abs() < 1e-9);
        assert!((buckets[0].cache_create_tokens - 50.0).abs() < 1e-9);

        // Weekly: 2026-03-01 is Sunday (2026-W09), 2026-03-02 is Monday (2026-W10), 2026-04-05 is 2026-W14
        let weekly = build_usage_report_with_facts(
            &refs,
            &view,
            &scope,
            &UsageOptions {
                mode: UsageMode::Weekly,
                agents: &[],
                cwd: None,
                from,
                to,
                time_zone: &utc,
                breakdown: false,
                limit: None,
            },
            FactsSource::Index(&index),
        );
        assert_eq!(
            weekly
                .buckets
                .as_ref()
                .unwrap()
                .iter()
                .map(|b| b.period.as_str())
                .collect::<Vec<_>>(),
            vec!["2026-W09", "2026-W10", "2026-W14"]
        );
        assert!(weekly.buckets.as_ref().unwrap()[0].models.is_none());

        // Time zone shift: in Asia/Tokyo (+09:00), 2026-03-01T23:30:00Z becomes 2026-03-02 (Monday, 2026-W10)!
        let tokyo: DashboardTimeZone = "Asia/Tokyo".parse().unwrap();
        let tokyo_weekly = build_usage_report_with_facts(
            &refs,
            &view,
            &scope,
            &UsageOptions {
                mode: UsageMode::Weekly,
                agents: &[],
                cwd: None,
                from,
                to,
                time_zone: &tokyo,
                breakdown: true,
                limit: None,
            },
            FactsSource::Index(&index),
        );
        let tokyo_buckets = tokyo_weekly.buckets.as_ref().unwrap();
        assert_eq!(
            tokyo_buckets
                .iter()
                .map(|b| b.period.as_str())
                .collect::<Vec<_>>(),
            vec!["2026-W10", "2026-W14"]
        );
        assert_eq!(tokyo_buckets[0].models.as_ref().unwrap().len(), 2);

        // Monthly
        let monthly = build_usage_report_with_facts(
            &refs,
            &view,
            &scope,
            &UsageOptions {
                mode: UsageMode::Monthly,
                agents: &[],
                cwd: None,
                from,
                to,
                time_zone: &utc,
                breakdown: false,
                limit: None,
            },
            FactsSource::Index(&index),
        );
        assert_eq!(
            monthly
                .buckets
                .as_ref()
                .unwrap()
                .iter()
                .map(|b| b.period.as_str())
                .collect::<Vec<_>>(),
            vec!["2026-03", "2026-04"]
        );

        // Session mode with limit=1 (ordered by cost desc -> s1 first)
        let session_report = build_usage_report_with_facts(
            &refs,
            &view,
            &scope,
            &UsageOptions {
                mode: UsageMode::Session,
                agents: &[],
                cwd: None,
                from,
                to,
                time_zone: &utc,
                breakdown: true,
                limit: Some(1),
            },
            FactsSource::Index(&index),
        );
        assert!(session_report.buckets.is_none());
        let rows = session_report.sessions.as_ref().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].ref_str, "claudecode://s1");
        assert_eq!(rows[0].models.as_ref().unwrap().len(), 2);
        assert_eq!(session_report.totals.sessions, 2);

        // CWD and agent filter
        let filtered = build_usage_report_with_facts(
            &refs,
            &view,
            &scope,
            &UsageOptions {
                mode: UsageMode::Daily,
                agents: &["codex".into()],
                cwd: Some("/work/beta"),
                from,
                to,
                time_zone: &utc,
                breakdown: false,
                limit: None,
            },
            FactsSource::Index(&index),
        );
        assert_eq!(filtered.totals.sessions, 1);
        assert!((filtered.totals.cost_estimated - 0.15).abs() < 1e-9);
        assert!((filtered.totals.cost_recorded - 0.0).abs() < 1e-9);
    }

    #[test]
    fn fallback_model_map_leaves_per_model_token_splits_and_unknown_cost_none() {
        let mut s = make_head(
            "droid",
            "d1",
            "/work/gamma",
            ts("2026-03-05T12:00:00Z"),
            2,
            700.0,
            300.0,
            0.0,
            0.0,
            0.0,
            None,
        );
        s.model_usage = Some(BTreeMap::from([("gpt-5".into(), 1000.0)]));
        let heads = vec![s];
        let refs: Vec<&SessionHead> = heads.iter().collect();
        let tree = SessionTree::from_refs(refs.iter().copied());
        let view = tree.view();
        let scope = DashboardScope::default();
        let utc: DashboardTimeZone = "UTC".parse().unwrap();
        let report = build_usage_report_with_facts(
            &refs,
            &view,
            &scope,
            &UsageOptions {
                mode: UsageMode::Daily,
                agents: &[],
                cwd: None,
                from: Some(ts("2026-03-01T00:00:00Z")),
                to: ts("2026-03-10T00:00:00Z"),
                time_zone: &utc,
                breakdown: true,
                limit: None,
            },
            FactsSource::None,
        );
        assert_eq!(report.totals.total_cost, None);
        assert_eq!(report.totals.cost_source, None);
        let models = report.buckets.unwrap()[0].models.clone().unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].model, "gpt-5");
        assert_eq!(models[0].input_tokens, None);
        assert_eq!(models[0].output_tokens, None);
        assert_eq!(models[0].cache_read_tokens, None);
        assert_eq!(models[0].cache_create_tokens, None);
        assert!((models[0].total_tokens - 1000.0).abs() < 1e-9);
        assert_eq!(models[0].total_cost, None);
    }
}
