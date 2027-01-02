use super::{
    DashboardScope,
    attribution::{self, ContributionModelCosts, ContributionModels, FactsSource},
    load_compact_cost_facts_for_tree,
    time_zone::{DashboardTimeZone, DateCache},
};
use crate::{
    model::{CostSource, ProjectIdentity, SessionHead, SessionReference, SessionStats},
    projects::{
        ProjectScopeMatcher, create_project_scope_matcher, matches_project_scope,
        preferred_project_display_names_borrowed,
    },
    session_list::{SessionTree, SessionTreeView, in_window},
};
use anyhow::Result;
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::{Connection, OptionalExtension, Row, params_from_iter, types::Value};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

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
    build_usage_report_inner(connection, sessions, options, cwd_matcher.as_ref())
}

fn build_usage_report_inner(
    connection: &Connection,
    sessions: &[SessionHead],
    options: &UsageOptions<'_>,
    cwd_matcher: Option<&ProjectScopeMatcher>,
) -> Result<UsageReport> {
    let mut tree = SessionTree::from_refs(sessions.iter());
    if !options.agents.is_empty() || cwd_matcher.is_some() {
        tree.entries.retain(|&entry| {
            matches_usage_filter(tree.sessions[entry], options.agents, cwd_matcher)
        });
    }
    let view = tree.view();
    let scoped_refs: Vec<&SessionHead> = if options.mode == UsageMode::Session {
        if options.agents.is_empty() && cwd_matcher.is_none() {
            sessions.iter().collect()
        } else {
            let mut stack = Vec::new();
            let mut selected = Vec::new();
            for &entry in view.entries {
                view.visit_descendants(entry, &mut stack, |idx| {
                    selected.push(view.sessions[idx]);
                });
            }
            selected
        }
    } else {
        Vec::new()
    };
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
        options.breakdown,
    )?;
    Ok(build_usage_report_with_facts(
        &scoped_refs,
        &view,
        &scope,
        options,
        FactsSource::Compact(&compact),
    ))
}

const USAGE_BATCH_SIZE: usize = 100;

const USAGE_MIN_COLUMNS: &str = "source_node_id,agent_name,session_id,parent_agent_name,parent_session_id,time_created,time_updated,message_count,total_input_tokens,total_output_tokens,total_cost,total_cache_read_tokens,total_cache_create_tokens,total_tokens,cost_source,model_usage_json";

const USAGE_DETAIL_COLUMNS: &str = "source_node_id,agent_name,session_id,parent_agent_name,parent_session_id,time_created,time_updated,message_count,total_input_tokens,total_output_tokens,total_cost,total_cache_read_tokens,total_cache_create_tokens,total_tokens,cost_source,model_usage_json,title,directory,project_identity_kind,project_identity_key,project_display_name";

fn usage_columns(need_details: bool) -> &'static str {
    if need_details {
        USAGE_DETAIL_COLUMNS
    } else {
        USAGE_MIN_COLUMNS
    }
}

fn triple_placeholders(count: usize) -> String {
    let mut out = String::with_capacity(count * 8);
    for index in 0..count {
        if index > 0 {
            out.push(',');
        }
        out.push_str("(?,?,?)");
    }
    out
}

