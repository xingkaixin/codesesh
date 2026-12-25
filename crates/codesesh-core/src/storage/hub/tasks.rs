use super::*;

impl Cache {
    pub fn request_rescan(
        &mut self,
        nodes: &[String],
        agents: &[String],
        reason: &str,
    ) -> Result<Vec<crate::sync::RescanRequest>> {
        let catalog = crate::agents::catalog(0);
        let mut agents = agents.to_vec();
        agents.sort();
        agents.dedup();
        ensure!(
            agents
                .iter()
                .all(|agent| catalog.iter().any(|entry| entry.name == *agent)),
            "Unknown rescan Agent"
        );
        let mut nodes = if nodes.is_empty() {
            self.nodes()?
                .into_iter()
                .filter(|node| !node.revoked)
                .map(|node| node.id)
                .collect()
        } else {
            nodes.to_vec()
        };
        nodes.sort();
        nodes.dedup();
        let tx = self.connection.transaction()?;
        let mut requests = Vec::new();
        for node in nodes {
            ensure!(
                tx.query_row(
                    "SELECT COUNT(*) FROM hub_nodes WHERE id=? AND revoked=0 AND id IN (SELECT id FROM hub_control.nodes WHERE revoked=0)",
                    [&node],
                    |r| r.get::<_, i64>(0)
                )? == 1,
                "Unknown or revoked node"
            );
            requests.push(queue_rescan(&tx, &node, &agents, reason)?);
        }
        tx.commit()?;
        Ok(requests)
    }

    pub fn rescan_tasks(&self) -> Result<Vec<crate::sync::NodeTask>> {
        let active = &*ACTIVE_RESCANS;
        let mut query = self.connection.prepare(&format!(
            "SELECT node_id,request,status,progress FROM hub_rescans WHERE status IN ({active}) OR rowid IN (SELECT MAX(rowid) FROM hub_rescans WHERE status NOT IN ({active}) GROUP BY node_id) ORDER BY rowid DESC",
        ))?;
        let rows = query
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, RescanStatus>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(|(node, request, status, progress)| {
                Ok(crate::sync::NodeTask {
                    node_id: node,
                    request: serde_json::from_str(&request)?,
                    status,
                    progress: progress.map(|raw| serde_json::from_str(&raw)).transpose()?,
                })
            })
            .collect()
    }

    pub fn cancel_rescan(&mut self, node: &str, task: &str) -> Result<bool> {
        // Late progress from a Worker that already received the task is ignored by the
        // active-status guard in `worker_hello`, so dispatched and running tasks can end here.
        Ok(self.connection.execute(
            &format!(
                "UPDATE hub_rescans SET status=? WHERE id=? AND node_id=? AND status IN ({})",
                *ACTIVE_RESCANS
            ),
            params![RescanStatus::Cancelled, task, node],
        )? == 1)
    }

