use super::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn fixture(root: &Path, compressed: bool, extra: Value, events: &[Value]) -> PathBuf {
    let mut h = json!({"type":"session","version":0,"id":"child","cwd":"/tmp/project","createdAt":100,"delegationDepth":0});
    for (key, value) in extra.as_object().unwrap() {
        h[key] = value.clone();
    }
    let dir = root.join("sessions/--tmp-project--/child");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(if compressed {
        "session.jsonl.zstd"
    } else {
        "session.jsonl"
    });
    let mut bytes = Vec::new();
    for value in std::iter::once(&h).chain(events) {
        let line = format!("{value}\n");
        if compressed {
            bytes.extend(zstd::stream::encode_all(line.as_bytes(), 1).unwrap());
        } else {
            bytes.extend(line.as_bytes());
        }
    }
    fs::write(&path, bytes).unwrap();
    path
}
fn event(kind: &str, seq: u64, data: Value) -> Value {
    json!({"type":kind,"seq":seq,"time":100+seq,"surfaceOp":"append","data":data})
}
fn user(seq: u64, s: &str) -> Value {
    event(
        "user/message",
        seq,
        json!({"id":format!("u{seq}"),"source":{"kind":"user"},"content":[{"type":"text","text":s}]}),
    )
}
fn assistant(seq: u64, s: &str) -> Value {
    event(
        "assistant/message",
        seq,
        json!({"turn":1,"step":1,"message":{"id":"answer","source":{"provider":"deepseek","model":"deepseek-chat"},"content":[{"type":"text","text":s}]},"usage":{"inputTokens":10,"cacheReadTokens":3,"cacheWriteTokens":2,"outputTokens":8,"reasoningTokens":2}}),
    )
}
#[test]
fn plaintext_and_zstd_preserve_prefix_fork_usage_and_tools() {
    for compressed in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let events = vec![
            user(0, "Parent prompt"),
            assistant(1, "Parent reply"),
            user(2, "Child question"),
            event(
                "assistant/chunk",
                3,
                json!({"turn":2,"step":1,"chunk":{"type":"text-delta","index":0,"text":"obsolete"}}),
            ),
            event(
                "assistant/message",
                4,
                json!({"turn":2,"step":1,"message":{"id":"child-answer","source":{"model":"deepseek-chat"},"content":[{"type":"tool-call","id":"call","name":"read_file","arguments":"{\"path\":\"src/main.rs\"}"}]},"usage":{"inputTokens":10,"cacheReadTokens":3,"cacheWriteTokens":2,"outputTokens":8,"reasoningTokens":2}}),
            ),
            event(
                "tool/call",
                5,
                json!({"callId":"call","name":"read_file","arguments":{"path":"src/main.rs"}}),
            ),
            event(
                "tool/result",
                6,
                json!({"message":{"source":{"kind":"tool","callId":"call"},"content":[{"type":"tool-result","toolCallId":"call","content":[{"type":"text","text":"hello"}]}]}}),
            ),
        ];
        let path = fixture(
            temp.path(),
            compressed,
            json!({"parentSession":"parent","seedLength":2}),
            &events,
        );
        let mut bytes = fs::read(&path).unwrap();
        bytes.extend(if compressed {
            &[0x28, 0xb5, 0x2f][..]
        } else {
            b"{unfinished"
        });
        fs::write(&path, bytes).unwrap();
        let parsed = scan(temp.path(), &Pricing::bundled()).unwrap();
        crate::pricing::assert_cached_repricing(|pricing| scan(temp.path(), pricing).unwrap());
        let d = &parsed[0].detail;
        assert_eq!(d.head.title, "Child question");
        assert_eq!(
            d.head.parent_reference.as_ref().unwrap().session_id,
            "parent"
        );
        assert_eq!(d.messages.len(), 2);
        assert_eq!(d.head.stats.total_input_tokens, 15.0);
        assert_eq!(d.head.stats.total_output_tokens, 8.0);
        assert_eq!(d.messages[1].parts.len(), 1);
        let MessagePart::Tool { state, .. } = &d.messages[1].parts[0] else {
            panic!("tool expected")
        };
        assert_eq!(state.status, crate::model::ToolPartStatus::Completed);
    }
}
#[test]
fn packed_rows_rebuild_stream_and_validate_sequence() {
    let temp = tempfile::tempdir().unwrap();
    let rows = vec![
        user(0, "Prompt"),
        event(
            "request/context",
            1,
            json!({"provider":"deepseek","model":"deepseek-chat"}),
        ),
        json!({"type":"text-chunks","seq0":2,"time0":102,"data":{"turn":1,"step":1,"index":0,"texts":["hello ","world"],"dt":[3]}}),
        event(
            "assistant/chunk",
            4,
            json!({"turn":1,"step":1,"chunk":{"type":"usage","usage":{"inputTokens":4,"outputTokens":5}}}),
        ),
    ];
    fixture(temp.path(), true, json!({}), &rows);
    let p = scan(temp.path(), &Pricing::bundled()).unwrap();
    let m = &p[0].detail.messages[1];
    assert_eq!(m.id, "dsh-step-1-1");
    assert_eq!(m.model.as_deref(), Some("deepseek-chat"));
    assert_eq!(m.tokens.as_ref().unwrap().input, Some(4.0));
    assert!(matches!(&m.parts[0],MessagePart::Text{text,..} if text=="hello world"));
    let mut bad = rows;
    bad[2]["seq0"] = json!(3);
    fixture(temp.path(), true, json!({}), &bad);
    assert!(scan(temp.path(), &Pricing::bundled()).unwrap().is_empty());
}
#[test]
fn attachments_require_verified_digest_and_keep_missing_placeholders() {
    let temp = tempfile::tempdir().unwrap();
    let bytes = b"test image";
    let digest = crate::hash::hex(&Sha256::digest(bytes));
    let attachment = json!({"type":"image","attachment":{"attachmentId":format!("sha256:{digest}"),"mediaType":"image/png","bytes":bytes.len()}});
    let mut prompt = user(0, "");
    prompt["data"]["content"] = json!([attachment]);
    fixture(temp.path(), false, json!({}), &[prompt]);
    let missing = scan(temp.path(), &Pricing::bundled()).unwrap();
    assert!(
        matches!(&missing[0].detail.messages[0].parts[0],MessagePart::Text{text,..} if text=="Image attachment unavailable")
    );
    let dir = temp
        .path()
        .join("attachments/v1/objects")
        .join(&digest[..2]);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(&digest), bytes).unwrap();
    let verified = scan_changed(
        temp.path(),
        &Pricing::bundled(),
        &[dir.join(&digest)],
        &missing
            .iter()
            .map(crate::agents::SessionRecord::from)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(matches!(
        &verified.upserts[0].detail.messages[0].parts[0],
        MessagePart::Image {
            url: None,
            data: None,
            mime_type: Some(mime),
            ..
        } if mime == "image/png"
    ));
    fs::remove_file(dir.join(&digest)).unwrap();
    let deleted = scan_changed(
        temp.path(),
        &Pricing::bundled(),
        &[dir.join(&digest)],
        &verified
            .upserts
            .iter()
            .map(crate::agents::SessionRecord::from)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(
        matches!(&deleted.upserts[0].detail.messages[0].parts[0], MessagePart::Text { text, .. } if text == "Image attachment unavailable")
    );
    assert!(deleted.removed.is_empty());
}
#[test]
fn parent_session_id_precedence_and_fallback() {
    let temp = tempfile::tempdir().unwrap();
    let pricing = Pricing::bundled();

    fixture(
        temp.path(),
        false,
        json!({"parentSessionId": "  parent-new  "}),
        &[user(0, "Prompt")],
    );
    let parsed = scan(temp.path(), &pricing).unwrap();
    assert_eq!(
        parsed[0]
            .head
            .parent_reference
            .as_ref()
            .map(|r| r.session_id.as_str()),
        Some("parent-new")
    );

    fixture(
        temp.path(),
        false,
        json!({"parentSessionId": "parent-new", "parentSession": "parent-old"}),
        &[user(0, "Prompt")],
    );
    let parsed = scan(temp.path(), &pricing).unwrap();
    assert_eq!(
        parsed[0]
            .head
            .parent_reference
            .as_ref()
            .map(|r| r.session_id.as_str()),
        Some("parent-new")
    );

    fixture(
        temp.path(),
        false,
        json!({"parentSessionId": "   ", "parentSession": " parent-old "}),
        &[user(0, "Prompt")],
    );
    let parsed = scan(temp.path(), &pricing).unwrap();
    assert_eq!(
        parsed[0]
            .head
            .parent_reference
            .as_ref()
            .map(|r| r.session_id.as_str()),
        Some("parent-old")
    );

    fixture(
        temp.path(),
        false,
        json!({"parentSession": "parent-legacy"}),
        &[user(0, "Prompt")],
    );
    let parsed = scan(temp.path(), &pricing).unwrap();
    assert_eq!(
        parsed[0]
            .head
            .parent_reference
            .as_ref()
            .map(|r| r.session_id.as_str()),
        Some("parent-legacy")
    );

    fixture(
        temp.path(),
        false,
        json!({"parentSessionId": " child "}),
        &[user(0, "Prompt")],
    );
    let parsed = scan(temp.path(), &pricing).unwrap();
    assert_eq!(parsed[0].head.parent_reference, None);

    fixture(
        temp.path(),
        false,
        json!({"parentSessionId": 42}),
        &[user(0, "Prompt")],
    );
    assert!(scan(temp.path(), &pricing).unwrap().is_empty());
}

#[test]
fn reads_the_newest_session_generation() {
    let temp = tempfile::tempdir().unwrap();
    let age = |path: &Path, seconds| {
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
            .unwrap();
    };
    let v2_plain_tmp = fixture(
        temp.path(),
        false,
        json!({"version":2}),
        &[user(0, "Plaintext v2")],
    );
    let v2_plain = v2_plain_tmp.with_file_name("session.v2.jsonl");
    fs::rename(&v2_plain_tmp, &v2_plain).unwrap();

    let v2_zstd_tmp = fixture(
        temp.path(),
        true,
        json!({"version":2}),
        &[user(0, "Compressed v2")],
    );
    let v2_zstd = v2_zstd_tmp.with_file_name("session.v2.jsonl.zstd");
    fs::rename(&v2_zstd_tmp, &v2_zstd).unwrap();

    age(&v2_plain, 1);
    age(&v2_zstd, 2);
    let parsed = scan(temp.path(), &Pricing::bundled()).unwrap();
    assert_eq!(parsed[0].source, v2_plain);
    assert_eq!(parsed[0].head.title, "Plaintext v2");

    let v3_zstd_tmp = fixture(
        temp.path(),
        true,
        json!({"version":3}),
        &[user(0, "Compressed v3")],
    );
    let v3_zstd = v3_zstd_tmp.with_file_name("session.v3.jsonl.zstd");
    fs::rename(&v3_zstd_tmp, &v3_zstd).unwrap();

    age(&v3_zstd, 0);
    let parsed = scan(temp.path(), &Pricing::bundled()).unwrap();
    assert_eq!(parsed[0].source, v3_zstd);
    assert_eq!(parsed[0].head.title, "Compressed v3");
}

#[test]
fn excludes_events_seeded_before_the_v2_end_seed_marker() {
    let temp = tempfile::tempdir().unwrap();
    let path = fixture(
        temp.path(),
        false,
        json!({"version":2,"isSeeded":true}),
        &[
            user(0, "Parent prompt"),
            assistant(1, "Parent reply"),
            event("session/end-seed", 2, json!({"inherited":true})),
            user(3, "Child question"),
            assistant(4, "Child reply"),
        ],
    );
    fs::rename(&path, path.with_file_name("session.v2.jsonl")).unwrap();
    let parsed = scan(temp.path(), &Pricing::bundled()).unwrap();
    let d = &parsed[0].detail;
    assert_eq!(d.head.title, "Child question");
    assert_eq!(d.messages.len(), 2);
    assert_eq!(d.head.stats.total_input_tokens, 15.0);
}

#[test]
fn matches_node_projection_for_forked_streamed_tools() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/node-projection.json")).unwrap();
    let temporary = tempfile::tempdir().unwrap();
    let projected = project::project(
        &fixture["header"],
        fixture["events"].as_array().unwrap(),
        temporary.path(),
        &Pricing::bundled(),
    )
    .unwrap();
    let expected: Vec<Message> =
        serde_json::from_value(fixture["expected"]["messages"].clone()).unwrap();
    fn numeric_json(mut value: Value) -> Value {
        match &mut value {
            Value::Number(number) => {
                *number = serde_json::Number::from_f64(number.as_f64().unwrap()).unwrap()
            }
            Value::Array(values) => values
                .iter_mut()
                .for_each(|value| *value = numeric_json(value.take())),
            Value::Object(values) => values
                .values_mut()
                .for_each(|value| *value = numeric_json(value.take())),
            _ => {}
        }
        value
    }
    assert_eq!(
        numeric_json(serde_json::to_value(&projected.messages).unwrap()),
        numeric_json(serde_json::to_value(&expected).unwrap())
    );
    let stats: SessionStats = serde_json::from_value(fixture["expected"]["stats"].clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&projected.stats).unwrap(),
        serde_json::to_value(&stats).unwrap()
    );
    assert_eq!(
        projected.updated,
        fixture["expected"]["time_updated"].as_f64().unwrap()
    );
    assert_eq!(
        projected.title.and_then(|s| project::title(&s)).as_deref(),
        fixture["expected"]["title"].as_str()
    );
}