fn read_usage_head(
    row: &Row<'_>,
    need_details: bool,
    need_model_usage: bool,
) -> rusqlite::Result<SessionHead> {
    let source_node_id: String = row.get(0)?;
    let agent_name: String = row.get(1)?;
    let session_id: String = row.get(2)?;
    let parent_agent: Option<String> = row.get(3)?;
    let parent_id: Option<String> = row.get(4)?;
    let parent_reference =
        parent_agent
            .zip(parent_id)
            .map(|(agent_name, session_id)| SessionReference {
                source_node_id: source_node_id.clone(),
                agent_name,
                session_id,
            });
    let time_created: f64 = row.get(5)?;
    let time_updated = row.get::<_, Option<f64>>(6)?.unwrap_or(time_created);
    let cost_source = match row.get_ref(14)? {
        rusqlite::types::ValueRef::Text(b"recorded") => Some(CostSource::Recorded),
        rusqlite::types::ValueRef::Text(b"estimated") => Some(CostSource::Estimated),
        _ => None,
    };
    let model_usage = if need_model_usage {
        match row.get_ref(15)? {
            rusqlite::types::ValueRef::Null => None,
            rusqlite::types::ValueRef::Text(bytes) => {
                serde_json::from_slice(bytes).map(Some).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        15,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })?
            }
            other => {
                return Err(rusqlite::Error::InvalidColumnType(
                    15,
                    String::new(),
                    other.data_type(),
                ));
            }
        }
    } else {
        None
    };
    let (title, directory, project_identity) = if need_details {
        (
            row.get(16)?,
            row.get(17)?,
            ProjectIdentity {
                kind: row.get(18)?,
                key: row.get(19)?,
                display_name: row.get(20)?,
            },
        )
    } else {
        (
            String::new(),
            String::new(),
            ProjectIdentity {
                kind: String::new(),
                key: String::new(),
                display_name: String::new(),
            },
        )
    };
    Ok(SessionHead {
        version: None,
        summary_files: None,
        reference: SessionReference {
            source_node_id,
            agent_name,
            session_id,
        },
        title,
        directory,
        display_title: None,
        parent_reference,
        project_identity,
        recorded_git_remotes: Vec::new(),
        project_identity_resolver_revision: None,
        project_identity_input_signature: None,
        time_created,
        time_updated,
        stats: SessionStats {
            cost_inputs: Vec::new(),
            message_count: row.get::<_, i64>(7)? as usize,
            total_input_tokens: row.get(8)?,
            total_output_tokens: row.get(9)?,
            total_cost: row.get(10)?,
            total_cache_read_tokens: row.get(11)?,
            total_cache_create_tokens: row.get(12)?,
            total_tokens: row.get(13)?,
            cost_source,
        },
        model_usage,
        smart_tags: Vec::new(),
        smart_tags_source_updated_at: None,
        smart_tags_classifier_revision: None,
    })
}

fn batch_load_usage_heads_by_ref(
    connection: &Connection,
    refs: &[SessionReference],
    need_details: bool,
    need_model_usage: bool,
    loaded: &mut HashMap<SessionReference, SessionHead>,
) -> Result<Vec<SessionReference>> {
    let cols = usage_columns(need_details);
    let mut newly_loaded = Vec::new();
    for chunk in refs.chunks(USAGE_BATCH_SIZE) {
        let placeholders = triple_placeholders(chunk.len());
        let sql = format!(
            "SELECT {cols} FROM sessions \
             WHERE publication_id IS NULL \
               AND (source_node_id,agent_name,session_id) IN (VALUES {placeholders})"
        );
        let mut stmt = connection.prepare(&sql)?;
        let params = chunk.iter().flat_map(|r| {
            [
                r.source_node_id.as_str(),
                r.agent_name.as_str(),
                r.session_id.as_str(),
            ]
        });
        let mut rows = stmt.query(params_from_iter(params))?;
        while let Some(row) = rows.next()? {
            let head = read_usage_head(row, need_details, need_model_usage)?;
            let reference = head.reference.clone();
            if let std::collections::hash_map::Entry::Vacant(slot) = loaded.entry(reference.clone())
            {
                slot.insert(head);
                newly_loaded.push(reference);
            }
        }
    }
    Ok(newly_loaded)
}

fn walk_up_parents(
    connection: &Connection,
    need_details: bool,
    need_model_usage: bool,
    loaded: &mut HashMap<SessionReference, SessionHead>,
) -> Result<()> {
    let mut checked: HashSet<SessionReference> = loaded.keys().cloned().collect();
    let mut frontier: Vec<SessionReference> = loaded.keys().cloned().collect();
    while !frontier.is_empty() {
        let mut missing_parents = Vec::new();
        for reference in &frontier {
            if let Some(parent) = loaded
                .get(reference)
                .and_then(|head| head.parent_reference.as_ref())
                && checked.insert(parent.clone())
            {
                missing_parents.push(parent.clone());
            }
        }
        if missing_parents.is_empty() {
            break;
        }
        frontier = batch_load_usage_heads_by_ref(
            connection,
            &missing_parents,
            need_details,
            need_model_usage,
            loaded,
        )?;
    }
    Ok(())
}

