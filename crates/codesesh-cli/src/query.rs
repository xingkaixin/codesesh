use crate::{cache_open, logging, node_identity, options};
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use codesesh_core::{
    discovery::{self, AgentSource, PathEnvironment, ScanOptions},
    model::{
        CostSource, DetailFreshness, FileActivityKind, LOCAL_SOURCE_NODE_ID, MessagePart,
        MessageTokens, PlanApprovalStatus, ProjectIdentity, Role, SessionFileActivity,
        SessionReference, SessionStats, ToolPartStatus, local_source_node_id,
    },
    pricing::PricingController,
    search::{FileActivityOptions, QueryScope, SearchOptions, SearchResult},
    state::{ModelPriceOverrideRecord, StateStore},
    storage::Cache,
};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const DEFAULT_SEARCH_LIMIT: usize = 20;
pub const MAX_SEARCH_LIMIT: usize = 100;
pub const DEFAULT_MCP_SESSION_LIMIT: usize = 50;
pub const MAX_MCP_SESSION_LIMIT: usize = 500;
pub const DEFAULT_FILE_HISTORY_LIMIT: usize = 20;
pub const MAX_FILE_HISTORY_LIMIT: usize = 200;

const VALID_TAGS: &[&str] = &[
    "bugfix",
    "refactoring",
    "feature-dev",
    "testing",
    "docs",
    "git-ops",
    "build-deploy",
    "exploration",
    "planning",
];

const VALID_FILE_KINDS: &[&str] = &["read", "edit", "write", "delete"];

pub struct QueryCache {
    cache: Cache,
    home: PathBuf,
    _temporary: Option<cache_open::TemporaryDirectory>,
}

impl QueryCache {
    pub fn cache(&self) -> &Cache {
        &self.cache
    }
}

#[derive(Clone, Debug)]
pub struct SearchQueryRequest {
    pub query: String,
    pub agent: Option<String>,
    pub project: Option<String>,
    pub cwd: Option<String>,
    pub tags: Vec<String>,
    pub tools: Vec<String>,
    pub file_kind: Option<String>,
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub limit: usize,
}

#[derive(Clone, Debug)]
pub struct SessionQueryRequest {
    pub reference: SessionReference,
    pub offset: usize,
    pub limit: Option<usize>,
    pub role: Option<Role>,
    pub include_tools: bool,
}

