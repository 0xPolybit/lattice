//! Integration tests for the read-only MCP server over stdio.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{json, Value};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "lattice-mcp-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const SHOP_ONTOLOGY: &str = "name: shop
version: 0.1.0
namespace: https://example.org/shop#
description: A small shop.

enums:
  OrderStatus:
    values: [pending, paid]

classes:
  Customer:
    description: A buyer.
    attributes:
      name: {type: string}
      tier: {type: integer}
  Order:
    description: A purchase.
    attributes:
      status: {type: OrderStatus}
      placed_at: {type: datetime}
    relations:
      customer: {to: Customer}
";

const CUSTOMER_LOG: &str = concat!(
    r#"{"op":"put","class":"Customer","id":"c-1","attrs":{"name":"Ada Lovelace","tier":2},"at":"2026-11-28T09:00:00Z"}"#,
    "\n",
    r#"{"op":"put","class":"Customer","id":"c-2","attrs":{"name":"Grace Hopper","tier":3},"at":"2026-11-28T09:00:01Z"}"#,
    "\n",
);

const ORDER_LOG: &str = concat!(
    r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"pending","placed_at":"2026-11-28T09:00:02Z"},"at":"2026-11-28T09:00:02Z"}"#,
    "\n",
    r#"{"op":"link","class":"Order","id":"o-1","relation":"customer","to":"c-1","at":"2026-11-28T09:00:03Z"}"#,
    "\n",
    r#"{"op":"put","class":"Order","id":"o-2","attrs":{"status":"paid","placed_at":"2026-11-28T09:00:04Z"},"at":"2026-11-28T09:00:04Z"}"#,
    "\n",
    r#"{"op":"link","class":"Order","id":"o-2","relation":"customer","to":"c-2","at":"2026-11-28T09:00:05Z"}"#,
    "\n",
);

const INGEST_DOCUMENTS: &str = concat!(
    r#"{"id":"doc:policy-one","source":"one.md","text":"Customer has an email. Customer places Order.","metadata":{}}"#,
    "\n",
    r#"{"id":"doc:policy-two","source":"two.md","text":"Customer has an email. Order has a status.","metadata":{}}"#,
    "\n",
);

fn write_shop_project(root: &Path) {
    std::fs::create_dir_all(root).unwrap();
    std::fs::write(root.join("ontology.yaml"), SHOP_ONTOLOGY).unwrap();
    std::fs::create_dir_all(root.join("data")).unwrap();
    std::fs::write(root.join("data/customer.jsonl"), CUSTOMER_LOG).unwrap();
    std::fs::write(root.join("data/order.jsonl"), ORDER_LOG).unwrap();
    std::fs::create_dir_all(root.join(".lattice/ingest")).unwrap();
    std::fs::write(
        root.join(".lattice/ingest/documents.jsonl"),
        INGEST_DOCUMENTS,
    )
    .unwrap();
}