fn walk_down_children(
    connection: &Connection,
    initial_roots: Vec<SessionReference>,
    need_details: bool,
    need_model_usage: bool,
    loaded: &mut HashMap<SessionReference, SessionHead>,
) -> Result<()> {
    let cols = usage_columns(need_details);
    let mut expanded: HashSet<SessionReference> = initial_roots.iter().cloned().collect();
    let mut frontier = initial_roots;
    while !frontier.is_empty() {
        let mut next_frontier = Vec::new();
        for chunk in frontier.chunks(USAGE_BATCH_SIZE) {
            let placeholders = triple_placeholders(chunk.len());
            let sql = format!(
                "SELECT {cols} FROM sessions \
                 WHERE publication_id IS NULL \
                   AND (source_node_id,parent_agent_name,parent_session_id) IN (VALUES {placeholders})"
            );
            let mut stmt = connection.prepare(&sql)?;
            let params = chunk.iter().flat_map(|r| {
                [
                    r.source_node_id.as_str(),
                    r.agent_name.as_str(),
                    r.session_id.as_str(),
                ]
            });
            let mut rows = stmt.query(params_from_iter(params))?;
            while let Some(row) = rows.next()? {
                let head = read_usage_head(row, need_details, need_model_usage)?;
                let reference = head.reference.clone();
                loaded.entry(reference.clone()).or_insert(head);
                if expanded.insert(reference.clone()) {
                    next_frontier.push(reference);
                }
            }
        }
        frontier = next_frontier;
    }
    Ok(())
}

fn remote_tail(remote: &str) -> &str {
    remote
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(remote)
}

fn is_fallback_project_name(kind: &str, key: &str, display_name: &str) -> bool {
    kind == "git_remote" && display_name == remote_tail(key)
}

fn better_project_display_candidate(
    candidate: (bool, f64, &SessionReference),
    current: (bool, f64, &SessionReference),
) -> bool {
    candidate
        .0
        .cmp(&current.0)
        .then_with(|| candidate.1.total_cmp(&current.1))
        .then_with(|| {
            (
                &current.2.source_node_id,
                &current.2.agent_name,
                &current.2.session_id,
            )
                .cmp(&(
                    &candidate.2.source_node_id,
                    &candidate.2.agent_name,
                    &candidate.2.session_id,
                ))
        })
        .is_gt()
}

struct RootFilterNode {
    parent_reference: Option<SessionReference>,
    directory: String,
    project_identity: ProjectIdentity,
}

#[derive(Default)]
struct RootFilterCache {
    nodes: HashMap<SessionReference, Option<RootFilterNode>>,
    matches: HashMap<SessionReference, bool>,
}

impl RootFilterCache {
    fn load_node(
        &mut self,
        connection: &Connection,
        reference: &SessionReference,
    ) -> Result<Option<&RootFilterNode>> {
        if !self.nodes.contains_key(reference) {
            let mut stmt = connection.prepare_cached(
                "SELECT parent_agent_name,parent_session_id,directory,\
                        project_identity_kind,project_identity_key,project_display_name \
                 FROM sessions \
                 WHERE source_node_id=?1 AND agent_name=?2 AND session_id=?3 \
                   AND publication_id IS NULL",
            )?;
            let node = stmt
                .query_row(
                    rusqlite::params![
                        reference.source_node_id,
                        reference.agent_name,
                        reference.session_id
                    ],
                    |row| {
                        let parent_agent: Option<String> = row.get(0)?;
                        let parent_id: Option<String> = row.get(1)?;
                        Ok(RootFilterNode {
                            parent_reference: parent_agent.zip(parent_id).map(
                                |(agent_name, session_id)| SessionReference {
                                    source_node_id: reference.source_node_id.clone(),
                                    agent_name,
                                    session_id,
                                },
                            ),
                            directory: row.get(2)?,
                            project_identity: ProjectIdentity {
                                kind: row.get(3)?,
                                key: row.get(4)?,
                                display_name: row.get(5)?,
                            },
                        })
                    },
                )
                .optional()?;
            self.nodes.insert(reference.clone(), node);
        }
        Ok(self.nodes.get(reference).and_then(Option::as_ref))
    }

