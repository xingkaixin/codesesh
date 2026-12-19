use super::{State, decorate, error};
use axum::{
    extract::State as AxumState,
    http::{HeaderValue, StatusCode},
    response::{IntoResponse, Response, Sse, sse::KeepAlive},
};
use codesesh_core::{
    model::{SessionHead, SessionReference},
    runtime,
};
use serde_json::json;
use std::{
    collections::HashSet,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::sync::{Notify, broadcast, watch};

const HUB_BROADCAST_CAPACITY: usize = 128;

#[derive(Clone)]
enum HubEvent {
    Status(Arc<serde_json::Value>),
    Sessions(Arc<HubSessionsEvent>),
    Lagged,
}

struct HubSessionsEvent {
    revision: u64,
    payload: Arc<String>,
    event: codesesh_core::wire::SessionsUpdatedEvent,
    candidate_removed: Vec<SessionReference>,
}

#[derive(Default)]
struct ProducerSlot {
    generation: u64,
    handle: Option<tokio::task::JoinHandle<()>>,
}

pub(super) struct EventHub {
    tx: broadcast::Sender<HubEvent>,
    producer: Mutex<ProducerSlot>,
    disconnect_notify: Arc<Notify>,
}

impl EventHub {
    pub(super) fn new() -> Self {
        let (tx, _) = broadcast::channel(HUB_BROADCAST_CAPACITY);
        Self {
            tx,
            producer: Mutex::new(ProducerSlot::default()),
            disconnect_notify: Arc::new(Notify::new()),
        }
    }

    fn subscribe(&self, state: Arc<State>) -> HubSubscription {
        let mut slot = self.producer.lock().unwrap_or_else(|p| p.into_inner());
        let rx = self.tx.subscribe();
        let needs_spawn = slot
            .handle
            .as_ref()
            .is_none_or(|handle| handle.is_finished());
        if needs_spawn {
            slot.generation = slot.generation.wrapping_add(1);
            let generation = slot.generation;
            let runtime_rx = state.runtime.subscribe();
            let shutdown = state.runtime.shutdown_receiver();
            let snapshot_view = state.runtime.snapshot_view();
            slot.handle = Some(tokio::spawn(async move {
                run_hub_producer(state, generation, runtime_rx, shutdown, snapshot_view).await;
            }));
        }
        drop(slot);
        HubSubscription {
            rx: Some(rx),
            disconnect_notify: self.disconnect_notify.clone(),
        }
    }

    fn stop_if_idle(&self, generation: u64) -> bool {
        let mut slot = self.producer.lock().unwrap_or_else(|p| p.into_inner());
        if self.tx.receiver_count() == 0 {
            if slot.generation == generation {
                slot.handle = None;
            }
            true
        } else {
            false
        }
    }

    fn clear_producer(&self, generation: u64) {
        let mut slot = self.producer.lock().unwrap_or_else(|p| p.into_inner());
        if slot.generation == generation {
            slot.handle = None;
        }
    }

    #[cfg(test)]
    fn is_running(&self) -> bool {
        let slot = self.producer.lock().unwrap_or_else(|p| p.into_inner());
        slot.handle
            .as_ref()
            .is_some_and(|handle| !handle.is_finished())
    }
}

struct HubSubscription {
    rx: Option<broadcast::Receiver<HubEvent>>,
    disconnect_notify: Arc<Notify>,
}

impl HubSubscription {
    async fn recv(&mut self) -> Result<HubEvent, broadcast::error::RecvError> {
        match self.rx.as_mut() {
            Some(rx) => rx.recv().await,
            None => Err(broadcast::error::RecvError::Closed),
        }
    }
}

impl Drop for HubSubscription {
    fn drop(&mut self) {
        self.rx.take();
        self.disconnect_notify.notify_one();
    }
}

fn collect_known(
    heads: &[Arc<SessionHead>],
    scope: &codesesh_core::search::QueryScope,
) -> HashSet<SessionReference> {
    heads
        .iter()
        .filter(|s| super::matches_scope(s, scope))
        .map(|s| s.reference.clone())
        .collect()
}

enum BuildSessionsOutcome {
    Skip,
    Ready(Arc<HubSessionsEvent>),
    Failed,
}

async fn build_hub_sessions_event(
    state: &State,
    known: &mut HashSet<SessionReference>,
    revision: u64,
    changed: &[Arc<SessionHead>],
    removed: &[SessionReference],
) -> BuildSessionsOutcome {
    let mut changed_agents = Vec::new();
    let mut new_session_refs = Vec::new();
    let mut in_scope_changed = Vec::new();
    let mut candidate_removed = Vec::with_capacity(removed.len());
    let mut removed_session_refs = Vec::new();

    for reference in removed {
        candidate_removed.push(reference.clone());
        if known.remove(reference) {
            removed_session_refs.push(reference.clone());
        }
    }

    for head in changed {
        if !super::matches_scope(head, &state.query_scope) {
            candidate_removed.push(head.reference.clone());
            if known.remove(&head.reference) {
                removed_session_refs.push(head.reference.clone());
            }
            continue;
        }
        if !changed_agents.contains(&head.reference.agent_name) {
            changed_agents.push(head.reference.agent_name.clone());
        }
        if known.insert(head.reference.clone()) {
            new_session_refs.push(head.reference.clone());
        }
        in_scope_changed.push(head.as_ref());
    }

    for reference in &removed_session_refs {
        if !changed_agents.contains(&reference.agent_name) {
            changed_agents.push(reference.agent_name.clone());
        }
    }

    if in_scope_changed.is_empty() && removed_session_refs.is_empty() {
        return BuildSessionsOutcome::Skip;
    }

    let aliases = state.aliases().await;
    let latest = state.runtime.snapshot();

    let mut changed_session_heads = Vec::with_capacity(in_scope_changed.len());
    for head in in_scope_changed {
        let mut public = head.public();
        decorate(&mut public, &aliases);
        let Ok(wired) = super::wire::referenced(public) else {
            return BuildSessionsOutcome::Failed;
        };
        changed_session_heads.push(wired);
    }

    let time_key = |time: f64| if time == 0.0 { 0 } else { time.to_bits() };
    let changes: HashSet<&SessionReference> = changed.iter().map(|s| &s.reference).collect();
    let times: HashSet<u64> = changed.iter().map(|s| time_key(s.time_updated)).collect();
    let parents: HashSet<&SessionReference> = changed
        .iter()
        .filter_map(|s| s.parent_reference.as_ref())
        .collect();

    let mut total_sessions: usize = 0;
    let mut related = Vec::new();
    let mut order = Vec::new();
    for head in latest.iter() {
        if !super::matches_scope(head, &state.query_scope) {
            continue;
        }
        total_sessions += 1;
        let same_time = times.contains(&time_key(head.time_updated));
        if same_time {
            order.push(head.reference.clone());
        }
        if !changes.contains(&head.reference)
            && (same_time
                || head
                    .parent_reference
                    .as_ref()
                    .is_some_and(|p| changes.contains(p))
                || parents.contains(&head.reference))
        {
            let mut public = head.public();
            decorate(&mut public, &aliases);
            let Ok(wired) = super::wire::referenced(public) else {
                return BuildSessionsOutcome::Failed;
            };
            related.push(wired);
        }
    }

    let event = codesesh_core::wire::SessionsUpdatedEvent {
        r#type: codesesh_core::wire::SessionsUpdatedEventType::SessionsUpdated,
        changed_agents,
        new_session_refs,
        total_sessions: total_sessions as f64,
        timestamp: chrono::Utc::now().timestamp_millis() as f64,
        changed_session_heads,
        projection_related_session_heads: Some(related),
        projection_session_order: Some(order),
        removed_session_refs,
    };
    let Ok(payload) = serde_json::to_string(&event) else {
        return BuildSessionsOutcome::Failed;
    };

    BuildSessionsOutcome::Ready(Arc::new(HubSessionsEvent {
        revision,
        payload: Arc::new(payload),
        event,
        candidate_removed,
    }))
}

async fn run_hub_producer(
    state: Arc<State>,
    generation: u64,
    mut receiver: broadcast::Receiver<runtime::Event>,
    mut shutdown: watch::Receiver<bool>,
    snapshot_view: runtime::SnapshotView,
) {
    let mut known = collect_known(&snapshot_view.heads, &state.query_scope);
    drop(snapshot_view);
    loop {
        if *shutdown.borrow() {
            state.event_hub.clear_producer(generation);
            break;
        }
        if state.event_hub.stop_if_idle(generation) {
            break;
        }
        tokio::select! {
            _ = state.event_hub.disconnect_notify.notified() => {
                if state.event_hub.stop_if_idle(generation) {
                    break;
                }
            }
            result = shutdown.changed() => {
                if result.is_err() || *shutdown.borrow() {
                    state.event_hub.clear_producer(generation);
                    break;
                }
            }
            event = receiver.recv() => match event {
                Ok(runtime::Event::Status(status)) => {
                    let hub_event = match serde_json::to_value(status.as_ref()) {
                        Ok(payload) => HubEvent::Status(Arc::new(payload)),
                        Err(_) => HubEvent::Lagged,
                    };
                    if state.event_hub.tx.send(hub_event).is_err()
                        && state.event_hub.stop_if_idle(generation)
                    {
                        break;
                    }
                }
                Ok(runtime::Event::Sessions { revision, changed, removed }) => {
                    let hub_event = match build_hub_sessions_event(
                        &state,
                        &mut known,
                        revision,
                        &changed,
                        &removed,
                    )
                    .await
                    {
                        BuildSessionsOutcome::Skip => continue,
                        BuildSessionsOutcome::Ready(event) => HubEvent::Sessions(event),
                        BuildSessionsOutcome::Failed => HubEvent::Lagged,
                    };
                    if state.event_hub.tx.send(hub_event).is_err()
                        && state.event_hub.stop_if_idle(generation)
                    {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    known = collect_known(
                        &state.runtime.snapshot_view().heads,
                        &state.query_scope,
                    );
                    if state.event_hub.tx.send(HubEvent::Lagged).is_err()
                        && state.event_hub.stop_if_idle(generation)
                    {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => {
                    state.event_hub.clear_producer(generation);
                    break;
                }
            }
        }
    }
}

fn render_overlap_event(
    hub_event: &HubSessionsEvent,
    known: &mut HashSet<SessionReference>,
) -> Option<Result<String, serde_json::Error>> {
    let mut changed_agents = Vec::new();
    let mut new_session_refs = Vec::new();
    let removed_session_refs: Vec<_> = hub_event
        .candidate_removed
        .iter()
        .filter(|r| known.remove(*r))
        .cloned()
        .collect();
    for head in &hub_event.event.changed_session_heads {
        if !changed_agents.contains(&head.reference.agent_name) {
            changed_agents.push(head.reference.agent_name.clone());
        }
        if known.insert(head.reference.clone()) {
            new_session_refs.push(head.reference.clone());
        }
    }
    for reference in &removed_session_refs {
        if !changed_agents.contains(&reference.agent_name) {
            changed_agents.push(reference.agent_name.clone());
        }
    }
    if hub_event.event.changed_session_heads.is_empty() && removed_session_refs.is_empty() {
        return None;
    }
    let event = codesesh_core::wire::SessionsUpdatedEvent {
        r#type: codesesh_core::wire::SessionsUpdatedEventType::SessionsUpdated,
        changed_agents,
        new_session_refs,
        total_sessions: hub_event.event.total_sessions,
        timestamp: hub_event.event.timestamp,
        changed_session_heads: hub_event.event.changed_session_heads.clone(),
        projection_related_session_heads: hub_event.event.projection_related_session_heads.clone(),
        projection_session_order: hub_event.event.projection_session_order.clone(),
        removed_session_refs,
    };
    Some(serde_json::to_string(&event))
}

fn apply_hub_event(
    event: Result<HubEvent, broadcast::error::RecvError>,
    initial_revision: u64,
    initial_known: &mut Option<HashSet<SessionReference>>,
    queue: &Mutex<super::event_buffer::Buffer>,
) {
    match event {
        Ok(HubEvent::Status(payload)) => lock_buffer(queue).status(payload.as_ref()),
        Ok(HubEvent::Sessions(hub_event)) => {
            if hub_event.revision > initial_revision {
                *initial_known = None;
                lock_buffer(queue).event_raw("sessions-updated", &hub_event.payload);
            } else if let Some(known) = initial_known.as_mut() {
                match render_overlap_event(&hub_event, known) {
                    Some(Ok(payload)) => {
                        lock_buffer(queue).event_raw("sessions-updated", &payload);
                    }
                    Some(Err(_)) => lock_buffer(queue).fail(),
                    None => {}
                }
            }
        }
        Ok(HubEvent::Lagged) | Err(broadcast::error::RecvError::Lagged(_)) => {
            lock_buffer(queue).fail();
        }
        Err(broadcast::error::RecvError::Closed) => {
            lock_buffer(queue).close();
        }
    }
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
    let mut hub_sub = state.event_hub.subscribe(state.clone());
    let Ok(initial_status) = serde_json::to_value(state.runtime.status().as_ref()) else {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to serialize scan status",
        );
    };
    let mut shutdown = state.runtime.shutdown_receiver();
    let snapshot_view = state.runtime.snapshot_view();
    let initial_revision = snapshot_view.revision;
    let mut initial_known = Some(collect_known(&snapshot_view.heads, &state.query_scope));
    let queue = Arc::new(Mutex::new(super::event_buffer::Buffer::new(permit)));
    let notify = Arc::new(Notify::new());
    {
        let mut buffer = lock_buffer(&queue);
        buffer.event(
            "connected",
            &json!({
                "timestamp": chrono::Utc::now().timestamp_millis(),
                "revision": initial_revision,
            }),
        );
        buffer.status(&initial_status);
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
                }
                event = hub_sub.recv() => {
                    apply_hub_event(event, initial_revision, &mut initial_known, &queue);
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
        let _guard=guard;
        loop {
            let notified=notify.notified();
            let (event,closed,overflow)={let mut queue=lock_buffer(&queue);(queue.pop(),queue.closed,queue.overflow)};
            if let Some(event)=event {yield Ok::<_,std::io::Error>(event);continue;}
            if overflow {yield Err(std::io::Error::other("SSE client fell behind"));break;}
            if closed {break;}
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
    use crate::http::Options;
    use codesesh_core::{
        agents::{ParsedSession, parse_codex},
        pricing::{Pricing, PricingController},
        runtime::{AgentSource, Runtime, ScanBatch, WatchRoots},
        state::StateStore,
        wire::SessionsUpdatedEvent,
    };
    use futures_util::StreamExt;
    use std::collections::VecDeque;
    use tokio::sync::Semaphore;

    fn test_options(cwd: Option<String>) -> Options {
        Options {
            token: None,
            hosts: vec!["127.0.0.1".into()],
            port: 4521,
            tls: false,
            trust_proxy: false,
            public_origin: None,
            loopback_authority: true,
            default_from: None,
            default_to: None,
            default_days: Some(0),
            enabled_agents: vec!["codex".into()],
            cwd,
        }
    }

    fn make_session(
        dir: &std::path::Path,
        id_suffix: &str,
        cwd: &str,
        base: i64,
        pricing: &Pricing,
    ) -> ParsedSession {
        let source = dir.join(format!(
            "rollout-2026-01-01T00-00-00-00000000-0000-0000-0000-{id_suffix}.jsonl"
        ));
        let lines = [
            serde_json::json!({
                "type": "session_meta",
                "timestamp": base,
                "payload": { "cwd": cwd, "model": "gpt-5" }
            }),
            serde_json::json!({
                "type": "response_item",
                "timestamp": base + 1000,
                "payload": {
                    "type": "message",
                    "role": "user",
                    "content": [{ "type": "input_text", "text": "Hello" }]
                }
            }),
            serde_json::json!({
                "type": "response_item",
                "timestamp": base + 2000,
                "payload": {
                    "type": "message",
                    "role": "assistant",
                    "content": [{ "type": "output_text", "text": "World" }]
                }
            }),
        ];
        let content = lines
            .iter()
            .map(|line| format!("{line}\n"))
            .collect::<String>();
        std::fs::write(&source, content).unwrap();
        let detail = parse_codex(&source, &Default::default(), pricing)
            .unwrap()
            .expect("fixture session should parse");
        ParsedSession {
            head: detail.head.clone(),
            source,
            detail,
        }
    }

    async fn read_sse_event(
        stream: &mut axum::body::BodyDataStream,
        buf: &mut String,
    ) -> Result<(String, String), String> {
        loop {
            if let Some(pos) = buf.find("\n\n") {
                let raw = buf[..pos].to_owned();
                buf.drain(..pos + 2);
                let mut event_name = String::new();
                let mut data_lines = Vec::new();
                for line in raw.lines() {
                    if let Some(rest) = line.strip_prefix("event:") {
                        event_name = rest.trim().to_owned();
                    } else if let Some(rest) = line.strip_prefix("data:") {
                        data_lines.push(rest.trim_start().to_owned());
                    }
                }
                if !event_name.is_empty() || !data_lines.is_empty() {
                    return Ok((event_name, data_lines.join("\n")));
                }
                continue;
            }
            match tokio::time::timeout(Duration::from_secs(5), stream.next()).await {
                Ok(Some(Ok(chunk))) => {
                    buf.push_str(&String::from_utf8_lossy(&chunk));
                }
                Ok(Some(Err(err))) => return Err(err.to_string()),
                Ok(None) => return Err("stream closed".to_owned()),
                Err(_) => return Err("timed out waiting for SSE event".to_owned()),
            }
        }
    }

    async fn wait_until_sessions_updated(
        stream: &mut axum::body::BodyDataStream,
        buf: &mut String,
    ) -> SessionsUpdatedEvent {
        loop {
            let (name, data) = read_sse_event(stream, buf).await.unwrap();
            if name == "sessions-updated" {
                return serde_json::from_str(&data).unwrap();
            }
        }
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

    #[tokio::test]
    async fn multi_client_fanout_delivers_identical_events() {
        let dir = tempfile::tempdir().unwrap();
        let pricing = Pricing::bundled();
        let first = make_session(
            dir.path(),
            "000000000001",
            "/work",
            1_700_000_000_000,
            &pricing,
        );
        let second = make_session(
            dir.path(),
            "000000000002",
            "/work",
            1_700_000_000_000,
            &pricing,
        );
        let second_ref = second.head.reference.clone();
        let first_ref = first.head.reference.clone();

        let batches = Arc::new(Mutex::new(VecDeque::from([
            ScanBatch {
                source_presence: None,
                sessions: vec![first],
                removed: vec![],
                checkpoint: None,
                complete: true,
                completion: None,
                on_reject: None,
                pricing: None,
            },
            ScanBatch {
                source_presence: None,
                sessions: vec![second],
                removed: vec![],
                checkpoint: None,
                complete: true,
                completion: None,
                on_reject: None,
                pricing: None,
            },
        ])));
        let scan_batches = batches.clone();
        let source = AgentSource {
            name: "codex".into(),
            roots: WatchRoots::default(),
            scan: Arc::new(move |_| {
                let batch = scan_batches
                    .lock()
                    .unwrap()
                    .pop_front()
                    .unwrap_or(ScanBatch {
                        source_presence: None,
                        sessions: vec![],
                        removed: vec![],
                        checkpoint: None,
                        complete: true,
                        completion: None,
                        on_reject: None,
                        pricing: None,
                    });
                Ok(batch)
            }),
            release_idle: None,
        };

        let runtime = Runtime::start(dir.path().join("cache.db"), vec![source], 1)
            .await
            .unwrap();
        // Wait for initial scan batch (first session) to settle in snapshot.
        for _ in 0..100 {
            if runtime.snapshot_view().heads.len() == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let initial_rev = runtime.snapshot_view().revision;
        assert_eq!(runtime.snapshot_view().heads.len(), 1);

        let state = Arc::new(State::new(
            runtime.clone(),
            PricingController::load(dir.path()),
            Some(StateStore::memory().unwrap()),
            test_options(None),
        ));

        let mut clients = Vec::new();
        for _ in 0..4 {
            let response = events(AxumState(state.clone())).await;
            assert_eq!(response.status(), StatusCode::OK);
            let mut stream = response.into_body().into_data_stream();
            let mut buf = String::new();
            let (name, connected_data) = read_sse_event(&mut stream, &mut buf).await.unwrap();
            assert_eq!(name, "connected");
            let connected: serde_json::Value = serde_json::from_str(&connected_data).unwrap();
            assert_eq!(connected["revision"], initial_rev);
            let (status_name, _) = read_sse_event(&mut stream, &mut buf).await.unwrap();
            assert_eq!(status_name, "scan-status");
            clients.push((stream, buf));
        }
        assert!(state.event_hub.is_running());

        // Trigger the second scan batch while all 4 clients are connected.
        runtime.refresh_all();

        let mut received = Vec::new();
        for (stream, buf) in &mut clients {
            received.push(wait_until_sessions_updated(stream, buf).await);
        }

        let expected = &received[0];
        assert_eq!(expected.changed_agents, vec!["codex"]);
        assert_eq!(expected.new_session_refs, vec![second_ref.clone()]);
        assert_eq!(expected.total_sessions, 2.0);
        assert_eq!(expected.changed_session_heads.len(), 1);
        assert_eq!(expected.changed_session_heads[0].reference, second_ref);
        // `first` shares the exact same `time_updated`, so it must appear in related & order.
        let related = expected.projection_related_session_heads.as_ref().unwrap();
        assert_eq!(related.len(), 1);
        assert_eq!(related[0].reference, first_ref);
        let order = expected.projection_session_order.as_ref().unwrap();
        assert_eq!(order.len(), 2);
        assert!(order.contains(&first_ref));
        assert!(order.contains(&second_ref));

        for event in &received[1..] {
            assert_eq!(event, expected);
        }

        drop(clients);
        runtime.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn startup_overlap_diffs_against_initial_known_then_reuses_shared_payload() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::start(dir.path().join("cache.db"), vec![], 1)
            .await
            .unwrap();
        let state = Arc::new(State::new(
            runtime.clone(),
            PricingController::load(dir.path()),
            Some(StateStore::memory().unwrap()),
            test_options(None),
        ));
        let pricing = Pricing::bundled();
        let s1 = Arc::new(
            make_session(
                dir.path(),
                "000000000011",
                "/work",
                1_700_000_000_000,
                &pricing,
            )
            .head,
        );
        let s2 = Arc::new(
            make_session(
                dir.path(),
                "000000000012",
                "/work",
                1_700_000_010_000,
                &pricing,
            )
            .head,
        );

        let mut hub_known: HashSet<_> = [s1.reference.clone()].into_iter().collect();
        let BuildSessionsOutcome::Ready(rev5_event) =
            build_hub_sessions_event(&state, &mut hub_known, 5, &[s1.clone(), s2.clone()], &[])
                .await
        else {
            panic!("expected ready hub event for rev 5");
        };
        assert_eq!(
            rev5_event.event.new_session_refs,
            vec![s2.reference.clone()]
        );

        let BuildSessionsOutcome::Ready(rev6_event) = build_hub_sessions_event(
            &state,
            &mut hub_known,
            6,
            &[],
            std::slice::from_ref(&s1.reference),
        )
        .await
        else {
            panic!("expected ready hub event for rev 6");
        };
        assert_eq!(
            rev6_event.event.removed_session_refs,
            vec![s1.reference.clone()]
        );

        // Client A connected at revision 5 already knowing both s1 and s2.
        let streams = Arc::new(Semaphore::new(2));
        let queue_a = Arc::new(Mutex::new(super::super::event_buffer::Buffer::new(
            streams.clone().try_acquire_owned().unwrap(),
        )));
        let mut known_a = Some(
            [s1.reference.clone(), s2.reference.clone()]
                .into_iter()
                .collect(),
        );

        // Overlap event (rev 5 <= initial_revision 5): s2 must NOT be reported as new.
        apply_hub_event(
            Ok(HubEvent::Sessions(rev5_event.clone())),
            5,
            &mut known_a,
            &queue_a,
        );
        assert!(known_a.is_some());
        let overlap_json = render_overlap_event(
            &rev5_event,
            &mut [s1.reference.clone(), s2.reference.clone()]
                .into_iter()
                .collect(),
        )
        .unwrap()
        .unwrap();
        let overlap_parsed: SessionsUpdatedEvent = serde_json::from_str(&overlap_json).unwrap();
        assert!(overlap_parsed.new_session_refs.is_empty());
        assert_eq!(overlap_parsed.changed_session_heads.len(), 2);

        // Overlap removal when client already doesn't know s1 and no heads changed -> skipped!
        let skipped = render_overlap_event(
            &rev6_event,
            &mut [s2.reference.clone()].into_iter().collect(),
        );
        assert!(skipped.is_none());

        // Steady-state event (rev 6 > initial_revision 5): drops initial_known and uses shared payload.
        apply_hub_event(
            Ok(HubEvent::Sessions(rev6_event.clone())),
            5,
            &mut known_a,
            &queue_a,
        );
        assert!(known_a.is_none());
        assert!(lock_buffer(&queue_a).pop().is_some());
        assert!(lock_buffer(&queue_a).pop().is_some());
        assert!(lock_buffer(&queue_a).pop().is_none());

        runtime.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn out_of_scope_transitions_emit_removal_and_skip_untracked_updates() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::start(dir.path().join("cache.db"), vec![], 1)
            .await
            .unwrap();
        let state = Arc::new(State::new(
            runtime.clone(),
            PricingController::load(dir.path()),
            Some(StateStore::memory().unwrap()),
            test_options(Some("/work/in-scope".into())),
        ));
        let pricing = Pricing::bundled();
        let in_scope = Arc::new(
            make_session(
                dir.path(),
                "000000000021",
                "/work/in-scope",
                1_700_000_000_000,
                &pricing,
            )
            .head,
        );
        let moved_out = Arc::new(
            make_session(
                dir.path(),
                "000000000021",
                "/work/outside",
                1_700_000_005_000,
                &pricing,
            )
            .head,
        );

        let mut known = HashSet::new();
        // 1. Session enters scope -> added to known and emitted as new.
        let BuildSessionsOutcome::Ready(added) =
            build_hub_sessions_event(&state, &mut known, 1, std::slice::from_ref(&in_scope), &[])
                .await
        else {
            panic!("expected added event");
        };
        assert_eq!(
            added.event.new_session_refs,
            vec![in_scope.reference.clone()]
        );
        assert!(known.contains(&in_scope.reference));

        // 2. Session transitions out of scope -> removed from known and emitted in removedSessionRefs.
        let BuildSessionsOutcome::Ready(removed) =
            build_hub_sessions_event(&state, &mut known, 2, std::slice::from_ref(&moved_out), &[])
                .await
        else {
            panic!("expected removal event on out-of-scope transition");
        };
        assert!(removed.event.changed_session_heads.is_empty());
        assert_eq!(
            removed.event.removed_session_refs,
            vec![in_scope.reference.clone()]
        );
        assert_eq!(removed.event.changed_agents, vec!["codex"]);
        assert!(!known.contains(&in_scope.reference));

        // 3. Subsequent update while still out of scope -> skipped without scanning snapshot.
        let outcome = build_hub_sessions_event(&state, &mut known, 3, &[moved_out], &[]).await;
        assert!(matches!(outcome, BuildSessionsOutcome::Skip));

        runtime.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn lag_overflow_fails_client_buffer_and_stream_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::start(dir.path().join("cache.db"), vec![], 1)
            .await
            .unwrap();
        let state = Arc::new(State::new(
            runtime.clone(),
            PricingController::load(dir.path()),
            Some(StateStore::memory().unwrap()),
            test_options(None),
        ));

        // Case 1: Hub broadcasts HubEvent::Lagged.
        let response = events(AxumState(state.clone())).await;
        let mut stream = response.into_body().into_data_stream();
        let mut buf = String::new();
        let (name, _) = read_sse_event(&mut stream, &mut buf).await.unwrap();
        assert_eq!(name, "connected");
        let (name, _) = read_sse_event(&mut stream, &mut buf).await.unwrap();
        assert_eq!(name, "scan-status");

        let _ = state.event_hub.tx.send(HubEvent::Lagged);
        let err = read_sse_event(&mut stream, &mut buf).await.unwrap_err();
        assert!(
            err.contains("SSE client fell behind"),
            "unexpected error: {err}"
        );

        // Case 2: Broadcast channel lag (RecvError::Lagged) directly on apply_hub_event.
        let streams = Arc::new(Semaphore::new(1));
        let queue = Arc::new(Mutex::new(super::super::event_buffer::Buffer::new(
            streams.clone().try_acquire_owned().unwrap(),
        )));
        let mut known = Some(HashSet::new());
        apply_hub_event(
            Err(broadcast::error::RecvError::Lagged(5)),
            0,
            &mut known,
            &queue,
        );
        {
            let guard = lock_buffer(&queue);
            assert!(guard.closed);
            assert!(guard.overflow);
        }

        runtime.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn hub_teardown_after_last_client_disconnects_and_restarts_on_demand() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::start(dir.path().join("cache.db"), vec![], 1)
            .await
            .unwrap();
        let state = Arc::new(State::new(
            runtime.clone(),
            PricingController::load(dir.path()),
            Some(StateStore::memory().unwrap()),
            test_options(None),
        ));

        assert!(!state.event_hub.is_running());

        let client1 = events(AxumState(state.clone())).await;
        assert!(state.event_hub.is_running());

        let client2 = events(AxumState(state.clone())).await;
        assert!(state.event_hub.is_running());

        // Dropping one of two clients must keep the shared producer running.
        drop(client1);
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(state.event_hub.is_running());

        // Dropping the last client must tear down the hub producer without needing new events.
        drop(client2);
        for _ in 0..50 {
            if !state.event_hub.is_running() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(
            !state.event_hub.is_running(),
            "hub producer should stop when receiver_count drops to zero"
        );

        // Subscribing a new client restarts the hub producer on demand.
        let client3 = events(AxumState(state.clone())).await;
        assert!(state.event_hub.is_running());
        drop(client3);

        runtime.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn single_pass_fanout_5000_sessions_across_32_clients() {
        let dir = tempfile::tempdir().unwrap();
        let pricing = Pricing::bundled();
        let template = make_session(
            dir.path(),
            "000000000099",
            "/work",
            1_700_000_000_000,
            &pricing,
        )
        .head;

        let total = 5_000usize;
        let snapshot: Arc<Vec<Arc<SessionHead>>> = Arc::new(
            (0..total)
                .map(|i| {
                    let mut head = template.clone();
                    head.reference.session_id = format!("session-{i:05}");
                    head.time_updated = 1_700_000_000_000.0 + (i as f64) * 1000.0;
                    Arc::new(head)
                })
                .collect(),
        );
        let changed = vec![snapshot[0].clone()];
        let scope = codesesh_core::search::QueryScope {
            source_node_id: None,
            agents: vec!["codex".into()],
            project_scope: None,
        };
        let aliases = std::collections::HashMap::new();

        // Simulate baseline: 32 clients each doing 3 full O(N) scans + JSON serialization.
        let baseline_start = std::time::Instant::now();
        for _ in 0..32 {
            let mut known: HashSet<SessionReference> = HashSet::new();
            let scoped: Vec<_> = snapshot
                .iter()
                .map(Arc::as_ref)
                .filter(|s| super::super::matches_scope(s, &scope))
                .collect();
            let mut changed_agents = Vec::new();
            let mut new_refs = Vec::new();
            let mut heads = Vec::new();
            for head in &changed {
                changed_agents.push(head.reference.agent_name.clone());
                if known.insert(head.reference.clone()) {
                    new_refs.push(head.reference.clone());
                }
                let mut public = head.public();
                decorate(&mut public, &aliases);
                heads.push(super::super::wire::referenced(public).unwrap());
            }
            let changes: HashSet<_> = changed.iter().map(|s| s.reference.clone()).collect();
            let time_key = |time: f64| if time == 0.0 { 0 } else { time.to_bits() };
            let times: HashSet<_> = changed.iter().map(|s| time_key(s.time_updated)).collect();
            let parents: HashSet<_> = changed
                .iter()
                .filter_map(|s| s.parent_reference.as_ref())
                .collect();
            let related: Vec<_> = scoped
                .iter()
                .filter(|h| {
                    !changes.contains(&h.reference)
                        && (times.contains(&time_key(h.time_updated))
                            || h.parent_reference
                                .as_ref()
                                .is_some_and(|p| changes.contains(p))
                            || parents.contains(&h.reference))
                })
                .map(|s| {
                    let mut public = s.public();
                    decorate(&mut public, &aliases);
                    super::super::wire::referenced(public).unwrap()
                })
                .collect();
            let order: Vec<_> = scoped
                .iter()
                .filter(|s| times.contains(&time_key(s.time_updated)))
                .map(|s| s.reference.clone())
                .collect();
            let payload = serde_json::to_value(SessionsUpdatedEvent {
                r#type: codesesh_core::wire::SessionsUpdatedEventType::SessionsUpdated,
                changed_agents,
                new_session_refs: new_refs,
                total_sessions: scoped.len() as f64,
                timestamp: 1_700_000_000_000.0,
                changed_session_heads: heads,
                projection_related_session_heads: Some(related),
                projection_session_order: Some(order),
                removed_session_refs: vec![],
            })
            .unwrap();
            let _ = payload.to_string();
        }
        let baseline_elapsed = baseline_start.elapsed();

        // Optimized: 1 single-pass scan + 1 serialization + 32 steady-state buffer.event_raw fan-out.
        let opt_start = std::time::Instant::now();
        let time_key = |time: f64| if time == 0.0 { 0 } else { time.to_bits() };
        let changes: HashSet<&SessionReference> = changed.iter().map(|s| &s.reference).collect();
        let times: HashSet<u64> = changed.iter().map(|s| time_key(s.time_updated)).collect();
        let parents: HashSet<&SessionReference> = changed
            .iter()
            .filter_map(|s| s.parent_reference.as_ref())
            .collect();
        let mut total_sessions = 0usize;
        let mut related = Vec::new();
        let mut order = Vec::new();
        for head in snapshot.iter() {
            if !super::super::matches_scope(head, &scope) {
                continue;
            }
            total_sessions += 1;
            let same_time = times.contains(&time_key(head.time_updated));
            if same_time {
                order.push(head.reference.clone());
            }
            if !changes.contains(&head.reference)
                && (same_time
                    || head
                        .parent_reference
                        .as_ref()
                        .is_some_and(|p| changes.contains(p))
                    || parents.contains(&head.reference))
            {
                let mut public = head.public();
                decorate(&mut public, &aliases);
                related.push(super::super::wire::referenced(public).unwrap());
            }
        }
        let mut public = changed[0].public();
        decorate(&mut public, &aliases);
        let event = SessionsUpdatedEvent {
            r#type: codesesh_core::wire::SessionsUpdatedEventType::SessionsUpdated,
            changed_agents: vec!["codex".into()],
            new_session_refs: vec![changed[0].reference.clone()],
            total_sessions: total_sessions as f64,
            timestamp: 1_700_000_000_000.0,
            changed_session_heads: vec![super::super::wire::referenced(public).unwrap()],
            projection_related_session_heads: Some(related),
            projection_session_order: Some(order),
            removed_session_refs: vec![],
        };
        let payload = Arc::new(serde_json::to_string(&event).unwrap());
        let streams = Arc::new(Semaphore::new(32));
        for _ in 0..32 {
            let permit = streams.clone().try_acquire_owned().unwrap();
            let mut buffer = super::super::event_buffer::Buffer::new(permit);
            buffer.event_raw("sessions-updated", &payload);
            assert!(buffer.pop().is_some());
        }
        let opt_elapsed = opt_start.elapsed();

        assert_eq!(total_sessions, total);
        eprintln!(
            "5000 sessions x 32 clients: baseline={baseline_elapsed:?}, optimized={opt_elapsed:?}"
        );
    }
}
