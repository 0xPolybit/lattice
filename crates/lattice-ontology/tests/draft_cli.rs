use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "lattice-draft-cli-{}-{}",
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

fn run(dir: &Path, args: &[&str]) -> (i32, String, String) {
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

fn serve_requests(count: usize, response: String) -> (String, thread::JoinHandle<Vec<String>>) {
    serve_responses(vec![response; count])
}

fn serve_responses(responses: Vec<String>) -> (String, thread::JoinHandle<Vec<String>>) {
    serve_http_responses(responses.into_iter().map(|body| (200, body)).collect())
}

fn serve_http_responses(
    responses: Vec<(u16, String)>,
) -> (String, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        responses
            .into_iter()
            .map(|(status, response)| {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut buffer = [0; 4096];
                loop {
                    let read = stream.read(&mut buffer).unwrap();
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..read]);
                    let text = String::from_utf8_lossy(&request);
                    let Some((headers, body)) = text.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let content_length = headers
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length: ")
                                .and_then(|value| value.parse::<usize>().ok())
                        })
                        .unwrap_or_default();
                    if body.len() >= content_length {
                        break;
                    }
                }
                let request = String::from_utf8(request).unwrap();
                let status_text = match status {
                    200 => "OK",
                    400 => "Bad Request",
                    _ => "Error",
                };
                write!(
                    stream,
                    "HTTP/1.1 {status} {status_text}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response.len(),
                    response
                )
                .unwrap();
                request
            })
            .collect()
    });
    (endpoint, server)
}

