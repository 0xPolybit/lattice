use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "lattice-ingest-cli-{}-{}",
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

fn write_zip(path: &Path, entries: &[(&str, &str)]) {
    let file = std::fs::File::create(path).unwrap();
    let mut archive = zip::ZipWriter::new(file);
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, contents) in entries {
        archive.start_file(name, options).unwrap();
        archive.write_all(contents.as_bytes()).unwrap();
    }
    archive.finish().unwrap();
}

#[test]
fn ingest_command_writes_repeatable_document_jsonl() {
    let scratch = Scratch::new();
    let source = scratch.path().join("policies");
    std::fs::create_dir_all(source.join("hr")).unwrap();
    std::fs::write(source.join("hr/leave.md"), "Employees accrue leave.").unwrap();
    std::fs::write(source.join("ignore.yaml"), "ignored").unwrap();

    let (code, stdout, stderr) = run(scratch.path(), &["ingest", "policies", "--as", "documents"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Ingested 1 document(s)"), "{stdout}");
    let output = scratch.path().join(".lattice/ingest/documents.jsonl");
    let first = std::fs::read_to_string(&output).unwrap();
    let document: serde_json::Value = serde_json::from_str(first.trim()).unwrap();
    assert_eq!(document["id"], "doc:hr/leave.md");
    assert_eq!(document["text"], "Employees accrue leave.");

    let (code, stdout, stderr) = run(scratch.path(), &["ingest", "policies", "--as", "documents"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(std::fs::read_to_string(output).unwrap(), first);

    std::fs::create_dir(source.join("empty")).unwrap();
    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies/empty"]);
    assert_eq!(code, 2, "{stderr}");
    assert_eq!(
        std::fs::read_to_string(scratch.path().join(".lattice/ingest/documents.jsonl")).unwrap(),
        first
    );

    std::fs::write(source.join("notes.pdf"), "not supported yet").unwrap();
    let (code, _, stderr) = run(scratch.path(), &["ingest", "policies/notes.pdf"]);
    assert_eq!(code, 2, "{stderr}");
    assert_eq!(
        std::fs::read_to_string(scratch.path().join(".lattice/ingest/documents.jsonl")).unwrap(),
        first
    );
}

#[test]
fn ingest_project_root_skips_draft_bundles_and_temporary_draft_directories() {
    let scratch = Scratch::new();
    std::fs::write(scratch.path().join("policy.md"), "Customer has email.").unwrap();
    std::fs::create_dir_all(scratch.path().join("draft")).unwrap();
    std::fs::write(
        scratch.path().join("draft/report.md"),
        "Draft bundle content should not be ingested.",
    )
    .unwrap();
    std::fs::write(
        scratch.path().join("draft/evidence.jsonl"),
        r#"{"id":"draft:evidence","source":"draft","text":"Draft evidence."}"#,
    )
    .unwrap();
    std::fs::create_dir_all(scratch.path().join(".lattice-draft-tmp-stale")).unwrap();
    std::fs::write(
        scratch.path().join(".lattice-draft-tmp-stale/report.md"),
        "Stale temporary bundle content should not be ingested.",
    )
    .unwrap();

    let (code, stdout, stderr) = run(scratch.path(), &["ingest", "."]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Ingested 1 document(s)"), "{stdout}");
    let output =
        std::fs::read_to_string(scratch.path().join(".lattice/ingest/documents.jsonl")).unwrap();
    let documents: Vec<serde_json::Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(documents.len(), 1);
    assert_eq!(documents[0]["source"], "policy.md");
}

#[test]
fn ingest_reads_chatgpt_export_conversation_paths() {
    let scratch = Scratch::new();
    let export = scratch.path().join("chatgpt.zip");
    let conversations = r#"[
      {"id":"conversation-1","title":"Leave policy","current_node":"assistant-1","mapping":{
        "root":{"parent":null,"message":null},
        "user-1":{"parent":"root","message":{"author":{"role":"user"},"content":{"parts":["How much leave do employees get?"]}}},
        "assistant-1":{"parent":"user-1","message":{"author":{"role":"assistant"},"content":{"parts":["Employees receive 20 days."]}}}
      }}
    ]"#;
    write_zip(
        &export,
        &[
            ("conversations.json", conversations),
            ("message.html", "ignored"),
        ],
    );

    let (code, stdout, stderr) = run(
        scratch.path(),
        &["ingest", "chatgpt.zip", "--as", "chatgpt"],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Ingested 1 document(s)"), "{stdout}");
    let output =
        std::fs::read_to_string(scratch.path().join(".lattice/ingest/documents.jsonl")).unwrap();
    let document: serde_json::Value = serde_json::from_str(output.trim()).unwrap();
    assert_eq!(document["id"], "chatgpt:conversation-1");
    assert_eq!(document["metadata"]["title"], "Leave policy");
    assert_eq!(
        document["text"],
        "user: How much leave do employees get?\nassistant: Employees receive 20 days."
    );
}

#[test]
fn ingest_reads_slack_json_export_messages_and_threads() {
    let scratch = Scratch::new();
    let export = scratch.path().join("slack.zip");
    let messages = r#"[
      {"type":"message","user":"U1","text":"Policy question","ts":"1730000000.000001"},
      {"type":"message","user":"U2","text":"See the handbook","ts":"1730000001.000002","thread_ts":"1730000000.000001"}
    ]"#;
    write_zip(
        &export,
        &[
            (
                "users.json",
                r#"[{"id":"U1","name":"ada"},{"id":"U2","name":"lin"}]"#,
            ),
            ("channels/general/2024-10-27.json", messages),
            ("channels.json", r#"[{"id":"C1","name":"general"}]"#),
        ],
    );

    let (code, stdout, stderr) = run(scratch.path(), &["ingest", "slack.zip", "--as", "slack"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Ingested 1 document(s)"), "{stdout}");
    let output =
        std::fs::read_to_string(scratch.path().join(".lattice/ingest/documents.jsonl")).unwrap();
    let document: serde_json::Value = serde_json::from_str(output.trim()).unwrap();
    assert_eq!(document["id"], "slack:channels/general/2024-10-27.json");
    assert_eq!(
        document["text"],
        "[1730000000.000001] ada: Policy question\n[1730000001.000002] lin [thread 1730000000.000001]: See the handbook"
    );
}

#[test]
fn ingest_reads_a_git_revision_without_uncommitted_files() {
    let scratch = Scratch::new();
    let repository = scratch.path().join("repo");
    std::fs::create_dir(&repository).unwrap();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .arg("-C")
            .arg(&repository)
            .args(args)
            .output()
            .expect("git is installed");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    git(&["init"]);
    git(&["config", "user.name", "Lattice Test"]);
    git(&["config", "user.email", "lattice-test@example.org"]);
    std::fs::create_dir(repository.join("policies")).unwrap();
    std::fs::write(
        repository.join("policies/leave.md"),
        "Employees receive 20 days.",
    )
    .unwrap();
    git(&["add", "policies/leave.md"]);
    git(&["commit", "-m", "Add leave policy"]);
    std::fs::write(repository.join("uncommitted.md"), "This is not in HEAD.").unwrap();

    let (code, stdout, stderr) = run(
        scratch.path(),
        &["ingest", "repo", "--git", "--rev", "HEAD"],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Ingested 1 document(s)"), "{stdout}");
    let output =
        std::fs::read_to_string(scratch.path().join(".lattice/ingest/documents.jsonl")).unwrap();
    let document: serde_json::Value = serde_json::from_str(output.trim()).unwrap();
    assert_eq!(document["id"], "doc:policies/leave.md");
    assert_eq!(document["text"], "Employees receive 20 days.");
}

#[test]
fn failed_pdf_conversion_preserves_the_previous_ingest_file() {
    let scratch = Scratch::new();
    std::fs::write(scratch.path().join("policy.md"), "Customer has email.").unwrap();
    let (code, stdout, stderr) = run(scratch.path(), &["ingest", "."]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let output = scratch.path().join(".lattice/ingest/documents.jsonl");
    let original = std::fs::read_to_string(&output).unwrap();
    std::fs::write(scratch.path().join("broken.pdf"), "not a PDF").unwrap();

    let (code, _, stderr) = run(scratch.path(), &["ingest", "broken.pdf", "--as", "pdf"]);
    assert_eq!(code, 2, "{stderr}");
    assert_eq!(std::fs::read_to_string(output).unwrap(), original);
}

#[test]
fn empty_chatgpt_export_preserves_the_previous_ingest_file() {
    let scratch = Scratch::new();
    std::fs::write(scratch.path().join("policy.md"), "Customer has email.").unwrap();
    let (code, stdout, stderr) = run(scratch.path(), &["ingest", "."]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let output = scratch.path().join(".lattice/ingest/documents.jsonl");
    let original = std::fs::read_to_string(&output).unwrap();
    write_zip(
        &scratch.path().join("empty.zip"),
        &[("conversations.json", "[]")],
    );

    let (code, _, stderr) = run(scratch.path(), &["ingest", "empty.zip", "--as", "chatgpt"]);
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("no supported documents"), "{stderr}");
    assert_eq!(std::fs::read_to_string(output).unwrap(), original);
}
