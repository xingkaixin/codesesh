use crate::model::{
    CostSource, DetailFreshness, Message, MessagePart, Role, SessionFileActivity, SessionReference,
};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Row, params};

#[derive(Clone, Debug)]
pub struct SessionWindowRequest {
    pub offset: usize,
    pub limit: Option<usize>,
    pub role: Option<Role>,
    pub include_tools: bool,
}

#[derive(Clone, Debug)]
pub struct SessionWindowMessage {
    pub index: usize,
    pub message: Message,
}

#[derive(Clone, Debug)]
pub struct SessionWindow {
    pub detail_freshness: DetailFreshness,
    pub file_activity: Vec<SessionFileActivity>,
    pub total_messages: usize,
    pub matched_messages: usize,
    pub has_more: bool,
    pub messages: Vec<SessionWindowMessage>,
}

fn role_name(role: &Role) -> &'static str {
    match role {
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool",
    }
}

fn decode_message_row(row: &Row<'_>) -> rusqlite::Result<(usize, Message)> {
    let message_index: i64 = row.get(0)?;
    let role: String = row.get(2)?;
    let tokens_json: Option<String> = row.get(9)?;
    let tokens = tokens_json
        .as_deref()
        .map(|text| {
            serde_json::from_str(text).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    9,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        })
        .transpose()?;
    let cost_source: Option<String> = row.get(11)?;
    let raw_parts = crate::storage::body::unpack(row.get_ref(12)?)?;
    let parts_format_version: i64 = row.get(13)?;
    let parts = crate::storage::body::decode_parts(&raw_parts, parts_format_version)?;
    let message = Message {
        cost_inputs: Vec::new(),
        cost_breakdown: None,
        id: row.get(1)?,
        role: match role.as_str() {
            "user" => Role::User,
            "assistant" => Role::Assistant,
            "tool" => Role::Tool,
            _ => {
                return Err(rusqlite::Error::InvalidColumnType(
                    2,
                    "role".into(),
                    rusqlite::types::Type::Text,
                ));
            }
        },
        agent: row.get(5)?,
        time_created: row.get(3)?,
        time_completed: row.get(4)?,
        mode: row.get(6)?,
        model: row.get(7)?,
        provider: row.get(8)?,
        tokens,
        cost: row.get(10)?,
        cost_source: match cost_source.as_deref() {
            Some("recorded") => Some(CostSource::Recorded),
            Some("estimated") => Some(CostSource::Estimated),
            _ => None,
        },
        parts,
        subagent_id: row.get(14)?,
        nickname: row.get(15)?,
        automated: row.get::<_, bool>(16)?.then_some(true),
    };
    Ok((message_index as usize, message))
}

const MESSAGE_SELECT_COLUMNS: &str = "message_index,message_id,role,time_created,time_completed,agent,mode,model,provider,tokens_json,cost,cost_source,parts_json,parts_format_version,subagent_id,nickname,automated";

