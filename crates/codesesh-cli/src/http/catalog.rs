use super::{State, decorate_wire, error, etag, params::Params};
use axum::{
    Extension, Json,
    extract::{RawQuery, State as AxumState},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use codesesh_core::{
    analytics,
    session_list::{self, PaginationError},
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Condvar, Mutex},
    time::Instant,
};

#[derive(Default, serde::Serialize)]
struct QueryTimings {
    read_wait_ms: f64,
    heads_ms: f64,
    cost_facts_ms: f64,
    build_ms: f64,
    #[serde(flatten)]
    dashboard: analytics::DashboardTimings,
    cache_hit: bool,
}

fn log_query(
    context: crate::logging::LogContext,
    route: &str,
    started: Instant,
    timings: QueryTimings,
) {
    let Some(logger) = crate::logging::current() else {
        return;
    };
    let duration_ms = started.elapsed().as_secs_f64() * 1000.0;
    let mut data = serde_json::to_value(timings).unwrap();
    data["duration_ms"] = json!(duration_ms);
    data["route"] = json!(route);
    let logger = logger.with_context(context);
    // Keep routine polling at debug level and expose slow loads in normal logs.
    if duration_ms >= 500.0 {
        logger.info("perf.query", &data);
    } else {
        logger.debug("perf.query", &data);
    }
}

pub(super) const ANALYTICS_REVISION_QUERY: &str = concat!(
    "SELECT CAST(COALESCE((SELECT value FROM cache_meta ",
    "WHERE key='analytics_revision'), '0') AS INTEGER)"
);

enum InFlightState<T> {
    Running,
    Ready(T),
    Failed(String),
}

struct InFlight<T> {
    state: Mutex<InFlightState<T>>,
    done: Condvar,
}

impl<T> InFlight<T> {
    fn new() -> Self {
        Self {
            state: Mutex::new(InFlightState::Running),
            done: Condvar::new(),
        }
    }
}

pub struct CatalogCache<T = Value> {
    revision: i64,
    entries: VecDeque<(Value, T)>,
    in_flight: Vec<(i64, Value, Arc<InFlight<T>>)>,
}

impl<T> Default for CatalogCache<T> {
    fn default() -> Self {
        Self {
            revision: 0,
            entries: VecDeque::new(),
            in_flight: Vec::new(),
        }
    }
}

impl<T: Clone> CatalogCache<T> {
    fn get(&mut self, revision: i64, key: &Value) -> Option<T> {
        if revision != self.revision {
            return None;
        }
        let index = self
            .entries
            .iter()
            .position(|(candidate, _)| candidate == key)?;
        let entry = self.entries.remove(index)?;
        let result = entry.1.clone();
        self.entries.push_back(entry);
        Some(result)
    }

    fn insert(&mut self, revision: i64, key: Value, value: T) {
        // A read that began before the latest commit must not evict newer results.
        if revision < self.revision {
            return;
        }
        if revision > self.revision {
            self.revision = revision;
            self.entries.clear();
        }
        self.entries.retain(|(candidate, _)| candidate != &key);
        if self.entries.len() == 64 {
            self.entries.pop_front();
        }
        self.entries.push_back((key, value));
    }
}

struct InFlightGuard<'a, T> {
    cache: &'a Mutex<CatalogCache<T>>,
    revision: i64,
    key: Value,
    slot: Arc<InFlight<T>>,
    completed: bool,
}

impl<T> Drop for InFlightGuard<'_, T> {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        if let Ok(mut guard) = self.cache.lock() {
            guard
                .in_flight
                .retain(|(rev, candidate, _)| *rev != self.revision || *candidate != self.key);
        }
        if let Ok(mut state) = self.slot.state.lock() {
            *state = InFlightState::Failed("catalog computation aborted".into());
            self.slot.done.notify_all();
        }
    }
}

