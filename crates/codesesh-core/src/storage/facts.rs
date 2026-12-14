use crate::model::{Message, MessagePart, MessageTokens, SessionHead, SessionReference};
use anyhow::Result;
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub fn content_hash(head: &SessionHead) -> Result<String> {
    let mut facts = Map::new();
    for (key, value) in [
        ("title", json!(head.title)),
        ("directory", json!(head.directory)),
        ("timeCreated", json!(head.time_created)),
        ("timeUpdated", json!(head.time_updated)),
        ("messageCount", json!(head.stats.message_count)),
        ("totalInputTokens", json!(head.stats.total_input_tokens)),
        ("totalOutputTokens", json!(head.stats.total_output_tokens)),
        (
            "totalCacheReadTokens",
            json!(head.stats.total_cache_read_tokens.unwrap_or_default()),
        ),
        (
            "totalCacheCreateTokens",
            json!(head.stats.total_cache_create_tokens.unwrap_or_default()),
        ),
        ("totalCost", json!(head.stats.total_cost)),
        (
            "costSource",
            json!(
                head.stats
                    .cost_source
                    .as_ref()
                    .map(|s| s.as_str())
                    .unwrap_or("")
            ),
        ),
        (
            "totalTokens",
            json!(head.stats.total_tokens.unwrap_or_default()),
        ),
        ("projectIdentityKind", json!(head.project_identity.kind)),
        ("projectIdentityKey", json!(head.project_identity.key)),
        (
            "projectDisplayName",
            json!(head.project_identity.display_name),
        ),
        (
            "projectIdentityResolverRevision",
            json!(
                head.project_identity_resolver_revision
                    .as_deref()
                    .unwrap_or("")
            ),
        ),
        (
            "projectIdentityInputSignature",
            json!(
                head.project_identity_input_signature
                    .as_deref()
                    .unwrap_or("")
            ),
        ),
    ] {
        facts.insert(key.into(), value);
    }
    Ok(super::json::stringify_value(&Value::Object(facts)))
}

#[derive(Default, Clone, Copy)]
struct KbnSum {
    sum: f64,
    comp: f64,
}

impl KbnSum {
    // Matches SQLite's Kahan-Babuska-Neumaier `SUM()` accumulation bit-for-bit.
    #[inline]
    fn add(&mut self, value: f64) {
        let t = self.sum + value;
        if self.sum.abs() >= value.abs() {
            self.comp += (self.sum - t) + value;
        } else {
            self.comp += (value - t) + self.sum;
        }
        self.sum = t;
    }

    #[inline]
    fn total(self) -> f64 {
        self.sum + self.comp
    }
}

#[derive(Default)]
struct ModelCost {
    cost: KbnSum,
    cost_recorded: KbnSum,
}

#[derive(Default)]
struct CostSummary {
    message_count: i64,
    untimed_message_count: i64,
    input_tokens: i64,
    output_tokens: i64,
    reasoning_tokens: i64,
    cache_read_tokens: i64,
    cache_create_tokens: i64,
    untimed_input_tokens: i64,
    untimed_output_tokens: i64,
    untimed_reasoning_tokens: i64,
    untimed_cache_read_tokens: i64,
    untimed_cache_create_tokens: i64,
    message_cost: KbnSum,
    untimed_message_cost: KbnSum,
}

#[derive(Default)]
struct UsageBucket {
    message_count: i64,
    input_tokens: i64,
    output_tokens: i64,
    reasoning_tokens: i64,
    cache_read_tokens: i64,
    cache_create_tokens: i64,
    cost: KbnSum,
}

