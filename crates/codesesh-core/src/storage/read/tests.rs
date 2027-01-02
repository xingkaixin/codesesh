use super::*;
use crate::storage::{Cache, tests::source};

fn page(
    cache: &Cache,
    head: SessionHead,
    encoded: Option<&str>,
    limit: usize,
) -> (SessionDetail, usize) {
    let mut messages = Vec::new();
    let (mut detail, total) =
        visit_detail_message_page(cache.connection(), head, encoded, Some(limit), |message| {
            messages.push(message);
            Ok(())
        })
        .unwrap()
        .unwrap();
    detail.messages = messages;
    (detail, total)
}

#[test]
fn pages_preserve_order_and_reset_on_rewrite_or_a_different_source() {
    let root = tempfile::tempdir().unwrap();
    let mut session = source(root.path(), "paged");
    let message = session.detail.messages[0].clone();
    session.detail.messages = (0..5)
        .map(|index| Message {
            id: format!("m{index}"),
            ..message.clone()
        })
        .collect();
    let mut cache = Cache::open(None).unwrap();
    cache.publish(std::slice::from_mut(&mut session)).unwrap();
    let full = detail(cache.connection(), session.head.clone())
        .unwrap()
        .unwrap();
    let (first, total) = page(&cache, session.head.clone(), None, 2);
    assert_eq!(total, 5);
    assert_eq!(first.messages, full.messages[..2]);
    assert_eq!(
        first.message_update,
        Some(crate::model::MessageUpdate::Reset)
    );
    let (second, _) = page(
        &cache,
        session.head.clone(),
        first.message_cursor.as_deref(),
        2,
    );
    assert_eq!(second.messages, full.messages[2..4]);
    assert_eq!(
        second.message_update,
        Some(crate::model::MessageUpdate::Append)
    );
    let (last, _) = page(
        &cache,
        session.head.clone(),
        second.message_cursor.as_deref(),
        2,
    );
    assert_eq!(last.messages, full.messages[4..]);
    assert_eq!(last.message_cursor, full.message_cursor);
    let (unchanged, _) = page(
        &cache,
        session.head.clone(),
        last.message_cursor.as_deref(),
        2,
    );
    assert!(unchanged.messages.is_empty());

    let mut remote = session.clone();
    remote.head.reference.source_node_id = "other-machine".into();
    remote.detail.head.reference = remote.head.reference.clone();
    cache.publish(std::slice::from_mut(&mut remote)).unwrap();
    let (isolated, _) = page(&cache, remote.head, first.message_cursor.as_deref(), 2);
    assert_eq!(
        isolated.message_update,
        Some(crate::model::MessageUpdate::Reset)
    );
    assert_eq!(isolated.messages, first.messages);

    session.detail.messages[0].id = "rewritten".into();
    cache.publish(std::slice::from_mut(&mut session)).unwrap();
    let (reset, _) = page(&cache, session.head, first.message_cursor.as_deref(), 2);
    assert_eq!(
        reset.message_update,
        Some(crate::model::MessageUpdate::Reset)
    );
    assert_eq!(reset.messages.len(), 2);
    assert_eq!(reset.messages[0].id, "rewritten");
}

#[test]
fn legacy_rows_without_chain_digests_return_a_complete_transcript() {
    let root = tempfile::tempdir().unwrap();
    let mut session = source(root.path(), "legacy-page");
    session
        .detail
        .messages
        .push(session.detail.messages[0].clone());
    let mut cache = Cache::open(None).unwrap();
    cache.publish(std::slice::from_mut(&mut session)).unwrap();
    cache
        .connection()
        .execute("UPDATE messages SET content_chain_digest=NULL", [])
        .unwrap();
    let (first, total) = page(&cache, session.head, None, 1);
    assert_eq!(first.messages.len(), total);
    assert_eq!(total, 2);
}

#[test]
fn top_level_image_detector_distinguishes_nested_tool_text_from_image_parts() {
    let nested_tool = serde_json::json!([{
        "type": "tool",
        "tool": "Read",
        "state": {
            "status": "completed",
            "input": {"kind": "image"},
            "output": "literal {\"type\":\"image\",\"data\":\"abc\"}"
        }
    }])
    .to_string();
    assert!(!parts_json_has_top_level_image(&nested_tool));

    let second_is_image = serde_json::json!([
        {"type": "text", "text": "look"},
        {"type": "image", "url": "https://example.com/a.png"}
    ])
    .to_string();
    assert!(parts_json_has_top_level_image(&second_is_image));

    let reordered_image = r#"[{"url":"https://example.com/a.png","type":"image"}]"#;
    assert!(parts_json_has_top_level_image(reordered_image));
    assert!(parts_json_has_top_level_image(r#"[{"type":"image""#));

    // Verify `visit_detail_message_page_raw` passes through tool messages with nested `"image"`
    // as `RawJson` while decoding real top-level `MessagePart::Image` messages.
    let root = tempfile::tempdir().unwrap();
    let mut session = source(root.path(), "passthrough-image");
    session.detail.messages = serde_json::from_value(serde_json::json!([
        {
            "id": "m0",
            "role": "assistant",
            "time_created": 100.0,
            "parts": [{
                "type": "tool",
                "tool": "Read",
                "state": {"status": "completed", "output": "{\"type\":\"image\",\"label\":\"image\"}"}
            }]
        },
        {
            "id": "m1",
            "role": "user",
            "time_created": 200.0,
            "parts": [
                {"type": "text", "text": "screenshot"},
                {"type": "image", "url": "https://example.com/pic.png"}
            ]
        }
    ]))
    .unwrap();
    let mut cache = Cache::open(None).unwrap();
    cache.publish(std::slice::from_mut(&mut session)).unwrap();
    let mut kinds = Vec::new();
    visit_detail_message_page_raw(
        cache.connection(),
        session.head,
        None,
        None,
        |_, _| false,
        |raw| {
            kinds.push(matches!(raw.parts, RawMessageParts::RawJson(_)));
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(kinds, vec![true, false]);
}
