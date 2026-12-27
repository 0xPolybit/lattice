//! The `lattice mcp` server: a synchronous MCP over newline-delimited JSON-RPC 2.0 on stdio.
//! It exposes a closed tool registry, which cannot change project files, against the project in
//! the process working directory and returns only tool results or JSON-RPC errors on its output stream.

mod tools;
mod view;

use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use serde_json::{json, Map, Value};

use tools::ToolCallError;
use view::ProjectView;

/// The single MCP protocol version this server pins.
pub const PROTOCOL_VERSION: &str = "2024-11-05";
const SERVER_NAME: &str = "lattice";

/// Serves requests from `reader` and writes newline-delimited JSON-RPC responses to `writer`.
/// A notification without an `id` produces no response. End of input returns `Ok(())`.
pub fn serve<R: BufRead, W: Write + ?Sized>(reader: R, writer: &mut W) -> io::Result<()> {
    serve_with_mode(reader, writer, false, None)
}

pub(crate) fn serve_with_mode<R: BufRead, W: Write + ?Sized>(
    mut reader: R,
    writer: &mut W,
    read_only: bool,
    database: Option<PathBuf>,
) -> io::Result<()> {
    let view = ProjectView { database };
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if let Some(response) = handle_line(&line, &view, read_only) {
            serde_json::to_writer(&mut *writer, &response).map_err(io::Error::other)?;
            writer.write_all(b"\n")?;
            writer.flush()?;
        }
    }
}

fn handle_line(raw: &[u8], view: &ProjectView, read_only: bool) -> Option<Value> {
    let value: Value = match serde_json::from_slice(raw) {
        Ok(value) => value,
        Err(_) => return Some(error_response(Value::Null, -32700, "Parse error")),
    };
    let Some(object) = value.as_object() else {
        return Some(error_response(Value::Null, -32600, "Invalid Request"));
    };
    let Some(id_present) = object_id_present(object) else {
        return Some(error_response(Value::Null, -32600, "Invalid Request"));
    };
    let id = object.get("id").cloned().unwrap_or(Value::Null);
    if !id_present {
        return None;
    }
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(error_response(id, -32600, "Invalid Request"));
    }
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        return Some(error_response(id, -32600, "Invalid Request"));
    };
    let params = object.get("params");
    if matches!(
        params,
        Some(Value::String(_) | Value::Number(_) | Value::Bool(_))
    ) {
        return Some(error_response(
            id,
            -32602,
            "Invalid params: params must be an object",
        ));
    }
    Some(match dispatch(method, params, view, read_only) {
        Ok(result) => success_response(id, result),
        Err(DispatchError::MethodNotFound) => error_response(id, -32601, "Method not found"),
        Err(DispatchError::InvalidParams(message)) => {
            error_response(id, -32602, format!("Invalid params: {message}"))
        }
    })
}

fn object_id_present(object: &Map<String, Value>) -> Option<bool> {
    match object.get("id") {
        None => Some(false),
        Some(Value::String(_) | Value::Number(_) | Value::Null) => Some(true),
        Some(_) => None,
    }
}

enum DispatchError {
    InvalidParams(String),
    MethodNotFound,
}

fn dispatch(
    method: &str,
    params: Option<&Value>,
    view: &ProjectView,
    read_only: bool,
) -> Result<Value, DispatchError> {
    match method {
        "initialize" => {
            let _ = object_params(params)?;
            Ok(json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {
                        "listChanged": false
                    }
                },
                "serverInfo": {
                    "name": SERVER_NAME,
                    "version": env!("CARGO_PKG_VERSION")
                }
            }))
        }
        "ping" => {
            if has_arguments(params)? {
                return Err(DispatchError::InvalidParams(
                    "ping takes no parameters".to_string(),
                ));
            }
            Ok(json!({}))
        }
        "tools/list" => {
            if has_arguments(params)? {
                return Err(DispatchError::InvalidParams(
                    "tools/list takes no parameters; pagination is not supported".to_string(),
                ));
            }
            let mut tools = tools::list();
            if read_only {
                tools.retain(|tool| tool["name"] != "propose_changes");
            }
            Ok(json!({ "tools": tools }))
        }
        "tools/call" => call_tool(params, view, read_only),
        _ => Err(DispatchError::MethodNotFound),
    }
}

fn object_params(params: Option<&Value>) -> Result<Option<&Map<String, Value>>, DispatchError> {
    match params {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(object)) => Ok(Some(object)),
        Some(_) => Err(DispatchError::InvalidParams(
            "params must be an object".to_string(),
        )),
    }
}

/// Whether there is a parameter besides `_meta`, which a client may add to any request.
fn has_arguments(params: Option<&Value>) -> Result<bool, DispatchError> {
    Ok(object_params(params)?.is_some_and(|object| object.keys().any(|key| key != "_meta")))
}

fn call_tool(
    params: Option<&Value>,
    view: &ProjectView,
    read_only: bool,
) -> Result<Value, DispatchError> {
    let Some(object) = object_params(params)? else {
        return Err(DispatchError::InvalidParams(
            "tools/call requires a params object with a tool name".to_string(),
        ));
    };
    let Some(name) = object.get("name").and_then(Value::as_str) else {
        return Err(DispatchError::InvalidParams(
            "tools/call requires a string name".to_string(),
        ));
    };
    if let Some(key) = object
        .keys()
        .find(|key| !matches!(key.as_str(), "name" | "arguments" | "_meta"))
    {
        return Err(DispatchError::InvalidParams(format!(
            "unknown tools/call parameter '{key}'"
        )));
    }
    let arguments = match object.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(Value::Object(_)) => object
            .get("arguments")
            .cloned()
            .expect("arguments object was checked"),
        Some(_) => {
            return Err(DispatchError::InvalidParams(
                "tools/call arguments must be an object".to_string(),
            ))
        }
    };
    if read_only && name == "propose_changes" {
        return Err(DispatchError::InvalidParams(
            "suggestions are disabled for this server".into(),
        ));
    }
    match tools::call(name, view, arguments) {
        Ok(text) => Ok(json!({
            "content": [{"type": "text", "text": text}],
            "isError": false
        })),
        Err(ToolCallError::InvalidParams(message)) => Err(DispatchError::InvalidParams(message)),
        Err(ToolCallError::Execution(message)) => Ok(json!({
            "content": [{"type": "text", "text": message}],
            "isError": true
        })),
    }
}

fn success_response(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn error_response(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into()
        }
    })
}