fn run_cli(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("lattice runs");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn run_mcp_raw(dir: &Path, input: &str, envs: &[(&str, &str)]) -> (i32, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lattice"));
    command
        .arg("mcp")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in envs {
        command.env(key, value);
    }
    let mut child = command.spawn().expect("lattice mcp starts");
    let mut input_pipe = child.stdin.take().expect("stdin is piped");
    input_pipe.write_all(input.as_bytes()).unwrap();
    drop(input_pipe);
    let output = child.wait_with_output().expect("lattice mcp exits");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn parse_responses(stdout: &str) -> Vec<Value> {
    stdout
        .lines()
        .map(|line| {
            assert!(
                line.starts_with('{'),
                "stdout carried a non-protocol line: {line:?}"
            );
            let value: Value = serde_json::from_str(line)
                .unwrap_or_else(|error| panic!("stdout line is not JSON ({error}): {line:?}"));
            assert_eq!(value["jsonrpc"], "2.0");
            assert!(value.get("id").is_some());
            value
        })
        .collect()
}

fn request(id: i64, method: &str, params: Value) -> Value {
    let mut message = json!({"jsonrpc": "2.0", "id": id, "method": method});
    if !params.is_null() {
        message["params"] = params;
    }
    message
}

fn notification(method: &str) -> Value {
    json!({"jsonrpc": "2.0", "method": method})
}

fn call_request(id: i64, name: &str, arguments: Value) -> Value {
    request(
        id,
        "tools/call",
        json!({"name": name, "arguments": arguments}),
    )
}

fn messages_input(messages: &[Value]) -> String {
    messages
        .iter()
        .map(|message| format!("{}\n", serde_json::to_string(message).unwrap()))
        .collect()
}

fn run_mcp_messages(dir: &Path, messages: &[Value]) -> Vec<Value> {
    let (code, stdout, stderr) = run_mcp_raw(dir, &messages_input(messages), &[]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stderr.is_empty(), "{stderr}");
    parse_responses(&stdout)
}

fn tool_text(response: &Value) -> (bool, String) {
    assert!(
        response.get("error").is_none(),
        "expected tool result, got error: {response}"
    );
    let result = &response["result"];
    let is_error = result["isError"]
        .as_bool()
        .unwrap_or_else(|| panic!("tool result has no isError: {response}"));
    let content = result["content"]
        .as_array()
        .unwrap_or_else(|| panic!("tool result has no content: {response}"));
    assert_eq!(content.len(), 1, "unexpected content: {response}");
    assert_eq!(content[0]["type"], "text");
    let text = content[0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("tool content has no text: {response}"))
        .to_string();
    (is_error, text)
}

fn run_tool(dir: &Path, name: &str, arguments: Value) -> (bool, String) {
    let responses = run_mcp_messages(dir, &[call_request(1, name, arguments)]);
    assert_eq!(responses.len(), 1);
    tool_text(&responses[0])
}

fn snapshot(root: &Path) -> BTreeMap<String, (bool, Vec<u8>)> {
    let mut entries = BTreeMap::new();
    visit_snapshot(root, root, &mut entries);
    entries
}

fn visit_snapshot(root: &Path, folder: &Path, entries: &mut BTreeMap<String, (bool, Vec<u8>)>) {
    let mut children: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap())
        .collect();
    children.sort_by_key(|entry| entry.file_name());
    for child in children {
        let path = child.path();
        let relative = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let metadata = std::fs::symlink_metadata(&path).unwrap();
        if metadata.is_dir() {
            entries.insert(relative, (true, Vec::new()));
            visit_snapshot(root, &path, entries);
        } else {
            entries.insert(relative, (false, std::fs::read(&path).unwrap()));
        }
    }
}

fn assert_unchanged_read_only(root: &Path, before: &BTreeMap<String, (bool, Vec<u8>)>) {
    let after = snapshot(root);
    assert_eq!(
        before, &after,
        "project files changed during read-only tools"
    );
    assert!(!root.join(".lattice/records.lock").exists());
    assert!(!root.join(".lattice/records-index.bin").exists());
    assert!(!root.join(".lattice/records-index.sqlite3").exists());
    assert!(!root.join(".lattice/cache").exists());
    assert!(!root.join("draft").exists());
    for path in after.keys() {
        assert!(!path.ends_with("records.lock"), "{path}");
        assert!(!path.contains("records-index"), "{path}");
        assert!(!path.starts_with("draft/") && path != "draft", "{path}");
    }
}

#[test]
fn protocol_handshake_lists_tools_and_reports_standard_errors() {
    let scratch = Scratch::new("protocol");
    let mut input = Vec::new();
    input.push(
        serde_json::to_string(&request(
            1,
            "initialize",
            json!({
                "protocolVersion": lattice_ontology::mcp::PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": {"name": "test-host", "version": "1.0"}
            }),
        ))
        .unwrap(),
    );
    input.push(serde_json::to_string(&notification("notifications/initialized")).unwrap());
    input.push(serde_json::to_string(&request(2, "ping", json!({}))).unwrap());
    input.push(serde_json::to_string(&request(3, "tools/list", json!({}))).unwrap());
    input.push(serde_json::to_string(&request(4, "resources/list", json!({}))).unwrap());
    input.push("not json".to_string());
    input.push(r#"{"jsonrpc":"2.0","id":5}"#.to_string());
    input.push(
        serde_json::to_string(&request(
            6,
            "tools/call",
            json!({"name": "no_such_tool", "arguments": {}}),
        ))
        .unwrap(),
    );
    input.push(
        serde_json::to_string(&call_request(7, "list_schema", json!({"path": "."}))).unwrap(),
    );
    input.push(
        serde_json::to_string(&request(
            8,
            "tools/call",
            json!({"name": "list_schema", "arguments": "not-an-object"}),
        ))
        .unwrap(),
    );
    input.push(
        serde_json::to_string(&request(9, "tools/list", json!({"cursor": "page-two"}))).unwrap(),
    );
    let raw_input = format!("{}\n", input.join("\n"));
    let (code, stdout, stderr) = run_mcp_raw(scratch.path(), &raw_input, &[]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stderr.is_empty(), "{stderr}");
    let responses = parse_responses(&stdout);
    assert_eq!(responses.len(), 10, "{responses:#?}");
    assert_eq!(
        responses
            .iter()
            .map(|response| response["id"].clone())
            .collect::<Vec<_>>(),
        vec![
            json!(1),
            json!(2),
            json!(3),
            json!(4),
            Value::Null,
            json!(5),
            json!(6),
            json!(7),
            json!(8),
            json!(9),
        ]
    );

    let initialized = &responses[0]["result"];
    assert_eq!(
        initialized["protocolVersion"],
        lattice_ontology::mcp::PROTOCOL_VERSION
    );
    assert_eq!(
        initialized["capabilities"],
        json!({"tools": {"listChanged": false}})
    );
    assert!(initialized["capabilities"].get("resources").is_none());
    assert!(initialized["capabilities"].get("prompts").is_none());
    assert_eq!(initialized["serverInfo"]["name"], "lattice");
    assert_eq!(responses[1]["result"], json!({}));
    let tools = responses[2]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 11);
    for tool in tools {
        assert!(tool["name"].is_string());
        assert!(tool["description"]
            .as_str()
            .is_some_and(|text| !text.is_empty()));
        assert_eq!(tool["inputSchema"]["type"], "object");
    }
    assert_eq!(responses[3]["error"]["code"], -32601);
    assert_eq!(responses[4]["error"]["code"], -32700);
    assert_eq!(responses[5]["error"]["code"], -32600);
    for response in &responses[6..] {
        assert_eq!(response["error"]["code"], -32602, "{response}");
    }

    // EOF exits cleanly with no output.
    let (code, stdout, stderr) = run_mcp_raw(scratch.path(), "", &[]);
    assert_eq!(code, 0);
    assert!(stdout.is_empty());
    assert!(stderr.is_empty());

    // Tests can inject their own reader and writer; notifications still get no response.
    let mut output = Vec::new();
    let input = format!(
        "{}\n{}\n",
        serde_json::to_string(&notification("notifications/initialized")).unwrap(),
        serde_json::to_string(&request(10, "ping", Value::Null)).unwrap()
    );
    lattice_ontology::mcp::serve(std::io::Cursor::new(input), &mut output).unwrap();
    let responses = parse_responses(&String::from_utf8(output).unwrap());
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["id"], 10);
    assert_eq!(responses[0]["result"], json!({}));

    // A line that is not valid UTF-8 is a parse error, and the next request is still served.
    let mut invalid = vec![0xff, 0xfe, b'\n'];
    invalid.extend_from_slice(
        format!(
            "{}\n",
            serde_json::to_string(&request(11, "ping", json!({}))).unwrap()
        )
        .as_bytes(),
    );
    let mut output = Vec::new();
    lattice_ontology::mcp::serve(std::io::Cursor::new(invalid), &mut output).unwrap();
    let responses = parse_responses(&String::from_utf8(output).unwrap());
    assert_eq!(responses.len(), 2);
    assert_eq!(responses[0]["id"], Value::Null);
    assert_eq!(responses[0]["error"]["code"], -32700);
    assert_eq!(responses[1]["id"], 11);
    assert_eq!(responses[1]["result"], json!({}));
}

