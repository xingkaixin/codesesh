use super::StorageProgress;
use crate::model::{Message, MessagePart, SessionReference};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

const REVISION_KEY: &str = "search_text_v2";
const CURSOR_KEY: &str = "search_text_v2_cursor";
const TOOL_TEXT_EDGE_BYTES: usize = 64 * 1024;
const MESSAGE_TEXT_EDGE_BYTES: usize = 64 * 1024;
const BLOB_MIN_BYTES: usize = 256;
const HEX_BLOB_MIN_BYTES: usize = 128;
const DATA_URI_BASE64_MIN_BYTES: usize = 64;
const FTS_MERGE_PAGES: i64 = 64;
const INDEX_KEY: &str = "message_fts_v2";
const INDEX_CURSOR_KEY: &str = "message_fts_v2_cursor";
const LEGACY_INDEX_KEY: &str = "message_fts_v1";
const LEGACY_INDEX_CURSOR_KEY: &str = "message_fts_v1_cursor";
const BATCH: usize = 500;
const INDEX_SCHEMA: &str = "CREATE VIRTUAL TABLE IF NOT EXISTS message_fts USING fts5(content_text, code_tokens, content='', contentless_delete=1);
    CREATE VIRTUAL TABLE IF NOT EXISTS session_title_fts USING fts5(title, code_tokens, content='', contentless_delete=1);";

pub(super) fn message_text(message: &Message) -> String {
    text(
        super::role_name(&message.role),
        message.agent.as_deref(),
        message.model.as_deref(),
        &message.parts,
    )
}

fn text(role: &str, agent: Option<&str>, model: Option<&str>, parts: &[MessagePart]) -> String {
    let mut fields = vec![role.to_owned()];
    for value in [agent, model].into_iter().flatten() {
        push(value, &mut fields);
    }
    for part in parts {
        match part {
            MessagePart::Text { text, .. } => {
                fields.push("text".into());
                push(text, &mut fields);
            }
            MessagePart::Reasoning { text, .. } => {
                fields.push("reasoning".into());
                push(text, &mut fields);
            }
            MessagePart::Plan { text, .. } => {
                fields.push("plan".into());
                push(text, &mut fields);
            }
            MessagePart::Image { .. } => fields.push("image".into()),
            MessagePart::Tool {
                tool, state, title, ..
            } => {
                fields.push("tool".into());
                if let Some(title) = title {
                    push(title, &mut fields);
                }
                push(tool, &mut fields);
                let mut state_fields = Vec::new();
                push(state.status.as_str(), &mut state_fields);
                for value in [&state.input, &state.output, &state.error, &state.metadata]
                    .into_iter()
                    .flatten()
                {
                    append(value, &mut state_fields);
                }
                if !state_fields.is_empty() {
                    fields.push(edges(state_fields.join("\n")));
                }
            }
        }
    }
    edges_with_limit(fields.join("\n"), MESSAGE_TEXT_EDGE_BYTES)
}

fn append(value: &Value, fields: &mut Vec<String>) {
    match value {
        Value::Null => (),
        Value::String(value) => push(value, fields),
        Value::Array(values) => values.iter().for_each(|value| append(value, fields)),
        Value::Object(values) => values.values().for_each(|value| append(value, fields)),
        value => fields.push(value.to_string()),
    }
}

fn push(value: &str, fields: &mut Vec<String>) {
    let value = value.trim();
    if value.is_empty() || is_blob(value) {
        return;
    }
    let scrubbed = scrub_blobs(value);
    let cleaned = scrubbed.trim();
    if !cleaned.is_empty() {
        fields.push(cleaned.to_owned());
    }
}

fn is_base64_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=' | b'-' | b'_')
}

// Inline images and attachments arrive as base64; their tokens are unique noise for FTS.
fn is_blob(value: &str) -> bool {
    if let Some((header, payload)) = value
        .strip_prefix("data:")
        .and_then(|rest| rest.split_once(";base64,"))
        && header.len() <= 64
        && header
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'+' | b'-' | b'_'))
    {
        let mut non_ws = 0usize;
        for byte in payload.bytes() {
            if byte.is_ascii_whitespace() {
                continue;
            }
            if !is_base64_byte(byte) {
                return false;
            }
            non_ws += 1;
        }
        return non_ws >= DATA_URI_BASE64_MIN_BYTES;
    }
    if value.len() < BLOB_MIN_BYTES {
        return false;
    }
    let mut non_ws = 0usize;
    let mut has_space = false;
    let mut token_len = 0usize;
    for byte in value.bytes() {
        if byte == b'\n' || byte == b'\r' {
            token_len = 0;
            continue;
        }
        if byte == b' ' || byte == b'\t' {
            if token_len > 0 && token_len < 64 {
                return false;
            }
            has_space = true;
            token_len = 0;
            continue;
        }
        if !is_base64_byte(byte) {
            return false;
        }
        non_ws += 1;
        token_len += 1;
    }
    if has_space && token_len > 0 && token_len < 64 {
        return false;
    }
    non_ws >= BLOB_MIN_BYTES
}

