use super::{
    Cache, snapshot,
    source_fingerprints::{
        self, KIND_DATABASE, KIND_EMPTY, KIND_FILE, SourceFingerprints, SourceStateDelta,
    },
};
use crate::{
    agents::ParsedSession,
    discovery::json_scan::{
        AgentJsonInventory, AgentSourceState, JsonInventoryUpdate, LightweightSessionRow,
    },
    model::{ProjectIdentity, SessionHead, SessionReference},
};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use std::collections::{HashMap, HashSet};

#[cfg(test)]
pub struct JsonBaseline {
    pub revision: String,
    pub fingerprints: HashMap<String, String>,
    pub heads: Vec<SessionHead>,
    #[allow(dead_code)]
    pub source_paths: HashMap<SessionReference, String>,
}

pub(crate) struct ScopedJsonBaseline {
    pub revision: String,
    pub inventories: HashMap<String, AgentJsonInventory>,
    pub source_states: HashMap<String, AgentSourceState>,
    pub pending_reindex: HashSet<String>,
    pub heads: Vec<SessionHead>,
    pub source_paths: HashMap<SessionReference, String>,
}

pub(crate) struct LightweightJsonBaseline {
    pub revision: String,
    pub inventories: HashMap<String, AgentJsonInventory>,
    pub source_states: HashMap<String, AgentSourceState>,
    pub pending_reindex: HashSet<String>,
    pub rows: Vec<LightweightSessionRow>,
}

#[derive(Debug)]
struct Changed;
impl std::fmt::Display for Changed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cache changed while scanning JSON index")
    }
}
impl std::error::Error for Changed {}

pub(super) struct Publication<'a> {
    pub revision: &'a str,
    pub fingerprints: &'a [(String, String)],
    pub updates: &'a [JsonInventoryUpdate],
}

