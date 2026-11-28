//! Tests for the printed output of `lattice diff`: the columns, the summary line, and the exit codes
//! for a bad `--fail-on` value and for a design that has errors.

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
    let dir = std::env::temp_dir().join(format!("lattice-diff-out-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder is made");
    dir
}

const OLD: &str = "name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    description: A buyer.\n    attributes:\n      name: {type: string, required: true}\n";

#[test]
fn the_columns_line_up_and_the_summary_uses_the_plural() {
    let dir = empty_folder("columns");
    let new = "name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    description: A buyer.\n    attributes:\n      phone: {type: string}\n";
    std::fs::write(dir.join("old.yaml"), OLD).expect("written");
    std::fs::write(dir.join("new.yaml"), new).expect("written");
    let (code, out, err) = run_in(&dir, &["diff", "old.yaml", "new.yaml"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("breaking  Customer.name   attribute removed\n"),
        "{out}"
    );
    assert!(
        out.contains("additive  Customer.phone  optional attribute added\n"),
        "{out}"
    );
    assert!(
        out.ends_with("2 changes: 1 breaking, 1 additive, 0 cosmetic\n"),
        "{out}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unknown_fail_on_value_is_a_usage_error() {
    let dir = empty_folder("bad-flag");
    std::fs::write(dir.join("old.yaml"), OLD).expect("written");
    let (code, _, err) = run_in(
        &dir,
        &["diff", "old.yaml", "old.yaml", "--fail-on", "additive"],
    );
    assert_eq!(code, 2, "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_old_design_with_errors_is_reported_and_exits_1() {
    let dir = empty_folder("old-errors");
    std::fs::write(
        dir.join("old.yaml"),
        "name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    relations:\n      team: {to: Custmer}\n",
    )
    .expect("written");
    std::fs::write(dir.join("new.yaml"), OLD).expect("written");
    let (code, out, _) = run_in(&dir, &["diff", "old.yaml", "new.yaml"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("error[LAT-E002]"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