pub(super) fn cached_catalog<T: Clone>(
    cache: &Mutex<CatalogCache<T>>,
    revision: i64,
    key: Value,
    build: impl FnOnce() -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let slot = {
        let mut guard = cache
            .lock()
            .map_err(|_| anyhow::anyhow!("catalog cache poisoned"))?;
        if let Some(value) = guard.get(revision, &key) {
            return Ok(value);
        }
        if let Some((_, _, existing)) = guard
            .in_flight
            .iter()
            .find(|(rev, candidate, _)| *rev == revision && *candidate == key)
        {
            Err(existing.clone())
        } else {
            let slot = Arc::new(InFlight::new());
            guard.in_flight.push((revision, key.clone(), slot.clone()));
            Ok(slot)
        }
    };
    let slot = match slot {
        Ok(leader) => leader,
        Err(existing) => {
            let mut state = existing
                .state
                .lock()
                .map_err(|_| anyhow::anyhow!("catalog flight poisoned"))?;
            while matches!(*state, InFlightState::Running) {
                state = existing
                    .done
                    .wait(state)
                    .map_err(|_| anyhow::anyhow!("catalog flight poisoned"))?;
            }
            return match &*state {
                InFlightState::Ready(value) => Ok(value.clone()),
                InFlightState::Failed(message) => anyhow::bail!("{message}"),
                InFlightState::Running => unreachable!(),
            };
        }
    };

    let mut guard = InFlightGuard {
        cache,
        revision,
        key: key.clone(),
        slot: slot.clone(),
        completed: false,
    };
    let result = build();
    {
        let mut cache_guard = cache
            .lock()
            .map_err(|_| anyhow::anyhow!("catalog cache poisoned"))?;
        cache_guard
            .in_flight
            .retain(|(rev, candidate, _)| *rev != revision || *candidate != key);
        if let Ok(ref value) = result {
            cache_guard.insert(revision, key, value.clone());
        }
    }
    if let Ok(mut state) = slot.state.lock() {
        *state = match &result {
            Ok(value) => InFlightState::Ready(value.clone()),
            Err(error) => InFlightState::Failed(error.to_string()),
        };
        slot.done.notify_all();
    }
    guard.completed = true;
    result
}

pub async fn config(
    AxumState(state): AxumState<Arc<State>>,
) -> Json<codesesh_core::wire::AppConfig> {
    Json(codesesh_core::wire::AppConfig {
        hub_enabled: state.hub_enabled.then_some(true),
        public_hub_url: state
            .hub_enabled
            .then(|| state.options.public_origin.clone())
            .flatten(),
        window: codesesh_core::wire::SessionWindow {
            from: state.options.default_from,
            to: state.options.default_to,
            days: state.options.default_days.map(f64::from),
        },
    })
}
pub async fn status(AxumState(state): AxumState<Arc<State>>) -> Json<Value> {
    Json(serde_json::to_value(state.runtime.status().as_ref()).unwrap())
}
fn apply_revision_header(response: &mut Response, revision: u64) {
    if let Ok(value) = axum::http::HeaderValue::from_str(&revision.to_string()) {
        response.headers_mut().insert("x-codesesh-revision", value);
    }
}

fn resolve_response_revision(
    state: &State,
    published_revision: u64,
    published_analytics_revision: i64,
    analytics_revision: i64,
) -> u64 {
    if published_analytics_revision == analytics_revision {
        return published_revision;
    }
    let current = state.runtime.snapshot_view();
    if current.analytics_revision == analytics_revision {
        return current.revision;
    }
    published_revision
}