    fn root_matches(
        &mut self,
        connection: &Connection,
        start: &SessionReference,
        start_node: RootFilterNode,
        agents: &[String],
        cwd_matcher: Option<&ProjectScopeMatcher>,
    ) -> Result<bool> {
        if let Some(&cached) = self.matches.get(start) {
            return Ok(cached);
        }
        self.nodes
            .entry(start.clone())
            .or_insert_with(|| Some(start_node));
        let mut path: Vec<SessionReference> = Vec::new();
        let mut seen = HashSet::new();
        let mut current = start.clone();
        let mut resolved: Option<SessionReference> = None;
        let mut valid = true;
        loop {
            if let Some(&cached) = self.matches.get(&current) {
                for node in &path {
                    self.matches.insert(node.clone(), cached);
                }
                return Ok(cached);
            }
            if !seen.insert(current.clone()) {
                valid = false;
                break;
            }
            let parent = self
                .load_node(connection, &current)?
                .and_then(|node| node.parent_reference.clone());
            if self.nodes.get(&current).and_then(Option::as_ref).is_none() {
                resolved = path.last().cloned();
                break;
            }
            path.push(current.clone());
            match parent {
                Some(parent) => current = parent,
                None => {
                    resolved = Some(current);
                    break;
                }
            }
        }
        let check_ref = |target: &SessionReference,
                         nodes: &HashMap<SessionReference, Option<RootFilterNode>>|
         -> bool {
            let Some(Some(node)) = nodes.get(target) else {
                return false;
            };
            let agent_ok = agents.is_empty()
                || agents
                    .iter()
                    .any(|agent| target.agent_name.eq_ignore_ascii_case(agent));
            let cwd_ok = cwd_matcher.is_none_or(|matcher| {
                let dummy = SessionHead {
                    version: None,
                    summary_files: None,
                    reference: target.clone(),
                    title: String::new(),
                    directory: node.directory.clone(),
                    display_title: None,
                    parent_reference: None,
                    project_identity: node.project_identity.clone(),
                    recorded_git_remotes: Vec::new(),
                    project_identity_resolver_revision: None,
                    project_identity_input_signature: None,
                    time_created: 0.0,
                    time_updated: 0.0,
                    stats: SessionStats::default(),
                    model_usage: None,
                    smart_tags: Vec::new(),
                    smart_tags_source_updated_at: None,
                    smart_tags_classifier_revision: None,
                };
                matches_project_scope(&dummy, matcher)
            });
            agent_ok && cwd_ok
        };
        if valid {
            let root = resolved.unwrap_or_else(|| start.clone());
            let matched = check_ref(&root, &self.nodes);
            for node in path {
                self.matches.insert(node, matched);
            }
            Ok(matched)
        } else {
            // Cyclic nodes become standalone entries in SessionTree.
            let matched = check_ref(start, &self.nodes);
            self.matches.insert(start.clone(), matched);
            Ok(matched)
        }
    }
}