#[test]
fn ping_and_tools_list_accept_the_meta_field() {
    let input: String = ["ping", "tools/list"]
        .iter()
        .map(|method| {
            let params = json!({"_meta": {"progressToken": 1}});
            format!(
                "{}\n",
                serde_json::to_string(&request(1, method, params)).unwrap()
            )
        })
        .collect();
    let mut output = Vec::new();
    lattice_ontology::mcp::serve(std::io::Cursor::new(input), &mut output).unwrap();
    let responses = parse_responses(&String::from_utf8(output).unwrap());
    assert!(
        responses.iter().all(|response| response["error"].is_null()),
        "{responses:#?}"
    );
}

#[test]
fn tools_list_is_the_exact_allowlist() {
    let input = format!(
        "{}\n",
        serde_json::to_string(&request(1, "tools/list", json!({}))).unwrap()
    );
    let mut output = Vec::new();
    lattice_ontology::mcp::serve(std::io::Cursor::new(input), &mut output).unwrap();
    let responses = parse_responses(&String::from_utf8(output).unwrap());
    assert_eq!(responses.len(), 1);
    let tools = responses[0]["result"]["tools"].as_array().unwrap();
    let names: Vec<_> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "list_schema",
            "find_terms",
            "show_schema",
            "check_schema",
            "query_records",
            "find_duplicates",
            "export_schema",
            "draft_proposals",
            "run_questions",
            "read_questions",
            "propose_changes"
        ]
    );
    for tool in tools {
        let schema = tool["inputSchema"]
            .as_object()
            .unwrap_or_else(|| panic!("schema is not an object: {tool}"));
        assert_eq!(schema["type"], "object", "{tool}");
        assert_eq!(schema["additionalProperties"], false, "{tool}");
        assert!(schema["properties"].is_object(), "{tool}");
    }
    let export = &tools[6]["inputSchema"];
    assert_eq!(
        export["properties"]["format"]["enum"],
        json!([
            "owl",
            "shacl",
            "jsonschema",
            "python",
            "typescript",
            "markdown",
            "linkml",
            "ossie"
        ])
    );
    let query = &tools[4]["inputSchema"];
    assert_eq!(query["required"], json!(["class"]));
    let draft = &tools[7]["inputSchema"];
    assert_eq!(draft["properties"]["min_support"]["minimum"], 1);
}

#[test]
fn every_tool_runs_without_changing_the_project_snapshot() {
    let scratch = Scratch::new("all-tools");
    write_shop_project(scratch.path());
    let expected_show = run_cli(scratch.path(), &["show"]);
    assert_eq!(expected_show.0, 0, "{}", expected_show.2);
    let expected_show_order = run_cli(scratch.path(), &["show", "Order"]);
    assert_eq!(expected_show_order.0, 0, "{}", expected_show_order.2);
    let formats = [
        "owl",
        "shacl",
        "jsonschema",
        "python",
        "typescript",
        "markdown",
        "linkml",
        "ossie",
    ];
    let mut expected_exports = BTreeMap::new();
    for format in formats {
        let (code, stdout, stderr) = run_cli(scratch.path(), &["export", format]);
        assert_eq!(code, 0, "{format}: {stderr}");
        expected_exports.insert(format, stdout);
    }
    let before = snapshot(scratch.path());

    let mut messages = vec![
        request(
            1,
            "initialize",
            json!({
                "protocolVersion": lattice_ontology::mcp::PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": {"name": "test-host", "version": "1.0"}
            }),
        ),
        notification("notifications/initialized"),
        call_request(2, "list_schema", json!({})),
        call_request(3, "show_schema", json!({})),
        call_request(4, "show_schema", json!({"class": "Order"})),
        call_request(5, "check_schema", json!({})),
        call_request(
            6,
            "query_records",
            json!({
                "class": "Order",
                "filters": ["status=pending"],
                "follow": ["customer"]
            }),
        ),
    ];
    for (offset, format) in formats.iter().enumerate() {
        messages.push(call_request(
            7 + offset as i64,
            "export_schema",
            json!({"format": format}),
        ));
    }
    messages.push(call_request(20, "draft_proposals", json!({})));
    for (offset, arguments) in [
        json!({"accept": true}),
        json!({"provider": "openai-compatible"}),
        json!({"consent": true}),
        json!({"model": "test-model"}),
        json!({"base_url": "https://models.example.invalid/v1"}),
        json!({"output": "draft"}),
        json!({"path": "."}),
    ]
    .into_iter()
    .enumerate()
    {
        messages.push(call_request(
            30 + offset as i64,
            "draft_proposals",
            arguments,
        ));
    }
    messages.push(call_request(
        40,
        "list_schema",
        json!({"path": "/tmp/other"}),
    ));

    let responses = run_mcp_messages(scratch.path(), &messages);
    // One response for initialize plus every tools/call; notifications/initialized is silent.
    assert_eq!(responses.len(), messages.len() - 1, "{responses:#?}");
    let initialized = &responses[0]["result"];
    assert_eq!(
        initialized["capabilities"],
        json!({"tools": {"listChanged": false}})
    );

    let (is_error, text) = tool_text(&responses[1]);
    assert!(!is_error, "{text}");
    let listing: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        listing,
        json!({
            "classes": ["Customer", "Order"],
            "enums": ["OrderStatus"]
        })
    );

    let (is_error, text) = tool_text(&responses[2]);
    assert!(!is_error, "{text}");
    assert_eq!(text, expected_show.1);

    let (is_error, text) = tool_text(&responses[3]);
    assert!(!is_error, "{text}");
    assert_eq!(text, expected_show_order.1);

    let (is_error, text) = tool_text(&responses[4]);
    assert!(!is_error, "{text}");
    let checked: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(checked["valid"], true);
    assert_eq!(checked["errors"], 0);
    assert_eq!(checked["warnings"], 0);
    assert_eq!(checked["hints"], 0);
    assert_eq!(checked["summary"], "0 errors, 0 warnings, 0 hints");
    assert_eq!(checked["findings"], "");

    let (is_error, text) = tool_text(&responses[5]);
    assert!(!is_error, "{text}");
    let records: Value = serde_json::from_str(&text).unwrap();
    let records = records.as_array().unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["id"], "o-1");
    assert_eq!(records[0]["followed"]["customer"][0]["id"], "c-1");

    for (offset, format) in formats.iter().enumerate() {
        let (is_error, text) = tool_text(&responses[6 + offset]);
        assert!(!is_error, "{format}: {text}");
        assert_eq!(&text, expected_exports.get(format).unwrap());
    }

    let (is_error, text) = tool_text(&responses[6 + formats.len()]);
    assert!(!is_error, "{text}");
    let proposals: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(proposals["provider"], "heuristic");
    assert_eq!(proposals["prompt_version"], "heuristic-v2");
    assert_eq!(proposals["documents"], 2);
    assert_eq!(proposals["min_support"], 1);
    assert_eq!(proposals["counts"]["classes"], 2);
    assert_eq!(proposals["counts"]["attributes"], 2);
    assert_eq!(proposals["counts"]["relations"], 1);
    assert_eq!(proposals["counts"]["rejected"], 0);
    assert!(proposals["ontology_yaml"].as_str().is_some());
    let list = proposals["proposals"].as_array().unwrap();
    assert_eq!(list.len(), 5, "{list:#?}");
    let documents: Vec<Value> = INGEST_DOCUMENTS
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    for proposal in list {
        let evidence = proposal["evidence"].as_array().unwrap();
        assert!(!evidence.is_empty(), "{proposal}");
        for item in evidence {
            let document = documents
                .iter()
                .find(|document| document["id"] == item["document_id"])
                .expect("evidence names an ingested document");
            assert_eq!(item["source"], document["source"]);
            assert!(item["quote"]
                .as_str()
                .is_some_and(|quote| document["text"].as_str().unwrap().contains(quote)));
            assert!(item["line"].as_u64().is_some_and(|line| line >= 1));
        }
    }

    for response in &responses[7 + formats.len()..] {
        assert_eq!(response["error"]["code"], -32602, "{response}");
    }

    assert_unchanged_read_only(scratch.path(), &before);
}

