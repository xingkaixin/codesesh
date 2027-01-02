use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use regex::Regex;
use serde_json::{Map, Value, json};

use super::{clean, parser::clean_value};
use crate::{
    agents::tool_calls,
    model::{Message, MessagePart, ToolPartStatus, ToolState},
};

type Position = (usize, usize);

#[derive(Clone, PartialEq, Eq)]
enum PendingKind {
    Bash,
    Patch,
    ViewImage,
    ImageGeneration,
    WebSearch,
    Mcp { server: String, tool: String },
}

#[derive(Clone)]
struct PendingTool {
    kind: PendingKind,
    position: Position,
}

#[derive(Clone)]
struct ExecScope {
    call_id: String,
    message: usize,
    placeholder: Option<usize>,
    decoded: Vec<Position>,
    yielded_session_ids: Vec<String>,
    yielded_mentions_session: bool,
}

impl ExecScope {
    fn note_yield_output(&mut self, output: &Value) {
        for id in extract_session_ids(output) {
            if !self.yielded_session_ids.contains(&id) {
                self.yielded_session_ids.push(id);
            }
        }
        if !self.yielded_session_ids.is_empty() || output_mentions_session(output) {
            self.yielded_mentions_session = true;
        }
    }
}

#[derive(Clone)]
struct BackgroundBash {
    process_ids: Vec<String>,
    exact_pool: bool,
    cmd: Option<String>,
    position: Position,
}

#[derive(Clone, Default)]
pub(super) struct ToolEvents {
    pending: Vec<PendingTool>,
    completed: HashSet<String>,
    active_exec: Option<ExecScope>,
    running_cells: HashMap<String, ExecScope>,
    wait_cells: HashMap<String, String>,
    pending_background_bash: Vec<BackgroundBash>,
    subagents: HashMap<String, String>,
}

impl ToolEvents {
    pub fn clear_turn(&mut self) {
        self.active_exec = None;
        self.pending_background_bash
            .retain(|entry| !entry.process_ids.is_empty());
    }

    pub fn subagent_id(&self, path: &str) -> Option<String> {
        self.subagents.get(path).cloned()
    }

    pub fn start_exec(
        &mut self,
        call_id: String,
        message: usize,
        placeholder: Option<usize>,
        decoded: Vec<Position>,
    ) {
        self.active_exec = Some(ExecScope {
            call_id,
            message,
            placeholder,
            decoded,
            yielded_session_ids: Vec::new(),
            yielded_mentions_session: false,
        });
    }

    pub fn register_wait(&mut self, call_id: &str, cell_id: String) {
        if !call_id.is_empty() && !cell_id.is_empty() {
            self.wait_cells.insert(call_id.to_owned(), cell_id);
        }
    }

    pub fn take_wait_cell(&mut self, call_id: &str) -> Option<String> {
        self.wait_cells.remove(call_id)
    }

    pub fn note_wait_yield(&mut self, cell_id: &str, output: &Value, messages: &[Message]) {
        let Some(scope) = self.running_cells.remove(cell_id) else {
            return;
        };
        let mut scope = scope;
        scope.note_yield_output(output);
        self.sync_background_bash(&scope, None, messages, false);
        self.running_cells.insert(cell_id.to_owned(), scope);
    }

    pub fn register(&mut self, namespace: &str, name: &str, position: Position) {
        let kind = if let Some(server) = namespace.strip_prefix("mcp__") {
            let server = server.strip_suffix("__").unwrap_or(server);
            PendingKind::Mcp {
                server: normalize_mcp_token(server),
                tool: normalize_mcp_token(name),
            }
        } else {
            match name {
                "exec_command" => PendingKind::Bash,
                "apply_patch" | "patch" => PendingKind::Patch,
                "view_image" => PendingKind::ViewImage,
                "image_gen__imagegen" | "image_generation" => PendingKind::ImageGeneration,
                "web__run" | "web_search" => PendingKind::WebSearch,
                _ => return,
            }
        };
        self.pending.push(PendingTool { kind, position });
    }

    pub fn complete(
        &mut self,
        item: &Value,
        messages: &mut [Message],
        tools: &mut tool_calls::ToolCalls,
        time: f64,
    ) -> Option<MessagePart> {
        let id = item["id"].as_str().filter(|id| !id.is_empty())?;
        if !self.completed.insert(id.into()) {
            return None;
        }
        match item["type"].as_str().unwrap_or("") {
            "SubAgentActivity" => self.complete_subagent(item, id, messages, tools, time),
            "CollabAgentToolCall" => self.complete_collab(item, id, messages, tools, time),
            "CommandExecution" => {
                let part = build_command_execution(item, id, time);
                self.reconcile(PendingKind::Bash, part, id, messages, tools)
            }
            "FileChange" => {
                let part = build_file_change(item, id, time)?;
                self.reconcile(PendingKind::Patch, part, id, messages, tools)
            }
            "McpToolCall" => {
                let (kind, part) = build_mcp_tool_call(item, id, time)?;
                self.reconcile(kind, part, id, messages, tools)
            }
            "ImageView" => {
                let part = build_image_view(item, id, time)?;
                self.reconcile(PendingKind::ViewImage, part, id, messages, tools)
            }
            "Extension" => {
                let (kind, part) = build_extension(item, id, time)?;
                self.reconcile(kind, part, id, messages, tools)
            }
            _ => None,
        }
    }

    pub fn finish_exec(
        &mut self,
        call_id: &str,
        output: &Value,
        status: ToolPartStatus,
        cell_id: Option<String>,
        messages: &mut [Message],
    ) {
        let scope = if self
            .active_exec
            .as_ref()
            .is_some_and(|scope| scope.call_id == call_id)
        {
            self.active_exec.take()
        } else {
            None
        };
        let Some(mut scope) = scope else {
            return;
        };
        if status == ToolPartStatus::Running {
            if let Some(cell_id) = cell_id {
                scope.note_yield_output(output);
                self.sync_background_bash(&scope, None, messages, false);
                self.running_cells.insert(cell_id, scope);
            }
            return;
        }
        if status == ToolPartStatus::Completed {
            self.sync_background_bash(&scope, Some(output), messages, true);
        }
        self.pending
            .retain(|entry| !scope.decoded.contains(&entry.position));
    }

    fn sync_background_bash(
        &mut self,
        scope: &ExecScope,
        extra_output: Option<&Value>,
        messages: &[Message],
        finalize: bool,
    ) {
        let mut completed_pids = HashSet::new();
        for &pos in &scope.decoded {
            if let Some(MessagePart::Tool { tool, state, .. }) =
                messages.get(pos.0).and_then(|m| m.parts.get(pos.1))
                && tool == "bash"
                && state.status != ToolPartStatus::Running
                && let Some(pid) = state
                    .metadata
                    .as_ref()
                    .and_then(|meta| meta["process_id"].as_str())
                    .filter(|pid| !pid.trim().is_empty())
            {
                completed_pids.insert(pid.to_owned());
            }
        }

        let mut session_ids = Vec::new();
        let mut mentions_session =
            scope.yielded_mentions_session || extra_output.is_some_and(output_mentions_session);
        let mut push_id = |id: String| {
            if !completed_pids.contains(&id) && !session_ids.contains(&id) {
                session_ids.push(id);
            }
        };
        for id in &scope.yielded_session_ids {
            push_id(id.clone());
        }
        if let Some(output) = extra_output {
            for id in extract_session_ids(output) {
                push_id(id);
            }
        }
        let running_bash: Vec<(Option<String>, Position)> = scope
            .decoded
            .iter()
            .filter_map(|&pos| {
                let Some(MessagePart::Tool { tool, state, .. }) =
                    messages.get(pos.0).and_then(|m| m.parts.get(pos.1))
                else {
                    return None;
                };
                if tool != "bash" || state.status != ToolPartStatus::Running {
                    return None;
                }
                if let Some(existing) = state.output.as_ref() {
                    for id in extract_session_ids(existing) {
                        push_id(id);
                    }
                    mentions_session |= output_mentions_session(existing);
                }
                let cmd = state
                    .input
                    .as_ref()
                    .and_then(|input| input["cmd"].as_str())
                    .filter(|cmd| !cmd.trim().is_empty())
                    .map(str::to_owned);
                Some((cmd, pos))
            })
            .collect();
        if running_bash.is_empty() {
            return;
        }
        if !session_ids.is_empty() {
            mentions_session = true;
        }
        if !finalize && session_ids.is_empty() {
            return;
        }
        if !mentions_session {
            return;
        }
        self.pending_background_bash
            .retain(|entry| !scope.decoded.contains(&entry.position));
        let exact_pool = running_bash.len() == session_ids.len();
        for (cmd, pos) in running_bash {
            if !session_ids.is_empty() || (finalize && cmd.is_some()) {
                self.pending_background_bash.push(BackgroundBash {
                    process_ids: session_ids.clone(),
                    exact_pool,
                    cmd,
                    position: pos,
                });
            }
        }
    }

    pub fn settle_cell(
        &mut self,
        cell_id: &str,
        status: ToolPartStatus,
        output: &Value,
        messages: &mut [Message],
        tools: &tool_calls::ToolCalls,
    ) {
        let Some(scope) = self.running_cells.remove(cell_id) else {
            return;
        };
        if status == ToolPartStatus::Completed {
            self.sync_background_bash(&scope, Some(output), messages, true);
        }
        self.pending
            .retain(|entry| !scope.decoded.contains(&entry.position));
        let error = (status == ToolPartStatus::Error).then(|| output.clone());
        let has_output = output.as_array().is_some_and(|items| !items.is_empty());
        let replaceable = |existing: Option<&Value>| {
            existing.is_none_or(|v| v.is_null() || output_is_running_cell(v))
        };
        if let Some(part_idx) = scope.placeholder
            && let Some(MessagePart::Tool { state, .. }) = messages
                .get_mut(scope.message)
                .and_then(|m| m.parts.get_mut(part_idx))
            && state.status == ToolPartStatus::Running
        {
            state.status = status;
            if replaceable(state.output.as_ref()) {
                state.output = Some(output.clone());
            }
            if status == ToolPartStatus::Error && state.error.is_none() {
                state.error = error.clone();
            }
        } else if scope.placeholder.is_none()
            && has_output
            && let Some(&(msg_idx, part_idx)) = tools.get(&scope.call_id)
            && let Some(MessagePart::Tool { tool, state, .. }) = messages
                .get_mut(msg_idx)
                .and_then(|m| m.parts.get_mut(part_idx))
            && tool == "view_image"
            && replaceable(state.output.as_ref())
        {
            state.output = Some(output.clone());
            if status == ToolPartStatus::Error {
                state.status = ToolPartStatus::Error;
                state.error = error.clone();
            }
        }
        for (msg_idx, part_idx) in scope.decoded {
            if let Some(MessagePart::Tool { tool, state, .. }) = messages
                .get_mut(msg_idx)
                .and_then(|m| m.parts.get_mut(part_idx))
            {
                if state.status == ToolPartStatus::Running {
                    state.status = status;
                    if replaceable(state.output.as_ref()) {
                        state.output = Some(output.clone());
                    }
                    if status == ToolPartStatus::Error && state.error.is_none() {
                        state.error = error.clone();
                    }
                } else if tool == "view_image" && has_output && replaceable(state.output.as_ref()) {
                    state.output = Some(output.clone());
                    if status == ToolPartStatus::Error {
                        state.status = ToolPartStatus::Error;
                        state.error = error.clone();
                    }
                }
            }
        }
    }

    fn complete_subagent(
        &mut self,
        item: &Value,
        id: &str,
        messages: &mut [Message],
        tools: &tool_calls::ToolCalls,
        time: f64,
    ) -> Option<MessagePart> {
        if let (Some(path), Some(thread_id)) = (
            item["agent_path"].as_str().filter(|s| !s.is_empty()),
            item["agent_thread_id"].as_str().filter(|s| !s.is_empty()),
        ) {
            self.subagents.insert(path.to_owned(), thread_id.to_owned());
        }
        let mut meta = Map::new();
        for key in [
            "kind",
            "agent_thread_id",
            "agent_path",
            "model",
            "reasoning_effort",
        ] {
            if !item[key].is_null() {
                meta.insert(key.into(), item[key].clone());
            }
        }
        if let Some(&(msg_idx, part_idx)) = tools.get(id) {
            if let Some(MessagePart::Tool { state, .. }) = messages
                .get_mut(msg_idx)
                .and_then(|m| m.parts.get_mut(part_idx))
            {
                merge_metadata(&mut state.metadata, meta);
            }
            return None;
        }
        if item["kind"].as_str() == Some("completed") {
            return None;
        }
        let part = MessagePart::Tool {
            tool: "subagent".into(),
            title: Some("Tool: subagent".into()),
            call_id: Some(id.into()),
            state: Box::new(ToolState {
                status: ToolPartStatus::Completed,
                input: Some(Value::Object(meta.clone())),
                output: Some(Value::Null),
                error: None,
                metadata: (!meta.is_empty()).then_some(Value::Object(meta)),
            }),
            time_created: Some(time),
        };
        if id.starts_with("exec-")
            && let Some(exec) = self.active_exec.as_mut()
        {
            if let Some(placeholder) = exec.placeholder.take() {
                messages[exec.message].parts[placeholder] = part;
            } else {
                messages[exec.message].parts.push(part);
                messages[exec.message].mode = Some("tool".into());
            }
            return None;
        }
        Some(part)
    }

