use super::{State, error, etag, params::Params, retry};
use axum::{
    Json,
    body::{Body, Bytes},
    extract::{Path, RawQuery, State as AxumState},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use codesesh_core::model::{
    CostSource, Message, Role, SessionFileActivity, SessionHead, SessionReference,
};
use codesesh_core::wire::SessionMessageMatches;
use codesesh_core::{
    projects,
    session_list::{SessionFilter, filter_sessions_indexed_shared, filter_sessions_shared},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fmt::Write,
    io::{self, Seek, Write as _},
    sync::Arc,
};

#[derive(Serialize, Deserialize)]
struct SessionCursor {
    v: u8,
    ns: String,
    r: u64,
    a: String,
    q: String,
    o: usize,
}

fn namespace_token(namespace: uuid::Uuid) -> String {
    let bytes = namespace.as_bytes();
    let mut hex = String::with_capacity(16);
    for byte in &bytes[..8] {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

fn canonical_query_hash(pairs: &[(String, String)]) -> String {
    let mut query: Vec<(&str, &str)> = pairs
        .iter()
        .filter(|(key, _)| key != "cursor" && key != "limit")
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    query.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    let mut hasher = Sha256::new();
    for (k, v) in query {
        hasher.update((k.len() as u64).to_le_bytes());
        hasher.update(k.as_bytes());
        hasher.update((v.len() as u64).to_le_bytes());
        hasher.update(v.as_bytes());
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(16);
    for byte in &digest[..8] {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

fn encode_cursor(
    namespace: &str,
    revision: u64,
    aliases_fp: &str,
    query_hash: &str,
    offset: usize,
) -> String {
    let payload = serde_json::to_vec(&SessionCursor {
        v: 2,
        ns: namespace.to_owned(),
        r: revision,
        a: aliases_fp.to_owned(),
        q: query_hash.to_owned(),
        o: offset,
    })
    .expect("serializable session cursor");
    URL_SAFE_NO_PAD.encode(payload)
}

fn decode_cursor(raw: &str) -> Option<SessionCursor> {
    if raw.len() > 512
        || !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD.decode(raw).ok()?;
    let cursor: SessionCursor = serde_json::from_slice(&bytes).ok()?;
    if cursor.v != 2 || cursor.o == 0 || cursor.ns.is_empty() {
        return None;
    }
    Some(cursor)
}

fn resolve_window(
    query: &Params,
    options: &super::Options,
) -> Result<(Option<f64>, Option<f64>), String> {
    if query.optional("from").is_none()
        && query.optional("to").is_none()
        && query.optional("days") == Some("0")
    {
        return Ok((None, None));
    }
    query.window(options)
}

fn matches_tag_and_query(
    head: &SessionHead,
    tag: Option<&str>,
    query: Option<&str>,
    aliases: &HashMap<SessionReference, String>,
) -> bool {
    if let Some(t) = tag
        && !t.is_empty()
        && !head.smart_tags.iter().any(|candidate| candidate == t)
    {
        return false;
    }
    if let Some(q) = query {
        let matches_title = head.title.to_lowercase().contains(q);
        let matches_alias = !matches_title
            && aliases
                .get(&head.reference)
                .is_some_and(|a| a.to_lowercase().contains(q));
        if !matches_title && !matches_alias {
            return false;
        }
    }
    true
}

fn in_window(time: f64, from: Option<f64>, to: Option<f64>) -> bool {
    from.is_none_or(|value| time >= value) && to.is_none_or(|value| time <= value)
}

async fn filter_live_shared(
    state: &State,
    snapshot: &codesesh_core::runtime::SnapshotView,
    aliases: &HashMap<SessionReference, String>,
    query_scope: codesesh_core::search::QueryScope,
    cwd: Option<String>,
    source_node_id: Option<&str>,
    filter: &SessionFilter<'_>,
) -> Result<Vec<Arc<SessionHead>>, Response> {
    let unfiltered_snapshot = cwd.is_none()
        && source_node_id.is_none()
        && state.query_scope.project_scope.is_none()
        && state.all_agents_enabled;

    if unfiltered_snapshot && filter.agent.is_none() && filter.project.is_none() {
        return Ok(filter_sessions_indexed_shared(
            &snapshot.heads,
            snapshot.root_times(),
            filter,
            aliases,
        ));
    }

    let agent_trimmed = filter.agent.map(str::trim);
    let tag_lower = filter.tag.map(str::to_lowercase);
    let query_lower = filter.query.map(str::to_lowercase);

    if cwd.is_none() {
        // Unbounded window needs no SessionTree root-time resolution; filter in one pass.
        if filter.from.is_none() && filter.to.is_none() {
            let mut out = Vec::new();
            for head in snapshot.heads.iter() {
                if !unfiltered_snapshot && !super::matches_scope(head, &query_scope) {
                    continue;
                }
                if let Some(agent) = agent_trimmed
                    && !head.reference.agent_name.eq_ignore_ascii_case(agent)
                {
                    continue;
                }
                if let Some((kind, key)) = filter.project
                    && (head.project_identity.kind != kind || head.project_identity.key != key)
                {
                    continue;
                }
                if !matches_tag_and_query(
                    head,
                    tag_lower.as_deref(),
                    query_lower.as_deref(),
                    aliases,
                ) {
                    continue;
                }
                out.push(Arc::clone(head));
            }
            return Ok(out);
        }

        // Pre-filter to matching agent/project/scope before deciding whether a tree pass is needed.
        let mut matched_indices: Vec<usize> = Vec::new();
        let mut has_parent = false;
        let mut all_parents_same_agent = true;
        for (idx, head) in snapshot.heads.iter().enumerate() {
            if !unfiltered_snapshot && !super::matches_scope(head, &query_scope) {
                continue;
            }
            if let Some(agent) = agent_trimmed
                && !head.reference.agent_name.eq_ignore_ascii_case(agent)
            {
                continue;
            }
            if let Some((kind, key)) = filter.project
                && (head.project_identity.kind != kind || head.project_identity.key != key)
            {
                continue;
            }
            if let Some(parent) = head.parent_reference.as_ref() {
                has_parent = true;
                if let Some(agent) = agent_trimmed
                    && !parent.agent_name.eq_ignore_ascii_case(agent)
                {
                    all_parents_same_agent = false;
                }
            }
            matched_indices.push(idx);
        }

        // If no matched session has a parent, every session is its own root; if only filtering
        // by agent on an unfiltered snapshot and every parent belongs to the same agent, the
        // precomputed snapshot root_times remain exact without rebuilding a SessionTree.
        if !has_parent
            || (unfiltered_snapshot && filter.project.is_none() && all_parents_same_agent)
        {
            let root_times = if has_parent {
                Some(snapshot.root_times())
            } else {
                None
            };
            let mut out = Vec::with_capacity(matched_indices.len());
            for idx in matched_indices {
                let head = &snapshot.heads[idx];
                let root_time = root_times.map_or(head.time_updated, |times| times[idx]);
                if !in_window(root_time, filter.from, filter.to) {
                    continue;
                }
                if !matches_tag_and_query(
                    head,
                    tag_lower.as_deref(),
                    query_lower.as_deref(),
                    aliases,
                ) {
                    continue;
                }
                out.push(Arc::clone(head));
            }
            return Ok(out);
        }

        let selected: Vec<Arc<SessionHead>> = matched_indices
            .into_iter()
            .map(|idx| Arc::clone(&snapshot.heads[idx]))
            .collect();
        let prefiltered = SessionFilter {
            agent: None,
            project: None,
            tag: filter.tag,
            query: filter.query,
            from: filter.from,
            to: filter.to,
        };
        return Ok(filter_sessions_shared(&selected, &prefiltered, aliases));
    }

    let cwd = cwd.expect("checked Some");
    let raw_snapshot = Arc::clone(&snapshot.heads);
    let selected = match tokio::task::spawn_blocking(move || {
        let scope = projects::create_project_scope_matcher(&cwd);
        raw_snapshot
            .iter()
            .filter(|s| {
                super::matches_scope(s, &query_scope) && projects::matches_project_scope(s, &scope)
            })
            .cloned()
            .collect::<Vec<_>>()
    })
    .await
    {
        Ok(v) => v,
        Err(_) => {
            return Err(error(
                StatusCode::SERVICE_UNAVAILABLE,
                "Project scope unavailable",
            ));
        }
    };
    Ok(filter_sessions_shared(&selected, filter, aliases))
}

pub async fn list(
    AxumState(state): AxumState<Arc<State>>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> Response {
    let query = Params::new(raw.as_deref());
    let limit = match query.limit(250, 500) {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    let project = match query.project() {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    let (from, to) = match resolve_window(&query, &state.options) {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    let (live_aliases, live_aliases_fp) = state.aliases_with_fingerprint().await;
    let snapshot = state.runtime.snapshot_view();
    let query_hash = canonical_query_hash(&query.pairs);
    let ns_token = namespace_token(state.etag_namespace);
    let now = chrono::Utc::now().timestamp_millis();
    let raw_cursor = query.get("cursor").filter(|c| !c.is_empty());

    let (offset, pinned_revision, pinned_aliases_fp, retained) = if let Some(encoded) = raw_cursor {
        let Some(cursor) = decode_cursor(encoded) else {
            return error(
                StatusCode::BAD_REQUEST,
                "cursor is invalid for this request",
            );
        };
        if cursor.q != query_hash {
            return error(
                StatusCode::BAD_REQUEST,
                "cursor is invalid for this request",
            );
        }
        // Reject cursors minted by a previous process whose revision counter reset.
        if cursor.ns != ns_token {
            return error(
                StatusCode::CONFLICT,
                "session snapshot expired; restart pagination",
            );
        }
        let cache_key = (cursor.r, cursor.a.clone(), query_hash.clone());
        let cached = state
            .session_pages
            .lock()
            .ok()
            .and_then(|mut pages| pages.get(&cache_key, now));
        if let Some(entry) = cached {
            (cursor.o, cursor.r, cursor.a, Some(entry))
        } else if cursor.r != snapshot.revision || cursor.a != live_aliases_fp.as_str() {
            return error(
                StatusCode::CONFLICT,
                "session snapshot expired; restart pagination",
            );
        } else {
            (
                cursor.o,
                snapshot.revision,
                live_aliases_fp.as_str().to_owned(),
                None,
            )
        }
    } else {
        (
            0,
            snapshot.revision,
            live_aliases_fp.as_str().to_owned(),
            None,
        )
    };

    let source_node_id = query.optional("sourceNodeId");
    let query_scope = state.scope(source_node_id);
    let cwd = query
        .optional("cwd")
        .filter(|_| project.is_none())
        .map(str::to_owned);
    let paginated = query.get("limit").is_some() || raw_cursor.is_some();
    let tag = etag::weak_etag(
        state.etag_namespace,
        &json!([
            "sessions",
            pinned_revision,
            pinned_aliases_fp,
            paginated,
            limit,
            offset,
            cwd,
            source_node_id,
            query.get("agent"),
            project,
            query.get("tag"),
            query.get("q"),
            from,
            to
        ]),
    );
    if etag::matches_if_none_match(&headers, &tag) {
        let mut response = etag::not_modified(&tag);
        if let Ok(value) = axum::http::HeaderValue::from_str(&pinned_revision.to_string()) {
            response.headers_mut().insert("x-codesesh-revision", value);
        }
        return response;
    }

    let filter = SessionFilter {
        agent: query.get("agent"),
        project,
        tag: query.get("tag"),
        query: query.get("q"),
        from,
        to,
    };

    if !paginated {
        let items = match filter_live_shared(
            &state,
            &snapshot,
            &live_aliases,
            query_scope,
            cwd,
            source_node_id,
            &filter,
        )
        .await
        {
            Ok(v) => v,
            Err(response) => return response,
        };
        return session_page_stream(items, live_aliases, None, &tag, pinned_revision);
    }

    let (items, aliases) = if let Some(entry) = retained {
        entry
    } else {
        let cache_key = (
            pinned_revision,
            pinned_aliases_fp.clone(),
            query_hash.clone(),
        );
        let cached = state
            .session_pages
            .lock()
            .ok()
            .and_then(|mut pages| pages.get(&cache_key, now));
        if let Some(entry) = cached {
            entry
        } else {
            let computed = match filter_live_shared(
                &state,
                &snapshot,
                &live_aliases,
                query_scope,
                cwd,
                source_node_id,
                &filter,
            )
            .await
            {
                Ok(v) => Arc::new(v),
                Err(response) => return response,
            };
            if offset.saturating_add(limit) < computed.len()
                && let Ok(mut pages) = state.session_pages.lock()
            {
                pages.insert(
                    cache_key,
                    Arc::clone(&computed),
                    Arc::clone(&live_aliases),
                    now,
                );
            }
            (computed, live_aliases)
        }
    };

    if raw_cursor.is_some() && offset >= items.len() {
        return error(
            StatusCode::BAD_REQUEST,
            "cursor is invalid for this request",
        );
    }
    let end = offset.saturating_add(limit).min(items.len());
    let next_cursor = (end < items.len()).then(|| {
        encode_cursor(
            &ns_token,
            pinned_revision,
            &pinned_aliases_fp,
            &query_hash,
            end,
        )
    });
    session_page(
        &items[offset..end],
        &aliases,
        next_cursor,
        &tag,
        pinned_revision,
    )
}

pub async fn detail(
    AxumState(state): AxumState<Arc<State>>,
    Path(path): Path<super::params::SessionPath>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> Response {
    let reference = path.reference();
    if !state.options.enabled_agents.contains(&reference.agent_name) {
        return error(
            StatusCode::NOT_FOUND,
            &format!("Unknown agent: {}", reference.agent_name),
        );
    }
    let Ok(permit) = state.details.clone().try_acquire_owned() else {
        return retry("Session details busy; retry later");
    };
    let query = Params::new(raw.as_deref());
    let cursor = query.optional("messageCursor").map(str::to_owned);
    let message_limit = match query.get("messageLimit") {
        None => None,
        Some(raw) => match raw.parse::<usize>() {
            Ok(limit @ 1..=200) => Some(limit),
            _ => {
                return error(
                    StatusCode::BAD_REQUEST,
                    "messageLimit must be between 1 and 200",
                );
            }
        },
    };
    let message_target = match query.get("messageTarget") {
        None => None,
        Some(raw) => match raw.trim().parse::<usize>() {
            Ok(target) => Some(target),
            Err(_) => {
                return error(
                    StatusCode::BAD_REQUEST,
                    "messageTarget must be a non-negative integer",
                );
            }
        },
    };
    let pricing = match state.pricing.snapshot() {
        Ok(snapshot) => snapshot.pricing,
        Err(_) => return retry("Pricing unavailable; retry later"),
    };
    let aliases = state.aliases().await;
    if let Some(target) = message_target {
        match detail_targeted_with_etag(
            state.runtime.clone(),
            pricing.clone(),
            reference.clone(),
            cursor.clone(),
            message_limit,
            target,
            aliases.clone(),
            headers.clone(),
            state.etag_namespace,
            permit,
        )
        .await
        {
            Ok(response) => return response,
            Err(permit) => {
                return super::streaming::detail_with_etag(
                    state.runtime.clone(),
                    pricing,
                    reference,
                    cursor,
                    message_limit,
                    aliases,
                    headers,
                    state.etag_namespace,
                    permit,
                )
                .await;
            }
        }
    }
    super::streaming::detail_with_etag(
        state.runtime.clone(),
        pricing,
        reference,
        cursor,
        message_limit,
        aliases,
        headers,
        state.etag_namespace,
        permit,
    )
    .await
}

const DETAIL_CHUNK_BYTES: usize = 64 * 1024;
const DETAIL_IN_MEMORY_LIMIT: usize = 8 * 1024 * 1024;
const TARGET_PREFIX_MAX_MESSAGES: usize = 400;
const TARGET_PREFIX_MAX_STORED_BYTES: usize = 1_500_000;
const TARGET_WINDOW_CONTEXT_BEFORE: usize = 10;
const TARGET_PAGE_PARTS_BYTES: usize = 256 * 1024;

#[derive(Serialize)]
struct TargetedWireMessageRawParts<'a> {
    id: &'a str,
    role: &'a Role,
    agent: &'a Option<String>,
    time_created: f64,
    time_completed: &'a Option<f64>,
    mode: &'a Option<String>,
    model: &'a Option<String>,
    provider: &'a Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tokens: &'a Option<codesesh_core::model::MessageTokens>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost: &'a Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost_source: &'a Option<CostSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost_breakdown: &'a Option<codesesh_core::pricing::TokenCostBreakdown>,
    parts: &'a serde_json::value::RawValue,
    #[serde(skip_serializing_if = "Option::is_none")]
    subagent_id: &'a Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nickname: &'a Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    automated: &'a Option<bool>,
}

#[derive(Serialize)]
struct TargetedWireDetailFooter {
    #[serde(flatten)]
    head: codesesh_core::wire::WireSessionHead,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_usage: Option<std::collections::BTreeMap<String, f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    project_identity_input_signature: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    project_identity_resolver_revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    smart_tags_classifier_revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    smart_tags_source_updated_at: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail_freshness: Option<codesesh_core::model::DetailFreshness>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message_cursor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message_update: Option<codesesh_core::model::MessageUpdate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message_total: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    file_activity: Option<Vec<codesesh_core::wire::WireSessionFileActivity>>,
}

#[derive(Debug)]
struct TargetedDetailNotReady;
impl std::fmt::Display for TargetedDetailNotReady {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("session detail not ready")
    }
}
impl std::error::Error for TargetedDetailNotReady {}

enum TargetedDetailOutcome {
    Fallback,
    NotModified(String),
    Body {
        data: tempfile::SpooledData,
        etag: String,
        message_offset: usize,
    },
}

fn parse_detail_cursor(encoded: &str) -> Option<(usize, String)> {
    if encoded.is_empty() || encoded.len() > 512 {
        return None;
    }
    let decoded = URL_SAFE_NO_PAD.decode(encoded.trim_end_matches('=')).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
    if value["version"].as_u64() != Some(2) {
        return None;
    }
    let count = value["count"].as_f64()?;
    if count < 0.0 || count.fract() != 0.0 || count > 9_007_199_254_740_991.0 {
        return None;
    }
    let digest = value["digest"].as_str()?;
    if digest.len() != 64
        || !digest
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return None;
    }
    Some((count as usize, digest.to_owned()))
}

fn detail_digest_with_cost_revision(digest: &str, revision: u64) -> String {
    if revision == 0 {
        return digest.to_owned();
    }
    let hash = Sha256::digest(format!("{digest}:pricing:{revision}"));
    let mut hex = String::with_capacity(64);
    for byte in hash {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

fn encode_detail_cursor(count: usize, digest: &str) -> String {
    URL_SAFE_NO_PAD.encode(format!(
        "{{\"version\":2,\"count\":{count},\"digest\":\"{digest}\"}}"
    ))
}

#[allow(clippy::too_many_arguments)]
async fn detail_targeted_with_etag(
    runtime: codesesh_core::runtime::Runtime,
    pricing: codesesh_core::pricing::Pricing,
    reference: SessionReference,
    cursor: Option<String>,
    message_limit: Option<usize>,
    message_target: usize,
    aliases: Arc<HashMap<SessionReference, String>>,
    headers: HeaderMap,
    etag_namespace: uuid::Uuid,
    guard: tokio::sync::OwnedSemaphorePermit,
) -> Result<Response, tokio::sync::OwnedSemaphorePermit> {
    let result = runtime
        .read(move |connection| {
            let _tx = if connection.is_autocommit() {
                Some(connection.unchecked_transaction()?)
            } else {
                None
            };
            let head = codesesh_core::storage::head_from_connection(connection, &reference)?
                .ok_or(TargetedDetailNotReady)?;

            let doc: Option<(i64, String, i64, String)> = connection
                .prepare_cached(
                    "SELECT indexed_message_count,content_hash,indexed_at,detail_version \
                     FROM session_documents WHERE source_node_id=? AND agent_name=? AND session_id=?",
                )?
                .query_map(
                    (
                        reference.source_node_id.as_str(),
                        reference.agent_name.as_str(),
                        reference.session_id.as_str(),
                    ),
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )?
                .next()
                .transpose()?;
            let Some((count_i64, content_hash, indexed_at, detail_version)) = doc else {
                return Err(TargetedDetailNotReady.into());
            };
            let count = usize::try_from(count_i64).unwrap_or(0);
            if count == 0 {
                return Ok(TargetedDetailOutcome::Fallback);
            }

            let stored_tail: Option<String> = connection
                .prepare_cached(
                    "SELECT content_chain_digest FROM messages \
                     WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index=?",
                )?
                .query_map(
                    (
                        reference.source_node_id.as_str(),
                        reference.agent_name.as_str(),
                        reference.session_id.as_str(),
                        (count - 1) as i64,
                    ),
                    |row| row.get::<_, Option<String>>(0),
                )?
                .next()
                .transpose()?
                .flatten();
            if stored_tail.is_none() {
                return Ok(TargetedDetailOutcome::Fallback);
            }

            let cost_revision =
                codesesh_core::storage::session_cost_revision(connection, &reference)?;

            let pending = connection
                .prepare_cached(
                    "SELECT 1 FROM pending_reindex \
                     WHERE source_node_id=? AND agent_name=? AND session_id=?",
                )?
                .query_map(
                    (
                        reference.source_node_id.as_str(),
                        reference.agent_name.as_str(),
                        reference.session_id.as_str(),
                    ),
                    |_| Ok(()),
                )?
                .next()
                .transpose()?
                .is_some();

            let pricing_generation = pricing.generation();
            let alias = aliases.get(&head.reference).map(String::as_str);
            let tag = etag::weak_etag(
                etag_namespace,
                &json!([
                    "session-detail",
                    &head,
                    count,
                    &content_hash,
                    indexed_at,
                    &detail_version,
                    &stored_tail,
                    cost_revision,
                    pending,
                    pricing_generation,
                    &cursor,
                    message_limit,
                    Some(message_target),
                    alias
                ]),
            );
            if etag::matches_if_none_match(&headers, &tag) {
                return Ok(TargetedDetailOutcome::NotModified(tag));
            }

            let mut cursor_start = 0usize;
            let mut cursor_valid = false;
            if let Some((previous_count, expected)) = cursor.as_deref().and_then(parse_detail_cursor)
                && previous_count > 0
                && previous_count <= count
            {
                let actual: Option<String> = connection
                    .prepare_cached(
                        "SELECT content_chain_digest FROM messages \
                         WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index=?",
                    )?
                    .query_map(
                        (
                            reference.source_node_id.as_str(),
                            reference.agent_name.as_str(),
                            reference.session_id.as_str(),
                            (previous_count - 1) as i64,
                        ),
                        |row| row.get::<_, Option<String>>(0),
                    )?
                    .next()
                    .transpose()?
                    .flatten();
                if actual.as_deref().is_some_and(|digest| {
                    detail_digest_with_cost_revision(digest, cost_revision) == expected
                }) {
                    cursor_start = previous_count;
                    cursor_valid = true;
                }
            }

            let effective_target = message_target.min(count - 1);
            let (start, append) = if effective_target < cursor_start {
                (effective_target.saturating_sub(TARGET_WINDOW_CONTEXT_BEFORE), false)
            } else {
                let stored_bytes: i64 = connection.query_row(
                    "SELECT COALESCE(SUM(length(parts_json)), 0) FROM messages \
                     WHERE source_node_id=? AND agent_name=? AND session_id=? \
                       AND message_index>=? AND message_index<=?",
                    (
                        reference.source_node_id.as_str(),
                        reference.agent_name.as_str(),
                        reference.session_id.as_str(),
                        cursor_start as i64,
                        effective_target as i64,
                    ),
                    |row| row.get(0),
                )?;
                if effective_target - cursor_start < TARGET_PREFIX_MAX_MESSAGES
                    && stored_bytes as usize <= TARGET_PREFIX_MAX_STORED_BYTES
                {
                    (cursor_start, cursor_valid)
                } else {
                    (effective_target.saturating_sub(TARGET_WINDOW_CONTEXT_BEFORE), false)
                }
            };

            let effective_limit = message_limit.unwrap_or(200);
            let max_end = (effective_target + 1)
                .max(start.saturating_add(effective_limit))
                .min(count);

            let mut spool = tempfile::spooled_tempfile(DETAIL_IN_MEMORY_LIMIT);
            let mut writer = io::BufWriter::with_capacity(DETAIL_CHUNK_BYTES, &mut spool);
            writer.write_all(b"{\"messages\":[")?;

            let mut stmt = connection.prepare_cached(
                "SELECT message_index,message_id,role,time_created,time_completed,agent,mode,\
                 model,provider,tokens_json,cost,cost_source,parts_json,\
                 parts_format_version,content_chain_digest,subagent_id,nickname,automated \
                 FROM messages \
                 WHERE source_node_id=? AND agent_name=? AND session_id=? \
                   AND message_index>=? AND message_index<? \
                 ORDER BY message_index",
            )?;
            let rows = stmt.query_map(
                (
                    reference.source_node_id.as_str(),
                    reference.agent_name.as_str(),
                    reference.session_id.as_str(),
                    start as i64,
                    max_end as i64,
                ),
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, f64>(3)?,
                        row.get::<_, Option<f64>>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, Option<String>>(6)?,
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, Option<String>>(8)?,
                        row.get::<_, Option<String>>(9)?,
                        row.get::<_, Option<f64>>(10)?,
                        row.get::<_, Option<String>>(11)?,
                        codesesh_core::storage::unpack_body(row.get_ref(12)?)?.into_owned(),
                        row.get::<_, i64>(13)?,
                        row.get::<_, Option<String>>(14)?,
                        row.get::<_, Option<String>>(15)?,
                        row.get::<_, Option<String>>(16)?,
                        row.get::<_, bool>(17)?,
                    ))
                },
            )?;

            let mut emitted = 0usize;
            let mut last_digest: Option<String> = None;
            let mut parts_bytes_after_target = 0usize;
            let mut total_parts_bytes = 0usize;
            let mut first = true;

            for row in rows {
                let (
                    message_index,
                    id,
                    role_str,
                    time_created,
                    time_completed,
                    agent,
                    mode,
                    model,
                    provider,
                    tokens_json,
                    cost,
                    cost_source_str,
                    raw_parts,
                    parts_format_version,
                    next_digest,
                    subagent_id,
                    nickname,
                    automated_bool,
                ) = row?;

                if parts_format_version < 1 || next_digest.is_none() {
                    return Ok(TargetedDetailOutcome::Fallback);
                }
                anyhow::ensure!(
                    message_index == (start + emitted) as i64,
                    "materialized message index is inconsistent"
                );
                let role = match role_str.as_str() {
                    "user" => Role::User,
                    "assistant" => Role::Assistant,
                    "tool" => Role::Tool,
                    _ => anyhow::bail!("invalid message role: {role_str}"),
                };
                let tokens = tokens_json
                    .as_deref()
                    .map(serde_json::from_str)
                    .transpose()?;
                let cost_source = match cost_source_str.as_deref() {
                    Some("recorded") => Some(CostSource::Recorded),
                    Some("estimated") => Some(CostSource::Estimated),
                    _ => None,
                };
                let mut message = Message {
                    cost_inputs: Vec::new(),
                    cost_breakdown: None,
                    id,
                    role,
                    agent,
                    time_created,
                    time_completed,
                    mode,
                    model,
                    provider,
                    tokens,
                    cost,
                    cost_source,
                    parts: Vec::new(),
                    subagent_id,
                    nickname,
                    automated: automated_bool.then_some(true),
                };
                message.cost_breakdown = pricing.message_cost_breakdown(&message);

                if !first {
                    writer.write_all(b",")?;
                }
                first = false;

                let parts_len = raw_parts.len();
                if !codesesh_core::storage::parts_json_has_top_level_image(&raw_parts) {
                    let raw_value = serde_json::value::RawValue::from_string(raw_parts)?;
                    let wire_msg = TargetedWireMessageRawParts {
                        id: &message.id,
                        role: &message.role,
                        agent: &message.agent,
                        time_created: message.time_created,
                        time_completed: &message.time_completed,
                        mode: &message.mode,
                        model: &message.model,
                        provider: &message.provider,
                        tokens: &message.tokens,
                        cost: &message.cost,
                        cost_source: &message.cost_source,
                        cost_breakdown: &message.cost_breakdown,
                        parts: &raw_value,
                        subagent_id: &message.subagent_id,
                        nickname: &message.nickname,
                        automated: &message.automated,
                    };
                    serde_json::to_writer(&mut writer, &wire_msg)?;
                } else {
                    message.parts = serde_json::from_str(&raw_parts)?;
                    let wire_msg = super::wire::message(message)?;
                    serde_json::to_writer(&mut writer, &wire_msg)?;
                }

                total_parts_bytes += parts_len;
                let idx_usize = message_index as usize;
                if idx_usize > effective_target {
                    parts_bytes_after_target += parts_len;
                }
                last_digest = next_digest;
                emitted += 1;

                if idx_usize >= effective_target
                    && (emitted >= effective_limit
                        || parts_bytes_after_target >= TARGET_PAGE_PARTS_BYTES
                        || (idx_usize > effective_target
                            && total_parts_bytes >= TARGET_PAGE_PARTS_BYTES * 2))
                {
                    break;
                }
            }

            let Some(final_digest) = last_digest else {
                return Ok(TargetedDetailOutcome::Fallback);
            };
            let end_count = start + emitted;

            // Unary `+` keeps SQLite on the session primary key instead of scanning idx_file_activity_agent_latest.
            let mut file_stmt = connection.prepare_cached(
                "SELECT project_identity_key,path,kind,count,latest_time \
                 FROM session_file_activity \
                 WHERE source_node_id=? AND agent_name=? AND session_id=? \
                 ORDER BY +latest_time DESC,path",
            )?;
            let file_activity = file_stmt
                .query_map(
                    (
                        reference.source_node_id.as_str(),
                        reference.agent_name.as_str(),
                        reference.session_id.as_str(),
                    ),
                    |row| {
                        Ok(SessionFileActivity {
                            reference: reference.clone(),
                            project_identity_key: row.get(0)?,
                            path: row.get(1)?,
                            kind: row.get(2)?,
                            count: row.get::<_, i64>(3)? as usize,
                            latest_time: row.get(4)?,
                        })
                    },
                )?
                .collect::<Result<Vec<_>, _>>()?;

            let mut detail = codesesh_core::model::SessionDetail {
                message_cursor: Some(encode_detail_cursor(
                    end_count,
                    &detail_digest_with_cost_revision(&final_digest, cost_revision),
                )),
                message_update: Some(if append {
                    codesesh_core::model::MessageUpdate::Append
                } else {
                    codesesh_core::model::MessageUpdate::Reset
                }),
                head: SessionHead {
                    version: None,
                    summary_files: None,
                    recorded_git_remotes: Vec::new(),
                    ..head
                },
                messages: Vec::new(),
                detail_freshness: if pending {
                    codesesh_core::model::DetailFreshness::Stale
                } else {
                    codesesh_core::model::DetailFreshness::Fresh
                },
                file_activity,
            };
            super::decorate(&mut detail.head, &aliases);
            let wire_detail = super::wire::detail(detail)?;
            let footer = TargetedWireDetailFooter {
                head: wire_detail.head,
                model_usage: wire_detail.model_usage,
                project_identity_input_signature: wire_detail.project_identity_input_signature,
                project_identity_resolver_revision: wire_detail.project_identity_resolver_revision,
                smart_tags_classifier_revision: wire_detail.smart_tags_classifier_revision,
                smart_tags_source_updated_at: wire_detail.smart_tags_source_updated_at,
                detail_freshness: wire_detail.detail_freshness,
                message_cursor: wire_detail.message_cursor,
                message_update: wire_detail.message_update,
                message_total: Some(count as f64),
                file_activity: wire_detail.file_activity,
            };
            let footer_bytes = serde_json::to_vec(&footer)?;
            writer.write_all(b"],")?;
            writer.write_all(&footer_bytes[1..])?;
            writer.flush()?;
            drop(writer);
            spool.rewind()?;
            Ok(TargetedDetailOutcome::Body {
                data: spool.into_inner(),
                etag: tag,
                message_offset: start,
            })
        })
        .await;

    let (data, tag, message_offset) = match result {
        Ok(TargetedDetailOutcome::Fallback) => return Err(guard),
        Ok(TargetedDetailOutcome::NotModified(tag)) => return Ok(etag::not_modified(&tag)),
        Ok(TargetedDetailOutcome::Body {
            data,
            etag,
            message_offset,
        }) => (data, etag, message_offset),
        Err(err) if err.is::<codesesh_core::runtime::ReadBusy>() => {
            return Ok(retry("Session details busy; retry later"));
        }
        Err(err) if err.is::<TargetedDetailNotReady>() => {
            return Ok(retry("Session detail not ready; retry later"));
        }
        Err(_) => {
            return Ok(error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load session",
            ));
        }
    };
    // Release the SQLite/spooling concurrency permit before streaming over the network
    // so slow-draining clients cannot starve other detail requests into HTTP 503.
    drop(guard);

    let content_length = match &data {
        tempfile::SpooledData::InMemory(cursor) => Some(cursor.get_ref().len()),
        tempfile::SpooledData::OnDisk(file) => file.metadata().ok().map(|m| m.len() as usize),
    };
    let stream = async_stream::stream! {
        match data {
            tempfile::SpooledData::InMemory(cursor) => {
                let bytes = Bytes::from(cursor.into_inner());
                let mut offset = 0;
                while offset < bytes.len() {
                    let end = (offset + DETAIL_CHUNK_BYTES).min(bytes.len());
                    yield Ok::<_, io::Error>(bytes.slice(offset..end));
                    offset = end;
                }
            }
            tempfile::SpooledData::OnDisk(file) => {
                use futures_util::StreamExt;
                let mut chunks = tokio_util::io::ReaderStream::with_capacity(
                    tokio::fs::File::from_std(file),
                    DETAIL_CHUNK_BYTES,
                );
                while let Some(chunk) = chunks.next().await {
                    yield chunk;
                }
            }
        }
    };
    let mut builder =
        Response::builder().header(header::CONTENT_TYPE, "application/json; charset=UTF-8");
    if let Some(len) = content_length {
        builder = builder.header(header::CONTENT_LENGTH, HeaderValue::from(len));
    }
    let mut response = builder.body(Body::from_stream(stream)).unwrap();
    if message_offset > 0
        && let Ok(value) = HeaderValue::from_str(&message_offset.to_string())
    {
        response
            .headers_mut()
            .insert("x-codesesh-message-offset", value);
    }
    etag::apply_headers(&mut response, &tag);
    Ok(response)
}

pub async fn matches(
    AxumState(state): AxumState<Arc<State>>,
    Path(path): Path<super::params::SessionPath>,
    RawQuery(raw): RawQuery,
) -> Response {
    let reference = path.reference();
    if !state.options.enabled_agents.contains(&reference.agent_name) {
        return error(
            StatusCode::NOT_FOUND,
            &format!("Unknown agent: {}", reference.agent_name),
        );
    }
    let query = Params::new(raw.as_deref());
    let needle = query.get("q").unwrap_or("").trim().to_owned();
    let scope = state.query_scope.clone();
    match state
        .runtime
        .read(move |connection| {
            let Some(head) = codesesh_core::storage::head_from_connection(connection, &reference)?
            else {
                return Ok(None);
            };
            if scope
                .project_scope
                .as_ref()
                .is_some_and(|matcher| !projects::matches_project_scope(&head, matcher))
            {
                return Ok(None);
            }
            if needle.is_empty() {
                return Ok(Some(Vec::new()));
            }
            let message_indices = codesesh_core::search::find_session_message_matches(
                connection, &reference, &needle,
            )?;
            Ok(Some(message_indices))
        })
        .await
    {
        Ok(Some(message_indices)) => {
            Json(SessionMessageMatches { message_indices }).into_response()
        }
        Ok(None) => error(StatusCode::NOT_FOUND, "Session not found"),
        Err(err)
            if err
                .downcast_ref::<codesesh_core::runtime::ReadBusy>()
                .is_some() =>
        {
            retry("Session search busy; retry later")
        }
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to search session messages",
        ),
    }
}

#[derive(Serialize)]
struct BorrowedWireProjectIdentity<'a> {
    kind: codesesh_core::model::ProjectIdentityKind,
    key: &'a str,
    #[serde(rename = "displayName")]
    display_name: &'a str,
}

struct BorrowedSmartTags<'a>(&'a [String]);

impl Serialize for BorrowedSmartTags<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for raw_tag in self.0 {
            let parsed = parse_smart_tag(raw_tag)
                .ok_or_else(|| serde::ser::Error::custom("invalid smart tag"))?;
            seq.serialize_element(&parsed)?;
        }
        seq.end()
    }
}

#[derive(Serialize)]
struct BorrowedWireSessionHead<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary_files: Option<&'a serde_json::Value>,
    reference: &'a SessionReference,
    title: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    display_title: Option<&'a str>,
    directory: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_reference: Option<&'a SessionReference>,
    project_identity: BorrowedWireProjectIdentity<'a>,
    time_created: f64,
    time_updated: f64,
    stats: &'a codesesh_core::model::SessionStats,
    smart_tags: BorrowedSmartTags<'a>,
}