#[test]
fn heuristic_draft_emits_valid_schema_and_verbatim_evidence() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(&source).unwrap();
    let text = "Customer has an email. Customer places Order.";
    std::fs::write(source.join("policy.md"), text).unwrap();

    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(
        scratch.path(),
        &[
            "draft",
            "--provider",
            "none",
            "--model",
            "unused-model",
            "--min-support",
            "1",
        ],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains("2 class, 1 attribute, and 1 relation"),
        "{stdout}"
    );

    let draft = scratch.path().join("draft");
    let ontology = std::fs::read_to_string(draft.join("ontology.yaml")).unwrap();
    assert!(ontology.contains("email: {type: string}"), "{ontology}");
    assert!(ontology.contains("places: {to: Order}"), "{ontology}");
    let (code, stdout, stderr) = run(scratch.path(), &["check", "draft/ontology.yaml"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let evidence = std::fs::read_to_string(draft.join("evidence.jsonl")).unwrap();
    assert!(!evidence.trim().is_empty());
    let mut proposal_ids = Vec::new();
    assert!(evidence.lines().all(|line| {
        let record: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(record["line"], 1);
        proposal_ids.push(record["proposal_id"].as_str().unwrap().to_string());
        text.contains(record["quote"].as_str().unwrap())
    }));
    assert!(proposal_ids.contains(&"class:Customer".to_string()));
    assert!(proposal_ids.contains(&"class:Order".to_string()));
    assert!(proposal_ids.contains(&"attribute:Customer:email".to_string()));
    assert!(proposal_ids.contains(&"relation:Customer:places:Order".to_string()));
    assert!(draft.join("rejected.jsonl").is_file());
    let report = std::fs::read_to_string(draft.join("report.md")).unwrap();
    assert!(report.contains("Provider: heuristic"));
    assert!(report.contains("- Model: none"), "{report}");
}

#[test]
fn unsafe_or_conflicting_proposals_are_rejected_and_schema_stays_valid() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("policy.md"),
        "Customer has an id. Customer owns Order. Customer owns Invoice.",
    )
    .unwrap();
    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(scratch.path(), &["draft", "--min-support", "1"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let draft = scratch.path().join("draft");
    let ontology = std::fs::read_to_string(draft.join("ontology.yaml")).unwrap();
    assert!(!ontology.contains("      id:"), "{ontology}");
    assert!(!ontology.contains("      owns:"), "{ontology}");
    let (code, stdout, stderr) = run(scratch.path(), &["check", "draft/ontology.yaml"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let rejected = std::fs::read_to_string(draft.join("rejected.jsonl")).unwrap();
    let rejected: Vec<serde_json::Value> = rejected
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rejected.len(), 3, "{rejected:?}");
    assert!(rejected.iter().any(|item| {
        item["id"] == "attribute:Customer:id"
            && item["reason"].as_str().unwrap().contains("reserved")
    }));
    assert_eq!(
        rejected
            .iter()
            .filter(|item| item["kind"] == "relation")
            .count(),
        2
    );
}

#[test]
fn attribute_and_relation_name_collision_is_rejected() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("policy.md"),
        "Customer has their places. Customer has your places. Customer places Order.",
    )
    .unwrap();
    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(scratch.path(), &["draft", "--min-support", "1"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let draft = scratch.path().join("draft");
    let ontology = std::fs::read_to_string(draft.join("ontology.yaml")).unwrap();
    let (code, stdout, stderr) = run(scratch.path(), &["check", "draft/ontology.yaml"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let rejected = std::fs::read_to_string(draft.join("rejected.jsonl")).unwrap();
    let rejected: Vec<serde_json::Value> = rejected
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rejected.len(), 2, "{rejected:?}");
    assert!(rejected.iter().all(|item| {
        item["reason"]
            .as_str()
            .unwrap()
            .contains("conflicts with another proposed member")
    }));
    assert!(!ontology.contains("      places:"), "{ontology}");
}

#[test]
fn class_extraction_handles_leading_words_multiword_names_acronyms_and_blank_lines() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("policy.md"),
        "The Customer has an email. THE CUSTOMER includes a phone. The Customer places Order. That Customer has their id. Customer has your id. Customer has no email. Customer has all data. Customer has that note. Which Order has whose date. Customer has all of the data. Customer has some of the notes. Customer has their own details. Customer has both names. Your account is open. Who owns Order? Another customer exists. Both customers exist.\n\nCredit Card has a number. Credit Card belongs to Customer.\nSKU has a code. HTTPS has a port. OAUTH has a token. An order is created. Every Account owns Order. I prefer an Account.\nCustomer\n\nInvoice",
    )
    .unwrap();
    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(scratch.path(), &["draft", "--min-support", "1"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let ontology = std::fs::read_to_string(scratch.path().join("draft/ontology.yaml")).unwrap();
    for class in [
        "Customer",
        "Order",
        "CreditCard",
        "SKU",
        "HTTPS",
        "OAUTH",
        "Account",
        "Invoice",
    ] {
        assert!(
            ontology.contains(&format!("  {class}:")),
            "{class}\n{ontology}"
        );
    }
    assert!(!ontology.contains("  An:"), "{ontology}");
    assert!(!ontology.contains("  The:"), "{ontology}");
    assert!(!ontology.contains("  Every:"), "{ontology}");
    assert!(!ontology.contains("  That:"), "{ontology}");
    assert!(!ontology.contains("  Which:"), "{ontology}");
    assert!(!ontology.contains("  Your:"), "{ontology}");
    assert!(!ontology.contains("  Who:"), "{ontology}");
    assert!(!ontology.contains("  Another:"), "{ontology}");
    assert!(!ontology.contains("  Both:"), "{ontology}");
    assert!(!ontology.contains("      their:"), "{ontology}");
    assert!(!ontology.contains("      no:"), "{ontology}");
    assert!(!ontology.contains("      all:"), "{ontology}");
    assert!(!ontology.contains("      that:"), "{ontology}");
    assert!(!ontology.contains("      whose:"), "{ontology}");
    assert!(!ontology.contains("      of:"), "{ontology}");
    assert!(!ontology.contains("      own:"), "{ontology}");
    assert!(!ontology.contains("      both:"), "{ontology}");
    assert!(!ontology.contains("      your:"), "{ontology}");
    assert!(
        ontology.contains("      data: {type: string}"),
        "{ontology}"
    );
    assert!(
        ontology.contains("      note: {type: string}"),
        "{ontology}"
    );
    assert!(
        ontology.contains("      date: {type: string}"),
        "{ontology}"
    );
    assert!(
        ontology.contains("      notes: {type: string}"),
        "{ontology}"
    );
    assert!(
        ontology.contains("      details: {type: string}"),
        "{ontology}"
    );
    assert!(
        ontology.contains("      names: {type: string}"),
        "{ontology}"
    );
    assert!(!ontology.contains("CustomerInvoice"), "{ontology}");
    assert!(
        ontology.contains("      number: {type: string}"),
        "{ontology}"
    );
    assert!(
        ontology.contains("      belongs_to: {to: Customer}"),
        "{ontology}"
    );
    assert!(
        ontology.contains("      code: {type: string}"),
        "{ontology}"
    );
    assert!(
        ontology.contains("      port: {type: string}")
            && ontology.contains("      token: {type: string}"),
        "{ontology}"
    );
    let rejected = std::fs::read_to_string(scratch.path().join("draft/rejected.jsonl")).unwrap();
    assert!(rejected.lines().any(|line| {
        let item: serde_json::Value = serde_json::from_str(line).unwrap();
        item["id"] == "attribute:Customer:id"
            && item["reason"].as_str().unwrap().contains("reserved")
    }));
}

#[test]
fn repeated_mentions_keep_distinct_document_support_and_deduplicate_evidence() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(&source).unwrap();
    for name in ["one.md", "two.md"] {
        std::fs::write(source.join(name), "Customer has email. Customer has email.").unwrap();
    }

    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(scratch.path(), &["draft", "--min-support", "2"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let draft = scratch.path().join("draft");
    let ontology = std::fs::read_to_string(draft.join("ontology.yaml")).unwrap();
    assert!(
        ontology.contains("Supported by 2 document(s)"),
        "{ontology}"
    );
    assert!(ontology.contains("email: {type: string}"), "{ontology}");

    let evidence = std::fs::read_to_string(draft.join("evidence.jsonl")).unwrap();
    let evidence: Vec<serde_json::Value> = evidence
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(evidence.len(), 4, "{evidence:?}");
    for proposal_id in ["class:Customer", "attribute:Customer:email"] {
        let matching: Vec<_> = evidence
            .iter()
            .filter(|item| item["proposal_id"] == proposal_id)
            .collect();
        assert_eq!(matching.len(), 2, "{proposal_id}: {matching:?}");
        assert_ne!(matching[0]["document_id"], matching[1]["document_id"]);
    }
}

#[test]
fn relation_targets_drop_a_trailing_sentence_stop_word() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("policy.md"),
        "The Customer places Order The next day. Customer places the Order. Customer belongs to their Order. Customer includes an Order.",
    )
    .unwrap();
    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(scratch.path(), &["draft", "--min-support", "1"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let ontology = std::fs::read_to_string(scratch.path().join("draft/ontology.yaml")).unwrap();
    assert!(ontology.contains("  Order:"), "{ontology}");
    assert!(ontology.contains("places: {to: Order}"), "{ontology}");
    assert!(ontology.contains("belongs_to: {to: Order}"), "{ontology}");
    assert!(ontology.contains("includes: {to: Order}"), "{ontology}");
    assert!(!ontology.contains("OrderThe"), "{ontology}");
    let (code, stdout, stderr) = run(scratch.path(), &["check", "draft/ontology.yaml"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
}

#[test]
fn no_class_candidates_report_error_without_writing_a_bundle() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("notes.md"),
        "the customer has an email address.",
    )
    .unwrap();

    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(
        scratch.path(),
        &["draft", "--provider", "none", "--min-support", "1"],
    );
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert!(
        stderr.contains("no class candidates were found"),
        "{stderr}"
    );
    assert!(!scratch.path().join("draft").exists());
}

#[test]
fn model_draft_counts_only_grounded_support_and_caches_responses() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("one.md"), "Customer has email.").unwrap();
    std::fs::write(source.join("two.md"), "Customer exists.").unwrap();
    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");

    let model_text = serde_json::json!({
        "classes": [{"name": "Customer", "quote": "Customer has email."}],
        "attributes": [{"class": "Customer", "name": "email", "type": "string", "quote": "Customer has email."}],
        "relations": []
    })
    .to_string();
    let response = serde_json::json!({
        "choices": [{"message": {"content": model_text}}]
    })
    .to_string();
    let (endpoint, server) = serve_requests(2, response);
    let args = [
        "draft",
        "--provider",
        "openai-compatible",
        "--base-url",
        endpoint.as_str(),
        "--model",
        "test-model",
        "--min-support",
        "2",
    ];

    let (code, stdout, stderr) = run(scratch.path(), &args);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests
        .iter()
        .all(|request| request.starts_with("POST /v1/chat/completions HTTP/1.1")));

    let draft = scratch.path().join("draft");
    assert!(!draft.join("ontology.yaml").exists());
    let rejected = std::fs::read_to_string(draft.join("rejected.jsonl")).unwrap();
    assert!(rejected.lines().any(|line| {
        let proposal: serde_json::Value = serde_json::from_str(line).unwrap();
        proposal["id"] == "class:Customer"
            && proposal["support"] == 1
            && proposal["reason"]
                .as_str()
                .unwrap()
                .contains("below --min-support 2")
    }));

    let (code, _, stderr) = run(scratch.path(), &args);
    assert_eq!(code, 2, "{stderr}");
    assert!(
        stderr.contains("draft folder already contains files"),
        "{stderr}"
    );
}

#[test]
fn model_draft_retries_one_invalid_response() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("policy.md"), "Customer has email.").unwrap();
    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");

    let model_text = serde_json::json!({
        "classes": [{"name": "Customer", "quote": "Customer has email."}],
        "attributes": [{"class": "Customer", "name": "email", "type": "string", "quote": "Customer has email."}],
        "relations": []
    })
    .to_string();
    let invalid_text = serde_json::json!({
        "classes": [{"name": "Customer", "quote": "Customer has\nemail."}],
        "attributes": [],
        "relations": []
    })
    .to_string();
    let invalid = serde_json::json!({
        "choices": [{"message": {"content": invalid_text}}]
    })
    .to_string();
    let valid = serde_json::json!({
        "choices": [{"message": {"content": model_text}}]
    })
    .to_string();
    let (endpoint, server) = serve_responses(vec![invalid, valid]);
    let args = [
        "draft",
        "--provider",
        "openai-compatible",
        "--base-url",
        endpoint.as_str(),
        "--model",
        "test-model",
        "--min-support",
        "1",
    ];

    let (code, stdout, stderr) = run(scratch.path(), &args);

    assert_eq!(code, 0, "{stdout}{stderr}");
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[1].contains("one physical source line"));
    let report = std::fs::read_to_string(scratch.path().join("draft/report.md")).unwrap();
    assert!(
        report.contains("Chunks skipped after invalid model output: 0"),
        "{report}"
    );
    let ontology = std::fs::read_to_string(scratch.path().join("draft/ontology.yaml")).unwrap();
    assert!(ontology.contains("email: {type: string}"), "{ontology}");
}