fn revision(connection: &Connection) -> Result<String> {
    Ok(connection
        .query_row(
            "SELECT value FROM cache_meta WHERE key='analytics_revision'",
            [],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or_else(|| "0".into()))
}

fn compute_agent_stamp(connection: &Connection, node: &str, agent: &str) -> Result<String> {
    let session_count: i64 = connection
        .prepare_cached(
            "SELECT COUNT(*) FROM sessions \
             WHERE source_node_id=?1 AND agent_name=?2 AND publication_id IS NULL",
        )?
        .query_row(params![node, agent], |row| row.get(0))?;
    let (doc_count, doc_max_id, doc_sum_id): (i64, i64, i64) = connection
        .prepare_cached(
            "SELECT COUNT(*), COALESCE(MAX(id), 0), COALESCE(SUM(id), 0) \
             FROM session_documents \
             WHERE source_node_id=?1 AND agent_name=?2",
        )?
        .query_row(params![node, agent], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?;
    Ok(format!(
        "{session_count}:{doc_count}:{doc_max_id}:{doc_sum_id}"
    ))
}

fn apply_fingerprint_delta(
    connection: &Connection,
    agent: &str,
    delta: &SourceStateDelta,
) -> Result<()> {
    if delta.reset {
        connection.execute(
            "DELETE FROM source_fingerprints WHERE agent_name=?1",
            [agent],
        )?;
    } else if !delta.file_removes.is_empty()
        || !delta.database_removes.is_empty()
        || !delta.empty_removes.is_empty()
    {
        let mut delete = connection.prepare_cached(
            "DELETE FROM source_fingerprints WHERE agent_name=?1 AND kind=?2 AND entry_key=?3",
        )?;
        for key in &delta.file_removes {
            delete.execute(params![agent, KIND_FILE, key])?;
        }
        for key in &delta.database_removes {
            delete.execute(params![agent, KIND_DATABASE, key])?;
        }
        for key in &delta.empty_removes {
            delete.execute(params![agent, KIND_EMPTY, key])?;
        }
    }
    if !delta.file_upserts.is_empty()
        || !delta.database_upserts.is_empty()
        || !delta.empty_adds.is_empty()
    {
        let mut upsert = connection.prepare_cached(
            "INSERT INTO source_fingerprints(agent_name,kind,entry_key,fingerprint) VALUES(?1,?2,?3,?4) \
             ON CONFLICT(agent_name,kind,entry_key) DO UPDATE SET fingerprint=excluded.fingerprint \
             WHERE fingerprint<>excluded.fingerprint",
        )?;
        for (key, fingerprint) in &delta.file_upserts {
            upsert.execute(params![agent, KIND_FILE, key, fingerprint])?;
        }
        for (key, fingerprint) in &delta.database_upserts {
            upsert.execute(params![agent, KIND_DATABASE, key, fingerprint])?;
        }
        for key in &delta.empty_adds {
            upsert.execute(params![agent, KIND_EMPTY, key, ""])?;
        }
    }
    Ok(())
}

struct LoadedAgentMeta {
    inventories: HashMap<String, AgentJsonInventory>,
    source_states: HashMap<String, AgentSourceState>,
    pending_reindex: HashSet<String>,
}

fn load_agent_meta(
    connection: &Connection,
    node: &str,
    agents: &[&str],
    session_counts: &HashMap<String, usize>,
    current_revision: &str,
) -> Result<LoadedAgentMeta> {
    let mut pending_reindex = HashSet::new();
    {
        let mut query =
            connection.prepare_cached("SELECT DISTINCT agent_name FROM pending_reindex")?;
        for agent in query.query_map([], |row| row.get::<_, String>(0))? {
            pending_reindex.insert(agent?);
        }
    }
    let mut doc_stats: HashMap<String, (i64, i64, i64)> = HashMap::new();
    if !agents.is_empty() {
        let placeholders = vec!["?"; agents.len()].join(",");
        let sql = format!(
            "SELECT agent_name, COUNT(*), COALESCE(MAX(id), 0), COALESCE(SUM(id), 0) \
             FROM session_documents \
             WHERE source_node_id=? AND agent_name IN ({placeholders}) \
             GROUP BY agent_name"
        );
        let mut query = connection.prepare(&sql)?;
        let values = std::iter::once(node).chain(agents.iter().copied());
        for row in query.query_map(params_from_iter(values), |row| {
            Ok((
                row.get::<_, String>(0)?,
                (
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ),
            ))
        })? {
            let (agent, stats) = row?;
            doc_stats.insert(agent, stats);
        }
    }

    let agent_filter: HashSet<&str> = agents.iter().copied().collect();
    let mut active_checkpoints = HashSet::new();
    let mut inventories = HashMap::new();
    let mut source_states = HashMap::new();
    let mut query = connection.prepare_cached(
        "SELECT key, value FROM cache_meta \
         WHERE key LIKE 'rust_json_inventory:%' \
            OR key LIKE 'rust_source_state:%' \
            OR key LIKE 'rust_sync_checkpoint:%'",
    )?;
    let mut raw_inventories = Vec::new();
    let mut raw_source_states = Vec::new();
    for row in query.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })? {
        let (key, value) = row?;
        if let Some(agent) = key.strip_prefix("rust_sync_checkpoint:") {
            if agent_filter.is_empty() || agent_filter.contains(agent) {
                active_checkpoints.insert(agent.to_owned());
            }
        } else if let Some(agent) = key.strip_prefix("rust_json_inventory:") {
            if agent_filter.is_empty() || agent_filter.contains(agent) {
                raw_inventories.push((agent.to_owned(), value));
            }
        } else if let Some(agent) = key.strip_prefix("rust_source_state:")
            && (agent_filter.is_empty() || agent_filter.contains(agent))
        {
            raw_source_states.push((agent.to_owned(), value));
        }
    }
    drop(query);

    for (agent, raw) in raw_inventories {
        if pending_reindex.contains(&agent) {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let Some(fingerprint) = value["fingerprint"].as_str() else {
            continue;
        };
        let valid = if let Some(stored_stamp) = value["agentStamp"].as_str() {
            let session_count = session_counts.get(&agent).copied().unwrap_or(0) as i64;
            let (doc_count, doc_max_id, doc_sum_id) =
                doc_stats.get(&agent).copied().unwrap_or((0, 0, 0));
            let current_stamp = format!("{session_count}:{doc_count}:{doc_max_id}:{doc_sum_id}");
            stored_stamp == current_stamp
        } else {
            value["revision"].as_str() == Some(current_revision)
        };
        if valid {
            inventories.insert(
                agent,
                AgentJsonInventory {
                    fingerprint: fingerprint.to_owned(),
                    database_stamp: value["databaseStamp"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned),
                    parser_version: value["parserVersion"].as_str().map(str::to_owned),
                    root: value["root"].as_str().map(str::to_owned),
                    antigravity_profiles: value["antigravityProfiles"].as_str().map(str::to_owned),
                    claude_roots: serde_json::from_value(value["claudeRoots"].clone())
                        .ok()
                        .flatten(),
                    node: value["node"].as_str().map(str::to_owned),
                    has_item_fingerprints: value["hasItemFingerprints"].as_bool().unwrap_or(false),
                },
            );
        }
    }

    for (agent, raw) in raw_source_states {
        if pending_reindex.contains(&agent) || active_checkpoints.contains(&agent) {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        if value["version"] != 1 {
            continue;
        }
        let Some(parser_version) = value["parserVersion"].as_str() else {
            continue;
        };
        let Some(root) = value["root"].as_str() else {
            continue;
        };
        let history_complete = value["historyComplete"].as_bool().unwrap_or(false);
        if !history_complete {
            continue;
        }
        source_states.insert(
            agent,
            AgentSourceState {
                source_node_id: value["sourceNodeId"]
                    .as_str()
                    .unwrap_or(crate::model::LOCAL_SOURCE_NODE_ID)
                    .to_owned(),
                parser_version: parser_version.to_owned(),
                root: root.to_owned(),
                antigravity_profiles: value["antigravityProfiles"].as_str().map(str::to_owned),
                claude_roots: serde_json::from_value(value["claudeRoots"].clone())
                    .ok()
                    .flatten(),
                database_stamp: value["databaseStamp"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
                history_complete,
            },
        );
    }

    Ok(LoadedAgentMeta {
        inventories,
        source_states,
        pending_reindex,
    })
}

#[derive(serde::Deserialize)]
struct RecordedRemotesOnly {
    #[serde(rename = "recordedGitRemotes", default)]
    recorded_git_remotes: Vec<String>,
}

fn parse_recorded_remotes(raw: Option<&[u8]>) -> Vec<String> {
    let Some(bytes) = raw else {
        return Vec::new();
    };
    if bytes == b"{}"
        || bytes == b"null"
        || !bytes
            .windows(b"recordedGitRemotes".len())
            .any(|window| window == b"recordedGitRemotes")
    {
        return Vec::new();
    }
    serde_json::from_slice::<RecordedRemotesOnly>(bytes)
        .map(|parsed| parsed.recorded_git_remotes)
        .unwrap_or_default()
}

impl Publication<'_> {
    pub(super) fn validate(&self, connection: &Connection) -> Result<()> {
        if revision(connection)? != self.revision {
            return Err(Changed.into());
        }
        Ok(())
    }

    pub(super) fn publish(&self, connection: &Connection) -> Result<()> {
        let revision = revision(connection)?;
        for (agent, fingerprint) in self.fingerprints {
            let value = serde_json::json!({"revision": revision, "fingerprint": fingerprint});
            connection.execute(
                "INSERT INTO cache_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![format!("rust_json_inventory:{agent}"), serde_json::to_string(&value)?],
            )?;
        }
        for update in self.updates {
            if let Some(delta) = &update.fingerprint_delta {
                apply_fingerprint_delta(connection, &update.agent, delta)?;
            }
            let agent_stamp = compute_agent_stamp(connection, &update.node, &update.agent)?;
            let value = serde_json::json!({
                "revision": revision,
                "agentStamp": agent_stamp,
                "fingerprint": update.fingerprint,
                "databaseStamp": update.database_stamp,
                "node": update.node,
                "parserVersion": update.parser_version,
                "root": update.root,
                "antigravityProfiles": update.antigravity_profiles,
                "claudeRoots": update.claude_roots,
                "hasItemFingerprints": update.has_item_fingerprints,
            });
            connection
                .prepare_cached(
                    "INSERT INTO cache_meta(key,value) VALUES(?1,?2) \
                     ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                )?
                .execute(params![
                    format!("rust_json_inventory:{}", update.agent),
                    serde_json::to_string(&value)?
                ])?;
            if update.sync_existing_source_state {
                let state_key = format!("rust_source_state:{}", update.agent);
                let existing: Option<String> = connection
                    .prepare_cached("SELECT value FROM cache_meta WHERE key=?1")?
                    .query_row([&state_key], |row| row.get(0))
                    .optional()?;
                if let Some(raw) = existing
                    && let Ok(mut state) = serde_json::from_str::<serde_json::Value>(&raw)
                    && let Some(object) = state.as_object_mut()
                {
                    object.insert(
                        "databaseStamp".into(),
                        match &update.database_stamp {
                            Some(stamp) => serde_json::Value::String(stamp.clone()),
                            None => serde_json::Value::Null,
                        },
                    );
                    object.insert("priceDependencies".into(), serde_json::Value::Null);
                    connection
                        .prepare_cached("UPDATE cache_meta SET value=?1 WHERE key=?2")?
                        .execute(params![serde_json::to_string(&state)?, state_key])?;
                }
            }
        }
        Ok(())
    }
}

impl Cache {
    #[cfg(test)]
    pub(crate) fn json_baseline(&mut self) -> Result<JsonBaseline> {
        self.source_json_baseline(crate::model::LOCAL_SOURCE_NODE_ID)
    }

    #[cfg(test)]
    pub(crate) fn source_json_baseline(&mut self, node: &str) -> Result<JsonBaseline> {
        let transaction = self.connection.transaction()?;
        let revision = revision(&transaction)?;
        let mut query = transaction.prepare(&format!(
            "SELECT {}, source_path FROM sessions \
             WHERE source_node_id=? AND publication_id IS NULL \
             ORDER BY agent_name, sort_index, rowid",
            snapshot::HEAD_COLUMNS
        ))?;
        let mut heads = Vec::new();
        let mut source_paths = HashMap::new();
        let mut session_counts = HashMap::<String, usize>::new();
        for row in query.query_map([node], |row| {
            Ok((
                snapshot::head(row)?,
                row.get::<_, Option<String>>(snapshot::HEAD_COLUMN_COUNT)?,
            ))
        })? {
            let (head, source_path) = row?;
            *session_counts
                .entry(head.reference.agent_name.clone())
                .or_default() += 1;
            if let Some(path) = source_path {
                source_paths.insert(head.reference.clone(), path);
            }
            heads.push(head);
        }
        drop(query);
        let agent_names: Vec<String> = session_counts.keys().cloned().collect();
        let agent_refs: Vec<&str> = agent_names.iter().map(String::as_str).collect();
        let meta = load_agent_meta(&transaction, node, &agent_refs, &session_counts, &revision)?;
        let fingerprints = meta
            .inventories
            .into_iter()
            .map(|(agent, inv)| (agent, inv.fingerprint))
            .collect();
        transaction.commit()?;
        Ok(JsonBaseline {
            revision,
            fingerprints,
            heads,
            source_paths,
        })
    }

    pub(crate) fn source_json_baseline_for_agents(
        &mut self,
        node: &str,
        agents: &[&str],
    ) -> Result<ScopedJsonBaseline> {
        let transaction = self.connection.transaction()?;
        let revision = revision(&transaction)?;
        let mut heads = Vec::new();
        let mut source_paths = HashMap::new();
        let mut session_counts = HashMap::<String, usize>::new();
        if !agents.is_empty() {
            let placeholders = vec!["?"; agents.len()].join(",");
            let sql = format!(
                "SELECT {}, source_path FROM sessions \
                 WHERE source_node_id=? AND agent_name IN ({placeholders}) AND publication_id IS NULL \
                 ORDER BY agent_name, sort_index, rowid",
                snapshot::HEAD_COLUMNS
            );
            let mut query = transaction.prepare(&sql)?;
            let values = std::iter::once(node).chain(agents.iter().copied());
            for row in query.query_map(params_from_iter(values), |row| {
                Ok((
                    snapshot::head(row)?,
                    row.get::<_, Option<String>>(snapshot::HEAD_COLUMN_COUNT)?,
                ))
            })? {
                let (head, source_path) = row?;
                *session_counts
                    .entry(head.reference.agent_name.clone())
                    .or_default() += 1;
                if let Some(path) = source_path {
                    source_paths.insert(head.reference.clone(), path);
                }
                heads.push(head);
            }
        }
        let meta = load_agent_meta(&transaction, node, agents, &session_counts, &revision)?;
        transaction.commit()?;
        Ok(ScopedJsonBaseline {
            revision,
            inventories: meta.inventories,
            source_states: meta.source_states,
            pending_reindex: meta.pending_reindex,
            heads,
            source_paths,
        })
    }

    pub(crate) fn source_lightweight_baseline_for_agents(
        &mut self,
        node: &str,
        agents: &[&str],
    ) -> Result<LightweightJsonBaseline> {
        let transaction = self.connection.transaction()?;
        let revision = revision(&transaction)?;
        let mut rows = Vec::new();
        let mut session_counts = HashMap::<String, usize>::new();
        if !agents.is_empty() {
            let placeholders = vec!["?"; agents.len()].join(",");
            let sql = format!(
                "SELECT agent_name, session_id, parent_agent_name, parent_session_id, \
                        source_path, directory, project_identity_kind, project_identity_key, \
                        project_display_name, project_identity_resolver_revision, \
                        project_identity_input_signature, head_meta_json \
                 FROM sessions \
                 WHERE source_node_id=? AND agent_name IN ({placeholders}) AND publication_id IS NULL"
            );
            let mut query = transaction.prepare(&sql)?;
            let values = std::iter::once(node).chain(agents.iter().copied());
            for row in query.query_map(params_from_iter(values), |row| {
                let agent_name: String = row.get(0)?;
                let session_id: String = row.get(1)?;
                let parent_agent: Option<String> = row.get(2)?;
                let parent_session: Option<String> = row.get(3)?;
                let parent_reference =
                    parent_agent
                        .zip(parent_session)
                        .map(|(agent_name, session_id)| SessionReference {
                            source_node_id: node.to_owned(),
                            agent_name,
                            session_id,
                        });
                let remotes = match row.get_ref(11)? {
                    rusqlite::types::ValueRef::Text(bytes) => parse_recorded_remotes(Some(bytes)),
                    _ => Vec::new(),
                };
                Ok(LightweightSessionRow {
                    reference: SessionReference {
                        source_node_id: node.to_owned(),
                        agent_name,
                        session_id,
                    },
                    parent_reference,
                    source_path: row.get(4)?,
                    directory: row.get(5)?,
                    project_identity: ProjectIdentity {
                        kind: row.get(6)?,
                        key: row.get(7)?,
                        display_name: row.get(8)?,
                    },
                    project_identity_resolver_revision: row.get(9)?,
                    project_identity_input_signature: row.get(10)?,
                    recorded_git_remotes: remotes,
                })
            })? {
                let item = row?;
                *session_counts
                    .entry(item.reference.agent_name.clone())
                    .or_default() += 1;
                rows.push(item);
            }
        }
        let meta = load_agent_meta(&transaction, node, agents, &session_counts, &revision)?;
        transaction.commit()?;
        Ok(LightweightJsonBaseline {
            revision,
            inventories: meta.inventories,
            source_states: meta.source_states,
            pending_reindex: meta.pending_reindex,
            rows,
        })
    }

    pub(crate) fn source_fast_check_for_agents(
        &self,
        node: &str,
        agents: &[&str],
    ) -> Result<crate::discovery::json_scan::FastCheckBaseline> {
        let revision = revision(&self.connection)?;
        let mut session_counts = HashMap::<String, usize>::new();
        let mut distinct_identities: HashMap<
            String,
            Vec<crate::discovery::json_scan::DistinctIdentityRow>,
        > = HashMap::new();
        if !agents.is_empty() {
            let placeholders = vec!["?"; agents.len()].join(",");
            let count_sql = format!(
                "SELECT agent_name, COUNT(*) FROM sessions \
                 WHERE source_node_id=? AND agent_name IN ({placeholders}) AND publication_id IS NULL \
                 GROUP BY agent_name"
            );
            let mut count_query = self.connection.prepare(&count_sql)?;
            let count_values = std::iter::once(node).chain(agents.iter().copied());
            for row in count_query.query_map(params_from_iter(count_values), |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as usize))
            })? {
                let (agent, count) = row?;
                session_counts.insert(agent, count);
            }
            let ident_sql = format!(
                "SELECT DISTINCT agent_name, directory, project_identity_kind, \
                        project_identity_key, project_display_name, \
                        project_identity_resolver_revision, project_identity_input_signature, \
                        head_meta_json \
                 FROM sessions \
                 WHERE source_node_id=? AND agent_name IN ({placeholders}) AND publication_id IS NULL"
            );
            let mut ident_query = self.connection.prepare(&ident_sql)?;
            let ident_values = std::iter::once(node).chain(agents.iter().copied());
            for row in ident_query.query_map(params_from_iter(ident_values), |row| {
                let agent: String = row.get(0)?;
                let remotes = match row.get_ref(7)? {
                    rusqlite::types::ValueRef::Text(bytes) => parse_recorded_remotes(Some(bytes)),
                    _ => Vec::new(),
                };
                Ok((
                    agent,
                    crate::discovery::json_scan::DistinctIdentityRow {
                        directory: row.get(1)?,
                        project_identity: ProjectIdentity {
                            kind: row.get(2)?,
                            key: row.get(3)?,
                            display_name: row.get(4)?,
                        },
                        project_identity_resolver_revision: row.get(5)?,
                        project_identity_input_signature: row.get(6)?,
                        recorded_git_remotes: remotes,
                    },
                ))
            })? {
                let (agent, ident) = row?;
                distinct_identities.entry(agent).or_default().push(ident);
            }
        }
        let meta = load_agent_meta(&self.connection, node, agents, &session_counts, &revision)?;
        Ok(crate::discovery::json_scan::FastCheckBaseline {
            session_counts,
            inventories: meta.inventories,
            source_states: meta.source_states,
            pending_reindex: meta.pending_reindex,
            distinct_identities,
        })
    }

    pub(crate) fn load_source_fingerprints(&self, agent: &str) -> Result<SourceFingerprints> {
        source_fingerprints::load(&self.connection, "source_fingerprints", "agent_name", agent)
    }

    #[cfg(test)]
    pub(crate) fn apply_json_index(
        &mut self,
        sessions: &mut [ParsedSession],
        removed: &[SessionReference],
        fingerprints: &[(String, String)],
        revision: &str,
    ) -> Result<bool> {
        let publication = Publication {
            revision,
            fingerprints,
            updates: &[],
        };
        match self.apply_with_recovery(sessions, removed, None, Some(&publication)) {
            Ok(()) => Ok(true),
            Err(error) if error.downcast_ref::<Changed>().is_some() => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn apply_json_index_updates(
        &mut self,
        sessions: &mut [ParsedSession],
        removed: &[SessionReference],
        updates: &[JsonInventoryUpdate],
        revision: &str,
    ) -> Result<bool> {
        let publication = Publication {
            revision,
            fingerprints: &[],
            updates,
        };
        match self.apply_with_recovery(sessions, removed, None, Some(&publication)) {
            Ok(()) => Ok(true),
            Err(error) if error.downcast_ref::<Changed>().is_some() => Ok(false),
            Err(error) => Err(error),
        }
    }
}
