//! Minimal JSON-RPC 2.0 MCP (Model Context Protocol) stdio server.
//!
//! Run with `loomtrak-studio mcp [--file SONG.ltstudio | --new]`. Reads newline-delimited
//! JSON-RPC messages from stdin and writes pure JSON responses to stdout (any
//! diagnostic messages go to stderr).

use std::io::{self, BufRead, Write};

use crate::agent_api::{tool_definitions_for_profile, AgentSession, ToolProfile};
use crate::json::Json;

pub const PROTOCOL_VERSION: &str = "2024-11-05";

fn mcp_tool_result(res: Result<Json, String>) -> Json {
    match res {
        Ok(val) => {
            // Surface all-rejected non-dry-run atomic writes as MCP errors while
            // keeping the full structured `rejected[]` payload readable.
            let all_rejected = val.get("dry_run").and_then(Json::as_bool) == Some(false)
                && val.get("changed").and_then(Json::as_bool) == Some(false)
                && val.get("applied").and_then(Json::as_i64) == Some(0)
                && val
                    .get("rejected")
                    .and_then(Json::as_array)
                    .is_some_and(|r| !r.is_empty());
            Json::obj(vec![
                (
                    "content",
                    Json::Array(vec![Json::obj(vec![
                        ("type", Json::str("text")),
                        ("text", Json::str(val.to_json_string())),
                    ])]),
                ),
                ("isError", Json::Bool(all_rejected)),
            ])
        }
        Err(e) => Json::obj(vec![
            (
                "content",
                Json::Array(vec![Json::obj(vec![
                    ("type", Json::str("text")),
                    ("text", Json::str(e)),
                ])]),
            ),
            ("isError", Json::Bool(true)),
        ]),
    }
}

/// Handle one JSON-RPC message using the full tool catalog.
pub fn handle_message(session: &mut AgentSession, line: &str) -> Option<Json> {
    handle_message_with_profile(session, line, ToolProfile::Full)
}

/// Handle one JSON-RPC message and return an optional response payload
/// (`None` for notifications such as `notifications/initialized`).
pub fn handle_message_with_profile(
    session: &mut AgentSession,
    line: &str,
    profile: ToolProfile,
) -> Option<Json> {
    let req = match Json::parse(line) {
        Ok(v) => v,
        Err(e) => {
            return Some(jsonrpc_error(
                Json::Null,
                -32700,
                &format!("Parse error: {e}"),
            ));
        }
    };
    let id = req.get("id").cloned();
    let Some(method) = req.get("method").and_then(Json::as_str) else {
        return id.map(|id| jsonrpc_error(id, -32600, "Invalid Request: missing method"));
    };
    let params = req
        .get("params")
        .cloned()
        .unwrap_or_else(|| Json::obj(vec![]));

    // Notifications have no `id` and expect no response.
    let id = id?;

    let result: Result<Json, String> = match method {
        "initialize" => Ok(Json::obj(vec![
            ("protocolVersion", Json::str(PROTOCOL_VERSION)),
            (
                "capabilities",
                Json::obj(vec![("tools", Json::obj(vec![]))]),
            ),
            (
                "serverInfo",
                Json::obj(vec![
                    ("name", Json::str("loomtrak-studio")),
                    ("version", Json::str(env!("CARGO_PKG_VERSION"))),
                ]),
            ),
        ])),
        "ping" => Ok(Json::obj(vec![])),
        "tools/list" => Ok(Json::obj(vec![(
            "tools",
            tool_definitions_for_profile(profile),
        )])),
        "tools/call" => {
            let name = match params.get("name").and_then(Json::as_str) {
                Some(n) => n,
                None => {
                    return Some(jsonrpc_error(id, -32602, "tools/call missing tool 'name'"));
                }
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| Json::obj(vec![]));
            Ok(mcp_tool_result(session.call_tool(name, &args)))
        }
        _ => {
            return Some(jsonrpc_error(
                id,
                -32601,
                &format!("Method not found: {method}"),
            ))
        }
    };

    Some(match result {
        Ok(res) => Json::obj(vec![
            ("jsonrpc", Json::str("2.0")),
            ("id", id),
            ("result", res),
        ]),
        Err(msg) => jsonrpc_error(id, -32603, &msg),
    })
}