    fn complete_collab(
        &mut self,
        item: &Value,
        id: &str,
        messages: &mut [Message],
        tools: &tool_calls::ToolCalls,
        time: f64,
    ) -> Option<MessagePart> {
        let mut meta = Map::new();
        for key in [
            "tool",
            "status",
            "sender_thread_id",
            "receiver_thread_ids",
            "receiver_agents",
            "agents_states",
        ] {
            if !item[key].is_null() {
                meta.insert(key.into(), item[key].clone());
            }
        }
        if let Some(&(msg_idx, part_idx)) = tools.get(id) {
            if let Some(MessagePart::Tool { state, .. }) = messages
                .get_mut(msg_idx)
                .and_then(|m| m.parts.get_mut(part_idx))
            {
                merge_metadata(&mut state.metadata, meta);
            }
            return None;
        }
        let raw_tool = item["tool"].as_str().unwrap_or("collab");
        let tool = match raw_tool {
            "wait" => "agents.wait_agent".to_owned(),
            other => format!("agents.{other}"),
        };
        let is_error = matches!(item["status"].as_str(), Some("failed" | "declined"));
        let status = if is_error {
            ToolPartStatus::Error
        } else {
            ToolPartStatus::Completed
        };
        let output = if item["agents_states"].is_null() {
            Value::Null
        } else {
            clean_value(item["agents_states"].clone())
        };
        Some(MessagePart::Tool {
            title: Some(format!("Tool: {tool}")),
            tool,
            call_id: Some(id.into()),
            state: Box::new(ToolState {
                status,
                input: Some(Value::Object(meta.clone())),
                output: Some(output.clone()),
                error: is_error.then_some(output),
                metadata: (!meta.is_empty()).then_some(Value::Object(meta)),
            }),
            time_created: Some(time),
        })
    }

    fn reconcile(
        &mut self,
        kind: PendingKind,
        part: MessagePart,
        id: &str,
        messages: &mut [Message],
        tools: &mut tool_calls::ToolCalls,
    ) -> Option<MessagePart> {
        // 1. Direct call_id match (including late structured completions after an early PTY output).
        if let Some(&(msg_idx, part_idx)) = tools.get(id)
            && let Some(MessagePart::Tool {
                tool: prev_tool,
                title: prev_title,
                state: prev_state,
                ..
            }) = messages
                .get_mut(msg_idx)
                .and_then(|m| m.parts.get_mut(part_idx))
        {
            apply_completed_part(&kind, prev_tool, prev_title, prev_state, part);
            self.pending
                .retain(|entry| entry.position != (msg_idx, part_idx));
            self.pending_background_bash
                .retain(|entry| entry.position != (msg_idx, part_idx));
            return None;
        }

        // 2. Background PTY PID match must run before active-exec pending matching
        // so an unrelated bash call in a later exec cannot steal a finishing background PTY.
        let (incoming_pid, incoming_cmd) = if kind == PendingKind::Bash
            && let MessagePart::Tool { state, .. } = &part
        {
            (
                state
                    .metadata
                    .as_ref()
                    .and_then(|meta| meta["process_id"].as_str())
                    .filter(|pid| !pid.trim().is_empty())
                    .map(str::to_owned),
                state
                    .input
                    .as_ref()
                    .and_then(|input| input["cmd"].as_str())
                    .filter(|cmd| !cmd.trim().is_empty())
                    .map(str::to_owned),
            )
        } else {
            (None, None)
        };
        if let Some(pid) = incoming_pid.as_deref() {
            let owner_count = self
                .pending_background_bash
                .iter()
                .filter(|entry| entry.process_ids.iter().any(|p| p == pid))
                .count();
            let matched = incoming_cmd
                .as_deref()
                .and_then(|cmd| {
                    self.pending_background_bash.iter().position(|entry| {
                        entry.process_ids.iter().any(|p| p == pid)
                            && entry.cmd.as_deref() == Some(cmd)
                    })
                })
                .or_else(|| {
                    (owner_count == 1).then(|| {
                        self.pending_background_bash
                            .iter()
                            .position(|entry| entry.process_ids.iter().any(|p| p == pid))
                    })?
                })
                .or_else(|| {
                    self.pending_background_bash.iter().position(|entry| {
                        entry.process_ids.iter().any(|p| p == pid) && entry.cmd.is_none()
                    })
                });
            if let Some(index) = matched {
                let (msg_idx, part_idx) = self.pending_background_bash.remove(index).position;
                for entry in &mut self.pending_background_bash {
                    entry.process_ids.retain(|p| p != pid);
                }
                self.pending
                    .retain(|entry| entry.position != (msg_idx, part_idx));
                if let Some(MessagePart::Tool {
                    tool: prev_tool,
                    title: prev_title,
                    state: prev_state,
                    ..
                }) = messages
                    .get_mut(msg_idx)
                    .and_then(|m| m.parts.get_mut(part_idx))
                {
                    apply_completed_part(&kind, prev_tool, prev_title, prev_state, part);
                    return None;
                }
            }
        }

        // 3. Pass A: exact input match on pending decoded/direct tools (active exec first, then global).
        let active_decoded = self
            .active_exec
            .as_ref()
            .map(|scope| scope.decoded.as_slice());
        if let Some(index) = find_pending_match(
            &self.pending,
            &self.pending_background_bash,
            incoming_pid.as_deref(),
            &kind,
            &part,
            messages,
            active_decoded,
            true,
        ) {
            let (msg_idx, part_idx) = self.pending.remove(index).position;
            self.pending_background_bash
                .retain(|entry| entry.position != (msg_idx, part_idx));
            if let Some(pid) = incoming_pid.as_deref() {
                for entry in &mut self.pending_background_bash {
                    entry.process_ids.retain(|p| p != pid);
                }
            }
            if let Some(MessagePart::Tool {
                tool: prev_tool,
                title: prev_title,
                state: prev_state,
                ..
            }) = messages
                .get_mut(msg_idx)
                .and_then(|m| m.parts.get_mut(part_idx))
            {
                apply_completed_part(&kind, prev_tool, prev_title, prev_state, part);
            }
            return None;
        }

        // 4. Command-based fallback for background PTY CommandExecution without a matched PID
        // (must run before loose pending matching so a concurrent active exec does not steal it).
        if kind == PendingKind::Bash
            && let Some(cmd) = incoming_cmd.as_deref()
            && let Some(index) = self.pending_background_bash.iter().position(|entry| {
                entry.cmd.as_deref() == Some(cmd)
                    && (!entry.exact_pool || entry.process_ids.is_empty() || incoming_pid.is_none())
            })
        {
            let (msg_idx, part_idx) = self.pending_background_bash.remove(index).position;
            self.pending
                .retain(|entry| entry.position != (msg_idx, part_idx));
            if let Some(pid) = incoming_pid.as_deref() {
                for entry in &mut self.pending_background_bash {
                    entry.process_ids.retain(|p| p != pid);
                }
            }
            if let Some(MessagePart::Tool {
                tool: prev_tool,
                title: prev_title,
                state: prev_state,
                ..
            }) = messages
                .get_mut(msg_idx)
                .and_then(|m| m.parts.get_mut(part_idx))
            {
                apply_completed_part(&kind, prev_tool, prev_title, prev_state, part);
                return None;
            }
        }

        // 5. Pass B: loose/FIFO match on pending decoded/direct tools (active exec first, then global).
        if let Some(index) = find_pending_match(
            &self.pending,
            &self.pending_background_bash,
            incoming_pid.as_deref(),
            &kind,
            &part,
            messages,
            active_decoded,
            false,
        ) {
            let (msg_idx, part_idx) = self.pending.remove(index).position;
            self.pending_background_bash
                .retain(|entry| entry.position != (msg_idx, part_idx));
            if let Some(pid) = incoming_pid.as_deref() {
                for entry in &mut self.pending_background_bash {
                    entry.process_ids.retain(|p| p != pid);
                }
            }
            if let Some(MessagePart::Tool {
                tool: prev_tool,
                title: prev_title,
                state: prev_state,
                ..
            }) = messages
                .get_mut(msg_idx)
                .and_then(|m| m.parts.get_mut(part_idx))
            {
                apply_completed_part(&kind, prev_tool, prev_title, prev_state, part);
            }
            return None;
        }

        // 6. Replace active_exec's opaque `Tool: exec` placeholder in-place, or append into its message.
        if let Some(exec) = self.active_exec.as_mut() {
            if let Some(placeholder) = exec.placeholder.take() {
                messages[exec.message].parts[placeholder] = part;
                if kind != PendingKind::ViewImage {
                    tools.remove(&exec.call_id);
                }
                return None;
            }
            messages[exec.message].parts.push(part);
            messages[exec.message].mode = Some("tool".into());
            return None;
        }

        // 6. Single unambiguous async cell still holding an unreplaced `Tool: exec` placeholder.
        if self.running_cells.len() == 1
            && let Some(cell) = self.running_cells.values_mut().next()
            && let Some(placeholder) = cell.placeholder.take()
        {
            messages[cell.message].parts[placeholder] = part;
            if kind != PendingKind::ViewImage {
                tools.remove(&cell.call_id);
            }
            return None;
        }

        Some(part)
    }
}

#[allow(clippy::too_many_arguments)]
fn find_pending_match(
    pending: &[PendingTool],
    pending_background_bash: &[BackgroundBash],
    incoming_pid: Option<&str>,
    kind: &PendingKind,
    part: &MessagePart,
    messages: &[Message],
    active_decoded: Option<&[Position]>,
    exact_only: bool,
) -> Option<usize> {
    let MessagePart::Tool {
        state: incoming, ..
    } = part
    else {
        return None;
    };
    let incoming_input = incoming.input.as_ref();
    let bound_different_pid = |pos: Position| {
        incoming_pid.is_some_and(|pid| {
            pending_background_bash.iter().any(|bg| {
                bg.position == pos
                    && bg.exact_pool
                    && !bg.process_ids.is_empty()
                    && !bg.process_ids.iter().any(|bound| bound == pid)
            })
        })
    };

    let scopes: [Option<&[Position]>; 2] = match active_decoded {
        Some(decoded) if !decoded.is_empty() => [Some(decoded), None],
        _ => [None, None],
    };
    let is_running = |pos: Position| {
        matches!(
            messages.get(pos.0).and_then(|m| m.parts.get(pos.1)),
            Some(MessagePart::Tool { state, .. }) if state.status == ToolPartStatus::Running
        )
    };

    for scope in scopes {
        let candidates = |filter_pos: Position| {
            scope.is_none_or(|positions| positions.contains(&filter_pos))
                && !bound_different_pid(filter_pos)
        };
        if let Some(index) = pending.iter().position(|entry| {
            entry.kind == *kind
                && candidates(entry.position)
                && is_running(entry.position)
                && if exact_only {
                    exact_input_match(
                        kind,
                        &messages[entry.position.0].parts[entry.position.1],
                        incoming_input,
                    )
                } else {
                    loose_input_match(
                        kind,
                        &messages[entry.position.0].parts[entry.position.1],
                        incoming_input,
                        scope.is_some(),
                    )
                }
        }) {
            return Some(index);
        }
        if scope.is_none() {
            break;
        }
    }
    None
}

fn exact_input_match(kind: &PendingKind, existing: &MessagePart, incoming: Option<&Value>) -> bool {
    let MessagePart::Tool { state, .. } = existing else {
        return false;
    };
    let Some(incoming) = incoming else {
        return false;
    };
    match kind {
        PendingKind::Mcp { .. } => state.input.as_ref() == Some(incoming),
        PendingKind::Bash => {
            let prev_cmd = state.input.as_ref().and_then(|v| v["cmd"].as_str());
            let next_cmd = incoming["cmd"].as_str();
            prev_cmd.is_some_and(|cmd| !cmd.is_empty() && Some(cmd) == next_cmd)
        }
        PendingKind::ViewImage => {
            let prev_path = state
                .input
                .as_ref()
                .and_then(|v| v["path"].as_str())
                .map(strip_file_uri);
            let next_path = incoming["path"].as_str().map(str::to_owned);
            prev_path.is_some_and(|path| !path.is_empty() && Some(path) == next_path)
        }
        PendingKind::Patch | PendingKind::ImageGeneration | PendingKind::WebSearch => false,
    }
}