fn is_embedded_base64_or_hex(run: &[u8]) -> bool {
    if run.len() >= HEX_BLOB_MIN_BYTES && run.iter().all(u8::is_ascii_hexdigit) {
        return true;
    }
    if run.len() < BLOB_MIN_BYTES {
        return false;
    }
    let mut digits = 0usize;
    let mut upper = 0usize;
    let mut lower = 0usize;
    let mut plus_or_eq = 0usize;
    let mut slashes = 0usize;
    for &b in run {
        if b.is_ascii_digit() {
            digits += 1;
        } else if b.is_ascii_uppercase() {
            upper += 1;
        } else if b.is_ascii_lowercase() {
            lower += 1;
        } else if b == b'+' || b == b'=' {
            plus_or_eq += 1;
        } else if b == b'/' {
            slashes += 1;
        }
    }
    // Require mixed case + digits and either no slashes, base64 punctuation (`+`/`=`),
    // or high character-class diversity so deep Unix paths are preserved.
    digits > 0
        && upper > 0
        && lower > 0
        && (slashes == 0 || plus_or_eq > 0 || (upper >= 16 && digits >= 16 && lower >= 16))
}

fn scrub_blobs(value: &str) -> std::borrow::Cow<'_, str> {
    if value.len() < DATA_URI_BASE64_MIN_BYTES + 14 {
        return std::borrow::Cow::Borrowed(value);
    }
    let bytes = value.as_bytes();
    let mut out: Option<String> = None;
    let mut copied = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'd'
            && bytes[i..].starts_with(b"data:")
            && let Some(rel) = bytes[i + 5..bytes.len().min(i.saturating_add(70))]
                .windows(8)
                .position(|w| w == b";base64,")
        {
            let header = &bytes[i + 5..i + 5 + rel];
            if header.iter().all(|&b| {
                b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'+' | b'-' | b'_')
            }) {
                let payload_start = i + 5 + rel + 8;
                let mut payload_end = payload_start;
                while payload_end < bytes.len() && is_base64_byte(bytes[payload_end]) {
                    payload_end += 1;
                }
                if payload_end - payload_start >= DATA_URI_BASE64_MIN_BYTES {
                    let buf = out.get_or_insert_with(|| String::with_capacity(value.len() / 2));
                    buf.push_str(&value[copied..i]);
                    buf.push(' ');
                    copied = payload_end;
                    i = payload_end;
                    continue;
                }
            }
        }
        if bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'+' | b'/' | b'=') {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'+' | b'/' | b'='))
            {
                i += 1;
            }
            if i - start >= HEX_BLOB_MIN_BYTES && is_embedded_base64_or_hex(&bytes[start..i]) {
                let buf = out.get_or_insert_with(|| String::with_capacity(value.len() / 2));
                buf.push_str(&value[copied..start]);
                buf.push(' ');
                copied = i;
            }
            continue;
        }
        i += 1;
    }
    match out {
        Some(mut buf) => {
            buf.push_str(&value[copied..]);
            std::borrow::Cow::Owned(buf)
        }
        None => std::borrow::Cow::Borrowed(value),
    }
}

fn edges(text: String) -> String {
    edges_with_limit(text, TOOL_TEXT_EDGE_BYTES)
}

fn edges_with_limit(text: String, edge_bytes: usize) -> String {
    if text.len() <= edge_bytes * 2 {
        return text;
    }
    let mut head = edge_bytes;
    while !text.is_char_boundary(head) {
        head -= 1;
    }
    let mut tail = text.len() - edge_bytes;
    while !text.is_char_boundary(tail) {
        tail += 1;
    }
    format!("{}\n{}", &text[..head], &text[tail..])
}

