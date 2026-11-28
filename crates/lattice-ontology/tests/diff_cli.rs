//! Tests for `lattice diff` on the command line: the printed changes, and the exit codes.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs the binary in `dir`. Returns the exit code, stdout, and stderr.
fn run_in(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("the lattice binary runs");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// An empty folder for one test. Any earlier run's folder is cleared first.
fn empty_folder(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lattice-diff-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder is made");
    dir
}

const OLD: &str = "name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    description: A buyer.\n    attributes:\n      name: {type: string, required: true}\n";

#[test]
fn identical_designs_have_no_changes_and_exit_0() {
    let dir = empty_folder("same");
    std::fs::write(dir.join("old.yaml"), OLD).expect("written");
    std::fs::write(dir.join("new.yaml"), OLD).expect("written");
    let (code, out, err) = run_in(
        &dir,
        &["diff", "old.yaml", "new.yaml", "--fail-on", "breaking"],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out, "No changes.\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_additive_change_passes_even_with_fail_on_breaking() {
    let dir = empty_folder("additive");
    let new = OLD.replace(
        "      name: {type: string, required: true}\n",
        "      name: {type: string, required: true}\n      phone: {type: string}\n",
    );
    std::fs::write(dir.join("old.yaml"), OLD).expect("written");
    std::fs::write(dir.join("new.yaml"), new).expect("written");
    let (code, out, _) = run_in(
        &dir,
        &["diff", "old.yaml", "new.yaml", "--fail-on", "breaking"],
    );
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("additive  Customer.phone"), "{out}");
    assert!(
        out.ends_with("1 change: 0 breaking, 1 additive, 0 cosmetic\n"),
        "{out}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_breaking_change_exits_1_only_with_fail_on_breaking() {
    let dir = empty_folder("breaking");
    let new = OLD.replace("      name: {type: string, required: true}\n", "");
    std::fs::write(dir.join("old.yaml"), OLD).expect("written");
    std::fs::write(dir.join("new.yaml"), new).expect("written");
    let (code, out, _) = run_in(&dir, &["diff", "old.yaml", "new.yaml"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("breaking  Customer.name  attribute removed"),
        "{out}"
    );
    let (code, _, _) = run_in(
        &dir,
        &["diff", "old.yaml", "new.yaml", "--fail-on", "breaking"],
    );
    assert_eq!(code, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_names_its_ontology_file() {
    let dir = empty_folder("folders");
    std::fs::create_dir_all(dir.join("before")).expect("made");
    std::fs::create_dir_all(dir.join("after")).expect("made");
    std::fs::write(dir.join("before/ontology.yaml"), OLD).expect("written");
    std::fs::write(dir.join("after/ontology.yaml"), OLD).expect("written");
    let (code, out, _) = run_in(&dir, &["diff", "before", "after"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(out, "No changes.\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_new_design_with_errors_is_reported_and_exits_1() {
    let dir = empty_folder("errors");
    std::fs::write(dir.join("old.yaml"), OLD).expect("written");
    std::fs::write(
        dir.join("new.yaml"),
        "name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    relations:\n      team: {to: Custmer}\n",
    )
    .expect("written");
    let (code, out, _) = run_in(&dir, &["diff", "old.yaml", "new.yaml"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("error[LAT-E002]"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_file_is_a_usage_error() {
    let dir = empty_folder("missing");
    std::fs::write(dir.join("old.yaml"), OLD).expect("written");
    let (code, _, err) = run_in(&dir, &["diff", "old.yaml", "gone.yaml"]);
    assert_eq!(code, 2);
    assert!(err.contains("cannot read gone.yaml"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