fn loose_input_match(
    kind: &PendingKind,
    existing: &MessagePart,
    incoming: Option<&Value>,
    in_active_exec: bool,
) -> bool {
    let MessagePart::Tool { state, .. } = existing else {
        return false;
    };
    match kind {
        PendingKind::Mcp { .. } => {
            let Some(incoming) = incoming else {
                return false;
            };
            match state.input.as_ref() {
                None | Some(Value::Null) => true,
                Some(Value::Object(input)) => input.iter().all(|(key, value)| {
                    value.is_null()
                        || value.as_str().is_some_and(|s| s.contains("${"))
                        || incoming.get(key) == Some(value)
                }),
                _ => in_active_exec,
            }
        }
        PendingKind::Bash => {
            let unresolved = match state.input.as_ref() {
                None | Some(Value::Null) => true,
                Some(Value::Object(map)) => map
                    .get("cmd")
                    .and_then(Value::as_str)
                    .is_none_or(|cmd| cmd.is_empty() || cmd.contains("${")),
                _ => false,
            };
            unresolved || in_active_exec
        }
        PendingKind::ViewImage => {
            let unresolved = match state.input.as_ref() {
                None | Some(Value::Null) => true,
                Some(Value::Object(map)) => map
                    .get("path")
                    .and_then(Value::as_str)
                    .is_none_or(|path| path.is_empty() || path.contains("${")),
                _ => false,
            };
            unresolved || in_active_exec
        }
        PendingKind::Patch | PendingKind::ImageGeneration | PendingKind::WebSearch => true,
    }
}

fn apply_completed_part(
    kind: &PendingKind,
    prev_tool: &mut String,
    prev_title: &mut Option<String>,
    prev_state: &mut Box<ToolState>,
    incoming: MessagePart,
) {
    let MessagePart::Tool {
        tool: next_tool,
        title: next_title,
        state: mut next_state,
        ..
    } = incoming
    else {
        return;
    };
    match kind {
        PendingKind::Mcp { .. } => {
            if !prev_tool.contains('.') {
                *prev_tool = next_tool;
                *prev_title = next_title;
            }
            next_state.metadata = prev_state.metadata.clone().or(next_state.metadata);
        }
        PendingKind::ImageGeneration | PendingKind::WebSearch => {
            *prev_tool = next_tool;
            *prev_title = next_title;
        }
        PendingKind::Bash | PendingKind::Patch | PendingKind::ViewImage => {}
    }
    if next_state.output.as_ref().is_none_or(Value::is_null)
        && prev_state.output.as_ref().is_some_and(|v| {
            !v.is_null() && !output_is_running_cell(v) && v.as_array().is_none_or(|a| !a.is_empty())
        })
    {
        next_state.output = prev_state.output.clone();
    }
    *prev_state = next_state;
}

fn build_command_execution(item: &Value, id: &str, time: f64) -> MessagePart {
    let cmd = extract_command_text(&item["command"]);
    let workdir = item["cwd"]
        .as_str()
        .map(strip_file_uri)
        .filter(|dir| !dir.is_empty());
    let mut input = Map::new();
    input.insert("cmd".into(), Value::String(clean(&cmd)));
    if let Some(workdir) = workdir {
        input.insert("workdir".into(), Value::String(workdir));
    }

    let raw_output = item["aggregated_output"].as_str().unwrap_or("");
    let cleaned_output = clean(raw_output);
    let output = if cleaned_output.trim().is_empty() {
        Value::Null
    } else {
        json!([{"type": "text", "text": cleaned_output, "time_created": time}])
    };
    let exit_code = item["exit_code"].as_i64();
    let is_error = matches!(item["status"].as_str(), Some("failed" | "declined"))
        || exit_code.is_some_and(|code| code != 0);
    let error = is_error.then(|| {
        if !output.is_null() {
            output.clone()
        } else if let Some(code) = exit_code {
            json!(format!("Process exited with code {code}"))
        } else {
            json!("Command execution failed")
        }
    });

    let mut metadata = Map::new();
    if let Some(code) = exit_code {
        metadata.insert("exit_code".into(), json!(code));
    }
    if !item["duration"].is_null() {
        metadata.insert("duration".into(), item["duration"].clone());
    }
    if let Some(pid) = item["process_id"].as_str().filter(|s| !s.is_empty()) {
        metadata.insert("process_id".into(), Value::String(pid.to_owned()));
    }

    MessagePart::Tool {
        tool: "bash".into(),
        title: Some("Tool: bash".into()),
        call_id: Some(id.into()),
        state: Box::new(ToolState {
            status: if is_error {
                ToolPartStatus::Error
            } else {
                ToolPartStatus::Completed
            },
            input: Some(Value::Object(input)),
            output: Some(output),
            error,
            metadata: (!metadata.is_empty()).then_some(Value::Object(metadata)),
        }),
        time_created: Some(time),
    }
}

fn build_file_change(item: &Value, id: &str, time: f64) -> Option<MessagePart> {
    let changes = item["changes"].as_object()?;
    let mut entries = Vec::with_capacity(changes.len());
    for (raw_path, change) in changes {
        let path = strip_file_uri(raw_path);
        if path.is_empty() {
            continue;
        }
        let kind = change["type"].as_str().unwrap_or("update");
        let diff = change["unified_diff"]
            .as_str()
            .or_else(|| change["content"].as_str())
            .unwrap_or("");
        let move_path = change["move_path"]
            .as_str()
            .map(strip_file_uri)
            .filter(|s| !s.is_empty());
        let entry = match kind {
            "add" | "create" => {
                let content = change["content"]
                    .as_str()
                    .or_else(|| change["unified_diff"].as_str())
                    .unwrap_or("");
                json!({"type": "write_file", "path": path, "content": clean(content)})
            }
            "delete" | "remove" => json!({"type": "delete_file", "path": path}),
            "move" | "rename" => {
                let mut obj = json!({"type": "move_file", "path": path, "content": clean(diff)});
                if let Some(target) = move_path {
                    obj["targetPath"] = Value::String(target);
                }
                obj
            }
            _ => {
                if let Some(target) = move_path {
                    json!({"type": "move_file", "path": path, "targetPath": target, "content": clean(diff)})
                } else {
                    json!({"type": "edit_file", "path": path, "content": clean(diff)})
                }
            }
        };
        entries.push(entry);
    }

    let stdout = item["stdout"].as_str().unwrap_or("").trim();
    let stderr = item["stderr"].as_str().unwrap_or("").trim();
    let combined = match (stdout.is_empty(), stderr.is_empty()) {
        (true, true) => String::new(),
        (false, true) => clean(stdout),
        (true, false) => clean(stderr),
        (false, false) => clean(&format!("{stdout}\n{stderr}")),
    };
    let output = if combined.trim().is_empty() {
        Value::Null
    } else {
        json!([{"type": "text", "text": combined, "time_created": time}])
    };
    let is_error = matches!(item["status"].as_str(), Some("failed" | "declined"));
    let error = is_error.then(|| {
        if !stderr.is_empty() {
            json!([{"type": "text", "text": clean(stderr), "time_created": time}])
        } else if !output.is_null() {
            output.clone()
        } else {
            json!("File change failed")
        }
    });

    Some(MessagePart::Tool {
        tool: "patch".into(),
        title: Some("Tool: patch".into()),
        call_id: Some(id.into()),
        state: Box::new(ToolState {
            status: if is_error {
                ToolPartStatus::Error
            } else {
                ToolPartStatus::Completed
            },
            input: Some(Value::Array(entries)),
            output: Some(output),
            error,
            metadata: None,
        }),
        time_created: Some(time),
    })
}

fn build_mcp_tool_call(item: &Value, id: &str, time: f64) -> Option<(PendingKind, MessagePart)> {
    let server = item["server"].as_str().filter(|s| !s.is_empty())?;
    let name = item["tool"].as_str().filter(|s| !s.is_empty())?;
    let arguments = clean_value(item["arguments"].clone());
    let result = &item["result"];
    let err_field = &item["error"];
    let has_err_field = !err_field.is_null() && err_field.as_str() != Some("");
    let is_error = matches!(item["status"].as_str(), Some("failed" | "declined"))
        || result["isError"] == true
        || has_err_field;
    let output = if !result.is_null() {
        Some(clean_value(result.clone()))
    } else if has_err_field {
        Some(clean_value(err_field.clone()))
    } else {
        None
    };
    let error = is_error.then(|| {
        if has_err_field {
            clean_value(err_field.clone())
        } else {
            clean_value(result.clone())
        }
    });
    let mut metadata = Map::new();
    metadata.insert("name".into(), Value::String(name.to_owned()));
    metadata.insert(
        "namespace".into(),
        Value::String(format!("mcp__{server}__")),
    );
    if !item["duration"].is_null() {
        metadata.insert("duration".into(), item["duration"].clone());
    }
    let tool = format!("{server}.{name}");
    let kind = PendingKind::Mcp {
        server: normalize_mcp_token(server),
        tool: normalize_mcp_token(name),
    };
    Some((
        kind,
        MessagePart::Tool {
            title: Some(format!("Tool: {tool}")),
            tool,
            call_id: Some(id.into()),
            state: Box::new(ToolState {
                status: if is_error {
                    ToolPartStatus::Error
                } else {
                    ToolPartStatus::Completed
                },
                input: Some(arguments),
                output,
                error,
                metadata: Some(Value::Object(metadata)),
            }),
            time_created: Some(time),
        },
    ))
}

fn build_image_view(item: &Value, id: &str, time: f64) -> Option<MessagePart> {
    let path = strip_file_uri(item["path"].as_str()?);
    if path.is_empty() {
        return None;
    }
    Some(MessagePart::Tool {
        tool: "view_image".into(),
        title: Some("Tool: view_image".into()),
        call_id: Some(id.into()),
        state: Box::new(ToolState {
            status: ToolPartStatus::Completed,
            input: Some(json!({"path": path})),
            output: Some(Value::Null),
            error: None,
            metadata: None,
        }),
        time_created: Some(time),
    })
}

fn build_extension(item: &Value, id: &str, time: f64) -> Option<(PendingKind, MessagePart)> {
    match item["kind"].as_str().unwrap_or("") {
        "image_gen.generation" => {
            let saved_path = item["savedPath"]
                .as_str()
                .map(strip_file_uri)
                .filter(|s| !s.is_empty());
            let revised_prompt = item["revisedPrompt"]
                .as_str()
                .map(clean)
                .filter(|s| !s.trim().is_empty());
            let mut input = Map::new();
            if let Some(prompt) = revised_prompt {
                input.insert("revised_prompt".into(), Value::String(prompt));
            }
            if let Some(path) = &saved_path {
                input.insert("saved_path".into(), Value::String(path.clone()));
            }

            let mut blocks = Vec::new();
            if let Some(raw_result) = item["result"].as_str().filter(|s| !s.is_empty()) {
                if let Some((mime, data)) = raw_result
                    .strip_prefix("data:")
                    .and_then(|rest| rest.split_once(";base64,"))
                {
                    blocks.push(json!({"type": "image", "mime_type": mime, "data": data}));
                } else {
                    let mime = infer_image_mime(saved_path.as_deref(), raw_result);
                    blocks.push(json!({"type": "image", "mime_type": mime, "data": raw_result}));
                }
            }
            if let Some(path) = saved_path {
                blocks.push(json!({"type": "text", "text": path, "time_created": time}));
            }

            let failure = &item["failure"];
            let is_error = matches!(item["status"].as_str(), Some("failed" | "declined"))
                || !failure.is_null();
            let output = if blocks.is_empty() {
                Value::Null
            } else {
                Value::Array(blocks)
            };
            let error = is_error.then(|| {
                if !failure.is_null() {
                    clean_value(failure.clone())
                } else if !output.is_null() {
                    output.clone()
                } else {
                    json!("Image generation failed")
                }
            });

            Some((
                PendingKind::ImageGeneration,
                MessagePart::Tool {
                    tool: "image_generation".into(),
                    title: Some("Tool: image_generation".into()),
                    call_id: Some(id.into()),
                    state: Box::new(ToolState {
                        status: if is_error {
                            ToolPartStatus::Error
                        } else {
                            ToolPartStatus::Completed
                        },
                        input: Some(Value::Object(input)),
                        output: Some(output),
                        error,
                        metadata: None,
                    }),
                    time_created: Some(time),
                },
            ))
        }
        "web.search" => {
            let mut input = match &item["action"] {
                Value::Object(action) => {
                    let mut normalized = clean_value(Value::Object(action.clone()));
                    if let Some(kind) = normalized.get("type").and_then(Value::as_str) {
                        let mapped = match kind {
                            "openPage" => Some("open_page"),
                            "findInPage" => Some("find_in_page"),
                            _ => None,
                        };
                        if let Some(mapped) = mapped {
                            normalized["type"] = Value::String(mapped.into());
                        }
                    }
                    normalized
                }
                _ => json!({"type": "search"}),
            };
            if input.get("query").is_none_or(Value::is_null)
                && let Some(query) = item["query"].as_str().filter(|q| !q.trim().is_empty())
            {
                input["query"] = Value::String(clean(query));
            }
            let output = item["results"]
                .as_array()
                .filter(|results| !results.is_empty())
                .map(|_| clean_value(item["results"].clone()))
                .unwrap_or(Value::Null);
            let is_error = matches!(item["status"].as_str(), Some("failed" | "declined"));
            Some((
                PendingKind::WebSearch,
                MessagePart::Tool {
                    tool: "web_search".into(),
                    title: Some("Tool: web_search".into()),
                    call_id: Some(id.into()),
                    state: Box::new(ToolState {
                        status: if is_error {
                            ToolPartStatus::Error
                        } else {
                            ToolPartStatus::Completed
                        },
                        input: Some(input),
                        output: Some(output.clone()),
                        error: is_error.then_some(output),
                        metadata: None,
                    }),
                    time_created: Some(time),
                },
            ))
        }
        _ => None,
    }
}

