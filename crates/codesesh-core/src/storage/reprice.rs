use super::{Cache, facts, snapshot};
use crate::{
    agents::ParsedSession,
    model::{CostSource, SessionReference},
    pricing::{CostInput, Pricing},
};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const REPRICED_GENERATION: &str = "repriced_generation";
const REPRICED_GENERATION_PREFIX: &str = "repriced_generation:";
#[cfg(not(test))]
const REPRICE_BATCH_SIZE: usize = 256;
#[cfg(test)]
const REPRICE_BATCH_SIZE: usize = 32;

// Completed passes retain the original numeric format. A partial pass records the last
// visited identity, including sessions whose costs did not change.
#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum RepriceCheckpoint {
    Complete(u64),
    Partial {
        generation: u64,
        after: SessionReference,
    },
}

pub(super) fn invalidate_other_generation(connection: &Connection, generation: u64) -> Result<()> {
    connection
        .prepare_cached(
            "DELETE FROM cache_meta \
             WHERE (key=?1 OR key LIKE 'repriced_generation:%') \
               AND coalesce(json_extract(value,'$.generation'), cast(value AS INTEGER))<>?2",
        )?
        .execute(params![REPRICED_GENERATION, generation as i64])?;
    Ok(())
}

pub(super) fn pricing_generation_tag(state: &PricingState) -> String {
    match state.generation {
        Some(generation) => format!("[1,{generation}]"),
        None => "[1,null]".to_owned(),
    }
}

