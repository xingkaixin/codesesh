use crate::{logging, query};
use anyhow::Result;
use codesesh_core::{
    discovery::PathEnvironment,
    model::{SessionReference, local_source_node_id},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
const FALLBACK_PROTOCOL_VERSION: &str = "2024-11-05";

const JSONRPC_PARSE_ERROR: i64 = -32700;
const JSONRPC_INVALID_REQUEST: i64 = -32600;
const JSONRPC_METHOD_NOT_FOUND: i64 = -32601;
const JSONRPC_INVALID_PARAMS: i64 = -32602;

#[derive(Deserialize)]
struct JsonRpcRequest {
    jsonrpc: String,
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(Serialize)]
struct JsonRpcError {
    code: i64,
    message: String,
}

#[derive(Deserialize)]
struct ToolCallParams {
    name: String,
    #[serde(default)]
    arguments: Value,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListRecentSessionsArgs {
    agent: Option<String>,
    project: Option<String>,
    days: Option<u32>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchSessionsArgs {
    query: String,
    agent: Option<String>,
    project: Option<String>,
    tag: Option<String>,
    tool: Option<String>,
    file_kind: Option<String>,
    days: Option<u32>,
    from: Option<String>,
    to: Option<String>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GetSessionArgs {
    agent: String,
    session_id: String,
    source_node_id: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
    include_tools: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GetFileHistoryArgs {
    path: String,
    project: Option<String>,
    kind: Option<String>,
    limit: Option<usize>,
}

pub struct Server {
    environment: PathEnvironment,
    no_cache: bool,
}

impl Server {
    pub fn new(environment: PathEnvironment, no_cache: bool) -> Self {
        Self {
            environment,
            no_cache,
        }
    }

    pub fn serve_io<R: BufRead, W: Write>(&self, mut reader: R, mut writer: W) -> Result<()> {
        let mut line = String::new();
        loop {
            line.clear();
            let bytes = reader.read_line(&mut line)?;
            if bytes == 0 {
                break;
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(response) = self.handle_line(trimmed) {
                serde_json::to_writer(&mut writer, &response)?;
                writer.write_all(b"\n")?;
                writer.flush()?;
            }
        }
        Ok(())
    }

    fn handle_line(&self, line: &str) -> Option<JsonRpcResponse> {
        let raw: Value = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(error) => {
                return Some(error_response(
                    Value::Null,
                    JSONRPC_PARSE_ERROR,
                    format!("Parse error: {error}"),
                ));
            }
        };
        let valid_id = |id: &Value| id.is_string() || id.is_number() || id.is_null();
        let raw_id = raw
            .as_object()
            .and_then(|object| object.get("id"))
            .filter(|id| valid_id(id))
            .cloned()
            .unwrap_or(Value::Null);
        let request: JsonRpcRequest = match serde_json::from_value(raw) {
            Ok(request) => request,
            Err(error) => {
                return Some(error_response(
                    raw_id,
                    JSONRPC_INVALID_REQUEST,
                    format!("Invalid Request: {error}"),
                ));
            }
        };
        if let Some(ref id) = request.id
            && !valid_id(id)
        {
            return Some(error_response(
                Value::Null,
                JSONRPC_INVALID_REQUEST,
                "Invalid Request: id must be a string, number, or null".into(),
            ));
        }
        if request.jsonrpc != "2.0" {
            return Some(error_response(
                request.id.unwrap_or(Value::Null),
                JSONRPC_INVALID_REQUEST,
                "Invalid Request: jsonrpc must be \"2.0\"".into(),
            ));
        }
        let Some(id) = request.id else {
            // JSON-RPC 2.0 notifications do not produce responses.
            if let Some(logger) = logging::current() {
                logger.debug("mcp.notification", &json!({"method": request.method}));
            }
            return None;
        };
        Some(self.dispatch(id, &request.method, request.params))
    }

    fn dispatch(&self, id: Value, method: &str, params: Value) -> JsonRpcResponse {
        match method {
            "initialize" => ok_response(id, handle_initialize(&params)),
            "notifications/initialized" => ok_response(id, json!({})),
            "ping" => ok_response(id, json!({})),
            "tools/list" => ok_response(id, tools_list()),
            "tools/call" => self.handle_tools_call(id, params),
            _ => error_response(
                id,
                JSONRPC_METHOD_NOT_FOUND,
                format!("Method not found: {method}"),
            ),
        }
    }

    fn handle_tools_call(&self, id: Value, params: Value) -> JsonRpcResponse {
        let call: ToolCallParams = match serde_json::from_value(params) {
            Ok(call) => call,
            Err(error) => {
                return error_response(
                    id,
                    JSONRPC_INVALID_PARAMS,
                    format!("Invalid tools/call params: {error}"),
                );
            }
        };
        let arguments = match call.arguments {
            Value::Null => json!({}),
            other => other,
        };
        let result = match call.name.as_str() {
            "list_recent_sessions" => self.call_list_recent_sessions(arguments),
            "search_sessions" => self.call_search_sessions(arguments),
            "get_session" => self.call_get_session(arguments),
            "get_file_history" => self.call_get_file_history(arguments),
            unknown => {
                return error_response(
                    id,
                    JSONRPC_INVALID_PARAMS,
                    format!("Unknown tool: {unknown}"),
                );
            }
        };
        match result {
            Ok(payload) => ok_response(id, tool_ok(payload)),
            Err(error) => {
                if let Some(logger) = logging::current() {
                    logger.warn(
                        "mcp.tool.error",
                        &json!({"tool": call.name, "error": format!("{error:#}")}),
                    );
                }
                ok_response(id, tool_err(format!("{error:#}")))
            }
        }
    }

    fn call_list_recent_sessions(&self, arguments: Value) -> Result<Value> {
        let args: ListRecentSessionsArgs = serde_json::from_value(arguments)?;
        let limit = bounded_limit(
            args.limit,
            query::DEFAULT_SEARCH_LIMIT,
            query::MAX_SEARCH_LIMIT,
        )?;
        let (from, to) = query::resolve_time_window(args.days, None, None)?;
        let discovery_agents = discovery_agents_from_opt(args.agent.as_deref());
        let cache = query::open_query_cache(&self.environment, &discovery_agents, self.no_cache)?;
        let response = query::execute_search(
            &cache,
            &query::SearchQueryRequest {
                query: String::new(),
                agent: args.agent,
                project: args.project,
                cwd: None,
                tags: Vec::new(),
                tools: Vec::new(),
                file_kind: None,
                from,
                to,
                limit,
            },
        )?;
        Ok(serde_json::to_value(response)?)
    }

    fn call_search_sessions(&self, arguments: Value) -> Result<Value> {
        let args: SearchSessionsArgs = serde_json::from_value(arguments)?;
        let limit = bounded_limit(
            args.limit,
            query::DEFAULT_SEARCH_LIMIT,
            query::MAX_SEARCH_LIMIT,
        )?;
        let (from, to) =
            query::resolve_time_window(args.days, args.from.as_deref(), args.to.as_deref())?;
        let discovery_agents = discovery_agents_from_opt(args.agent.as_deref());
        let cache = query::open_query_cache(&self.environment, &discovery_agents, self.no_cache)?;
        let tags = args
            .tag
            .as_deref()
            .map(|value| {
                value
                    .split(',')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let tools = args
            .tool
            .as_deref()
            .map(|value| {
                value
                    .split(',')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let response = query::execute_search(
            &cache,
            &query::SearchQueryRequest {
                query: args.query,
                agent: args.agent,
                project: args.project,
                cwd: None,
                tags,
                tools,
                file_kind: args.file_kind,
                from,
                to,
                limit,
            },
        )?;
        Ok(serde_json::to_value(response)?)
    }

    fn call_get_session(&self, arguments: Value) -> Result<Value> {
        let args: GetSessionArgs = serde_json::from_value(arguments)?;
        let agent = args.agent.trim().to_ascii_lowercase();
        let session_id = args.session_id.trim().to_owned();
        anyhow::ensure!(!agent.is_empty(), "agent must not be empty");
        anyhow::ensure!(!session_id.is_empty(), "session_id must not be empty");
        let source_node_id = args
            .source_node_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(local_source_node_id);
        let limit = bounded_limit(
            args.limit,
            query::DEFAULT_MCP_SESSION_LIMIT,
            query::MAX_MCP_SESSION_LIMIT,
        )?;
        let reference = SessionReference {
            source_node_id,
            agent_name: agent,
            session_id,
        };
        let Some(view) = query::load_session_view(
            &self.environment,
            &query::SessionQueryRequest {
                reference: reference.clone(),
                offset: args.offset.unwrap_or(0),
                limit: Some(limit),
                role: None,
                include_tools: args.include_tools.unwrap_or(true),
            },
            self.no_cache,
        )?
        else {
            anyhow::bail!(
                "Session not found: {}",
                query::format_session_reference(&reference)
            );
        };
        Ok(serde_json::to_value(view)?)
    }

    fn call_get_file_history(&self, arguments: Value) -> Result<Value> {
        let args: GetFileHistoryArgs = serde_json::from_value(arguments)?;
        let limit = bounded_limit(
            args.limit,
            query::DEFAULT_FILE_HISTORY_LIMIT,
            query::MAX_FILE_HISTORY_LIMIT,
        )?;
        let cache = query::open_query_cache(&self.environment, &[], self.no_cache)?;
        let response = query::execute_file_history(
            &cache,
            &query::FileHistoryQueryRequest {
                path: args.path,
                project: args.project,
                kind: args.kind,
                limit,
            },
        )?;
        Ok(serde_json::to_value(response)?)
    }
}

pub async fn run(environment: PathEnvironment, no_cache: bool) -> Result<()> {
    let logger = logging::initialize()?;
    logger.info(
        "mcp.start",
        &json!({"version": env!("CARGO_PKG_VERSION"), "no_cache": no_cache}),
    );
    let server = Server::new(environment, no_cache);
    tokio::task::spawn_blocking(move || {
        let stdin = io::stdin();
        let stdout = io::stdout();
        server.serve_io(stdin.lock(), stdout.lock())
    })
    .await??;
    logger.info("mcp.stop", &json!({}));
    Ok(())
}

fn discovery_agents_from_opt(raw: Option<&str>) -> Vec<String> {
    raw.map(|value| {
        value
            .split(',')
            .map(|item| item.trim().to_ascii_lowercase())
            .filter(|item| !item.is_empty())
            .collect()
    })
    .unwrap_or_default()
}

fn bounded_limit(raw: Option<usize>, default: usize, max: usize) -> Result<usize> {
    let value = raw.unwrap_or(default);
    anyhow::ensure!(value > 0, "limit must be a positive integer");
    Ok(value.min(max))
}

fn ok_response(id: Value, result: Value) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(result),
        error: None,
    }
}

fn error_response(id: Value, code: i64, message: String) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: None,
        error: Some(JsonRpcError { code, message }),
    }
}

fn tool_ok(payload: Value) -> Value {
    let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string());
    json!({
        "content": [{ "type": "text", "text": text }]
    })
}

fn tool_err(message: String) -> Value {
    json!({
        "content": [{ "type": "text", "text": message }],
        "isError": true
    })
}

fn handle_initialize(params: &Value) -> Value {
    let requested = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .filter(|version| SUPPORTED_PROTOCOL_VERSIONS.contains(version))
        .unwrap_or(FALLBACK_PROTOCOL_VERSION);
    json!({
        "protocolVersion": requested,
        "capabilities": {
            "tools": {
                "listChanged": false
            }
        },
        "serverInfo": {
            "name": "codesesh",
            "version": env!("CARGO_PKG_VERSION")
        }
    })
}

fn read_only_annotations() -> Value {
    json!({
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true,
        "openWorldHint": false
    })
}

fn tools_list() -> Value {
    json!({
        "tools": [
            {
                "name": "list_recent_sessions",
                "description": "List recent local AI coding agent sessions from the read-only CodeSesh cache.",
                "annotations": read_only_annotations(),
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "agent": {
                            "type": "string",
                            "description": "Optional agent name filter (for example: codex, claudecode, opencode)."
                        },
                        "project": {
                            "type": "string",
                            "description": "Optional project name, identity key, or directory substring filter."
                        },
                        "days": {
                            "type": "integer",
                            "minimum": 0,
                            "description": "Optional lookback window in local calendar days (0 or omitted for all time)."
                        },
                        "limit": {
                            "type": "integer",
                            "minimum": 1,
                            "maximum": query::MAX_SEARCH_LIMIT,
                            "description": "Maximum number of sessions to return (default 20)."
                        }
                    }
                }
            },
            {
                "name": "search_sessions",
                "description": "Search local AI coding agent sessions with full-text, CJK, and CodeSesh filter support.",
                "annotations": read_only_annotations(),
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["query"],
                    "properties": {
                        "query": {
                            "type": "string",
                            "description": "Search query text (supports quoted phrases, OR, CJK substrings, and CodeSesh qualifiers)."
                        },
                        "agent": {
                            "type": "string",
                            "description": "Optional agent name filter."
                        },
                        "project": {
                            "type": "string",
                            "description": "Optional project name, identity key, or directory substring filter."
                        },
                        "tag": {
                            "type": "string",
                            "description": "Optional smart tag filter (bugfix, refactoring, feature-dev, testing, docs, git-ops, build-deploy, exploration, planning)."
                        },
                        "tool": {
                            "type": "string",
                            "description": "Optional tool name filter (for example: bash, apply_patch)."
                        },
                        "file_kind": {
                            "type": "string",
                            "enum": ["read", "edit", "write", "delete"],
                            "description": "Optional file activity kind filter."
                        },
                        "days": {
                            "type": "integer",
                            "minimum": 0,
                            "description": "Optional lookback window in local calendar days."
                        },
                        "from": {
                            "type": "string",
                            "description": "Optional inclusive start date (YYYY-MM-DD or RFC3339)."
                        },
                        "to": {
                            "type": "string",
                            "description": "Optional inclusive end date (YYYY-MM-DD or RFC3339)."
                        },
                        "limit": {
                            "type": "integer",
                            "minimum": 1,
                            "maximum": query::MAX_SEARCH_LIMIT,
                            "description": "Maximum number of results to return (default 20)."
                        }
                    }
                }
            },
            {
                "name": "get_session",
                "description": "Read metadata and paginated messages for a single session from the read-only CodeSesh cache.",
                "annotations": read_only_annotations(),
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["agent", "session_id"],
                    "properties": {
                        "agent": {
                            "type": "string",
                            "description": "Agent name (for example: codex, claudecode)."
                        },
                        "session_id": {
                            "type": "string",
                            "description": "Session identifier within the agent."
                        },
                        "source_node_id": {
                            "type": "string",
                            "description": "Optional source node ID (defaults to \"local\")."
                        },
                        "offset": {
                            "type": "integer",
                            "minimum": 0,
                            "description": "Number of messages to skip (default 0)."
                        },
                        "limit": {
                            "type": "integer",
                            "minimum": 1,
                            "maximum": query::MAX_MCP_SESSION_LIMIT,
                            "description": "Maximum number of messages to return (default 50)."
                        },
                        "include_tools": {
                            "type": "boolean",
                            "description": "Whether to include tool call parts in messages (default true)."
                        }
                    }
                }
            },
            {
                "name": "get_file_history",
                "description": "List sessions that read, edited, wrote, or deleted files matching a path.",
                "annotations": read_only_annotations(),
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["path"],
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "File path or path substring to look up."
                        },
                        "project": {
                            "type": "string",
                            "description": "Optional project name, identity key, or directory substring filter."
                        },
                        "kind": {
                            "type": "string",
                            "enum": ["read", "edit", "write", "delete"],
                            "description": "Optional file activity kind filter."
                        },
                        "limit": {
                            "type": "integer",
                            "minimum": 1,
                            "maximum": query::MAX_FILE_HISTORY_LIMIT,
                            "description": "Maximum number of file activity entries to return (default 20)."
                        }
                    }
                }
            }
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn test_env(home: &std::path::Path) -> PathEnvironment {
        PathEnvironment {
            home: home.to_owned(),
            cwd: home.to_owned(),
            platform: "darwin".into(),
            variables: Default::default(),
        }
    }

    #[test]
    fn handles_protocol_lifecycle_and_errors_without_extra_output() {
        let dir = tempfile::tempdir().unwrap();
        let server = Server::new(test_env(dir.path()), false);
        let input = [
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"unknown/method"}"#,
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"nope","arguments":{}}}"#,
            r#"not-json"#,
        ]
        .join("\n")
            + "\n";

        let mut output = Vec::new();
        server
            .serve_io(Cursor::new(input.as_bytes()), &mut output)
            .unwrap();

        let lines: Vec<Value> = String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        // Notification produces no output -> 6 responses total.
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[0]["id"], 1);
        assert_eq!(lines[0]["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(lines[0]["result"]["serverInfo"]["name"], "codesesh");

        assert_eq!(lines[1]["id"], 2);
        assert_eq!(lines[1]["result"], json!({}));

        assert_eq!(lines[2]["id"], 3);
        let tool_names: Vec<&str> = lines[2]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            tool_names,
            vec![
                "list_recent_sessions",
                "search_sessions",
                "get_session",
                "get_file_history",
            ]
        );

        assert_eq!(lines[3]["id"], 4);
        assert_eq!(lines[3]["error"]["code"], JSONRPC_METHOD_NOT_FOUND);

        assert_eq!(lines[4]["id"], 5);
        assert_eq!(lines[4]["error"]["code"], JSONRPC_INVALID_PARAMS);

        assert_eq!(lines[5]["id"], Value::Null);
        assert_eq!(lines[5]["error"]["code"], JSONRPC_PARSE_ERROR);
    }
}