#[test]
fn mcp_sources_cannot_reach_write_model_review_or_lock_apis() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tools =
        std::fs::read_to_string(root.join("src/mcp/tools.rs")).expect("tools.rs is readable");
    let forbidden_in_tools = [
        "std::fs",
        "std::process",
        "std::net",
        "std::env",
        "Command",
        "OpenOptions",
        "File::create",
        "remove_file",
        "remove_dir",
        "create_dir",
        "write_file",
        "write_import_lock",
        "write_bundle",
        "write_cached_response",
        "append_event",
        "crate::model",
        "model::",
        "Client",
        "ureq",
        "LATTICE_API_KEY",
        "consent",
        "crate::review",
        "review::",
        "crate::ingest",
        "ingest::",
        "crate::draft",
        "draft::draft",
        "collect_model_candidates",
        "request_hosted_consent",
        "crate::records",
        "RecordIndex",
        "project_lock",
        "load_snapshot",
        "query_records_read_only",
        "crate::files",
        "crate::add",
        "format_authored_text",
        "git",
        "lock",
        "index",
        "write",
        "Write",
        "model",
        "review",
        "ingest",
    ];
    for token in forbidden_in_tools {
        assert!(
            !tools.contains(token),
            "src/mcp/tools.rs contains forbidden token {token:?}"
        );
    }
    assert!(tools.contains("enum Tool"));
    assert!(tools.contains("const ALL: [Tool; 11]"));
    assert!(tools.contains("ToolAccess::ReadOnly"));

    let forbidden_in_boundary = [
        "std::fs",
        "std::process",
        "std::net",
        "std::env",
        "Command",
        "OpenOptions",
        "File::create",
        "remove_file",
        "remove_dir",
        "create_dir",
        "write_file",
        "write_import_lock",
        "load_snapshot",
        "RecordIndex",
        "records::query_records(",
        "draft::draft(",
        "crate::model",
        "crate::review",
        "crate::ingest",
    ];
    for path in ["src/mcp/view.rs", "src/mcp/mod.rs"] {
        let source = std::fs::read_to_string(root.join(path)).expect("boundary source is readable");
        for token in forbidden_in_boundary {
            assert!(
                !source.contains(token),
                "{path} contains forbidden token {token:?}"
            );
        }
    }
}

#[test]
fn duplicates_are_found_and_a_merge_is_only_suggested() {
    let scratch = Scratch::new("duplicates");
    write_shop_project(scratch.path());
    let added = run_cli(
        scratch.path(),
        &[
            "add",
            "record",
            "Customer",
            "c-3",
            "--attrs",
            r#"{"name":"ada lovelace"}"#,
        ],
    );
    assert_eq!(added.0, 0, "{}", added.2);
    let log = scratch.path().join("data/customer.jsonl");
    let before = std::fs::read(&log).unwrap();

    let (failed, text) = run_tool(
        scratch.path(),
        "find_duplicates",
        json!({"class": "Customer", "by": ["name"]}),
    );
    assert!(!failed, "{text}");
    let found: Value = serde_json::from_str(&text).unwrap();
    let group = found
        .as_array()
        .unwrap()
        .iter()
        .find(|group| group["ids"] == json!(["c-1", "c-3"]));
    assert_eq!(group.expect("the two match")["attribute"], "name", "{text}");

    let merge = json!({"op": "merge", "class": "Customer", "keep": "c-1", "other": "c-3"});
    let (failed, text) = run_tool(
        scratch.path(),
        "propose_changes",
        json!({"summary": "Merge the two Adas", "changes": [merge]}),
    );
    assert!(!failed, "{text}");
    assert!(text.contains("is dropped"), "{text}");
    assert_eq!(std::fs::read(&log).unwrap(), before);
}

fn copy_project(source: &Path, target: &Path) {
    std::fs::create_dir_all(target).unwrap();
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let from = entry.path();
        let to = target.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_project(&from, &to);
        } else {
            std::fs::copy(from, to).unwrap();
        }
    }
}