#[derive(Serialize)]
struct BorrowedSessionListPage<'a> {
    sessions: Vec<BorrowedWireSessionHead<'a>>,
    #[serde(rename = "nextCursor", skip_serializing_if = "Option::is_none")]
    next_cursor: Option<&'a str>,
}

struct StreamingSessionSeq<'a> {
    items: &'a [Arc<SessionHead>],
    aliases: &'a HashMap<SessionReference, String>,
}

impl Serialize for StreamingSessionSeq<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = serializer.serialize_seq(Some(self.items.len()))?;
        for head in self.items {
            let borrowed = borrow_wire_head(head, self.aliases)
                .ok_or_else(|| serde::ser::Error::custom("invalid session contract"))?;
            seq.serialize_element(&borrowed)?;
        }
        seq.end()
    }
}

struct StreamingSessionListPage {
    items: Vec<Arc<SessionHead>>,
    aliases: Arc<HashMap<SessionReference, String>>,
    next_cursor: Option<String>,
}

impl Serialize for StreamingSessionListPage {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let len = 1 + usize::from(self.next_cursor.is_some());
        let mut map = serializer.serialize_map(Some(len))?;
        map.serialize_entry(
            "sessions",
            &StreamingSessionSeq {
                items: &self.items,
                aliases: &self.aliases,
            },
        )?;
        if let Some(cursor) = &self.next_cursor {
            map.serialize_entry("nextCursor", cursor)?;
        }
        map.end()
    }
}