#[derive(Clone, Debug)]
pub struct FileHistoryQueryRequest {
    pub path: String,
    pub project: Option<String>,
    pub kind: Option<String>,
    pub limit: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenTotalsView {
    pub input: f64,
    pub output: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_read: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_create: Option<f64>,
}

impl From<&SessionStats> for TokenTotalsView {
    fn from(stats: &SessionStats) -> Self {
        Self {
            input: stats.total_input_tokens,
            output: stats.total_output_tokens,
            total: stats.total_tokens,
            cache_read: stats.total_cache_read_tokens,
            cache_create: stats.total_cache_create_tokens,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHitView {
    pub reference: SessionReference,
    #[serde(rename = "ref")]
    pub ref_str: String,
    pub title: String,
    pub directory: String,
    pub project: ProjectIdentity,
    pub time_created: f64,
    pub time_updated: f64,
    pub message_count: usize,
    pub tokens: TokenTotalsView,
    pub cost: Option<f64>,
    pub cost_source: Option<CostSource>,
    pub smart_tags: Vec<String>,
    pub match_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_index: Option<usize>,
    pub snippet: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub query: String,
    pub count: usize,
    pub results: Vec<SearchHitView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileActivitySummaryView {
    pub path: String,
    pub kind: String,
    pub count: usize,
    pub latest_time: f64,
}

impl From<SessionFileActivity> for FileActivitySummaryView {
    fn from(item: SessionFileActivity) -> Self {
        Self {
            path: item.path,
            kind: item.kind,
            count: item.count,
            latest_time: item.latest_time,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageView {
    pub index: usize,
    pub id: String,
    pub role: Role,
    pub time_created: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_completed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<MessageTokens>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_source: Option<CostSource>,
    pub parts: Vec<MessagePart>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub reference: SessionReference,
    #[serde(rename = "ref")]
    pub ref_str: String,
    pub title: String,
    pub directory: String,
    pub project: ProjectIdentity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_reference: Option<SessionReference>,
    pub time_created: f64,
    pub time_updated: f64,
    pub message_count: usize,
    pub tokens: TokenTotalsView,
    pub cost: Option<f64>,
    pub cost_source: Option<CostSource>,
    pub smart_tags: Vec<String>,
    pub detail_freshness: DetailFreshness,
    pub file_activity: Vec<FileActivitySummaryView>,
    pub total_messages: usize,
    pub matched_messages: usize,
    pub offset: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
    pub has_more: bool,
    pub messages: Vec<MessageView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileHistoryEntryView {
    pub path: String,
    pub kind: FileActivityKind,
    pub count: usize,
    pub latest_time: f64,
    pub project_identity_key: String,
    pub reference: SessionReference,
    #[serde(rename = "ref")]
    pub ref_str: String,
    pub session_title: String,
    pub session_directory: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_time_updated: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileHistoryResponse {
    pub path: String,
    pub count: usize,
    pub activity: Vec<FileHistoryEntryView>,
}

pub fn format_session_reference(reference: &SessionReference) -> String {
    if reference.source_node_id == LOCAL_SOURCE_NODE_ID {
        format!("{}://{}", reference.agent_name, reference.session_id)
    } else {
        format!(
            "{}:{}://{}",
            reference.source_node_id, reference.agent_name, reference.session_id
        )
    }
}

pub fn parse_session_reference(raw: &str) -> Result<SessionReference> {
    let trimmed = raw.trim();
    let (prefix, session_id) = trimmed.split_once("://").with_context(|| {
        format!(
            "Invalid session reference: {raw}. Expected agent://session-id or source_node_id:agent://session-id"
        )
    })?;
    anyhow::ensure!(
        !session_id.is_empty(),
        "Invalid session reference: {raw}. Session ID must not be empty"
    );
    let (source_node_id, agent) = match prefix.split_once(':') {
        Some((node, agent)) => {
            anyhow::ensure!(
                !node.is_empty() && !node.bytes().any(|b| b.is_ascii_whitespace()),
                "Invalid session reference: {raw}. Invalid source node ID"
            );
            (node.to_owned(), agent)
        }
        None => (local_source_node_id(), prefix),
    };
    anyhow::ensure!(
        is_valid_agent_name(agent),
        "Invalid session reference: {raw}. Expected agent://session-id or source_node_id:agent://session-id"
    );
    Ok(SessionReference {
        source_node_id,
        agent_name: agent.to_ascii_lowercase(),
        session_id: session_id.to_owned(),
    })
}

fn is_valid_agent_name(agent: &str) -> bool {
    let mut bytes = agent.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_alphabetic())
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn normalize_file_kind(raw: &str) -> Result<String> {
    let value = raw.trim().to_ascii_lowercase();
    anyhow::ensure!(
        VALID_FILE_KINDS.contains(&value.as_str()),
        "Invalid file kind '{raw}'. Expected one of: {}",
        VALID_FILE_KINDS.join(", ")
    );
    Ok(value)
}

pub fn normalize_tag(raw: &str) -> Result<String> {
    let value = raw.trim().to_ascii_lowercase();
    anyhow::ensure!(
        VALID_TAGS.contains(&value.as_str()),
        "Invalid tag '{raw}'. Expected one of: {}",
        VALID_TAGS.join(", ")
    );
    Ok(value)
}

pub fn resolve_time_window(
    days: Option<u32>,
    from: Option<&str>,
    to: Option<&str>,
) -> Result<(Option<f64>, Option<f64>)> {
    let from = options::parse_date(from, false)?;
    let to = options::parse_date(to, true)?;
    if from.zip(to).is_some_and(|(start, end)| start > end) {
        bail!("Invalid time window: from must not be after to");
    }
    let from = from.or_else(|| {
        let days = days.filter(|value| *value > 0)?;
        options::calendar_window_start(
            Some(days),
            to.unwrap_or_else(|| Utc::now().timestamp_millis() as f64),
        )
    });
    Ok((from, to))
}

fn parse_cli_days(raw: Option<&str>) -> Result<Option<u32>> {
    let Some(value) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let parsed = value
        .parse::<u32>()
        .ok()
        .filter(|days| u64::from(*days) * 86_400_000 <= 9_007_199_254_740_991)
        .with_context(|| format!("Invalid --days value: {value}"))?;
    Ok((parsed > 0).then_some(parsed))
}

fn resolve_cwd(raw: Option<&str>) -> Result<Option<String>> {
    let Some(cwd) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if cwd == "." {
        Ok(Some(
            std::env::current_dir()?.to_string_lossy().into_owned(),
        ))
    } else {
        Ok(Some(cwd.to_owned()))
    }
}

fn parse_agent_filter(raw: Option<&str>) -> (Option<String>, Vec<String>) {
    let mut agents = Vec::new();
    if let Some(raw) = raw {
        for part in raw.split(',') {
            let trimmed = part.trim().to_ascii_lowercase();
            if !trimmed.is_empty() && !agents.contains(&trimmed) {
                agents.push(trimmed);
            }
        }
    }
    match agents.len() {
        0 => (None, Vec::new()),
        1 => (Some(agents.remove(0)), Vec::new()),
        _ => (None, agents),
    }
}

fn present_sources(environment: &PathEnvironment, agents: &[String]) -> Vec<AgentSource> {
    discovery::selected_sources(environment, agents)
        .into_iter()
        .filter(|source| source.is_present().unwrap_or(false))
        .collect()
}

fn load_pricing_overrides(home: &Path) -> Result<Vec<ModelPriceOverrideRecord>> {
    StateStore::list_model_price_overrides_read_only(home)
}

fn discover_into(
    path: &Path,
    environment: &PathEnvironment,
    sources: &[AgentSource],
    overrides: Vec<ModelPriceOverrideRecord>,
) -> Result<()> {
    if sources.is_empty() {
        return Ok(());
    }
    let pricing_controller = PricingController::load_with_overrides(&environment.home, overrides);
    let pricing = pricing_controller.snapshot()?.pricing;
    let local_source = local_source_node_id();
    if let Err(error) = discovery::json_scan::run(
        sources,
        &ScanOptions::default(),
        &pricing,
        path,
        &local_source,
        |_, _| {},
    ) {
        if let Some(logger) = logging::current() {
            logger.warn(
                "query.discovery.partial_failure",
                &serde_json::json!({"error": format!("{error:#}")}),
            );
        }
        eprintln!("Warning: incremental discovery reported errors: {error:#}");
        if !path.exists() {
            return Err(error);
        }
    }
    Ok(())
}

fn acquire_discovery_locks(home: &Path) -> Option<(std::fs::File, std::fs::File)> {
    let root = codesesh_core::app_paths::root(home);
    if root.join("services/hub.enabled").exists()
        || root.join("hub-identity").exists()
        || root.join("worker.db").exists()
    {
        return None;
    }
    let hub_lock = node_identity::lock(home, "hub.lock").ok()?;
    let collector_lock = node_identity::lock(home, "collector.lock").ok()?;
    Some((hub_lock, collector_lock))
}

pub fn open_query_cache(
    environment: &PathEnvironment,
    agents: &[String],
    no_cache: bool,
) -> Result<QueryCache> {
    if no_cache {
        let temporary = cache_open::TemporaryDirectory::new("codesesh-query");
        let path = temporary.path().join("codesesh.db");
        let sources = present_sources(environment, agents);
        if sources.is_empty() {
            let _ = Cache::open(Some(&path))?;
        } else {
            let overrides = match load_pricing_overrides(&environment.home) {
                Ok(overrides) => overrides,
                Err(error) => {
                    eprintln!("Warning: model pricing overrides unavailable: {error:#}");
                    Vec::new()
                }
            };
            discover_into(&path, environment, &sources, overrides)?;
        }
        let cache = Cache::open_read_only(&path)?;
        return Ok(QueryCache {
            cache,
            home: environment.home.clone(),
            _temporary: Some(temporary),
        });
    }

    let persistent = codesesh_core::app_paths::root(&environment.home).join("codesesh.db");
    if persistent.exists() {
        if let Some(_locks) = acquire_discovery_locks(&environment.home) {
            let sources = present_sources(environment, agents);
            if !sources.is_empty() {
                match load_pricing_overrides(&environment.home) {
                    Ok(overrides) => {
                        discover_into(&persistent, environment, &sources, overrides)?;
                    }
                    Err(error) => {
                        if let Some(logger) = logging::current() {
                            logger.warn(
                                "query.pricing_overrides.unavailable",
                                &serde_json::json!({"error": format!("{error:#}")}),
                            );
                        }
                        eprintln!(
                            "Warning: skipping incremental refresh because pricing overrides are unavailable: {error:#}"
                        );
                    }
                }
            }
            match Cache::open_read_only(&persistent) {
                Ok(cache) => {
                    return Ok(QueryCache {
                        cache,
                        home: environment.home.clone(),
                        _temporary: None,
                    });
                }
                Err(_) => {
                    let upgraded = Cache::open(Some(&persistent))?;
                    drop(upgraded);
                    return Ok(QueryCache {
                        cache: Cache::open_read_only(&persistent)?,
                        home: environment.home.clone(),
                        _temporary: None,
                    });
                }
            }
        }
        return Ok(QueryCache {
            cache: Cache::open_read_only(&persistent)?,
            home: environment.home.clone(),
            _temporary: None,
        });
    }

    let sources = present_sources(environment, &[]);
    if sources.is_empty() {
        let cache = Cache::open(None)?;
        return Ok(QueryCache {
            cache,
            home: environment.home.clone(),
            _temporary: None,
        });
    }
    if let Some(_locks) = acquire_discovery_locks(&environment.home) {
        let overrides = match load_pricing_overrides(&environment.home) {
            Ok(overrides) => overrides,
            Err(error) => {
                eprintln!("Warning: model pricing overrides unavailable: {error:#}");
                Vec::new()
            }
        };
        discover_into(&persistent, environment, &sources, overrides)?;
        if persistent.exists() {
            return Ok(QueryCache {
                cache: Cache::open_read_only(&persistent)?,
                home: environment.home.clone(),
                _temporary: None,
            });
        }
    }
    let temporary = cache_open::TemporaryDirectory::new("codesesh-query");
    let fallback = temporary.path().join("codesesh.db");
    let overrides = load_pricing_overrides(&environment.home).unwrap_or_default();
    discover_into(&fallback, environment, &sources, overrides)?;
    Ok(QueryCache {
        cache: Cache::open_read_only(&fallback)?,
        home: environment.home.clone(),
        _temporary: Some(temporary),
    })
}

fn reported_cost(stats: &SessionStats) -> Option<f64> {
    (stats.cost_source.is_some() || stats.total_cost > 0.0).then_some(stats.total_cost)
}

fn to_search_hit(result: SearchResult) -> SearchHitView {
    let ref_str = format_session_reference(&result.reference);
    let session = result.session;
    let cost = reported_cost(&session.stats);
    let tokens = TokenTotalsView::from(&session.stats);
    SearchHitView {
        reference: result.reference,
        ref_str,
        title: session.title,
        directory: session.directory,
        project: session.project_identity,
        time_created: session.time_created,
        time_updated: session.time_updated,
        message_count: session.stats.message_count,
        tokens,
        cost,
        cost_source: session.stats.cost_source,
        smart_tags: session.smart_tags,
        match_type: result.match_type,
        message_index: result.message_index,
        snippet: result.snippet,
    }
}

pub fn execute_search(cache: &QueryCache, request: &SearchQueryRequest) -> Result<SearchResponse> {
    let (single_agent, scoped_agents) = parse_agent_filter(request.agent.as_deref());
    let mut tags = Vec::new();
    let mut custom_tags = Vec::new();
    for raw_tag in &request.tags {
        if let Ok(smart) = normalize_tag(raw_tag) {
            if !tags.contains(&smart) {
                tags.push(smart);
            }
        } else if let Some(custom) = codesesh_core::state::normalize_session_tag(raw_tag) {
            if !custom_tags.contains(&custom) {
                custom_tags.push(custom);
            }
        } else {
            normalize_tag(raw_tag)?;
        }
    }
    let tools = request
        .tools
        .iter()
        .map(|tool| tool.trim().to_ascii_lowercase())
        .filter(|tool| !tool.is_empty())
        .collect::<Vec<_>>();
    let file_kind = request
        .file_kind
        .as_deref()
        .map(normalize_file_kind)
        .transpose()?;
    let query_scope = (!scoped_agents.is_empty()).then_some(QueryScope {
        source_node_id: None,
        agents: scoped_agents,
        project_scope: None,
    });
    let trimmed_query = request.query.trim();
    let parsed = codesesh_core::search::parse_query(trimmed_query);
    let mut required_custom_tags = custom_tags.clone();
    for custom_tag in &parsed.filters.custom_tags {
        if !required_custom_tags.contains(custom_tag) {
            required_custom_tags.push(custom_tag.clone());
        }
    }
    let allowed_references = if required_custom_tags.is_empty() {
        None
    } else {
        let all_tags = match StateStore::list_all_session_tags_read_only(&cache.home) {
            Ok(all) => all,
            Err(error) => {
                eprintln!("Warning: custom session tags unavailable: {error:#}");
                std::collections::HashMap::new()
            }
        };
        Some(
            all_tags
                .into_iter()
                .filter(|(_, session_tags)| {
                    required_custom_tags
                        .iter()
                        .all(|req| session_tags.contains(req))
                })
                .map(|(reference, _)| reference)
                .collect(),
        )
    };
    let options = SearchOptions {
        agent: single_agent,
        project: request
            .project
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned),
        cwd: request.cwd.clone(),
        query_scope,
        tags,
        custom_tags,
        allowed_references,
        tools,
        file_kind,
        from: request.from,
        to: request.to,
        limit: Some(request.limit),
        ..Default::default()
    };
    let hits = cache.cache().search(trimmed_query, &options)?;
    let results: Vec<SearchHitView> = hits.into_iter().map(to_search_hit).collect();
    Ok(SearchResponse {
        query: trimmed_query.to_owned(),
        count: results.len(),
        results,
    })
}

fn sanitize_part(part: MessagePart) -> MessagePart {
    match part {
        MessagePart::Image {
            url,
            mime_type,
            time_created,
            ..
        } => MessagePart::Image {
            url,
            data: None,
            mime_type,
            time_created,
        },
        other => other,
    }
}

pub fn execute_show(
    cache: &QueryCache,
    request: &SessionQueryRequest,
) -> Result<Option<SessionView>> {
    let Some(head) = cache.cache().head(&request.reference)? else {
        return Ok(None);
    };
    let Some(detail) = cache.cache().detail(head)? else {
        return Ok(None);
    };
    let total_messages = detail.messages.len();
    let mut filtered = Vec::new();
    for (index, message) in detail.messages.into_iter().enumerate() {
        if let Some(expected_role) = &request.role
            && &message.role != expected_role
        {
            continue;
        }
        let mut had_tools = false;
        let parts: Vec<MessagePart> = message
            .parts
            .into_iter()
            .filter(|part| {
                if matches!(part, MessagePart::Tool { .. }) {
                    had_tools = true;
                    request.include_tools
                } else {
                    true
                }
            })
            .map(sanitize_part)
            .collect();
        if !request.include_tools && had_tools && parts.is_empty() {
            continue;
        }
        let cost = (message.cost_source.is_some() || message.cost.is_some_and(|c| c > 0.0))
            .then_some(message.cost)
            .flatten();
        filtered.push(MessageView {
            index,
            id: message.id,
            role: message.role,
            time_created: message.time_created,
            time_completed: message.time_completed,
            model: message.model,
            provider: message.provider,
            tokens: message.tokens,
            cost,
            cost_source: message.cost_source,
            parts,
        });
    }
    let matched_messages = filtered.len();
    let start = request.offset.min(matched_messages);
    let end = request
        .limit
        .map_or(matched_messages, |limit| start.saturating_add(limit))
        .min(matched_messages);
    let has_more = end < matched_messages;
    let messages = filtered.into_iter().skip(start).take(end - start).collect();

    let head = detail.head;
    let ref_str = format_session_reference(&head.reference);
    let cost = reported_cost(&head.stats);
    let tokens = TokenTotalsView::from(&head.stats);
    Ok(Some(SessionView {
        reference: head.reference,
        ref_str,
        title: head.title,
        directory: head.directory,
        project: head.project_identity,
        parent_reference: head.parent_reference,
        time_created: head.time_created,
        time_updated: head.time_updated,
        message_count: head.stats.message_count,
        tokens,
        cost,
        cost_source: head.stats.cost_source,
        smart_tags: head.smart_tags,
        detail_freshness: detail.detail_freshness,
        file_activity: detail
            .file_activity
            .into_iter()
            .map(FileActivitySummaryView::from)
            .collect(),
        total_messages,
        matched_messages,
        offset: request.offset,
        limit: request.limit,
        has_more,
        messages,
    }))
}

pub fn execute_file_history(
    cache: &QueryCache,
    request: &FileHistoryQueryRequest,
) -> Result<FileHistoryResponse> {
    let path = request.path.trim();
    anyhow::ensure!(!path.is_empty(), "File path query must not be empty");
    let kind = request
        .kind
        .as_deref()
        .map(normalize_file_kind)
        .transpose()?;
    let options = FileActivityOptions {
        path: Some(path.to_owned()),
        project: request
            .project
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned),
        kind,
        limit: Some(request.limit),
        ..Default::default()
    };
    let rows = cache.cache().list_file_activity(&options)?;
    let activity: Vec<FileHistoryEntryView> = rows
        .into_iter()
        .map(|row| {
            let ref_str = format_session_reference(&row.activity.reference);
            FileHistoryEntryView {
                path: row.activity.path,
                kind: row.activity.kind,
                count: row.activity.count,
                latest_time: row.activity.latest_time,
                project_identity_key: row.activity.project_identity_key,
                reference: row.activity.reference,
                ref_str,
                session_title: row.session.title,
                session_directory: row.session.directory,
                session_time_updated: row.session.time_updated,
            }
        })
        .collect();
    Ok(FileHistoryResponse {
        path: path.to_owned(),
        count: activity.len(),
        activity,
    })
}

pub async fn run_search_cli(
    args: &options::Args,
    environment: &PathEnvironment,
    query_terms: &[String],
    tags: &[String],
    tools: &[String],
    file_kind: Option<&str>,
    limit: usize,
) -> Result<()> {
    let days = parse_cli_days(args.days.as_deref())?;
    let (from, to) = resolve_time_window(days, args.from.as_deref(), args.to.as_deref())?;
    let cwd = resolve_cwd(args.cwd.as_deref())?;
    let (_, scoped_agents) = parse_agent_filter(args.agent.as_deref());
    let discovery_agents = if !scoped_agents.is_empty() {
        scoped_agents
    } else {
        args.agent
            .as_deref()
            .map(|a| vec![a.trim().to_ascii_lowercase()])
            .unwrap_or_default()
    };
    let request = SearchQueryRequest {
        query: query_terms.join(" "),
        agent: args.agent.clone(),
        project: None,
        cwd,
        tags: tags.to_vec(),
        tools: tools.to_vec(),
        file_kind: file_kind.map(str::to_owned),
        from,
        to,
        limit,
    };
    let no_cache = !args.cache || args.no_cache;
    let env = environment.clone();
    let response = tokio::task::spawn_blocking(move || -> Result<SearchResponse> {
        let cache = open_query_cache(&env, &discovery_agents, no_cache)?;
        execute_search(&cache, &request)
    })
    .await??;

    if args.json {
        println!("{}", serde_json::to_string(&response)?);
    } else {
        print!("{}", render_search_human(&response));
    }
    Ok(())
}

pub fn load_session_view(
    environment: &PathEnvironment,
    request: &SessionQueryRequest,
    no_cache: bool,
) -> Result<Option<SessionView>> {
    let agents = vec![request.reference.agent_name.clone()];
    let cache = open_query_cache(environment, &agents, no_cache)?;
    execute_show(&cache, request)
}

pub async fn run_show_cli(
    args: &options::Args,
    environment: &PathEnvironment,
    raw_reference: &str,
    offset: usize,
    limit: Option<usize>,
    role: Option<options::ShowRole>,
    no_tools: bool,
) -> Result<()> {
    let reference = parse_session_reference(raw_reference)?;
    let role = role.map(|value| match value {
        options::ShowRole::User => Role::User,
        options::ShowRole::Assistant => Role::Assistant,
        options::ShowRole::Tool => Role::Tool,
    });
    let request = SessionQueryRequest {
        reference: reference.clone(),
        offset,
        limit,
        role,
        include_tools: !no_tools,
    };
    let no_cache = !args.cache || args.no_cache;
    let env = environment.clone();
    let view =
        tokio::task::spawn_blocking(move || load_session_view(&env, &request, no_cache)).await??;

    let Some(view) = view else {
        bail!(
            "Session not found: {}",
            format_session_reference(&reference)
        );
    };
    if args.json {
        println!("{}", serde_json::to_string(&view)?);
    } else {
        print!("{}", render_session_human(&view));
    }
    Ok(())
}

fn format_timestamp(ms: f64) -> String {
    if !ms.is_finite() || ms <= 0.0 {
        return "-".into();
    }
    DateTime::<Utc>::from_timestamp_millis(ms as i64)
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%SZ").to_string())
        .unwrap_or_else(|| "-".into())
}

fn format_cost(cost: Option<f64>, source: Option<&CostSource>) -> String {
    match (cost, source) {
        (Some(amount), Some(CostSource::Recorded)) => format!("${amount:.4} (recorded)"),
        (Some(amount), Some(CostSource::Estimated)) => format!("~${amount:.4} (estimated)"),
        (Some(amount), None) => format!("${amount:.4}"),
        (None, _) => "cost unknown".into(),
    }
}

fn single_line(value: &str, max_chars: usize) -> String {
    let collapsed = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = collapsed.chars();
    let truncated: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        truncated
    }
}

pub fn render_search_human(response: &SearchResponse) -> String {
    use std::fmt::Write;
    if response.results.is_empty() {
        return "No matching sessions.\n".into();
    }
    let mut out = String::new();
    for hit in &response.results {
        let project = if hit.project.display_name.is_empty() {
            hit.directory.as_str()
        } else {
            hit.project.display_name.as_str()
        };
        let tags = if hit.smart_tags.is_empty() {
            String::new()
        } else {
            format!("  [{}]", hit.smart_tags.join(", "))
        };
        let _ = writeln!(
            out,
            "{}  {}  {}  {} msgs  {}{}",
            hit.ref_str,
            format_timestamp(hit.time_updated),
            project,
            hit.message_count,
            format_cost(hit.cost, hit.cost_source.as_ref()),
            tags,
        );
        let _ = writeln!(out, "  {}", single_line(&hit.title, 120));
        if hit.match_type != "recent" && hit.match_type != "title" && !hit.snippet.is_empty() {
            let idx = hit
                .message_index
                .map(|i| format!("#{i}"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "  [{}{}] {}",
                hit.match_type,
                idx,
                single_line(&hit.snippet, 140)
            );
        }
    }
    out
}

fn role_label(role: &Role) -> &'static str {
    match role {
        Role::User => "USER",
        Role::Assistant => "ASSISTANT",
        Role::Tool => "TOOL",
    }
}

fn tool_status_label(status: ToolPartStatus) -> &'static str {
    match status {
        ToolPartStatus::Unknown => "unknown",
        ToolPartStatus::Running => "running",
        ToolPartStatus::Completed => "completed",
        ToolPartStatus::Error => "error",
    }
}

fn plan_status_label(status: PlanApprovalStatus) -> &'static str {
    match status {
        PlanApprovalStatus::Pending => "pending",
        PlanApprovalStatus::Success => "approved",
        PlanApprovalStatus::Fail => "rejected",
    }
}

pub fn render_session_human(view: &SessionView) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let _ = writeln!(out, "Session: {}", view.ref_str);
    let _ = writeln!(out, "Title: {}", view.title);
    if !view.project.display_name.is_empty() && view.project.display_name != view.directory {
        let _ = writeln!(
            out,
            "Project: {} ({})",
            view.project.display_name, view.directory
        );
    } else if !view.directory.is_empty() {
        let _ = writeln!(out, "Project: {}", view.directory);
    }
    let _ = writeln!(
        out,
        "Updated: {} (created {})",
        format_timestamp(view.time_updated),
        format_timestamp(view.time_created)
    );
    let _ = writeln!(
        out,
        "Messages: {} shown of {} matched ({} total)",
        view.messages.len(),
        view.matched_messages,
        view.total_messages
    );
    let _ = writeln!(
        out,
        "Tokens: in {:.0} / out {:.0}  Cost: {}",
        view.tokens.input,
        view.tokens.output,
        format_cost(view.cost, view.cost_source.as_ref())
    );
    if !view.smart_tags.is_empty() {
        let _ = writeln!(out, "Tags: {}", view.smart_tags.join(", "));
    }

    for message in &view.messages {
        let _ = writeln!(out);
        let model = message
            .model
            .as_deref()
            .map(|model| format!(" [{model}]"))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "[{}] {}{} ({})",
            message.index,
            role_label(&message.role),
            model,
            format_timestamp(message.time_created)
        );
        for part in &message.parts {
            match part {
                MessagePart::Text { text, .. } => {
                    if !text.is_empty() {
                        let _ = writeln!(out, "{text}");
                    }
                }
                MessagePart::Reasoning { text, .. } => {
                    if !text.is_empty() {
                        let _ = writeln!(out, "[reasoning] {}", single_line(text, 200));
                    }
                }
                MessagePart::Plan {
                    text,
                    approval_status,
                    ..
                } => {
                    let _ = writeln!(
                        out,
                        "[plan ({})]\n{text}",
                        plan_status_label(*approval_status)
                    );
                }
                MessagePart::Tool {
                    tool, title, state, ..
                } => {
                    let label = title
                        .as_deref()
                        .filter(|value| !value.is_empty())
                        .map(|value| format!(" — {}", single_line(value, 100)))
                        .unwrap_or_default();
                    let _ = writeln!(
                        out,
                        "[tool: {tool} ({})]{label}",
                        tool_status_label(state.status)
                    );
                }
                MessagePart::Image { url, mime_type, .. } => {
                    let detail = url.as_deref().or(mime_type.as_deref()).unwrap_or("omitted");
                    let _ = writeln!(out, "[image: {detail}]");
                }
            }
        }
    }
    if view.has_more {
        let next_offset = view.offset.saturating_add(view.messages.len());
        let _ = writeln!(
            out,
            "\n... more messages available (use --offset {next_offset})"
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format_session_reference() {
        let local = parse_session_reference("codex://abc-123").unwrap();
        assert_eq!(local.source_node_id, "local");
        assert_eq!(local.agent_name, "codex");
        assert_eq!(local.session_id, "abc-123");
        assert_eq!(format_session_reference(&local), "codex://abc-123");

        let hyphen_agent = parse_session_reference("Gemini-Cli://sess_1").unwrap();
        assert_eq!(hyphen_agent.agent_name, "gemini-cli");
        assert_eq!(hyphen_agent.session_id, "sess_1");

        let remote = parse_session_reference("worker-1:claudecode://id:with:colons").unwrap();
        assert_eq!(remote.source_node_id, "worker-1");
        assert_eq!(remote.agent_name, "claudecode");
        assert_eq!(remote.session_id, "id:with:colons");
        assert_eq!(
            format_session_reference(&remote),
            "worker-1:claudecode://id:with:colons"
        );

        for invalid in [
            "",
            "codex",
            "codex://",
            "://abc",
            ":codex://abc",
            "bad node:codex://abc",
            "123://abc",
        ] {
            assert!(parse_session_reference(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn validates_file_kind_tags_and_days() {
        assert_eq!(normalize_file_kind("EDIT").unwrap(), "edit");
        assert!(normalize_file_kind("rename").is_err());

        assert_eq!(normalize_tag("BugFix").unwrap(), "bugfix");
        assert!(normalize_tag("unknown").is_err());

        assert_eq!(parse_cli_days(None).unwrap(), None);
        assert_eq!(parse_cli_days(Some("")).unwrap(), None);
        assert_eq!(parse_cli_days(Some("0")).unwrap(), None);
        assert_eq!(parse_cli_days(Some("7")).unwrap(), Some(7));
        assert!(parse_cli_days(Some("-1")).is_err());
        assert!(parse_cli_days(Some("abc")).is_err());
    }
}
