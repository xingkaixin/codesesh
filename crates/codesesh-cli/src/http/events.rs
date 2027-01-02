use super::{State, decorate, error};
use axum::{
    extract::State as AxumState,
    http::{HeaderValue, StatusCode},
    response::{IntoResponse, Response, Sse, sse::KeepAlive},
};
use codesesh_core::{
    model::{SessionHead, SessionReference},
    runtime,
    search::QueryScope,
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

const MAX_PROJECTION_RELATED_HEADS: usize = 128;
const MAX_PROJECTION_ORDER_REFS: usize = 64;

macro_rules! status_milestone {
    ($status:expr) => {{
        let status = $status;
        super::event_buffer::StatusMilestone {
            pricing_history: status.pricing_history.clone(),
            active: status.active,
            phase: status.phase.clone(),
            total_agents: status.total_agents,
            pending_agents: status.pending_agents.clone(),
            scanning_agents: status.scanning_agents.clone(),
            completed_agents: status.completed_agents.clone(),
            agent_statuses: status
                .agent_statuses
                .iter()
                .map(|(name, entry)| super::event_buffer::AgentMilestone {
                    name: name.clone(),
                    status: entry.status.clone(),
                    error: entry.error.clone(),
                    completeness: entry.completeness.clone(),
                    source_failure_count: entry.source_failure_count.map(f64::to_bits),
                    source_failure_summary: entry.source_failure_summary.clone(),
                })
                .collect(),
            backfill_active: status.backfill.active,
            backfill_current_agent: status.backfill.current_agent.clone(),
            backfill_pending_agents: status.backfill.pending_agents.clone(),
            backfill_completed_agents: status.backfill.completed_agents.clone(),
            backfill_failed_agents: status.backfill.failed_agents.clone(),
            backfill_progress_phase: status
                .backfill
                .progress
                .as_ref()
                .map(|progress| progress.phase.clone()),
            backfill_partial_agents: status
                .backfill
                .partial_agents
                .iter()
                .map(|(name, entry)| super::event_buffer::PartialMilestone {
                    name: name.clone(),
                    completeness: entry.completeness.clone(),
                    source_failure_count: entry.source_failure_count.map(f64::to_bits),
                    source_failure_summary: entry.source_failure_summary.clone(),
                })
                .collect(),
        }
    }};
}

#[derive(Serialize)]
struct SessionsUpdatedFrame<'a> {
    r#type: codesesh_core::wire::SessionsUpdatedEventType,
    revision: u64,
    #[serde(rename = "changedAgents")]
    changed_agents: &'a [String],
    #[serde(rename = "newSessionRefs")]
    new_session_refs: &'a [SessionReference],
    #[serde(rename = "totalSessions")]
    total_sessions: f64,
    timestamp: f64,
    #[serde(rename = "changedSessionHeads")]
    changed_session_heads: &'a [codesesh_core::wire::PublicReferencedSessionHead],
    #[serde(
        rename = "projectionRelatedSessionHeads",
        skip_serializing_if = "Option::is_none"
    )]
    projection_related_session_heads:
        Option<&'a [codesesh_core::wire::PublicReferencedSessionHead]>,
    #[serde(
        rename = "projectionSessionOrder",
        skip_serializing_if = "Option::is_none"
    )]
    projection_session_order: Option<&'a [SessionReference]>,
    #[serde(rename = "removedSessionRefs")]
    removed_session_refs: &'a [SessionReference],
}

fn lock_buffer(
    queue: &Mutex<super::event_buffer::Buffer>,
) -> MutexGuard<'_, super::event_buffer::Buffer> {
    queue.lock().unwrap_or_else(|poisoned| {
        let mut guard = poisoned.into_inner();
        guard.fail();
        guard
    })
}

