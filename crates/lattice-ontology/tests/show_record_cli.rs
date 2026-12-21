use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "lattice-show-record-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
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

fn shop(scratch: &Scratch) -> PathBuf {
    let (code, stdout, stderr) = run(&scratch.0, &["init", "bookshop", "--template", "blank"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let project = scratch.0.join("bookshop");
    for args in [
        vec!["add", "class", "Customer"],
        vec!["add", "attr", "Customer", "name:string"],
        vec!["add", "class", "Order"],
        vec!["add", "attr", "Order", "status:string"],
        vec!["add", "rel", "Order", "customer:Customer:one"],
        vec![
            "add",
            "record",
            "Customer",
            "c1",
            "--attrs",
            r#"{"name":"Ada"}"#,
        ],
        vec![
            "add",
            "record",
            "Order",
            "o1",
            "--attrs",
            r#"{"status":"paid"}"#,
        ],
        vec!["link", "Order", "o1", "customer", "c1"],
    ] {
        let (code, stdout, stderr) = run(&project, &args);
        assert_eq!(code, 0, "{args:?}: {stdout}{stderr}");
    }
    project
}

#[test]
fn show_record_lists_relations_and_the_records_that_link_to_it() {
    let scratch = Scratch::new();
    let project = shop(&scratch);

    let (code, stdout, stderr) = run(&project, &["show-record", "Order", "o1"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Order o1"), "{stdout}");
    assert!(stdout.contains("status: paid"), "{stdout}");
    assert!(stdout.contains("customer: c1 (Customer)"), "{stdout}");
    assert!(stdout.contains("Linked from: nothing"), "{stdout}");

    let (code, stdout, stderr) = run(&project, &["show-record", "Customer", "c1"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains("Linked from:\n  Order o1 (via customer)"),
        "{stdout}"
    );
}

#[test]
fn show_record_reports_missing_records_and_honours_as_of() {
    let scratch = Scratch::new();
    let project = shop(&scratch);

    let (code, _, stderr) = run(&project, &["show-record", "Order", "nope"]);
    assert_eq!(code, 1, "{stderr}");
    assert!(
        stderr.contains("no Order record with id 'nope'"),
        "{stderr}"
    );

    // The record was written after this cutoff, so it did not exist yet.
    let (code, _, stderr) = run(
        &project,
        &[
            "show-record",
            "Order",
            "o1",
            "--as-of",
            "2000-01-01T00:00:00Z",
        ],
    );
    assert_eq!(code, 1, "{stderr}");
}

#[test]
fn show_record_json_includes_the_links() {
    let scratch = Scratch::new();
    let project = shop(&scratch);

    let (code, stdout, stderr) = run(
        &project,
        &["show-record", "Customer", "c1", "--format", "json"],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    assert_eq!(value["record"]["id"], "c1");
    assert_eq!(value["linked_from"][0]["class"], "Order");
    assert_eq!(value["linked_from"][0]["relation"], "customer");
}

#[test]
fn show_record_uses_an_existing_index_and_does_not_build_one() {
    let scratch = Scratch::new();
    let project = shop(&scratch);
    let index = project.join(".lattice").join("records-index.bin");

    let (code, before, stderr) = run(
        &project,
        &["show-record", "Order", "o1", "--format", "json"],
    );
    assert_eq!(code, 0, "{before}{stderr}");
    assert!(
        !index.exists(),
        "show-record must not build the query index"
    );

    let (code, _, stderr) = run(
        &project,
        &[
            "query",
            "Order",
            "--where",
            "status=paid",
            "--format",
            "json",
        ],
    );
    assert_eq!(code, 0, "{stderr}");
    assert!(index.is_file(), "the equality query builds the index");

    let (code, after, stderr) = run(
        &project,
        &["show-record", "Order", "o1", "--format", "json"],
    );
    assert_eq!(code, 0, "{after}{stderr}");
    assert_eq!(after, before);
    let (code, _, _) = run(&project, &["show-record", "Order", "nope"]);
    assert_eq!(code, 1);
}