#[test]
fn skips_corrupt_sessions_without_failing_the_source() {
    let temp = tempfile::tempdir().unwrap();
    let path = fixture(temp.path(), false, json!({}), &[user(0, "keep")]);
    let other = temp.path().join("sessions/--tmp-project--/other");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("session.jsonl"), "invalid header\n").unwrap();
    let mut unplaced = user(0, "prompt");
    unplaced.as_object_mut().unwrap().remove("surfaceOp");
    let broken = temp.path().join("sessions/--tmp-project--/broken");
    fs::create_dir_all(&broken).unwrap();
    fs::write(
        broken.join("session.jsonl"),
        format!(
            "{}\n{unplaced}\n",
            json!({"type":"session","version":0,"id":"broken","cwd":"/tmp/project","createdAt":100,"delegationDepth":0})
        ),
    )
    .unwrap();
    let parsed = scan(temp.path(), &Pricing::bundled()).unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].source, path);
    let parsed = scan_changed(
        temp.path(),
        &Pricing::bundled(),
        std::slice::from_ref(&path),
        &[],
    )
    .unwrap();
    assert_eq!(parsed.upserts.len(), 1);
    fs::remove_file(&path).unwrap();
    let delta = scan_changed(
        temp.path(),
        &Pricing::bundled(),
        &[path],
        &parsed
            .upserts
            .iter()
            .map(crate::agents::SessionRecord::from)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(delta.upserts.is_empty());
    assert_eq!(
        delta.removed,
        vec![parsed.upserts[0].head.reference.clone()]
    );
}

