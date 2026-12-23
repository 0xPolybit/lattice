//! `lattice explore`: the safety rules of ADR-024, agreement with the command line, and no writes.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use serde_json::Value;

const LATTICE: &str = env!("CARGO_BIN_EXE_lattice");

/// A running explorer over a copy of the shop example. Dropping it stops the server.
struct Explorer {
    child: Child,
    project: PathBuf,
    address: String,
    token: String,
}

impl Drop for Explorer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.project);
    }
}

impl Explorer {
    fn start(label: &str) -> Explorer {
        Explorer::start_with(label, &[])
    }

    fn start_with(label: &str, options: &[&str]) -> Explorer {
        Explorer::start_on(label, options, None)
    }

    /// `programs` is searched before `PATH`, for a stand-in agent.
    fn start_on(label: &str, options: &[&str], programs: Option<&Path>) -> Explorer {
        let project =
            std::env::temp_dir().join(format!("lattice-explore-{label}-{}", std::process::id()));
        let shop = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/shop");
        std::fs::create_dir_all(project.join("data")).unwrap();
        for file in [
            "ontology.yaml",
            "competency-questions.json",
            "data/customer.jsonl",
            "data/order.jsonl",
            "data/product.jsonl",
        ] {
            std::fs::copy(shop.join(file), project.join(file)).unwrap();
        }
        let mut command = Command::new(LATTICE);
        if let Some(programs) = programs {
            let old = std::env::var_os("PATH").unwrap_or_default();
            let path = [programs.to_path_buf()]
                .into_iter()
                .chain(std::env::split_paths(&old));
            command.env("PATH", std::env::join_paths(path).unwrap());
        }
        let mut child = command
            .args(["explore", "--no-open"])
            .args(options)
            .current_dir(&project)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let url = line.trim().split("http://").nth(1).unwrap().to_string();
        let (address, token) = url.split_once("/#token=").unwrap();
        Explorer {
            child,
            project,
            address: address.to_string(),
            token: token.to_string(),
        }
    }

    fn send(&self, request: String) -> (u16, String, String) {
        let mut stream = TcpStream::connect(&self.address).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        let (head, body) = response.split_once("\r\n\r\n").unwrap();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, head.to_lowercase(), body.to_string())
    }

    fn request(&self, method: &str, path: &str, host: &str, token: &str) -> (u16, String, String) {
        self.send(format!(
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nX-Lattice-Token: {token}\r\n\r\n"
        ))
    }

    fn json(&self, path: &str) -> Value {
        let (status, _, body) = self.request("GET", path, &self.address, &self.token);
        assert_eq!(status, 200, "{path}: {body}");
        serde_json::from_str(&body).unwrap()
    }

    fn files(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files = Vec::new();
        let mut folders = vec![self.project.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    files.push((path.clone(), Vec::new()));
                    folders.push(path);
                } else {
                    files.push((path.clone(), std::fs::read(&path).unwrap()));
                }
            }
        }
        files.sort();
        files
    }
}

#[test]
fn only_a_local_get_with_the_token_reads_data() {
    let explorer = Explorer::start("safety");
    let host = explorer.address.clone();
    let token = explorer.token.clone();

    assert!(host.starts_with("127.0.0.1:"));
    assert_eq!(token.len(), 32);
    for bad in ["", "0", &token[1..]] {
        assert_eq!(explorer.request("GET", "/api/project", &host, bad).0, 401);
    }
    // The token is not accepted from the address, where a log or a referrer could keep it.
    let in_query = format!("/api/project?token={token}");
    assert_eq!(explorer.request("GET", &in_query, &host, "").0, 401);
    assert_eq!(
        explorer
            .request("GET", "/api/project", "evil.example", &token)
            .0,
        403
    );
    assert_eq!(explorer.send("GET / HTTP/1.1\r\n\r\n".to_string()).0, 403);
    for method in ["POST", "PUT", "DELETE", "OPTIONS"] {
        assert_eq!(
            explorer.request(method, "/api/project", &host, &token).0,
            405
        );
    }
    let port = host.rsplit(':').next().unwrap();
    let localhost = format!("localhost:{port}");
    assert_eq!(
        explorer
            .request("GET", "/api/project", &localhost, &token)
            .0,
        200
    );

    let (status, head, _) = explorer.request("GET", "/", &host, "");
    assert_eq!(status, 200);
    assert!(head.contains("content-security-policy: default-src 'none'"));
    assert!(!head.contains("access-control-allow"));
    assert_eq!(
        explorer
            .request("GET", "/../ontology.yaml", &host, &token)
            .0,
        404
    );
}