fn jsonrpc_error(id: Json, code: i64, message: &str) -> Json {
    Json::obj(vec![
        ("jsonrpc", Json::str("2.0")),
        ("id", id),
        (
            "error",
            Json::obj(vec![
                ("code", Json::int(code)),
                ("message", Json::str(message)),
            ]),
        ),
    ])
}

/// Run the blocking MCP server loop on stdin/stdout, forwarding calls to a
/// live running LoomTrak Studio GUI over loopback TCP.
pub fn run_stdio_live(client: crate::mcp_bridge::LiveMcpClient) -> Result<(), String> {
    run_stdio_live_with_profile(client, ToolProfile::Full)
}

/// Same as [`run_stdio_live`] with an explicit [`ToolProfile`].
pub fn run_stdio_live_with_profile(
    mut client: crate::mcp_bridge::LiveMcpClient,
    profile: ToolProfile,
) -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| format!("stdin read error: {e}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req = match Json::parse(trimmed) {
            Ok(v) => v,
            Err(e) => {
                writeln!(
                    out,
                    "{}",
                    jsonrpc_error(Json::Null, -32700, &format!("Parse error: {e}"))
                        .to_json_string()
                )
                .map_err(|e| format!("stdout write error: {e}"))?;
                out.flush()
                    .map_err(|e| format!("stdout flush error: {e}"))?;
                continue;
            }
        };
        let id = match req.get("id").cloned() {
            Some(i) => i,
            None => continue,
        };
        let method = req.get("method").and_then(Json::as_str).unwrap_or("");
        let params = req
            .get("params")
            .cloned()
            .unwrap_or_else(|| Json::obj(vec![]));
        let resp = match method {
            "initialize" => Json::obj(vec![
                ("jsonrpc", Json::str("2.0")),
                ("id", id),
                (
                    "result",
                    Json::obj(vec![
                        ("protocolVersion", Json::str(PROTOCOL_VERSION)),
                        (
                            "capabilities",
                            Json::obj(vec![("tools", Json::obj(vec![]))]),
                        ),
                        (
                            "serverInfo",
                            Json::obj(vec![
                                ("name", Json::str("loomtrak-studio-live")),
                                ("version", Json::str(env!("CARGO_PKG_VERSION"))),
                            ]),
                        ),
                    ]),
                ),
            ]),
            "ping" => Json::obj(vec![
                ("jsonrpc", Json::str("2.0")),
                ("id", id),
                ("result", Json::obj(vec![])),
            ]),
            "tools/list" => Json::obj(vec![
                ("jsonrpc", Json::str("2.0")),
                ("id", id),
                (
                    "result",
                    Json::obj(vec![("tools", tool_definitions_for_profile(profile))]),
                ),
            ]),
            "tools/call" => {
                let Some(name) = params.get("name").and_then(Json::as_str) else {
                    writeln!(
                        out,
                        "{}",
                        jsonrpc_error(id, -32602, "tools/call missing tool 'name'")
                            .to_json_string()
                    )
                    .map_err(|e| format!("stdout write error: {e}"))?;
                    out.flush()
                        .map_err(|e| format!("stdout flush error: {e}"))?;
                    continue;
                };
                let args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| Json::obj(vec![]));
                let result = mcp_tool_result(client.call("tools/call", Some(name), args));
                Json::obj(vec![
                    ("jsonrpc", Json::str("2.0")),
                    ("id", id),
                    ("result", result),
                ])
            }
            _ => jsonrpc_error(id, -32601, &format!("Method not found: {method}")),
        };
        writeln!(out, "{}", resp.to_json_string())
            .map_err(|e| format!("stdout write error: {e}"))?;
        out.flush()
            .map_err(|e| format!("stdout flush error: {e}"))?;
    }
    Ok(())
}