pub async fn agents(
    AxumState(state): AxumState<Arc<State>>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> Response {
    let query = Params::new(raw.as_deref());
    let (from, to) = match query.window(&state.options) {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    let source_node_id = query.optional("sourceNodeId");
    let snapshot = state.runtime.snapshot_view();
    let tag = etag::weak_etag(
        state.etag_namespace,
        &json!(["agents", snapshot.revision, from, to, source_node_id]),
    );
    if etag::matches_if_none_match(&headers, &tag) {
        let mut response = etag::not_modified(&tag);
        apply_revision_header(&mut response, snapshot.revision);
        return response;
    }
    let counts = if source_node_id.is_none()
        && state.query_scope.project_scope.is_none()
        && state.all_agents_enabled
    {
        session_list::count_agents_with_root_times(&snapshot.heads, snapshot.root_times(), from, to)
    } else {
        let scope = state.scope(source_node_id);
        session_list::count_agents_in_activity_window(
            snapshot
                .heads
                .iter()
                .map(Arc::as_ref)
                .filter(|s| super::matches_scope(s, &scope)),
            from,
            to,
        )
    };
    let mut response = Json(agent_info(&counts)).into_response();
    apply_revision_header(&mut response, snapshot.revision);
    etag::apply_headers(&mut response, &tag);
    response
}

enum ProjectsLookup {
    NotModified {
        etag: String,
        analytics_revision: i64,
        timings: QueryTimings,
    },
    Loaded {
        groups: Vec<Value>,
        summary: Value,
        analytics_revision: i64,
        timings: QueryTimings,
        etag: String,
    },
}

pub async fn projects(
    AxumState(state): AxumState<Arc<State>>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
    Extension(context): Extension<crate::logging::LogContext>,
) -> Response {
    let query = Params::new(raw.as_deref());
    let limit = match query.limit(100, 250) {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    let identity = match query.project() {
        Ok(v) => v.map(|(a, b)| (a.to_owned(), b.to_owned())),
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    let (from, to) = match query.window(&state.options) {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    let sort = match query.optional("sort") {
        None => analytics::ProjectSort::Latest,
        Some(raw) => match analytics::ProjectSort::parse(raw) {
            Some(sort) => sort,
            None => {
                return error(
                    StatusCode::BAD_REQUEST,
                    "sort must be one of latest, sessions, cost",
                );
            }
        },
    };
    let query_scope = state.scope(query.optional("sourceNodeId"));
    let unfiltered_snapshot = state.all_agents_enabled
        && state.query_scope.project_scope.is_none()
        && query_scope.source_node_id.is_none();
    let etag_namespace = state.etag_namespace;
    let cache = state.catalog_cache.clone();
    let all_facts_cache = state.all_facts_cache.clone();
    let published = state.runtime.snapshot_view();
    let published_revision = published.revision;
    let published_analytics_revision = published.analytics_revision;
    let started = Instant::now();
    if query.get("cursor").is_some_and(|cursor| !cursor.is_empty()) {
        log_query(
            context,
            "/api/projects",
            started,
            QueryTimings {
                cache_hit: true,
                ..Default::default()
            },
        );
        return paginated_projects(
            &state,
            &query,
            sort,
            limit,
            Vec::new(),
            Value::Null,
            None,
            None,
        );
    }
    let result = state
        .runtime
        .read(move |conn| {
            let mut timings = QueryTimings {
                read_wait_ms: started.elapsed().as_secs_f64() * 1000.0,
                cache_hit: true,
                ..Default::default()
            };
            let revision =
                conn.query_row(ANALYTICS_REVISION_QUERY, [], |row| row.get::<_, i64>(0))?;
            let tag = etag::weak_etag(
                etag_namespace,
                &json!([
                    "projects",
                    revision,
                    from,
                    to,
                    query_scope.source_node_id,
                    identity,
                    sort.as_str(),
                    limit
                ]),
            );
            if etag::matches_if_none_match(&headers, &tag) {
                return Ok(ProjectsLookup::NotModified {
                    etag: tag,
                    analytics_revision: revision,
                    timings,
                });
            }
            let value = cached_catalog(
                &cache,
                revision,
                json!([
                    "projects",
                    from,
                    to,
                    query_scope.source_node_id,
                    identity,
                    sort.as_str()
                ]),
                || {
                    timings.cache_hit = false;
                    let phase = Instant::now();
                    let (groups, cost_facts_ms, build_ms) =
                        if published.analytics_revision == revision && unfiltered_snapshot {
                            let tree_index = published.tree_index();
                            timings.heads_ms = phase.elapsed().as_secs_f64() * 1000.0;
                            let facts_phase = Instant::now();
                            let preloaded = if from.is_none() {
                                Some(cached_catalog(
                                    &all_facts_cache,
                                    revision,
                                    json!(published.revision),
                                    || {
                                        Ok(Arc::new(analytics::load_compact_all_cost_facts(
                                            conn,
                                            &published.heads,
                                            tree_index,
                                        )?))
                                    },
                                )?)
                            } else {
                                all_facts_cache.lock().ok().and_then(|mut guard| {
                                    guard.get(revision, &json!(published.revision))
                                })
                            };
                            let preload_ms = facts_phase.elapsed().as_secs_f64() * 1000.0;
                            let (groups, inner_facts_ms, build_ms) =
                                analytics::build_project_list_for_snapshot(
                                    conn,
                                    &published.heads,
                                    tree_index,
                                    identity.as_ref(),
                                    from,
                                    to,
                                    sort,
                                    preloaded.as_deref(),
                                )?;
                            (groups, preload_ms + inner_facts_ms, build_ms)
                        } else {
                            let owned_heads;
                            let sessions: Vec<&codesesh_core::model::SessionHead> =
                                if published.analytics_revision == revision {
                                    published
                                        .heads
                                        .iter()
                                        .map(Arc::as_ref)
                                        .filter(|s| super::matches_scope(s, &query_scope))
                                        .collect()
                                } else {
                                    owned_heads =
                                        codesesh_core::storage::snapshot_from_connection(conn)?;
                                    owned_heads
                                        .iter()
                                        .filter(|s| super::matches_scope(s, &query_scope))
                                        .collect()
                                };
                            timings.heads_ms = phase.elapsed().as_secs_f64() * 1000.0;
                            analytics::build_project_list_refs(
                                conn,
                                &sessions,
                                identity.as_ref(),
                                from,
                                to,
                                sort,
                            )?
                        };
                    timings.cost_facts_ms = cost_facts_ms;
                    timings.build_ms = build_ms;
                    Ok(Value::Array(groups))
                },
            )?;
            let Value::Array(groups) = value else {
                anyhow::bail!("invalid project aggregate");
            };
            let summary = analytics::summarize_projects(&groups);
            Ok(ProjectsLookup::Loaded {
                groups,
                summary,
                analytics_revision: revision,
                timings,
                etag: tag,
            })
        })
        .await;
    match result {
        Ok(ProjectsLookup::NotModified {
            etag: tag,
            analytics_revision,
            timings,
        }) => {
            log_query(context, "/api/projects", started, timings);
            let mut response = etag::not_modified(&tag);
            apply_revision_header(
                &mut response,
                resolve_response_revision(
                    &state,
                    published_revision,
                    published_analytics_revision,
                    analytics_revision,
                ),
            );
            response
        }
        Ok(ProjectsLookup::Loaded {
            groups,
            summary,
            analytics_revision,
            timings,
            etag: tag,
        }) => {
            log_query(context, "/api/projects", started, timings);
            paginated_projects(
                &state,
                &query,
                sort,
                limit,
                groups,
                summary,
                Some(&tag),
                Some(resolve_response_revision(
                    &state,
                    published_revision,
                    published_analytics_revision,
                    analytics_revision,
                )),
            )
        }
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load projects"),
    }
}

#[allow(clippy::too_many_arguments)]
fn paginated_projects(
    state: &State,
    query: &Params,
    sort: analytics::ProjectSort,
    limit: usize,
    groups: Vec<Value>,
    summary: Value,
    tag: Option<&str>,
    snapshot_revision: Option<u64>,
) -> Response {
    let Ok(mut pages) = state.project_pages.lock() else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load projects");
    };
    let mut pagination_query: Vec<(String, String)> = query
        .pairs
        .iter()
        .filter(|(key, _)| key != "sort")
        .cloned()
        .collect();
    pagination_query.push(("sort".into(), sort.as_str().into()));
    match pages.paginate(
        chrono::Utc::now().timestamp_millis(),
        &pagination_query,
        query.get("cursor"),
        limit,
        || (groups, summary),
    ) {
        Ok(page) => {
            let has_next = page.next_cursor.is_some();
            let mut v = json!({"projects":page.items,"summary":page.view});
            if let Some(c) = page.next_cursor {
                v["nextCursor"] = json!(c);
            }
            let mut response = Json(v).into_response();
            if let Some(revision) = snapshot_revision {
                apply_revision_header(&mut response, revision);
            }
            // Only emit ETag when there is no ephemeral cursor so clients never cache an expiring cursor.
            if !has_next && let Some(tag) = tag {
                etag::apply_headers(&mut response, tag);
            }
            response
        }
        Err(PaginationError::InvalidCursor) => error(
            StatusCode::BAD_REQUEST,
            "cursor is invalid for this request",
        ),
        Err(PaginationError::StaleSnapshot) => error(
            StatusCode::CONFLICT,
            "project snapshot expired; restart pagination",
        ),
    }
}

pub(super) struct DashboardWindow {
    pub(super) from: Option<f64>,
    pub(super) to: f64,
    pub(super) base_to: Option<f64>,
    pub(super) days: i64,
    pub(super) zone: analytics::DashboardTimeZone,
}

pub(super) fn resolve_dashboard_window(
    query: &Params,
    options: &super::Options,
) -> Result<DashboardWindow, String> {
    let zone = query
        .optional("timeZone")
        .or_else(|| query.optional("tz"))
        .map(str::to_owned)
        .unwrap_or_else(|| iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into()));
    let (base_from, base_to) = query.window(options)?;
    let zone: analytics::DashboardTimeZone = zone.parse().map_err(str::to_owned)?;
    let to = base_to.unwrap_or_else(|| chrono::Utc::now().timestamp_millis() as f64);
    let parsed_days = query
        .optional("days")
        .filter(|v| {
            v.bytes()
                .enumerate()
                .all(|(i, b)| b.is_ascii_digit() || (i == 0 && b == b'-'))
        })
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| {
            v.checked_mul(86_400_000)
                .is_some_and(|x| x.unsigned_abs() <= 9_007_199_254_740_991)
        });
    let request_days = parsed_days.or(options.default_days.map(i64::from));
    let (from, days) = if query.optional("from").is_some() {
        (base_from, count_days(&zone, base_from.unwrap(), to))
    } else if request_days == Some(0) {
        (None, 0)
    } else if let Some(days) = request_days.filter(|v| *v > 0) {
        (zone.add_days(zone.start_of_day(to), -(days - 1)), days)
    } else if let Some(from) = base_from {
        (Some(from), count_days(&zone, from, to))
    } else {
        (zone.add_days(zone.start_of_day(to), -29), 30)
    };
    Ok(DashboardWindow {
        from,
        to,
        base_to,
        days,
        zone,
    })
}

enum DashboardLookup {
    NotModified {
        etag: String,
        analytics_revision: i64,
        timings: QueryTimings,
    },
    Loaded {
        value: Box<codesesh_core::wire::DashboardData>,
        analytics_revision: i64,
        timings: QueryTimings,
        etag: String,
    },
}

pub async fn dashboard(
    AxumState(state): AxumState<Arc<State>>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
    Extension(context): Extension<crate::logging::LogContext>,
) -> Response {
    let query = Params::new(raw.as_deref());
    let project = match query.project() {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    let DashboardWindow {
        from,
        to,
        base_to,
        days,
        zone,
    } = match resolve_dashboard_window(&query, &state.options) {
        Ok(v) => v,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e),
    };
    let compare = from.and_then(|from| {
        zone.add_days(from, -days)
            .map(|previous| (previous, from - 1.0))
    });
    let scope = analytics::DashboardScope {
        agent: query.optional("agent").map(str::to_lowercase),
        project_kind: project.map(|(kind, _)| kind.to_owned()),
        project_key: project.map(|(_, key)| key.to_owned()),
    };
    let names = state.options.enabled_agents.clone();
    let query_scope = state.scope(query.optional("sourceNodeId"));
    let unfiltered_snapshot = state.all_agents_enabled
        && state.query_scope.project_scope.is_none()
        && query_scope.source_node_id.is_none();
    let cache = state.dashboard_cache.clone();
    let all_facts_cache = state.all_facts_cache.clone();
    let published = state.runtime.snapshot_view();
    let published_revision = published.revision;
    let published_analytics_revision = published.analytics_revision;
    // Open-ended windows are reused until the next calendar day in the request time zone.
    let cache_to = base_to.unwrap_or_else(|| zone.start_of_day(to));
    let key = json!([
        "dashboard",
        query_scope.source_node_id,
        scope.agent,
        scope.project_kind,
        scope.project_key,
        from,
        cache_to,
        compare,
        days,
        zone.name()
    ]);
    let (aliases, aliases_fp) = state.aliases_with_fingerprint().await;
    let etag_namespace = state.etag_namespace;
    let started = Instant::now();
    let result = state
        .runtime
        .read(move |conn| {
            let mut timings = QueryTimings {
                read_wait_ms: started.elapsed().as_secs_f64() * 1000.0,
                cache_hit: true,
                ..Default::default()
            };
            let revision =
                conn.query_row(ANALYTICS_REVISION_QUERY, [], |row| row.get::<_, i64>(0))?;
            let tag = etag::weak_etag(
                etag_namespace,
                &json!([revision, &key, aliases_fp.as_str()]),
            );
            if etag::matches_if_none_match(&headers, &tag) {
                return Ok(DashboardLookup::NotModified {
                    etag: tag,
                    analytics_revision: revision,
                    timings,
                });
            }
            let value = cached_catalog(&cache, revision, key, || {
                timings.cache_hit = false;
                let phase = Instant::now();
                let info = agent_info_map();
                let (value, dashboard_timings, cost_facts_ms) =
                    if published.analytics_revision == revision && unfiltered_snapshot {
                        let tree_index = published.tree_index();
                        timings.heads_ms = phase.elapsed().as_secs_f64() * 1000.0;
                        let facts_phase = Instant::now();
                        let effective_from = compare.map(|(f, _)| f).or(from);
                        let preloaded = if effective_from.is_none() {
                            Some(cached_catalog(
                                &all_facts_cache,
                                revision,
                                json!(published.revision),
                                || {
                                    Ok(Arc::new(analytics::load_compact_all_cost_facts(
                                        conn,
                                        &published.heads,
                                        tree_index,
                                    )?))
                                },
                            )?)
                        } else {
                            all_facts_cache.lock().ok().and_then(|mut guard| {
                                guard.get(revision, &json!(published.revision))
                            })
                        };
                        let preload_ms = facts_phase.elapsed().as_secs_f64() * 1000.0;
                        let (value, dashboard_timings, inner_facts_ms) =
                            analytics::dashboard_response_for_snapshot(
                                conn,
                                &published.heads,
                                tree_index,
                                &analytics::DashboardResponseOptions {
                                    aggregate: analytics::DashboardOptions {
                                        by_agent_names: &names,
                                        scope: &scope,
                                        from,
                                        to,
                                        agent_info: Some(info),
                                        compare,
                                        cost_facts: None,
                                        time_zone: &zone,
                                    },
                                    days,
                                    query_scope: Some(query_scope),
                                },
                                preloaded.as_deref(),
                            )?;
                        (value, dashboard_timings, preload_ms + inner_facts_ms)
                    } else {
                        let owned_heads;
                        let sessions: Vec<&codesesh_core::model::SessionHead> =
                            if published.analytics_revision == revision {
                                published
                                    .heads
                                    .iter()
                                    .map(Arc::as_ref)
                                    .filter(|s| super::matches_scope(s, &query_scope))
                                    .collect()
                            } else {
                                owned_heads =
                                    codesesh_core::storage::snapshot_from_connection(conn)?;
                                owned_heads
                                    .iter()
                                    .filter(|s| super::matches_scope(s, &query_scope))
                                    .collect()
                            };
                        timings.heads_ms = phase.elapsed().as_secs_f64() * 1000.0;
                        let phase = Instant::now();
                        let (value, dashboard_timings) = analytics::dashboard_response_refs(
                            conn,
                            &sessions,
                            &analytics::DashboardResponseOptions {
                                aggregate: analytics::DashboardOptions {
                                    by_agent_names: &names,
                                    scope: &scope,
                                    from,
                                    to,
                                    agent_info: Some(info),
                                    compare,
                                    cost_facts: None,
                                    time_zone: &zone,
                                },
                                days,
                                query_scope: Some(query_scope),
                            },
                        )?;
                        let total_ms = phase.elapsed().as_secs_f64() * 1000.0;
                        let build_sum = dashboard_timings.aggregate_ms
                            + dashboard_timings.active_hours_ms
                            + dashboard_timings.file_activity_ms;
                        (value, dashboard_timings, (total_ms - build_sum).max(0.0))
                    };
                timings.cost_facts_ms = cost_facts_ms;
                timings.build_ms = dashboard_timings.aggregate_ms
                    + dashboard_timings.active_hours_ms
                    + dashboard_timings.file_activity_ms;
                timings.dashboard = dashboard_timings;
                Ok(value)
            })?;
            Ok(DashboardLookup::Loaded {
                value: Box::new(value),
                analytics_revision: revision,
                timings,
                etag: tag,
            })
        })
        .await;
    match result {
        Ok(DashboardLookup::NotModified {
            etag: tag,
            analytics_revision,
            timings,
        }) => {
            log_query(context, "/api/dashboard", started, timings);
            let mut response = etag::not_modified(&tag);
            apply_revision_header(
                &mut response,
                resolve_response_revision(
                    &state,
                    published_revision,
                    published_analytics_revision,
                    analytics_revision,
                ),
            );
            response
        }
        Ok(DashboardLookup::Loaded {
            mut value,
            analytics_revision,
            timings,
            etag: tag,
        }) => {
            value.window.to = to;
            for row in &mut value.aggregate.recent_sessions {
                decorate_wire(&mut row.session, &aliases);
            }
            for row in &mut value.recent_file_activities {
                decorate_wire(&mut row.session, &aliases);
            }
            log_query(context, "/api/dashboard", started, timings);
            let mut response = Json(*value).into_response();
            apply_revision_header(
                &mut response,
                resolve_response_revision(
                    &state,
                    published_revision,
                    published_analytics_revision,
                    analytics_revision,
                ),
            );
            etag::apply_headers(&mut response, &tag);
            response
        }
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to load dashboard",
        ),
    }
}

pub(super) async fn load_dashboard_data(
    state: &State,
    query: &Params,
) -> Result<Box<codesesh_core::wire::DashboardData>, Response> {
    let project = query
        .project()
        .map_err(|e| error(StatusCode::BAD_REQUEST, &e))?;
    let DashboardWindow {
        from,
        to,
        base_to,
        days,
        zone,
    } = resolve_dashboard_window(query, &state.options)
        .map_err(|e| error(StatusCode::BAD_REQUEST, &e))?;
    let compare = from.and_then(|from| {
        zone.add_days(from, -days)
            .map(|previous| (previous, from - 1.0))
    });
    let scope = analytics::DashboardScope {
        agent: query.optional("agent").map(str::to_lowercase),
        project_kind: project.map(|(kind, _)| kind.to_owned()),
        project_key: project.map(|(_, key)| key.to_owned()),
    };
    let names = state.options.enabled_agents.clone();
    let query_scope = state.scope(query.optional("sourceNodeId"));
    let unfiltered_snapshot = state.all_agents_enabled
        && state.query_scope.project_scope.is_none()
        && query_scope.source_node_id.is_none();
    let cache = state.dashboard_cache.clone();
    let all_facts_cache = state.all_facts_cache.clone();
    let published = state.runtime.snapshot_view();
    let cache_to = base_to.unwrap_or_else(|| zone.start_of_day(to));
    let key = json!([
        "dashboard",
        query_scope.source_node_id,
        scope.agent,
        scope.project_kind,
        scope.project_key,
        from,
        cache_to,
        compare,
        days,
        zone.name()
    ]);
    let (aliases, _) = state.aliases_with_fingerprint().await;
    let result = state
        .runtime
        .read(move |conn| {
            let revision =
                conn.query_row(ANALYTICS_REVISION_QUERY, [], |row| row.get::<_, i64>(0))?;
            let value = cached_catalog(&cache, revision, key, || {
                let info = agent_info_map();
                let value = if published.analytics_revision == revision && unfiltered_snapshot {
                    let tree_index = published.tree_index();
                    let effective_from = compare.map(|(f, _)| f).or(from);
                    let preloaded = if effective_from.is_none() {
                        Some(cached_catalog(
                            &all_facts_cache,
                            revision,
                            json!(published.revision),
                            || {
                                Ok(Arc::new(analytics::load_compact_all_cost_facts(
                                    conn,
                                    &published.heads,
                                    tree_index,
                                )?))
                            },
                        )?)
                    } else {
                        all_facts_cache
                            .lock()
                            .ok()
                            .and_then(|mut guard| guard.get(revision, &json!(published.revision)))
                    };
                    let (value, _, _) = analytics::dashboard_response_for_snapshot(
                        conn,
                        &published.heads,
                        tree_index,
                        &analytics::DashboardResponseOptions {
                            aggregate: analytics::DashboardOptions {
                                by_agent_names: &names,
                                scope: &scope,
                                from,
                                to,
                                agent_info: Some(info),
                                compare,
                                cost_facts: None,
                                time_zone: &zone,
                            },
                            days,
                            query_scope: Some(query_scope),
                        },
                        preloaded.as_deref(),
                    )?;
                    value
                } else {
                    let owned_heads;
                    let sessions: Vec<&codesesh_core::model::SessionHead> =
                        if published.analytics_revision == revision {
                            published
                                .heads
                                .iter()
                                .map(Arc::as_ref)
                                .filter(|s| super::matches_scope(s, &query_scope))
                                .collect()
                        } else {
                            owned_heads = codesesh_core::storage::snapshot_from_connection(conn)?;
                            owned_heads
                                .iter()
                                .filter(|s| super::matches_scope(s, &query_scope))
                                .collect()
                        };
                    let (value, _) = analytics::dashboard_response_refs(
                        conn,
                        &sessions,
                        &analytics::DashboardResponseOptions {
                            aggregate: analytics::DashboardOptions {
                                by_agent_names: &names,
                                scope: &scope,
                                from,
                                to,
                                agent_info: Some(info),
                                compare,
                                cost_facts: None,
                                time_zone: &zone,
                            },
                            days,
                            query_scope: Some(query_scope),
                        },
                    )?;
                    value
                };
                Ok(value)
            })?;
            Ok(Box::new(value))
        })
        .await;
    match result {
        Ok(mut value) => {
            value.window.to = to;
            for row in &mut value.aggregate.recent_sessions {
                decorate_wire(&mut row.session, &aliases);
            }
            for row in &mut value.recent_file_activities {
                decorate_wire(&mut row.session, &aliases);
            }
            Ok(value)
        }
        Err(_) => Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to load dashboard",
        )),
    }
}
fn count_days(zone: &analytics::DashboardTimeZone, from: f64, to: f64) -> i64 {
    ((zone.date(to) - zone.date(from)).num_days() + 1).max(1)
}