pub(super) fn rebuild(
    db: &Connection,
    progress: &mut dyn FnMut(StorageProgress) -> Result<()>,
) -> Result<()> {
    if meta(db, REVISION_KEY)?.is_some() {
        return Ok(());
    }
    let total: i64 = db.query_row("SELECT COALESCE(MAX(rowid),0) FROM messages", [], |row| {
        row.get(0)
    })?;
    let mut cursor: i64 = meta(db, CURSOR_KEY)?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    while cursor < total {
        progress(StorageProgress {
            phase: "Rebuilding message search text".into(),
            done: cursor as u64,
            total: Some(total as u64),
        })?;
        cursor = batch(db, |db| {
            let mut query = db.prepare_cached(
                "SELECT rowid,role,agent,model,parts_json,content_text FROM messages WHERE rowid>? AND parts_format_version>=1 ORDER BY rowid LIMIT ?",
            )?;
            let rows = query
                .query_map(params![cursor, BATCH as i64], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        super::body::unpack(row.get_ref(4)?)?.into_owned(),
                        super::body::unpack(row.get_ref(5)?)?.into_owned(),
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let mut last = total;
            for (rowid, role, agent, model, raw, stored) in rows {
                let parts: Vec<MessagePart> = serde_json::from_str(&raw)?;
                let next = text(&role, agent.as_deref(), model.as_deref(), &parts);
                if next != stored {
                    db.prepare_cached("UPDATE messages SET content_text=? WHERE rowid=?")?
                        .execute(params![super::body::pack(&next)?, rowid])?;
                    // An interrupted index run must not resume past rows rewritten here.
                    reset_index(db)?;
                }
                last = rowid;
            }
            set_meta(db, CURSOR_KEY, &last.to_string())?;
            Ok(last)
        })?;
    }
    db.execute("DELETE FROM cache_meta WHERE key=?", [CURSOR_KEY])?;
    set_meta(db, REVISION_KEY, "1")
}

pub(super) fn ensure_index(
    db: &Connection,
    progress: &mut dyn FnMut(StorageProgress) -> Result<()>,
) -> Result<()> {
    let legacy = db
        .prepare("SELECT 1 FROM pragma_table_info('session_documents') WHERE name='content_text'")?
        .exists([])?;
    let has_message_code_tokens = db
        .prepare("SELECT 1 FROM pragma_table_info('message_fts') WHERE name='code_tokens'")?
        .exists([])?;
    let has_title_code_tokens = db
        .prepare("SELECT 1 FROM pragma_table_info('session_title_fts') WHERE name='code_tokens'")?
        .exists([])?;
    let has_title_triggers = db
        .prepare("SELECT 1 FROM sqlite_master WHERE type='trigger' AND name IN ('session_title_ai','session_title_ad','session_title_au')")?
        .exists([])?;
    if legacy || !has_message_code_tokens || !has_title_code_tokens || has_title_triggers {
        progress(StorageProgress {
            phase: "Preparing message search index".into(),
            done: 0,
            total: None,
        })?;
        batch(db, |db| {
            db.execute_batch(
                "DROP TRIGGER IF EXISTS session_documents_ai;
                 DROP TRIGGER IF EXISTS session_documents_ad;
                 DROP TRIGGER IF EXISTS session_documents_au;
                 DROP TABLE IF EXISTS session_documents_fts;
                 DROP TRIGGER IF EXISTS session_title_ai;
                 DROP TRIGGER IF EXISTS session_title_ad;
                 DROP TRIGGER IF EXISTS session_title_au;",
            )?;
            if legacy {
                db.execute_batch("ALTER TABLE session_documents DROP COLUMN content_text")?;
            }
            if !has_message_code_tokens {
                db.execute_batch("DROP TABLE IF EXISTS message_fts")?;
            }
            if !has_title_code_tokens {
                db.execute_batch("DROP TABLE IF EXISTS session_title_fts")?;
            }
            db.execute_batch(INDEX_SCHEMA)?;
            reset_index(db)
        })?;
    }
    if meta(db, INDEX_KEY)?.is_some() {
        return Ok(());
    }
    let total: i64 = db.query_row("SELECT COALESCE(MAX(rowid),0) FROM messages", [], |row| {
        row.get(0)
    })?;
    let mut cursor = match meta(db, INDEX_CURSOR_KEY)?.and_then(|value| value.parse().ok()) {
        Some(cursor) => cursor,
        None => {
            db.execute(
                "INSERT INTO message_fts(message_fts) VALUES('delete-all')",
                [],
            )?;
            0
        }
    };
    while cursor < total {
        progress(StorageProgress {
            phase: "Indexing messages for search".into(),
            done: cursor as u64,
            total: Some(total as u64),
        })?;
        cursor = batch(db, |db| {
            let mut query = db.prepare_cached(
                "SELECT rowid,content_text FROM messages WHERE rowid>? ORDER BY rowid LIMIT ?",
            )?;
            let mut rows = query.query(params![cursor, BATCH as i64])?;
            let mut last = total;
            while let Some(row) = rows.next()? {
                last = row.get(0)?;
                let content = super::body::unpack(row.get_ref(1)?)?;
                index(db, last, &content)?;
            }
            set_meta(db, INDEX_CURSOR_KEY, &last.to_string())?;
            Ok(last)
        })?;
    }
    batch(db, |db| {
        db.execute(
            "INSERT INTO session_title_fts(session_title_fts) VALUES('delete-all')",
            [],
        )?;
        let mut query = db.prepare_cached("SELECT rowid,title FROM sessions ORDER BY rowid")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let rowid: i64 = row.get(0)?;
            let title = row.get_ref(1)?.as_str()?;
            let (indexed, code_tokens) = crate::search::index_parts(title);
            db.prepare_cached(
                "INSERT INTO session_title_fts(rowid,title,code_tokens) VALUES(?,?,?)",
            )?
            .execute(params![rowid, indexed, code_tokens])?;
        }
        db.execute(
            "DELETE FROM cache_meta WHERE key IN (?,?,?)",
            [INDEX_CURSOR_KEY, LEGACY_INDEX_KEY, LEGACY_INDEX_CURSOR_KEY],
        )?;
        merge_fts(db, FTS_MERGE_PAGES)?;
        set_meta(db, INDEX_KEY, "1")
    })
}