/// Run the blocking MCP server loop on stdin/stdout using the full profile.
pub fn run_stdio(session: AgentSession) -> Result<(), String> {
    run_stdio_with_profile(session, ToolProfile::Full)
}

/// Run the blocking MCP server loop on stdin/stdout with an explicit [`ToolProfile`].
pub fn run_stdio_with_profile(
    mut session: AgentSession,
    profile: ToolProfile,
) -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| format!("stdin read error: {e}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(resp) = handle_message_with_profile(&mut session, trimmed, profile) {
            writeln!(out, "{}", resp.to_json_string())
                .map_err(|e| format!("stdout write error: {e}"))?;
            out.flush()
                .map_err(|e| format!("stdout flush error: {e}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_list_and_call_tools_over_jsonrpc() {
        let mut s = AgentSession::from_new_song(4);
        let init = handle_message(
            &mut s,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        )
        .unwrap();
        assert_eq!(
            init.get("result")
                .and_then(|r| r.get("serverInfo"))
                .and_then(|si| si.get("name"))
                .and_then(Json::as_str),
            Some("loomtrak-studio")
        );

        // Notifications produce no reply.
        assert!(handle_message(
            &mut s,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
        )
        .is_none());

        let list =
            handle_message(&mut s, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
        let tools = list
            .get("result")
            .and_then(|r| r.get("tools"))
            .and_then(Json::as_array)
            .unwrap();
        assert!(tools.len() >= 20);

        let call = handle_message(
            &mut s,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_song_summary","arguments":{}}}"#,
        )
        .unwrap();
        assert_eq!(
            call.get("result")
                .and_then(|r| r.get("isError"))
                .and_then(Json::as_bool),
            Some(false)
        );
    }

    #[test]
    fn core_profile_search_suggestions_and_rejection_is_error() {
        let mut s = AgentSession::from_new_song(4);
        let core_list = handle_message_with_profile(
            &mut s,
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
            ToolProfile::Core,
        )
        .unwrap();
        let core_tools = core_list
            .get("result")
            .and_then(|r| r.get("tools"))
            .and_then(Json::as_array)
            .unwrap();
        assert!(
            core_tools.len() <= 28,
            "core profile should be compact (got {})",
            core_tools.len()
        );
        for name in ["search_tools", "analyze_masking", "analyze_timbre"] {
            assert!(
                core_tools
                    .iter()
                    .any(|t| t.get("name").and_then(Json::as_str) == Some(name)),
                "expected {name} in Core profile"
            );
        }
        assert!(core_tools[0]
            .get("annotations")
            .and_then(|a| a.get("readOnlyHint"))
            .and_then(Json::as_bool)
            .is_some());

        // search_tools finds specialized tools not in the core list.
        let found = s
            .call_tool(
                "search_tools",
                &Json::parse(r#"{"query":"slice"}"#).unwrap(),
            )
            .unwrap();
        assert!(found
            .get("tools")
            .and_then(Json::as_array)
            .unwrap()
            .iter()
            .any(|t| t.get("name").and_then(Json::as_str) == Some("slice_sample")));

        // Unknown tool gives close suggestions.
        let err = s.call_tool("write_trak", &Json::obj(vec![])).err().unwrap();
        assert!(
            err.contains("Did you mean") && err.contains("write_track"),
            "unexpected error: {err}"
        );

        // MCP layer surfaces all-rejected non-dry-run writes as isError=true.
        let rej = handle_message(
            &mut s,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"set_pattern_notes","arguments":{"events":[{"row":999,"ch":0,"note":"C-4"}]}}}"#,
        )
        .unwrap();
        assert_eq!(
            rej.get("result")
                .and_then(|r| r.get("isError"))
                .and_then(Json::as_bool),
            Some(true)
        );
    }
}