fn base_agent_catalog() -> &'static [Value] {
    static CATALOG: std::sync::LazyLock<Vec<Value>> = std::sync::LazyLock::new(|| {
        let mut entries: Vec<Value> = serde_json::from_str(include_str!(
            "../../../codesesh-core/src/agents/catalog.json"
        ))
        .expect("bundled agent catalog");
        for entry in &mut entries {
            let object = entry.as_object_mut().unwrap();
            object.remove("sourceKind");
            object.remove("toolStrategy");
            object.remove("support");
            object.insert("count".into(), json!(0));
        }
        entries
    });
    &CATALOG
}

fn agent_info_map() -> &'static HashMap<String, Value> {
    static MAP: std::sync::LazyLock<HashMap<String, Value>> = std::sync::LazyLock::new(|| {
        base_agent_catalog()
            .iter()
            .map(|a| (a["name"].as_str().unwrap().to_owned(), a.clone()))
            .collect()
    });
    &MAP
}

fn agent_info(counts: &HashMap<String, usize>) -> Vec<Value> {
    let mut entries = base_agent_catalog().to_vec();
    for entry in &mut entries {
        let name = entry["name"].as_str().unwrap();
        let count = counts.get(name).copied().unwrap_or(0);
        entry
            .as_object_mut()
            .unwrap()
            .insert("count".into(), json!(count));
    }
    entries
}

#[cfg(test)]
mod tests;