pub(super) fn merge_fts(db: &Connection, pages: i64) -> Result<()> {
    db.prepare_cached("INSERT INTO message_fts(message_fts, rank) VALUES('merge', ?)")?
        .execute([pages])?;
    Ok(())
}

pub(super) fn reset_index(db: &Connection) -> Result<()> {
    db.execute(
        "DELETE FROM cache_meta WHERE key IN (?,?,?,?)",
        [
            INDEX_KEY,
            INDEX_CURSOR_KEY,
            LEGACY_INDEX_KEY,
            LEGACY_INDEX_CURSOR_KEY,
        ],
    )?;
    Ok(())
}

pub(super) fn index(db: &Connection, rowid: i64, text: &str) -> Result<()> {
    let (indexed, code_tokens) = crate::search::index_parts(text);
    db.prepare_cached("INSERT INTO message_fts(rowid,content_text,code_tokens) VALUES(?,?,?)")?
        .execute(params![rowid, indexed, code_tokens])?;
    Ok(())
}

pub(super) fn index_title(db: &Connection, rowid: i64, title: &str) -> Result<()> {
    db.prepare_cached("DELETE FROM session_title_fts WHERE rowid=?")?
        .execute([rowid])?;
    let (indexed, code_tokens) = crate::search::index_parts(title);
    db.prepare_cached("INSERT INTO session_title_fts(rowid,title,code_tokens) VALUES(?,?,?)")?
        .execute(params![rowid, indexed, code_tokens])?;
    Ok(())
}

pub(super) fn index_title_for_reference(
    db: &Connection,
    reference: &SessionReference,
    title: &str,
) -> Result<()> {
    if let Some(rowid) = db
        .prepare_cached(
            "SELECT rowid FROM sessions WHERE source_node_id=? AND agent_name=? AND session_id=?",
        )?
        .query_row(
            params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ],
            |row| row.get::<_, i64>(0),
        )
        .optional()?
    {
        index_title(db, rowid, title)?;
    }
    Ok(())
}

pub(super) fn forget_title(db: &Connection, reference: &SessionReference) -> Result<()> {
    db.prepare_cached(
        "DELETE FROM session_title_fts WHERE rowid IN (SELECT rowid FROM sessions WHERE source_node_id=? AND agent_name=? AND session_id=?)",
    )?
    .execute(params![
        reference.source_node_id,
        reference.agent_name,
        reference.session_id
    ])?;
    Ok(())
}

pub(super) fn forget(
    db: &Connection,
    reference: &SessionReference,
    indexes: std::ops::Range<i64>,
) -> Result<()> {
    let args = params![
        reference.source_node_id,
        reference.agent_name,
        reference.session_id,
        indexes.start,
        indexes.end
    ];
    db.prepare_cached(
        "DELETE FROM message_fts WHERE rowid IN (SELECT rowid FROM messages WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index>=? AND message_index<?)",
    )?
    .execute(args)?;
    Ok(())
}

