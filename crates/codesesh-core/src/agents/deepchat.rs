pub(super) mod common;
use super::{ParsedSession, open_readonly_sqlite};
use crate::{model::*, pricing::Pricing};
use anyhow::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use common::*;
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Component, Path, PathBuf},
    sync::{LazyLock, Mutex},
};

const MAX_INLINE_IMAGE_BYTES: u64 = 9 * 1024 * 1024;
const DEEPCHAT_RELEVANT_TABLES: &[&str] = &[
    "new_sessions",
    "deepchat_sessions",
    "deepchat_usage_stats",
    "deepchat_messages",
    "deepchat_assistant_blocks",
    "deepchat_user_messages",
    "deepchat_user_message_files",
    "deepchat_user_message_links",
    "live_delegations",
];

struct DeepChatFingerprintCache {
    wal_state: crate::agents::SqliteWalTableState,
    base_fingerprints: HashMap<String, String>,
    referenced_images: Vec<(String, String)>,
}

static DEEPCHAT_FINGERPRINT_CACHE: LazyLock<Mutex<HashMap<PathBuf, DeepChatFingerprintCache>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn has_table(db: &Connection, name: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        [name],
        |row| row.get::<_, i64>(0),
    )? != 0)
}

fn resolve_imgcache_path(root: &Path, name: &str) -> Option<(PathBuf, fs::Metadata)> {
    let mut components = Path::new(name).components();
    let Some(Component::Normal(file_name)) = components.next() else {
        return None;
    };
    if components.next().is_some() {
        return None;
    }
    let images_dir = fs::canonicalize(root.join("images")).ok()?;
    let candidate = fs::canonicalize(images_dir.join(file_name)).ok()?;
    if !candidate.starts_with(&images_dir) {
        return None;
    }
    let meta = fs::metadata(&candidate).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_INLINE_IMAGE_BYTES {
        return None;
    }
    Some((candidate, meta))
}

fn resolve_image_data(root: &Path, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(name) = trimmed.strip_prefix("imgcache://") {
        let (candidate, _) = resolve_imgcache_path(root, name)?;
        let bytes = fs::read(&candidate).ok()?;
        return Some(STANDARD.encode(bytes));
    }
    if let Some((_, b64)) = trimmed
        .strip_prefix("data:")
        .and_then(|rest| rest.split_once(";base64,"))
    {
        let b64 = b64.trim();
        return (!b64.is_empty()).then(|| b64.to_owned());
    }
    Some(trimmed.to_owned())
}

fn imgcache_fingerprint_state(root: &Path, raw: &str) -> Option<String> {
    let name = raw.trim().strip_prefix("imgcache://")?;
    let Some((_, meta)) = resolve_imgcache_path(root, name) else {
        return Some("missing".into());
    };
    match crate::hash::file_stamp(&meta) {
        Ok((_, stamp)) => Some(format!("ok:{stamp}")),
        Err(_) => Some("missing".into()),
    }
}

fn load_live_delegations(
    db: &Connection,
) -> Result<(HashMap<String, String>, HashMap<String, String>)> {
    let mut delegations = HashMap::<String, String>::new();
    let mut parents = HashMap::<String, String>::new();
    if !has_table(db, "live_delegations")? {
        return Ok((delegations, parents));
    }
    for row in rows(
        db,
        "SELECT d.delegation_id,d.parent_session_id,d.child_session_id FROM live_delegations d JOIN new_sessions s ON s.id=d.parent_session_id WHERE s.is_draft=0 AND d.child_session_id IS NOT NULL AND d.child_session_id<>'' ORDER BY d.parent_session_id,d.delegation_id",
    )? {
        if let (Some(did), Some(pid), Some(cid)) = (
            s(&row["delegation_id"]).filter(|v| !v.is_empty()),
            s(&row["parent_session_id"]).filter(|v| !v.is_empty()),
            s(&row["child_session_id"]).filter(|v| !v.is_empty()),
        ) {
            delegations.insert(did, cid.clone());
            parents.entry(cid).or_insert(pid);
        }
    }
    Ok((delegations, parents))
}