#[test]
fn corrupt_or_in_flight_cached_session_errors_instead_of_removing() {
    let temp = tempfile::tempdir().unwrap();
    let pricing = Pricing::bundled();
    let path = fixture(temp.path(), false, json!({}), &[user(0, "Keep cached")]);
    let previous: Vec<_> = scan(temp.path(), &pricing)
        .unwrap()
        .iter()
        .map(crate::agents::SessionRecord::from)
        .collect();
    assert_eq!(previous.len(), 1);

    let original = fs::read(&path).unwrap();
    fs::write(&path, "{\"type\":\"session\",\"truncated\":").unwrap();
    assert!(
        scan_changed(
            temp.path(),
            &pricing,
            std::slice::from_ref(&path),
            &previous
        )
        .is_err()
    );

    fs::write(&path, &original).unwrap();
    let next_gen = path.with_file_name("session.v2.jsonl");
    fs::write(
        &next_gen,
        format!(
            "{}\n",
            json!({"type":"session","version":2,"id":"child","cwd":"/tmp/project","createdAt":100,"delegationDepth":0})
        ),
    )
    .unwrap();
    assert!(
        scan_changed(
            temp.path(),
            &pricing,
            std::slice::from_ref(&next_gen),
            &previous
        )
        .is_err()
    );

    fs::remove_file(&next_gen).unwrap();
    fs::remove_file(&path).unwrap();
    let deleted = scan_changed(temp.path(), &pricing, &[path], &previous).unwrap();
    assert!(deleted.upserts.is_empty());
    assert_eq!(deleted.removed, vec![previous[0].head.reference.clone()]);
}

