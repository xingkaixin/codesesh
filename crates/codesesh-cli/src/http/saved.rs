use super::{State, decorate_wire, error, etag, params::Params};
use axum::{
    Json,
    body::Bytes,
    extract::{Path, RawQuery, State as AxumState},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use codesesh_core::{
    model::SessionReference,
    state::{
        BookmarkRecord, CustomTagSummary, MAX_SESSION_TAG_LENGTH, StateStore,
        materialize_bookmarks, normalize_session_alias, normalize_session_tag,
        normalize_session_tags, parse_bookmark_import, parse_bookmark_reference,
    },
    wire::BookmarkView,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

async fn perform<T: Send + 'static>(
    state: &State,
    f: impl FnOnce(&mut StateStore) -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    let saved = state.saved.clone();
    tokio::task::spawn_blocking(move || {
        let mut store = saved
            .lock()
            .map_err(|_| anyhow::anyhow!("state lock poisoned"))?;
        f(store
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("SQLite state database is unavailable"))?)
    })
    .await?
}
fn unavailable(alias: bool) -> Response {
    error(
        StatusCode::SERVICE_UNAVAILABLE,
        if alias {
            "Session alias storage is unavailable"
        } else {
            "Bookmark storage is unavailable"
        },
    )
}
fn tags_unavailable() -> Response {
    error(
        StatusCode::SERVICE_UNAVAILABLE,
        "Session tag storage is unavailable",
    )
}
fn invalid() -> Response {
    error(StatusCode::BAD_REQUEST, "Invalid bookmark payload")
}
fn known(state: &State, reference: &SessionReference) -> Result<(), String> {
    if state.known(&reference.agent_name) {
        Ok(())
    } else {
        Err(format!("Unknown agent: {}", reference.agent_name))
    }
}
async fn materialize(state: &State, records: Vec<BookmarkRecord>) -> anyhow::Result<Value> {
    let known: HashSet<_> = codesesh_core::agents::catalog(0)
        .into_iter()
        .map(|a| a.name)
        .collect();
    let snapshot = state.runtime.snapshot();
    let wanted: HashSet<SessionReference> = records.iter().map(|r| r.reference.clone()).collect();
    let mut by_ref = HashMap::with_capacity(wanted.len());
    if !wanted.is_empty() {
        for head in snapshot.iter() {
            if wanted.contains(&head.reference) {
                by_ref.insert(head.reference.clone(), (**head).clone());
                if by_ref.len() == wanted.len() {
                    break;
                }
            }
        }
        let missing: Vec<SessionReference> = wanted
            .into_iter()
            .filter(|r| !by_ref.contains_key(r))
            .collect();
        if !missing.is_empty() {
            let loaded = state
                .runtime
                .read(move |conn| {
                    missing
                        .iter()
                        .filter_map(|r| {
                            match codesesh_core::storage::head_from_connection(conn, r) {
                                Ok(Some(head)) => Some(Ok((r.clone(), head))),
                                Ok(None) => None,
                                Err(e) => Some(Err(e)),
                            }
                        })
                        .collect::<anyhow::Result<Vec<_>>>()
                })
                .await?;
            for (r, head) in loaded {
                by_ref.insert(r, head);
            }
        }
    }
    let mut views = materialize_bookmarks(&records, &HashMap::new(), &known, |refs| {
        Ok(refs
            .iter()
            .filter_map(|r| by_ref.get(r).map(|head| (r.clone(), head.clone())))
            .collect())
    })?;
    let aliases = state.aliases().await;
    let tags = state.tags().await;
    for view in &mut views {
        match view {
            BookmarkView::Available(view) => decorate_wire(&mut view.session, &aliases, &tags),
            BookmarkView::Unavailable(view) => {
                view.display_title = aliases.get(&view.bookmark.reference).cloned();
                view.custom_tags = tags
                    .get(&view.bookmark.reference)
                    .filter(|session_tags| !session_tags.is_empty())
                    .cloned();
            }
        }
    }
    Ok(json!({"bookmarks":views,"storageAvailable":true}))
}
pub async fn list(AxumState(state): AxumState<Arc<State>>, headers: HeaderMap) -> Response {
    let snapshot_rev = state.runtime.snapshot_view().revision;
    let (stamp, (_, aliases_fp)) = state.state_stamp_and_aliases().await;
    let (_, tags_fp) = state.tags_with_fingerprint().await;
    let tag = stamp.map(|stamp| {
        etag::weak_etag(
            state.etag_namespace,
            &json!([
                "bookmarks",
                snapshot_rev,
                stamp.0,
                stamp.1,
                aliases_fp.as_str(),
                tags_fp.as_str()
            ]),
        )
    });
    if let Some(ref tag) = tag
        && etag::matches_if_none_match(&headers, tag)
    {
        return etag::not_modified(tag);
    }
    match perform(&state, |s| s.list_bookmarks()).await {
        Ok(records) => match materialize(&state, records).await {
            Ok(v) => {
                let mut response = Json(v).into_response();
                if let Some(ref tag) = tag {
                    etag::apply_headers(&mut response, tag);
                }
                response
            }
            Err(_) => error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load bookmarks",
            ),
        },
        Err(_) => unavailable(false),
    }
}
pub async fn put(AxumState(state): AxumState<Arc<State>>, bytes: Bytes) -> Response {
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let Some(reference) = parse_bookmark_reference(&body) else {
        return invalid();
    };
    if let Err(e) = known(&state, &reference) {
        return error(StatusCode::BAD_REQUEST, &e);
    }
    match perform(&state, move |s| s.upsert_bookmark(&reference)).await {
        Ok(record) => Json(json!({"bookmark":record,"storageAvailable":true})).into_response(),
        Err(_) => unavailable(false),
    }
}
pub async fn import(AxumState(state): AxumState<Arc<State>>, bytes: Bytes) -> Response {
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let Some(values) = body.as_array() else {
        return invalid();
    };
    let Some(mut records): Option<Vec<_>> = values
        .iter()
        .map(|v| parse_bookmark_import(v, chrono::Utc::now().timestamp_millis()))
        .collect()
    else {
        return invalid();
    };
    let count = records.len();
    records.retain(|b| state.known(&b.reference.agent_name));
    let skipped = count - records.len();
    match perform(&state, move |s| s.import_bookmarks(&records)).await {
        Ok(records) => match materialize(&state, records).await {
            Ok(mut v) => {
                if skipped > 0 {
                    v["skippedUnknownAgents"] = json!(skipped);
                }
                Json(v).into_response()
            }
            Err(_) => error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load bookmarks",
            ),
        },
        Err(_) => unavailable(false),
    }
}
pub async fn delete(
    AxumState(state): AxumState<Arc<State>>,
    Path(path): Path<super::params::SessionPath>,
) -> Response {
    let reference = path.reference();
    if let Err(e) = known(&state, &reference) {
        return error(StatusCode::BAD_REQUEST, &e);
    }
    match perform(&state, move |s| s.delete_bookmark(&reference)).await {
        Ok(()) => Json(json!({"ok":true,"storageAvailable":true})).into_response(),
        Err(_) => unavailable(false),
    }
}
pub async fn alias_put(
    AxumState(state): AxumState<Arc<State>>,
    Path(path): Path<super::params::SessionPath>,
    bytes: Bytes,
) -> Response {
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let Some(alias) = body["alias"].as_str() else {
        return error(StatusCode::BAD_REQUEST, "Invalid session alias payload");
    };
    let reference = path.reference();
    if let Err(e) = known(&state, &reference) {
        return error(StatusCode::BAD_REQUEST, &e);
    }
    let Some(alias) = normalize_session_alias(alias) else {
        return error(
            StatusCode::BAD_REQUEST,
            "Session alias must be non-empty and at most 160 characters",
        );
    };
    match perform(&state, move |s| s.upsert_alias(&reference, &alias)).await {
        Ok(alias) => {
            state.invalidate_aliases();
            Json(json!({"alias":alias})).into_response()
        }
        Err(_) => unavailable(true),
    }
}
pub async fn alias_delete(
    AxumState(state): AxumState<Arc<State>>,
    Path(path): Path<super::params::SessionPath>,
) -> Response {
    let reference = path.reference();
    if let Err(e) = known(&state, &reference) {
        return error(StatusCode::BAD_REQUEST, &e);
    }
    match perform(&state, move |s| s.delete_alias(&reference)).await {
        Ok(()) => {
            state.invalidate_aliases();
            Json(json!({"ok":true})).into_response()
        }
        Err(_) => unavailable(true),
    }
}
pub async fn tags_list(
    AxumState(state): AxumState<Arc<State>>,
    RawQuery(raw): RawQuery,
) -> Response {
    if perform(&state, |_| Ok(())).await.is_err() {
        return tags_unavailable();
    }
    let params = Params::new(raw.as_deref());
    let scope = state.scope(params.optional("sourceNodeId"));
    let all_tags = state.tags().await;
    let snapshot = state.runtime.snapshot();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for head in snapshot.iter() {
        if !super::matches_scope(head, &scope) {
            continue;
        }
        if let Some(session_tags) = all_tags.get(&head.reference) {
            for tag in session_tags {
                *counts.entry(tag.clone()).or_insert(0) += 1;
            }
        }
    }
    let mut tags: Vec<CustomTagSummary> = counts
        .into_iter()
        .map(|(tag, count)| CustomTagSummary { tag, count })
        .collect();
    tags.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.tag.cmp(&b.tag)));
    Json(json!({"tags": tags, "storageAvailable": true})).into_response()
}
pub async fn tags_put(
    AxumState(state): AxumState<Arc<State>>,
    Path(path): Path<super::params::SessionPath>,
    bytes: Bytes,
) -> Response {
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let Some(raw_tags) = body["tags"].as_array() else {
        return error(StatusCode::BAD_REQUEST, "Invalid session tags payload");
    };
    let Some(tags): Option<Vec<String>> = raw_tags
        .iter()
        .map(|value| value.as_str().map(str::to_owned))
        .collect()
    else {
        return error(StatusCode::BAD_REQUEST, "Invalid session tags payload");
    };
    let reference = path.reference();
    if let Err(e) = known(&state, &reference) {
        return error(StatusCode::BAD_REQUEST, &e);
    }
    let normalized = match normalize_session_tags(&tags) {
        Ok(tags) => tags,
        Err(_) => {
            return error(
                StatusCode::BAD_REQUEST,
                &format!(
                    "Session tags must be non-empty, at most {MAX_SESSION_TAG_LENGTH} characters, contain no commas, and not match built-in smart tags"
                ),
            );
        }
    };
    match perform(&state, move |s| s.set_session_tags(&reference, &normalized)).await {
        Ok(tags) => {
            state.invalidate_tags();
            Json(json!({"tags": tags, "storageAvailable": true})).into_response()
        }
        Err(_) => tags_unavailable(),
    }
}
pub async fn tags_delete(
    AxumState(state): AxumState<Arc<State>>,
    Path(path): Path<super::params::SessionTagPath>,
) -> Response {
    let (reference, raw_tag) = path.into_parts();
    if let Err(e) = known(&state, &reference) {
        return error(StatusCode::BAD_REQUEST, &e);
    }
    let Some(tag) = normalize_session_tag(&raw_tag) else {
        return error(
            StatusCode::BAD_REQUEST,
            &format!(
                "Session tag must be non-empty, at most {MAX_SESSION_TAG_LENGTH} characters, contain no commas, and not match built-in smart tags"
            ),
        );
    };
    match perform(&state, move |s| s.delete_session_tag(&reference, &tag)).await {
        Ok(_) => {
            state.invalidate_tags();
            Json(json!({"ok": true, "storageAvailable": true})).into_response()
        }
        Err(_) => tags_unavailable(),
    }
}