fn effective_parent<'a>(
    header: &'a Value,
    id: &str,
    delegation_parents: &'a HashMap<String, String>,
) -> Option<&'a str> {
    header["parent_session_id"]
        .as_str()
        .filter(|p| !p.is_empty())
        .or_else(|| delegation_parents.get(id).map(String::as_str))
}

fn delegation_child_id(response: &Value, delegations: &HashMap<String, String>) -> Option<String> {
    let parsed = parse(response);
    let delegation = &parsed["payload"]["value"]["delegation"];
    if let Some(child_id) = delegation["childSessionId"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(child_id.to_owned());
    }
    let delegation_id = delegation["id"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    delegations.get(delegation_id).cloned()
}

fn tokens(row: &Value) -> Option<MessageTokens> {
    if !row["inputTokens"].is_number() && !row["outputTokens"].is_number() {
        return None;
    }
    let input = nonnegative(&row["inputTokens"]);
    let read = nonnegative(&row["cachedInputTokens"]);
    let create = nonnegative(&row["cacheWriteInputTokens"]);
    Some(MessageTokens {
        input: Some(input),
        output: Some(nonnegative(&row["outputTokens"])),
        cache_read: Some(read.min(input)),
        cache_create: Some(create.min((n(&row["inputTokens"]) - read).max(0.0))),
        cache_create_1h: None,
        reasoning: None,
    })
}
fn assistant_part(block: &Value, root: &Path) -> Option<MessagePart> {
    let time = block["timestamp"].as_f64();
    let content = s(&block["content"]);
    let kind = block["type"].as_str().unwrap_or("");
    if kind == "tool_call" {
        let tool = &block["tool_call"];
        if !tool.is_object() {
            return None;
        }
        let status = match block["status"].as_str() {
            Some("pending" | "loading") => ToolPartStatus::Running,
            Some("error" | "denied") => ToolPartStatus::Error,
            _ => ToolPartStatus::Completed,
        };
        let output = tool.get("response").map(parse);
        return Some(MessagePart::Tool {
            tool: s(&tool["name"]).unwrap_or_else(|| "unknown".into()),
            call_id: s(&tool["id"]),
            title: None,
            time_created: time,
            state: Box::new(ToolState {
                status,
                input: tool.get("params").map(parse),
                output: output.clone(),
                error: if status == ToolPartStatus::Error {
                    output
                        .filter(|v| !v.is_null())
                        .or_else(|| content.clone().map(Value::String))
                } else {
                    None
                },
                metadata: block.get("extra").filter(|v| v.is_object()).cloned(),
            }),
        });
    }
    if kind == "image" {
        let data = s(&block["image_data"]["data"]).and_then(|raw| resolve_image_data(root, &raw));
        let mime = s(&block["image_data"]["mimeType"]).filter(|s| !s.is_empty());
        if data.is_some() && mime.is_some() {
            return Some(MessagePart::Image {
                url: None,
                data,
                mime_type: mime,
                time_created: time,
            });
        }
        return None;
    }
    let content = content.filter(|s| !s.is_empty())?;
    Some(if kind == "reasoning_content" {
        MessagePart::Reasoning {
            text: content,
            time_created: time,
        }
    } else {
        text(content, time)
    })
}
fn user_parts(value: &Value) -> Vec<MessagePart> {
    let mut parts = Vec::new();
    if let Some(value) = s(&value["text"]).filter(|s| !s.is_empty()) {
        parts.push(text(value, None));
    }
    for item in value["inlineItems"].as_array().into_iter().flatten() {
        let Some(id) = s(&item["sessionId"]).filter(|_| item["type"] == "session") else {
            continue;
        };
        let label = match s(&item["title"]).filter(|s| !s.is_empty()) {
            Some(title) => format!("Session: {title} ({id})"),
            None => format!("Session: {id}"),
        };
        parts.push(text(label, None));
    }
    for file in value["files"].as_array().into_iter().flatten() {
        let path = s(&file["path"]);
        let name = s(&file["name"]);
        if path.as_ref().is_some_and(|s| !s.is_empty())
            || name.as_ref().is_some_and(|s| !s.is_empty())
        {
            let label = path.or(name).unwrap_or_default();
            parts.push(text(format!("Attachment: {label}"), None));
        }
    }
    for link in value["links"].as_array().into_iter().flatten() {
        if let Some(link) = link.as_str() {
            parts.push(text(link, None));
        }
    }
    parts
}
fn raw_parts(role: &str, value: &Value, root: &Path) -> Vec<MessagePart> {
    let value = parse(value);
    if role == "user" && value.is_object() {
        return user_parts(&value);
    }
    if let Some(values) = value.as_array() {
        return values
            .iter()
            .filter_map(|block| assistant_part(block, root))
            .collect();
    }
    value
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|s| vec![text(s, None)])
        .unwrap_or_default()
}
struct Usage {
    model: Option<String>,
    provider: Option<String>,
    tokens: MessageTokens,
    cost: f64,
    cost_source: Option<CostSource>,
    cost_inputs: Vec<crate::pricing::CostInput>,
}
struct Projection {
    header: Value,
    stats: SessionStats,
    models: BTreeMap<String, f64>,
    usage: HashMap<String, Usage>,
    updated: f64,
}
fn accumulate(projection: &mut Projection, row: &Value, pricing: &Pricing) {
    let tokens = tokens(row);
    if tokens.is_none() && !row["totalTokens"].is_number() {
        return;
    }
    let model = s(&row["model"]).or_else(|| s(&projection.header["model_id"]));
    let provider = s(&row["provider"]).or_else(|| s(&projection.header["provider_id"]));
    let input = tokens.as_ref().and_then(|t| t.input).unwrap_or(0.0);
    let output = tokens.as_ref().and_then(|t| t.output).unwrap_or(0.0);
    let total = row["totalTokens"]
        .as_f64()
        .unwrap_or(input + output)
        .max(0.0);
    let mut cost_inputs = Vec::new();
    let estimated = tokens.as_ref().and_then(|t| {
        pricing.estimate_aggregate_tracked(model.as_deref(), t, 0.0, &mut cost_inputs)
    });
    let cost = estimated.unwrap_or(0.0);
    let source = estimated.map(|_| CostSource::Estimated);
    let tokens = tokens.unwrap_or(MessageTokens {
        input: Some(0.0),
        output: Some(0.0),
        reasoning: None,
        cache_read: Some(0.0),
        cache_create: Some(0.0),
        cache_create_1h: None,
    });
    add_stats(&mut projection.stats, &tokens, total, cost, source.clone());
    projection
        .stats
        .cost_inputs
        .extend(cost_inputs.iter().cloned());
    if let Some(model) = model.as_ref().filter(|_| total > 0.0) {
        *projection.models.entry(model.clone()).or_insert(0.0) += total;
    }
    if let Some(id) = s(&row["message_id"]).filter(|s| !s.is_empty()) {
        let entry = projection.usage.entry(id).or_insert(Usage {
            model: None,
            provider: None,
            tokens: empty_tokens(),
            cost: 0.0,
            cost_source: None,
            cost_inputs: Vec::new(),
        });
        entry.model = model;
        entry.provider = provider;
        entry.cost += cost;
        if source == Some(CostSource::Estimated) || entry.cost_source.is_none() {
            entry.cost_source = source;
        }
        entry.cost_inputs.extend(cost_inputs);
        add_tokens(&mut entry.tokens, &tokens);
    }
}
pub fn scan(root: &Path, pricing: &Pricing) -> Result<Vec<ParsedSession>> {
    scan_impl(root, pricing, None)
}
pub fn scan_selected(
    root: &Path,
    pricing: &Pricing,
    selected: &std::collections::HashSet<String>,
) -> Result<Vec<ParsedSession>> {
    scan_impl(root, pricing, Some(selected))
}
fn scan_impl(
    root: &Path,
    pricing: &Pricing,
    selected: Option<&std::collections::HashSet<String>>,
) -> Result<Vec<ParsedSession>> {
    let path = root.join("app_db/agent.db");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let db = open_readonly_sqlite(&path)?;
    db.execute_batch("BEGIN")?;
    scan_connection(root, &path, &db, pricing, selected)
}
fn scan_connection(
    root: &Path,
    path: &Path,
    db: &Connection,
    pricing: &Pricing,
    selected: Option<&std::collections::HashSet<String>>,
) -> Result<Vec<ParsedSession>> {
    let read = |sql: &str| {
        rows(
            db,
            &selected_query(
                sql,
                if sql.contains("new_sessions") {
                    "s.id"
                } else {
                    "m.session_id"
                },
                selected,
            ),
        )
    };
    let mut projections: BTreeMap<String, Projection> = BTreeMap::new();
    for header in rows(
        db,
        "SELECT s.*,d.model_id,d.provider_id FROM new_sessions s LEFT JOIN deepchat_sessions d ON d.id=s.id WHERE s.is_draft=0 ORDER BY s.id",
    )? {
        let updated = n(&header["updated_at"]);
        projections.insert(
            s(&header["id"]).unwrap_or_default(),
            Projection {
                header,
                updated,
                stats: SessionStats::default(),
                models: BTreeMap::new(),
                usage: HashMap::new(),
            },
        );
    }
    for row in read(
        "SELECT u.session_id,u.message_id,u.model_id AS model,u.provider_id AS provider,u.input_tokens AS inputTokens,u.output_tokens AS outputTokens,u.total_tokens AS totalTokens,u.cached_input_tokens AS cachedInputTokens,u.cache_write_input_tokens AS cacheWriteInputTokens,u.created_at FROM deepchat_usage_stats u JOIN new_sessions s ON s.id=u.session_id WHERE s.is_draft=0 ORDER BY u.session_id,u.usage_id",
    )? {
        if let Some(p) = projections.get_mut(row["session_id"].as_str().unwrap_or("")) {
            accumulate(p, &row, pricing);
            p.updated = p.updated.max(n(&row["created_at"]));
        }
    }
    let mut message_rows: HashMap<String, Vec<Value>> = HashMap::new();
    for row in read(
        "SELECT m.* FROM deepchat_messages m JOIN new_sessions s ON s.id=m.session_id WHERE s.is_draft=0 ORDER BY m.session_id,m.order_seq,m.id",
    )? {
        let session = s(&row["session_id"]).unwrap_or_default();
        if let Some(p) = projections.get_mut(&session) {
            p.stats.message_count += 1;
            p.updated = p.updated.max(n(&row["updated_at"]));
            if row["role"] == "assistant" && !p.usage.contains_key(row["id"].as_str().unwrap_or(""))
            {
                let mut metadata = parse(&row["metadata"]);
                if let Some(obj) = metadata.as_object_mut() {
                    obj.insert("message_id".into(), row["id"].clone());
                    accumulate(p, &metadata, pricing);
                }
            }
            message_rows.entry(session).or_default().push(row);
        }
    }
    let (delegations, delegation_parents) = load_live_delegations(db)?;
    let mut parts: HashMap<String, Vec<MessagePart>> = HashMap::new();
    let mut message_subagents: HashMap<String, BTreeSet<String>> = HashMap::new();
    for row in read(
        "SELECT b.*,m.session_id FROM deepchat_assistant_blocks b JOIN deepchat_messages m ON m.id=b.message_id JOIN new_sessions s ON s.id=m.session_id WHERE s.is_draft=0 ORDER BY b.message_id,b.block_index",
    )? {
        if let Some(p) = projections.get_mut(row["session_id"].as_str().unwrap_or("")) {
            p.updated = p.updated.max(n(&row["updated_at"]));
        }
        let message_id = s(&row["message_id"]).unwrap_or_default();
        if row["block_type"] == "tool_call"
            && row["tool_name"] == "deepchat_subagents"
            && parse(&row["tool_params"])["operation"].as_str() == Some("spawn")
            && let Some(child_id) = delegation_child_id(&row["tool_response"], &delegations)
        {
            message_subagents
                .entry(message_id.clone())
                .or_default()
                .insert(child_id);
        }
        let extra = parse(&row["extra_json"]);
        let block = json!({"type":row["block_type"],"content":row["text_content"],"status":row["status"],"timestamp":extra.get("timestamp").filter(|v|!v.is_null()).unwrap_or(&row["updated_at"]),"extra":extra["extra"],"tool_call":{"id":row["tool_call_id"],"name":row["tool_name"],"params":row["tool_params"],"response":row["tool_response"]},"image_data":{"data":extra["imageData"],"mimeType":row["image_mime_type"]}});
        let entry = parts.entry(message_id).or_default();
        if let Some(part) = assistant_part(&block, root) {
            entry.push(part);
        }
    }
    for row in read(
        "SELECT u.message_id,u.text,m.content FROM deepchat_user_messages u JOIN deepchat_messages m ON m.id=u.message_id",
    )? {
        let content = parse(&row["content"]);
        parts.insert(
            s(&row["message_id"]).unwrap_or_default(),
            user_parts(&json!({"text":row["text"],"inlineItems":content["inlineItems"]})),
        );
    }
    for row in read(
        "SELECT f.message_id,f.path,f.name FROM deepchat_user_message_files f JOIN deepchat_messages m ON m.id=f.message_id ORDER BY f.message_id,f.ordinal",
    )? {
        if let Some(parts) = parts.get_mut(row["message_id"].as_str().unwrap_or("")) {
            parts.extend(user_parts(&json!({"files":[row]})));
        }
    }
    for row in read(
        "SELECT l.message_id,l.url FROM deepchat_user_message_links l JOIN deepchat_messages m ON m.id=l.message_id ORDER BY l.message_id,l.ordinal",
    )? {
        if let Some(parts) = parts.get_mut(row["message_id"].as_str().unwrap_or("")) {
            parts.extend(user_parts(&json!({"links":[row["url"]]})));
        }
    }
    let mut result = Vec::new();
    let selected = reachable_sessions(projections.iter().map(|(id, p)| {
        (
            id.as_str(),
            effective_parent(&p.header, id, &delegation_parents),
        )
    }));
    for (id, projection) in projections {
        if projection.stats.message_count == 0 || !selected.contains(&id) {
            continue;
        }
        let mut messages = Vec::new();
        for row in message_rows.remove(&id).unwrap_or_default() {
            let role = match row["role"].as_str() {
                Some("user") => Role::User,
                Some("assistant") => Role::Assistant,
                _ => continue,
            };
            let mid = s(&row["id"]).unwrap_or_default();
            let usage = projection.usage.get(&mid);
            let metadata = parse(&row["metadata"]);
            let mut m = message(
                mid.clone(),
                role,
                n(&row["created_at"]),
                parts.remove(&mid).unwrap_or_else(|| {
                    raw_parts(row["role"].as_str().unwrap_or(""), &row["content"], root)
                }),
            );
            if m.role == Role::Assistant {
                m.agent = s(&projection.header["agent_id"]);
                if let Some(children) = message_subagents.get(&mid)
                    && children.len() == 1
                    && let Some(child_id) = children.iter().next()
                {
                    m.subagent_id = Some(child_id.clone());
                }
            }
            if row["status"] != "pending" {
                m.time_completed = Some(n(&row["updated_at"]));
            }
            m.model = usage
                .and_then(|u| u.model.clone())
                .or_else(|| s(&metadata["model"]))
                .or_else(|| s(&projection.header["model_id"]));
            m.provider = usage
                .and_then(|u| u.provider.clone())
                .or_else(|| s(&metadata["provider"]))
                .or_else(|| s(&projection.header["provider_id"]));
            m.tokens = usage.map(|u| u.tokens.clone());
            m.cost = usage.map(|u| u.cost);
            m.cost_inputs = usage.map(|u| u.cost_inputs.clone()).unwrap_or_default();
            m.cost_source = usage.and_then(|u| u.cost_source.clone());
            messages.push(m);
        }
        let parent =
            effective_parent(&projection.header, &id, &delegation_parents).map(str::to_owned);
        result.push(finish(
            path,
            "deepchat",
            id,
            title(&[projection.header["title"].as_str()]),
            s(&projection.header["project_dir"]).unwrap_or_default(),
            n(&projection.header["created_at"]),
            projection.updated,
            parent,
            projection.stats,
            (!projection.models.is_empty()).then_some(projection.models),
            messages,
        ));
    }
    result.sort_by(|a, b| {
        b.detail
            .head
            .time_updated
            .total_cmp(&a.detail.head.time_updated)
            .then(crate::locale::compare(
                &a.detail.head.reference.session_id,
                &b.detail.head.reference.session_id,
            ))
    });
    Ok(result)
}
fn mix_image_fingerprints(
    root: &Path,
    mut base: HashMap<String, String>,
    referenced_images: &[(String, String)],
) -> HashMap<String, String> {
    if referenced_images.is_empty() {
        return base;
    }
    let mut image_states: HashMap<&str, Vec<(&str, String)>> = HashMap::new();
    for (session_id, raw) in referenced_images {
        if let Some(state) = imgcache_fingerprint_state(root, raw) {
            image_states
                .entry(session_id.as_str())
                .or_default()
                .push((raw.as_str(), state));
        }
    }
    for (session_id, states) in image_states {
        if let Some(entry) = base.get_mut(session_id) {
            let mut hash = Sha256::new();
            hash.update(entry.as_bytes());
            for (raw, state) in states {
                hash.update((raw.len() as u64).to_le_bytes());
                hash.update(raw.as_bytes());
                hash.update((state.len() as u64).to_le_bytes());
                hash.update(state.as_bytes());
            }
            *entry = crate::hash::hex(&hash.finalize());
        }
    }
    base
}