#[derive(Default)]
struct SessionFacts {
    model_costs: BTreeMap<String, ModelCost>,
    summary: CostSummary,
    buckets: BTreeMap<(i64, String, &'static str), UsageBucket>,
}

#[inline]
fn non_negative_token(value: Option<f64>) -> i64 {
    match value {
        Some(v) if v.is_finite() && v > 0.0 => v as i64,
        _ => 0,
    }
}

impl SessionFacts {
    fn observe(
        &mut self,
        model: Option<&str>,
        cost: Option<f64>,
        cost_source: Option<&str>,
        time_created: Option<f64>,
        time_completed: Option<f64>,
        tokens: Option<&MessageTokens>,
    ) {
        let raw_cost = match cost {
            Some(c) if c.is_finite() => c,
            _ => 0.0,
        };
        if let Some(model) = model
            && !model.is_empty()
        {
            let entry = if let Some(entry) = self.model_costs.get_mut(model) {
                entry
            } else {
                self.model_costs.entry(model.to_owned()).or_default()
            };
            entry.cost.add(raw_cost);
            if cost_source == Some("recorded") {
                entry.cost_recorded.add(raw_cost);
            }
        }

        let (input, output, reasoning, cache_read, cache_create) = match tokens {
            Some(t) => (
                non_negative_token(t.input),
                non_negative_token(t.output),
                non_negative_token(t.reasoning),
                non_negative_token(t.cache_read),
                non_negative_token(t.cache_create),
            ),
            None => (0, 0, 0, 0, 0),
        };
        let positive_cost = if raw_cost > 0.0 { raw_cost } else { 0.0 };

        let completed = time_completed.filter(|t| t.is_finite() && *t > 0.0);
        let created = time_created.filter(|t| t.is_finite() && *t > 0.0);
        let effective_time = completed.or(created);
        let untimed = effective_time.is_none();

        let s = &mut self.summary;
        s.message_count += 1;
        s.input_tokens += input;
        s.output_tokens += output;
        s.reasoning_tokens += reasoning;
        s.cache_read_tokens += cache_read;
        s.cache_create_tokens += cache_create;
        s.message_cost.add(positive_cost);
        if untimed {
            s.untimed_message_count += 1;
            s.untimed_input_tokens += input;
            s.untimed_output_tokens += output;
            s.untimed_reasoning_tokens += reasoning;
            s.untimed_cache_read_tokens += cache_read;
            s.untimed_cache_create_tokens += cache_create;
            s.untimed_message_cost.add(positive_cost);
        }

        if let Some(t) = effective_time {
            // Every current UTC offset is a multiple of 15 minutes, so day-aligned windows never split a bucket.
            let bucket_start = ((t.trunc() as i64) / 900_000) * 900_000;
            let bucket_model = model.unwrap_or("");
            let bucket_source = match cost_source {
                Some("recorded") => "recorded",
                Some("estimated") => "estimated",
                _ => "",
            };
            let entry = self
                .buckets
                .entry((bucket_start, bucket_model.to_owned(), bucket_source))
                .or_default();
            entry.message_count += 1;
            entry.input_tokens += input;
            entry.output_tokens += output;
            entry.reasoning_tokens += reasoning;
            entry.cache_read_tokens += cache_read;
            entry.cache_create_tokens += cache_create;
            entry.cost.add(positive_cost);
        }
    }

    fn from_messages(messages: &[Message]) -> Self {
        let mut facts = Self::default();
        for message in messages {
            facts.observe(
                message.model.as_deref(),
                message.cost,
                message.cost_source.as_ref().map(|s| s.as_str()),
                Some(message.time_created),
                message.time_completed,
                message.tokens.as_ref(),
            );
        }
        facts
    }

    fn write_replace(&self, connection: &Connection, reference: &SessionReference) -> Result<()> {
        if !self.model_costs.is_empty() {
            let mut stmt = connection.prepare_cached(
                "INSERT INTO session_model_cost(source_node_id,agent_name,session_id,model,cost,cost_recorded) VALUES(?,?,?,?,?,?)",
            )?;
            for (model, cost) in &self.model_costs {
                stmt.execute(params![
                    reference.source_node_id,
                    reference.agent_name,
                    reference.session_id,
                    model,
                    cost.cost.total(),
                    cost.cost_recorded.total(),
                ])?;
            }
        }
        if self.summary.message_count > 0 {
            let s = &self.summary;
            connection
                .prepare_cached(
                    "INSERT INTO session_cost_summary(\
                     source_node_id,agent_name,session_id,\
                     message_count,untimed_message_count,\
                     input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,cache_create_tokens,\
                     untimed_input_tokens,untimed_output_tokens,untimed_reasoning_tokens,untimed_cache_read_tokens,untimed_cache_create_tokens,\
                     message_cost,untimed_message_cost\
                     ) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
                )?
                .execute(params![
                    reference.source_node_id,
                    reference.agent_name,
                    reference.session_id,
                    s.message_count,
                    s.untimed_message_count,
                    s.input_tokens,
                    s.output_tokens,
                    s.reasoning_tokens,
                    s.cache_read_tokens,
                    s.cache_create_tokens,
                    s.untimed_input_tokens,
                    s.untimed_output_tokens,
                    s.untimed_reasoning_tokens,
                    s.untimed_cache_read_tokens,
                    s.untimed_cache_create_tokens,
                    s.message_cost.total(),
                    s.untimed_message_cost.total(),
                ])?;
        }
        if !self.buckets.is_empty() {
            let mut stmt = connection.prepare_cached(
                "INSERT INTO session_usage_bucket(\
                 bucket_start,source_node_id,agent_name,session_id,model,cost_source,\
                 message_count,input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,cache_create_tokens,cost\
                 ) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)",
            )?;
            for ((bucket_start, model, cost_source), bucket) in &self.buckets {
                stmt.execute(params![
                    bucket_start,
                    reference.source_node_id,
                    reference.agent_name,
                    reference.session_id,
                    model,
                    cost_source,
                    bucket.message_count,
                    bucket.input_tokens,
                    bucket.output_tokens,
                    bucket.reasoning_tokens,
                    bucket.cache_read_tokens,
                    bucket.cache_create_tokens,
                    bucket.cost.total(),
                ])?;
            }
        }
        Ok(())
    }

