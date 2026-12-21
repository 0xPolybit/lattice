use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "lattice-ingest-formats-{}-{}",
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

const TRANSCRIPT: &str = "WEBVTT

NOTE Recorded on a call.

1
00:00:01.000 --> 00:00:04.000
<v Ada>Customer has an email.</v>

00:00:05.500 --> 00:00:07.000
<v Grace>Customer <b>places</b> Order.

00:00:08.000 --> 00:00:09.000
Lunch is at noon.
";

#[test]
fn webvtt_turns_keep_their_speaker_and_time() {
    let scratch = Scratch::new();
    let calls = scratch.path().join("calls");
    std::fs::create_dir_all(&calls).unwrap();
    std::fs::write(calls.join("standup.vtt"), TRANSCRIPT).unwrap();

    let (code, stdout, stderr) = run(scratch.path(), &["ingest", "calls"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let documents =
        std::fs::read_to_string(scratch.path().join(".lattice/ingest/documents.jsonl")).unwrap();
    assert!(
        documents.contains("[00:00:01] Ada: Customer has an email."),
        "{documents}"
    );
    assert!(
        documents.contains("[00:00:05] Grace: Customer places Order."),
        "{documents}"
    );
    assert!(
        documents.contains("[00:00:08] Lunch is at noon."),
        "{documents}"
    );
    assert!(!documents.contains("NOTE"), "{documents}");
    assert!(!documents.contains("<v "), "{documents}");
}

#[test]
fn a_transcript_drafts_classes_from_its_turns() {
    let scratch = Scratch::new();
    let calls = scratch.path().join("calls");
    std::fs::create_dir_all(&calls).unwrap();
    std::fs::write(calls.join("standup.vtt"), TRANSCRIPT).unwrap();
    let (code, _, stderr) = run(scratch.path(), &["ingest", "calls"]);
    assert_eq!(code, 0, "{stderr}");

    let (code, stdout, stderr) = run(scratch.path(), &["draft", "--min-support", "1"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let ontology = std::fs::read_to_string(scratch.path().join("draft/ontology.yaml")).unwrap();
    assert!(ontology.contains("  Customer:"), "{ontology}");
    assert!(ontology.contains("  Order:"), "{ontology}");
    let evidence = std::fs::read_to_string(scratch.path().join("draft/evidence.jsonl")).unwrap();
    assert!(evidence.contains("standup.vtt"), "{evidence}");
}

#[test]
fn a_file_without_the_webvtt_header_is_refused() {
    let scratch = Scratch::new();
    let calls = scratch.path().join("calls");
    std::fs::create_dir_all(&calls).unwrap();
    std::fs::write(
        calls.join("bad.vtt"),
        "00:00:01.000 --> 00:00:02.000\nHello\n",
    )
    .unwrap();

    let (code, _, stderr) = run(scratch.path(), &["ingest", "calls"]);
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("must start with WEBVTT"), "{stderr}");
}
