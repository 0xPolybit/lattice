use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "lattice-import-list-{}-{}",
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

/// A blank project with a `Customer` class, and two customer files under `data/`.
fn project(scratch: &Scratch) -> PathBuf {
    let (code, stdout, stderr) = run(
        scratch.0.as_path(),
        &["init", "bookshop", "--template", "blank"],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let project = scratch.0.join("bookshop");
    for args in [
        vec!["add", "class", "Customer"],
        vec!["add", "attr", "Customer", "name:string"],
    ] {
        let (code, stdout, stderr) = run(&project, &args);
        assert_eq!(code, 0, "{stdout}{stderr}");
    }
    let data = project.join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("ada.csv"), "email,name\nada@example.org,Ada\n").unwrap();
    std::fs::write(
        data.join("grace.csv"),
        "email,name\ngrace@example.org,Grace\n",
    )
    .unwrap();
    project
}

#[test]
fn import_all_runs_each_entry_in_order() {
    let scratch = Scratch::new();
    let project = project(&scratch);
    std::fs::write(
        project.join("imports.json"),
        r#"{"imports": [
            {"file": "data/ada.csv", "as": "Customer", "id_column": "email"},
            {"file": "data/grace.csv", "as": "Customer", "id_column": "email", "map": {"name": "name"}}
        ]}"#,
    )
    .unwrap();

    let (code, stdout, stderr) = run(&project, &["import", "--all"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains("Ran 2 import(s) from imports.json."),
        "{stdout}"
    );
    let (code, stdout, stderr) = run(&project, &["query", "Customer"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains("Ada") && stdout.contains("Grace"),
        "{stdout}"
    );
}

#[test]
fn a_failing_entry_stops_the_list_and_keeps_earlier_entries() {
    let scratch = Scratch::new();
    let project = project(&scratch);
    std::fs::write(
        project.join("imports.json"),
        r#"{"imports": [
            {"file": "data/ada.csv", "as": "Customer", "id_column": "email"},
            {"file": "data/missing.csv", "as": "Customer", "id_column": "email"},
            {"file": "data/grace.csv", "as": "Customer", "id_column": "email"}
        ]}"#,
    )
    .unwrap();

    let (code, stdout, stderr) = run(&project, &["import", "--all"]);
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert!(stdout.contains("Stopped at entry 2 of 3"), "{stdout}");
    let (_, stdout, _) = run(&project, &["query", "Customer"]);
    assert!(stdout.contains("Ada"), "{stdout}");
    assert!(!stdout.contains("Grace"), "{stdout}");
}

#[test]
fn an_invalid_list_is_refused_before_any_import() {
    let scratch = Scratch::new();
    let project = project(&scratch);
    std::fs::write(
        project.join("imports.json"),
        r#"{"imports": [{"file": "data/ada.csv", "as": "Customer", "id_column": "email", "colour": "red"}]}"#,
    )
    .unwrap();

    let (code, _, stderr) = run(&project, &["import", "--all"]);
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("imports.json is not valid"), "{stderr}");
    let (_, stdout, _) = run(&project, &["query", "Customer"]);
    assert!(!stdout.contains("Ada"), "{stdout}");
}

#[test]
fn all_cannot_be_combined_with_a_single_file() {
    let scratch = Scratch::new();
    let project = project(&scratch);
    let (code, _, stderr) = run(&project, &["import", "--all", "data/ada.csv"]);
    assert_eq!(code, 2, "{stderr}");
}