pub fn fingerprints(root: &Path) -> Result<HashMap<String, String>> {
    let path = root.join("app_db/agent.db");
    if !path.exists() {
        return Ok(HashMap::new());
    }
    if let Ok(mut cache) = DEEPCHAT_FINGERPRINT_CACHE.lock()
        && let Some(entry) = cache.get_mut(&path)
        && let Some(next_wal) = entry.wal_state.check_unchanged(&path)
    {
        entry.wal_state = next_wal;
        let base = entry.base_fingerprints.clone();
        let images = entry.referenced_images.clone();
        drop(cache);
        return Ok(mix_image_fingerprints(root, base, &images));
    }
    let wal_probe = crate::agents::SqliteWalProbe::before_read(&path);
    let db = open_readonly_sqlite(&path)?;
    db.execute_batch("BEGIN")?;
    let (base, referenced_images) = fingerprint_connection_parts(&db, None)?;
    let wal_captured = wal_probe.and_then(|probe| probe.capture(&db, DEEPCHAT_RELEVANT_TABLES));
    db.execute_batch("COMMIT")?;
    let full = mix_image_fingerprints(root, base.clone(), &referenced_images);
    if let Some(wal_state) = wal_captured.and_then(|captured| captured.verify_after_commit(&path))
        && let Ok(mut cache) = DEEPCHAT_FINGERPRINT_CACHE.lock()
    {
        if cache.len() >= 16 && !cache.contains_key(&path) {
            cache.clear();
        }
        cache.insert(
            path,
            DeepChatFingerprintCache {
                wal_state,
                base_fingerprints: base,
                referenced_images,
            },
        );
    }
    Ok(full)
}