pub fn load_session_window(
    connection: &Connection,
    reference: &SessionReference,
    request: &SessionWindowRequest,
) -> Result<Option<SessionWindow>> {
    // Keep document count, pending status, messages, and file activity on one SQLite snapshot.
    let _tx = if connection.is_autocommit() {
        Some(connection.unchecked_transaction()?)
    } else {
        None
    };

    let Some(count) = connection
        .prepare_cached(
            "SELECT indexed_message_count FROM session_documents WHERE source_node_id=? AND agent_name=? AND session_id=?",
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
    else {
        return Ok(None);
    };
    let total_messages = count.max(0) as usize;
    let pending = connection
        .prepare_cached(
            "SELECT 1 FROM pending_reindex WHERE source_node_id=? AND agent_name=? AND session_id=?",
        )?
        .exists(params![
            reference.source_node_id,
            reference.agent_name,
            reference.session_id
        ])?;

    let (matched_messages, has_more, messages) = if request.include_tools {
        load_with_tools(connection, reference, total_messages, request)?
    } else {
        load_without_tools(connection, reference, total_messages, request)?
    };

    // Unary `+` keeps SQLite on the session primary key instead of scanning idx_file_activity_agent_latest.
    let mut fa_stmt = connection.prepare_cached(
        "SELECT project_identity_key,path,kind,count,latest_time \
         FROM session_file_activity \
         WHERE source_node_id=? AND agent_name=? AND session_id=? \
         ORDER BY +latest_time DESC,path",
    )?;
    let file_activity = fa_stmt
        .query_map(
            params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ],
            |row| {
                Ok(SessionFileActivity {
                    reference: reference.clone(),
                    project_identity_key: row.get(0)?,
                    path: row.get(1)?,
                    kind: row.get(2)?,
                    count: row.get::<_, i64>(3)? as usize,
                    latest_time: row.get(4)?,
                })
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(Some(SessionWindow {
        detail_freshness: if pending {
            DetailFreshness::Stale
        } else {
            DetailFreshness::Fresh
        },
        file_activity,
        total_messages,
        matched_messages,
        has_more,
        messages,
    }))
}

fn load_with_tools(
    connection: &Connection,
    reference: &SessionReference,
    total_messages: usize,
    request: &SessionWindowRequest,
) -> Result<(usize, bool, Vec<SessionWindowMessage>)> {
    if let Some(role) = &request.role {
        let role_str = role_name(role);
        let matched: i64 = connection
            .prepare_cached(
                "SELECT COUNT(*) FROM messages \
                 WHERE source_node_id=? AND agent_name=? AND session_id=? \
                   AND message_index>=0 AND message_index<? AND role=?",
            )?
            .query_row(
                params![
                    reference.source_node_id,
                    reference.agent_name,
                    reference.session_id,
                    total_messages as i64,
                    role_str
                ],
                |row| row.get(0),
            )?;
        let matched_messages = matched.max(0) as usize;
        let start = request.offset.min(matched_messages);
        let end = request
            .limit
            .map_or(matched_messages, |limit| start.saturating_add(limit))
            .min(matched_messages);
        let has_more = end < matched_messages;
        if end <= start {
            return Ok((matched_messages, has_more, Vec::new()));
        }
        let sql = format!(
            "SELECT {MESSAGE_SELECT_COLUMNS} FROM messages \
             WHERE source_node_id=? AND agent_name=? AND session_id=? \
               AND message_index>=0 AND message_index<? AND role=? \
             ORDER BY message_index LIMIT ? OFFSET ?"
        );
        let mut stmt = connection.prepare_cached(&sql)?;
        let rows = stmt.query_map(
            params![
                reference.source_node_id,
                reference.agent_name,
                reference.session_id,
                total_messages as i64,
                role_str,
                (end - start) as i64,
                start as i64
            ],
            decode_message_row,
        )?;
        let mut messages = Vec::with_capacity(end - start);
        for row in rows {
            let (index, message) = row?;
            messages.push(SessionWindowMessage { index, message });
        }
        return Ok((matched_messages, has_more, messages));
    }

    let matched_messages = total_messages;
    let start = request.offset.min(matched_messages);
    let end = request
        .limit
        .map_or(matched_messages, |limit| start.saturating_add(limit))
        .min(matched_messages);
    let has_more = end < matched_messages;
    if end <= start {
        return Ok((matched_messages, has_more, Vec::new()));
    }
    let sql = format!(
        "SELECT {MESSAGE_SELECT_COLUMNS} FROM messages \
         WHERE source_node_id=? AND agent_name=? AND session_id=? \
           AND message_index>=? AND message_index<? \
         ORDER BY message_index"
    );
    let mut stmt = connection.prepare_cached(&sql)?;
    let rows = stmt.query_map(
        params![
            reference.source_node_id,
            reference.agent_name,
            reference.session_id,
            start as i64,
            end as i64
        ],
        decode_message_row,
    )?;
    let mut messages = Vec::with_capacity(end - start);
    for (offset_in_page, row) in rows.enumerate() {
        let (index, message) = row?;
        anyhow::ensure!(
            index == start + offset_in_page,
            "materialized message index is inconsistent"
        );
        messages.push(SessionWindowMessage { index, message });
    }
    anyhow::ensure!(
        messages.len() == end - start,
        "materialized message count is inconsistent"
    );
    Ok((matched_messages, has_more, messages))
}

fn load_without_tools(
    connection: &Connection,
    reference: &SessionReference,
    total_messages: usize,
    request: &SessionWindowRequest,
) -> Result<(usize, bool, Vec<SessionWindowMessage>)> {
    // Pass 1 reads only small scalar flags (`has_tools`, `has_non_tool_parts`) from leaf pages
    // without touching `parts_json` overflow pages; legacy NULL rows fall back to decoding parts.
    let meta_sql = if request.role.is_some() {
        "SELECT message_index, has_tools, has_non_tool_parts FROM messages \
         WHERE source_node_id=? AND agent_name=? AND session_id=? \
           AND message_index>=0 AND message_index<? AND role=? \
         ORDER BY message_index"
    } else {
        "SELECT message_index, has_tools, has_non_tool_parts FROM messages \
         WHERE source_node_id=? AND agent_name=? AND session_id=? \
           AND message_index>=0 AND message_index<? \
         ORDER BY message_index"
    };
    let mut meta_stmt = connection.prepare_cached(meta_sql)?;
    let mut legacy_parts_stmt = connection.prepare_cached(
        "SELECT parts_json, parts_format_version FROM messages \
         WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index=?",
    )?;
    let mut rows = if let Some(role) = &request.role {
        meta_stmt.query(params![
            reference.source_node_id,
            reference.agent_name,
            reference.session_id,
            total_messages as i64,
            role_name(role)
        ])?
    } else {
        meta_stmt.query(params![
            reference.source_node_id,
            reference.agent_name,
            reference.session_id,
            total_messages as i64
        ])?
    };

    let want_end = request
        .limit
        .map(|limit| request.offset.saturating_add(limit));
    let mut matched_messages = 0usize;
    let mut window_indices: Vec<(i64, bool)> = Vec::new();
    while let Some(row) = rows.next()? {
        let message_index: i64 = row.get(0)?;
        let has_tools: Option<i64> = row.get(1)?;
        let has_non_tool_parts: Option<i64> = row.get(2)?;
        let (is_tool_only, may_have_tools) = match (has_tools, has_non_tool_parts) {
            (Some(ht), Some(hnt)) => (ht != 0 && hnt == 0, ht != 0),
            _ => {
                let (is_tool_only, had_tools) = legacy_parts_stmt.query_row(
                    params![
                        reference.source_node_id,
                        reference.agent_name,
                        reference.session_id,
                        message_index
                    ],
                    |parts_row| {
                        let raw_parts = crate::storage::body::unpack(parts_row.get_ref(0)?)?;
                        if !raw_parts.contains("\"tool\"") {
                            return Ok((false, false));
                        }
                        let parts_format_version: i64 = parts_row.get(1)?;
                        let parts =
                            crate::storage::body::decode_parts(&raw_parts, parts_format_version)?;
                        let mut had_tools = false;
                        let mut kept = 0usize;
                        for part in parts {
                            if matches!(part, MessagePart::Tool { .. }) {
                                had_tools = true;
                            } else {
                                kept += 1;
                            }
                        }
                        Ok((had_tools && kept == 0, had_tools))
                    },
                )?;
                (is_tool_only, had_tools)
            }
        };
        if is_tool_only {
            continue;
        }
        let in_window =
            matched_messages >= request.offset && want_end.is_none_or(|end| matched_messages < end);
        if in_window {
            window_indices.push((message_index, may_have_tools));
        }
        matched_messages += 1;
    }
    drop(rows);

    let mut messages = Vec::with_capacity(window_indices.len());
    if !window_indices.is_empty() {
        let fetch_sql = format!(
            "SELECT {MESSAGE_SELECT_COLUMNS} FROM messages \
             WHERE source_node_id=? AND agent_name=? AND session_id=? AND message_index=?"
        );
        let mut fetch_stmt = connection.prepare_cached(&fetch_sql)?;
        for (message_index, may_have_tools) in window_indices {
            let (index, mut message) = fetch_stmt.query_row(
                params![
                    reference.source_node_id,
                    reference.agent_name,
                    reference.session_id,
                    message_index
                ],
                decode_message_row,
            )?;
            if may_have_tools {
                message
                    .parts
                    .retain(|part| !matches!(part, MessagePart::Tool { .. }));
            }
            messages.push(SessionWindowMessage { index, message });
        }
    }

    let start = request.offset.min(matched_messages);
    let end = start.saturating_add(messages.len()).min(matched_messages);
    let has_more = end < matched_messages;
    Ok((matched_messages, has_more, messages))
}