    fn write_append(&self, connection: &Connection, reference: &SessionReference) -> Result<()> {
        if !self.model_costs.is_empty() {
            let mut stmt = connection.prepare_cached(
                "INSERT INTO session_model_cost(source_node_id,agent_name,session_id,model,cost,cost_recorded) \
                 VALUES(?,?,?,?,?,?) \
                 ON CONFLICT(source_node_id,agent_name,session_id,model) DO UPDATE SET \
                 cost=session_model_cost.cost+excluded.cost,\
                 cost_recorded=session_model_cost.cost_recorded+excluded.cost_recorded",
            )?;
            for (model, cost) in &self.model_costs {
                stmt.execute(params![
                    reference.source_node_id,
                    reference.agent_name,
                    reference.session_id,
                    model,
                    cost.cost.total(),
                    cost.cost_recorded.total(),
                ])?;
            }
        }
        if self.summary.message_count > 0 {
            let s = &self.summary;
            connection
                .prepare_cached(
                    "INSERT INTO session_cost_summary(\
                     source_node_id,agent_name,session_id,\
                     message_count,untimed_message_count,\
                     input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,cache_create_tokens,\
                     untimed_input_tokens,untimed_output_tokens,untimed_reasoning_tokens,untimed_cache_read_tokens,untimed_cache_create_tokens,\
                     message_cost,untimed_message_cost\
                     ) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) \
                     ON CONFLICT(source_node_id,agent_name,session_id) DO UPDATE SET \
                     message_count=session_cost_summary.message_count+excluded.message_count,\
                     untimed_message_count=session_cost_summary.untimed_message_count+excluded.untimed_message_count,\
                     input_tokens=session_cost_summary.input_tokens+excluded.input_tokens,\
                     output_tokens=session_cost_summary.output_tokens+excluded.output_tokens,\
                     reasoning_tokens=session_cost_summary.reasoning_tokens+excluded.reasoning_tokens,\
                     cache_read_tokens=session_cost_summary.cache_read_tokens+excluded.cache_read_tokens,\
                     cache_create_tokens=session_cost_summary.cache_create_tokens+excluded.cache_create_tokens,\
                     untimed_input_tokens=session_cost_summary.untimed_input_tokens+excluded.untimed_input_tokens,\
                     untimed_output_tokens=session_cost_summary.untimed_output_tokens+excluded.untimed_output_tokens,\
                     untimed_reasoning_tokens=session_cost_summary.untimed_reasoning_tokens+excluded.untimed_reasoning_tokens,\
                     untimed_cache_read_tokens=session_cost_summary.untimed_cache_read_tokens+excluded.untimed_cache_read_tokens,\
                     untimed_cache_create_tokens=session_cost_summary.untimed_cache_create_tokens+excluded.untimed_cache_create_tokens,\
                     message_cost=session_cost_summary.message_cost+excluded.message_cost,\
                     untimed_message_cost=session_cost_summary.untimed_message_cost+excluded.untimed_message_cost",
                )?
                .execute(params![
                    reference.source_node_id,
                    reference.agent_name,
                    reference.session_id,
                    s.message_count,
                    s.untimed_message_count,
                    s.input_tokens,
                    s.output_tokens,
                    s.reasoning_tokens,
                    s.cache_read_tokens,
                    s.cache_create_tokens,
                    s.untimed_input_tokens,
                    s.untimed_output_tokens,
                    s.untimed_reasoning_tokens,
                    s.untimed_cache_read_tokens,
                    s.untimed_cache_create_tokens,
                    s.message_cost.total(),
                    s.untimed_message_cost.total(),
                ])?;
        }
        if !self.buckets.is_empty() {
            let mut stmt = connection.prepare_cached(
                "INSERT INTO session_usage_bucket(\
                 bucket_start,source_node_id,agent_name,session_id,model,cost_source,\
                 message_count,input_tokens,output_tokens,reasoning_tokens,cache_read_tokens,cache_create_tokens,cost\
                 ) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?) \
                 ON CONFLICT(bucket_start,source_node_id,agent_name,session_id,model,cost_source) DO UPDATE SET \
                 message_count=session_usage_bucket.message_count+excluded.message_count,\
                 input_tokens=session_usage_bucket.input_tokens+excluded.input_tokens,\
                 output_tokens=session_usage_bucket.output_tokens+excluded.output_tokens,\
                 reasoning_tokens=session_usage_bucket.reasoning_tokens+excluded.reasoning_tokens,\
                 cache_read_tokens=session_usage_bucket.cache_read_tokens+excluded.cache_read_tokens,\
                 cache_create_tokens=session_usage_bucket.cache_create_tokens+excluded.cache_create_tokens,\
                 cost=session_usage_bucket.cost+excluded.cost",
            )?;
            for ((bucket_start, model, cost_source), bucket) in &self.buckets {
                stmt.execute(params![
                    bucket_start,
                    reference.source_node_id,
                    reference.agent_name,
                    reference.session_id,
                    model,
                    cost_source,
                    bucket.message_count,
                    bucket.input_tokens,
                    bucket.output_tokens,
                    bucket.reasoning_tokens,
                    bucket.cache_read_tokens,
                    bucket.cache_create_tokens,
                    bucket.cost.total(),
                ])?;
            }
        }
        Ok(())
    }
}

fn delete_aggregates(connection: &Connection, reference: &SessionReference) -> Result<()> {
    for sql in [
        "DELETE FROM session_model_cost WHERE source_node_id=? AND agent_name=? AND session_id=?",
        "DELETE FROM session_cost_summary WHERE source_node_id=? AND agent_name=? AND session_id=?",
        "DELETE FROM session_usage_bucket WHERE source_node_id=? AND agent_name=? AND session_id=?",
    ] {
        connection.prepare_cached(sql)?.execute(params![
            reference.source_node_id,
            reference.agent_name,
            reference.session_id
        ])?;
    }
    Ok(())
}

pub fn replace_from_messages(
    connection: &Connection,
    reference: &SessionReference,
    messages: &[Message],
    delete_existing: bool,
) -> Result<()> {
    if delete_existing {
        delete_aggregates(connection, reference)?;
    }
    let facts = SessionFacts::from_messages(messages);
    facts.write_replace(connection, reference)
}

pub fn tail_has_nonzero_cost(tail: &[Message]) -> bool {
    tail.iter().any(|message| {
        message
            .cost
            .is_some_and(|cost| cost.is_finite() && cost != 0.0)
    })
}

pub fn append_from_messages(
    connection: &Connection,
    reference: &SessionReference,
    tail: &[Message],
) -> Result<()> {
    if tail.is_empty() {
        return Ok(());
    }
    let facts = SessionFacts::from_messages(tail);
    facts.write_append(connection, reference)
}

pub fn replace_from_db(connection: &Connection, reference: &SessionReference) -> Result<()> {
    delete_aggregates(connection, reference)?;
    let mut facts = SessionFacts::default();
    let mut query = connection.prepare_cached(
        "SELECT model,cost,cost_source,time_created,time_completed,tokens_json \
         FROM messages \
         WHERE source_node_id=? AND agent_name=? AND session_id=? \
         ORDER BY message_index",
    )?;
    let mut rows = query.query(params![
        reference.source_node_id,
        reference.agent_name,
        reference.session_id
    ])?;
    while let Some(row) = rows.next()? {
        let model = row.get_ref(0)?.as_str_or_null()?;
        let cost: Option<f64> = row.get(1)?;
        let cost_source = row.get_ref(2)?.as_str_or_null()?;
        let time_created: Option<f64> = row.get(3)?;
        let time_completed: Option<f64> = row.get(4)?;
        let tokens_raw = row.get_ref(5)?.as_str_or_null()?;
        let tokens = tokens_raw.and_then(|raw| serde_json::from_str::<MessageTokens>(raw).ok());
        facts.observe(
            model,
            cost,
            cost_source,
            time_created,
            time_completed,
            tokens.as_ref(),
        );
    }
    facts.write_replace(connection, reference)
}

pub fn insert_message_tools(
    connection: &Connection,
    reference: &SessionReference,
    index: i64,
    message: &Message,
) -> Result<()> {
    for part in &message.parts {
        if let MessagePart::Tool { tool, .. } = part {
            let name = tool.trim().to_lowercase();
            if !name.is_empty() {
                connection
                    .prepare_cached("INSERT OR IGNORE INTO message_tools VALUES(?,?,?,?,?)")?
                    .execute(params![
                        reference.source_node_id,
                        reference.agent_name,
                        reference.session_id,
                        index,
                        name
                    ])?;
            }
        }
    }
    Ok(())
}

pub fn tool_metadata(message: &Message) -> Result<Option<String>> {
    Ok(super::json::tool_metadata_parts(&message.parts))
}
