use super::StorageProgress;
use crate::model::{CostSource, Message, Role, SessionReference};
use anyhow::Result;
use rusqlite::{
    Connection, OptionalExtension, params,
    types::{Type, Value, ValueRef},
};
use std::{borrow::Cow, cell::RefCell, collections::HashMap};

const LEVEL: i32 = 3;
const KEY: &str = "message_parts_zstd_v1";
const CURSOR_KEY: &str = "message_parts_zstd_v1_cursor";
const CONTENT_TEXT_KEY: &str = "content_text_zstd_v1";
const CONTENT_TEXT_CURSOR_KEY: &str = "content_text_zstd_v1_cursor";
const INLINE_IMAGES_KEY: &str = "inline_images_cleanup_v1";
const INLINE_IMAGES_CURSOR_KEY: &str = "inline_images_cleanup_v1_cursor";
const INLINE_IMAGES_MODIFIED_KEY: &str = "inline_images_cleanup_v1_modified";
const BATCH: i64 = 500;
const INLINE_IMAGES_BATCH: i64 = 100;

thread_local! {
    // One context per thread; creating a zstd context per message showed up in search.
    static COMPRESSOR: RefCell<Option<zstd::bulk::Compressor<'static>>> = const { RefCell::new(None) };
    static DECOMPRESSOR: RefCell<Option<zstd::bulk::Decompressor<'static>>> = const { RefCell::new(None) };
}

/// Message parts are zstd blobs when that is smaller; short ones stay text.
pub(crate) fn pack(text: &str) -> Result<Value> {
    let compressed = COMPRESSOR.with_borrow_mut(|compressor| -> std::io::Result<Vec<u8>> {
        let compressor = match compressor {
            Some(compressor) => compressor,
            None => compressor.insert(zstd::bulk::Compressor::new(LEVEL)?),
        };
        compressor.compress(text.as_bytes())
    })?;
    Ok(if compressed.len() < text.len() {
        Value::Blob(compressed)
    } else {
        Value::Text(text.to_owned())
    })
}

fn decompress(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let Ok(Some(size)) = zstd::zstd_safe::get_frame_content_size(bytes) else {
        return zstd::stream::decode_all(bytes);
    };
    DECOMPRESSOR.with_borrow_mut(|decompressor| {
        let decompressor = match decompressor {
            Some(decompressor) => decompressor,
            None => decompressor.insert(zstd::bulk::Decompressor::new()?),
        };
        decompressor.decompress(bytes, usize::try_from(size).map_err(std::io::Error::other)?)
    })
}

pub(crate) fn decode_parts(
    raw: &str,
    version: i64,
) -> rusqlite::Result<Vec<crate::model::MessagePart>> {
    if version < 1 {
        return Ok(super::legacy_parts::normalize(raw));
    }
    serde_json::from_str(raw)
        .map_err(|error| rusqlite::Error::FromSqlConversionFailure(0, Type::Text, error.into()))
}

pub(crate) fn unpack(value: ValueRef<'_>) -> rusqlite::Result<Cow<'_, str>> {
    match value {
        ValueRef::Text(bytes) => std::str::from_utf8(bytes)
            .map(Cow::Borrowed)
            .map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(0, Type::Text, error.into())
            }),
        ValueRef::Blob(bytes) => decompress(bytes)
            .map_err(Into::into)
            .and_then(|bytes| String::from_utf8(bytes).map_err(Into::into))
            .map(Cow::Owned)
            .map_err(|error: Box<dyn std::error::Error + Send + Sync>| {
                rusqlite::Error::FromSqlConversionFailure(0, Type::Blob, error)
            }),
        other => Err(rusqlite::Error::InvalidColumnType(
            0,
            "message body".into(),
            other.data_type(),
        )),
    }
}

/// Compresses parts written before schema 37 in resumable batches.
pub(super) fn compress_existing(
    db: &Connection,
    progress: &mut dyn FnMut(StorageProgress) -> Result<()>,
) -> Result<()> {
    compress_text_column(
        db,
        "SELECT rowid,parts_json FROM messages WHERE rowid>? AND typeof(parts_json)='text' ORDER BY rowid LIMIT ?",
        "UPDATE messages SET parts_json=? WHERE rowid=?",
        "Compressing message parts",
        KEY,
        CURSOR_KEY,
        progress,
    )
}

/// Compresses `messages.content_text` written before schema 40 in resumable batches.
pub(super) fn compress_existing_content_text(
    db: &Connection,
    progress: &mut dyn FnMut(StorageProgress) -> Result<()>,
) -> Result<()> {
    compress_text_column(
        db,
        "SELECT rowid,content_text FROM messages WHERE rowid>? AND typeof(content_text)='text' ORDER BY rowid LIMIT ?",
        "UPDATE messages SET content_text=? WHERE rowid=?",
        "Compressing message search text",
        CONTENT_TEXT_KEY,
        CONTENT_TEXT_CURSOR_KEY,
        progress,
    )
}