fn normalize_mcp_token(value: &str) -> String {
    value.trim().to_lowercase().replace(['-', '.'], "_")
}

pub(super) fn strip_file_uri(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some(rest) = trimmed.strip_prefix("file://") else {
        return trimmed.to_owned();
    };
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    percent_decode(rest)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn extract_command_text(command: &Value) -> String {
    if let Some(text) = command.as_str() {
        return text.to_owned();
    }
    let Some(items) = command.as_array() else {
        return String::new();
    };
    let argv: Vec<&str> = items.iter().filter_map(Value::as_str).collect();
    if argv.len() == 3 {
        let shell = argv[0].rsplit('/').next().unwrap_or(argv[0]);
        if matches!(shell, "sh" | "zsh" | "bash" | "dash" | "fish")
            && matches!(argv[1], "-c" | "-lc" | "-ic" | "-cl")
        {
            return argv[2].to_owned();
        }
    }
    argv.join(" ")
}

fn infer_image_mime(saved_path: Option<&str>, base64: &str) -> &'static str {
    if let Some(path) = saved_path {
        let lower = path.to_lowercase();
        if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
            return "image/jpeg";
        }
        if lower.ends_with(".webp") {
            return "image/webp";
        }
        if lower.ends_with(".gif") {
            return "image/gif";
        }
        if lower.ends_with(".png") {
            return "image/png";
        }
    }
    if base64.starts_with("/9j/") {
        "image/jpeg"
    } else if base64.starts_with("UklGR") {
        "image/webp"
    } else if base64.starts_with("R0lGOD") {
        "image/gif"
    } else {
        "image/png"
    }
}

fn merge_metadata(target: &mut Option<Value>, extra: Map<String, Value>) {
    if extra.is_empty() {
        return;
    }
    let map = match target.get_or_insert_with(|| Value::Object(Map::new())) {
        Value::Object(map) => map,
        other => {
            *other = Value::Object(Map::new());
            let Value::Object(map) = other else {
                unreachable!()
            };
            map
        }
    };
    for (key, value) in extra {
        map.entry(key).or_insert(value);
    }
}

fn output_mentions_session(output: &Value) -> bool {
    match output {
        Value::String(text) => text.contains("session_id") || text.contains("session ID"),
        Value::Array(items) => items.iter().any(output_mentions_session),
        Value::Object(map) => map.iter().any(|(key, value)| {
            key.contains("session_id")
                || key.contains("session ID")
                || output_mentions_session(value)
        }),
        _ => false,
    }
}