fn fingerprint_connection(
    root: &Path,
    db: &Connection,
    selected: Option<&std::collections::HashSet<String>>,
) -> Result<HashMap<String, String>> {
    let (base, referenced_images) = fingerprint_connection_parts(db, selected)?;
    Ok(mix_image_fingerprints(root, base, &referenced_images))
}

type FingerprintParts = (HashMap<String, String>, Vec<(String, String)>);

fn fingerprint_connection_parts(
    db: &Connection,
    selected: Option<&std::collections::HashSet<String>>,
) -> Result<FingerprintParts> {
    let mut queries = vec![
        (
            "SELECT s.*,d.model_id,d.provider_id FROM new_sessions s LEFT JOIN deepchat_sessions d ON d.id=s.id WHERE s.is_draft=0 ORDER BY s.id",
            "id",
        ),
        (
            "SELECT u.* FROM deepchat_usage_stats u JOIN new_sessions s ON s.id=u.session_id WHERE s.is_draft=0 ORDER BY u.session_id,u.usage_id",
            "session_id",
        ),
        (
            "SELECT m.* FROM deepchat_messages m JOIN new_sessions s ON s.id=m.session_id WHERE s.is_draft=0 ORDER BY m.session_id,m.order_seq,m.id",
            "session_id",
        ),
        (
            "SELECT b.*,m.session_id FROM deepchat_assistant_blocks b JOIN deepchat_messages m ON m.id=b.message_id JOIN new_sessions s ON s.id=m.session_id WHERE s.is_draft=0 ORDER BY m.session_id,b.message_id,b.block_index",
            "session_id",
        ),
        (
            "SELECT u.*,m.session_id FROM deepchat_user_messages u JOIN deepchat_messages m ON m.id=u.message_id JOIN new_sessions s ON s.id=m.session_id WHERE s.is_draft=0 ORDER BY m.session_id,u.message_id",
            "session_id",
        ),
        (
            "SELECT f.*,m.session_id FROM deepchat_user_message_files f JOIN deepchat_messages m ON m.id=f.message_id JOIN new_sessions s ON s.id=m.session_id WHERE s.is_draft=0 ORDER BY m.session_id,f.message_id,f.ordinal",
            "session_id",
        ),
        (
            "SELECT l.*,m.session_id FROM deepchat_user_message_links l JOIN deepchat_messages m ON m.id=l.message_id JOIN new_sessions s ON s.id=m.session_id WHERE s.is_draft=0 ORDER BY m.session_id,l.message_id,l.ordinal",
            "session_id",
        ),
    ];
    if has_table(db, "live_delegations")? {
        queries.push((
            "SELECT d.* FROM live_delegations d JOIN new_sessions s ON s.id=d.parent_session_id WHERE s.is_draft=0 ORDER BY d.parent_session_id,d.delegation_id",
            "parent_session_id",
        ));
        queries.push((
            "SELECT d.* FROM live_delegations d JOIN new_sessions s ON s.id=d.child_session_id JOIN new_sessions p ON p.id=d.parent_session_id WHERE s.is_draft=0 AND p.is_draft=0 ORDER BY d.child_session_id,d.delegation_id",
            "child_session_id",
        ));
    }
    let result = common::selected_fingerprints(db, &queries, "s.id", selected)?;
    let mut referenced_images = Vec::new();
    for row in rows(
        db,
        &selected_query(
            "SELECT m.session_id,b.extra_json FROM deepchat_assistant_blocks b JOIN deepchat_messages m ON m.id=b.message_id JOIN new_sessions s ON s.id=m.session_id WHERE s.is_draft=0 AND b.block_type='image' ORDER BY m.session_id,b.message_id,b.block_index",
            "s.id",
            selected,
        ),
    )? {
        let session_id = s(&row["session_id"]).unwrap_or_default();
        let extra = parse(&row["extra_json"]);
        if let Some(raw) = extra["imageData"].as_str() {
            let trimmed = raw.trim();
            if trimmed.starts_with("imgcache://") {
                referenced_images.push((session_id, trimmed.to_owned()));
            }
        }
    }
    for row in rows(
        db,
        &selected_query(
            "SELECT m.session_id,m.content FROM deepchat_messages m JOIN new_sessions s ON s.id=m.session_id WHERE s.is_draft=0 AND m.role='assistant' AND m.content LIKE '%imgcache://%' AND NOT EXISTS (SELECT 1 FROM deepchat_assistant_blocks b WHERE b.message_id=m.id) ORDER BY m.session_id,m.order_seq,m.id",
            "s.id",
            selected,
        ),
    )? {
        let session_id = s(&row["session_id"]).unwrap_or_default();
        let content = parse(&row["content"]);
        for block in content.as_array().into_iter().flatten() {
            if block["type"] == "image"
                && let Some(raw) = block["image_data"]["data"].as_str()
            {
                let trimmed = raw.trim();
                if trimmed.starts_with("imgcache://") {
                    referenced_images.push((session_id.clone(), trimmed.to_owned()));
                }
            }
        }
    }
    Ok((result, referenced_images))
}