fn borrow_wire_head<'a>(
    head: &'a SessionHead,
    aliases: &'a HashMap<SessionReference, String>,
) -> Option<BorrowedWireSessionHead<'a>> {
    let kind = parse_project_kind(&head.project_identity.kind)?;
    let display_title = aliases
        .get(&head.reference)
        .map(String::as_str)
        .or(head.display_title.as_deref());
    Some(BorrowedWireSessionHead {
        version: head.version.as_deref(),
        summary_files: head.summary_files.as_ref(),
        reference: &head.reference,
        title: &head.title,
        display_title,
        directory: &head.directory,
        parent_reference: head.parent_reference.as_ref(),
        project_identity: BorrowedWireProjectIdentity {
            kind,
            key: &head.project_identity.key,
            display_name: &head.project_identity.display_name,
        },
        time_created: head.time_created,
        time_updated: head.time_updated,
        stats: &head.stats,
        smart_tags: BorrowedSmartTags(&head.smart_tags),
    })
}

fn validate_session_heads(items: &[Arc<SessionHead>]) -> bool {
    items.iter().all(|head| {
        parse_project_kind(&head.project_identity.kind).is_some()
            && head
                .smart_tags
                .iter()
                .all(|raw_tag| parse_smart_tag(raw_tag).is_some())
    })
}