fn update_known_refs(
    known: &mut HashSet<SessionReference>,
    changed: &[Arc<SessionHead>],
    removed: &[SessionReference],
    scope: &QueryScope,
) {
    for reference in removed {
        known.remove(reference);
    }
    for head in changed {
        if super::matches_scope(head, scope) {
            known.insert(head.reference.clone());
        } else {
            known.remove(&head.reference);
        }
    }
}

fn build_sessions_updated_json(
    revision: u64,
    changed: &[Arc<SessionHead>],
    removed: &[SessionReference],
    latest: &[Arc<SessionHead>],
    aliases: &HashMap<SessionReference, String>,
    scope: &QueryScope,
    known: &mut HashSet<SessionReference>,
) -> anyhow::Result<Option<String>> {
    let mut changed_agents = Vec::new();
    let mut new_refs = Vec::new();
    let mut heads = Vec::with_capacity(changed.len());
    let mut removed_refs: Vec<_> = removed
        .iter()
        .filter(|reference| known.remove(*reference))
        .cloned()
        .collect();
    for head in changed {
        if !super::matches_scope(head, scope) {
            if known.remove(&head.reference) {
                removed_refs.push(head.reference.clone());
            }
            continue;
        }
        if !changed_agents.contains(&head.reference.agent_name) {
            changed_agents.push(head.reference.agent_name.clone());
        }
        if known.insert(head.reference.clone()) {
            new_refs.push(head.reference.clone());
        }
        let mut public = head.public();
        decorate(&mut public, aliases);
        heads.push(super::wire::referenced(public)?);
    }
    for reference in &removed_refs {
        if !changed_agents.contains(&reference.agent_name) {
            changed_agents.push(reference.agent_name.clone());
        }
    }
    if heads.is_empty() && removed_refs.is_empty() {
        return Ok(None);
    }

    let changes: HashSet<&SessionReference> = changed.iter().map(|s| &s.reference).collect();
    let time_key = |time: f64| if time == 0.0 { 0 } else { time.to_bits() };
    let times: HashSet<u64> = changed.iter().map(|s| time_key(s.time_updated)).collect();
    let parents: HashSet<&SessionReference> = changed
        .iter()
        .filter_map(|s| s.parent_reference.as_ref())
        .collect();

    let mut total_sessions = 0usize;
    let mut related = Vec::new();
    let mut order = Vec::new();
    let mut order_capped = false;

    for head in latest {
        if !super::matches_scope(head, scope) {
            continue;
        }
        total_sessions += 1;
        // Only hierarchy-related heads (parents/children) need full payloads; same-timestamp
        // tie-breaking is handled via bounded projectionSessionOrder references.
        if related.len() < MAX_PROJECTION_RELATED_HEADS
            && !changes.contains(&head.reference)
            && (head
                .parent_reference
                .as_ref()
                .is_some_and(|parent| changes.contains(parent))
                || parents.contains(&head.reference))
        {
            let mut public = head.public();
            decorate(&mut public, aliases);
            related.push(super::wire::referenced(public)?);
        }
        if !order_capped && times.contains(&time_key(head.time_updated)) {
            if order.len() >= MAX_PROJECTION_ORDER_REFS {
                order.clear();
                order_capped = true;
            } else {
                order.push(head.reference.clone());
            }
        }
    }

    let frame = SessionsUpdatedFrame {
        r#type: codesesh_core::wire::SessionsUpdatedEventType::SessionsUpdated,
        revision,
        changed_agents: &changed_agents,
        new_session_refs: &new_refs,
        total_sessions: total_sessions as f64,
        timestamp: chrono::Utc::now().timestamp_millis() as f64,
        changed_session_heads: &heads,
        projection_related_session_heads: Some(&related),
        projection_session_order: (!order_capped).then_some(order.as_slice()),
        removed_session_refs: &removed_refs,
    };
    Ok(Some(serde_json::to_string(&frame)?))
}