fn zstd_rle_bomb(blocks: usize, fill: u8) -> Vec<u8> {
    // Valid RFC 8878 Zstd frame with `blocks` RLE blocks of 128 KiB each.
    let mut out = vec![0x28, 0xb5, 0x2f, 0xfd, 0x00, 0x50];
    for i in 0..blocks {
        let last = u32::from(i + 1 == blocks);
        let header: u32 = (131_072 << 3) | (1 << 1) | last;
        out.extend_from_slice(&header.to_le_bytes()[..3]);
        out.push(fill);
    }
    out
}

#[test]
fn skips_zstd_decompression_bomb_and_enforces_cumulative_session_limit() {
    let temp = tempfile::tempdir().unwrap();
    let pricing = Pricing::bundled();
    let good = fixture(temp.path(), true, json!({}), &[user(0, "valid session")]);

    // 2048 * 128 KiB = 256 MiB uncompressed from an 8198-byte Zstd RLE frame.
    let bomb = zstd_rle_bomb(2048, b' ');
    assert_eq!(bomb.len(), 8198);
    let bomb_dir = temp.path().join("sessions/--tmp-project--/bomb");
    fs::create_dir_all(&bomb_dir).unwrap();
    let bomb_path = bomb_dir.join("session.jsonl.zstd");
    fs::write(&bomb_path, &bomb).unwrap();

    // Uncached scan skips the oversized session safely and still returns valid sessions.
    let parsed = scan(temp.path(), &pricing).unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].source, good);

    // A cached session that grows past the limit surfaces an error rather than being silently deleted.
    let previous: Vec<_> = parsed
        .iter()
        .map(crate::agents::SessionRecord::from)
        .collect();
    fs::write(&good, &bomb).unwrap();
    let err = scan_changed(
        temp.path(),
        &pricing,
        std::slice::from_ref(&good),
        &previous,
    )
    .expect_err("cached DSH session exceeding decompression limit must error");
    assert!(err.is::<InvalidSession>());

    // Multi-frame cumulative limit: each individual frame is below max_frame_bytes,
    // but their combined decompressed size exceeds max_session_bytes.
    let header_line = format!(
        "{}\n",
        json!({"type":"session","version":0,"id":"multi","cwd":"/tmp/project","createdAt":100,"delegationDepth":0})
    );
    let event_a = format!("{}\n", user(0, &"a".repeat(200)));
    let event_b = format!("{}\n", user(1, &"b".repeat(200)));
    let mut multi = Vec::new();
    for line in [&header_line, &event_a, &event_b] {
        multi.extend(zstd::stream::encode_all(line.as_bytes(), 1).unwrap());
    }
    let total_bytes = (header_line.len() + event_a.len() + event_b.len()) as u64;
    let max_frame = event_a.len().max(event_b.len()) as u64 + 16;
    assert!(log::decode_with_limits(&bomb_path, &multi, true, max_frame, total_bytes).is_ok());
    assert!(log::decode_with_limits(&bomb_path, &multi, true, max_frame, total_bytes - 1).is_err());
}