pub fn scan_page(
    root: &Path,
    pricing: &Pricing,
    selected: &std::collections::HashSet<String>,
) -> Result<(Vec<ParsedSession>, HashMap<String, String>)> {
    let path = root.join("app_db/agent.db");
    if !path.exists() {
        return Ok((Vec::new(), HashMap::new()));
    }
    let db = open_readonly_sqlite(&path)?;
    db.execute_batch("BEGIN")?;
    let fingerprints = fingerprint_connection(root, &db, Some(selected))?;
    let sessions = scan_connection(root, &path, &db, pricing, Some(selected))?;
    Ok((sessions, fingerprints))
}

pub fn enumerate_session_keys(root: &Path) -> Result<Vec<(String, f64)>> {
    let path = root.join("app_db/agent.db");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let db = open_readonly_sqlite(path)?;
    db.execute_batch("BEGIN")?;
    let (_, delegation_parents) = load_live_delegations(&db)?;
    let headers = rows(
        &db,
        "SELECT s.id,s.parent_session_id,COALESCE(m.message_count,0) AS message_count,MAX(COALESCE(s.updated_at,0),COALESCE(m.activity,0),COALESCE(u.activity,0),COALESCE(b.activity,0)) AS activity FROM new_sessions s LEFT JOIN (SELECT session_id,COUNT(*) AS message_count,MAX(updated_at) AS activity FROM deepchat_messages GROUP BY session_id) m ON m.session_id=s.id LEFT JOIN (SELECT session_id,MAX(created_at) AS activity FROM deepchat_usage_stats GROUP BY session_id) u ON u.session_id=s.id LEFT JOIN (SELECT m.session_id,MAX(b.updated_at) AS activity FROM deepchat_assistant_blocks b JOIN deepchat_messages m ON m.id=b.message_id GROUP BY m.session_id) b ON b.session_id=s.id WHERE s.is_draft=0",
    )?;
    let selected = reachable_sessions(headers.iter().map(|h| {
        let id = h["id"].as_str().unwrap_or("");
        (id, effective_parent(h, id, &delegation_parents))
    }));
    let mut keys: Vec<_> = headers
        .into_iter()
        .filter_map(|h| {
            let id = s(&h["id"])?;
            (n(&h["message_count"]) > 0.0 && selected.contains(&id))
                .then(|| (id, n(&h["activity"])))
        })
        .collect();
    keys.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| crate::locale::compare(&a.0, &b.0))
    });
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clamps_cache_tokens_to_available_input() {
        let t=tokens(&json!({"inputTokens":10,"outputTokens":-2,"cachedInputTokens":20,"cacheWriteInputTokens":4})).unwrap();
        assert_eq!(t.input, Some(10.0));
        assert_eq!(t.output, Some(0.0));
        assert_eq!(t.cache_read, Some(10.0));
        assert_eq!(t.cache_create, Some(0.0));
    }
}
#[cfg(test)]
#[path = "deepchat/scan_tests.rs"]
mod scan_tests;