pub async fn events(AxumState(state): AxumState<Arc<State>>) -> Response {
    let Ok(permit) = state.streams.clone().try_acquire_owned() else {
        let mut response = error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many active event streams",
        );
        response
            .headers_mut()
            .insert("retry-after", HeaderValue::from_static("1"));
        return response;
    };
    let mut receiver = state.runtime.subscribe();
    let initial_status = state.runtime.status();
    let Ok(initial_status_json) = serde_json::to_string(initial_status.as_ref()) else {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to serialize scan status",
        );
    };
    let mut shutdown = state.runtime.shutdown_receiver();
    let snapshot_view = state.runtime.snapshot_view();
    let initial_revision = snapshot_view.revision;
    let mut known: HashSet<_> = snapshot_view
        .heads
        .iter()
        .filter(|s| super::matches_scope(s, &state.query_scope))
        .map(|s| s.reference.clone())
        .collect();
    let queue = Arc::new(Mutex::new(super::event_buffer::Buffer::new(permit)));
    let notify = Arc::new(tokio::sync::Notify::new());
    {
        let mut buffer = lock_buffer(&queue);
        buffer.connected(initial_revision);
        buffer.status(
            status_milestone!(initial_status.as_ref()),
            initial_status_json,
        );
    }
    let producer_queue = queue.clone();
    let producer_notify = notify.clone();
    let task = tokio::spawn(async move {
        let queue = producer_queue;
        let notify = producer_notify;
        loop {
            if *shutdown.borrow() {
                lock_buffer(&queue).close();
                notify.notify_one();
                break;
            }
            tokio::select! {
                result = shutdown.changed() => {
                    if result.is_err() || *shutdown.borrow() {
                        lock_buffer(&queue).close();
                        notify.notify_one();
                        break;
                    }
                },
                event = receiver.recv() => match event {
                    Ok(runtime::Event::Status(status)) => match serde_json::to_string(status.as_ref()) {
                        Ok(payload) => {
                            lock_buffer(&queue).status(status_milestone!(status.as_ref()), payload)
                        }
                        Err(_) => lock_buffer(&queue).fail(),
                    },
                    Ok(runtime::Event::Sessions { revision, changed, removed }) => {
                        if lock_buffer(&queue).try_coalesce_resync(revision) {
                            update_known_refs(&mut known, &changed, &removed, &state.query_scope);
                        } else {
                            let aliases = state.aliases().await;
                            let latest = state.runtime.snapshot();
                            match build_sessions_updated_json(
                                revision,
                                &changed,
                                &removed,
                                &latest,
                                &aliases,
                                &state.query_scope,
                                &mut known,
                            ) {
                                Ok(Some(payload)) => {
                                    lock_buffer(&queue).sessions_updated(revision, payload);
                                }
                                Ok(None) => continue,
                                Err(_) => {
                                    lock_buffer(&queue).fail();
                                    notify.notify_one();
                                    break;
                                }
                            }
                        }
                    },
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        let view = state.runtime.snapshot_view();
                        known = view
                            .heads
                            .iter()
                            .filter(|s| super::matches_scope(s, &state.query_scope))
                            .map(|s| s.reference.clone())
                            .collect();
                        lock_buffer(&queue).resync(view.revision);
                    },
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        lock_buffer(&queue).close();
                    },
                }
            }
            notify.notify_one();
            if lock_buffer(&queue).closed {
                break;
            }
        }
    });
    let guard = Connection {
        task,
        queue: queue.clone(),
    };
    let stream = async_stream::stream! {
        let _guard = guard;
        loop {
            let notified = notify.notified();
            let (event, closed, overflow) = {
                let mut queue = lock_buffer(&queue);
                (queue.pop(), queue.closed, queue.overflow)
            };
            if let Some(event) = event {
                yield Ok::<_, std::io::Error>(event);
                continue;
            }
            if overflow {
                yield Err(std::io::Error::other("SSE client fell behind"));
                break;
            }
            if closed {
                break;
            }
            notified.await;
        }
    };
    Sse::new(stream)
        .keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(15))
                .text("keepalive"),
        )
        .into_response()
}