fn parse_project_kind(raw: &str) -> Option<codesesh_core::model::ProjectIdentityKind> {
    use codesesh_core::model::ProjectIdentityKind;
    match raw {
        "git_remote" => Some(ProjectIdentityKind::GitRemote),
        "git_common_dir" => Some(ProjectIdentityKind::GitCommonDir),
        "manifest_path" => Some(ProjectIdentityKind::ManifestPath),
        "synthetic" => Some(ProjectIdentityKind::Synthetic),
        "path" => Some(ProjectIdentityKind::Path),
        "loose" => Some(ProjectIdentityKind::Loose),
        _ => None,
    }
}

fn parse_smart_tag(raw: &str) -> Option<codesesh_core::model::SmartTag> {
    use codesesh_core::model::SmartTag;
    match raw {
        "bugfix" => Some(SmartTag::Bugfix),
        "refactoring" => Some(SmartTag::Refactoring),
        "feature-dev" => Some(SmartTag::FeatureDev),
        "testing" => Some(SmartTag::Testing),
        "docs" => Some(SmartTag::Docs),
        "git-ops" => Some(SmartTag::GitOps),
        "build-deploy" => Some(SmartTag::BuildDeploy),
        "exploration" => Some(SmartTag::Exploration),
        "planning" => Some(SmartTag::Planning),
        _ => None,
    }
}