#[test]
fn answers_match_the_command_line_and_nothing_is_written() {
    let explorer = Explorer::start("answers");
    let before = explorer.files();

    let project = explorer.json("/api/project");
    assert_eq!(project["records"], 7);
    assert_eq!(project["classes"][2]["name"], "Order");
    assert!(project["relations"]["customer"].as_u64().unwrap() > 0);

    let orders = explorer.json("/api/records?class=Order&limit=500");
    let found = explorer.json("/api/records?class=Order&q=ord-101");
    assert_eq!(found["total"], 1);

    let order = explorer.json("/api/record?class=Order&id=ord-101");
    let customer = &order["out"]
        .as_array()
        .unwrap()
        .iter()
        .find(|link| link["relation"] == "customer")
        .unwrap()
        .clone();
    let back = explorer.json(&format!(
        "/api/record?class=Customer&id={}",
        customer["id"].as_str().unwrap()
    ));
    assert!(back["in"]
        .as_array()
        .unwrap()
        .iter()
        .any(|link| link["id"] == "ord-101"));

    let graph = explorer.json("/api/graph?limit=5");
    assert_eq!(graph["nodes"].as_array().unwrap().len(), 5);
    assert_eq!(graph["total"], 7);
    assert!(!graph["edges"].as_array().unwrap().is_empty());
    let hidden = explorer.json("/api/graph?hide=Order&hide=Product");
    assert!(hidden["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|node| node["class"] == "Customer"));
    let listed = explorer.json("/api/records?hide=Order&hide=Product");
    assert_eq!(listed["total"], 2);
    let around = explorer.json("/api/neighbors?class=Order&id=ord-101");
    assert_eq!(around["nodes"][0]["id"], "ord-101");

    let questions = explorer.json("/api/questions");
    assert_eq!(questions["passed"], true);
    assert!(questions["questions"][0]["class"].is_string());
    let checks = explorer.json("/api/checks");
    assert_eq!(checks["errors"], serde_json::json!([]));

    let (status, _, _) = explorer.request(
        "GET",
        "/api/records?as_of=yesterday",
        &explorer.address,
        &explorer.token,
    );
    assert_eq!(status, 400);
    let past = explorer.json("/api/records?as_of=2000-01-01T00:00:00Z");
    assert_eq!(past["total"], 0);

    assert_eq!(explorer.files(), before, "the explorer changed the project");

    let output = Command::new(LATTICE)
        .args(["query", "Order"])
        .current_dir(&explorer.project)
        .output()
        .unwrap();
    let cli: Vec<String> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .skip(1)
        .map(|line| line.split('\t').nth(1).unwrap().to_string())
        .collect();
    let rows: Vec<&str> = orders["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].as_str().unwrap())
        .collect();
    assert!(!cli.is_empty());
    assert_eq!(rows, cli);
}

#[test]
fn probable_duplicates_are_listed_by_unique_and_by_chosen_attributes() {
    let explorer = Explorer::start("duplicates");
    assert_eq!(explorer.json("/api/duplicates")["total"], 0);

    let log = explorer.project.join("data/customer.jsonl");
    let mut text = std::fs::read_to_string(&log).unwrap();
    text.push_str(
        r#"{"op":"put","class":"Customer","id":"cust-dup","attrs":{"name":"ada lovelace","email":"ADA@example.test"},"at":"2026-12-02T00:00:00Z"}"#,
    );
    text.push('\n');
    std::fs::write(&log, text).unwrap();

    for path in ["/api/duplicates", "/api/duplicates?class=Customer&by=name"] {
        let found = explorer.json(path);
        assert_eq!(found["total"], 1, "{path}: {found}");
        assert_eq!(
            found["groups"][0]["records"][1]["id"], "cust-dup",
            "{found}"
        );
    }
}

#[test]
fn a_changed_log_is_read_again() {
    let explorer = Explorer::start("reload");
    assert_eq!(explorer.json("/api/records?class=Customer")["total"], 2);
    let added = Command::new(LATTICE)
        .args(["add", "record", "Customer", "cust-900", "--attrs"])
        .arg(r#"{"name":"New","email":"new@example.org"}"#)
        .current_dir(&explorer.project)
        .output()
        .unwrap();
    assert!(added.status.success());
    assert_eq!(explorer.json("/api/records?class=Customer")["total"], 3);
}

/// A `POST` as the page sends it, unless a header is replaced.
fn post(explorer: &Explorer, path: &str, headers: [&str; 3], body: &str) -> (u16, String) {
    let [origin, token, kind] = headers;
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {}\r\nOrigin: {origin}\r\nX-Lattice-Token: {token}\r\n\
         Content-Type: {kind}\r\nContent-Length: {}\r\n\r\n{body}",
        explorer.address,
        body.len()
    );
    let (status, _, body) = explorer.send(request);
    (status, body)
}

const CHANGE: &str = r#"{"changes":[{"op":"set","path":["description"],"value":"Changed."}]}"#;

#[test]
fn only_the_page_can_change_the_project() {
    let explorer = Explorer::start("edit");
    let before = explorer.files();
    let origin = format!("http://{}", explorer.address);
    let own = [origin.as_str(), explorer.token.as_str(), "application/json"];
    assert_eq!(explorer.json("/api/project")["editable"], true);

    for (headers, status) in [
        (["http://example.com", own[1], own[2]], 403),
        (["null", own[1], own[2]], 403),
        ([own[0], "wrong", own[2]], 401),
        ([own[0], own[1], "text/plain"], 415),
    ] {
        assert_eq!(post(&explorer, "/api/preview", headers, CHANGE).0, status);
        assert_eq!(post(&explorer, "/api/apply", headers, CHANGE).0, status);
    }
    let large = format!(
        "POST /api/apply HTTP/1.1\r\nHost: {}\r\nContent-Length: 2000000\r\n\r\n",
        explorer.address
    );
    assert_eq!(explorer.send(large).0, 413);
    assert_eq!(post(&explorer, "/api/apply", own, "{}").0, 400);
    assert_eq!(post(&explorer, "/api/apply", own, CHANGE).0, 400);

    let (status, body) = post(&explorer, "/api/preview", own, CHANGE);
    assert_eq!(status, 200, "{body}");
    let base = serde_json::from_str::<Value>(&body).unwrap()["base"]
        .as_str()
        .unwrap()
        .to_string();
    let apply = CHANGE.replacen('{', &format!("{{\"base\":\"{base}\","), 1);
    let (status, body) = post(&explorer, "/api/apply", own, &apply);
    assert_eq!(status, 200, "{body}");
    assert_ne!(explorer.files(), before);
    let ontology = std::fs::read_to_string(explorer.project.join("ontology.yaml")).unwrap();
    assert!(ontology.contains("description: Changed."), "{ontology}");
}

#[test]
fn read_only_refuses_changes() {
    let explorer = Explorer::start_with("read-only", &["--read-only"]);
    let before = explorer.files();
    let origin = format!("http://{}", explorer.address);
    let own = [origin.as_str(), explorer.token.as_str(), "application/json"];
    assert_eq!(explorer.json("/api/project")["editable"], false);
    assert_eq!(post(&explorer, "/api/preview", own, CHANGE).0, 403);
    assert_eq!(post(&explorer, "/api/apply", own, CHANGE).0, 403);
    let message = r#"{"agent":"claude","message":"hi","consent":true}"#;
    assert_eq!(post(&explorer, "/api/chat/send", own, message).0, 403);
    assert_eq!(post(&explorer, "/api/chat/open", own, "{}").0, 403);
    assert_eq!(
        explorer
            .request("GET", "/api/agents", &explorer.address, &explorer.token)
            .0,
        403
    );
    assert_eq!(explorer.files(), before);
}

#[test]
fn the_design_route_answers_with_what_the_files_say() {
    let explorer = Explorer::start("design");
    let design = explorer.json("/api/design");
    let price = &design["ontology"]["classes"]["Product"]["attributes"]["price"];
    assert_eq!(price["min"], 0);
    assert_eq!(price["required"], true);
    assert_eq!(design["ontology"]["version"], "0.1.0");
    assert!(design["mappings"].is_null());
    assert_eq!(
        design["questions"]["questions"][0]["query"]["class"],
        "Order"
    );
}

#[test]
fn a_suggestion_is_applied_by_its_id_or_discarded() {
    let explorer = Explorer::start("proposals");
    let origin = format!("http://{}", explorer.address);
    let own = [origin.as_str(), explorer.token.as_str(), "application/json"];
    let folder = explorer.project.join(".lattice/proposals");
    std::fs::create_dir_all(&folder).unwrap();
    for id in ["1a-1", "1a-2"] {
        let proposal = format!(
            r#"{{"id":"{id}","summary":"Describe it","changes":[{{"op":"set","path":["description"],"value":"Changed."}}]}}"#
        );
        std::fs::write(folder.join(format!("{id}.json")), proposal).unwrap();
    }
    let waiting = explorer.json("/api/proposals");
    assert_eq!(waiting["proposals"][1]["id"], "1a-2");

    let (status, body) = post(
        &explorer,
        "/api/discard",
        own,
        r#"{"proposal":"../../ontology"}"#,
    );
    assert_eq!(status, 400, "{body}");
    let (status, body) = post(&explorer, "/api/discard", own, r#"{"proposal":"1a-2"}"#);
    assert_eq!(status, 200, "{body}");

    let (status, body) = post(&explorer, "/api/preview", own, r#"{"proposal":"1a-1"}"#);
    assert_eq!(status, 200, "{body}");
    let base = serde_json::from_str::<serde_json::Value>(&body).unwrap()["base"].clone();
    let apply = format!(r#"{{"proposal":"1a-1","base":{base}}}"#);
    let (status, body) = post(&explorer, "/api/apply", own, &apply);
    assert_eq!(status, 200, "{body}");
    let ontology = std::fs::read_to_string(explorer.project.join("ontology.yaml")).unwrap();
    assert!(ontology.contains("description: Changed."));
    assert_eq!(
        explorer.json("/api/proposals")["proposals"],
        serde_json::json!([])
    );
}

/// A program that stands in for Claude Code: it keeps what it was given and prints a fixed answer.
fn fake_claude(folder: &Path) {
    std::fs::create_dir_all(folder).unwrap();
    let answer = concat!(
        r#"{"type":"assistant","session_id":"s-1","message":{"content":[{"type":"tool_use","name":"mcp__lattice__list_schema"},{"type":"text","text":"Three classes."}]}}"#,
        "\n",
    );
    std::fs::write(folder.join("answer.jsonl"), answer).unwrap();
    if cfg!(windows) {
        let script = "@echo off\r\nmore > \"%~dp0prompt.txt\"\r\necho %*> \"%~dp0args.txt\"\r\ntype \"%~dp0answer.jsonl\"\r\n";
        std::fs::write(folder.join("claude.cmd"), script).unwrap();
    } else {
        let script = "#!/bin/sh\nhere=$(dirname \"$0\")\ncat > \"$here/prompt.txt\"\necho \"$@\" > \"$here/args.txt\"\ncat \"$here/answer.jsonl\"\n";
        let path = folder.join("claude");
        std::fs::write(&path, script).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
    }
}

/// Sends a message and waits for the answer.
fn chat(explorer: &Explorer, body: &str) -> Value {
    chat_in(explorer, body, None)
}

fn chat_in(explorer: &Explorer, body: &str, session: Option<&str>) -> Value {
    let query = session.map_or_else(String::new, |id| format!("?session={id}"));
    let origin = format!("http://{}", explorer.address);
    let own = [origin.as_str(), explorer.token.as_str(), "application/json"];
    let (status, answer) = post(explorer, &format!("/api/chat/send{query}"), own, body);
    assert_eq!(status, 200, "{answer}");
    for _ in 0..200 {
        let chat = explorer.json(&format!("/api/chat{query}"));
        if chat["running"] == false {
            return chat;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("the agent did not finish");
}

#[test]
fn chat_asks_first_then_runs_the_agent_and_continues_its_session() {
    let programs = std::env::temp_dir().join(format!("lattice-fake-agent-{}", std::process::id()));
    fake_claude(&programs);
    let explorer = Explorer::start_on("chat", &[], Some(&programs));
    let ingest = explorer.project.join(".lattice/ingest");
    std::fs::create_dir_all(&ingest).unwrap();
    let doc = serde_json::json!({
        "id": "doc-1", "source": "notes.md", "text": format!("sample excerpt {}", "a".repeat(5000))
    });
    std::fs::write(ingest.join("documents.jsonl"), format!("{doc}\n")).unwrap();
    assert_eq!(
        explorer.json("/api/documents?q=notes")["documents"],
        serde_json::json!([{"id":"doc-1","source":"notes.md"}])
    );

    let before = explorer.files();
    let origin = format!("http://{}", explorer.address);
    let own = [origin.as_str(), explorer.token.as_str(), "application/json"];
    let read = |name: &str| std::fs::read_to_string(programs.join(name)).unwrap();

    let agents = explorer.json("/api/agents");
    assert_eq!(agents["agents"][0]["id"], "claude", "{agents}");
    assert_eq!(agents["agents"][0]["consented"], false);

    let unasked = r#"{"agent":"claude","message":"How many classes?"}"#;
    let (status, body) = post(&explorer, "/api/chat/send", own, unasked);
    assert_eq!(status, 400);
    assert!(body.contains("agree first"), "{body}");

    let invalid =
        r#"{"agent":"claude","message":"Hi","consent":true,"settings":{"effort":"fastest"}}"#;
    let (status, body) = post(&explorer, "/api/chat/send", own, invalid);
    assert_eq!(status, 400);
    assert!(body.contains("effort"), "{body}");
    let missing = r#"{"agent":"claude","message":"Hi","references":[{"kind":"record","class":"Customer","id":"missing"}]}"#;
    let (status, body) = post(&explorer, "/api/chat/send", own, missing);
    assert_eq!(status, 400);
    assert!(body.contains("no longer available"), "{body}");

    let first = chat(
        &explorer,
        r#"{"agent":"claude","message":"How many classes?","consent":true,
            "settings":{"model":"sonnet","effort":"high"},
            "references":[{"kind":"class","name":"Customer"},{"kind":"document","id":"doc-1","source":"notes.md"}],
            "attachments":[{"name":"note.txt","text":"sample attachment"}]}"#,
    );
    let entries = serde_json::json!([
        {"kind": "you", "text": "How many classes?"},
        {"kind": "tool", "text": "list_schema"},
        {"kind": "text", "text": "Three classes."}
    ]);
    assert_eq!(first["entries"], entries);
    let prompt = read("prompt.txt");
    assert!(
        prompt.contains("sample excerpt") && prompt.contains(r#""truncated":true"#),
        "{prompt}"
    );
    assert!(!prompt.contains(&"a".repeat(4000)));
    assert!(prompt.contains("propose_changes") && prompt.contains("How many classes?"));
    assert!(
        prompt.contains("sample attachment") && prompt.contains("Customer"),
        "{prompt}"
    );
    let args = read("args.txt");
    assert!(
        args.contains("--model sonnet") && args.contains("--effort high"),
        "{args}"
    );
    assert!(args.contains("--strict-mcp-config") && !args.contains("--resume"));
    assert!(!args.contains("How many"), "the prompt is not an argument");

    let second = chat(&explorer, r#"{"agent":"claude","message":"And enums?"}"#);
    assert_eq!(second["entries"].as_array().unwrap().len(), 6);
    let args = read("args.txt");
    assert!(
        args.contains("--resume s-1") && args.contains("--effort high"),
        "{args}"
    );
    assert!(!read("prompt.txt").contains("propose_changes"));

    // Fork from the first answer, continue there, and go back to the original.
    assert_eq!(post(&explorer, "/api/chat/fork", own, "0").0, 400);
    assert_eq!(post(&explorer, "/api/chat/fork", own, "2").0, 200);
    let fork = explorer.json("/api/chat");
    assert_eq!(fork["entries"], entries);
    assert_eq!((&fork["branch"], &fork["branches"]), (&1.into(), &2.into()));
    chat(&explorer, r#"{"agent":"claude","message":"And links?"}"#);
    assert!(!read("args.txt").contains("--resume"));
    let prompt = read("prompt.txt");
    assert!(
        prompt.contains("Three classes.") && !prompt.contains("And enums?"),
        "{prompt}"
    );
    assert_eq!(post(&explorer, "/api/chat/branch", own, "2").0, 400);
    assert_eq!(post(&explorer, "/api/chat/branch", own, "0").0, 200);
    assert_eq!(explorer.json("/api/chat")["entries"], second["entries"]);

    let before_popup = explorer.json("/api/chat");
    let (status, opened) = post(
        &explorer,
        "/api/chat/open",
        own,
        r#"{"references":[
            {"kind":"attribute","class":"Customer","name":"email"},
            {"kind":"record","class":"Customer","id":"cust-ada","as_of":"2030-01-01T00:00:00Z"}
        ]}"#,
    );
    assert_eq!(status, 200, "{opened}");
    let opened: Value = serde_json::from_str(&opened).unwrap();
    let id = opened["session"].as_str().unwrap();
    let popup = chat_in(
        &explorer,
        r#"{"agent":"claude","message":"Compare the selection","settings":{"model":"opus","effort":"low"}}"#,
        Some(id),
    );
    assert_eq!(popup["entries"].as_array().unwrap().len(), 3);
    assert_eq!(popup["settings"]["model"], "opus");
    let args = read("args.txt");
    assert!(!args.contains("--resume"), "{args}");
    let prompt = read("prompt.txt");
    assert!(
        prompt.contains("historical snapshot")
            && prompt.contains("cust-ada")
            && prompt.contains("email"),
        "{prompt}"
    );
    assert_eq!(explorer.json("/api/chat"), before_popup);
    let config = args
        .split_once("--mcp-config ")
        .unwrap()
        .1
        .split_once(" --strict-mcp-config")
        .unwrap()
        .0;
    let config = std::path::Path::new(config.trim_matches('"'));
    assert!(std::fs::read_to_string(config)
        .unwrap()
        .contains("--read-only"));
    assert_eq!(
        post(
            &explorer,
            &format!("/api/chat/close?session={id}"),
            own,
            "{}"
        )
        .0,
        200
    );
    assert!(!config.exists());
    assert_eq!(explorer.json("/api/chat"), before_popup);
    assert_eq!(
        post(
            &explorer,
            &format!("/api/chat/send?session={id}"),
            own,
            "{}"
        )
        .0,
        404
    );

    assert_eq!(post(&explorer, "/api/chat/new", own, "{}").0, 200);
    let cleared = explorer.json("/api/chat");
    assert_eq!(cleared["entries"], serde_json::json!([]));
    assert_ne!(cleared["conversation"], second["conversation"]);
    assert_eq!(explorer.files(), before);
    let _ = std::fs::remove_dir_all(&programs);
}
