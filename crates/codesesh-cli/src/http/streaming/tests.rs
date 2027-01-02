use super::*;
use futures_util::StreamExt;
use std::sync::Arc;

#[tokio::test]
async fn sqlite_detail_stream_preserves_alias_cursor_and_large_transcript() {
    use codesesh_core::{
        agents::{ParsedSession, parse_codex},
        pricing::Pricing,
        storage::Cache,
    };
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("rollout-large.jsonl");
    std::fs::write(&source,concat!(
        "{\"timestamp\":\"2026-09-01T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/fixture\"}}\n",
        "{\"timestamp\":\"2026-09-01T10:00:01Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"text\":\"Fixture 中文 🔎\"}]}}\n"
    )).unwrap();
    let mut data = parse_codex(&source, &Default::default(), &Pricing::bundled())
        .unwrap()
        .unwrap();
    let mut message = data.messages[0].clone();
    message.model = Some("claude-sonnet-4-6".into());
    message.tokens = Some(
        serde_json::from_value(
            serde_json::json!({"input":1000,"output":200,"cache_read":400,"cache_create":100}),
        )
        .unwrap(),
    );
    Pricing::bundled().apply_message_cost(&mut message);
    data.messages = (0..300)
        .map(|index| {
            let mut message = message.clone();
            message.id = format!("m{index}");
            message.parts = vec![codesesh_core::model::MessagePart::Text {
                text: "中文😀".repeat(512),
                time_created: Some(message.time_created),
            }];
            message
        })
        .collect();
    data.head.stats.message_count = 300;
    let reference = data.head.reference.clone();
    let path = root.path().join("cache.db");
    let mut cache = Cache::open(Some(&path)).unwrap();
    let mut sessions = [ParsedSession {
        head: data.head.clone(),
        detail: data,
        source,
    }];
    cache.publish(&mut sessions).unwrap();
    let mut expected = cache.detail(sessions[0].head.clone()).unwrap().unwrap();
    for message in &mut expected.messages {
        message.cost_breakdown = Pricing::bundled().message_cost_breakdown(message);
        assert!(message.cost_breakdown.is_some());
    }
    expected.head.display_title = Some("Local Alias".into());
    let cursor = expected.message_cursor.clone();
    let expected = super::super::wire::detail(expected).unwrap();
    drop(cache);
    let runtime = codesesh_core::runtime::Runtime::start(path, vec![], 1)
        .await
        .unwrap();
    let semaphore = Arc::new(tokio::sync::Semaphore::new(1));
    let aliases = Arc::new(std::collections::HashMap::from([(
        reference.clone(),
        "Local Alias".into(),
    )]));
    let response = detail_with_etag(
        runtime.clone(),
        codesesh_core::pricing::Pricing::bundled(),
        reference.clone(),
        None,
        None,
        aliases.clone(),
        HeaderMap::new(),
        uuid::Uuid::new_v4(),
        semaphore.clone().acquire_owned().await.unwrap(),
    )
    .await;
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    assert_eq!(semaphore.available_permits(), 1);
    let mut stream = response.into_body().into_data_stream();
    let mut bytes = Vec::new();
    let mut chunks = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.unwrap();
        assert!(chunk.len() <= CHUNK_BYTES);
        bytes.extend_from_slice(&chunk);
        chunks += 1;
    }
    assert!(chunks > 10);
    assert_eq!(
        serde_json::from_slice::<codesesh_core::wire::WireSessionDetail>(&bytes).unwrap(),
        expected
    );
    assert_eq!(semaphore.available_permits(), 1);
    let mut paged_messages: Vec<codesesh_core::wire::WireMessage> = Vec::new();
    let mut page_cursor = None;
    while paged_messages.len() < 300 {
        let response = detail_with_etag(
            runtime.clone(),
            codesesh_core::pricing::Pricing::bundled(),
            reference.clone(),
            page_cursor,
            Some(64),
            aliases.clone(),
            HeaderMap::new(),
            uuid::Uuid::new_v4(),
            semaphore.clone().acquire_owned().await.unwrap(),
        )
        .await;
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let page: codesesh_core::wire::WireSessionDetail = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(page.message_total, Some(300.0));
        assert_eq!(page.head.display_title.as_deref(), Some("Local Alias"));
        assert_eq!(
            page.message_update,
            Some(if paged_messages.is_empty() {
                codesesh_core::wire::MessageUpdate::Reset
            } else {
                codesesh_core::wire::MessageUpdate::Append
            })
        );
        assert!(!page.messages.is_empty() && page.messages.len() <= 64);
        paged_messages.extend(page.messages);
        page_cursor = page.message_cursor;
    }
    assert_eq!(paged_messages, expected.messages);
    assert_eq!(page_cursor, cursor);
    let response = detail_with_etag(
        runtime.clone(),
        codesesh_core::pricing::Pricing::bundled(),
        reference,
        cursor,
        None,
        Arc::new(HashMap::new()),
        HeaderMap::new(),
        uuid::Uuid::new_v4(),
        semaphore.clone().acquire_owned().await.unwrap(),
    )
    .await;
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let appended: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(appended["messages"], serde_json::json!([]));
    assert_eq!(appended["message_update"], "append");
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn slow_detail_stream_does_not_hold_sqlite_reader_across_backpressure() {
    use codesesh_core::{
        agents::{ParsedSession, parse_codex},
        pricing::Pricing,
        storage::Cache,
    };
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("rollout-slow.jsonl");
    std::fs::write(&source, concat!(
        "{\"timestamp\":\"2026-09-01T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/fixture\"}}\n",
        "{\"timestamp\":\"2026-09-01T10:00:01Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"text\":\"Slow client\"}]}}\n"
    )).unwrap();
    let mut data = parse_codex(&source, &Default::default(), &Pricing::bundled())
        .unwrap()
        .unwrap();
    let base = data.messages[0].clone();
    data.messages = (0..300)
        .map(|index| {
            let mut message = base.clone();
            message.id = format!("m{index}");
            message.parts = vec![codesesh_core::model::MessagePart::Text {
                text: "chunk-payload-".repeat(256),
                time_created: Some(message.time_created),
            }];
            message
        })
        .collect();
    data.head.stats.message_count = 300;
    let reference = data.head.reference.clone();
    let path = root.path().join("cache.db");
    let mut cache = Cache::open(Some(&path)).unwrap();
    cache
        .publish(&mut [ParsedSession {
            head: data.head.clone(),
            detail: data,
            source,
        }])
        .unwrap();
    drop(cache);

    // Single SQLite reader slot: if streaming held the reader across backpressure,
    // concurrent runtime.read() calls would block until the client resumed reading.
    let runtime = codesesh_core::runtime::Runtime::start(path, vec![], 1)
        .await
        .unwrap();
    let semaphore = Arc::new(tokio::sync::Semaphore::new(1));
    let response = detail_with_etag(
        runtime.clone(),
        codesesh_core::pricing::Pricing::bundled(),
        reference.clone(),
        None,
        None,
        Arc::new(HashMap::new()),
        HeaderMap::new(),
        uuid::Uuid::new_v4(),
        semaphore.clone().acquire_owned().await.unwrap(),
    )
    .await;
    assert_eq!(response.status(), axum::http::StatusCode::OK);

    // Pause before draining the response stream; both the semaphore permit and SQLite reader
    // must already be available for concurrent detail requests.
    assert_eq!(semaphore.available_permits(), 1);
    let concurrent = detail_with_etag(
        runtime.clone(),
        codesesh_core::pricing::Pricing::bundled(),
        reference,
        None,
        Some(10),
        Arc::new(HashMap::new()),
        HeaderMap::new(),
        uuid::Uuid::new_v4(),
        semaphore.clone().try_acquire_owned().unwrap(),
    )
    .await;
    assert_eq!(concurrent.status(), axum::http::StatusCode::OK);
    let count = tokio::time::timeout(
        std::time::Duration::from_secs(1),
        runtime.read(|conn| {
            Ok(conn.query_row("SELECT count(*) FROM sessions", [], |row| {
                row.get::<_, i64>(0)
            })?)
        }),
    )
    .await
    .expect("reader must not be blocked by paused detail stream")
    .unwrap();
    assert_eq!(count, 1);

    // Resuming and draining still yields valid complete JSON.
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let parsed: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["messages"].as_array().unwrap().len(), 300);
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn detail_etag_invalidates_when_directory_or_pricing_changes() {
    use codesesh_core::{
        agents::{ParsedSession, parse_codex},
        pricing::Pricing,
        storage::Cache,
    };
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("rollout-etag.jsonl");
    std::fs::write(&source, concat!(
        "{\"timestamp\":\"2026-09-01T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/dir-a\"}}\n",
        "{\"timestamp\":\"2026-09-01T10:00:01Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"text\":\"hello\"}]}}\n"
    )).unwrap();
    let data = parse_codex(&source, &Default::default(), &Pricing::bundled())
        .unwrap()
        .unwrap();
    let reference = data.head.reference.clone();
    let path = root.path().join("cache.db");
    let mut cache = Cache::open(Some(&path)).unwrap();
    cache
        .publish(&mut [ParsedSession {
            head: data.head.clone(),
            detail: data,
            source: source.clone(),
        }])
        .unwrap();
    drop(cache);

    let runtime = codesesh_core::runtime::Runtime::start(path.clone(), vec![], 1)
        .await
        .unwrap();
    let semaphore = Arc::new(tokio::sync::Semaphore::new(1));
    let ns = uuid::Uuid::new_v4();
    let aliases = Arc::new(HashMap::new());
    let pricing = Pricing::bundled();

    let first = detail_with_etag(
        runtime.clone(),
        pricing.clone(),
        reference.clone(),
        None,
        None,
        aliases.clone(),
        HeaderMap::new(),
        ns,
        semaphore.clone().acquire_owned().await.unwrap(),
    )
    .await;
    assert_eq!(first.status(), axum::http::StatusCode::OK);
    let etag = first.headers()[header::ETAG].to_str().unwrap().to_owned();
    let _ = axum::body::to_bytes(first.into_body(), usize::MAX)
        .await
        .unwrap();

    // Unchanged session returns 304.
    let mut req_headers = HeaderMap::new();
    req_headers.insert(header::IF_NONE_MATCH, HeaderValue::from_str(&etag).unwrap());
    let not_mod = detail_with_etag(
        runtime.clone(),
        pricing.clone(),
        reference.clone(),
        None,
        None,
        aliases.clone(),
        req_headers.clone(),
        ns,
        semaphore.clone().acquire_owned().await.unwrap(),
    )
    .await;
    assert_eq!(not_mod.status(), axum::http::StatusCode::NOT_MODIFIED);

    // Updating only the working directory must bust the ETag and return 200 with the new directory.
    {
        let writer = codesesh_core::storage::Cache::open(Some(&path)).unwrap();
        writer
            .connection()
            .execute(
                "UPDATE sessions SET directory='/dir-b' WHERE session_id=?",
                [&reference.session_id],
            )
            .unwrap();
    }
    let after_dir = detail_with_etag(
        runtime.clone(),
        pricing.clone(),
        reference.clone(),
        None,
        None,
        aliases.clone(),
        req_headers,
        ns,
        semaphore.clone().acquire_owned().await.unwrap(),
    )
    .await;
    assert_eq!(after_dir.status(), axum::http::StatusCode::OK);
    let etag_after_dir = after_dir.headers()[header::ETAG]
        .to_str()
        .unwrap()
        .to_owned();
    assert_ne!(etag_after_dir, etag);
    let bytes = axum::body::to_bytes(after_dir.into_body(), usize::MAX)
        .await
        .unwrap();
    let parsed: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(parsed["directory"], "/dir-b");

    // Different pricing generation must also bust the ETag.
    let new_pricing = Pricing::from_official_and_overrides(Default::default(), &[]);
    let mut req_headers2 = HeaderMap::new();
    req_headers2.insert(
        header::IF_NONE_MATCH,
        HeaderValue::from_str(&etag_after_dir).unwrap(),
    );
    let after_pricing = detail_with_etag(
        runtime.clone(),
        new_pricing,
        reference,
        None,
        None,
        aliases,
        req_headers2,
        ns,
        semaphore.clone().acquire_owned().await.unwrap(),
    )
    .await;
    assert_eq!(after_pricing.status(), axum::http::StatusCode::OK);
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn detail_stream_serializes_omitted_top_level_image_part() {
    use codesesh_core::{
        agents::{ParsedSession, parse_codex},
        model::MessagePart,
        pricing::Pricing,
        storage::Cache,
    };
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("rollout-img.jsonl");
    std::fs::write(&source, concat!(
        "{\"timestamp\":\"2026-09-01T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/fixture\"}}\n",
        "{\"timestamp\":\"2026-09-01T10:00:01Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"text\":\"look\"}]}}\n"
    )).unwrap();
    let mut data = parse_codex(&source, &Default::default(), &Pricing::bundled())
        .unwrap()
        .unwrap();
    data.messages[0].parts.push(MessagePart::Image {
        url: None,
        data: None,
        mime_type: Some("image/png".into()),
        time_created: Some(1000.0),
    });
    let reference = data.head.reference.clone();
    let path = root.path().join("cache.db");
    let mut cache = Cache::open(Some(&path)).unwrap();
    cache
        .publish(&mut [ParsedSession {
            head: data.head.clone(),
            detail: data,
            source,
        }])
        .unwrap();
    drop(cache);

    let runtime = codesesh_core::runtime::Runtime::start(path, vec![], 1)
        .await
        .unwrap();
    let semaphore = Arc::new(tokio::sync::Semaphore::new(1));
    let response = detail_with_etag(
        runtime.clone(),
        Pricing::bundled(),
        reference,
        None,
        None,
        Arc::new(HashMap::new()),
        HeaderMap::new(),
        uuid::Uuid::new_v4(),
        semaphore.acquire_owned().await.unwrap(),
    )
    .await;
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let detail: codesesh_core::wire::WireSessionDetail = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(detail.messages[0].parts.len(), 2);
    assert!(matches!(
        &detail.messages[0].parts[1],
        codesesh_core::wire::WireMessagePart::Image(codesesh_core::wire::WireImagePart::Omitted(
            part
        )) if part.mime_type == "image/png" && part.url.is_none() && part.data.is_none()
    ));
    runtime.shutdown().await.unwrap();
}