    pub fn rescan_history(
        &self,
        node: &str,
        before: Option<i64>,
    ) -> Result<crate::sync::RescanHistory> {
        let mut query = self.connection.prepare(&format!("SELECT rowid,request,status,progress FROM hub_rescans WHERE node_id=? AND status NOT IN ({}) AND rowid<? ORDER BY rowid DESC LIMIT 21", *ACTIVE_RESCANS))?;
        let rows = query
            .query_map(params![node, before.unwrap_or(i64::MAX)], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, RescanStatus>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let next_cursor = (rows.len() > 20).then(|| rows[19].0.to_string());
        let tasks = rows
            .into_iter()
            .take(20)
            .map(|(_, request, status, progress)| {
                Ok(crate::sync::NodeTask {
                    node_id: node.into(),
                    request: serde_json::from_str(&request)?,
                    status,
                    progress: progress.map(|raw| serde_json::from_str(&raw)).transpose()?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(crate::sync::RescanHistory { tasks, next_cursor })
    }

    pub fn rotate_data_epoch(&mut self) -> Result<String> {
        let epoch = uuid::Uuid::new_v4().to_string();
        self.connection
            .execute("UPDATE hub_meta SET value=? WHERE key='epoch'", [&epoch])?;
        Ok(epoch)
    }

    pub fn recover_worker(&mut self, node: &str, recovery: &crate::sync::Recovery) -> Result<()> {
        uuid::Uuid::parse_str(&recovery.new_stream).context("Invalid recovery stream")?;
        let tx = self.connection.transaction()?;
        let epoch: String =
            tx.query_row("SELECT value FROM hub_meta WHERE key='epoch'", [], |r| {
                r.get(0)
            })?;
        ensure!(epoch == recovery.epoch, "HUB_EPOCH_CHANGED");
        let (stream,recovery_epoch): (String,Option<String>)=tx.query_row("SELECT stream_id,recovery_epoch FROM hub_nodes WHERE id=? AND revoked=0 AND id IN (SELECT id FROM hub_control.nodes WHERE revoked=0)",[node],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.context("Worker is unknown or revoked")?;
        if stream == recovery.new_stream {
            return Ok(());
        }
        ensure!(
            stream == recovery.previous_stream || recovery_epoch.as_ref() != Some(&epoch),
            "UPLOAD_STREAM_MISMATCH"
        );
        tx.execute("DELETE FROM hub_chunks WHERE node_id=?", [node])?;
        tx.execute("UPDATE hub_nodes SET stream_id=?,confirmed_sequence=0,confirmed_digest=NULL,confirmed_reference=NULL,recovery_epoch=? WHERE id=?",params![recovery.new_stream,epoch,node])?;
        end_active_rescans(&tx, node, RescanStatus::Superseded)?;
        let task = crate::sync::RescanRequest {
            id: recovery.new_stream.clone(),
            agents: Vec::new(),
            reason: "hub-recovery".into(),
            required_revisions: crate::agents::catalog(0)
                .into_iter()
                .map(|agent| {
                    (
                        agent.name.clone(),
                        crate::agents::parser_version(&agent.name).into(),
                    )
                })
                .collect(),
            created_at: chrono::Utc::now().timestamp_millis(),
        };
        tx.execute(
            "INSERT INTO hub_rescans VALUES(?,?,?,?,NULL)",
            params![
                task.id,
                node,
                serde_json::to_string(&task)?,
                RescanStatus::Waiting
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn worker_hello(
        &mut self,
        node: &str,
        hello: &crate::sync::WorkerHello,
        minimum: &str,
    ) -> Result<crate::sync::HubHello> {
        let tx = self.connection.transaction()?;
        let (stream, confirmed_sequence, confirmed_digest): (String, i64, Option<String>) = tx
            .query_row(
                "SELECT stream_id,confirmed_sequence,confirmed_digest FROM hub_nodes WHERE id=? AND revoked=0 AND id IN (SELECT id FROM hub_control.nodes WHERE revoked=0)",
                [node],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .context("Worker is unknown or revoked")?;
        let epoch: String =
            tx.query_row("SELECT value FROM hub_meta WHERE key='epoch'", [], |r| {
                r.get(0)
            })?;
        ensure!(
            hello
                .epoch
                .as_ref()
                .is_some_and(|previous| previous != &epoch)
                || stream == hello.stream_id,
            "UPLOAD_STREAM_MISMATCH"
        );
        ensure!(
            hello.queue.batches >= 0 && hello.queue.bytes >= 0,
            "Invalid queue status"
        );
        let version = env!("CARGO_PKG_VERSION");
        let error = crate::sync::check_compatibility(
            &hello.version,
            version,
            minimum,
            hello.protocol_version,
            hello.payload_version,
        )
        .err();
        tx.execute(
            "UPDATE hub_nodes SET version=?,last_seen=?,queue=?,error=?,collection_complete=? WHERE id=?",
            params![
                hello.version,
                chrono::Utc::now().timestamp_millis(),
                serde_json::to_string(&hello.queue)?,
                error.map(|value|serde_json::to_string(&value)).transpose()?.or_else(||hello.collection_error.clone()),
                hello.collection_complete,
                node
            ],
        )?;
        if let Some(collection) = &hello.collection_status {
            let health = crate::sync::NodeHealth {
                reported_at: chrono::Utc::now().timestamp_millis(),
                collection: collection.clone(),
                host: hello.host.clone(),
            };
            for (agent, source) in collection.sources.iter().flatten() {
                if source.presence == crate::discovery::SourcePresence::Available {
                    tx.execute(
                        "DELETE FROM hub_ignored_sources WHERE node_id=? AND agent=?",
                        params![node, agent],
                    )?;
                }
            }
            tx.execute("INSERT INTO hub_node_health VALUES(?,?) ON CONFLICT(node_id) DO UPDATE SET payload=excluded.payload", params![node, serde_json::to_string(&health)?])?;
        } else {
            tx.execute("DELETE FROM hub_node_health WHERE node_id=?", [node])?;
        }
        if hello
            .epoch
            .as_ref()
            .is_none_or(|previous| previous == &epoch)
            && let Some(progress) = &hello.rescan
        {
            ensure!(
                progress
                    .target_sequence
                    .is_none_or(|target| target >= 0 && progress.pending_agents.is_empty()),
                "Invalid rescan completion marker"
            );
            let incomplete: i64 = tx.query_row(
                "SELECT COUNT(*) FROM hub_orphans WHERE node_id=?",
                [node],
                |r| r.get(0),
            )?;
            let status = if progress.error.is_some() {
                RescanStatus::Failed
            } else if error.is_some() {
                RescanStatus::Paused
            } else if progress
                .target_sequence
                .is_some_and(|target| target <= confirmed_sequence)
            {
                if incomplete > 0 {
                    RescanStatus::Partial
                } else {
                    RescanStatus::Completed
                }
            } else if progress.target_sequence.is_some() {
                RescanStatus::Uploading
            } else {
                RescanStatus::Running
            };
            tx.execute(&format!("UPDATE hub_rescans SET status=?,progress=? WHERE id=? AND node_id=? AND status IN ({})", *ACTIVE_RESCANS),params![status,serde_json::to_string(progress)?,progress.id,node])?;
        }
        let rescan: Option<String> = tx.query_row(&format!("SELECT request FROM hub_rescans WHERE node_id=? AND status IN ({}) ORDER BY rowid LIMIT 1", *ACTIVE_RESCANS),[node],|r|r.get(0)).optional()?;
        let rescan: Option<crate::sync::RescanRequest> = if error.is_none() {
            rescan.map(|raw| serde_json::from_str(&raw)).transpose()?
        } else {
            None
        };
        if let Some(request) = &rescan {
            tx.execute(
                "UPDATE hub_rescans SET status=? WHERE id=? AND status=?",
                params![RescanStatus::Dispatched, request.id, RescanStatus::Waiting],
            )?;
        }
        let result = crate::sync::HubHello {
            hub_id: tx.query_row("SELECT value FROM hub_meta WHERE key='hub_id'", [], |r| {
                r.get(0)
            })?,
            epoch: tx.query_row("SELECT value FROM hub_meta WHERE key='epoch'", [], |r| {
                r.get(0)
            })?,
            version: version.into(),
            minimum_worker_version: minimum.into(),
            protocol_version: crate::sync::PROTOCOL_VERSION,
            payload_version: crate::sync::PAYLOAD_VERSION,
            error,
            confirmed_sequence,
            confirmed_digest,
            heartbeat_seconds: 15,
            max_in_flight: 1,
            max_batch_uploads: Some(64),
            max_batch_bytes: Some(900 * 1024),
            upload_encodings: vec!["zstd".into()],
            rescan,
        };
        tx.commit()?;
        Ok(result)
    }
}

/// Queues a rescan for one node, or returns the matching request already waiting.
pub(super) fn queue_rescan(
    tx: &Transaction<'_>,
    node: &str,
    agents: &[String],
    reason: &str,
) -> Result<crate::sync::RescanRequest> {
    let catalog = crate::agents::catalog(0);
    let mut existing = tx.prepare(&format!(
        "SELECT request FROM hub_rescans WHERE node_id=? AND status IN ({}) ORDER BY rowid",
        *ACTIVE_RESCANS
    ))?;
    let requests_for_node = existing
        .query_map([node], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let existing = requests_for_node
        .into_iter()
        .map(|raw| serde_json::from_str::<crate::sync::RescanRequest>(&raw))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if let Some(request) = existing.into_iter().find(|request| {
        let mut scope = request.agents.clone();
        scope.sort();
        scope.dedup();
        scope == agents && request.reason == reason
    }) {
        return Ok(request);
    }
    let request = crate::sync::RescanRequest {
        id: uuid::Uuid::new_v4().to_string(),
        agents: agents.to_vec(),
        reason: reason.into(),
        required_revisions: catalog
            .iter()
            .map(|agent| {
                (
                    agent.name.clone(),
                    crate::agents::parser_version(&agent.name).into(),
                )
            })
            .collect(),
        created_at: chrono::Utc::now().timestamp_millis(),
    };
    tx.execute(
        "INSERT INTO hub_rescans VALUES(?,?,?,?,NULL)",
        params![
            request.id,
            node,
            serde_json::to_string(&request)?,
            RescanStatus::Waiting
        ],
    )?;
    Ok(request)
}

pub(super) fn end_active_rescans(
    connection: &rusqlite::Connection,
    node: &str,
    status: RescanStatus,
) -> Result<()> {
    connection.execute(
        &format!(
            "UPDATE hub_rescans SET status=? WHERE node_id=? AND status IN ({})",
            *ACTIVE_RESCANS
        ),
        params![status, node],
    )?;
    Ok(())
}