#[test]
fn declined_hosted_draft_sends_no_request_and_shows_the_endpoint() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("policy.md"), "Customer exists.").unwrap();
    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");

    let endpoint = "https://models.example.invalid/v1";
    let (code, stdout, stderr) = run(
        scratch.path(),
        &[
            "draft",
            "--provider",
            "openai-compatible",
            "--base-url",
            endpoint,
            "--model",
            "test-model",
            "--min-support",
            "1",
        ],
    );
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert!(
        stdout.contains("https://models.example.invalid/v1/chat/completions"),
        "{stdout}"
    );
    assert!(stderr.contains("no document text was sent"), "{stderr}");
    assert!(!scratch.path().join("draft").exists());
}

#[test]
fn model_provider_http_errors_return_exit_code_three_with_response_detail() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("policy.md"), "Customer exists.").unwrap();
    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");

    let (endpoint, server) = serve_http_responses(vec![(
        400,
        r#"{"error":{"message":"response_format is unsupported"}}"#.to_string(),
    )]);
    let (code, _, stderr) = run(
        scratch.path(),
        &[
            "draft",
            "--provider",
            "openai-compatible",
            "--base-url",
            &endpoint,
            "--model",
            "test-model",
            "--min-support",
            "1",
        ],
    );
    assert_eq!(code, 3, "{stderr}");
    assert!(stderr.contains("HTTP 400"), "{stderr}");
    assert!(
        stderr.contains("response_format is unsupported"),
        "{stderr}"
    );
    assert_eq!(server.join().unwrap().len(), 1);
}

