mod backfill;
mod incremental;
pub use incremental::AgentScanner;
pub mod json_scan;
pub(crate) mod paths;
use crate::{
    agents::{self, ParsedSession},
    pricing::Pricing,
};
#[cfg(test)]
use crate::{
    projects::{create_project_scope_matcher, matches_project_scope},
    session_list::filter_activity_window,
};
use anyhow::{Context, Result};
#[cfg(test)]
use chrono::{Days, Local, TimeZone};
pub use paths::{AgentSource, ClaudeRoots, PathEnvironment};
use serde::Serialize;
use std::{collections::HashSet, path::Path};

#[derive(Clone, Debug, Default, serde::Deserialize, Serialize, PartialEq, ts_rs::TS)]
#[serde(rename_all = "kebab-case")]
pub enum SourcePresence {
    #[default]
    Pending,
    Available,
    NotFound,
    Missing,
}

#[derive(Clone, Debug, Default, serde::Deserialize, Serialize, PartialEq, ts_rs::TS)]
pub struct AgentCollectionStatus {
    pub presence: SourcePresence,
    pub complete: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
}

impl AgentCollectionStatus {
    pub fn collected(&mut self, presence: SourcePresence, complete: bool) {
        self.presence = presence;
        self.complete = complete;
        self.error = None;
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScanOptions {
    pub agents: Vec<String>,
    pub cwd: Option<String>,
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub days: Option<u32>,
    pub now: Option<f64>,
}
#[cfg(test)]
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanFailure {
    pub agent_name: String,
    pub source_path: String,
    pub stage: String,
    pub message: String,
}
#[cfg(test)]
#[derive(Debug)]
pub(crate) struct ScanResult {
    pub sessions: Vec<ParsedSession>,
    pub failures: Vec<ScanFailure>,
}
#[derive(Debug)]
pub(crate) struct AgentScan {
    pub available: bool,
    pub sessions: Vec<ParsedSession>,
}

pub fn selected_sources(environment: &PathEnvironment, names: &[String]) -> Vec<AgentSource> {
    let selected: HashSet<_> = names.iter().map(|name| name.to_lowercase()).collect();
    agents::catalog(0)
        .into_iter()
        .filter(|agent| selected.is_empty() || selected.contains(&agent.name))
        .filter_map(|agent| environment.source(&agent.name))
        .collect()
}

#[cfg(test)]
pub(crate) fn scan_sources(
    sources: &[AgentSource],
    options: &ScanOptions,
    pricing: &Pricing,
) -> ScanResult {
    let mut sessions = Vec::new();
    let mut failures = Vec::new();
    for source in sources {
        match scan_source(source, pricing) {
            Ok(result) => sessions.extend(result.sessions),
            Err(error) => {
                failures.push(ScanFailure {
                    agent_name: source.agent.clone(),
                    source_path: source.scan_path.to_string_lossy().into_owned(),
                    stage: "scanning sessions".into(),
                    message: format!("{error:#}"),
                });
            }
        }
    }
    filter_sessions(&mut sessions, options);
    ScanResult { sessions, failures }
}

pub(crate) fn scan_source_raw(
    source: &AgentSource,
    pricing: &Pricing,
    cached_sources: &agents::jsonl::CachedSources<'_>,
) -> Result<AgentScan> {
    let mut sessions = Vec::new();
    for root in source.scan_roots()? {
        if !(exists(&root)?
            || source.agent == "codex" && exists(&source.data_root.join("archived_sessions"))?
            || source.agent == "dim" && has_sources(source)?)
        {
            continue;
        }
        sessions.extend(
            agents::scan_agent(
                &source.agent,
                &root,
                &source.data_root,
                pricing,
                cached_sources,
            )
            .with_context(|| format!("scanning {} at {}", source.agent, root.display()))?,
        );
    }
    let available = !sessions.is_empty() || has_sources(source)?;
    Ok(AgentScan {
        available,
        sessions,
    })
}

#[cfg(test)]
pub(crate) fn scan_source(source: &AgentSource, pricing: &Pricing) -> Result<AgentScan> {
    let mut scan = scan_source_raw(source, pricing, &Default::default())?;
    for session in &mut scan.sessions {
        agents::complete_projections(session);
    }
    Ok(scan)
}

fn exists(path: &Path) -> std::io::Result<bool> {
    match std::fs::metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
fn has_sources(source: &AgentSource) -> Result<bool> {
    if source.agent == "codex" {
        return Ok(!agents::codex::rollout::paths(&source.data_root)?.is_empty());
    }
    if source.agent == "pi-roam" {
        return Ok(!agents::pi_roam::worker_store_paths(&source.scan_path)?.is_empty());
    }
    if let Some(databases) = agents::database_paths(&source.agent, &source.scan_path) {
        for database in databases {
            if exists(&database)? {
                return Ok(true);
            }
        }
        return Ok(false);
    }
    for scan_path in source.scan_roots()? {
        let root = agents::session_root(&source.agent, &scan_path);
        if !exists(&root)? {
            continue;
        }
        let walk = if source.agent == "droid" {
            walkdir::WalkDir::new(&root).max_depth(2)
        } else {
            walkdir::WalkDir::new(&root)
        };
        for entry in walk.follow_links(false) {
            let entry = entry
                .with_context(|| format!("checking source availability at {}", root.display()))?;
            if entry.file_type().is_file() && agents::is_session_file(&source.agent, &root, &entry)?
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

#[cfg(test)]
pub(crate) fn filter_sessions(sessions: &mut Vec<ParsedSession>, options: &ScanOptions) {
    if let Some(cwd) = options.cwd.as_deref().filter(|cwd| !cwd.is_empty()) {
        let scope = create_project_scope_matcher(cwd);
        sessions.retain(|session| matches_project_scope(&session.head, &scope));
    }
    let from = options.from.or_else(|| {
        calendar_window_start(
            options.days,
            options
                .to
                .or(options.now)
                .unwrap_or_else(|| chrono::Utc::now().timestamp_millis() as f64),
        )
    });
    if from.is_none() && options.to.is_none() {
        return;
    }
    let heads: Vec<_> = sessions
        .iter()
        .map(|session| session.head.clone())
        .collect();
    let selected: HashSet<_> = filter_activity_window(&heads, from, options.to)
        .into_iter()
        .map(|head| head.reference)
        .collect();
    sessions.retain(|session| selected.contains(&session.head.reference));
}

#[cfg(test)]
pub(crate) fn calendar_window_start(days: Option<u32>, timestamp: f64) -> Option<f64> {
    let days = days.filter(|days| *days > 0)?;
    let date = Local
        .timestamp_millis_opt(timestamp as i64)
        .single()?
        .date_naive()
        .checked_sub_days(Days::new(u64::from(days - 1)))?;
    Local
        .from_local_datetime(&date.and_hms_opt(0, 0, 0)?)
        .earliest()
        .map(|date| date.timestamp_millis() as f64)
}

fn source_inventory_signature(source: &AgentSource) -> Result<String> {
    let items = backfill::inventory(source)?;
    Ok(backfill::Backfill::new(items, None, None, 0, None, false).signature)
}

#[cfg(test)]
mod tests;
