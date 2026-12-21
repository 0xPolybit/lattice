use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "lattice-review-memory-{}-{}",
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

fn run_with_input(dir: &Path, args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("lattice runs");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().expect("lattice finishes");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// `email` is supported by one document and `zip` by two, so review should show `zip` first.
fn project_with_two_supports(scratch: &Scratch) -> PathBuf {
    let (code, stdout, stderr) = run(scratch.path(), &["init", "bookshop", "--template", "blank"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let project = scratch.path().join("bookshop");
    let policies = project.join("policies");
    std::fs::create_dir_all(&policies).unwrap();
    std::fs::write(
        policies.join("a.md"),
        "Customer has an email. Customer has a zip.",
    )
    .unwrap();
    std::fs::write(policies.join("b.md"), "Customer has a zip.").unwrap();
    let (code, _, stderr) = run(&project, &["ingest", "policies"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(&project, &["draft", "--min-support", "1"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    project
}

#[test]
fn review_shows_the_best_supported_proposals_first() {
    let scratch = Scratch::new();
    let project = project_with_two_supports(&scratch);

    // Accept the class, then reject every member card.
    let (code, stdout, stderr) = run_with_input(
        &project,
        &["review", "draft/"],
        &format!("a\n{}", "r\n".repeat(10)),
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let zip = stdout.find("attribute Customer.zip").expect(&stdout);
    let email = stdout.find("attribute Customer.email").expect(&stdout);
    assert!(zip < email, "{stdout}");
}

#[test]
fn rejected_proposals_stay_out_of_a_later_draft() {
    let scratch = Scratch::new();
    let project = project_with_two_supports(&scratch);

    let (code, stdout, stderr) = run_with_input(
        &project,
        &["review", "draft/"],
        &format!("a\n{}", "r\n".repeat(10)),
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let remembered =
        std::fs::read_to_string(project.join(".lattice/review-rejections.jsonl")).unwrap();
    assert!(
        remembered.contains("attribute:Customer:email"),
        "{remembered}"
    );
    assert!(
        remembered.contains("attribute:Customer:zip"),
        "{remembered}"
    );

    std::fs::rename(project.join("draft"), project.join("draft-old")).unwrap();
    let (code, stdout, stderr) = run(&project, &["draft", "--min-support", "1"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let ontology = std::fs::read_to_string(project.join("draft/ontology.yaml")).unwrap();
    assert!(ontology.contains("Customer:"), "{ontology}");
    assert!(!ontology.contains("email:"), "{ontology}");
    assert!(!ontology.contains("zip:"), "{ontology}");
    let rejected = std::fs::read_to_string(project.join("draft/rejected.jsonl")).unwrap();
    assert!(
        rejected.contains("rejected in an earlier review"),
        "{rejected}"
    );
    assert!(
        stdout.contains("were rejected in an earlier review and left out"),
        "{stdout}"
    );
}
