use crate::model::SessionReference;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashMap;

pub(super) struct StoredReuse {
    pub(super) digests: HashMap<i64, String>,
    pub(super) total_rows: usize,
    pub(super) max_index: Option<i64>,
    pub(super) previous_title: Option<String>,
}

pub(super) fn stored_digests(
    connection: &Connection,
    reference: &SessionReference,
) -> Result<StoredReuse> {
    // Repricing updates costs without replacing chain digests; those rows must be rebuilt.
    let row: Option<(Option<bool>, String)> = connection
        .query_row(
            "SELECT CASE WHEN json_valid(s.meta_json) THEN
                 json_extract(s.meta_json,'$.parserVersion')=?
                 AND COALESCE(json_extract(s.meta_json,'$.rustPricingRevision'),0)=0
             ELSE 0 END
             AND NOT EXISTS(SELECT 1 FROM pending_reindex p
                 WHERE p.source_node_id=s.source_node_id AND p.agent_name=s.agent_name AND p.session_id=s.session_id),
             s.title
             FROM sessions s WHERE s.source_node_id=? AND s.agent_name=? AND s.session_id=?",
            params![
                crate::agents::parser_version(&reference.agent_name),
                reference.source_node_id,
                reference.agent_name,
                reference.session_id
            ],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((Some(true), previous_title)) = row else {
        return Ok(StoredReuse {
            digests: HashMap::new(),
            total_rows: 0,
            max_index: None,
            previous_title: None,
        });
    };
    let mut query = connection.prepare_cached(
        "SELECT message_index,content_chain_digest FROM messages
         WHERE source_node_id=? AND agent_name=? AND session_id=?",
    )?;
    let mut rows = query.query(params![
        reference.source_node_id,
        reference.agent_name,
        reference.session_id
    ])?;
    let mut digests = HashMap::new();
    let mut total_rows = 0usize;
    let mut max_index: Option<i64> = None;
    while let Some(row) = rows.next()? {
        let index: i64 = row.get(0)?;
        let digest: Option<String> = row.get(1)?;
        total_rows += 1;
        max_index = Some(max_index.map_or(index, |current| current.max(index)));
        if let Some(digest) = digest {
            digests.insert(index, digest);
        }
    }
    Ok(StoredReuse {
        digests,
        total_rows,
        max_index,
        previous_title: Some(previous_title),
    })
}

#[cfg(test)]
mod tests;