fn reconcile_session_project_names(
    connection: &Connection,
    heads: &[SessionHead],
    entries: &mut [UsageSessionEntry],
    options: &UsageOptions<'_>,
    cwd_matcher: Option<&ProjectScopeMatcher>,
) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    let head_by_ref: HashMap<&SessionReference, &SessionHead> =
        heads.iter().map(|head| (&head.reference, head)).collect();
    let mut target_projects: HashSet<(&str, &str)> = HashSet::new();
    let mut kinds: Vec<&str> = Vec::new();
    let mut keys: Vec<&str> = Vec::new();
    for entry in entries.iter() {
        if let Some(head) = head_by_ref.get(&entry.reference) {
            let pair = (
                head.project_identity.kind.as_str(),
                head.project_identity.key.as_str(),
            );
            if target_projects.insert(pair) {
                if !kinds.contains(&pair.0) {
                    kinds.push(pair.0);
                }
                if !keys.contains(&pair.1) {
                    keys.push(pair.1);
                }
            }
        }
    }
    if target_projects.is_empty() {
        return Ok(());
    }
    let kind_placeholders = vec!["?"; kinds.len()].join(",");
    let key_placeholders = vec!["?"; keys.len()].join(",");
    // Unary `+` keeps the lookup on covering index idx_sessions_heads without touching meta_json.
    let sql = format!(
        "SELECT source_node_id,agent_name,session_id,parent_agent_name,parent_session_id,\
                directory,project_identity_kind,project_identity_key,project_display_name,\
                time_created,time_updated \
         FROM sessions \
         WHERE publication_id IS NULL \
           AND +project_identity_kind IN ({kind_placeholders}) \
           AND +project_identity_key IN ({key_placeholders}) \
         ORDER BY activity_time DESC"
    );
    let mut stmt = connection.prepare(&sql)?;
    let params = kinds.iter().copied().chain(keys.iter().copied());
    let has_filter = !options.agents.is_empty() || cwd_matcher.is_some();
    let mut root_cache = RootFilterCache::default();
    let mut best: HashMap<(String, String), (bool, f64, SessionReference, String)> = HashMap::new();
    let mut rows = stmt.query(params_from_iter(params))?;
    while let Some(row) = rows.next()? {
        let kind: String = row.get(6)?;
        let key: String = row.get(7)?;
        if !target_projects.contains(&(kind.as_str(), key.as_str())) {
            continue;
        }
        let display_name: String = row.get(8)?;
        if display_name.is_empty() {
            continue;
        }
        let source_node_id: String = row.get(0)?;
        let reference = SessionReference {
            source_node_id: source_node_id.clone(),
            agent_name: row.get(1)?,
            session_id: row.get(2)?,
        };
        let time_created: f64 = row.get(9)?;
        let time_updated = row.get::<_, Option<f64>>(10)?.unwrap_or(time_created);
        let non_fallback = !is_fallback_project_name(&kind, &key, &display_name);
        let group_key = (kind.clone(), key.clone());
        let beats_current = match best.get(&group_key) {
            None => true,
            Some((cur_non_fallback, cur_time, cur_ref, _)) => better_project_display_candidate(
                (non_fallback, time_updated, &reference),
                (*cur_non_fallback, *cur_time, cur_ref),
            ),
        };
        if !beats_current {
            continue;
        }
        if has_filter {
            let parent_agent: Option<String> = row.get(3)?;
            let parent_id: Option<String> = row.get(4)?;
            let node = RootFilterNode {
                parent_reference: parent_agent.zip(parent_id).map(|(agent_name, session_id)| {
                    SessionReference {
                        source_node_id,
                        agent_name,
                        session_id,
                    }
                }),
                directory: row.get(5)?,
                project_identity: ProjectIdentity {
                    kind,
                    key,
                    display_name: display_name.clone(),
                },
            };
            if !root_cache.root_matches(
                connection,
                &reference,
                node,
                options.agents,
                cwd_matcher,
            )? {
                continue;
            }
        }
        best.insert(
            group_key,
            (non_fallback, time_updated, reference, display_name),
        );
    }
    for entry in entries.iter_mut() {
        if let Some(head) = head_by_ref.get(&entry.reference)
            && let Some((_, _, _, name)) = best.get(&(
                head.project_identity.kind.clone(),
                head.project_identity.key.clone(),
            ))
        {
            entry.project = name.clone();
        }
    }
    Ok(())
}