fn extract_session_ids(output: &Value) -> Vec<String> {
    static SESSION_ID: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:"session_id"\s*:\s*"?|session\s+id\s*:?\s*#?)(\d+)"#).unwrap()
    });
    fn collect(value: &Value, ids: &mut Vec<String>) {
        match value {
            Value::String(text) => {
                for captures in SESSION_ID.captures_iter(text) {
                    let id = captures[1].to_owned();
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
            Value::Array(items) => {
                for item in items {
                    collect(item, ids);
                }
            }
            Value::Object(map) => {
                if let Some(direct) = map.get("session_id") {
                    let direct_id = direct
                        .as_u64()
                        .map(|n| n.to_string())
                        .or_else(|| direct.as_str().map(str::trim).map(str::to_owned))
                        .filter(|s| !s.is_empty());
                    if let Some(id) = direct_id
                        && !ids.contains(&id)
                    {
                        ids.push(id);
                    }
                }
                for child in map.values() {
                    collect(child, ids);
                }
            }
            _ => {}
        }
    }
    let mut ids = Vec::new();
    collect(output, &mut ids);
    ids
}

fn text_is_running_cell_placeholder(text: &str) -> bool {
    let Some(rest) = text.trim().strip_prefix("Script running with cell ID ") else {
        return false;
    };
    let mut lines = rest.lines();
    let _ = lines.next();
    lines.all(|line| {
        let trimmed = line.trim();
        trimmed.is_empty() || trimmed.starts_with("Wall time ") || trimmed == "Output:"
    })
}

fn output_is_running_cell(output: &Value) -> bool {
    match output {
        Value::String(text) => text_is_running_cell_placeholder(text),
        Value::Array(items) => {
            !items.is_empty()
                && items.iter().all(|item| {
                    item["type"].as_str().is_none_or(|kind| kind == "text")
                        && item["text"]
                            .as_str()
                            .is_some_and(text_is_running_cell_placeholder)
                })
        }
        _ => false,
    }
}

pub(super) fn record_question_reply(
    text: &str,
    messages: &mut [Message],
    tools: &HashMap<String, Position>,
) -> Option<String> {
    let body = text
        .trim()
        .strip_prefix("<send_user_message_question_reply>")?
        .strip_suffix("</send_user_message_question_reply>")?;
    let replies: Vec<Value> = serde_json::from_str(body.trim()).ok()?;
    let mut visible = Vec::new();
    for reply in replies {
        let Some(answer) = reply["answer"].as_str() else {
            continue;
        };
        let question = reply["question"].as_str().unwrap_or("");
        visible.push(format!("{question}\n\n{answer}").trim().to_owned());
        let Some(id) = reply["questionItemId"]
            .as_str()
            .and_then(|id| serde_json::from_str::<Value>(id).ok())
        else {
            continue;
        };
        if id[0] != "request_user_input_async" {
            continue;
        }
        let Some((message, part)) = id[1].as_str().and_then(|id| tools.get(id)).copied() else {
            continue;
        };
        let Some(index) = id[2].as_u64().and_then(|n| usize::try_from(n).ok()) else {
            continue;
        };
        let MessagePart::Tool { tool, state, .. } = &mut messages[message].parts[part] else {
            continue;
        };
        if tool != "request_user_input_async"
            || state
                .input
                .as_ref()
                .and_then(|input| input["questions"].as_array())
                .is_none_or(|questions| index >= questions.len())
        {
            continue;
        }
        let metadata = state.metadata.get_or_insert_with(|| json!({}));
        metadata["questionAnswers"][index.to_string()] = json!([answer]);
    }
    (!visible.is_empty()).then(|| visible.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{agents::codex, pricing::Pricing};
    use std::io::Write;

    fn parse_detail(records: Vec<Value>) -> crate::model::SessionDetail {
        let root = tempfile::tempdir().unwrap();
        let path = root
            .path()
            .join("rollout-2026-01-01-00000000-0000-0000-0000-000000000001.jsonl");
        let mut file = std::fs::File::create(&path).unwrap();
        writeln!(
            file,
            "{}",
            json!({"type":"session_meta","timestamp":1000,"payload":{"cwd":"/project"}})
        )
        .unwrap();
        for record in records {
            writeln!(file, "{record}").unwrap();
        }
        codex::parse(&path, &HashMap::new(), &Pricing::bundled())
            .unwrap()
            .unwrap()
    }

    fn parse(records: Vec<Value>) -> Vec<Message> {
        parse_detail(records).messages
    }

    fn completed(id: &str, arguments: Value, result: Value) -> Value {
        json!({"type":"event_msg","timestamp":3000,"payload":{"type":"item_completed","item":{
            "type":"McpToolCall","id":id,"server":"codex_app","tool":"read_thread",
            "arguments":arguments,"status":if result["isError"] == true {"failed"} else {"completed"},"result":result
        }}})
    }

    #[test]
    fn exec_outputs_preserve_block_order_and_settle_empty_and_failed_calls() {
        for (output, status, expected) in [
            (
                json!([
                    {"type":"input_text","text":"Script completed\nWall time 0.2 seconds\nOutput:\n\n"},
                    {"type":"input_image","image_url":"data:image/png;base64,eA=="},
                    {"type":"input_text","text":"first"},
                    {"type":"input_text","text":"second"},
                    {"type":"input_text","text":"Script completed\nWall time 0 seconds\nOutput:\nprinted envelope"}
                ]),
                "completed",
                json!([
                    {"type":"image","mime_type":"image/png","data":"eA=="},
                    {"type":"text","text":"first","time_created":3000.0},
                    {"type":"text","text":"second","time_created":3000.0},
                    {"type":"text","text":"Script completed\nWall time 0 seconds\nOutput:\nprinted envelope","time_created":3000.0}
                ]),
            ),
            (
                json!("Script completed\nWall time 0.2 seconds\nOutput:\n"),
                "completed",
                json!([]),
            ),
            (
                json!("Script failed\nWall time 0.2 seconds\nOutput:\nSyntaxError: invalid source"),
                "error",
                json!([{"type":"text","text":"SyntaxError: invalid source","time_created":3000.0}]),
            ),
            (
                json!("Script running with cell ID 7"),
                "running",
                json!([{"type":"text","text":"Script running with cell ID 7","time_created":3000.0}]),
            ),
        ] {
            let messages = parse(vec![
                json!({"type":"response_item","timestamp":2000,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-1","input":"text('result');"}}),
                json!({"type":"response_item","timestamp":3000,"payload":{"type":"custom_tool_call_output","call_id":"exec-1","output":output}}),
            ]);
            let MessagePart::Tool { tool, state, .. } = &messages[0].parts[0] else {
                panic!()
            };
            assert_eq!(tool, "exec");
            assert_eq!(state.status.as_str(), status);
            assert_eq!(state.output.as_ref(), Some(&expected));
            assert_eq!(state.error.is_some(), status == "error");
        }
    }

    #[test]
    fn exec_output_and_empty_output_settle_their_calls() {
        let messages = parse(vec![
            json!({"type":"response_item","timestamp":2000,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-1","input":"await tools.update_plan({plan:[]}); await tools.exec_command({cmd:'ls'});"}}),
            json!({"type":"response_item","timestamp":3000,"payload":{"type":"custom_tool_call_output","call_id":"exec-1","output":"Script completed\nWall time 0.1 seconds\nOutput:\nok"}}),
            json!({"type":"response_item","timestamp":4000,"payload":{"type":"function_call","name":"shell","call_id":"shell-1","arguments":"{}"}}),
            json!({"type":"response_item","timestamp":5000,"payload":{"type":"function_call_output","call_id":"shell-1","output":""}}),
        ]);
        let statuses = messages
            .iter()
            .flat_map(|message| &message.parts)
            .filter_map(|part| match part {
                MessagePart::Tool { state, .. } => Some(state.status),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(statuses, [ToolPartStatus::Completed; 3]);
    }

    #[test]
    fn mcp_results_follow_arguments_despite_reversed_completion_and_exec_summary() {
        let second = completed(
            "event-b",
            json!({"threadId":"b"}),
            json!({"content":[{"type":"text","text":"invalid cursor"}],"isError":true}),
        );
        let messages = parse(vec![
            json!({"type":"response_item","timestamp":2000,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-1","input":"await Promise.all([tools.mcp__codex_app__read_thread({threadId:'a'}), tools.mcp__codex_app__read_thread({threadId:'b'})]);"}}),
            second.clone(),
            completed(
                "event-a",
                json!({"threadId":"a"}),
                json!({"content":[{"type":"text","text":"thread a"}]}),
            ),
            second,
            json!({"type":"response_item","timestamp":4000,"payload":{"type":"custom_tool_call_output","call_id":"exec-1","output":"combined summary"}}),
        ]);
        let parts = messages
            .iter()
            .flat_map(|message| &message.parts)
            .collect::<Vec<_>>();
        assert_eq!(parts.len(), 2);
        let MessagePart::Tool { state: a, .. } = parts[0] else {
            panic!()
        };
        let MessagePart::Tool { state: b, .. } = parts[1] else {
            panic!()
        };
        assert_eq!(a.status, ToolPartStatus::Completed);
        assert_eq!(a.output.as_ref().unwrap()["content"][0]["text"], "thread a");
        assert_eq!(b.status, ToolPartStatus::Error);
        assert_eq!(
            b.error.as_ref().unwrap()["content"][0]["text"],
            "invalid cursor"
        );
    }

    #[test]
    fn direct_mcp_namespaces_reconcile_without_duplicate_tools() {
        let messages = parse(vec![
            json!({"type":"response_item","timestamp":2000,"payload":{"type":"function_call","name":"read_thread","namespace":"mcp__codex_app","call_id":"direct-a","arguments":"{\"threadId\":\"a\"}"}}),
            completed(
                "event-a",
                json!({"threadId":"a"}),
                json!({"content":[{"type":"text","text":"thread a"}]}),
            ),
            json!({"type":"response_item","timestamp":4000,"payload":{"type":"function_call_output","call_id":"direct-a","output":"duplicate output"}}),
        ]);
        let parts = messages
            .iter()
            .flat_map(|message| &message.parts)
            .collect::<Vec<_>>();
        assert_eq!(parts.len(), 1);
        let MessagePart::Tool { tool, state, .. } = parts[0] else {
            panic!()
        };
        assert_eq!(tool, "codex_app.read_thread");
        assert_eq!(
            state.metadata.as_ref().unwrap()["namespace"],
            "mcp__codex_app"
        );
        assert_eq!(
            state.output.as_ref().unwrap()["content"][0]["text"],
            "thread a"
        );
    }

    #[test]
    fn exec_helper_wrappers_reconcile_structured_items_and_file_activity_without_duplicates() {
        let detail = parse_detail(vec![
            // Helper wrapper exec: store("cmd", ...) + eval(load("cmd")) -> CommandExecution + FileChange + ImageView + McpToolCall + Extension
            json!({"type":"response_item","timestamp":2000,"payload":{
                "type":"custom_tool_call","name":"exec","call_id":"exec-1",
                "input":"store(\"cmd\",`async(c)=>tools.exec_command({cmd:c})`); await eval(load(\"cmd\"))(\"cargo check\");"
            }}),
            json!({"type":"event_msg","timestamp":2100,"payload":{"type":"item_completed","item":{
                "type":"CommandExecution","id":"exec-cmd-1","command":["/bin/zsh","-lc","cargo check"],
                "cwd":"file:///project","status":"completed","aggregated_output":"ok\n","exit_code":0,
                "duration":{"secs":1,"nanos":0}
            }}}),
            json!({"type":"event_msg","timestamp":2200,"payload":{"type":"item_completed","item":{
                "type":"FileChange","id":"exec-fc-1","status":"completed","stdout":"Success\n","stderr":"",
                "changes":{
                    "/project/src/lib.rs":{"type":"update","unified_diff":"@@ -1 +1 @@\n-old\n+new\n","move_path":null},
                    "/project/src/new.rs":{"type":"add","content":"pub fn hi() {}\n"},
                    "/project/src/old.rs":{"type":"delete","unified_diff":""}
                }
            }}}),
            json!({"type":"event_msg","timestamp":2300,"payload":{"type":"item_completed","item":{
                "type":"McpToolCall","id":"exec-mcp-1","server":"t3-code","tool":"preview_open",
                "arguments":{"url":"https://example.com"},"status":"completed",
                "result":{"content":[{"type":"text","text":"opened"}],"isError":false}
            }}}),
            json!({"type":"event_msg","timestamp":2400,"payload":{"type":"item_completed","item":{
                "type":"ImageView","id":"exec-img-1","path":"file:///tmp/my%20shot.png"
            }}}),
            json!({"type":"event_msg","timestamp":2500,"payload":{"type":"item_completed","item":{
                "type":"Extension","kind":"image_gen.generation","id":"exec-gen-1","status":"completed",
                "revisedPrompt":"clean icon","result":"iVBORw0KGgo=","savedPath":"/tmp/gen.png","failure":null
            }}}),
            json!({"type":"response_item","timestamp":2600,"payload":{
                "type":"custom_tool_call_output","call_id":"exec-1",
                "output":"Script completed\nWall time 1.2 seconds\nOutput:\ndone"
            }}),
            // Template-interpolated MCP call must reconcile with McpToolCall without duplicate
            json!({"type":"response_item","timestamp":3000,"payload":{
                "type":"custom_tool_call","name":"exec","call_id":"exec-2",
                "input":"let html=`<p>${x}</p>`; await tools.mcp__t3_code__html_preview({html});"
            }}),
            json!({"type":"event_msg","timestamp":3100,"payload":{"type":"item_completed","item":{
                "type":"McpToolCall","id":"exec-mcp-2","server":"t3-code","tool":"html_preview",
                "arguments":{"html":"<p>42</p>"},"status":"completed","result":{"ok":true}
            }}}),
            json!({"type":"response_item","timestamp":3200,"payload":{
                "type":"custom_tool_call_output","call_id":"exec-2",
                "output":"Script completed\nWall time 0.1 seconds\nOutput:\nok"
            }}),
            // Pure JS exec with NO item_completed must keep fallback Tool: exec
            json!({"type":"response_item","timestamp":4000,"payload":{
                "type":"custom_tool_call","name":"exec","call_id":"exec-3",
                "input":"text(1 + 2);"
            }}),
            json!({"type":"response_item","timestamp":4100,"payload":{
                "type":"custom_tool_call_output","call_id":"exec-3",
                "output":"Script completed\nWall time 0.0 seconds\nOutput:\n3"
            }}),
        ]);

        let tools: Vec<(&str, &ToolState)> = detail
            .messages
            .iter()
            .flat_map(|m| &m.parts)
            .filter_map(|p| match p {
                MessagePart::Tool { tool, state, .. } => Some((tool.as_str(), state.as_ref())),
                _ => None,
            })
            .collect();
        let names: Vec<&str> = tools.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            vec![
                "bash",
                "patch",
                "t3-code.preview_open",
                "view_image",
                "image_generation",
                "t3-code.html_preview",
                "exec",
            ]
        );
        assert!(
            tools
                .iter()
                .all(|(_, s)| s.status == ToolPartStatus::Completed)
        );
        assert_eq!(tools[0].1.input.as_ref().unwrap()["cmd"], "cargo check");
        assert_eq!(tools[0].1.input.as_ref().unwrap()["workdir"], "/project");
        assert_eq!(
            tools[3].1.input.as_ref().unwrap()["path"],
            "/tmp/my shot.png"
        );
        assert_eq!(
            tools[4].1.input.as_ref().unwrap()["revised_prompt"],
            "clean icon"
        );
        assert_eq!(tools[4].1.output.as_ref().unwrap()[0]["type"], "image");
        assert_eq!(
            tools[4].1.output.as_ref().unwrap()[0]["mime_type"],
            "image/png"
        );
        assert_eq!(tools[5].1.input.as_ref().unwrap()["html"], "<p>42</p>");
        assert_eq!(tools[6].1.output.as_ref().unwrap()[0]["text"], "3");

        let activity: Vec<(&str, &str)> = detail
            .file_activity
            .iter()
            .map(|a| (a.kind.as_str(), a.path.as_str()))
            .collect();
        assert!(activity.contains(&("edit", "/project/src/lib.rs")));
        assert!(activity.contains(&("write", "/project/src/new.rs")));
        assert!(activity.contains(&("delete", "/project/src/old.rs")));
        assert!(activity.contains(&("read", "/tmp/my shot.png")));
    }

    #[test]
    fn async_exec_cell_id_settles_on_wait_completion_and_failure() {
        let messages = parse(vec![
            // Async cell 1: completes via item_completed + wait
            json!({"type":"response_item","timestamp":2000,"payload":{
                "type":"custom_tool_call","name":"exec","call_id":"exec-a",
                "input":"await eval(load('run'))('slow-cmd');"
            }}),
            json!({"type":"response_item","timestamp":2100,"payload":{
                "type":"custom_tool_call_output","call_id":"exec-a",
                "output":"Script running with cell ID g2:8\nWall time 0.0 seconds\nOutput:\n"
            }}),
            json!({"type":"response_item","timestamp":2200,"payload":{
                "type":"function_call","name":"wait","call_id":"wait-1",
                "arguments":"{\"cell_id\":\"g2:8\",\"yield_time_ms\":1000}"
            }}),
            json!({"type":"response_item","timestamp":2300,"payload":{
                "type":"function_call_output","call_id":"wait-1",
                "output":"Script running with cell ID g2:8\nWall time 1.0 seconds\nOutput:\n"
            }}),
            json!({"type":"event_msg","timestamp":2400,"payload":{"type":"item_completed","item":{
                "type":"CommandExecution","id":"exec-cmd-a","command":["/bin/zsh","-lc","slow-cmd"],
                "cwd":"/project","status":"completed","aggregated_output":"finished\n","exit_code":0
            }}}),
            json!({"type":"response_item","timestamp":2500,"payload":{
                "type":"function_call","name":"wait","call_id":"wait-2",
                "arguments":"{\"cell_id\":\"g2:8\",\"yield_time_ms\":1000}"
            }}),
            json!({"type":"response_item","timestamp":2600,"payload":{
                "type":"function_call_output","call_id":"wait-2",
                "output":[{"type":"input_text","text":"Script completed\nWall time 0.0 seconds\nOutput:\n"},{"type":"input_text","text":"finished"}]
            }}),
            // Async cell 2: pure JS cell that fails on wait
            json!({"type":"response_item","timestamp":3000,"payload":{
                "type":"custom_tool_call","name":"exec","call_id":"exec-b",
                "input":"await slowJs();"
            }}),
            json!({"type":"response_item","timestamp":3100,"payload":{
                "type":"custom_tool_call_output","call_id":"exec-b",
                "output":"Script running with cell ID 9\nWall time 1.0 seconds\nOutput:\n"
            }}),
            json!({"type":"response_item","timestamp":3200,"payload":{
                "type":"function_call","name":"wait","call_id":"wait-3",
                "arguments":"{\"cell_id\":\"9\",\"yield_time_ms\":1000}"
            }}),
            json!({"type":"response_item","timestamp":3300,"payload":{
                "type":"function_call_output","call_id":"wait-3",
                "output":[{"type":"input_text","text":"Script failed\nWall time 0.0 seconds\nOutput:\n"},{"type":"input_text","text":"Script error:\nTypeError: boom"}]
            }}),
            // Async cell 3: pure JS cell that emits partial output before yielding; wait must not overwrite it.
            json!({"type":"response_item","timestamp":4000,"payload":{
                "type":"custom_tool_call","name":"exec","call_id":"exec-c",
                "input":"text('partial'); await yield_control(); text('done');"
            }}),
            json!({"type":"response_item","timestamp":4100,"payload":{
                "type":"custom_tool_call_output","call_id":"exec-c",
                "output":[{"type":"input_text","text":"Script running with cell ID 10\nWall time 0.1 seconds\nOutput:\n"},{"type":"input_text","text":"partial"}]
            }}),
            json!({"type":"response_item","timestamp":4200,"payload":{
                "type":"function_call","name":"wait","call_id":"wait-4",
                "arguments":"{\"cell_id\":\"10\",\"yield_time_ms\":1000}"
            }}),
            json!({"type":"response_item","timestamp":4300,"payload":{
                "type":"function_call_output","call_id":"wait-4",
                "output":[{"type":"input_text","text":"Script completed\nWall time 0.0 seconds\nOutput:\n"},{"type":"input_text","text":"done"}]
            }}),
        ]);

        let tools: Vec<(&str, &ToolState)> = messages
            .iter()
            .flat_map(|m| &m.parts)
            .filter_map(|p| match p {
                MessagePart::Tool { tool, state, .. } => Some((tool.as_str(), state.as_ref())),
                _ => None,
            })
            .collect();
        let statuses: Vec<(&str, ToolPartStatus)> = tools
            .iter()
            .map(|(tool, state)| (*tool, state.status))
            .collect();
        assert_eq!(
            statuses,
            vec![
                ("bash", ToolPartStatus::Completed),
                ("wait", ToolPartStatus::Completed),
                ("wait", ToolPartStatus::Completed),
                ("exec", ToolPartStatus::Error),
                ("wait", ToolPartStatus::Error),
                ("exec", ToolPartStatus::Completed),
                ("wait", ToolPartStatus::Completed),
            ]
        );
        let partial_out = tools[5].1.output.as_ref().unwrap().as_array().unwrap();
        assert!(
            partial_out
                .iter()
                .any(|item| item["text"].as_str() == Some("partial")),
            "expected partial output before yield to be preserved: {partial_out:?}"
        );
        let done_out = tools[6].1.output.as_ref().unwrap().as_array().unwrap();
        assert_eq!(done_out[0]["text"], "done");
    }

    #[test]
    fn function_call_output_detects_tool_errors_and_preserves_benign_outputs() {
        let messages = parse(vec![
            json!({"type":"response_item","timestamp":2000,"payload":{"type":"function_call","name":"delegate_task","namespace":"mcp__t3_code","call_id":"c1","arguments":"{}"}}),
            json!({"type":"response_item","timestamp":2001,"payload":{"type":"function_call_output","call_id":"c1","output":"Wall time: 0.1s\nOutput:\n{\"isError\":true,\"message\":\"denied\"}"}}),
            json!({"type":"response_item","timestamp":2010,"payload":{"type":"function_call","name":"spawn_agent","namespace":"agents","call_id":"c2","arguments":"{}"}}),
            json!({"type":"response_item","timestamp":2011,"payload":{"type":"function_call_output","call_id":"c2","output":"{\"error\":\"quota exceeded\"}"}}),
            json!({"type":"response_item","timestamp":2020,"payload":{"type":"function_call","name":"send_message","namespace":"agents","call_id":"c3","arguments":"{}"}}),
            json!({"type":"response_item","timestamp":2021,"payload":{"type":"function_call_output","call_id":"c3","output":"Error: agent not found"}}),
            json!({"type":"response_item","timestamp":2030,"payload":{"type":"function_call","name":"exec_command","call_id":"c4","arguments":"{\"cmd\":\"false\"}"}}),
            json!({"type":"response_item","timestamp":2031,"payload":{"type":"function_call_output","call_id":"c4","output":"Chunk ID: ab12\nWall time: 0.1 seconds\nProcess exited with code 1\nOriginal token count: 5\nOutput:\nfailed"}}),
            json!({"type":"response_item","timestamp":2040,"payload":{"type":"function_call","name":"exec_command","call_id":"c5","arguments":"{\"cmd\":\"echo Error: harmless\"}"}}),
            json!({"type":"response_item","timestamp":2041,"payload":{"type":"function_call_output","call_id":"c5","output":"Chunk ID: cd34\nWall time: 0.1 seconds\nProcess exited with code 0\nOriginal token count: 5\nOutput:\nError: harmless"}}),
            json!({"type":"response_item","timestamp":2050,"payload":{"type":"function_call","name":"wait_agent","namespace":"agents","call_id":"c6","arguments":"{}"}}),
            json!({"type":"response_item","timestamp":2051,"payload":{"type":"function_call_output","call_id":"c6","output":"{\"error\":null,\"timed_out\":false}"}}),
            json!({"type":"response_item","timestamp":2060,"payload":{"type":"function_call","name":"exec_command","call_id":"c7","arguments":"{\"cmd\":\"false\"}"}}),
            json!({"type":"response_item","timestamp":2061,"payload":{"type":"function_call_output","call_id":"c7","output":"Command: /bin/zsh -lc 'false'\nChunk ID: ef56\nWall time: 0.1 seconds\nProcess exited with code 1\nOriginal token count: 5\nOutput:\nfailed"}}),
            json!({"type":"response_item","timestamp":2070,"payload":{"type":"function_call","name":"exec_command","call_id":"c8","arguments":"{\"cmd\":\"echo\"}"}}),
            json!({"type":"response_item","timestamp":2071,"payload":{"type":"function_call_output","call_id":"c8","output":"Command: /bin/zsh -lc 'echo'\nChunk ID: ef57\nWall time: 0.1 seconds\nProcess exited with code 0\nOriginal token count: 5\nOutput:\nProcess exited with code 1"}}),
        ]);

        let states: Vec<(ToolPartStatus, bool)> = messages
            .iter()
            .flat_map(|m| &m.parts)
            .filter_map(|p| match p {
                MessagePart::Tool { state, .. } => Some((state.status, state.error.is_some())),
                _ => None,
            })
            .collect();
        assert_eq!(
            states,
            vec![
                (ToolPartStatus::Error, true),
                (ToolPartStatus::Error, true),
                (ToolPartStatus::Error, true),
                (ToolPartStatus::Error, true),
                (ToolPartStatus::Completed, false),
                (ToolPartStatus::Completed, false),
                (ToolPartStatus::Error, true),
                (ToolPartStatus::Completed, false),
            ]
        );
    }

    #[test]
    fn late_command_execution_and_background_pty_during_write_stdin_do_not_duplicate() {
        let messages = parse(vec![
            // Direct exec_command yields early PTY output, then late same-id CommandExecution completes it.
            json!({"type":"response_item","timestamp":2000,"payload":{"type":"function_call","name":"exec_command","call_id":"call-direct","arguments":"{\"cmd\":\"bun test\"}"}}),
            json!({"type":"response_item","timestamp":2001,"payload":{"type":"function_call_output","call_id":"call-direct","output":"Chunk ID: aa11\nWall time: 0.1 seconds\nProcess running with session ID 25166\nOutput:\nrunning"}}),
            json!({"type":"event_msg","timestamp":2005,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"call-direct","process_id":"25166","command":["/bin/zsh","-lc","bun test"],"cwd":"file:///work","status":"completed","aggregated_output":"all passed","exit_code":0}}}),
            // Exec starts a background PTY returning JSON {"session_id":37956}, survives a user turn,
            // and finishes while a later exec runs both an unrelated bash command and write_stdin.
            json!({"type":"response_item","timestamp":2100,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-bg","input":"await tools.exec_command({ cmd: \"sleep 1 && echo done\" });"}}),
            json!({"type":"response_item","timestamp":2101,"payload":{"type":"custom_tool_call_output","call_id":"exec-bg","output":"Script completed\nWall time 0.1 seconds\nOutput:\n{\"session_id\":37956}"}}),
            json!({"type":"response_item","timestamp":2150,"payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Check status"}]}}),
            json!({"type":"response_item","timestamp":2200,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-stdin","input":"await tools.exec_command({ cmd: \"pwd\" }); await tools.write_stdin({ session_id: 37956, chars: \"\" });"}}),
            json!({"type":"event_msg","timestamp":2201,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-bg-finished","process_id":"37956","command":["/bin/zsh","-lc","sleep 1 && echo done"],"cwd":"file:///work","status":"completed","aggregated_output":"done","exit_code":0}}}),
            json!({"type":"event_msg","timestamp":2202,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-pwd","process_id":"37999","command":["/bin/zsh","-lc","pwd"],"cwd":"file:///work","status":"completed","aggregated_output":"/work","exit_code":0}}}),
            json!({"type":"response_item","timestamp":2203,"payload":{"type":"custom_tool_call_output","call_id":"exec-stdin","output":"Script completed\nWall time 0.1 seconds\nOutput:\ndone"}}),
            // Async exec yields first, then `wait` returns a PTY session_id before the later CommandExecution arrives.
            json!({"type":"response_item","timestamp":2300,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-async-bg","input":"await tools.exec_command({ cmd: \"sleep 1 && echo async-bg\" });"}}),
            json!({"type":"response_item","timestamp":2301,"payload":{"type":"custom_tool_call_output","call_id":"exec-async-bg","output":"Script running with cell ID 55\nWall time 0.1 seconds\nOutput:\n"}}),
            json!({"type":"response_item","timestamp":2302,"payload":{"type":"function_call","name":"wait","call_id":"wait-async-bg","arguments":"{\"cell_id\":\"55\"}"}}),
            json!({"type":"response_item","timestamp":2303,"payload":{"type":"function_call_output","call_id":"wait-async-bg","output":"Script completed\nWall time 0.2 seconds\nOutput:\n{\"session_id\":55123}"}}),
            json!({"type":"event_msg","timestamp":2304,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-async-bg-finished","process_id":"55123","command":["/bin/zsh","-lc","sleep 1 && echo async-bg"],"cwd":"file:///work","status":"completed","aggregated_output":"async-bg","exit_code":0}}}),
            // Dynamic cmd (not statically extractable) with unique session_id emitted during an intermediate
            // running `wait`, followed by a final empty `wait` and later CommandExecution.
            json!({"type":"response_item","timestamp":2400,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-dyn-bg","input":"const cmd = load('cmd'); await tools.exec_command({ cmd });"}}),
            json!({"type":"response_item","timestamp":2401,"payload":{"type":"custom_tool_call_output","call_id":"exec-dyn-bg","output":"Script running with cell ID 56\nWall time 0.1 seconds\nOutput:\n"}}),
            json!({"type":"response_item","timestamp":2402,"payload":{"type":"function_call","name":"wait","call_id":"wait-dyn-1","arguments":"{\"cell_id\":\"56\"}"}}),
            json!({"type":"response_item","timestamp":2403,"payload":{"type":"function_call_output","call_id":"wait-dyn-1","output":[{"type":"input_text","text":"Script running with cell ID 56\nWall time 0.2 seconds\nOutput:\n"},{"type":"input_text","text":"{\"session_id\":66123}"}]}}),
            json!({"type":"response_item","timestamp":2404,"payload":{"type":"function_call","name":"wait","call_id":"wait-dyn-2","arguments":"{\"cell_id\":\"56\"}"}}),
            json!({"type":"response_item","timestamp":2405,"payload":{"type":"function_call_output","call_id":"wait-dyn-2","output":"Script completed\nWall time 0.3 seconds\nOutput:\n"}}),
            json!({"type":"event_msg","timestamp":2406,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-dyn-bg-finished","process_id":"66123","command":["/bin/zsh","-lc","dynamic-cmd"],"cwd":"file:///work","status":"completed","aggregated_output":"dyn-done","exit_code":0}}}),
            // S12 + S19 + S20: Cell spawns two PTYs (A then B) and first yields only A's PID (77001).
            // Both B (unregistered PID 77002, matched by global exact cmd before loose active-exec)
            // and A (PID 77001) finish while a concurrent exec runs `pwd`, without stealing `pwd`.
            json!({"type":"response_item","timestamp":2500,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-two-bg","input":"await tools.exec_command({ cmd: \"cmd-a\" }); await tools.exec_command({ cmd: \"cmd-b\" });"}}),
            json!({"type":"response_item","timestamp":2501,"payload":{"type":"custom_tool_call_output","call_id":"exec-two-bg","output":[{"type":"input_text","text":"Script running with cell ID 57\nWall time 0.1 seconds\nOutput:\n"},{"type":"input_text","text":"{\"session_id\":77001}"}]}}),
            json!({"type":"response_item","timestamp":2501,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-two-pwd","input":"await tools.exec_command({ cmd: \"pwd\" });"}}),
            json!({"type":"event_msg","timestamp":2502,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-two-b-early","process_id":"77002","command":["/bin/zsh","-lc","cmd-b"],"cwd":"file:///work","status":"completed","aggregated_output":"","exit_code":0}}}),
            json!({"type":"event_msg","timestamp":2502,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-two-a-done","process_id":"77001","command":["/bin/zsh","-lc","cmd-a"],"cwd":"file:///work","status":"completed","aggregated_output":"res-a","exit_code":0}}}),
            json!({"type":"event_msg","timestamp":2502,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-two-pwd-done","process_id":"77999","command":["/bin/zsh","-lc","pwd"],"cwd":"file:///work","status":"completed","aggregated_output":"/work-two","exit_code":0}}}),
            json!({"type":"response_item","timestamp":2502,"payload":{"type":"custom_tool_call_output","call_id":"exec-two-pwd","output":"Script completed\nWall time 0.1 seconds\nOutput:\n/work-two"}}),
            json!({"type":"response_item","timestamp":2503,"payload":{"type":"function_call","name":"wait","call_id":"wait-two-1","arguments":"{\"cell_id\":\"57\"}"}}),
            json!({"type":"response_item","timestamp":2504,"payload":{"type":"function_call_output","call_id":"wait-two-1","output":[{"type":"input_text","text":"Script completed\nWall time 0.2 seconds\nOutput:\n"},{"type":"input_text","text":"{\"session_id\":77002}"}]}}),
            // S21: Async bash whose running-cell placeholder was stored before CommandExecution finishes
            // with empty stdout must not retain "Script running with cell ID ...".
            json!({"type":"response_item","timestamp":2510,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-empty-stdout","input":"await tools.exec_command({ cmd: \"true\" });"}}),
            json!({"type":"response_item","timestamp":2511,"payload":{"type":"custom_tool_call_output","call_id":"exec-empty-stdout","output":"Script running with cell ID 57b\nWall time 0.1 seconds\nOutput:\n"}}),
            json!({"type":"event_msg","timestamp":2512,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-empty-stdout-done","process_id":"77123","command":["/bin/zsh","-lc","true"],"cwd":"file:///work","status":"completed","aggregated_output":"","exit_code":0}}}),
            json!({"type":"response_item","timestamp":2513,"payload":{"type":"function_call","name":"wait","call_id":"wait-empty-stdout","arguments":"{\"cell_id\":\"57b\"}"}}),
            json!({"type":"response_item","timestamp":2514,"payload":{"type":"function_call_output","call_id":"wait-empty-stdout","output":"Script completed\nWall time 0.1 seconds\nOutput:\n"}}),
            // S13: Running cell already yielded its unique PID (88001); before its final `wait`,
            // another exec runs `pwd` while PID 88001 finishes. Exact PID must match the cell's bash, not `pwd`.
            json!({"type":"response_item","timestamp":2600,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-running-pid","input":"await tools.exec_command({ cmd: \"bg-watch\" });"}}),
            json!({"type":"response_item","timestamp":2601,"payload":{"type":"custom_tool_call_output","call_id":"exec-running-pid","output":[{"type":"input_text","text":"Script running with cell ID 58\nWall time 0.1 seconds\nOutput:\n"},{"type":"input_text","text":"{\"session_id\":88001}"}]}}),
            json!({"type":"response_item","timestamp":2602,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-concurrent-pwd","input":"await tools.exec_command({ cmd: \"pwd\" });"}}),
            json!({"type":"event_msg","timestamp":2603,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-bg-watch-done","process_id":"88001","command":["/bin/zsh","-lc","bg-watch"],"cwd":"file:///work","status":"completed","aggregated_output":"watch-done","exit_code":0}}}),
            json!({"type":"event_msg","timestamp":2604,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-concurrent-pwd-done","process_id":"88999","command":["/bin/zsh","-lc","pwd"],"cwd":"file:///work","status":"completed","aggregated_output":"/work2","exit_code":0}}}),
            json!({"type":"response_item","timestamp":2605,"payload":{"type":"custom_tool_call_output","call_id":"exec-concurrent-pwd","output":"Script completed\nWall time 0.1 seconds\nOutput:\n/work2"}}),
            json!({"type":"response_item","timestamp":2606,"payload":{"type":"function_call","name":"wait","call_id":"wait-running-pid","arguments":"{\"cell_id\":\"58\"}"}}),
            json!({"type":"response_item","timestamp":2607,"payload":{"type":"function_call_output","call_id":"wait-running-pid","output":"Script completed\nWall time 0.2 seconds\nOutput:\n"}}),
            // S14: Dynamic bash already bound to PID 91001 in a running cell must not be stolen
            // by an unrelated opaque exec CommandExecution with a different PID (91999).
            json!({"type":"response_item","timestamp":2700,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-bound-dyn","input":"const cmd = load('cmd'); await tools.exec_command({ cmd });"}}),
            json!({"type":"response_item","timestamp":2701,"payload":{"type":"custom_tool_call_output","call_id":"exec-bound-dyn","output":[{"type":"input_text","text":"Script running with cell ID 59\nWall time 0.1 seconds\nOutput:\n"},{"type":"input_text","text":"{\"session_id\":91001}"}]}}),
            json!({"type":"response_item","timestamp":2702,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-opaque-pwd","input":"await eval(load('run_pwd'))();"}}),
            json!({"type":"event_msg","timestamp":2703,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-opaque-pwd-done","process_id":"91999","command":["/bin/zsh","-lc","pwd"],"cwd":"file:///work","status":"completed","aggregated_output":"/opaque-work","exit_code":0}}}),
            json!({"type":"response_item","timestamp":2704,"payload":{"type":"custom_tool_call_output","call_id":"exec-opaque-pwd","output":"Script completed\nWall time 0.1 seconds\nOutput:\n/opaque-work"}}),
            json!({"type":"event_msg","timestamp":2705,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-bound-dyn-done","process_id":"91001","command":["/bin/zsh","-lc","dyn-a"],"cwd":"file:///work","status":"completed","aggregated_output":"dyn-a-done","exit_code":0}}}),
            json!({"type":"response_item","timestamp":2706,"payload":{"type":"function_call","name":"wait","call_id":"wait-bound-dyn","arguments":"{\"cell_id\":\"59\"}"}}),
            json!({"type":"response_item","timestamp":2707,"payload":{"type":"function_call_output","call_id":"wait-bound-dyn","output":"Script completed\nWall time 0.2 seconds\nOutput:\n"}}),
            // S15 + S16 + S17: Two commands whose session IDs are printed in reverse order survive a
            // user turn (`clear_turn`) and finish while a later exec runs `pwd`, matching by PID pool + cmd.
            json!({"type":"response_item","timestamp":2800,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-rev-two","input":"await tools.exec_command({ cmd: \"rev-a\" }); await tools.exec_command({ cmd: \"rev-b\" });"}}),
            json!({"type":"response_item","timestamp":2801,"payload":{"type":"custom_tool_call_output","call_id":"exec-rev-two","output":"Script completed\nWall time 0.1 seconds\nOutput:\n{\"session_id\":92002}\n{\"session_id\":92001}"}}),
            json!({"type":"response_item","timestamp":2805,"payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Next turn"}]}}),
            json!({"type":"response_item","timestamp":2810,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-rev-pwd","input":"await tools.exec_command({ cmd: \"pwd\" });"}}),
            json!({"type":"event_msg","timestamp":2811,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-rev-a-done","process_id":"92001","command":["/bin/zsh","-lc","rev-a"],"cwd":"file:///work","status":"completed","aggregated_output":"out-rev-a","exit_code":0}}}),
            json!({"type":"event_msg","timestamp":2812,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-rev-pwd-done","process_id":"92999","command":["/bin/zsh","-lc","pwd"],"cwd":"file:///work","status":"completed","aggregated_output":"/work-rev","exit_code":0}}}),
            json!({"type":"response_item","timestamp":2813,"payload":{"type":"custom_tool_call_output","call_id":"exec-rev-pwd","output":"Script completed\nWall time 0.1 seconds\nOutput:\n/work-rev"}}),
            json!({"type":"event_msg","timestamp":2814,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-rev-b-done","process_id":"92002","command":["/bin/zsh","-lc","rev-b"],"cwd":"file:///work","status":"completed","aggregated_output":"out-rev-b","exit_code":0}}}),
            // S18 + S22: Two commands A, B where only B's PID (93002) is printed; B matches B by
            // PID + cmd, then a concurrent `pwd` exec starts before A finishes; A must match A by
            // background exact cmd before loose active-exec matching can steal `pwd`.
            json!({"type":"response_item","timestamp":2900,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-one-pid","input":"await tools.exec_command({ cmd: \"only-a\" }); await tools.exec_command({ cmd: \"only-b\" });"}}),
            json!({"type":"response_item","timestamp":2901,"payload":{"type":"custom_tool_call_output","call_id":"exec-one-pid","output":"Script completed\nWall time 0.1 seconds\nOutput:\n{\"session_id\":93002}"}}),
            json!({"type":"event_msg","timestamp":2902,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-only-b-done","process_id":"93002","command":["/bin/zsh","-lc","only-b"],"cwd":"file:///work","status":"completed","aggregated_output":"out-only-b","exit_code":0}}}),
            json!({"type":"response_item","timestamp":2902,"payload":{"type":"custom_tool_call","name":"exec","call_id":"exec-only-pwd","input":"await tools.exec_command({ cmd: \"pwd\" });"}}),
            json!({"type":"event_msg","timestamp":2903,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-only-a-done","process_id":"93001","command":["/bin/zsh","-lc","only-a"],"cwd":"file:///work","status":"completed","aggregated_output":"out-only-a","exit_code":0}}}),
            json!({"type":"event_msg","timestamp":2904,"payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"exec-only-pwd-done","process_id":"93999","command":["/bin/zsh","-lc","pwd"],"cwd":"file:///work","status":"completed","aggregated_output":"/work-only","exit_code":0}}}),
            json!({"type":"response_item","timestamp":2905,"payload":{"type":"custom_tool_call_output","call_id":"exec-only-pwd","output":"Script completed\nWall time 0.1 seconds\nOutput:\n/work-only"}}),
        ]);

        let tools: Vec<(&str, Option<&str>, &ToolState)> = messages
            .iter()
            .flat_map(|m| &m.parts)
            .filter_map(|p| match p {
                MessagePart::Tool {
                    tool,
                    call_id,
                    state,
                    ..
                } => Some((tool.as_str(), call_id.as_deref(), state.as_ref())),
                _ => None,
            })
            .collect();
        assert_eq!(tools.len(), 27);
        assert_eq!(tools[0].0, "bash");
        assert_eq!(tools[0].1, Some("call-direct"));
        assert_eq!(tools[0].2.output.as_ref().unwrap()[0]["text"], "all passed");
        assert_eq!(tools[1].0, "bash");
        assert_eq!(tools[1].1, Some("exec-bg"));
        assert_eq!(tools[1].2.output.as_ref().unwrap()[0]["text"], "done");
        assert_eq!(tools[2].0, "bash");
        assert_eq!(tools[2].1, Some("exec-stdin#0"));
        assert_eq!(tools[2].2.output.as_ref().unwrap()[0]["text"], "/work");
        assert_eq!(tools[3].0, "write_stdin");
        assert_eq!(tools[3].1, Some("exec-stdin"));
        assert_eq!(tools[4].0, "bash");
        assert_eq!(tools[4].1, Some("exec-async-bg"));
        assert_eq!(tools[4].2.output.as_ref().unwrap()[0]["text"], "async-bg");
        assert_eq!(tools[5].0, "wait");
        assert_eq!(tools[5].1, Some("wait-async-bg"));
        assert_eq!(tools[6].0, "bash");
        assert_eq!(tools[6].1, Some("exec-dyn-bg"));
        assert_eq!(tools[6].2.input.as_ref().unwrap()["cmd"], "dynamic-cmd");
        assert_eq!(tools[6].2.output.as_ref().unwrap()[0]["text"], "dyn-done");
        assert_eq!(tools[7].0, "wait");
        assert_eq!(tools[7].1, Some("wait-dyn-1"));
        assert_eq!(tools[8].0, "wait");
        assert_eq!(tools[8].1, Some("wait-dyn-2"));
        assert_eq!(tools[9].0, "bash");
        assert_eq!(tools[9].1, Some("exec-two-bg#0"));
        assert_eq!(tools[9].2.output.as_ref().unwrap()[0]["text"], "res-a");
        assert_eq!(tools[10].0, "bash");
        assert_eq!(tools[10].1, Some("exec-two-bg"));
        assert_eq!(tools[10].2.input.as_ref().unwrap()["cmd"], "cmd-b");
        assert_eq!(tools[10].2.status, ToolPartStatus::Completed);
        assert_eq!(tools[11].0, "bash");
        assert_eq!(tools[11].1, Some("exec-two-pwd"));
        assert_eq!(tools[11].2.output.as_ref().unwrap()[0]["text"], "/work-two");
        assert_eq!(tools[12].0, "wait");
        assert_eq!(tools[12].1, Some("wait-two-1"));
        assert_eq!(tools[13].0, "bash");
        assert_eq!(tools[13].1, Some("exec-empty-stdout"));
        assert_eq!(tools[13].2.status, ToolPartStatus::Completed);
        assert_eq!(tools[13].2.output, Some(Value::Null));
        assert_eq!(tools[14].0, "wait");
        assert_eq!(tools[14].1, Some("wait-empty-stdout"));
        assert_eq!(tools[15].0, "bash");
        assert_eq!(tools[15].1, Some("exec-running-pid"));
        assert_eq!(
            tools[15].2.output.as_ref().unwrap()[0]["text"],
            "watch-done"
        );
        assert_eq!(tools[16].0, "bash");
        assert_eq!(tools[16].1, Some("exec-concurrent-pwd"));
        assert_eq!(tools[16].2.output.as_ref().unwrap()[0]["text"], "/work2");
        assert_eq!(tools[17].0, "wait");
        assert_eq!(tools[17].1, Some("wait-running-pid"));
        assert_eq!(tools[18].0, "bash");
        assert_eq!(tools[18].1, Some("exec-bound-dyn"));
        assert_eq!(tools[18].2.input.as_ref().unwrap()["cmd"], "dyn-a");
        assert_eq!(
            tools[18].2.output.as_ref().unwrap()[0]["text"],
            "dyn-a-done"
        );
        assert_eq!(tools[19].0, "bash");
        assert_eq!(tools[19].1, Some("exec-opaque-pwd-done"));
        assert_eq!(tools[19].2.input.as_ref().unwrap()["cmd"], "pwd");
        assert_eq!(
            tools[19].2.output.as_ref().unwrap()[0]["text"],
            "/opaque-work"
        );
        assert_eq!(tools[20].0, "wait");
        assert_eq!(tools[20].1, Some("wait-bound-dyn"));
        assert_eq!(tools[21].0, "bash");
        assert_eq!(tools[21].1, Some("exec-rev-two#0"));
        assert_eq!(tools[21].2.input.as_ref().unwrap()["cmd"], "rev-a");
        assert_eq!(tools[21].2.output.as_ref().unwrap()[0]["text"], "out-rev-a");
        assert_eq!(tools[22].0, "bash");
        assert_eq!(tools[22].1, Some("exec-rev-two"));
        assert_eq!(tools[22].2.input.as_ref().unwrap()["cmd"], "rev-b");
        assert_eq!(tools[22].2.output.as_ref().unwrap()[0]["text"], "out-rev-b");
        assert_eq!(tools[23].0, "bash");
        assert_eq!(tools[23].1, Some("exec-rev-pwd"));
        assert_eq!(tools[23].2.input.as_ref().unwrap()["cmd"], "pwd");
        assert_eq!(tools[23].2.output.as_ref().unwrap()[0]["text"], "/work-rev");
        assert_eq!(tools[24].0, "bash");
        assert_eq!(tools[24].1, Some("exec-one-pid#0"));
        assert_eq!(tools[24].2.input.as_ref().unwrap()["cmd"], "only-a");
        assert_eq!(
            tools[24].2.output.as_ref().unwrap()[0]["text"],
            "out-only-a"
        );
        assert_eq!(tools[25].0, "bash");
        assert_eq!(tools[25].1, Some("exec-one-pid"));
        assert_eq!(tools[25].2.input.as_ref().unwrap()["cmd"], "only-b");
        assert_eq!(
            tools[25].2.output.as_ref().unwrap()[0]["text"],
            "out-only-b"
        );
        assert_eq!(tools[26].0, "bash");
        assert_eq!(tools[26].1, Some("exec-only-pwd"));
        assert_eq!(tools[26].2.input.as_ref().unwrap()["cmd"], "pwd");
        assert_eq!(
            tools[26].2.output.as_ref().unwrap()[0]["text"],
            "/work-only"
        );
    }

    #[test]
    fn image_view_completion_preserves_path_and_later_image_output() {
        let messages = parse(vec![
            json!({"type":"response_item","timestamp":2000,"payload":{
                "type":"custom_tool_call","name":"exec","call_id":"exec-img",
                "input":"image((await tools.view_image({ path: \"/work/shot.png\" })));"
            }}),
            json!({"type":"event_msg","timestamp":2001,"payload":{"type":"item_completed","item":{
                "type":"ImageView","id":"exec-iv-1","path":"file:///work/shot.png"
            }}}),
            json!({"type":"response_item","timestamp":2002,"payload":{
                "type":"custom_tool_call_output","call_id":"exec-img",
                "output":[{"type":"input_image","image_url":"data:image/png;base64,iVBORw0KGgo="}]
            }}),
            // Opaque helper exec (cannot statically decode tools.view_image) replaces placeholder in-place.
            json!({"type":"response_item","timestamp":2100,"payload":{
                "type":"custom_tool_call","name":"exec","call_id":"exec-img-opaque",
                "input":"await eval(load('inspect'))('/work/shot2.png');"
            }}),
            json!({"type":"event_msg","timestamp":2101,"payload":{"type":"item_completed","item":{
                "type":"ImageView","id":"exec-iv-2","path":"file:///work/shot2.png"
            }}}),
            json!({"type":"response_item","timestamp":2102,"payload":{
                "type":"custom_tool_call_output","call_id":"exec-img-opaque",
                "output":[{"type":"input_image","image_url":"data:image/png;base64,AAABBB=="}]
            }}),
            // Opaque helper exec running asynchronously: ImageView replaces placeholder while cell is running,
            // then `wait` delivers the image output.
            json!({"type":"response_item","timestamp":2200,"payload":{
                "type":"custom_tool_call","name":"exec","call_id":"exec-img-async",
                "input":"await eval(load('inspect'))('/work/shot3.png');"
            }}),
            json!({"type":"response_item","timestamp":2201,"payload":{
                "type":"custom_tool_call_output","call_id":"exec-img-async",
                "output":"Script running with cell ID 42\nWall time 0.1 seconds\nOutput:\n"
            }}),
            json!({"type":"event_msg","timestamp":2202,"payload":{"type":"item_completed","item":{
                "type":"ImageView","id":"exec-iv-3","path":"file:///work/shot3.png"
            }}}),
            json!({"type":"response_item","timestamp":2203,"payload":{
                "type":"function_call","name":"wait","call_id":"wait-img","arguments":"{\"cell_id\":\"42\"}"
            }}),
            json!({"type":"response_item","timestamp":2204,"payload":{
                "type":"function_call_output","call_id":"wait-img",
                "output":[{"type":"input_image","image_url":"data:image/png;base64,CCCDDD=="}]
            }}),
            // Decoded async tools.view_image: running cell output is stored before ImageView arrives,
            // then `wait` delivers the image output.
            json!({"type":"response_item","timestamp":2300,"payload":{
                "type":"custom_tool_call","name":"exec","call_id":"exec-img-async-decoded",
                "input":"image((await tools.view_image({ path: \"/work/shot4.png\" })));"
            }}),
            json!({"type":"response_item","timestamp":2301,"payload":{
                "type":"custom_tool_call_output","call_id":"exec-img-async-decoded",
                "output":"Script running with cell ID 43\nWall time 0.1 seconds\nOutput:\n"
            }}),
            json!({"type":"event_msg","timestamp":2302,"payload":{"type":"item_completed","item":{
                "type":"ImageView","id":"exec-iv-4","path":"file:///work/shot4.png"
            }}}),
            json!({"type":"response_item","timestamp":2303,"payload":{
                "type":"function_call","name":"wait","call_id":"wait-img-decoded","arguments":"{\"cell_id\":\"43\"}"
            }}),
            json!({"type":"response_item","timestamp":2304,"payload":{
                "type":"function_call_output","call_id":"wait-img-decoded",
                "output":[{"type":"input_image","image_url":"data:image/png;base64,EEEFFF=="}]
            }}),
            // Decoded async tools.view_image that already emitted an image before yielding;
            // later `wait` text output must not overwrite the image.
            json!({"type":"response_item","timestamp":2400,"payload":{
                "type":"custom_tool_call","name":"exec","call_id":"exec-img-yield-decoded",
                "input":"image(await tools.view_image({ path: \"/work/shot5.png\" })); await yield_control(); text(\"done\");"
            }}),
            json!({"type":"event_msg","timestamp":2401,"payload":{"type":"item_completed","item":{
                "type":"ImageView","id":"exec-iv-5","path":"file:///work/shot5.png"
            }}}),
            json!({"type":"response_item","timestamp":2402,"payload":{
                "type":"custom_tool_call_output","call_id":"exec-img-yield-decoded",
                "output":[
                    {"type":"input_text","text":"Script running with cell ID 44\nWall time 0.1 seconds\nOutput:\n"},
                    {"type":"input_image","image_url":"data:image/png;base64,GGGHHH=="}
                ]
            }}),
            json!({"type":"response_item","timestamp":2403,"payload":{
                "type":"function_call","name":"wait","call_id":"wait-img-yield-decoded","arguments":"{\"cell_id\":\"44\"}"
            }}),
            json!({"type":"response_item","timestamp":2404,"payload":{
                "type":"function_call_output","call_id":"wait-img-yield-decoded",
                "output":"Script completed\nWall time 0.1 seconds\nOutput:\ndone"
            }}),
            // Opaque async exec that emits an image before yielding; later `wait` text must not overwrite it.
            json!({"type":"response_item","timestamp":2500,"payload":{
                "type":"custom_tool_call","name":"exec","call_id":"exec-img-yield-opaque",
                "input":"await eval(load('view_and_yield'))('/work/shot6.png');"
            }}),
            json!({"type":"event_msg","timestamp":2501,"payload":{"type":"item_completed","item":{
                "type":"ImageView","id":"exec-iv-6","path":"file:///work/shot6.png"
            }}}),
            json!({"type":"response_item","timestamp":2502,"payload":{
                "type":"custom_tool_call_output","call_id":"exec-img-yield-opaque",
                "output":[
                    {"type":"input_text","text":"Script running with cell ID 45\nWall time 0.1 seconds\nOutput:\n"},
                    {"type":"input_image","image_url":"data:image/png;base64,IIIJJJ=="}
                ]
            }}),
            json!({"type":"response_item","timestamp":2503,"payload":{
                "type":"function_call","name":"wait","call_id":"wait-img-yield-opaque","arguments":"{\"cell_id\":\"45\"}"
            }}),
            json!({"type":"response_item","timestamp":2504,"payload":{
                "type":"function_call_output","call_id":"wait-img-yield-opaque",
                "output":"Script completed\nWall time 0.1 seconds\nOutput:\ndone"
            }}),
        ]);

        let tools: Vec<(&str, &ToolState)> = messages
            .iter()
            .flat_map(|m| &m.parts)
            .filter_map(|p| match p {
                MessagePart::Tool { tool, state, .. } if tool == "view_image" => {
                    Some((tool.as_str(), state.as_ref()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(tools.len(), 6);
        for (index, (expected_path, expected_data)) in [
            ("/work/shot.png", "iVBORw0KGgo="),
            ("/work/shot2.png", "AAABBB=="),
            ("/work/shot3.png", "CCCDDD=="),
            ("/work/shot4.png", "EEEFFF=="),
            ("/work/shot5.png", "GGGHHH=="),
            ("/work/shot6.png", "IIIJJJ=="),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(tools[index].0, "view_image");
            assert_eq!(tools[index].1.status, ToolPartStatus::Completed);
            assert_eq!(tools[index].1.input, Some(json!({"path": expected_path})));
            let output = tools[index].1.output.as_ref().unwrap().as_array().unwrap();
            let images: Vec<&Value> = output
                .iter()
                .filter(|item| item["type"] == "image")
                .collect();
            assert_eq!(images.len(), 1);
            assert_eq!(images[0]["mime_type"], "image/png");
            assert_eq!(images[0]["data"], expected_data);
        }
    }

    #[test]
    fn subagent_and_collab_items_enrich_function_calls_without_duplicating() {
        let messages = parse(vec![
            json!({"type":"response_item","timestamp":2000,"payload":{
                "type":"function_call","name":"spawn_agent","namespace":"agents","call_id":"call-spawn",
                "arguments":"{\"task_name\":\"check_packs\"}"
            }}),
            json!({"type":"event_msg","timestamp":2001,"payload":{"type":"item_completed","item":{
                "type":"SubAgentActivity","id":"call-spawn","kind":"started",
                "agent_thread_id":"01a26a0d-0000-7000-8000-000000000001","agent_path":"/root/check_packs",
                "model":"gpt-6.3-astra","reasoning_effort":"high"
            }}}),
            json!({"type":"response_item","timestamp":2002,"payload":{
                "type":"function_call_output","call_id":"call-spawn",
                "output":"{\"task_name\":\"/root/check_packs\",\"nickname\":\"Carson\"}"
            }}),
            json!({"type":"response_item","timestamp":2100,"payload":{
                "type":"function_call","name":"wait_agent","namespace":"agents","call_id":"call-wait",
                "arguments":"{\"timeout_ms\":18000}"
            }}),
            json!({"type":"event_msg","timestamp":2101,"payload":{"type":"item_completed","item":{
                "type":"CollabAgentToolCall","id":"call-wait","tool":"wait","status":"completed",
                "sender_thread_id":"parent","receiver_thread_ids":[],"receiver_agents":[],"agents_states":{}
            }}}),
            json!({"type":"response_item","timestamp":2102,"payload":{
                "type":"function_call_output","call_id":"call-wait",
                "output":"{\"message\":\"Wait completed.\",\"timed_out\":false}"
            }}),
            json!({"type":"event_msg","timestamp":2200,"payload":{"type":"item_completed","item":{
                "type":"SubAgentActivity","id":"subagent-completed-1","kind":"completed",
                "agent_thread_id":"01a26a0d-0000-7000-8000-000000000001","agent_path":"/root/check_packs"
            }}}),
        ]);

        let tools: Vec<(&str, &ToolState)> = messages
            .iter()
            .flat_map(|m| &m.parts)
            .filter_map(|p| match p {
                MessagePart::Tool { tool, state, .. } => Some((tool.as_str(), state.as_ref())),
                _ => None,
            })
            .collect();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].0, "subagent");
        assert_eq!(tools[0].1.status, ToolPartStatus::Completed);
        assert_eq!(
            tools[0].1.metadata.as_ref().unwrap()["agent_thread_id"],
            "01a26a0d-0000-7000-8000-000000000001"
        );
        assert!(
            tools[0].1.output.as_ref().unwrap()[0]["text"]
                .as_str()
                .unwrap()
                .contains("Carson")
        );
        assert_eq!(tools[1].0, "agents.wait_agent");
        assert_eq!(tools[1].1.status, ToolPartStatus::Completed);
        assert!(
            tools[1].1.output.as_ref().unwrap()[0]["text"]
                .as_str()
                .unwrap()
                .contains("Wait completed.")
        );
    }
}