fn batch<T>(db: &Connection, work: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
    db.execute_batch("BEGIN IMMEDIATE")?;
    match work(db) {
        Ok(value) => {
            db.execute_batch("COMMIT")?;
            Ok(value)
        }
        Err(error) => {
            let _ = db.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

fn set_meta(db: &Connection, key: &str, value: &str) -> Result<()> {
    db.execute(
        "INSERT INTO cache_meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn meta(db: &Connection, key: &str) -> Result<Option<String>> {
    Ok(db
        .query_row("SELECT value FROM cache_meta WHERE key=?", [key], |row| {
            row.get(0)
        })
        .optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_message_index_is_rebuilt_on_open() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("cache.db");
        let mut session = super::super::tests::source(root.path(), "missing");
        let mut cache = super::super::Cache::open(Some(&path)).unwrap();
        cache.publish(std::slice::from_mut(&mut session)).unwrap();
        cache
            .connection()
            .execute_batch("DROP TABLE message_fts")
            .unwrap();
        drop(cache);
        let mut cache = super::super::Cache::open(Some(&path)).unwrap();
        cache.publish(std::slice::from_mut(&mut session)).unwrap();
        let results =
            crate::search::search_sessions(cache.connection(), "Fixture", &Default::default())
                .unwrap();
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn legacy_session_documents_move_to_message_index() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("cache.db");
        let mut session = super::super::tests::source(root.path(), "legacy");
        let mut cache = super::super::Cache::open(Some(&path)).unwrap();
        cache.publish(std::slice::from_mut(&mut session)).unwrap();
        cache
            .connection()
            .execute_batch(&format!(
                "DROP TABLE message_fts;
                 ALTER TABLE session_documents ADD COLUMN content_text TEXT NOT NULL DEFAULT 'legacy';
                 CREATE VIRTUAL TABLE session_documents_fts USING fts5(title, content_text, content='session_documents', content_rowid='id');
                 DELETE FROM cache_meta WHERE key='{INDEX_KEY}';"
            ))
            .unwrap();
        drop(cache);
        let cache = super::super::Cache::open(Some(&path)).unwrap();
        let legacy: i64 = cache
            .connection()
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name='session_documents_fts' OR sql LIKE '%content_text TEXT NOT NULL DEFAULT ''legacy''%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(legacy, 0);
        let search = |query: &str| {
            crate::search::search_sessions(cache.connection(), query, &Default::default())
                .unwrap()
                .len()
        };
        assert_eq!(
            (search("Fixture"), search("中文"), search("legacy")),
            (1, 1, 0)
        );
    }

    #[test]
    fn scrubs_embedded_blobs_preserves_paths_and_caps_total_message_text() {
        let base64_payload = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/".repeat(12);
        let hex_payload = "deadbeef01234567".repeat(12);
        let deep_path = "/Users/dev/workspace/project/crates/codesesh-core/src/storage/search_text/deeply/nested/module/sub/component/handler/file_name_v2.rs";
        let input = format!(
            "before data:image/png;base64,{base64_payload} middle {hex_payload} {base64_payload} {deep_path} after"
        );
        let parts = vec![MessagePart::Text {
            text: input,
            time_created: None,
        }];
        let indexed = text("assistant", None, None, &parts);
        assert!(indexed.contains("before"));
        assert!(indexed.contains("middle"));
        assert!(indexed.contains("after"));
        assert!(indexed.contains(deep_path));
        assert!(!indexed.contains(&base64_payload));
        assert!(!indexed.contains(&hex_payload));

        let huge_parts: Vec<MessagePart> = (0..6)
            .map(|i| MessagePart::Text {
                text: format!("head-{i} {} tail-{i}", "x".repeat(40 * 1024)),
                time_created: None,
            })
            .collect();
        let capped = text("assistant", None, None, &huge_parts);
        assert!(capped.len() <= MESSAGE_TEXT_EDGE_BYTES * 2 + 16);
        assert!(capped.contains("head-0"));
        assert!(capped.contains("tail-5"));
    }

    #[test]
    fn scrub_blobs_handles_data_prefix_near_multibyte_utf8_boundaries() {
        let padding_tail = "更新笔记……中文内容😀结束".repeat(6);
        for pad in 0..80 {
            let input = format!(
                "{}data:{}…{}",
                "前缀".repeat(3),
                "a".repeat(pad),
                padding_tail
            );
            assert_eq!(scrub_blobs(&input).as_ref(), input.as_str());
        }

        let trailing = format!("{}data:", "中文说明".repeat(20));
        assert_eq!(scrub_blobs(&trailing).as_ref(), trailing.as_str());

        let base64_payload = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/".repeat(4);
        let mixed = format!("中文前data:image/png;base64,{base64_payload}…中文后");
        let scrubbed = scrub_blobs(&mixed);
        assert!(scrubbed.contains("中文前"));
        assert!(scrubbed.contains("…中文后"));
        assert!(!scrubbed.contains(&base64_payload));
    }
}
