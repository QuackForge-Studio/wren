use crate::protocol::{JsonRpcRequest, JsonRpcResponse, MCP_PROTOCOL_VERSION};
use crate::session::McpSession;
use crate::tools::{dispatch_tool, tool_definitions};
use serde_json::{Value, json};
use std::io::{self, BufRead, BufReader, Read, Write};

pub fn handle_request(session: &mut McpSession, req: JsonRpcRequest) -> Option<JsonRpcResponse> {
    let id = match req.id {
        Some(id) => id,
        None => {
            // Notification (no response expected)
            return None;
        }
    };

    match req.method.as_str() {
        "initialize" => Some(JsonRpcResponse::ok(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false }
                },
                "serverInfo": {
                    "name": "wren-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        )),
        "ping" => Some(JsonRpcResponse::ok(id, json!({}))),
        "tools/list" => Some(JsonRpcResponse::ok(
            id,
            json!({ "tools": tool_definitions() }),
        )),
        "tools/call" => {
            let params = req.params.unwrap_or(Value::Null);
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(JsonRpcResponse::err(id, -32602, "missing tool 'name'"));
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let res = dispatch_tool(session, name, args);
            Some(JsonRpcResponse::ok(id, res))
        }
        "resources/list" => Some(JsonRpcResponse::ok(
            id,
            json!({
                "resources": [
                    {
                        "uri": "wren://world/summary",
                        "name": "Active Wren World Summary",
                        "mimeType": "application/json"
                    },
                    {
                        "uri": "wren://schemas/components",
                        "name": "Wren Component JSON Schemas",
                        "mimeType": "application/json"
                    }
                ]
            }),
        )),
        "resources/read" => {
            let uri = req
                .params
                .as_ref()
                .and_then(|p| p.get("uri"))
                .and_then(Value::as_str)
                .unwrap_or("");
            match uri {
                "wren://world/summary" => {
                    let body = json!({
                        "scene": session.active_scene_name,
                        "tick": session.world.tick,
                        "entity_count": session.world.entity_count(),
                        "state_hash": session.world.state_hash(),
                        "globals": session.world.globals,
                    });
                    Some(JsonRpcResponse::ok(
                        id,
                        json!({
                            "contents": [{
                                "uri": uri,
                                "mimeType": "application/json",
                                "text": serde_json::to_string_pretty(&body).unwrap_or_default()
                            }]
                        }),
                    ))
                }
                "wren://schemas/components" => Some(JsonRpcResponse::ok(
                    id,
                    json!({
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": serde_json::to_string_pretty(&session.registry.all_schemas_json()).unwrap_or_default()
                        }]
                    }),
                )),
                _ => Some(JsonRpcResponse::err(
                    id,
                    -32602,
                    format!("unknown resource '{uri}'"),
                )),
            }
        }
        other => Some(JsonRpcResponse::err(
            id,
            -32601,
            format!("method '{other}' not found"),
        )),
    }
}

/// Runs the newline-delimited JSON-RPC 2.0 MCP loop on arbitrary `Read` + `Write` streams.
pub fn serve_reader_writer<R: Read, W: Write>(
    session: &mut McpSession,
    reader: R,
    mut writer: W,
) -> io::Result<()> {
    let mut buf = BufReader::new(reader);
    let mut line = String::new();

    loop {
        line.clear();
        let n = buf.read_line(&mut line)?;
        if n == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let resp = match serde_json::from_str::<JsonRpcRequest>(trimmed) {
            Ok(req) => handle_request(session, req),
            Err(err) => Some(JsonRpcResponse::err(
                Value::Null,
                -32700,
                format!("parse error: {err}"),
            )),
        };

        if let Some(r) = resp {
            let serialized = serde_json::to_string(&r).unwrap_or_default();
            writeln!(writer, "{serialized}")?;
            writer.flush()?;
        }
    }
    Ok(())
}

/// Runs the MCP server over process stdin/stdout (logs go exclusively to stderr).
pub fn serve_stdio(session: &mut McpSession) -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    serve_reader_writer(session, stdin.lock(), stdout.lock())
}