fn session_page_stream(
    items: Vec<Arc<SessionHead>>,
    aliases: Arc<HashMap<SessionReference, String>>,
    next_cursor: Option<String>,
    tag: &str,
    revision: u64,
) -> Response {
    if !validate_session_heads(&items) {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Invalid session contract",
        );
    }
    let payload = StreamingSessionListPage {
        items,
        aliases,
        next_cursor,
    };
    let mut response = super::streaming::json_stream_with_guard(payload, ());
    if let Ok(value) = axum::http::HeaderValue::from_str(&revision.to_string()) {
        response.headers_mut().insert("x-codesesh-revision", value);
    }
    etag::apply_headers(&mut response, tag);
    response
}

fn session_page(
    items: &[Arc<SessionHead>],
    aliases: &HashMap<SessionReference, String>,
    next_cursor: Option<String>,
    tag: &str,
    revision: u64,
) -> Response {
    if !validate_session_heads(items) {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Invalid session contract",
        );
    }
    let mut borrowed = Vec::with_capacity(items.len());
    for head in items {
        let Some(wire_head) = borrow_wire_head(head, aliases) else {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Invalid session contract",
            );
        };
        borrowed.push(wire_head);
    }
    let payload = BorrowedSessionListPage {
        sessions: borrowed,
        next_cursor: next_cursor.as_deref(),
    };
    let mut bytes = Vec::with_capacity(items.len() * 640 + 64);
    if serde_json::to_writer(&mut bytes, &payload).is_err() {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to serialize response",
        );
    }
    let len = bytes.len();
    let mut response = Response::builder()
        .header(
            axum::http::header::CONTENT_TYPE,
            "application/json; charset=UTF-8",
        )
        .header(
            axum::http::header::CONTENT_LENGTH,
            axum::http::HeaderValue::from(len),
        )
        .body(axum::body::Body::from(bytes))
        .unwrap();
    if let Ok(value) = axum::http::HeaderValue::from_str(&revision.to_string()) {
        response.headers_mut().insert("x-codesesh-revision", value);
    }
    etag::apply_headers(&mut response, tag);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use codesesh_core::{
        agents::{ParsedSession, parse_codex},
        pricing::Pricing,
        runtime::Runtime,
        state::StateStore,
        storage::Cache,
    };

    #[test]
    fn resolve_window_treats_days_zero_as_unbounded() {
        let options = super::super::Options {
            token: None,
            hosts: vec!["127.0.0.1".into()],
            port: 0,
            tls: false,
            trust_proxy: false,
            public_origin: None,
            loopback_authority: true,
            default_from: Some(1_700_000_000_000.0),
            default_to: None,
            default_days: Some(7),
            enabled_agents: vec!["codex".into()],
            cwd: None,
        };
        let (from, to) = resolve_window(&Params::new(Some("days=0")), &options).unwrap();
        assert_eq!(from, None);
        assert_eq!(to, None);
    }

    #[tokio::test]
    async fn detail_message_target_returns_windowed_slice_with_valid_continuation_cursor() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("rollout.jsonl");
        let mut lines = String::from(
            "{\"timestamp\":\"2026-09-01T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/fixture\"}}\n",
        );
        for index in 0..450 {
            let minute = index / 60;
            let second = index % 60;
            let _ = writeln!(
                lines,
                "{{\"timestamp\":\"2026-09-01T10:{minute:02}:{second:02}Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"text\":\"Message {index}\"}}]}}}}"
            );
        }
        std::fs::write(&source, lines).unwrap();
        let data = parse_codex(&source, &Default::default(), &Pricing::bundled())
            .unwrap()
            .unwrap();
        let reference = data.head.reference.clone();
        let mut sessions = [ParsedSession {
            head: data.head.clone(),
            detail: data,
            source,
        }];
        let path = dir.path().join("cache.db");
        let mut writer = Cache::open(Some(&path)).unwrap();
        writer.publish(&mut sessions).unwrap();
        let runtime = Runtime::start(path, vec![], 1).await.unwrap();
        let state = Arc::new(State::new(
            runtime.clone(),
            codesesh_core::pricing::PricingController::load(dir.path()),
            Some(StateStore::memory().unwrap()),
            super::super::Options {
                token: None,
                hosts: vec!["127.0.0.1".into()],
                port: 0,
                tls: false,
                trust_proxy: false,
                public_origin: None,
                loopback_authority: true,
                default_from: None,
                default_to: None,
                default_days: Some(0),
                enabled_agents: vec!["codex".into()],
                cwd: None,
            },
        ));

        let session_path: super::super::params::SessionPath = serde_json::from_value(json!({
            "agent": reference.agent_name,
            "id": reference.session_id,
        }))
        .unwrap();
        let response = detail(
            AxumState(state.clone()),
            Path(session_path),
            RawQuery(Some("messageTarget=420&messageLimit=20".into())),
            HeaderMap::new(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let offset: usize = response
            .headers()
            .get("x-codesesh-message-offset")
            .unwrap()
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(offset, 420 - TARGET_WINDOW_CONTEXT_BEFORE);
        let body: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 20);
        let cursor = body["message_cursor"].as_str().unwrap();

        // Following the returned message_cursor via the standard streaming detail handler
        // must seamlessly append the remaining messages starting at offset + 20.
        let next_path: super::super::params::SessionPath = serde_json::from_value(json!({
            "agent": reference.agent_name,
            "id": reference.session_id,
        }))
        .unwrap();
        let next = detail(
            AxumState(state),
            Path(next_path),
            RawQuery(Some(format!("messageCursor={cursor}&messageLimit=50"))),
            HeaderMap::new(),
        )
        .await;
        assert_eq!(next.status(), StatusCode::OK);
        let next_body: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(next.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(next_body["message_update"], "append");
        assert_eq!(
            next_body["messages"].as_array().unwrap().len(),
            450 - (offset + 20)
        );
    }

    #[tokio::test]
    async fn targeted_detail_releases_semaphore_before_streaming_and_unpaginated_list_matches_paginated()
     {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("rollout.jsonl");
        let mut lines = String::from(
            "{\"timestamp\":\"2026-09-01T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/fixture\"}}\n",
        );
        for index in 0..450 {
            let minute = index / 60;
            let second = index % 60;
            let _ = writeln!(
                lines,
                "{{\"timestamp\":\"2026-09-01T10:{minute:02}:{second:02}Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"text\":\"Message {index}\"}}]}}}}"
            );
        }
        std::fs::write(&source, lines).unwrap();
        let data = parse_codex(&source, &Default::default(), &Pricing::bundled())
            .unwrap()
            .unwrap();
        let reference = data.head.reference.clone();
        let mut sessions = [ParsedSession {
            head: data.head.clone(),
            detail: data,
            source,
        }];
        let path = dir.path().join("cache.db");
        let mut writer = Cache::open(Some(&path)).unwrap();
        writer.publish(&mut sessions).unwrap();
        let runtime = Runtime::start(path, vec![], 2).await.unwrap();
        let state = Arc::new(State::new(
            runtime.clone(),
            codesesh_core::pricing::PricingController::load(dir.path()),
            Some(StateStore::memory().unwrap()),
            super::super::Options {
                token: None,
                hosts: vec!["127.0.0.1".into()],
                port: 0,
                tls: false,
                trust_proxy: false,
                public_origin: None,
                loopback_authority: true,
                default_from: None,
                default_to: None,
                default_days: Some(0),
                enabled_agents: vec!["codex".into()],
                cwd: None,
            },
        ));

        let make_path = || -> super::super::params::SessionPath {
            serde_json::from_value(json!({
                "agent": reference.agent_name,
                "id": reference.session_id,
            }))
            .unwrap()
        };

        // Hold two targeted detail response bodies unread (matching Semaphore::new(2));
        // a 3rd request must still return 200 OK instead of 503.
        let r1 = detail(
            AxumState(state.clone()),
            Path(make_path()),
            RawQuery(Some("messageTarget=420&messageLimit=20".into())),
            HeaderMap::new(),
        )
        .await;
        let r2 = detail(
            AxumState(state.clone()),
            Path(make_path()),
            RawQuery(Some("messageTarget=420&messageLimit=20".into())),
            HeaderMap::new(),
        )
        .await;
        let r3 = detail(
            AxumState(state.clone()),
            Path(make_path()),
            RawQuery(Some("messageTarget=420&messageLimit=20".into())),
            HeaderMap::new(),
        )
        .await;
        assert_eq!(r1.status(), StatusCode::OK);
        assert_eq!(r2.status(), StatusCode::OK);
        assert_eq!(r3.status(), StatusCode::OK);
        drop((r1, r2, r3));

        // Unpaginated streaming list must produce byte-identical JSON to paginated list.
        let unpaginated = list(
            AxumState(state.clone()),
            RawQuery(Some("days=0".into())),
            HeaderMap::new(),
        )
        .await;
        let paginated = list(
            AxumState(state),
            RawQuery(Some("days=0&limit=50".into())),
            HeaderMap::new(),
        )
        .await;
        assert_eq!(unpaginated.status(), StatusCode::OK);
        assert_eq!(paginated.status(), StatusCode::OK);
        let b1 = axum::body::to_bytes(unpaginated.into_body(), usize::MAX)
            .await
            .unwrap();
        let b2 = axum::body::to_bytes(paginated.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(b1, b2);
    }
}