impl UsageReport {
    /// Builds a usage report directly from SQLite, loading only window/agent-relevant
    /// session trees and columns while preserving exact parity with `build_usage_report`.
    pub fn query(connection: &Connection, options: &UsageOptions<'_>) -> Result<Self> {
        if options.from.is_some_and(|from| from > options.to) {
            return Ok(Self {
                mode: options.mode,
                time_zone: options.time_zone.name().to_owned(),
                from: options.from,
                to: options.to,
                totals: UsageTotals::default(),
                buckets: (options.mode != UsageMode::Session).then_some(Vec::new()),
                sessions: (options.mode == UsageMode::Session).then_some(Vec::new()),
            });
        }
        let transaction = if connection.is_autocommit() {
            Some(connection.unchecked_transaction()?)
        } else {
            None
        };
        let cwd_matcher = options
            .cwd
            .filter(|cwd| !cwd.is_empty())
            .map(create_project_scope_matcher);
        let need_details = options.mode == UsageMode::Session || cwd_matcher.is_some();
        let need_model_usage = options.breakdown;
        let cols = usage_columns(need_details);

        let (heads, windowed) = if let Some(from) = options.from {
            let mut loaded: HashMap<SessionReference, SessionHead> = HashMap::new();
            {
                let sql = format!(
                    "SELECT {cols} FROM sessions \
                     WHERE publication_id IS NULL AND activity_time>=?1 AND activity_time<=?2 \
                     ORDER BY activity_time DESC"
                );
                let mut stmt = connection.prepare(&sql)?;
                let mut rows = stmt.query(rusqlite::params![from, options.to])?;
                while let Some(row) = rows.next()? {
                    let head = read_usage_head(row, need_details, need_model_usage)?;
                    if !options.agents.is_empty()
                        && head.parent_reference.is_none()
                        && !options
                            .agents
                            .iter()
                            .any(|agent| head.reference.agent_name.eq_ignore_ascii_case(agent))
                    {
                        continue;
                    }
                    loaded.insert(head.reference.clone(), head);
                }
            }
            // Include sessions with usage buckets in [from, to] even when the root updated outside [from, to].
            let mut bucket_refs = Vec::new();
            {
                let mut stmt = connection.prepare_cached(
                    "SELECT DISTINCT source_node_id,agent_name,session_id \
                     FROM session_usage_bucket \
                     WHERE bucket_start>=?1 AND bucket_start<=?2",
                )?;
                let mut rows = stmt.query(rusqlite::params![from, options.to])?;
                while let Some(row) = rows.next()? {
                    let reference = SessionReference {
                        source_node_id: row.get(0)?,
                        agent_name: row.get(1)?,
                        session_id: row.get(2)?,
                    };
                    if !loaded.contains_key(&reference) {
                        bucket_refs.push(reference);
                    }
                }
            }
            if !bucket_refs.is_empty() {
                batch_load_usage_heads_by_ref(
                    connection,
                    &bucket_refs,
                    need_details,
                    need_model_usage,
                    &mut loaded,
                )?;
            }
            // Walk up to resolve true roots/cycles, then walk down from matching in-window roots
            // so descendants outside [from, to] still contribute fallback metrics at root.time_updated.
            walk_up_parents(connection, need_details, need_model_usage, &mut loaded)?;
            let roots_to_expand: Vec<SessionReference> = loaded
                .values()
                .filter(|head| {
                    let is_root = head
                        .parent_reference
                        .as_ref()
                        .is_none_or(|parent| !loaded.contains_key(parent));
                    is_root
                        && matches_usage_filter(head, options.agents, cwd_matcher.as_ref())
                        && in_window(head.time_updated, Some(from), Some(options.to))
                })
                .map(|head| head.reference.clone())
                .collect();
            if !roots_to_expand.is_empty() {
                walk_down_children(
                    connection,
                    roots_to_expand,
                    need_details,
                    need_model_usage,
                    &mut loaded,
                )?;
            }
            let mut heads: Vec<SessionHead> = loaded.into_values().collect();
            heads.sort_by(|left, right| {
                right
                    .time_updated
                    .total_cmp(&left.time_updated)
                    .then_with(|| left.reference.agent_name.cmp(&right.reference.agent_name))
                    .then_with(|| left.reference.session_id.cmp(&right.reference.session_id))
                    .then_with(|| {
                        left.reference
                            .source_node_id
                            .cmp(&right.reference.source_node_id)
                    })
            });
            (heads, true)
        } else if !options.agents.is_empty() {
            let mut loaded: HashMap<SessionReference, SessionHead> = HashMap::new();
            let lowered: Vec<String> = options
                .agents
                .iter()
                .map(|agent| agent.to_ascii_lowercase())
                .collect();
            let placeholders = vec!["?"; lowered.len()].join(",");
            let sql = format!(
                "SELECT {cols} FROM sessions \
                 WHERE publication_id IS NULL AND LOWER(agent_name) IN ({placeholders}) \
                 ORDER BY activity_time DESC"
            );
            let mut stmt = connection.prepare(&sql)?;
            let params = lowered.iter().map(|agent| Value::Text(agent.clone()));
            let mut rows = stmt.query(params_from_iter(params))?;
            while let Some(row) = rows.next()? {
                let head = read_usage_head(row, need_details, need_model_usage)?;
                loaded.insert(head.reference.clone(), head);
            }
            walk_up_parents(connection, need_details, need_model_usage, &mut loaded)?;
            let roots_to_expand: Vec<SessionReference> = loaded
                .values()
                .filter(|head| {
                    let is_root = head
                        .parent_reference
                        .as_ref()
                        .is_none_or(|parent| !loaded.contains_key(parent));
                    is_root && matches_usage_filter(head, options.agents, cwd_matcher.as_ref())
                })
                .map(|head| head.reference.clone())
                .collect();
            if !roots_to_expand.is_empty() {
                walk_down_children(
                    connection,
                    roots_to_expand,
                    need_details,
                    need_model_usage,
                    &mut loaded,
                )?;
            }
            let mut heads: Vec<SessionHead> = loaded.into_values().collect();
            heads.sort_by(|left, right| {
                right
                    .time_updated
                    .total_cmp(&left.time_updated)
                    .then_with(|| left.reference.agent_name.cmp(&right.reference.agent_name))
                    .then_with(|| left.reference.session_id.cmp(&right.reference.session_id))
                    .then_with(|| {
                        left.reference
                            .source_node_id
                            .cmp(&right.reference.source_node_id)
                    })
            });
            (heads, false)
        } else {
            let sql = format!(
                "SELECT {cols} FROM sessions WHERE publication_id IS NULL ORDER BY activity_time DESC,agent_name,session_id"
            );
            let mut stmt = connection.prepare(&sql)?;
            let heads = stmt
                .query_map([], |row| {
                    read_usage_head(row, need_details, need_model_usage)
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            (heads, false)
        };

        let mut report =
            build_usage_report_inner(connection, &heads, options, cwd_matcher.as_ref())?;
        if windowed
            && options.mode == UsageMode::Session
            && let Some(entries) = report.sessions.as_mut()
        {
            reconcile_session_project_names(
                connection,
                &heads,
                entries,
                options,
                cwd_matcher.as_ref(),
            )?;
        }
        if let Some(transaction) = transaction {
            transaction.commit()?;
        }
        Ok(report)
    }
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

    #[test]
    fn query_matches_full_snapshot_across_windows_trees_filters_and_project_names() {
        use crate::{
            agents::ParsedSession,
            model::{DetailFreshness, Message, MessagePart, MessageTokens, Role, SessionDetail},
            storage::Cache,
        };
        use std::path::PathBuf;

        let make_msg =
            |id: &str, time: f64, model: &str, input: f64, output: f64, cost: f64| Message {
                cost_inputs: Vec::new(),
                id: id.into(),
                role: Role::Assistant,
                agent: None,
                time_created: time,
                time_completed: Some(time + 1000.0),
                mode: None,
                model: Some(model.into()),
                provider: None,
                tokens: Some(MessageTokens {
                    input: Some(input),
                    output: Some(output),
                    reasoning: None,
                    cache_read: Some(100.0),
                    cache_create: None,
                    cache_create_1h: None,
                }),
                cost: Some(cost),
                cost_source: Some(CostSource::Recorded),
                cost_breakdown: None,
                parts: vec![MessagePart::Text {
                    text: "ok".into(),
                    time_created: Some(time),
                }],
                subagent_id: None,
                nickname: None,
                automated: None,
            };

        let make_parsed = |head: SessionHead, messages: Vec<Message>| ParsedSession {
            detail: SessionDetail {
                head: head.clone(),
                messages,
                detail_freshness: DetailFreshness::Fresh,
                message_cursor: None,
                message_update: None,
                file_activity: Vec::new(),
            },
            source: PathBuf::from(format!(
                "/fixture/{}/{}.jsonl",
                head.reference.agent_name, head.reference.session_id
            )),
            head,
        };

        let mut old_named = make_head(
            "codex",
            "old-named",
            "/work/repo",
            ts("2026-03-01T12:00:00Z"),
            1,
            300.0,
            100.0,
            100.0,
            0.0,
            0.05,
            Some(CostSource::Recorded),
        );
        old_named.project_identity = ProjectIdentity {
            kind: "git_remote".into(),
            key: "github.com/acme/repo".into(),
            display_name: "Acme Repo".into(),
        };

        let mut recent_root = make_head(
            "codex",
            "recent-root",
            "/work/repo",
            ts("2026-03-10T15:00:00Z"),
            1,
            500.0,
            100.0,
            100.0,
            0.0,
            0.20,
            Some(CostSource::Recorded),
        );
        recent_root.project_identity = ProjectIdentity {
            kind: "git_remote".into(),
            key: "github.com/acme/repo".into(),
            display_name: "repo".into(),
        };

        let mut old_child_fallback = make_head(
            "codex",
            "old-child",
            "/work/repo",
            ts("2026-03-05T10:00:00Z"),
            1,
            400.0,
            50.0,
            0.0,
            0.0,
            0.11,
            Some(CostSource::Estimated),
        );
        old_child_fallback.parent_reference = Some(recent_root.reference.clone());
        old_child_fallback.model_usage = Some(BTreeMap::from([("gpt-5-mini".into(), 450.0)]));

        let future_root = make_head(
            "claudecode",
            "future-root",
            "/work/beta",
            ts("2026-03-15T12:00:00Z"),
            1,
            600.0,
            120.0,
            100.0,
            0.0,
            0.30,
            Some(CostSource::Recorded),
        );
        let mut cross_day_child = make_head(
            "claudecode",
            "cross-day-child",
            "/work/beta",
            ts("2026-03-15T12:00:00Z"),
            2,
            1000.0,
            200.0,
            200.0,
            0.0,
            0.40,
            Some(CostSource::Recorded),
        );
        cross_day_child.parent_reference = Some(future_root.reference.clone());

        let mut cache = Cache::open(None).unwrap();
        let mut sessions = vec![
            make_parsed(
                old_named.clone(),
                vec![make_msg(
                    "m-old",
                    ts("2026-03-01T12:00:00Z"),
                    "gpt-5",
                    300.0,
                    100.0,
                    0.05,
                )],
            ),
            make_parsed(
                recent_root.clone(),
                vec![make_msg(
                    "m-root",
                    ts("2026-03-10T15:00:00Z"),
                    "gpt-5",
                    500.0,
                    100.0,
                    0.20,
                )],
            ),
            // Empty messages so old_child_fallback uses head fallback attribution at root.time_updated.
            make_parsed(old_child_fallback, Vec::new()),
            make_parsed(
                future_root.clone(),
                vec![make_msg(
                    "m-future",
                    ts("2026-03-15T12:00:00Z"),
                    "claude-opus-4",
                    600.0,
                    120.0,
                    0.30,
                )],
            ),
            make_parsed(
                cross_day_child,
                vec![
                    make_msg(
                        "m-child-in",
                        ts("2026-03-10T09:00:00Z"),
                        "claude-sonnet-4",
                        400.0,
                        80.0,
                        0.15,
                    ),
                    make_msg(
                        "m-child-out",
                        ts("2026-03-15T11:00:00Z"),
                        "claude-sonnet-4",
                        600.0,
                        120.0,
                        0.25,
                    ),
                ],
            ),
        ];
        cache.publish(&mut sessions).unwrap();

        let all_heads = cache.snapshot().unwrap();
        let utc: DashboardTimeZone = "UTC".parse().unwrap();
        let windows = [
            (Some(ts("2026-03-10T00:00:00Z")), ts("2026-03-10T23:59:59Z")),
            (Some(ts("2026-03-04T00:00:00Z")), ts("2026-03-10T23:59:59Z")),
            (None, ts("2026-03-20T00:00:00Z")),
        ];
        let agent_filters: [Vec<String>; 3] =
            [Vec::new(), vec!["codex".into()], vec!["claudecode".into()]];
        let cwd_filters = [None, Some("/work/repo"), Some("/work/beta")];

        for &(from, to) in &windows {
            for agents in &agent_filters {
                for &cwd in &cwd_filters {
                    for mode in [
                        UsageMode::Daily,
                        UsageMode::Weekly,
                        UsageMode::Monthly,
                        UsageMode::Session,
                    ] {
                        for breakdown in [false, true] {
                            let opts = UsageOptions {
                                mode,
                                agents,
                                cwd,
                                from,
                                to,
                                time_zone: &utc,
                                breakdown,
                                limit: None,
                            };
                            let expected =
                                build_usage_report(cache.connection(), &all_heads, &opts).unwrap();
                            let actual = UsageReport::query(cache.connection(), &opts).unwrap();
                            assert_eq!(
                                actual, expected,
                                "parity mismatch for mode={mode:?} breakdown={breakdown} from={from:?} agents={agents:?} cwd={cwd:?}"
                            );
                        }
                    }
                }
            }
        }

        let session_day = UsageReport::query(
            cache.connection(),
            &UsageOptions {
                mode: UsageMode::Session,
                agents: &["codex".into()],
                cwd: None,
                from: Some(ts("2026-03-10T00:00:00Z")),
                to: ts("2026-03-10T23:59:59Z"),
                time_zone: &utc,
                breakdown: true,
                limit: None,
            },
        )
        .unwrap();
        assert_eq!(session_day.sessions.as_ref().unwrap().len(), 1);
        assert_eq!(session_day.sessions.unwrap()[0].project, "Acme Repo");
    }
}