fn compress_text_column(
    db: &Connection,
    select_sql: &str,
    update_sql: &str,
    phase: &str,
    key: &str,
    cursor_key: &str,
    progress: &mut dyn FnMut(StorageProgress) -> Result<()>,
) -> Result<()> {
    if meta(db, key)?.is_some() {
        return Ok(());
    }
    let total: i64 = db.query_row("SELECT COALESCE(MAX(rowid),0) FROM messages", [], |row| {
        row.get(0)
    })?;
    let mut cursor: i64 = meta(db, cursor_key)?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    while cursor < total {
        progress(StorageProgress {
            phase: phase.into(),
            done: cursor as u64,
            total: Some(total as u64),
        })?;
        db.execute_batch("BEGIN IMMEDIATE")?;
        let result = (|| -> Result<i64> {
            let rows = db
                .prepare_cached(select_sql)?
                .query_map(params![cursor, BATCH], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let mut last = total;
            for (rowid, text) in rows {
                let packed = pack(&text)?;
                if matches!(packed, Value::Blob(_)) {
                    db.prepare_cached(update_sql)?
                        .execute(params![packed, rowid])?;
                }
                last = rowid;
            }
            db.execute(
                "INSERT INTO cache_meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![cursor_key, last.to_string()],
            )?;
            Ok(last)
        })();
        match result {
            Ok(last) => {
                db.execute_batch("COMMIT")?;
                cursor = last;
            }
            Err(error) => {
                let _ = db.execute_batch("ROLLBACK");
                return Err(error);
            }
        }
    }
    db.execute("DELETE FROM cache_meta WHERE key=?", [cursor_key])?;
    db.execute("INSERT OR REPLACE INTO cache_meta VALUES(?,'1')", [key])?;
    Ok(())
}

fn meta(db: &Connection, key: &str) -> Result<Option<String>> {
    Ok(db
        .query_row("SELECT value FROM cache_meta WHERE key=?", [key], |row| {
            row.get(0)
        })
        .optional()?)
}

/// One-time resumable cleanup after upgrading to schema 44: strips stored inline image base64
/// payloads while keeping `content_chain_digest` and ETags valid, drops legacy `tool_metadata_json`,
/// and optimizes fragmented `message_fts` segments before startup compaction.
pub(super) fn cleanup_inline_images(
    db: &Connection,
    progress: &mut dyn FnMut(StorageProgress) -> Result<()>,
) -> Result<()> {
    if meta(db, INLINE_IMAGES_KEY)?.is_some() {
        return Ok(());
    }
    let total: i64 = db.query_row("SELECT COALESCE(MAX(rowid),0) FROM sessions", [], |row| {
        row.get(0)
    })?;
    if total == 0 {
        db.execute(
            "INSERT OR REPLACE INTO cache_meta VALUES(?,'1')",
            [INLINE_IMAGES_KEY],
        )?;
        return Ok(());
    }
    let mut cursor: i64 = meta(db, INLINE_IMAGES_CURSOR_KEY)?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let mut any_modified = meta(db, INLINE_IMAGES_MODIFIED_KEY)?.as_deref() == Some("1");
    let mut parts_buf = Vec::with_capacity(4096);

    while cursor < total {
        progress(StorageProgress {
            phase: "Cleaning inline image payloads".into(),
            done: cursor as u64,
            total: Some(total as u64),
        })?;
        db.execute_batch("BEGIN IMMEDIATE")?;
        let batch_result = (|| -> Result<(i64, bool)> {
            let sessions = db
                .prepare_cached(
                    "SELECT rowid, source_node_id, agent_name, session_id, total_tokens \
                     FROM sessions WHERE rowid > ? ORDER BY rowid LIMIT ?",
                )?
                .query_map(params![cursor, INLINE_IMAGES_BATCH], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<f64>>(4)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            let batch_count = sessions.len();
            let mut last = total;
            let mut batch_modified = any_modified;

            for (rowid, source_node_id, agent_name, session_id, total_tokens) in sessions {
                let mut modified_parts: HashMap<i64, String> = HashMap::new();
                let mut first_changed: Option<i64> = None;
                {
                    let mut scan_stmt = db.prepare_cached(
                        "SELECT message_index, parts_json, parts_format_version \
                         FROM messages \
                         WHERE source_node_id=?1 AND agent_name=?2 AND session_id=?3 \
                         ORDER BY message_index",
                    )?;
                    let mut rows = scan_stmt.query(params![
                        source_node_id.as_str(),
                        agent_name.as_str(),
                        session_id.as_str(),
                    ])?;
                    while let Some(row) = rows.next()? {
                        let message_index: i64 = row.get(0)?;
                        let parts_format_version: i64 = row.get(2)?;
                        let raw_parts = unpack(row.get_ref(1)?)?;
                        if parts_format_version >= 1
                            && !crate::inline_images::raw_parts_may_contain_inline_image(&raw_parts)
                        {
                            continue;
                        }
                        let mut parts = decode_parts(&raw_parts, parts_format_version)?;
                        if crate::inline_images::strip_from_parts(&mut parts) {
                            parts_buf.clear();
                            super::json::write_message_parts_for_agent(
                                &agent_name,
                                total_tokens.is_some(),
                                &parts,
                                &mut parts_buf,
                            );
                            let serialized =
                                String::from_utf8(parts_buf.clone()).expect("JSON is valid UTF-8");
                            modified_parts.insert(message_index, serialized);
                            first_changed.get_or_insert(message_index);
                        }
                    }
                }

                if let Some(first_changed_idx) = first_changed {
                    let reference = SessionReference {
                        source_node_id: source_node_id.clone(),
                        agent_name: agent_name.clone(),
                        session_id: session_id.clone(),
                    };
                    let (recompute_from, mut digest) = if first_changed_idx == 0 {
                        (0, super::cursor::initial(&reference))
                    } else {
                        let prev: Option<Option<String>> = db
                            .prepare_cached(
                                "SELECT content_chain_digest FROM messages \
                                 WHERE source_node_id=?1 AND agent_name=?2 AND session_id=?3 \
                                   AND message_index=?4",
                            )?
                            .query_row(
                                params![
                                    source_node_id.as_str(),
                                    agent_name.as_str(),
                                    session_id.as_str(),
                                    first_changed_idx - 1,
                                ],
                                |row| row.get(0),
                            )
                            .optional()?;
                        match prev.flatten() {
                            Some(prev_digest) => (first_changed_idx, prev_digest),
                            None => (0, super::cursor::initial(&reference)),
                        }
                    };

                    let mut updates: Vec<(i64, Option<Value>, String)> = Vec::new();
                    {
                        let mut tail_stmt = db.prepare_cached(
                            "SELECT message_index, message_id, role, time_created, time_completed, \
                                    agent, mode, model, provider, tokens_json, cost, cost_source, \
                                    parts_json, parts_format_version, subagent_id, nickname, automated \
                             FROM messages \
                             WHERE source_node_id=?1 AND agent_name=?2 AND session_id=?3 \
                               AND message_index>=?4 \
                             ORDER BY message_index",
                        )?;
                        let mut rows = tail_stmt.query(params![
                            source_node_id.as_str(),
                            agent_name.as_str(),
                            session_id.as_str(),
                            recompute_from,
                        ])?;
                        while let Some(row) = rows.next()? {
                            let message_index: i64 = row.get(0)?;
                            let role_str: String = row.get(2)?;
                            let role = match role_str.as_str() {
                                "user" => Role::User,
                                "assistant" => Role::Assistant,
                                "tool" => Role::Tool,
                                _ => anyhow::bail!("invalid message role: {role_str}"),
                            };
                            let tokens_json: Option<String> = row.get(9)?;
                            let cost_source_str: Option<String> = row.get(11)?;
                            let cost_source = match cost_source_str.as_deref() {
                                Some("recorded") => Some(CostSource::Recorded),
                                Some("estimated") => Some(CostSource::Estimated),
                                _ => None,
                            };
                            let message = Message {
                                cost_inputs: Vec::new(),
                                cost_breakdown: None,
                                id: row.get(1)?,
                                role,
                                agent: row.get(5)?,
                                time_created: row.get(3)?,
                                time_completed: row.get(4)?,
                                mode: row.get(6)?,
                                model: row.get(7)?,
                                provider: row.get(8)?,
                                tokens: None,
                                cost: row.get(10)?,
                                cost_source,
                                parts: Vec::new(),
                                subagent_id: row.get(14)?,
                                nickname: row.get(15)?,
                                automated: row.get::<_, bool>(16)?.then_some(true),
                            };
                            if let Some(new_parts) = modified_parts.remove(&message_index) {
                                digest = super::cursor::advance(
                                    &digest,
                                    &message,
                                    &new_parts,
                                    tokens_json.as_deref(),
                                    1,
                                )?;
                                updates.push((
                                    message_index,
                                    Some(pack(&new_parts)?),
                                    digest.clone(),
                                ));
                            } else {
                                let raw_parts = unpack(row.get_ref(12)?)?;
                                let format: i64 = row.get(13)?;
                                digest = super::cursor::advance(
                                    &digest,
                                    &message,
                                    &raw_parts,
                                    tokens_json.as_deref(),
                                    format,
                                )?;
                                updates.push((message_index, None, digest.clone()));
                            }
                        }
                    }

                    let mut update_parts_stmt = db.prepare_cached(
                        "UPDATE messages \
                         SET parts_json=?1, parts_format_version=1, content_chain_digest=?2 \
                         WHERE source_node_id=?3 AND agent_name=?4 AND session_id=?5 \
                           AND message_index=?6",
                    )?;
                    let mut update_digest_stmt = db.prepare_cached(
                        "UPDATE messages SET content_chain_digest=?1 \
                         WHERE source_node_id=?2 AND agent_name=?3 AND session_id=?4 \
                           AND message_index=?5",
                    )?;
                    for (message_index, packed, next_digest) in updates {
                        if let Some(packed) = packed {
                            update_parts_stmt.execute(params![
                                packed,
                                next_digest,
                                source_node_id.as_str(),
                                agent_name.as_str(),
                                session_id.as_str(),
                                message_index,
                            ])?;
                        } else {
                            update_digest_stmt.execute(params![
                                next_digest,
                                source_node_id.as_str(),
                                agent_name.as_str(),
                                session_id.as_str(),
                                message_index,
                            ])?;
                        }
                    }
                    db.prepare_cached(
                        "UPDATE session_documents \
                         SET indexed_at = MAX(indexed_at + 1, ?1) \
                         WHERE source_node_id=?2 AND agent_name=?3 AND session_id=?4",
                    )?
                    .execute(params![
                        chrono::Utc::now().timestamp_millis(),
                        source_node_id.as_str(),
                        agent_name.as_str(),
                        session_id.as_str(),
                    ])?;
                    batch_modified = true;
                }

                // Clear dead legacy tool_metadata_json after shrinking oversized parts_json while
                // preserving has_tools semantics via the record header length check.
                let legacy_cleared = db
                    .prepare_cached(
                        "UPDATE messages \
                         SET has_tools = COALESCE(has_tools, CASE WHEN octet_length(tool_metadata_json) > 0 THEN 1 ELSE 0 END), \
                             tool_metadata_json = NULL \
                         WHERE source_node_id=?1 AND agent_name=?2 AND session_id=?3 \
                           AND tool_metadata_json IS NOT NULL",
                    )?
                    .execute(params![
                        source_node_id.as_str(),
                        agent_name.as_str(),
                        session_id.as_str(),
                    ])?;
                if legacy_cleared > 0 {
                    batch_modified = true;
                }

                last = rowid;
            }
            if batch_count < INLINE_IMAGES_BATCH as usize {
                last = total;
            }
            db.execute(
                "INSERT INTO cache_meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![INLINE_IMAGES_CURSOR_KEY, last.to_string()],
            )?;
            if batch_modified {
                db.execute(
                    "INSERT INTO cache_meta VALUES(?1,'1') ON CONFLICT(key) DO UPDATE SET value='1'",
                    [INLINE_IMAGES_MODIFIED_KEY],
                )?;
            }
            Ok((last, batch_modified))
        })();

        match batch_result {
            Ok((last, batch_modified)) => {
                db.execute_batch("COMMIT")?;
                cursor = last;
                any_modified = batch_modified;
            }
            Err(error) => {
                let _ = db.execute_batch("ROLLBACK");
                return Err(error);
            }
        }
    }

    let has_messages: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM messages)", [], |row| {
        row.get(0)
    })?;
    if any_modified || has_messages {
        progress(StorageProgress {
            phase: "Optimizing search index".into(),
            done: 0,
            total: None,
        })?;
        db.execute(
            "INSERT INTO message_fts(message_fts) VALUES('optimize')",
            [],
        )?;
    }

    db.execute_batch("BEGIN IMMEDIATE")?;
    let finalize = (|| -> Result<()> {
        db.execute(
            "DELETE FROM cache_meta WHERE key IN (?1,?2)",
            [INLINE_IMAGES_CURSOR_KEY, INLINE_IMAGES_MODIFIED_KEY],
        )?;
        db.execute(
            "INSERT OR REPLACE INTO cache_meta VALUES(?,'1')",
            [INLINE_IMAGES_KEY],
        )?;
        db.execute_batch("COMMIT")?;
        Ok(())
    })();
    if finalize.is_err() {
        let _ = db.execute_batch("ROLLBACK");
    }
    finalize
}