#[test]
fn read_only_query_matches_cli_output_and_errors_without_lock_or_index() {
    let scratch = Scratch::new("query-parity");
    let mcp_dir = scratch.path().join("mcp");
    let cli_dir = scratch.path().join("cli");
    write_shop_project(&mcp_dir);
    copy_project(&mcp_dir, &cli_dir);
    let before = snapshot(&mcp_dir);

    let cases = [
        (
            json!({
                "class": "Order",
                "filters": ["status=pending"],
                "follow": ["customer"]
            }),
            vec![
                "query",
                "Order",
                "--where",
                "status=pending",
                "--follow",
                "customer",
                "--format",
                "json",
            ],
        ),
        (
            json!({
                "class": "Order",
                "follow": ["customer"],
                "as_of": "2026-11-28T09:00:02Z"
            }),
            vec![
                "query",
                "Order",
                "--follow",
                "customer",
                "--as-of",
                "2026-11-28T09:00:02Z",
                "--format",
                "json",
            ],
        ),
        (
            json!({
                "class": "Customer",
                "filters": ["name~Ada"]
            }),
            vec![
                "query", "Customer", "--where", "name~Ada", "--format", "json",
            ],
        ),
        (
            json!({
                "class": "Customer",
                "filters": ["tier>=3"]
            }),
            vec![
                "query", "Customer", "--where", "tier>=3", "--format", "json",
            ],
        ),
    ];
    let messages: Vec<_> = cases
        .iter()
        .enumerate()
        .map(|(index, (arguments, _))| {
            call_request(index as i64 + 1, "query_records", arguments.clone())
        })
        .collect();
    let responses = run_mcp_messages(&mcp_dir, &messages);
    assert_eq!(responses.len(), cases.len());
    for (index, (_, cli_args)) in cases.iter().enumerate() {
        let (code, cli_stdout, stderr) = run_cli(&cli_dir, cli_args);
        assert_eq!(code, 0, "{stderr}");
        let (is_error, text) = tool_text(&responses[index]);
        assert!(!is_error, "{text}");
        assert_eq!(
            text.trim_end(),
            cli_stdout.trim_end(),
            "MCP and CLI query JSON differ for case {index}"
        );
        let parsed_mcp: Value = serde_json::from_str(&text).unwrap();
        let parsed_cli: Value = serde_json::from_str(&cli_stdout).unwrap();
        assert_eq!(parsed_mcp, parsed_cli);
    }
    assert_unchanged_read_only(&mcp_dir, &before);

    let errors = [
        (
            json!({"class": "Order", "filters": ["status"]}),
            vec!["query", "Order", "--where", "status", "--format", "json"],
        ),
        (
            json!({"class": "Order", "filters": ["missing=1"]}),
            vec!["query", "Order", "--where", "missing=1", "--format", "json"],
        ),
        (
            json!({"class": "Order", "follow": ["missing"]}),
            vec!["query", "Order", "--follow", "missing", "--format", "json"],
        ),
        (
            json!({"class": "Order", "as_of": "not-a-time"}),
            vec![
                "query",
                "Order",
                "--as-of",
                "not-a-time",
                "--format",
                "json",
            ],
        ),
        (
            json!({"class": "Ordr"}),
            vec!["query", "Ordr", "--format", "json"],
        ),
    ];
    for (arguments, cli_args) in errors {
        let (is_error, text) = run_tool(&mcp_dir, "query_records", arguments);
        assert!(is_error, "expected a tool error, got: {text}");
        let (code, _, cli_stderr) = run_cli(&cli_dir, &cli_args);
        assert_eq!(code, 1, "{cli_stderr}");
        let cli_message = cli_stderr
            .trim_end()
            .strip_prefix("lattice: ")
            .expect("CLI reports a prefixed error");
        assert_eq!(text, cli_message);
    }
    assert_unchanged_read_only(&mcp_dir, &before);
}

