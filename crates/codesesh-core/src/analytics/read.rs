use super::{
    CompactBucket, CompactCostFacts, CompactSessionFacts, CompactSessionSummary,
    DashboardCostFacts, DashboardScope, MessageCostFact, NO_MODEL_ID, SessionCostSummary,
    SessionModelCostFact, attribution,
};
use crate::{
    model::{CostSource, SessionHead, SessionReference},
    session_list::{SessionTree, SessionTreeView, in_window},
};
use rusqlite::{
    Connection, OptionalExtension, Row, Statement,
    types::{Value, ValueRef},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

const NARROW_BATCH_SIZE: usize = 100;

fn triple_values_placeholders(count: usize) -> String {
    let mut placeholders = String::with_capacity(count * 8);
    for i in 0..count {
        if i > 0 {
            placeholders.push(',');
        }
        placeholders.push_str("(?,?,?)");
    }
    placeholders
}

fn with_batch_stmt<T>(
    connection: &Connection,
    sql: &str,
    cache: bool,
    f: impl FnOnce(&mut Statement<'_>) -> rusqlite::Result<T>,
) -> rusqlite::Result<T> {
    if cache {
        let mut stmt = connection.prepare_cached(sql)?;
        f(&mut stmt)
    } else {
        let mut stmt = connection.prepare(sql)?;
        f(&mut stmt)
    }
}

fn nonnegative_idx(row: &Row<'_>, index: usize) -> rusqlite::Result<f64> {
    Ok(row.get::<_, Option<f64>>(index)?.unwrap_or(0.0).max(0.0))
}

fn reconcile_cost(left: f64, right: f64) -> bool {
    (left - right).abs() <= 1e-8_f64.max(left.abs().max(right.abs()) * 1e-6)
}

fn parse_cost_source(raw: &str) -> Option<CostSource> {
    match raw {
        "recorded" => Some(CostSource::Recorded),
        "estimated" => Some(CostSource::Estimated),
        _ => None,
    }
}

fn needs_fallback_model_costs_compact(
    summary: Option<&CompactSessionSummary>,
    total_cost: f64,
    root_in_window: bool,
) -> bool {
    if !root_in_window || total_cost <= 0.0 {
        return false;
    }
    let Some(s) = summary else {
        return false;
    };
    !(s.untimed_message_cost <= 1e-8 && reconcile_cost(s.message_cost, total_cost))
}

fn read_compact_summary_from(
    row: &Row<'_>,
    offset: usize,
) -> rusqlite::Result<CompactSessionSummary> {
    Ok(CompactSessionSummary {
        message_count: nonnegative_idx(row, offset)? as usize,
        untimed_message_count: nonnegative_idx(row, offset + 1)? as usize,
        input_tokens: nonnegative_idx(row, offset + 2)?,
        output_tokens: nonnegative_idx(row, offset + 3)?,
        reasoning_tokens: nonnegative_idx(row, offset + 4)?,
        cache_read_tokens: nonnegative_idx(row, offset + 5)?,
        cache_create_tokens: nonnegative_idx(row, offset + 6)?,
        untimed_input_tokens: nonnegative_idx(row, offset + 7)?,
        untimed_output_tokens: nonnegative_idx(row, offset + 8)?,
        untimed_reasoning_tokens: nonnegative_idx(row, offset + 9)?,
        untimed_cache_read_tokens: nonnegative_idx(row, offset + 10)?,
        untimed_cache_create_tokens: nonnegative_idx(row, offset + 11)?,
        message_cost: row.get(offset + 12)?,
        untimed_message_cost: row.get(offset + 13)?,
        model_costs: Vec::new(),
    })
}

#[derive(Default)]
struct ModelInterner {
    models: Vec<String>,
    by_name: HashMap<String, u32>,
}

impl ModelInterner {
    fn intern(&mut self, name: &str) -> u32 {
        if name.is_empty() {
            return NO_MODEL_ID;
        }
        if let Some(&id) = self.by_name.get(name) {
            return id;
        }
        let id = self.models.len() as u32;
        self.models.push(name.to_owned());
        self.by_name.insert(name.to_owned(), id);
        id
    }
}

pub(crate) fn load_compact_cost_facts_for_tree(
    connection: &Connection,
    tree: &SessionTreeView<'_>,
    scope: &DashboardScope,
    from: Option<f64>,
    to: Option<f64>,
    include_model_costs: bool,
) -> rusqlite::Result<CompactCostFacts> {
    let n = tree.sessions.len();
    if n == 0 {
        return Ok(CompactCostFacts::default());
    }
    // Dense per-tree-index scope flags: 0 = excluded, 1 = included (root outside window), 2 = included (root in window).
    let mut scope_flags: Vec<u8>;
    let mut allowed_count: usize = 0;
    let mut narrow_indices: Vec<usize> = Vec::new();
    if scope.is_unfiltered() && from.is_none() && to.is_none() {
        scope_flags = vec![2u8; n];
        allowed_count = n;
        if n <= 256 {
            narrow_indices = (0..n).collect();
        }
    } else {
        scope_flags = vec![0u8; n];
        let mut stack = Vec::new();
        for &entry in tree.entries {
            if !scope.matches(tree.sessions[entry]) {
                continue;
            }
            let flag =
                if crate::session_list::in_window(tree.sessions[entry].time_updated, from, to) {
                    2u8
                } else {
                    1u8
                };
            tree.visit_descendants(entry, &mut stack, |idx| {
                if scope_flags[idx] == 0 {
                    scope_flags[idx] = flag;
                    allowed_count += 1;
                    if allowed_count <= 256 {
                        narrow_indices.push(idx);
                    }
                }
            });
        }
    }
    if allowed_count == 0 {
        return Ok(CompactCostFacts::default());
    }
    let transaction = if connection.is_autocommit() {
        Some(connection.unchecked_transaction()?)
    } else {
        None
    };

    let mut entries = vec![CompactSessionFacts::default(); n];
    let mut interner = ModelInterner::default();
    let narrow_scope = allowed_count <= 256;

    if narrow_scope {
        // Batch narrow-scope reads in chunks of 100 sessions (<= 302 bind params,
        // well below SQLite's 999-parameter floor) while caching only full chunks
        // so remainder sizes do not evict other statements from the LRU cache.
        for chunk in narrow_indices.chunks(NARROW_BATCH_SIZE) {
            let placeholders = triple_values_placeholders(chunk.len());
            let sql = format!(
                "SELECT source_node_id,agent_name,session_id,message_count,untimed_message_count,\
                 input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,cache_create_tokens,\
                 untimed_input_tokens,untimed_output_tokens,untimed_reasoning_tokens,\
                 untimed_cache_read_tokens,untimed_cache_create_tokens,message_cost,untimed_message_cost \
                 FROM session_cost_summary WHERE (source_node_id,agent_name,session_id) IN (VALUES {placeholders})"
            );
            with_batch_stmt(connection, &sql, chunk.len() == NARROW_BATCH_SIZE, |stmt| {
                let params = chunk.iter().flat_map(|&idx| {
                    let r = &tree.sessions[idx].reference;
                    [
                        r.source_node_id.as_str(),
                        r.agent_name.as_str(),
                        r.session_id.as_str(),
                    ]
                });
                let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
                let mut last_idx: Option<usize> = None;
                while let Some(r) = rows.next()? {
                    let node = r.get_ref(0)?.as_str().unwrap_or("");
                    let agent = r.get_ref(1)?.as_str().unwrap_or("");
                    let sid = r.get_ref(2)?.as_str().unwrap_or("");
                    if let Some(idx) = tree.lookup_ref_cached(&mut last_idx, node, agent, sid)
                        && scope_flags[idx] != 0
                    {
                        entries[idx].summary = Some(read_compact_summary_from(r, 3)?);
                    }
                }
                Ok(())
            })?;
        }

        if include_model_costs {
            let need_fallback: Vec<usize> = narrow_indices
                .iter()
                .copied()
                .filter(|&idx| {
                    let total_cost = tree.sessions[idx].stats.total_cost.max(0.0);
                    needs_fallback_model_costs_compact(
                        entries[idx].summary.as_ref(),
                        total_cost,
                        scope_flags[idx] == 2,
                    )
                })
                .collect();
            for chunk in need_fallback.chunks(NARROW_BATCH_SIZE) {
                let placeholders = triple_values_placeholders(chunk.len());
                let sql = format!(
                    "SELECT source_node_id,agent_name,session_id,model,cost,cost_recorded \
                     FROM session_model_cost WHERE (source_node_id,agent_name,session_id) IN (VALUES {placeholders})"
                );
                with_batch_stmt(connection, &sql, chunk.len() == NARROW_BATCH_SIZE, |stmt| {
                    let params = chunk.iter().flat_map(|&idx| {
                        let r = &tree.sessions[idx].reference;
                        [
                            r.source_node_id.as_str(),
                            r.agent_name.as_str(),
                            r.session_id.as_str(),
                        ]
                    });
                    let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
                    let mut last_idx: Option<usize> = None;
                    while let Some(r) = rows.next()? {
                        let node = r.get_ref(0)?.as_str().unwrap_or("");
                        let agent = r.get_ref(1)?.as_str().unwrap_or("");
                        let sid = r.get_ref(2)?.as_str().unwrap_or("");
                        if let Some(idx) = tree.lookup_ref_cached(&mut last_idx, node, agent, sid)
                            && let Some(summary) = entries[idx].summary.as_mut()
                        {
                            summary.model_costs.push(SessionModelCostFact {
                                model: r.get(3)?,
                                cost: r.get(4)?,
                                cost_recorded: r.get(5)?,
                            });
                        }
                    }
                    Ok(())
                })?;
            }
        }

        let bucket_select = if include_model_costs {
            "SELECT bucket_start,source_node_id,agent_name,session_id,model,cost_source,\
             message_count,input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,\
             cache_create_tokens,cost FROM session_usage_bucket WHERE (source_node_id,agent_name,session_id) IN (VALUES "
        } else {
            "SELECT bucket_start,source_node_id,agent_name,session_id,cost_source,\
             message_count,input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,\
             cache_create_tokens,cost FROM session_usage_bucket WHERE (source_node_id,agent_name,session_id) IN (VALUES "
        };
        let mut bparams: Vec<ValueRef<'_>> = Vec::with_capacity(
            narrow_indices.len().min(NARROW_BATCH_SIZE) * 3
                + usize::from(from.is_some())
                + usize::from(to.is_some()),
        );
        for chunk in narrow_indices.chunks(NARROW_BATCH_SIZE) {
            let placeholders = triple_values_placeholders(chunk.len());
            let mut bucket_sql =
                String::with_capacity(bucket_select.len() + placeholders.len() + 48);
            bucket_sql.push_str(bucket_select);
            bucket_sql.push_str(&placeholders);
            bucket_sql.push(')');
            if from.is_some() {
                bucket_sql.push_str(" AND bucket_start>=?");
            }
            if to.is_some() {
                bucket_sql.push_str(" AND bucket_start<=?");
            }
            bparams.clear();
            for &idx in chunk {
                let r = &tree.sessions[idx].reference;
                bparams.push(ValueRef::Text(r.source_node_id.as_bytes()));
                bparams.push(ValueRef::Text(r.agent_name.as_bytes()));
                bparams.push(ValueRef::Text(r.session_id.as_bytes()));
            }
            if let Some(f) = from {
                bparams.push(ValueRef::Real(f));
            }
            if let Some(t) = to {
                bparams.push(ValueRef::Real(t));
            }
            with_batch_stmt(
                connection,
                &bucket_sql,
                chunk.len() == NARROW_BATCH_SIZE,
                |stmt| {
                    let mut rows =
                        stmt.query(rusqlite::params_from_iter(bparams.iter().copied()))?;
                    let mut last_idx: Option<usize> = None;
                    while let Some(r) = rows.next()? {
                        let node = r.get_ref(1)?.as_str().unwrap_or("");
                        let agent = r.get_ref(2)?.as_str().unwrap_or("");
                        let sid = r.get_ref(3)?.as_str().unwrap_or("");
                        let Some(idx) = tree.lookup_ref_cached(&mut last_idx, node, agent, sid)
                        else {
                            continue;
                        };
                        if scope_flags[idx] == 0 {
                            continue;
                        }
                        let (model_id, col) = if include_model_costs {
                            let m = r.get_ref(4)?.as_str().unwrap_or("");
                            (interner.intern(m), 5)
                        } else {
                            (NO_MODEL_ID, 4)
                        };
                        entries[idx].messages.push(CompactBucket {
                            time: r.get(0)?,
                            message_count: r.get::<_, i64>(col + 1)? as usize,
                            model_id,
                            input_tokens: r.get(col + 2)?,
                            output_tokens: r.get(col + 3)?,
                            reasoning_tokens: r.get(col + 4)?,
                            cache_read_tokens: r.get(col + 5)?,
                            cache_create_tokens: r.get(col + 6)?,
                            cost: r.get(col + 7)?,
                            cost_source: parse_cost_source(r.get_ref(col)?.as_str().unwrap_or("")),
                        });
                    }
                    Ok(())
                },
            )?;
        }
        for &idx in &narrow_indices {
            let messages = &mut entries[idx].messages;
            if !messages.is_sorted_by(|a, b| a.time <= b.time) {
                messages.sort_by(|a, b| a.time.total_cmp(&b.time));
            }
        }
    } else if from.is_some() {
        let mut bucket_sql = String::from(if include_model_costs {
            "SELECT bucket_start,source_node_id,agent_name,session_id,model,cost_source,\
             message_count,input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,\
             cache_create_tokens,cost FROM session_usage_bucket WHERE bucket_start>=?"
        } else {
            "SELECT bucket_start,source_node_id,agent_name,session_id,cost_source,\
             message_count,input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,\
             cache_create_tokens,cost FROM session_usage_bucket WHERE bucket_start>=?"
        });
        let mut bparams: Vec<Value> = vec![Value::Real(from.unwrap())];
        if let Some(t) = to {
            bucket_sql.push_str(" AND bucket_start<=?");
            bparams.push(Value::Real(t));
        }
        let mut touched = vec![false; n];
        let mut active_indices: Vec<usize> = Vec::with_capacity(allowed_count.min(1024));
        {
            let mut buckets = connection.prepare_cached(&bucket_sql)?;
            let mut rows = buckets.query(rusqlite::params_from_iter(bparams))?;
            let mut last_idx: Option<usize> = None;
            while let Some(r) = rows.next()? {
                let node = r.get_ref(1)?.as_str().unwrap_or("");
                let agent = r.get_ref(2)?.as_str().unwrap_or("");
                let sid = r.get_ref(3)?.as_str().unwrap_or("");
                let Some(idx) = tree.lookup_ref_cached(&mut last_idx, node, agent, sid) else {
                    continue;
                };
                if scope_flags[idx] == 0 {
                    continue;
                }
                if !touched[idx] {
                    touched[idx] = true;
                    active_indices.push(idx);
                }
                let (model_id, col) = if include_model_costs {
                    let m = r.get_ref(4)?.as_str().unwrap_or("");
                    (interner.intern(m), 5)
                } else {
                    (NO_MODEL_ID, 4)
                };
                entries[idx].messages.push(CompactBucket {
                    time: r.get(0)?,
                    message_count: r.get::<_, i64>(col + 1)? as usize,
                    model_id,
                    input_tokens: r.get(col + 2)?,
                    output_tokens: r.get(col + 3)?,
                    reasoning_tokens: r.get(col + 4)?,
                    cache_read_tokens: r.get(col + 5)?,
                    cache_create_tokens: r.get(col + 6)?,
                    cost: r.get(col + 7)?,
                    cost_source: parse_cost_source(r.get_ref(col)?.as_str().unwrap_or("")),
                });
            }
        }
        for (idx, &flag) in scope_flags.iter().enumerate() {
            if flag == 2 && !touched[idx] {
                touched[idx] = true;
                active_indices.push(idx);
            }
        }
        if active_indices.len() <= 512 {
            // Batched VALUES lookup avoids hundreds of individual SQLite query executions.
            for chunk in active_indices.chunks(100) {
                let mut placeholders = String::with_capacity(chunk.len() * 8);
                for (i, _) in chunk.iter().enumerate() {
                    if i > 0 {
                        placeholders.push(',');
                    }
                    placeholders.push_str("(?,?,?)");
                }
                let sql = format!(
                    "SELECT source_node_id,agent_name,session_id,message_count,untimed_message_count,\
                     input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,cache_create_tokens,\
                     untimed_input_tokens,untimed_output_tokens,untimed_reasoning_tokens,\
                     untimed_cache_read_tokens,untimed_cache_create_tokens,message_cost,untimed_message_cost \
                     FROM session_cost_summary WHERE (source_node_id,agent_name,session_id) IN (VALUES {placeholders})"
                );
                let mut stmt = connection.prepare_cached(&sql)?;
                let params = chunk.iter().flat_map(|&idx| {
                    let r = &tree.sessions[idx].reference;
                    [
                        r.source_node_id.as_str(),
                        r.agent_name.as_str(),
                        r.session_id.as_str(),
                    ]
                });
                let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
                let mut last_idx: Option<usize> = None;
                while let Some(r) = rows.next()? {
                    let node = r.get_ref(0)?.as_str().unwrap_or("");
                    let agent = r.get_ref(1)?.as_str().unwrap_or("");
                    let sid = r.get_ref(2)?.as_str().unwrap_or("");
                    if let Some(idx) = tree.lookup_ref_cached(&mut last_idx, node, agent, sid)
                        && scope_flags[idx] != 0
                    {
                        entries[idx].summary = Some(read_compact_summary_from(r, 3)?);
                    }
                }
            }
        } else {
            let mut summaries = connection.prepare_cached(
                "SELECT source_node_id,agent_name,session_id,message_count,untimed_message_count,\
                 input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,cache_create_tokens,\
                 untimed_input_tokens,untimed_output_tokens,untimed_reasoning_tokens,\
                 untimed_cache_read_tokens,untimed_cache_create_tokens,message_cost,untimed_message_cost \
                 FROM session_cost_summary",
            )?;
            let mut rows = summaries.query([])?;
            let mut last_idx: Option<usize> = None;
            while let Some(r) = rows.next()? {
                let node = r.get_ref(0)?.as_str().unwrap_or("");
                let agent = r.get_ref(1)?.as_str().unwrap_or("");
                let sid = r.get_ref(2)?.as_str().unwrap_or("");
                if let Some(idx) = tree.lookup_ref_cached(&mut last_idx, node, agent, sid)
                    && touched[idx]
                {
                    entries[idx].summary = Some(read_compact_summary_from(r, 3)?);
                }
            }
        }
        if include_model_costs {
            let mut model_stmt = connection.prepare_cached(
                "SELECT model,cost,cost_recorded FROM session_model_cost \
                 WHERE source_node_id=?1 AND agent_name=?2 AND session_id=?3",
            )?;
            for &idx in &active_indices {
                let s = tree.sessions[idx];
                let total_cost = s.stats.total_cost.max(0.0);
                let root_in_window = scope_flags[idx] == 2;
                if !needs_fallback_model_costs_compact(
                    entries[idx].summary.as_ref(),
                    total_cost,
                    root_in_window,
                ) {
                    continue;
                }
                if let Some(summary) = entries[idx].summary.as_mut() {
                    let mut rows = model_stmt.query(rusqlite::params![
                        s.reference.source_node_id.as_str(),
                        s.reference.agent_name.as_str(),
                        s.reference.session_id.as_str()
                    ])?;
                    while let Some(r) = rows.next()? {
                        summary.model_costs.push(SessionModelCostFact {
                            model: r.get(0)?,
                            cost: r.get(1)?,
                            cost_recorded: r.get(2)?,
                        });
                    }
                }
            }
        }
    } else {
        {
            let mut summaries = connection.prepare_cached(
                "SELECT source_node_id,agent_name,session_id,message_count,untimed_message_count,\
                 input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,cache_create_tokens,\
                 untimed_input_tokens,untimed_output_tokens,untimed_reasoning_tokens,\
                 untimed_cache_read_tokens,untimed_cache_create_tokens,message_cost,untimed_message_cost \
                 FROM session_cost_summary",
            )?;
            let mut rows = summaries.query([])?;
            let mut last_idx: Option<usize> = None;
            while let Some(r) = rows.next()? {
                let node = r.get_ref(0)?.as_str().unwrap_or("");
                let agent = r.get_ref(1)?.as_str().unwrap_or("");
                let sid = r.get_ref(2)?.as_str().unwrap_or("");
                if let Some(idx) = tree.lookup_ref_cached(&mut last_idx, node, agent, sid)
                    && scope_flags[idx] != 0
                {
                    entries[idx].summary = Some(read_compact_summary_from(r, 3)?);
                }
            }
        }
        if include_model_costs {
            let mut need_fallback: Vec<usize> = Vec::new();
            let mut need_mask = vec![false; n];
            for (idx, &flag) in scope_flags.iter().enumerate() {
                if flag == 0 {
                    continue;
                }
                let total_cost = tree.sessions[idx].stats.total_cost.max(0.0);
                if needs_fallback_model_costs_compact(
                    entries[idx].summary.as_ref(),
                    total_cost,
                    flag == 2,
                ) {
                    need_mask[idx] = true;
                    need_fallback.push(idx);
                }
            }
            if need_fallback.len() > 256 {
                let mut models = connection.prepare_cached(
                    "SELECT source_node_id,agent_name,session_id,model,cost,cost_recorded FROM session_model_cost",
                )?;
                let mut rows = models.query([])?;
                let mut last_idx: Option<usize> = None;
                while let Some(r) = rows.next()? {
                    let node = r.get_ref(0)?.as_str().unwrap_or("");
                    let agent = r.get_ref(1)?.as_str().unwrap_or("");
                    let sid = r.get_ref(2)?.as_str().unwrap_or("");
                    if let Some(idx) = tree.lookup_ref_cached(&mut last_idx, node, agent, sid)
                        && need_mask[idx]
                        && let Some(summary) = entries[idx].summary.as_mut()
                    {
                        summary.model_costs.push(SessionModelCostFact {
                            model: r.get(3)?,
                            cost: r.get(4)?,
                            cost_recorded: r.get(5)?,
                        });
                    }
                }
            } else if !need_fallback.is_empty() {
                let mut model_stmt = connection.prepare_cached(
                    "SELECT model,cost,cost_recorded FROM session_model_cost \
                     WHERE source_node_id=?1 AND agent_name=?2 AND session_id=?3",
                )?;
                for idx in need_fallback {
                    let s = tree.sessions[idx];
                    if let Some(summary) = entries[idx].summary.as_mut() {
                        let mut rows = model_stmt.query(rusqlite::params![
                            s.reference.source_node_id.as_str(),
                            s.reference.agent_name.as_str(),
                            s.reference.session_id.as_str()
                        ])?;
                        while let Some(r) = rows.next()? {
                            summary.model_costs.push(SessionModelCostFact {
                                model: r.get(0)?,
                                cost: r.get(1)?,
                                cost_recorded: r.get(2)?,
                            });
                        }
                    }
                }
            }
        }
        {
            let mut bucket_sql = String::from(if include_model_costs {
                "SELECT bucket_start,source_node_id,agent_name,session_id,model,cost_source,\
                 message_count,input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,\
                 cache_create_tokens,cost FROM session_usage_bucket"
            } else {
                "SELECT bucket_start,source_node_id,agent_name,session_id,cost_source,\
                 message_count,input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,\
                 cache_create_tokens,cost FROM session_usage_bucket"
            });
            let mut bparams: Vec<Value> = Vec::new();
            if let Some(t) = to {
                bucket_sql.push_str(" WHERE bucket_start<=?");
                bparams.push(Value::Real(t));
            }
            let mut buckets = connection.prepare_cached(&bucket_sql)?;
            let mut rows = buckets.query(rusqlite::params_from_iter(bparams))?;
            let mut last_idx: Option<usize> = None;
            while let Some(r) = rows.next()? {
                let node = r.get_ref(1)?.as_str().unwrap_or("");
                let agent = r.get_ref(2)?.as_str().unwrap_or("");
                let sid = r.get_ref(3)?.as_str().unwrap_or("");
                let Some(idx) = tree.lookup_ref_cached(&mut last_idx, node, agent, sid) else {
                    continue;
                };
                if scope_flags[idx] == 0 {
                    continue;
                }
                let (model_id, col) = if include_model_costs {
                    let m = r.get_ref(4)?.as_str().unwrap_or("");
                    (interner.intern(m), 5)
                } else {
                    (NO_MODEL_ID, 4)
                };
                entries[idx].messages.push(CompactBucket {
                    time: r.get(0)?,
                    message_count: r.get::<_, i64>(col + 1)? as usize,
                    model_id,
                    input_tokens: r.get(col + 2)?,
                    output_tokens: r.get(col + 3)?,
                    reasoning_tokens: r.get(col + 4)?,
                    cache_read_tokens: r.get(col + 5)?,
                    cache_create_tokens: r.get(col + 6)?,
                    cost: r.get(col + 7)?,
                    cost_source: parse_cost_source(r.get_ref(col)?.as_str().unwrap_or("")),
                });
            }
        }
    }
    if let Some(transaction) = transaction {
        transaction.commit()?;
    }
    Ok(CompactCostFacts {
        models: interner.models,
        sessions: entries,
        has_model_costs: include_model_costs,
    })
}

pub fn load_compact_all_cost_facts(
    connection: &Connection,
    heads: &[Arc<SessionHead>],
    tree_index: &crate::session_list::SessionTreeIndex,
) -> rusqlite::Result<CompactCostFacts> {
    let tree = tree_index.view(heads);
    load_compact_cost_facts_for_tree(
        connection,
        &tree,
        &DashboardScope::default(),
        None,
        None,
        true,
    )
}

fn nonnegative(row: &Row<'_>, name: &str) -> rusqlite::Result<f64> {
    Ok(row.get::<_, Option<f64>>(name)?.unwrap_or(0.0).max(0.0))
}
fn reference(row: &Row<'_>) -> rusqlite::Result<SessionReference> {
    Ok(SessionReference {
        source_node_id: row.get("source_node_id")?,
        agent_name: row.get("agent_name")?,
        session_id: row.get("session_id")?,
    })
}

pub fn load_cost_facts(
    connection: &Connection,
    from: Option<f64>,
    to: Option<f64>,
    include_model_costs: bool,
) -> rusqlite::Result<DashboardCostFacts> {
    read_cost_facts(connection, from, to, include_model_costs, None)
}

pub fn load_scoped_cost_facts(
    connection: &Connection,
    sessions: &[SessionHead],
    scope: &DashboardScope,
    from: Option<f64>,
    to: Option<f64>,
    include_model_costs: bool,
) -> rusqlite::Result<DashboardCostFacts> {
    let references = if scope.is_unfiltered() {
        encode_references(sessions.iter().map(|session| &session.reference))
    } else {
        let tree = SessionTree::new(sessions);
        encode_references(
            tree.entries
                .iter()
                .filter(|&&entry| scope.matches(tree.sessions[entry]))
                .flat_map(|&entry| tree.descendants(entry))
                .map(|index| &tree.sessions[index].reference),
        )
    };
    read_cost_facts(connection, from, to, include_model_costs, Some(references))
}

#[derive(Default)]
struct BucketTokenFlags {
    has_without_reasoning: bool,
    has_with_reasoning: bool,
}

#[derive(Clone)]
struct ModelSessionNode {
    parent_reference: Option<SessionReference>,
    project_kind: String,
    project_key: String,
    time_updated: f64,
}

#[derive(Default)]
struct ModelRootResolver {
    nodes: HashMap<SessionReference, Option<ModelSessionNode>>,
    terminates: HashMap<SessionReference, bool>,
    root_of: HashMap<SessionReference, SessionReference>,
}

impl ModelRootResolver {
    fn insert_node(&mut self, reference: SessionReference, node: ModelSessionNode) {
        self.nodes.insert(reference, Some(node));
    }

    fn load_node(
        &mut self,
        connection: &Connection,
        query_scope_where: &str,
        query_scope_params: &[Value],
        reference: &SessionReference,
    ) -> rusqlite::Result<Option<ModelSessionNode>> {
        if let Some(cached) = self.nodes.get(reference) {
            return Ok(cached.clone());
        }
        let sql = format!(
            "SELECT s.parent_agent_name,s.parent_session_id,s.project_identity_kind,s.project_identity_key,s.time_updated \
             FROM sessions s \
             WHERE s.source_node_id=? AND s.agent_name=? AND s.session_id=? AND s.publication_id IS NULL {query_scope_where}"
        );
        let mut stmt = connection.prepare_cached(&sql)?;
        let mut params = Vec::with_capacity(3 + query_scope_params.len());
        params.push(Value::Text(reference.source_node_id.clone()));
        params.push(Value::Text(reference.agent_name.clone()));
        params.push(Value::Text(reference.session_id.clone()));
        params.extend(query_scope_params.iter().cloned());
        let node = stmt
            .query_row(rusqlite::params_from_iter(params), |row| {
                let parent_agent: Option<String> = row.get(0)?;
                let parent_id: Option<String> = row.get(1)?;
                Ok(ModelSessionNode {
                    parent_reference: parent_agent.zip(parent_id).map(
                        |(agent_name, session_id)| SessionReference {
                            source_node_id: reference.source_node_id.clone(),
                            agent_name,
                            session_id,
                        },
                    ),
                    project_kind: row.get(2)?,
                    project_key: row.get(3)?,
                    time_updated: row.get::<_, Option<f64>>(4)?.unwrap_or_default(),
                })
            })
            .optional()?;
        self.nodes.insert(reference.clone(), node.clone());
        Ok(node)
    }

    fn resolve_root(
        &mut self,
        connection: &Connection,
        query_scope_where: &str,
        query_scope_params: &[Value],
        start: &SessionReference,
    ) -> rusqlite::Result<Option<(SessionReference, ModelSessionNode)>> {
        let mut path: Vec<SessionReference> = Vec::new();
        let mut seen: HashSet<SessionReference> = HashSet::new();
        let mut current = start.clone();
        let resolved: Option<SessionReference>;
        let mut valid = true;
        loop {
            if let Some(&term) = self.terminates.get(&current) {
                valid = term;
                resolved = if term {
                    self.root_of.get(&current).cloned()
                } else {
                    None
                };
                break;
            }
            if !seen.insert(current.clone()) {
                valid = false;
                resolved = None;
                break;
            }
            let Some(node) =
                self.load_node(connection, query_scope_where, query_scope_params, &current)?
            else {
                resolved = path.last().cloned();
                break;
            };
            path.push(current.clone());
            match node.parent_reference {
                Some(parent) => current = parent,
                None => {
                    resolved = Some(current);
                    break;
                }
            }
        }
        for node_ref in &path {
            self.terminates.insert(node_ref.clone(), valid);
            let root_ref = if valid {
                resolved.clone().unwrap_or_else(|| node_ref.clone())
            } else {
                node_ref.clone()
            };
            self.root_of.insert(node_ref.clone(), root_ref);
        }
        let root_ref = if valid {
            resolved.unwrap_or_else(|| start.clone())
        } else {
            start.clone()
        };
        let root_node = self.nodes.get(&root_ref).and_then(|n| n.clone());
        Ok(root_node.map(|node| (root_ref, node)))
    }
}

fn read_session_and_summary_tokens(
    row: &Row<'_>,
    session_offset: usize,
    summary_present_offset: usize,
) -> rusqlite::Result<(
    attribution::SessionTokenTotals,
    Option<attribution::SummaryTokenTotals>,
)> {
    let session_tokens = attribution::SessionTokenTotals {
        input_tokens: row.get(session_offset)?,
        output_tokens: row.get(session_offset + 1)?,
        total_tokens: row.get(session_offset + 2)?,
        cache_read_tokens: row.get(session_offset + 3)?,
        cache_create_tokens: row.get(session_offset + 4)?,
    };
    let summary_present: Option<String> = row.get(summary_present_offset)?;
    let summary_tokens = if summary_present.is_some() {
        let base = summary_present_offset + 1;
        Some(attribution::SummaryTokenTotals {
            input_tokens: nonnegative_idx(row, base)?,
            output_tokens: nonnegative_idx(row, base + 1)?,
            reasoning_tokens: nonnegative_idx(row, base + 2)?,
            cache_read_tokens: nonnegative_idx(row, base + 3)?,
            cache_create_tokens: nonnegative_idx(row, base + 4)?,
            untimed_input_tokens: nonnegative_idx(row, base + 5)?,
            untimed_output_tokens: nonnegative_idx(row, base + 6)?,
            untimed_reasoning_tokens: nonnegative_idx(row, base + 7)?,
            untimed_cache_read_tokens: nonnegative_idx(row, base + 8)?,
            untimed_cache_create_tokens: nonnegative_idx(row, base + 9)?,
        })
    } else {
        None
    };
    Ok((session_tokens, summary_tokens))
}

fn read_model_session_node(
    row: &Row<'_>,
    source_node_id: &str,
    offset: usize,
) -> rusqlite::Result<ModelSessionNode> {
    let parent_agent: Option<String> = row.get(offset)?;
    let parent_id: Option<String> = row.get(offset + 1)?;
    Ok(ModelSessionNode {
        parent_reference: parent_agent.zip(parent_id).map(|(agent_name, session_id)| {
            SessionReference {
                source_node_id: source_node_id.to_owned(),
                agent_name,
                session_id,
            }
        }),
        project_kind: row.get(offset + 2)?,
        project_key: row.get(offset + 3)?,
        time_updated: row.get::<_, Option<f64>>(offset + 4)?.unwrap_or_default(),
    })
}

pub(crate) const MODEL_BUCKET_QUERY_FROM_TO: &str = "SELECT source_node_id,agent_name,session_id,input_tokens,output_tokens,reasoning_tokens \
     FROM session_usage_bucket \
     WHERE model=? AND model<>'' AND bucket_start>=? AND bucket_start<=? \
       AND (input_tokens+output_tokens+reasoning_tokens)>0";

pub(crate) const MODEL_BUCKET_QUERY_TO_ONLY: &str = "SELECT source_node_id,agent_name,session_id,input_tokens,output_tokens,reasoning_tokens \
     FROM session_usage_bucket \
     WHERE model=? AND model<>'' AND bucket_start<=? \
       AND (input_tokens+output_tokens+reasoning_tokens)>0";

pub(crate) fn model_entry_refs(
    connection: &Connection,
    query_scope_where: &str,
    query_scope_params: &[Value],
    scope: &DashboardScope,
    model: &str,
    from: Option<f64>,
    to: Option<f64>,
) -> rusqlite::Result<Vec<SessionReference>> {
    let to = to.unwrap_or_else(|| chrono::Utc::now().timestamp_millis() as f64);
    if let Some(from) = from
        && from > to
    {
        return Ok(Vec::new());
    }
    let transaction = if connection.is_autocommit() {
        Some(connection.unchecked_transaction()?)
    } else {
        None
    };

    // Path A: scan only model-matching usage buckets via covering index idx_session_usage_bucket_model.
    let mut bucket_candidates: HashMap<SessionReference, BucketTokenFlags> = HashMap::new();
    {
        let (sql, params) = if let Some(from) = from {
            (
                MODEL_BUCKET_QUERY_FROM_TO,
                vec![
                    Value::Text(model.to_owned()),
                    Value::Real(from),
                    Value::Real(to),
                ],
            )
        } else {
            (
                MODEL_BUCKET_QUERY_TO_ONLY,
                vec![Value::Text(model.to_owned()), Value::Real(to)],
            )
        };
        let mut stmt = connection.prepare_cached(sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
        while let Some(row) = rows.next()? {
            let reference = SessionReference {
                source_node_id: row.get(0)?,
                agent_name: row.get(1)?,
                session_id: row.get(2)?,
            };
            let input: f64 = row.get(3)?;
            let output: f64 = row.get(4)?;
            let reasoning: f64 = row.get(5)?;
            let flags = bucket_candidates.entry(reference).or_default();
            if input + output > 0.0 {
                flags.has_without_reasoning = true;
            }
            if input + output + reasoning > 0.0 {
                flags.has_with_reasoning = true;
            }
        }
    }

    let mut resolver = ModelRootResolver::default();
    let mut matched_bucket_candidates: Vec<SessionReference> = Vec::new();
    if !bucket_candidates.is_empty() {
        let candidate_refs: Vec<SessionReference> = bucket_candidates.keys().cloned().collect();
        for chunk in candidate_refs.chunks(NARROW_BATCH_SIZE) {
            let placeholders = triple_values_placeholders(chunk.len());
            let sql = format!(
                "SELECT s.source_node_id,s.agent_name,s.session_id,\
                        s.parent_agent_name,s.parent_session_id,s.project_identity_kind,s.project_identity_key,s.time_updated,\
                        s.total_input_tokens,s.total_output_tokens,s.total_tokens,s.total_cache_read_tokens,s.total_cache_create_tokens,\
                        c.session_id,\
                        c.input_tokens,c.output_tokens,c.reasoning_tokens,c.cache_read_tokens,c.cache_create_tokens,\
                        c.untimed_input_tokens,c.untimed_output_tokens,c.untimed_reasoning_tokens,c.untimed_cache_read_tokens,c.untimed_cache_create_tokens \
                 FROM sessions s \
                 LEFT JOIN session_cost_summary c \
                   ON c.source_node_id=s.source_node_id AND c.agent_name=s.agent_name AND c.session_id=s.session_id \
                 WHERE s.publication_id IS NULL {query_scope_where} \
                   AND (s.source_node_id,s.agent_name,s.session_id) IN (VALUES {placeholders})"
            );
            with_batch_stmt(connection, &sql, chunk.len() == NARROW_BATCH_SIZE, |stmt| {
                let mut params = Vec::with_capacity(query_scope_params.len() + chunk.len() * 3);
                params.extend(query_scope_params.iter().cloned());
                for r in chunk {
                    params.push(Value::Text(r.source_node_id.clone()));
                    params.push(Value::Text(r.agent_name.clone()));
                    params.push(Value::Text(r.session_id.clone()));
                }
                let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
                while let Some(row) = rows.next()? {
                    let source_node_id: String = row.get(0)?;
                    let reference = SessionReference {
                        source_node_id: source_node_id.clone(),
                        agent_name: row.get(1)?,
                        session_id: row.get(2)?,
                    };
                    let node = read_model_session_node(row, &source_node_id, 3)?;
                    resolver.insert_node(reference.clone(), node);
                    let (session_tokens, summary_tokens) =
                        read_session_and_summary_tokens(row, 8, 13)?;
                    if let Some(includes_reasoning) =
                        attribution::reconcile_tokens(session_tokens, summary_tokens)
                        && let Some(flags) = bucket_candidates.get(&reference)
                    {
                        let positive = if includes_reasoning {
                            flags.has_with_reasoning
                        } else {
                            flags.has_without_reasoning
                        };
                        if positive {
                            matched_bucket_candidates.push(reference);
                        }
                    }
                }
                Ok(())
            })?;
        }
    }

    // Path B: unreconciled fallback candidates using sessions.model_usage_json.
    let mut matched_fallback_candidates: Vec<SessionReference> = Vec::new();
    {
        let sql = format!(
            "SELECT s.source_node_id,s.agent_name,s.session_id,\
                    s.parent_agent_name,s.parent_session_id,s.project_identity_kind,s.project_identity_key,s.time_updated,\
                    s.total_input_tokens,s.total_output_tokens,s.total_tokens,s.total_cache_read_tokens,s.total_cache_create_tokens,\
                    s.model_usage_json,\
                    c.session_id,\
                    c.input_tokens,c.output_tokens,c.reasoning_tokens,c.cache_read_tokens,c.cache_create_tokens,\
                    c.untimed_input_tokens,c.untimed_output_tokens,c.untimed_reasoning_tokens,c.untimed_cache_read_tokens,c.untimed_cache_create_tokens \
             FROM sessions s \
             LEFT JOIN session_cost_summary c \
               ON c.source_node_id=s.source_node_id AND c.agent_name=s.agent_name AND c.session_id=s.session_id \
             WHERE s.publication_id IS NULL \
               AND s.model_usage_json IS NOT NULL \
               {query_scope_where} \
               AND (\
                 c.session_id IS NULL \
                 OR c.untimed_input_tokens>0 \
                 OR c.untimed_output_tokens>0 \
                 OR c.untimed_reasoning_tokens>0 \
                 OR c.untimed_cache_read_tokens>0 \
                 OR c.untimed_cache_create_tokens>0 \
                 OR MAX(c.input_tokens,0)<>MAX(s.total_input_tokens,0) \
                 OR (MAX(c.output_tokens,0)<>MAX(s.total_output_tokens,0) AND MAX(c.output_tokens,0)+MAX(c.reasoning_tokens,0)<>MAX(s.total_output_tokens,0)) \
                 OR MAX(c.cache_read_tokens,0)<>MAX(COALESCE(s.total_cache_read_tokens,0),0) \
                 OR MAX(c.cache_create_tokens,0)<>MAX(COALESCE(s.total_cache_create_tokens,0),0) \
                 OR MAX(c.input_tokens,0)+MAX(s.total_output_tokens,0)<>MAX(COALESCE(s.total_tokens,MAX(s.total_input_tokens,0)+MAX(s.total_output_tokens,0)),0)\
               )"
        );
        let mut stmt = connection.prepare_cached(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(query_scope_params.iter()))?;
        while let Some(row) = rows.next()? {
            let (session_tokens, summary_tokens) = read_session_and_summary_tokens(row, 8, 14)?;
            if attribution::reconcile_tokens(session_tokens, summary_tokens).is_some() {
                continue;
            }
            let raw_usage: String = row.get(13)?;
            let Ok(model_usage) = serde_json::from_str::<BTreeMap<String, f64>>(&raw_usage) else {
                continue;
            };
            let (_, _, tokens, _, _) = session_tokens.normalized();
            if model_usage.values().sum::<f64>() <= tokens
                && model_usage.get(model).is_some_and(|value| *value > 0.0)
            {
                let source_node_id: String = row.get(0)?;
                let reference = SessionReference {
                    source_node_id: source_node_id.clone(),
                    agent_name: row.get(1)?,
                    session_id: row.get(2)?,
                };
                let node = read_model_session_node(row, &source_node_id, 3)?;
                resolver.insert_node(reference.clone(), node);
                matched_fallback_candidates.push(reference);
            }
        }
    }

    // Roll up matched candidates to root entry sessions and apply DashboardScope + fallback window.
    let mut matched_entries: HashSet<SessionReference> = HashSet::new();
    for candidate in matched_bucket_candidates {
        if let Some((root_ref, root_node)) = resolver.resolve_root(
            connection,
            query_scope_where,
            query_scope_params,
            &candidate,
        )? && scope.matches_fields(
            &root_ref.agent_name,
            &root_node.project_kind,
            &root_node.project_key,
        ) {
            matched_entries.insert(root_ref);
        }
    }
    for candidate in matched_fallback_candidates {
        if let Some((root_ref, root_node)) = resolver.resolve_root(
            connection,
            query_scope_where,
            query_scope_params,
            &candidate,
        )? && scope.matches_fields(
            &root_ref.agent_name,
            &root_node.project_kind,
            &root_node.project_key,
        ) && in_window(root_node.time_updated, from, Some(to))
        {
            matched_entries.insert(root_ref);
        }
    }

    if let Some(transaction) = transaction {
        transaction.commit()?;
    }
    Ok(matched_entries.into_iter().collect())
}

pub(crate) fn encode_references<'a>(
    references: impl Iterator<Item = &'a SessionReference>,
) -> String {
    let references: Vec<_> = references
        .map(|r| (&r.source_node_id, &r.agent_name, &r.session_id))
        .collect();
    serde_json::to_string(&references).expect("serializable session references")
}

pub(crate) fn reference_condition(alias: &str) -> String {
    format!(
        "({alias}.source_node_id,{alias}.agent_name,{alias}.session_id) IN (SELECT json_extract(value,'$[0]'),json_extract(value,'$[1]'),json_extract(value,'$[2]') FROM json_each(?))"
    )
}

fn read_cost_facts(
    connection: &Connection,
    from: Option<f64>,
    to: Option<f64>,
    include_model_costs: bool,
    references: Option<String>,
) -> rusqlite::Result<DashboardCostFacts> {
    let transaction = if connection.is_autocommit() {
        Some(connection.unchecked_transaction()?)
    } else {
        None
    };
    let scope = references
        .as_ref()
        .map(|_| format!("WHERE {}", reference_condition("c")))
        .unwrap_or_default();
    let mut summaries=connection.prepare(&format!("SELECT c.* FROM session_cost_summary c JOIN sessions s ON s.source_node_id=c.source_node_id AND s.agent_name=c.agent_name AND s.session_id=c.session_id AND s.publication_id IS NULL {scope} ORDER BY c.agent_name,c.session_id"))?;
    let mut sessions = summaries
        .query_map(rusqlite::params_from_iter(references.iter()), |r| {
            Ok(SessionCostSummary {
                reference: reference(r)?,
                message_count: nonnegative(r, "message_count")? as usize,
                untimed_message_count: nonnegative(r, "untimed_message_count")? as usize,
                input_tokens: nonnegative(r, "input_tokens")?,
                output_tokens: nonnegative(r, "output_tokens")?,
                reasoning_tokens: nonnegative(r, "reasoning_tokens")?,
                cache_read_tokens: nonnegative(r, "cache_read_tokens")?,
                cache_create_tokens: nonnegative(r, "cache_create_tokens")?,
                untimed_input_tokens: nonnegative(r, "untimed_input_tokens")?,
                untimed_output_tokens: nonnegative(r, "untimed_output_tokens")?,
                untimed_reasoning_tokens: nonnegative(r, "untimed_reasoning_tokens")?,
                untimed_cache_read_tokens: nonnegative(r, "untimed_cache_read_tokens")?,
                untimed_cache_create_tokens: nonnegative(r, "untimed_cache_create_tokens")?,
                message_cost: r.get("message_cost")?,
                untimed_message_cost: r.get("untimed_message_cost")?,
                model_costs: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(summaries);
    if include_model_costs {
        let by_reference: HashMap<_, _> = sessions
            .iter()
            .enumerate()
            .map(|(i, s)| (s.reference.clone(), i))
            .collect();
        let scope = references
            .as_ref()
            .map(|_| format!("WHERE {}", reference_condition("m")))
            .unwrap_or_default();
        let mut models=connection.prepare(&format!("SELECT m.* FROM session_model_cost m JOIN sessions s ON s.source_node_id=m.source_node_id AND s.agent_name=m.agent_name AND s.session_id=m.session_id AND s.publication_id IS NULL {scope} ORDER BY m.agent_name,m.session_id,m.model"))?;
        for row in models.query_map(rusqlite::params_from_iter(references.iter()), |r| {
            Ok((
                reference(r)?,
                SessionModelCostFact {
                    model: r.get("model")?,
                    cost: r.get("cost")?,
                    cost_recorded: r.get("cost_recorded")?,
                },
            ))
        })? {
            let (reference, model) = row?;
            if let Some(&index) = by_reference.get(&reference) {
                sessions[index].model_costs.push(model);
            }
        }
    }
    let mut conditions = Vec::new();
    let mut values = Vec::new();
    if let Some(references) = references {
        conditions.push(reference_condition("b"));
        values.push(Value::Text(references));
    }
    if let Some(from) = from {
        conditions.push("b.bucket_start >= ?".to_owned());
        values.push(Value::Real(from));
    }
    if let Some(to) = to {
        conditions.push("b.bucket_start <= ?".to_owned());
        values.push(Value::Real(to));
    }
    let filter = if conditions.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conditions.join(" AND "))
    };
    let mut query=connection.prepare(&format!("SELECT b.* FROM session_usage_bucket b JOIN sessions s ON s.source_node_id=b.source_node_id AND s.agent_name=b.agent_name AND s.session_id=b.session_id AND s.publication_id IS NULL {filter} ORDER BY b.bucket_start,b.source_node_id,b.agent_name,b.session_id,b.model,b.cost_source"))?;
    let messages = query
        .query_map(rusqlite::params_from_iter(values), |r| {
            let model: String = r.get("model")?;
            let source: String = r.get("cost_source")?;
            Ok(MessageCostFact {
                reference: reference(r)?,
                time: r.get("bucket_start")?,
                message_count: r.get::<_, i64>("message_count")? as usize,
                model: (!model.is_empty()).then_some(model),
                input_tokens: r.get("input_tokens")?,
                output_tokens: r.get("output_tokens")?,
                reasoning_tokens: r.get("reasoning_tokens")?,
                cache_read_tokens: r.get("cache_read_tokens")?,
                cache_create_tokens: r.get("cache_create_tokens")?,
                cost: r.get("cost")?,
                cost_source: match source.as_str() {
                    "recorded" => Some(CostSource::Recorded),
                    "estimated" => Some(CostSource::Estimated),
                    _ => None,
                },
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(query);
    if let Some(transaction) = transaction {
        transaction.commit()?;
    }
    Ok(DashboardCostFacts { messages, sessions })
}