fn is_agent_repriced(connection: &Connection, agent: &str, generation: u64) -> Result<bool> {
    let agent_key = format!("{REPRICED_GENERATION_PREFIX}{agent}");
    let mut query =
        connection.prepare_cached("SELECT key, value FROM cache_meta WHERE key IN (?1, ?2)")?;
    let mut rows = query.query(params![REPRICED_GENERATION, agent_key])?;
    while let Some(row) = rows.next()? {
        let key = row.get_ref(0)?.as_str()?;
        let value = row.get_ref(1)?.as_str()?;
        if key == REPRICED_GENERATION {
            if let Ok(RepriceCheckpoint::Complete(done)) = serde_json::from_str(value)
                && done == generation
            {
                return Ok(true);
            }
        } else if value.parse::<u64>().ok() == Some(generation) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[derive(Deserialize, Serialize)]
pub(crate) struct CostBasis {
    pub(crate) cost: Option<f64>,
    pub(crate) source: Option<CostSource>,
    pub(crate) inputs: Vec<CostInput>,
    fixed_source: CostSource,
    round_total: bool,
}

impl CostBasis {
    fn reprice(&mut self, pricing: &Pricing) -> bool {
        let mut delta = 0.0;
        let mut input_changed = false;
        let previous_estimate: f64 = self.inputs.iter().filter_map(|input| input.cost).sum();
        for input in &mut self.inputs {
            let cost = pricing.estimate_input(input);
            input_changed |= cost != input.cost;
            delta += cost.unwrap_or(0.0) - input.cost.unwrap_or(0.0);
            input.cost = cost;
            input.generation = pricing.generation();
        }
        if delta == 0.0 && !input_changed {
            return false;
        }
        let fixed = if self.round_total {
            0.0
        } else {
            self.cost.unwrap_or(0.0) - previous_estimate
        };
        let estimated: f64 = self.inputs.iter().filter_map(|input| input.cost).sum();
        let any_estimated = self.inputs.iter().any(|input| input.cost.is_some());
        if !any_estimated && fixed <= 0.0 {
            self.cost = None;
            self.source = None;
            return true;
        }
        let cost = if self.round_total {
            crate::pricing::round_cost(fixed + estimated)
        } else {
            fixed + estimated
        };
        self.cost = Some(cost);
        self.source = if estimated > 0.0 || (any_estimated && fixed <= 0.0) {
            Some(CostSource::Estimated)
        } else if fixed > 0.0 {
            Some(self.fixed_source.clone())
        } else {
            None
        };
        true
    }
}

#[derive(Deserialize)]
pub(crate) struct StoredPricing {
    #[serde(rename = "rustPricing")]
    pub(crate) state: PricingState,
}

#[derive(Deserialize, Serialize)]
struct StoredMeta {
    #[serde(rename = "rustPricing")]
    rust_pricing: PricingState,
    #[serde(
        rename = "rustPricingRevision",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    rust_pricing_revision: Option<serde_json::Value>,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct PricingState {
    pub(crate) version: u32,
    pub(crate) generation: Option<u64>,
    pub(crate) head: CostBasis,
    pub(crate) messages: BTreeMap<usize, CostBasis>,
}

impl PricingState {
    pub(crate) fn has_unmatched_head_input(&self) -> bool {
        self.version == 1
            && self
                .head
                .inputs
                .iter()
                .any(|input| input.cost.is_none() && input.model.is_some())
    }

    pub(crate) fn has_head_pricing_inputs(&self) -> bool {
        !self.head.inputs.is_empty()
    }

    pub(crate) fn has_merged_pricing_models(&self, messages: &[crate::model::Message]) -> bool {
        self.messages.iter().any(|(&index, basis)| {
            let Some(message) = messages.get(index) else {
                return false;
            };
            basis.inputs.iter().any(|input| {
                !pricing_models_match(input.model.as_deref(), message.model.as_deref())
            })
        })
    }
}

pub(crate) fn pricing_models_match(input: Option<&str>, message: Option<&str>) -> bool {
    input == message
        || input.and_then(crate::pricing::normalize_override_model_key)
            == message.and_then(crate::pricing::normalize_override_model_key)
}

pub(super) fn has_unmatched_pricing_meta(meta_json: Option<&str>) -> bool {
    let Some(raw) = meta_json else {
        return false;
    };
    if !raw.contains("\"rustPricing\"")
        || (!raw.contains("\"cost\":null") && !raw.contains("\"cost\": null"))
    {
        return false;
    }
    serde_json::from_str::<StoredPricing>(raw)
        .is_ok_and(|stored| stored.state.has_unmatched_head_input())
}

pub(super) fn state(session: &ParsedSession) -> PricingState {
    PricingState {
        version: 1,
        generation: session
            .head
            .stats
            .cost_inputs
            .first()
            .or_else(|| {
                session
                    .detail
                    .messages
                    .iter()
                    .find_map(|m| m.cost_inputs.first())
            })
            .map(|input| input.generation),
        head: CostBasis {
            cost: Some(session.head.stats.total_cost),
            source: session.head.stats.cost_source.clone(),
            inputs: session.head.stats.cost_inputs.clone(),
            round_total: matches!(
                session.head.reference.agent_name.as_str(),
                "kimi" | "kimi-code"
            ),
            fixed_source: if session.detail.messages.iter().any(|message| {
                message.cost_inputs.is_empty()
                    && message.cost_source == Some(CostSource::Estimated)
                    && message.cost.unwrap_or(0.0) > 0.0
            }) {
                CostSource::Estimated
            } else {
                CostSource::Recorded
            },
        },
        messages: session
            .detail
            .messages
            .iter()
            .enumerate()
            .filter(|(_, message)| !message.cost_inputs.is_empty())
            .map(|(index, message)| {
                (
                    index,
                    CostBasis {
                        cost: message.cost,
                        source: message.cost_source.clone(),
                        inputs: message.cost_inputs.clone(),
                        fixed_source: CostSource::Recorded,
                        round_total: false,
                    },
                )
            })
            .collect(),
    }
}

pub(crate) fn reprice_session(session: &mut ParsedSession, pricing: &Pricing) {
    let fixed_source = if session.detail.messages.iter().any(|message| {
        message.cost_inputs.is_empty()
            && message.cost_source == Some(CostSource::Estimated)
            && message.cost.unwrap_or(0.0) > 0.0
    }) {
        CostSource::Estimated
    } else {
        CostSource::Recorded
    };
    for stats in [&mut session.head.stats, &mut session.detail.head.stats] {
        if stats
            .cost_inputs
            .iter()
            .all(|input| input.generation == pricing.generation())
        {
            continue;
        }
        let mut basis = CostBasis {
            cost: Some(stats.total_cost),
            source: stats.cost_source.clone(),
            inputs: std::mem::take(&mut stats.cost_inputs),
            fixed_source: fixed_source.clone(),
            round_total: matches!(
                session.head.reference.agent_name.as_str(),
                "kimi" | "kimi-code"
            ),
        };
        basis.reprice(pricing);
        stats.total_cost = basis.cost.unwrap_or(0.0);
        stats.cost_source = basis.source;
        stats.cost_inputs = basis.inputs;
    }
    for message in &mut session.detail.messages {
        if message
            .cost_inputs
            .iter()
            .all(|input| input.generation == pricing.generation())
        {
            continue;
        }
        let mut basis = CostBasis {
            cost: message.cost,
            source: message.cost_source.clone(),
            inputs: std::mem::take(&mut message.cost_inputs),
            fixed_source: CostSource::Recorded,
            round_total: false,
        };
        basis.reprice(pricing);
        message.cost = basis.cost;
        message.cost_source = basis.source;
        message.cost_inputs = basis.inputs;
    }
}

pub(super) struct DeltaPricingResult {
    pub(super) pricing_state: PricingState,
    pub(super) has_unmatched_pricing_meta: bool,
    pub(super) has_merged_pricing_models: bool,
    pub(super) has_head_pricing_inputs: bool,
}

/// Reprices `session.head` and tail messages `keep..` without loading prefix messages.
/// Returns `Ok(None)` when prefix pricing inputs need repricing or fail validation,
/// so the caller falls back to full `extend_from_base`.
pub(super) fn reprice_delta_tail(
    tx: &Connection,
    session: &mut ParsedSession,
    keep: usize,
    previous_count: usize,
    mut stored_pricing: Option<PricingState>,
    existing_has_merged_pricing_models: bool,
    pricing: &Pricing,
) -> Result<Option<DeltaPricingResult>> {
    if let Some(stored) = stored_pricing.as_ref() {
        if stored
            .messages
            .keys()
            .next_back()
            .is_some_and(|&max| max >= previous_count)
        {
            return Ok(None);
        }
        // `CostInput::generation` is `#[serde(skip)]`, so stored prefix freshness is tracked by `PricingState::generation`.
        let has_prefix_inputs = stored
            .messages
            .range(..keep)
            .any(|(_, basis)| !basis.inputs.is_empty());
        if has_prefix_inputs && stored.generation != Some(pricing.generation()) {
            return Ok(None);
        }
    }

    let reference = &session.head.reference;
    let tail_has_untracked_estimated = session.detail.messages.iter().any(|message| {
        message.cost_inputs.is_empty()
            && message.cost_source == Some(CostSource::Estimated)
            && message.cost.unwrap_or(0.0) > 0.0
    });
    let prefix_has_untracked_estimated = if tail_has_untracked_estimated {
        false
    } else {
        match stored_pricing.as_ref() {
            Some(stored) if stored.head.fixed_source == CostSource::Recorded => false,
            Some(_) if keep == previous_count => true,
            _ => {
                let mut query = tx.prepare_cached(
                    "SELECT message_index FROM messages \
                     WHERE source_node_id=? AND agent_name=? AND session_id=? \
                       AND message_index<? AND cost_source='estimated' AND cost>0",
                )?;
                let mut rows = query.query(params![
                    reference.source_node_id,
                    reference.agent_name,
                    reference.session_id,
                    keep as i64
                ])?;
                let mut found = false;
                while let Some(row) = rows.next()? {
                    let index = row.get::<_, i64>(0)? as usize;
                    let has_inputs = stored_pricing
                        .as_ref()
                        .and_then(|s| s.messages.get(&index))
                        .is_some_and(|basis| !basis.inputs.is_empty());
                    if !has_inputs {
                        found = true;
                        break;
                    }
                }
                found
            }
        }
    };
    let fixed_source = if tail_has_untracked_estimated || prefix_has_untracked_estimated {
        CostSource::Estimated
    } else {
        CostSource::Recorded
    };

    let round_total = matches!(
        session.head.reference.agent_name.as_str(),
        "kimi" | "kimi-code"
    );
    for stats in [&mut session.head.stats, &mut session.detail.head.stats] {
        if stats
            .cost_inputs
            .iter()
            .all(|input| input.generation == pricing.generation())
        {
            continue;
        }
        let mut basis = CostBasis {
            cost: Some(stats.total_cost),
            source: stats.cost_source.clone(),
            inputs: std::mem::take(&mut stats.cost_inputs),
            fixed_source: fixed_source.clone(),
            round_total,
        };
        basis.reprice(pricing);
        stats.total_cost = basis.cost.unwrap_or(0.0);
        stats.cost_source = basis.source;
        stats.cost_inputs = basis.inputs;
    }
    for message in &mut session.detail.messages {
        if message
            .cost_inputs
            .iter()
            .all(|input| input.generation == pricing.generation())
        {
            continue;
        }
        let mut basis = CostBasis {
            cost: message.cost,
            source: message.cost_source.clone(),
            inputs: std::mem::take(&mut message.cost_inputs),
            fixed_source: CostSource::Recorded,
            round_total: false,
        };
        basis.reprice(pricing);
        message.cost = basis.cost;
        message.cost_source = basis.source;
        message.cost_inputs = basis.inputs;
    }

    let mut messages = stored_pricing
        .take()
        .map(|mut stored| {
            stored.messages.split_off(&keep);
            stored.messages.retain(|_, basis| !basis.inputs.is_empty());
            stored.messages
        })
        .unwrap_or_default();
    for (offset, message) in session.detail.messages.iter().enumerate() {
        if !message.cost_inputs.is_empty() {
            messages.insert(
                keep + offset,
                CostBasis {
                    cost: message.cost,
                    source: message.cost_source.clone(),
                    inputs: message.cost_inputs.clone(),
                    fixed_source: CostSource::Recorded,
                    round_total: false,
                },
            );
        }
    }

    let generation = if !session.head.stats.cost_inputs.is_empty() {
        Some(session.head.stats.cost_inputs[0].generation)
    } else if !messages.is_empty() {
        Some(pricing.generation())
    } else {
        None
    };

    let pricing_state = PricingState {
        version: 1,
        generation,
        head: CostBasis {
            cost: Some(session.head.stats.total_cost),
            source: session.head.stats.cost_source.clone(),
            inputs: session.head.stats.cost_inputs.clone(),
            fixed_source,
            round_total,
        },
        messages,
    };

    let has_unmatched_pricing_meta = pricing_state.has_unmatched_head_input();
    let has_head_pricing_inputs = pricing_state.has_head_pricing_inputs();
    let tail_merged = pricing_state.messages.range(keep..).any(|(&index, basis)| {
        let Some(message) = session.detail.messages.get(index - keep) else {
            return false;
        };
        basis
            .inputs
            .iter()
            .any(|input| !pricing_models_match(input.model.as_deref(), message.model.as_deref()))
    });
    let has_merged_pricing_models = if tail_merged {
        true
    } else if !existing_has_merged_pricing_models {
        false
    } else if keep == previous_count {
        true
    } else {
        let mut query = tx.prepare_cached(
            "SELECT message_index, model FROM messages \
             WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index<?",
        )?;
        let mut rows = query.query(params![
            reference.source_node_id,
            reference.agent_name,
            reference.session_id,
            keep as i64
        ])?;
        let mut merged = false;
        while let Some(row) = rows.next()? {
            let index = row.get::<_, i64>(0)? as usize;
            let Some(basis) = pricing_state.messages.get(&index) else {
                continue;
            };
            let model = row.get_ref(1)?.as_str_or_null()?;
            if basis
                .inputs
                .iter()
                .any(|input| !pricing_models_match(input.model.as_deref(), model))
            {
                merged = true;
                break;
            }
        }
        merged
    };

    Ok(Some(DeltaPricingResult {
        pricing_state,
        has_unmatched_pricing_meta,
        has_merged_pricing_models,
        has_head_pricing_inputs,
    }))
}

pub(super) fn restore_inputs(session: &mut ParsedSession, value: &serde_json::Value) -> Result<()> {
    if value.is_null() {
        return Ok(());
    }
    let state: PricingState = serde_json::from_value(value.clone())?;
    session.head.stats.cost_inputs = state.head.inputs;
    session.detail.head.stats.cost_inputs = session.head.stats.cost_inputs.clone();
    for (index, basis) in state.messages {
        let message = session
            .detail
            .messages
            .get_mut(index)
            .ok_or_else(|| anyhow::anyhow!("Stored pricing references a missing message"))?;
        message.cost_inputs = basis.inputs;
    }
    Ok(())
}

pub(super) fn reprice_head(
    head: &mut crate::model::SessionHead,
    pricing: &Pricing,
    value: &mut serde_json::Value,
) -> Result<bool> {
    let mut state: PricingState = serde_json::from_value(value.clone())?;
    state.head.cost = Some(head.stats.total_cost);
    state.head.source = head.stats.cost_source.clone();
    state.head.inputs = std::mem::take(&mut head.stats.cost_inputs);
    state.head.reprice(pricing);
    head.stats.total_cost = state.head.cost.unwrap_or_default();
    head.stats.cost_source = state.head.source.clone();
    head.stats.cost_inputs = state.head.inputs.clone();
    // A metadata upload replaces only the head. Zero keeps mixed generations eligible for a pass.
    state.generation = Some(
        if state
            .messages
            .values()
            .flat_map(|basis| &basis.inputs)
            .all(|input| input.generation == pricing.generation())
        {
            pricing.generation()
        } else {
            0
        },
    );
    let has_unmatched = state.has_unmatched_head_input();
    *value = serde_json::to_value(state)?;
    Ok(has_unmatched)
}

impl Cache {
    pub(crate) fn reprice_batch(
        &mut self,
        pricing: &Pricing,
    ) -> Result<(Vec<SessionReference>, bool)> {
        let transaction = self.connection.transaction()?;
        let generation = pricing.generation();
        let checkpoint: Option<String> = transaction
            .query_row(
                "SELECT value FROM cache_meta WHERE key=?",
                [REPRICED_GENERATION],
                |row| row.get(0),
            )
            .optional()?;
        let checkpoint = checkpoint
            .as_deref()
            .map(serde_json::from_str)
            .transpose()?;
        let after = match checkpoint {
            Some(RepriceCheckpoint::Complete(done)) if done == generation => {
                return Ok((Vec::new(), true));
            }
            Some(RepriceCheckpoint::Partial {
                generation: pending,
                after,
            }) if pending == generation => Some(after),
            _ => None,
        };
        let (changed, next) = reprice_page(&transaction, pricing, after.as_ref())?;
        let next = match next {
            Some(after) => RepriceCheckpoint::Partial { generation, after },
            None => RepriceCheckpoint::Complete(generation),
        };
        transaction.execute(
            "INSERT INTO cache_meta VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![REPRICED_GENERATION, serde_json::to_string(&next)?],
        )?;
        if matches!(next, RepriceCheckpoint::Complete(_)) {
            transaction.execute(
                "DELETE FROM cache_meta WHERE key LIKE 'repriced_generation:%'",
                [],
            )?;
        }
        transaction.commit()?;
        Ok((changed, matches!(next, RepriceCheckpoint::Complete(_))))
    }

    pub(crate) fn is_repriced(&self, agent: &str, pricing: &Pricing) -> Result<bool> {
        is_agent_repriced(&self.connection, agent, pricing.generation())
    }

    pub(crate) fn reprice(
        &mut self,
        agent: &str,
        pricing: &Pricing,
    ) -> Result<Vec<SessionReference>> {
        let generation = pricing.generation();
        if is_agent_repriced(&self.connection, agent, generation)? {
            return Ok(Vec::new());
        }
        let transaction = self.connection.transaction()?;
        if is_agent_repriced(&transaction, agent, generation)? {
            transaction.commit()?;
            return Ok(Vec::new());
        }
        let current_tag = format!("[1,{generation}]");
        let candidates: Vec<(SessionReference, Option<String>)> = {
            let mut query = transaction.prepare_cached(
                "SELECT source_node_id, agent_name, session_id, pricing_generation \
                 FROM sessions INDEXED BY idx_sessions_pricing_state \
                 WHERE agent_name=?1 AND publication_id IS NULL \
                   AND (pricing_generation IS NULL \
                        OR (pricing_generation LIKE '[1,%' AND pricing_generation<>'[1,null]' AND pricing_generation<>?2))",
            )?;
            query
                .query_map(params![agent, current_tag], |row| {
                    Ok((
                        SessionReference {
                            source_node_id: row.get(0)?,
                            agent_name: row.get(1)?,
                            session_id: row.get(2)?,
                        },
                        row.get::<_, Option<String>>(3)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let changed = reprice_candidates(&transaction, pricing, candidates, &current_tag, false)?.0;
        if !changed.is_empty() {
            invalidate_other_generation(&transaction, generation)?;
        }
        transaction.execute(
            "INSERT INTO cache_meta(key,value) VALUES(?1,?2) \
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![
                format!("{REPRICED_GENERATION_PREFIX}{agent}"),
                generation.to_string()
            ],
        )?;
        transaction.commit()?;
        Ok(changed)
    }
}

fn reprice_page(
    transaction: &Connection,
    pricing: &Pricing,
    after: Option<&SessionReference>,
) -> Result<(Vec<SessionReference>, Option<SessionReference>)> {
    let current_tag = format!("[1,{}]", pricing.generation());
    let candidates: Vec<(SessionReference, Option<String>)> = {
        let mut query = transaction.prepare_cached(
            "SELECT source_node_id, agent_name, session_id, pricing_generation \
             FROM sessions INDEXED BY idx_sessions_pricing_state \
             WHERE (source_node_id,agent_name,session_id)>(?1,?2,?3) \
               AND publication_id IS NULL \
             ORDER BY source_node_id,agent_name,session_id LIMIT ?4",
        )?;
        query
            .query_map(
                params![
                    after.map_or("", |r| &r.source_node_id),
                    after.map_or("", |r| &r.agent_name),
                    after.map_or("", |r| &r.session_id),
                    REPRICE_BATCH_SIZE as i64
                ],
                |row| {
                    Ok((
                        SessionReference {
                            source_node_id: row.get(0)?,
                            agent_name: row.get(1)?,
                            session_id: row.get(2)?,
                        },
                        row.get::<_, Option<String>>(3)?,
                    ))
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    reprice_candidates(transaction, pricing, candidates, &current_tag, true)
}

fn reprice_candidates(
    transaction: &Connection,
    pricing: &Pricing,
    candidates: Vec<(SessionReference, Option<String>)>,
    current_tag: &str,
    paginated: bool,
) -> Result<(Vec<SessionReference>, Option<SessionReference>)> {
    let mut select_meta = transaction.prepare_cached(
        "SELECT meta_json FROM sessions WHERE source_node_id=? AND agent_name=? AND session_id=?",
    )?;
    let mut select_legacy_meta = transaction.prepare_cached(
        "SELECT CASE \
             WHEN meta_json IS NOT NULL \
              AND json_extract(meta_json,'$.rustPricing.version','$.rustPricing.generation') LIKE '[1,%' \
              AND json_extract(meta_json,'$.rustPricing.version','$.rustPricing.generation')<>'[1,null]' \
              AND json_extract(meta_json,'$.rustPricing.version','$.rustPricing.generation')<>?1 \
             THEN meta_json \
         END \
         FROM sessions WHERE source_node_id=?2 AND agent_name=?3 AND session_id=?4",
    )?;
    let mut update_message = transaction.prepare_cached(
        "UPDATE messages SET cost=?,cost_source=? WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index=?",
    )?;
    let mut update_session = transaction.prepare_cached(
        "UPDATE sessions SET total_cost=?,cost_source=?,meta_json=?,has_unmatched_pricing_meta=?,rust_pricing_revision=?,pricing_generation=? WHERE source_node_id=? AND agent_name=? AND session_id=?",
    )?;
    let select_head_sql = format!(
        "SELECT {} FROM sessions WHERE source_node_id=? AND agent_name=? AND session_id=?",
        snapshot::HEAD_COLUMNS
    );
    let mut select_head = transaction.prepare_cached(&select_head_sql)?;
    let mut update_document = transaction.prepare_cached(
        "UPDATE session_documents SET content_hash=? WHERE source_node_id=? AND agent_name=? AND session_id=?",
    )?;
    let next = (paginated && candidates.len() == REPRICE_BATCH_SIZE)
        .then(|| candidates.last().unwrap().0.clone());
    let mut changed = Vec::new();
    for (reference, pricing_generation) in candidates {
        let SessionReference {
            source_node_id: node,
            agent_name: agent,
            session_id: id,
        } = &reference;
        let raw = match pricing_generation.as_deref() {
            Some(tag) => {
                if !tag.starts_with("[1,") || tag == "[1,null]" || tag == current_tag {
                    continue;
                }
                select_meta.query_row(params![node, agent, id], |row| {
                    row.get::<_, Option<String>>(0)
                })?
            }
            None => select_legacy_meta.query_row(params![current_tag, node, agent, id], |row| {
                row.get::<_, Option<String>>(0)
            })?,
        };
        let Some(raw) = raw else {
            continue;
        };
        let mut metadata = serde_json::from_str::<StoredMeta>(&raw)?;
        let state = &mut metadata.rust_pricing;
        let mut updated = state.head.reprice(pricing);
        for (index, basis) in &mut state.messages {
            if basis.reprice(pricing) {
                update_message.execute(params![
                    basis.cost,
                    basis.source.as_ref().map(CostSource::as_str),
                    node,
                    agent,
                    id,
                    *index as i64
                ])?;
                updated = true;
            }
        }
        // Unchanged costs keep their older generation; the repriced generation marker covers them.
        if !updated {
            continue;
        }
        state.generation = Some(pricing.generation());
        let has_unmatched = state.has_unmatched_head_input();
        let total_cost = state.head.cost.unwrap_or(0.0);
        let cost_source = state
            .head
            .source
            .as_ref()
            .map(CostSource::as_str)
            .map(str::to_owned);
        let next_revision = metadata
            .rust_pricing_revision
            .as_ref()
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0)
            + 1;
        metadata.rust_pricing_revision = Some(next_revision.into());
        update_session.execute(params![
            total_cost,
            cost_source,
            serde_json::to_string(&metadata)?,
            has_unmatched,
            next_revision as i64,
            current_tag,
            node,
            agent,
            id
        ])?;
        facts::replace_from_db(transaction, &reference)?;
        let head =
            select_head.query_row(params![node, agent, reference.session_id], snapshot::head)?;
        update_document.execute(params![
            facts::content_hash(&head)?,
            node,
            agent,
            reference.session_id
        ])?;
        changed.push(reference);
    }
    if !changed.is_empty() {
        transaction.execute("INSERT INTO cache_meta VALUES('analytics_revision','1') ON CONFLICT(key) DO UPDATE SET value=CAST(value AS INTEGER)+1", [])?;
        transaction.execute("UPDATE cache_meta SET value=json_set(value,'$.revision',(SELECT value FROM cache_meta WHERE key='analytics_revision')) WHERE key LIKE 'rust_json_inventory:%' AND json_extract(value,'$.revision')=CAST(CAST((SELECT value FROM cache_meta WHERE key='analytics_revision') AS INTEGER)-1 AS TEXT)", [])?;
    }
    Ok((changed, next))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::MessageTokens, pricing::PricingController};
    use serde_json::json;

    #[test]
    fn repricing_preserves_content_recorded_costs_and_resets_existing_cursors() {
        let root = tempfile::tempdir().unwrap();
        let controller = PricingController::load(root.path());
        controller
            .stage_remote(
                &json!({"openai":{"models":{"reprice-model":{"cost":{"input":1,"output":2}}}}}),
            )
            .unwrap();
        controller.publish_pending().unwrap();
        let pricing = controller.snapshot().unwrap().pricing;
        let mut session = super::super::tests::source(root.path(), "pricing");
        session.detail.messages = serde_json::from_value(json!([
            {"id":"recorded","role":"assistant","time_created":1,"cost":0.75,"cost_source":"recorded","model":"reprice-model","parts":[{"type":"text","text":"Recorded body"}]},
            {"id":"estimated","role":"assistant","time_created":2,"model":"reprice-model","parts":[{"type":"text","text":"Estimated body"}]},
            {"id":"missing","role":"assistant","time_created":3,"model":"new-price-model","parts":[]},
            {"id":"upstream","role":"assistant","time_created":4,"cost":3,"cost_source":"estimated","parts":[]}
        ])).unwrap();
        let tokens = MessageTokens {
            input: Some(1_000_000.0),
            output: Some(0.0),
            reasoning: None,
            cache_read: None,
            cache_create: None,
            cache_create_1h: None,
        };
        for index in [1, 2] {
            let message = &mut session.detail.messages[index];
            message.tokens = Some(tokens.clone());
            message.cost = pricing.estimate_tracked(
                message.model.as_deref(),
                &tokens,
                0.0,
                &mut message.cost_inputs,
            );
            message.cost_source = message.cost.map(|_| CostSource::Estimated);
        }
        session.head.stats.cost_inputs = session
            .detail
            .messages
            .iter()
            .flat_map(|m| m.cost_inputs.iter().cloned())
            .collect();
        let detached = pricing
            .estimate_tracked(
                Some("reprice-model"),
                &tokens,
                0.0,
                &mut session.head.stats.cost_inputs,
            )
            .unwrap();
        session.head.stats.total_cost = 3.75 + 1.0 + detached;
        session.head.stats.cost_source = Some(CostSource::Estimated);
        let reference = session.head.reference.clone();
        let path = root.path().join("cache.db");
        let mut cache = Cache::open(Some(&path)).unwrap();
        cache.publish(std::slice::from_mut(&mut session)).unwrap();
        let before = cache
            .detail(cache.head(&reference).unwrap().unwrap())
            .unwrap()
            .unwrap();
        std::fs::remove_file(&session.source).unwrap();
        cache.connection().execute_batch("
            CREATE TRIGGER reject_body_update BEFORE UPDATE OF parts_json,content_text,tokens_json ON messages BEGIN SELECT RAISE(ABORT,'body rewrite'); END;
            CREATE TRIGGER reject_body_insert BEFORE INSERT ON messages BEGIN SELECT RAISE(ABORT,'body insert'); END;
            CREATE TRIGGER reject_body_delete BEFORE DELETE ON messages BEGIN SELECT RAISE(ABORT,'body delete'); END;
            CREATE TRIGGER reject_search_update BEFORE UPDATE OF title,content_text ON session_documents BEGIN SELECT RAISE(ABORT,'search rewrite'); END;
        ").unwrap();
        controller
            .stage_remote(&json!({"openai":{"models":{
                "reprice-model":{"cost":{"input":2,"output":2}},
                "new-price-model":{"cost":{"input":4,"output":2}}
            }}}))
            .unwrap();
        controller.publish_pending().unwrap();
        let pricing = controller.snapshot().unwrap().pricing;
        assert_eq!(
            cache.reprice("codex", &pricing).unwrap(),
            std::slice::from_ref(&reference)
        );
        let head = cache.head(&reference).unwrap().unwrap();
        assert_eq!(head.stats.total_cost, 11.75);
        let after = super::super::detail_with_cursor(
            cache.connection(),
            head.clone(),
            before.message_cursor.as_deref(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            after.message_update,
            Some(crate::model::MessageUpdate::Reset)
        );
        assert_eq!(after.messages[0].cost, Some(0.75));
        assert_eq!(after.messages[0].cost_source, Some(CostSource::Recorded));
        assert_eq!(after.messages[1].cost, Some(2.0));
        assert_eq!(after.messages[2].cost, Some(4.0));
        assert_eq!(after.messages[3].cost, Some(3.0));
        for (old, new) in before.messages.iter().zip(&after.messages) {
            assert_eq!(old.parts, new.parts);
            assert_eq!(old.tokens, new.tokens);
        }
        let summary: f64 = cache
            .connection()
            .query_row(
                "SELECT message_cost FROM session_cost_summary WHERE session_id=?",
                [&reference.session_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(summary, 9.75);
        let unchanged = super::super::detail_with_cursor(
            cache.connection(),
            head,
            after.message_cursor.as_deref(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            unchanged.message_update,
            Some(crate::model::MessageUpdate::Append)
        );
        assert!(unchanged.messages.is_empty());
        let revision: String = cache
            .connection()
            .query_row(
                "SELECT value FROM cache_meta WHERE key='analytics_revision'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(cache.reprice("codex", &pricing).unwrap().is_empty());
        assert_eq!(
            revision,
            cache
                .connection()
                .query_row::<String, _, _>(
                    "SELECT value FROM cache_meta WHERE key='analytics_revision'",
                    [],
                    |row| row.get(0)
                )
                .unwrap()
        );
        controller
            .stage_remote(&json!({"openai":{"models":{
                "reprice-model":{"cost":{"input":2,"output":2}},
                "new-price-model":{"cost":{"input":4,"output":2}},
                "unrelated-model":{"cost":{"input":1,"output":1}}
            }}}))
            .unwrap();
        controller.publish_pending().unwrap();
        cache.connection().execute_batch("CREATE TRIGGER reject_unchanged_rewrite BEFORE UPDATE ON sessions BEGIN SELECT RAISE(ABORT,'unchanged session rewritten'); END").unwrap();
        assert!(
            cache
                .reprice("codex", &controller.snapshot().unwrap().pricing)
                .unwrap()
                .is_empty()
        );
        cache
            .connection()
            .execute_batch("DROP TRIGGER reject_unchanged_rewrite")
            .unwrap();
        drop(cache);
        let mut cache = Cache::open(Some(&path)).unwrap();
        controller
            .stage_remote(
                &json!({"openai":{"models":{"irrelevant":{"cost":{"input":9,"output":9}}}}}),
            )
            .unwrap();
        controller.publish_pending().unwrap();
        cache
            .reprice("codex", &controller.snapshot().unwrap().pricing)
            .unwrap();
        let head = cache.head(&reference).unwrap().unwrap();
        assert_eq!(head.stats.total_cost, 3.75);
        assert_eq!(head.stats.cost_source, Some(CostSource::Estimated));
    }

    #[test]
    fn failed_cost_publication_rolls_back_costs_and_revision() {
        let root = tempfile::tempdir().unwrap();
        let mut session = super::super::tests::source(root.path(), "rollback-pricing");
        let pricing = Pricing::bundled();
        let tokens: MessageTokens = serde_json::from_value(json!({"input":1_000_000})).unwrap();
        session.head.stats.total_cost = pricing
            .estimate_tracked(
                Some("gpt-4o"),
                &tokens,
                0.0,
                &mut session.head.stats.cost_inputs,
            )
            .unwrap();
        let mut cache = Cache::open(None).unwrap();
        cache.publish(std::slice::from_mut(&mut session)).unwrap();
        cache.connection().execute_batch("CREATE TRIGGER reject_cost BEFORE UPDATE OF total_cost ON sessions BEGIN SELECT RAISE(ABORT,'cost failure'); END;").unwrap();
        let controller = PricingController::load(root.path());
        controller
            .stage_remote(
                &json!({"openai":{"models":{"gpt-4o":{"cost":{"input":123,"output":8}}}}}),
            )
            .unwrap();
        controller.publish_pending().unwrap();
        assert!(
            cache
                .reprice("codex", &controller.snapshot().unwrap().pricing)
                .is_err()
        );
        assert_eq!(
            cache
                .head(&session.head.reference)
                .unwrap()
                .unwrap()
                .stats
                .total_cost,
            session.head.stats.total_cost
        );
    }

    #[test]
    fn repricing_repairs_legacy_override_costs_without_original_sources() {
        use crate::{
            state::ModelPriceOverrideRecord,
            wire::{PricingOverrideKind, PricingRatePerMillion},
        };
        let root = tempfile::tempdir().unwrap();
        let controller = PricingController::load(root.path());
        let record = |model: &str, kind, target: Option<&str>, rates| ModelPriceOverrideRecord {
            model_key: model.into(),
            display_model: model.into(),
            kind,
            target_model: target.map(str::to_owned),
            rates,
            acknowledged_official_hash: None,
            acknowledged_official_json: None,
            created_at: 1,
            updated_at: 1,
        };
        let pricing = controller
            .replace_overrides(vec![
                record(
                    "acme/alias",
                    PricingOverrideKind::Remap,
                    Some("gpt-5.4"),
                    None,
                ),
                record(
                    "acme/manual",
                    PricingOverrideKind::Manual,
                    None,
                    Some(PricingRatePerMillion {
                        input: 2.0,
                        output: 10.0,
                        cache_read: 0.0,
                        cache_write: 7.0,
                    }),
                ),
                record(
                    "acme/free-input",
                    PricingOverrideKind::Manual,
                    None,
                    Some(PricingRatePerMillion {
                        input: 0.0,
                        output: 10.0,
                        cache_read: 0.0,
                        cache_write: 7.0,
                    }),
                ),
            ])
            .unwrap()
            .pricing;
        let mut session = super::super::tests::source(root.path(), "legacy-overrides");
        session.detail.messages = serde_json::from_value(json!([
            {"id":"fast","role":"assistant","time_created":1000,"model":"acme/alias@fast","tokens":{"input":1000000},"parts":[]},
            {"id":"flex","role":"assistant","time_created":1001,"model":"acme/alias@flex","tokens":{"input":1000000},"parts":[]},
            {"id":"cache","role":"assistant","time_created":1002,"model":"acme/manual","tokens":{"input":1000000,"cache_create":1000000,"cache_create_1h":1000000},"parts":[]},
            {"id":"missing","role":"assistant","time_created":1003,"model":"acme/alias","tokens":{"input":0,"output":0},"parts":[]},
            {"id":"missing-manual","role":"assistant","time_created":1004,"model":"acme/manual","tokens":{},"parts":[]},
            {"id":"free-read","role":"assistant","time_created":1005,"model":"acme/manual","tokens":{"input":1000000,"cache_read":1000000,"output":0},"parts":[]},
            {"id":"free-input","role":"assistant","time_created":1006,"model":"acme/free-input","tokens":{"input":1000000,"output":0},"parts":[]}
        ])).unwrap();
        for (message, previous_cost) in session
            .detail
            .messages
            .iter_mut()
            .zip([2.5, 2.5, 4.0, 0.0, 0.0, 0.0, 0.0])
        {
            pricing.apply_message_cost(message);
            message.cost = Some(previous_cost);
            message.cost_source = Some(CostSource::Estimated);
            for input in &mut message.cost_inputs {
                input.cost = Some(previous_cost);
                input.generation = 1;
            }
        }
        session.head.stats.cost_inputs = session
            .detail
            .messages
            .iter()
            .flat_map(|m| m.cost_inputs.clone())
            .collect();
        session.head.stats.total_cost = 9.0;
        session.head.stats.cost_source = Some(CostSource::Estimated);
        let path = root.path().join("cache.db");
        let mut cache = Cache::open(Some(&path)).unwrap();
        cache.publish(std::slice::from_mut(&mut session)).unwrap();
        cache
            .connection()
            .execute(
                "INSERT INTO cache_meta VALUES(?,?)",
                params![REPRICED_GENERATION, "1"],
            )
            .unwrap();
        drop(cache);
        std::fs::remove_file(&session.source).unwrap();
        let mut cache = Cache::open(Some(&path)).unwrap();
        assert_eq!(
            cache.reprice("codex", &pricing).unwrap(),
            [session.head.reference.clone()]
        );
        let head = cache.head(&session.head.reference).unwrap().unwrap();
        assert_eq!(head.stats.total_cost, 13.25);
        let detail = cache.detail(head).unwrap().unwrap();
        for (message, expected) in detail.messages.iter().zip([
            Some(5.0),
            Some(1.25),
            Some(7.0),
            None,
            None,
            Some(0.0),
            Some(0.0),
        ]) {
            assert_eq!(message.cost, expected);
            assert_eq!(message.cost_source, expected.map(|_| CostSource::Estimated));
        }
        let breakdown = pricing.message_cost_breakdown(&detail.messages[2]).unwrap();
        assert_eq!(breakdown.cache_create, 7.0);
        assert_eq!(breakdown.total(), 7.0);
        let stored: StoredPricing = serde_json::from_str(
            &cache
                .connection()
                .query_row(
                    "SELECT meta_json FROM sessions WHERE session_id=?",
                    [&session.head.reference.session_id],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
        )
        .unwrap();
        assert_eq!(stored.state.generation, Some(pricing.generation()));
    }

    #[test]
    fn zero_dollar_override_round_trips_between_null_and_estimated() {
        let root = tempfile::tempdir().unwrap();
        let controller = PricingController::load(root.path());
        let initial_pricing = controller.snapshot().unwrap().pricing;
        let mut session = super::super::tests::source(root.path(), "zero-override");
        session.detail.messages = serde_json::from_value(json!([
            {"id":"m1","role":"assistant","time_created":1000,"model":"local-free-model","parts":[{"type":"text","text":"ok"}]}
        ]))
        .unwrap();
        let tokens: MessageTokens =
            serde_json::from_value(json!({"input":1_000,"output":500})).unwrap();
        let msg = &mut session.detail.messages[0];
        msg.tokens = Some(tokens.clone());
        msg.cost = initial_pricing.estimate_tracked(
            msg.model.as_deref(),
            &tokens,
            0.0,
            &mut msg.cost_inputs,
        );
        msg.cost_source = msg.cost.map(|_| CostSource::Estimated);
        session.head.stats.cost_inputs = msg.cost_inputs.clone();
        session.head.stats.total_cost = 0.0;
        session.head.stats.cost_source = None;
        let reference = session.head.reference.clone();
        let mut cache = Cache::open(None).unwrap();
        cache.publish(std::slice::from_mut(&mut session)).unwrap();

        let zero_snap = controller
            .replace_overrides(vec![crate::state::ModelPriceOverrideRecord {
                model_key: "local-free-model".into(),
                display_model: "local-free-model".into(),
                kind: crate::wire::PricingOverrideKind::Manual,
                target_model: None,
                rates: Some(crate::wire::PricingRatePerMillion {
                    input: 0.0,
                    output: 0.0,
                    cache_read: 0.0,
                    cache_write: 0.0,
                }),
                acknowledged_official_hash: None,
                acknowledged_official_json: None,
                created_at: 1,
                updated_at: 1,
            }])
            .unwrap();
        assert_eq!(
            cache.reprice("codex", &zero_snap.pricing).unwrap(),
            std::slice::from_ref(&reference)
        );
        let head = cache.head(&reference).unwrap().unwrap();
        assert_eq!(head.stats.total_cost, 0.0);
        assert_eq!(head.stats.cost_source, Some(CostSource::Estimated));
        let detail = cache.detail(head).unwrap().unwrap();
        assert_eq!(detail.messages[0].cost, Some(0.0));
        assert_eq!(detail.messages[0].cost_source, Some(CostSource::Estimated));
        let bucket_source: String = cache
            .connection()
            .query_row(
                "SELECT cost_source FROM session_usage_bucket WHERE session_id=?",
                [&reference.session_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(bucket_source, "estimated");

        let cleared_snap = controller.replace_overrides(Vec::new()).unwrap();
        assert_eq!(
            cache.reprice("codex", &cleared_snap.pricing).unwrap(),
            std::slice::from_ref(&reference)
        );
        let head = cache.head(&reference).unwrap().unwrap();
        assert_eq!(head.stats.total_cost, 0.0);
        assert_eq!(head.stats.cost_source, None);
        let detail = cache.detail(head).unwrap().unwrap();
        assert_eq!(detail.messages[0].cost, None);
        assert_eq!(detail.messages[0].cost_source, None);
        let bucket_source: String = cache
            .connection()
            .query_row(
                "SELECT cost_source FROM session_usage_bucket WHERE session_id=?",
                [&reference.session_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(bucket_source, "");
    }

    #[test]
    fn reprice_generation_guard_skips_repeat_scans_and_invalidates_on_older_publish() {
        let root = tempfile::tempdir().unwrap();
        let controller = PricingController::load(root.path());
        controller
            .stage_remote(
                &json!({"openai":{"models":{"guard-model":{"cost":{"input":2,"output":4}}}}}),
            )
            .unwrap();
        controller.publish_pending().unwrap();
        let pricing_v1 = controller.snapshot().unwrap().pricing;

        let make_session = |id: &str, pricing: &Pricing| {
            let mut session = super::super::tests::source(root.path(), id);
            session.detail.messages = serde_json::from_value(json!([
                {"id":"m1","role":"assistant","time_created":1000,"model":"guard-model","parts":[{"type":"text","text":"ok"}]}
            ]))
            .unwrap();
            let tokens: MessageTokens =
                serde_json::from_value(json!({"input":1_000_000,"output":0})).unwrap();
            let msg = &mut session.detail.messages[0];
            msg.tokens = Some(tokens.clone());
            msg.cost =
                pricing.estimate_tracked(msg.model.as_deref(), &tokens, 0.0, &mut msg.cost_inputs);
            msg.cost_source = msg.cost.map(|_| CostSource::Estimated);
            session.head.stats.cost_inputs = msg.cost_inputs.clone();
            session.head.stats.total_cost = msg.cost.unwrap_or(0.0);
            session.head.stats.cost_source = msg.cost_source.clone();
            session
        };

        let mut cache = Cache::open(None).unwrap();
        let mut s1 = make_session("s1", &pricing_v1);
        cache.publish(std::slice::from_mut(&mut s1)).unwrap();

        controller
            .stage_remote(
                &json!({"openai":{"models":{"guard-model":{"cost":{"input":5,"output":4}}}}}),
            )
            .unwrap();
        controller.publish_pending().unwrap();
        let pricing_v2 = controller.snapshot().unwrap().pricing;

        assert_eq!(
            cache.reprice("codex", &pricing_v2).unwrap(),
            vec![s1.head.reference.clone()]
        );
        let marker: String = cache
            .connection()
            .query_row(
                "SELECT value FROM cache_meta WHERE key='repriced_generation:codex'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(marker, pricing_v2.generation().to_string());

        // Repeat call hits the per-agent marker without starting a write transaction.
        cache
            .connection()
            .execute_batch(
                "CREATE TRIGGER reject_meta_write BEFORE UPDATE ON cache_meta \
                 BEGIN SELECT RAISE(ABORT, 'repeat reprice wrote cache_meta'); END;",
            )
            .unwrap();
        assert!(cache.reprice("codex", &pricing_v2).unwrap().is_empty());
        cache
            .connection()
            .execute_batch("DROP TRIGGER reject_meta_write")
            .unwrap();

        // Publishing a session with an older generation invalidates the per-agent marker.
        let mut s2 = make_session("s2", &pricing_v1);
        cache.publish(std::slice::from_mut(&mut s2)).unwrap();
        assert_eq!(
            cache.reprice("codex", &pricing_v2).unwrap(),
            vec![s2.head.reference.clone()]
        );
        assert_eq!(
            cache
                .head(&s2.head.reference)
                .unwrap()
                .unwrap()
                .stats
                .total_cost,
            5.0
        );

        // Full reprice_batch completion also satisfies subsequent per-agent reprice checks.
        let (_, complete) = cache.reprice_batch(&pricing_v2).unwrap();
        assert!(complete);
        cache
            .connection()
            .execute_batch(
                "CREATE TRIGGER reject_meta_insert BEFORE INSERT ON cache_meta \
                 BEGIN SELECT RAISE(ABORT, 'reprice ignored complete batch marker'); END;",
            )
            .unwrap();
        assert!(cache.reprice("codex", &pricing_v2).unwrap().is_empty());
        assert!(cache.reprice("claudecode", &pricing_v2).unwrap().is_empty());
    }
}
