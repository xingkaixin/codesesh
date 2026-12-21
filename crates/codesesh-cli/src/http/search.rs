use super::{State, decorate, decorate_wire, decorate_wire_tags, error, etag, params::Params};
use axum::{
    Json,
    extract::{RawQuery, State as AxumState},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use codesesh_core::{
    model::{SessionReference, SmartTag},
    search::{self, FileActivityOptions, SearchOptions, SearchResult},
    state::normalize_session_tag,
    wire::SearchResultParent,
};
use serde_json::json;
use std::{collections::HashSet, sync::Arc};

pub async fn search(
    AxumState(state): AxumState<Arc<State>>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> Response {
    let params = Params::new(raw.as_deref());
    let limit = match params.limit(50, 100) {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    let project = match params.project() {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    let (from, to) = match params.window(&state.options) {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    if params.get("agent").is_some_and(|a| !state.known(a)) {
        return Json(json!({"results":[]})).into_response();
    }
    let query = params.get("q").unwrap_or("").trim().to_owned();
    let num = |key| {
        params
            .optional(key)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    let mut smart_tags = Vec::new();
    let mut custom_tags = Vec::new();
    for raw_tag in params.values(&["tag", "tags", "signal"]) {
        let lower = raw_tag.trim().to_lowercase();
        if SmartTag::parse(&lower).is_some() {
            if !smart_tags.contains(&lower) {
                smart_tags.push(lower);
            }
        } else if let Some(normalized) = normalize_session_tag(&raw_tag)
            && !custom_tags.contains(&normalized)
        {
            custom_tags.push(normalized);
        }
    }
    let options = SearchOptions {
        agent: params.get("agent").map(|v| v.trim().to_lowercase()),
        project: params.optional("project").map(str::to_owned),
        project_kind: project.map(|(k, _)| k.to_owned()),
        project_key: project.map(|(_, k)| k.to_owned()),
        cwd: params.optional("cwd").map(str::to_owned),
        query_scope: Some(state.scope(params.optional("sourceNodeId"))),
        tags: smart_tags,
        custom_tags,
        tools: params
            .values(&["tool", "tools"])
            .into_iter()
            .map(|v| v.to_lowercase())
            .collect(),
        file: params
            .get("file")
            .or_else(|| params.get("path"))
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned),
        file_kind: kind(
            params
                .get("fileKind")
                .or_else(|| params.get("fileActivity")),
        ),
        cost_min: num("costMin"),
        cost_max: num("costMax"),
        from,
        to,
        limit: Some(limit),
        ..Default::default()
    };
    let (aliases, aliases_fp) = state.aliases_with_fingerprint().await;
    let (tags, tags_fp) = state.tags_with_fingerprint().await;
    let snapshot = state.runtime.snapshot_view();
    let tag = etag::weak_etag(
        state.etag_namespace,
        &json!([
            "search",
            snapshot.revision,
            snapshot.analytics_revision,
            aliases_fp.as_str(),
            tags_fp.as_str(),
            raw.as_deref()
        ]),
    );
    if etag::matches_if_none_match(&headers, &tag) {
        return etag::not_modified(&tag);
    }
    let query_scope = state.scope(params.optional("sourceNodeId"));
    let result = state
        .runtime
        .read_snapshot(move |conn, heads| {
            let parsed = search::parse_query(&query);
            let mut required_custom_tags = options.custom_tags.clone();
            for custom_tag in &parsed.filters.custom_tags {
                if !required_custom_tags.contains(custom_tag) {
                    required_custom_tags.push(custom_tag.clone());
                }
            }
            let custom_tag_matches: Option<HashSet<SessionReference>> =
                if required_custom_tags.is_empty() {
                    None
                } else {
                    Some(
                        tags.iter()
                            .filter(|(_, session_tags)| {
                                required_custom_tags
                                    .iter()
                                    .all(|req| session_tags.contains(req))
                            })
                            .map(|(reference, _)| reference.clone())
                            .collect(),
                    )
                };
            if custom_tag_matches.as_ref().is_some_and(HashSet::is_empty) {
                return Ok(Vec::new());
            }
            let uses_sql_search = !parsed.text.is_empty()
                || options.model.is_some()
                || parsed.filters.model.is_some()
                || options.file.is_some()
                || parsed.filters.file.is_some()
                || options.file_kind.is_some()
                || parsed.filters.file_kind.is_some()
                || !options.tools.is_empty()
                || !parsed.filters.tools.is_empty();
            let scoped: Vec<_> = if uses_sql_search {
                Vec::new()
            } else {
                heads
                    .iter()
                    .map(Arc::as_ref)
                    .filter(|s| super::matches_scope(s, &query_scope))
                    .collect()
            };
            let mut search_options = options.clone();
            search_options.allowed_references = custom_tag_matches
                .as_ref()
                .map(|allowed| allowed.iter().cloned().collect());
            let ranked = if uses_sql_search {
                search::execute_with_snapshot(conn, &query, &search_options, &[])?
            } else {
                let snapshot = scoped
                    .iter()
                    .filter(|s| {
                        custom_tag_matches
                            .as_ref()
                            .is_none_or(|allowed| allowed.contains(&s.reference))
                    })
                    .map(|s| (*s).clone())
                    .collect::<Vec<_>>();
                search::execute_with_snapshot(conn, &query, &search_options, &snapshot)?
            };
            let needle = parsed.text.trim().to_lowercase();
            let mut candidates = Vec::new();
            if !needle.is_empty() {
                for (reference, alias) in aliases.iter() {
                    if !alias.to_lowercase().contains(&needle) {
                        continue;
                    }
                    if custom_tag_matches
                        .as_ref()
                        .is_some_and(|allowed| !allowed.contains(reference))
                    {
                        continue;
                    }
                    if let Some(session) =
                        codesesh_core::storage::head_from_connection(conn, reference)?
                        && super::matches_scope(&session, &query_scope)
                    {
                        candidates.push(SearchResult {
                            reference: reference.clone(),
                            snippet: format!("Alias · {}", session.directory),
                            session,
                            snippet_highlights: vec![],
                            match_type: "title".into(),
                            message_index: None,
                        });
                    }
                }
            }
            let mut alias_options = options.clone();
            alias_options.allowed_references = custom_tag_matches
                .as_ref()
                .map(|allowed| allowed.iter().cloned().collect());
            let mut alias_results = if candidates.is_empty() {
                Vec::new()
            } else {
                let needs_inclusive_costs = options.cost_min.is_some()
                    || options.cost_max.is_some()
                    || parsed.filters.cost_min.is_some()
                    || parsed.filters.cost_max.is_some();
                if needs_inclusive_costs {
                    let snapshot = codesesh_core::storage::snapshot_from_connection(conn)?
                        .into_iter()
                        .filter(|s| super::matches_scope(s, &query_scope))
                        .collect::<Vec<_>>();
                    search::filter_candidates(conn, candidates, &query, &alias_options, &snapshot)?
                } else {
                    search::filter_candidates(conn, candidates, &query, &alias_options, &[])?
                }
            };
            alias_results.sort_by(|a, b| {
                b.session
                    .time_updated
                    .total_cmp(&a.session.time_updated)
                    .then_with(|| {
                        (
                            &a.reference.source_node_id,
                            &a.reference.agent_name,
                            &a.reference.session_id,
                        )
                            .cmp(&(
                                &b.reference.source_node_id,
                                &b.reference.agent_name,
                                &b.reference.session_id,
                            ))
                    })
            });
            let merged = merge(ranked, alias_results, limit);
            let mut values = Vec::with_capacity(merged.len());
            for mut result in merged {
                decorate(&mut result.session, &aliases);
                let parent = if let Some(reference) = result.session.parent_reference.as_ref() {
                    let stored;
                    let head = if uses_sql_search {
                        stored = codesesh_core::storage::head_from_connection(conn, reference)?;
                        stored
                            .as_ref()
                            .filter(|head| super::matches_scope(head, &query_scope))
                    } else {
                        scoped.iter().copied().find(|s| s.reference == *reference)
                    };
                    head.map(|head| SearchResultParent {
                        reference: reference.clone(),
                        title: aliases.get(reference).unwrap_or(&head.title).clone(),
                    })
                } else {
                    None
                };
                let mut wire_result = super::wire::search_result(result, parent)?;
                decorate_wire_tags(&mut wire_result.session.session, &tags);
                values.push(wire_result);
            }
            Ok(values)
        })
        .await;
    match result {
        Ok(results) => {
            let mut response = Json(json!({"results":results})).into_response();
            etag::apply_headers(&mut response, &tag);
            response
        }
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to search sessions",
        ),
    }
}

pub async fn file_activity(
    AxumState(state): AxumState<Arc<State>>,
    RawQuery(raw): RawQuery,
) -> Response {
    let params = Params::new(raw.as_deref());
    let limit = match params.limit(50, 200) {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    let project = match params.project() {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    let (from, to) = match params.window(&state.options) {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    if params.get("agent").is_some_and(|a| !state.known(a)) {
        return Json(json!({"activity":[]})).into_response();
    }
    let cwd = params.optional("cwd").map(str::to_owned);
    let options = FileActivityOptions {
        agent: params.get("agent").map(|v| v.trim().to_lowercase()),
        session_id: params.optional("sessionId").map(str::to_owned),
        project_kind: project.map(|(k, _)| k.to_owned()),
        project_key: project.map(|(_, k)| k.to_owned()),
        project: params.optional("project").map(str::to_owned),
        query_scope: Some(state.scope(params.optional("sourceNodeId"))),
        path: params.optional("path").map(str::to_owned),
        kind: kind(params.optional("kind")),
        from,
        to,
        limit: Some(limit),
        ..Default::default()
    };
    let aliases = state.aliases().await;
    let tags = state.tags().await;
    match state
        .runtime
        .read(move |conn| {
            let mut options = options;
            options.project_scope = cwd
                .as_deref()
                .map(codesesh_core::projects::create_project_scope_matcher);
            let mut activity = search::list_file_activity(conn, &options)?;
            for a in &mut activity {
                decorate_wire(&mut a.session, &aliases, &tags);
            }
            Ok(activity)
        })
        .await
    {
        Ok(activity) => Json(json!({"activity":activity})).into_response(),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to load file activity",
        ),
    }
}
fn kind(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|v| matches!(*v, "read" | "edit" | "write" | "delete"))
        .map(str::to_owned)
}
fn merge(ranked: Vec<SearchResult>, aliases: Vec<SearchResult>, limit: usize) -> Vec<SearchResult> {
    let mut seen = HashSet::new();
    let ranked: Vec<_> = ranked
        .into_iter()
        .filter(|r| seen.insert(r.reference.clone()))
        .collect();
    let aliases: Vec<_> = aliases
        .into_iter()
        .filter(|r| seen.insert(r.reference.clone()))
        .collect();
    let quota = if ranked.is_empty() {
        limit
    } else if aliases.is_empty() {
        0
    } else {
        (limit / 4).max(1).min(limit.saturating_sub(1))
    };
    let mut ranked = ranked.into_iter();
    let mut aliases = aliases.into_iter();
    let mut result: Vec<_> = ranked.by_ref().take(limit - quota).collect();
    result.extend(aliases.by_ref().take(quota));
    result.extend(ranked.take(limit.saturating_sub(result.len())));
    result.extend(aliases.take(limit.saturating_sub(result.len())));
    result
}