struct Connection {
    task: tokio::task::JoinHandle<()>,
    queue: Arc<Mutex<super::event_buffer::Buffer>>,
}
impl Drop for Connection {
    fn drop(&mut self) {
        lock_buffer(&self.queue).close();
        self.task.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::Semaphore;

    fn sample_head(id: &str, time_updated: f64, parent_id: Option<&str>) -> Arc<SessionHead> {
        let reference = SessionReference {
            source_node_id: "local".into(),
            agent_name: "codex".into(),
            session_id: id.into(),
        };
        Arc::new(SessionHead {
            version: None,
            summary_files: None,
            reference,
            title: format!("Session {id}"),
            display_title: None,
            directory: "/repo".into(),
            project_identity: codesesh_core::model::ProjectIdentity {
                kind: "path".into(),
                key: "/repo".into(),
                display_name: "repo".into(),
            },
            recorded_git_remotes: Vec::new(),
            project_identity_resolver_revision: None,
            project_identity_input_signature: None,
            smart_tags: Vec::new(),
            smart_tags_source_updated_at: None,
            smart_tags_classifier_revision: None,
            time_created: time_updated,
            time_updated,
            parent_reference: parent_id.map(|pid| SessionReference {
                source_node_id: "local".into(),
                agent_name: "codex".into(),
                session_id: pid.into(),
            }),
            stats: Default::default(),
            model_usage: None,
        })
    }

    #[test]
    fn sessions_updated_includes_revision_and_avoids_clustered_timestamp_blowup() {
        let ts = 1_700_000_000_000.0;
        let parent = sample_head("parent", ts, None);
        let child = sample_head("child", ts, Some("parent"));
        let mut snapshot: Vec<Arc<SessionHead>> = (0..100)
            .map(|idx| sample_head(&format!("peer-{idx}"), ts, None))
            .collect();
        snapshot.push(parent.clone());
        snapshot.push(child.clone());

        let scope = QueryScope::default();
        let aliases = HashMap::new();
        let mut known = HashSet::new();
        let json =
            build_sessions_updated_json(42, &[child], &[], &snapshot, &aliases, &scope, &mut known)
                .unwrap()
                .expect("serialized payload");

        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["revision"], 42);
        assert_eq!(parsed["type"], "sessions-updated");
        assert_eq!(parsed["changedSessionHeads"].as_array().unwrap().len(), 1);
        // Only the hierarchy parent is included, not the 100 unrelated same-timestamp peers.
        let related = parsed["projectionRelatedSessionHeads"].as_array().unwrap();
        assert_eq!(related.len(), 1);
        assert_eq!(related[0]["reference"]["sessionId"], "parent");
        // Clustered timestamp bucket (> MAX_PROJECTION_ORDER_REFS) omits order array.
        assert!(parsed.get("projectionSessionOrder").is_none());
    }

    #[tokio::test]
    async fn poisoned_event_buffer_closes_and_releases_permit_on_drop() {
        let streams = Arc::new(Semaphore::new(1));
        let permit = streams.clone().try_acquire_owned().unwrap();
        let queue = Arc::new(Mutex::new(super::super::event_buffer::Buffer::new(permit)));
        let poisoned_queue = queue.clone();
        let _ = std::thread::spawn(move || {
            let _guard = poisoned_queue.lock().unwrap();
            panic!("simulated buffer panic");
        })
        .join();
        assert!(queue.is_poisoned());

        let task = tokio::spawn(std::future::pending::<()>());
        let connection = Connection {
            task,
            queue: queue.clone(),
        };
        drop(connection);

        assert_eq!(streams.available_permits(), 1);
        let guard = lock_buffer(&queue);
        assert!(guard.closed);
        assert!(guard.overflow);
    }
}
