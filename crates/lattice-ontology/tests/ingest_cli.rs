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