#[test]
fn heuristic_proposals_match_cli_grounding_and_write_nothing() {
    let scratch = Scratch::new("draft-parity");
    let mcp_dir = scratch.path().join("mcp");
    let cli_dir = scratch.path().join("cli");
    write_shop_project(&mcp_dir);
    copy_project(&mcp_dir, &cli_dir);
    let before = snapshot(&mcp_dir);

    let (code, stdout, stderr) = run_cli(
        &cli_dir,
        &["draft", "--provider", "none", "--min-support", "1"],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let cli_ontology =
        std::fs::read_to_string(cli_dir.join("draft/ontology.yaml")).expect("CLI draft ontology");
    let cli_evidence: Vec<Value> = std::fs::read_to_string(cli_dir.join("draft/evidence.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let cli_rejected: Vec<Value> = std::fs::read_to_string(cli_dir.join("draft/rejected.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();

    let (is_error, text) = run_tool(&mcp_dir, "draft_proposals", json!({"min_support": 1}));
    assert!(!is_error, "{text}");
    let result: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(result["provider"], "heuristic");
    assert_eq!(result["prompt_version"], "heuristic-v2");
    assert_eq!(result["documents"], 2);
    assert_eq!(result["min_support"], 1);
    assert_eq!(result["ontology_yaml"], json!(cli_ontology));

    let mut expected_order = Vec::new();
    let mut expected_evidence: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for item in &cli_evidence {
        let id = item["proposal_id"].as_str().unwrap().to_string();
        if !expected_evidence.contains_key(&id) {
            expected_order.push(id.clone());
        }
        expected_evidence.entry(id).or_default().push(item.clone());
    }
    let proposals = result["proposals"].as_array().unwrap();
    assert_eq!(proposals.len(), expected_order.len());
    let mut documents = BTreeMap::new();
    for line in INGEST_DOCUMENTS.lines() {
        let document: Value = serde_json::from_str(line).unwrap();
        documents.insert(
            document["id"].as_str().unwrap().to_string(),
            document["text"].as_str().unwrap().to_string(),
        );
    }
    for (proposal, expected_id) in proposals.iter().zip(&expected_order) {
        assert_eq!(proposal["id"], expected_id.as_str());
        let evidence = proposal["evidence"].as_array().unwrap();
        assert_eq!(evidence, expected_evidence.get(expected_id).unwrap());
        let distinct_documents: std::collections::BTreeSet<&str> = evidence
            .iter()
            .map(|item| item["document_id"].as_str().unwrap())
            .collect();
        assert_eq!(
            proposal["support"].as_u64().unwrap() as usize,
            distinct_documents.len()
        );
        for item in evidence {
            let text = &documents[item["document_id"].as_str().unwrap()];
            assert!(text.contains(item["quote"].as_str().unwrap()));
        }
    }
    assert_eq!(result["rejected"], json!(cli_rejected));
    let counts = &result["counts"];
    let count_kind = |kind: &str| {
        proposals
            .iter()
            .filter(|proposal| proposal["kind"] == kind)
            .count()
    };
    assert_eq!(counts["classes"], count_kind("class"));
    assert_eq!(counts["attributes"], count_kind("attribute"));
    assert_eq!(counts["relations"], count_kind("relation"));
    assert_eq!(counts["rejected"], cli_rejected.len());

    // The output is deterministic across runs.
    let (again_is_error, again) = run_tool(&mcp_dir, "draft_proposals", json!({"min_support": 1}));
    assert!(!again_is_error);
    assert_eq!(again, text);

    // min_support 0 is rejected as invalid params.
    let responses = run_mcp_messages(
        &mcp_dir,
        &[call_request(
            1,
            "draft_proposals",
            json!({"min_support": 0}),
        )],
    );
    assert_eq!(responses[0]["error"]["code"], -32602, "{responses:#?}");

    // Missing ingest is a tool error.
    let missing = Scratch::new("draft-missing");
    std::fs::write(missing.path().join("ontology.yaml"), SHOP_ONTOLOGY).unwrap();
    let missing_before = snapshot(missing.path());
    let (is_error, message) = run_tool(missing.path(), "draft_proposals", json!({}));
    assert!(is_error, "{message}");
    assert!(message.contains("cannot read documents"), "{message}");
    assert_eq!(snapshot(missing.path()), missing_before);

    // No class candidates is a tool error.
    let no_candidates = Scratch::new("draft-no-candidates");
    std::fs::create_dir_all(no_candidates.path().join(".lattice/ingest")).unwrap();
    std::fs::write(
        no_candidates.path().join(".lattice/ingest/documents.jsonl"),
        "{\"id\":\"doc:lower\",\"source\":\"lower.md\",\"text\":\"the customer has an email address.\",\"metadata\":{}}\n",
    )
    .unwrap();
    let no_candidates_before = snapshot(no_candidates.path());
    let (is_error, message) = run_tool(no_candidates.path(), "draft_proposals", json!({}));
    assert!(is_error, "{message}");
    assert!(
        message.contains("no class candidates were found"),
        "{message}"
    );
    assert_eq!(snapshot(no_candidates.path()), no_candidates_before);

    // The default threshold is 2 when five documents were read.
    let five = Scratch::new("draft-default-threshold");
    std::fs::create_dir_all(five.path().join(".lattice/ingest")).unwrap();
    let documents: String = (0..5)
        .map(|index| {
            format!(
                "{{\"id\":\"doc:{index}\",\"source\":\"doc-{index}.md\",\"text\":\"Customer{index} exists.\",\"metadata\":{{}}}}\n"
            )
        })
        .collect();
    std::fs::write(
        five.path().join(".lattice/ingest/documents.jsonl"),
        documents,
    )
    .unwrap();
    let five_before = snapshot(five.path());
    let (is_error, text) = run_tool(five.path(), "draft_proposals", json!({}));
    assert!(!is_error, "{text}");
    let result: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(result["min_support"], 2);
    assert_eq!(result["ontology_yaml"], Value::Null);
    assert_eq!(result["counts"]["classes"], 0);
    assert_eq!(result["rejected"].as_array().unwrap().len(), 5);
    let five_cli = Scratch::new("draft-default-threshold-cli");
    copy_project(five.path(), five_cli.path());
    let (code, stdout, stderr) = run_cli(five_cli.path(), &["draft", "--provider", "none"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let cli_rejected: Vec<Value> =
        std::fs::read_to_string(five_cli.path().join("draft/rejected.jsonl"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
    assert_eq!(result["rejected"], json!(cli_rejected));
    assert_eq!(snapshot(five.path()), five_before);

    assert_unchanged_read_only_and_no_draft(&mcp_dir, &before);

    // A sentinel API key in the environment never appears in protocol output or stderr.
    let sentinel = "lattice-mcp-sentinel-key-do-not-print-7f4c9b2a";
    let messages = vec![
        request(
            1,
            "initialize",
            json!({
                "protocolVersion": lattice_ontology::mcp::PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": {"name": "test-host", "version": "1.0"}
            }),
        ),
        call_request(2, "list_schema", json!({})),
        call_request(3, "show_schema", json!({"class": "Order"})),
        call_request(4, "check_schema", json!({})),
        call_request(5, "query_records", json!({"class": "Order"})),
        call_request(6, "export_schema", json!({"format": "jsonschema"})),
        call_request(7, "draft_proposals", json!({"min_support": 1})),
    ];
    let (code, stdout, stderr) = run_mcp_raw(
        &mcp_dir,
        &messages_input(&messages),
        &[("LATTICE_API_KEY", sentinel)],
    );
    assert_eq!(code, 0, "{stderr}");
    assert!(stderr.is_empty(), "{stderr}");
    assert!(!stdout.contains(sentinel));
    assert!(!stderr.contains(sentinel));
    let responses = parse_responses(&stdout);
    assert_eq!(responses.len(), messages.len());
    for response in &responses[2..] {
        let (is_error, _) = tool_text(response);
        assert!(!is_error, "{response}");
    }
    assert_eq!(snapshot(&mcp_dir), before);
}

fn assert_unchanged_read_only_and_no_draft(
    root: &Path,
    before: &BTreeMap<String, (bool, Vec<u8>)>,
) {
    assert_eq!(snapshot(root), *before);
    assert!(!root.join("draft").exists());
    assert!(!root.join(".lattice/records.lock").exists());
    assert!(!root.join(".lattice/records-index.bin").exists());
    assert!(!root.join(".lattice/records-index.sqlite3").exists());
    assert!(!root.join(".lattice/cache").exists());
}

const SHARED_IMPORT: &str = "name: shared
version: 1.0.0
enums:
  EmploymentType:
    values: [employee, contractor]
classes:
  Employee:
    attributes:
      name: {type: string, required: true}
";

const APP_IMPORT: &str = "name: app
version: 0.1.0
imports:
  - path: ../shared/ontology.yaml
classes:
  Contractor:
    description: A contractor.
    is_a: Employee
    attributes:
      agency: {type: string}
    relations:
      employee: {to: Employee}
";

fn write_import_project(root: &Path) {
    std::fs::create_dir_all(root.join("shared")).unwrap();
    std::fs::create_dir_all(root.join("app")).unwrap();
    std::fs::write(root.join("shared/ontology.yaml"), SHARED_IMPORT).unwrap();
    std::fs::write(root.join("app/ontology.yaml"), APP_IMPORT).unwrap();
}

#[test]
fn local_imports_follow_lock_rules_read_only_and_uncached_git_imports_error() {
    let scratch = Scratch::new("imports");
    write_import_project(scratch.path());
    let app = scratch.path().join("app");
    let shared = scratch.path().join("shared/ontology.yaml");

    let (code, stdout, stderr) = run_cli(&app, &["lock"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let lock_path = app.join("ontology.lock.json");
    let locked_bytes = std::fs::read(&lock_path).unwrap();
    let before = snapshot(&app);

    let responses = run_mcp_messages(
        &app,
        &[
            call_request(1, "list_schema", json!({})),
            call_request(2, "show_schema", json!({"class": "Contractor"})),
            call_request(3, "check_schema", json!({})),
        ],
    );
    let (is_error, text) = tool_text(&responses[0]);
    assert!(!is_error, "{text}");
    let listing: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(listing["classes"], json!(["Contractor", "Employee"]));
    assert_eq!(listing["enums"], json!(["EmploymentType"]));
    let (is_error, text) = tool_text(&responses[1]);
    assert!(!is_error, "{text}");
    assert!(text.contains("inherited from Employee"), "{text}");
    let (is_error, text) = tool_text(&responses[2]);
    assert!(!is_error, "{text}");
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap()["valid"], true);
    assert_eq!(snapshot(&app), before);

    // A missing lock is reported by check_schema and refused by show/list without creating it.
    let missing = Scratch::new("missing-lock");
    write_import_project(missing.path());
    let missing_app = missing.path().join("app");
    let missing_before = snapshot(&missing_app);
    let responses = run_mcp_messages(
        &missing_app,
        &[
            call_request(1, "check_schema", json!({})),
            call_request(2, "list_schema", json!({})),
            call_request(3, "show_schema", json!({})),
        ],
    );
    let (is_error, text) = tool_text(&responses[0]);
    assert!(!is_error, "{text}");
    let checked: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(checked["valid"], false);
    assert!(checked["findings"]
        .as_str()
        .unwrap()
        .contains("ontology.lock.json is missing"));
    let (is_error, text) = tool_text(&responses[1]);
    assert!(is_error, "{text}");
    assert!(text.contains("the design has errors"), "{text}");
    let (is_error, text) = tool_text(&responses[2]);
    assert!(is_error, "{text}");
    assert!(text.contains("the design has errors"), "{text}");
    assert_eq!(snapshot(&missing_app), missing_before);
    assert!(!missing_app.join("ontology.lock.json").exists());

    // A stale lock is reported without refreshing it.
    std::fs::write(&shared, format!("{SHARED_IMPORT}# changed bytes\n")).unwrap();
    let stale_before = snapshot(&app);
    let (is_error, text) = run_tool(&app, "check_schema", json!({}));
    assert!(!is_error, "{text}");
    let checked: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(checked["valid"], false);
    assert!(checked["findings"]
        .as_str()
        .unwrap()
        .contains("does not match the current imports or their contents"));
    let (is_error, text) = run_tool(&app, "show_schema", json!({}));
    assert!(is_error, "{text}");
    assert!(text.contains("the design has errors"), "{text}");
    assert_eq!(snapshot(&app), stale_before);
    assert_eq!(std::fs::read(&lock_path).unwrap(), locked_bytes);

    // An uncached pinned Git import errors without creating the cache or running lock.
    let git_scratch = Scratch::new("uncached-git");
    let git_app = git_scratch.path().join("app");
    std::fs::create_dir_all(&git_app).unwrap();
    std::fs::write(
        git_app.join("ontology.yaml"),
        "name: app\nversion: 0.1.0\nimports:\n  - git: file:///nonexistent/lattice-mcp-fixture\n    rev: 0123456789abcdef0123456789abcdef01234567\n    path: shared/ontology.yaml\nclasses:\n  Contractor: {}\n",
    )
    .unwrap();
    let git_before = snapshot(&git_app);
    let responses = run_mcp_messages(
        &git_app,
        &[
            call_request(1, "check_schema", json!({})),
            call_request(2, "show_schema", json!({})),
        ],
    );
    let (is_error, text) = tool_text(&responses[0]);
    assert!(!is_error, "{text}");
    let checked: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(checked["valid"], false);
    let findings = checked["findings"].as_str().unwrap();
    assert!(findings.contains("Git cache"), "{findings}");
    assert!(findings.contains("missing"), "{findings}");
    let (is_error, text) = tool_text(&responses[1]);
    assert!(is_error, "{text}");
    assert!(text.contains("the design has errors"), "{text}");
    assert_eq!(snapshot(&git_app), git_before);
    assert!(!git_app.join(".lattice").exists());
}

const SHOP_QUESTIONS: &str = r#"{
  "questions": [
    {
      "question": "Which orders are pending?",
      "query": {"class": "Order", "where": ["status=pending"]},
      "expected": [{"id": "o-1"}]
    },
    {
      "question": "Which orders are paid?",
      "query": {"class": "Order", "where": ["status=paid"]},
      "expected": [{"id": "o-1"}]
    }
  ]
}"#;

#[test]
fn run_questions_reports_each_outcome_read_only() {
    let scratch = Scratch::new("run-questions");
    write_shop_project(scratch.path());
    std::fs::write(
        scratch.path().join("competency-questions.json"),
        SHOP_QUESTIONS,
    )
    .unwrap();
    let before = snapshot(scratch.path());

    let (is_error, text) = run_tool(scratch.path(), "run_questions", json!({}));
    assert!(!is_error, "{text}");
    let report: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(report["passed"], false);
    let questions = report["questions"].as_array().unwrap();
    assert_eq!(questions.len(), 2);
    assert_eq!(questions[0]["number"], 1);
    assert_eq!(questions[0]["question"], "Which orders are pending?");
    assert_eq!(questions[0]["passed"], true);
    assert_eq!(questions[1]["number"], 2);
    assert_eq!(questions[1]["passed"], false);
    assert_eq!(questions[1]["expected"], json!([{"id": "o-1"}]));
    assert_eq!(questions[1]["actual"][0]["id"], "o-2");
    assert_unchanged_read_only(scratch.path(), &before);

    std::fs::remove_file(scratch.path().join("competency-questions.json")).unwrap();
    let before = snapshot(scratch.path());
    let (is_error, text) = run_tool(scratch.path(), "run_questions", json!({}));
    assert!(is_error, "{text}");
    assert!(
        text.contains("cannot read 'competency-questions.json'"),
        "{text}"
    );
    assert_unchanged_read_only(scratch.path(), &before);
}

#[test]
fn propose_changes_saves_a_suggestion_and_leaves_the_project_alone() {
    let scratch = Scratch::new("propose");
    write_shop_project(scratch.path());
    let before = snapshot(scratch.path());

    let (is_error, text) = run_tool(
        scratch.path(),
        "propose_changes",
        json!({"summary": "Add a total", "changes": [
            {"op": "set", "path": ["classes", "Order", "attributes", "total"], "value": {"type": "decimal"}},
            {"op": "put_record", "class": "Order", "id": "o-1", "attrs": {"total": 12.50}}
        ]}),
    );
    assert!(!is_error, "{text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    let id = answer["suggestion"].as_str().unwrap();
    assert!(scratch
        .path()
        .join(format!(".lattice/proposals/{id}.json"))
        .is_file());
    let after = snapshot(scratch.path());
    for (name, value) in &before {
        assert_eq!(after.get(name), Some(value), "{name} changed");
    }

    // A change that cannot be made is refused, and nothing is saved.
    let (is_error, text) = run_tool(
        scratch.path(),
        "propose_changes",
        json!({"summary": "x", "changes": [{"op": "remove", "path": ["classes", "Customer"]}]}),
    );
    assert!(is_error, "{text}");
    assert_eq!(
        std::fs::read_dir(scratch.path().join(".lattice/proposals"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn mcp_takes_the_project_folder() {
    let scratch = Scratch::new("folder");
    write_shop_project(&scratch.path().join("shop"));
    let input = messages_input(&[call_request(1, "list_schema", json!({}))]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(["mcp", "shop"])
        .current_dir(scratch.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let responses = parse_responses(&String::from_utf8(output.stdout).unwrap());
    let (is_error, text) = tool_text(&responses[0]);
    assert!(!is_error && text.contains("Customer"), "{text}");
}

#[test]
fn read_only_mcp_cannot_save_a_proposal_even_by_direct_call() {
    let dir = Scratch::new("mcp-read-only");
    let mut child = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(["mcp", "--read-only"])
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let requests = [
        request(1, "tools/list", Value::Null),
        call_request(2, "propose_changes", json!({})),
    ];
    let mut input = child.stdin.take().unwrap();
    for request in requests {
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let responses = parse_responses(std::str::from_utf8(&output.stdout).unwrap());
    let tools = responses[0]["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|tool| tool["name"] == "list_schema"));
    assert!(tools.iter().all(|tool| tool["name"] != "propose_changes"));
    assert_eq!(responses[1]["error"]["code"], -32602);
    assert!(responses[1]["error"]["message"]
        .as_str()
        .unwrap()
        .contains("suggestions are disabled"));
}

#[test]
fn terms_are_found_by_word_and_totals_replace_records() {
    let scratch = Scratch::new("find-and-totals");
    write_shop_project(scratch.path());
    let (failed, text) = run_tool(
        scratch.path(),
        "find_terms",
        json!({"text": "order status"}),
    );
    assert!(!failed, "{text}");
    let found: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(found[0]["name"], "Order.status", "{text}");

    let (failed, text) = run_tool(
        scratch.path(),
        "query_records",
        json!({"class": "Order", "totals": ["count"], "group_by": ["status"]}),
    );
    assert!(!failed, "{text}");
    let rows: Value = serde_json::from_str(&text).unwrap();
    assert!(rows[0]["totals"]["count"].is_number(), "{text}");

    let (failed, text) = run_tool(
        scratch.path(),
        "query_records",
        json!({"class": "Order", "group_by": ["status"], "having": ["count>1000"]}),
    );
    assert!(!failed, "{text}");
    assert_eq!(text, "[]");

    let (failed, text) = run_tool(
        scratch.path(),
        "query_records",
        json!({"class": "Order", "group_by": ["status"], "having": ["count>1000"], "count_groups": "status"}),
    );
    assert!(!failed, "{text}");
    let rows: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(rows, json!([{"group": {}, "totals": {"count": 0}}]));

    let (failed, text) = run_tool(
        scratch.path(),
        "query_records",
        json!({"class": "Order", "latest": "id", "for_each": "status", "then_where": ["id=nobody"]}),
    );
    assert!(!failed, "{text}");
    assert_eq!(text, "[]");

    let (failed, text) = run_tool(
        scratch.path(),
        "query_records",
        json!({"class": "Order", "filters": ["id!=nobody"], "sort": ["id:desc"], "limit": 1}),
    );
    assert!(!failed, "{text}");
    let rows: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1, "{text}");
}