#[test]
fn invalid_model_chunks_are_named_when_no_class_candidate_survives() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("policy.md"), "Customer exists.").unwrap();
    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");

    let invalid = serde_json::json!({
        "choices": [{"message": {"content": "not JSON"}}]
    })
    .to_string();
    let (endpoint, server) = serve_responses(vec![invalid.clone(), invalid]);
    let (code, _, stderr) = run(
        scratch.path(),
        &[
            "draft",
            "--provider",
            "openai-compatible",
            "--base-url",
            &endpoint,
            "--model",
            "test-model",
            "--min-support",
            "1",
        ],
    );
    assert_eq!(code, 2, "{stderr}");
    assert!(
        stderr.contains("no class candidates were found"),
        "{stderr}"
    );
    assert!(stderr.contains("policy.md:1"), "{stderr}");
    assert_eq!(server.join().unwrap().len(), 2);
}

#[test]
fn default_support_threshold_keeps_rejected_candidates_when_no_class_passes() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(&source).unwrap();
    for index in 0..5 {
        std::fs::write(
            source.join(format!("policy-{index}.md")),
            format!("Customer{index} exists."),
        )
        .unwrap();
    }
    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(scratch.path(), &["draft"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("lower --min-support"), "{stdout}");

    let draft = scratch.path().join("draft");
    assert!(!draft.join("ontology.yaml").exists());
    let rejected = std::fs::read_to_string(draft.join("rejected.jsonl")).unwrap();
    assert_eq!(rejected.lines().count(), 5, "{rejected}");
    let report = std::fs::read_to_string(draft.join("report.md")).unwrap();
    assert!(report.contains("Minimum support: 2"), "{report}");
    assert!(report.contains("no ontology was generated"), "{report}");

    let before = ["evidence.jsonl", "rejected.jsonl", "report.md"]
        .map(|name| std::fs::read(draft.join(name)).unwrap());

    let (code, _, stderr) = run(scratch.path(), &["draft", "--min-support", "1"]);
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("move or remove draft/"), "{stderr}");
    let after = ["evidence.jsonl", "rejected.jsonl", "report.md"]
        .map(|name| std::fs::read(draft.join(name)).unwrap());
    assert_eq!(before, after);
    std::fs::remove_dir_all(&draft).unwrap();
    let (code, stdout, stderr) = run(scratch.path(), &["draft", "--min-support", "1"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(draft.join("ontology.yaml").is_file());
}

#[test]
fn a_model_may_quote_descriptions_and_synonyms_but_not_make_them_up() {
    let scratch = Scratch::new();
    let (code, _, stderr) = run(scratch.path(), &["init", "library", "--template", "blank"]);
    assert_eq!(code, 0, "{stderr}");
    let project = scratch.path().join("library");
    let source = project.join("inbox");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("policy.md"),
        "A Member is a person who borrows books.\nA Member, also called a patron, has an email.\n",
    )
    .unwrap();
    // The rows of a table are read by rules, so they are never sent to the model.
    std::fs::write(source.join("books.csv"), "id,title\nb1,Emma\n").unwrap();
    let (code, _, stderr) = run(&project, &["ingest", "inbox"]);
    assert_eq!(code, 0, "{stderr}");

    let content = serde_json::json!({
        "classes": [{
            "name": "Member",
            "quote": "A Member is a person who borrows books.",
            "description": "A Member is a person who borrows books.",
            "synonyms": ["patron", "subscriber"]
        }],
        "attributes": [{
            "class": "Member", "name": "email", "type": "string",
            "quote": "has an email", "description": "Where to send reminders."
        }],
        "relations": []
    })
    .to_string();
    let response = serde_json::json!({"choices": [{"message": {"content": content}}]}).to_string();
    let (endpoint, server) = serve_requests(1, response);
    let (code, stdout, stderr) = run(
        &project,
        &[
            "draft",
            "--provider",
            "openai-compatible",
            "--base-url",
            &endpoint,
            "--model",
            "m",
        ],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(!server.join().unwrap()[0].contains("Emma"));

    let draft = std::fs::read_to_string(project.join("draft/ontology.yaml")).unwrap();
    assert!(
        draft.contains(r#"description: "A Member is a person who borrows books.""#),
        "{draft}"
    );
    assert!(draft.contains(r#"synonyms: ["patron"]"#), "{draft}");
    assert!(draft.contains("  Book:"), "{draft}");
    assert!(!draft.contains("reminders"), "{draft}");
    let rejected = std::fs::read_to_string(project.join("draft/rejected.jsonl")).unwrap();
    assert!(rejected.contains("subscriber") && rejected.contains("reminders"));

    let mut child = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(["review", "draft/", "--accept-all"])
        .current_dir(&project)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"y\n").unwrap();
    assert!(child.wait().unwrap().success());
    let ontology = std::fs::read_to_string(project.join("ontology.yaml")).unwrap();
    assert!(
        ontology.contains("A Member is a person who borrows books."),
        "{ontology}"
    );
    assert!(ontology.contains("patron"), "{ontology}");
}
