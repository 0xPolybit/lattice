//! Tests for `lattice add` on the command line: the messages, the exit codes, and what is kept.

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
    let dir = std::env::temp_dir().join(format!("lattice-add-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder is made");
    dir
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// A folder holding a copy of the shop example, with no comments in it.
fn shop_copy(label: &str) -> PathBuf {
    let dir = empty_folder(label);
    std::fs::copy(fixture("shop-no-comments.yaml"), dir.join("ontology.yaml"))
        .expect("the fixture is copied");
    dir
}

#[test]
fn add_class_then_check_passes() {
    let dir = shop_copy("class");
    let (code, out, err) = run_in(&dir, &["add", "class", "Invoice"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("Added class Invoice to ontology.yaml."),
        "{out}"
    );
    let (code, out, _) = run_in(&dir, &["check"]);
    assert_eq!(code, 0, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn add_attr_then_check_passes() {
    let dir = shop_copy("attr");
    let (code, out, err) = run_in(&dir, &["add", "attr", "Order", "total:decimal:required"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Added attribute total to Order"), "{out}");
    let (code, out, _) = run_in(&dir, &["check"]);
    assert_eq!(code, 0, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn add_rel_then_check_passes() {
    let dir = shop_copy("rel");
    let (code, out, err) = run_in(
        &dir,
        &["add", "rel", "Order", "payer:Customer:one:required"],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, _) = run_in(&dir, &["check"]);
    assert_eq!(code, 0, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn add_with_a_bad_name_is_refused_and_the_file_is_unchanged() {
    let dir = shop_copy("bad-name");
    let original = std::fs::read(dir.join("ontology.yaml")).expect("the file is read");
    let (code, _, err) = run_in(&dir, &["add", "class", "invoice"]);
    assert_eq!(code, 2);
    assert!(err.contains("'invoice' is not a valid class name"), "{err}");
    assert!(err.contains("help: class names use CamelCase"), "{err}");
    assert!(err.contains("The file was not changed."), "{err}");
    assert_eq!(
        std::fs::read(dir.join("ontology.yaml")).expect("the file is read"),
        original
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn add_with_a_bad_spec_is_a_usage_error_before_the_file_is_read() {
    let dir = empty_folder("bad-spec");
    let (code, _, err) = run_in(&dir, &["add", "attr", "Order", "total"]);
    assert_eq!(code, 2);
    assert!(err.contains("name:type"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn add_to_a_file_with_errors_is_refused_with_the_report() {
    let dir = empty_folder("errors");
    std::fs::copy(fixture("shop-typo.yaml"), dir.join("ontology.yaml")).expect("copied");
    let (code, out, _) = run_in(&dir, &["add", "class", "Invoice"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("error[LAT-E002]"), "{out}");
    assert!(
        out.contains("lattice add did not change the file."),
        "{out}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn add_to_a_folder_without_an_ontology_file_is_a_usage_error() {
    let dir = empty_folder("missing");
    let (code, _, err) = run_in(&dir, &["add", "class", "Invoice"]);
    assert_eq!(code, 2);
    assert!(err.contains("cannot read or write ontology.yaml"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn add_will_not_change_a_link() {
    let dir = shop_copy("link");
    let target = dir.join("target.yaml");
    std::fs::rename(dir.join("ontology.yaml"), &target).expect("the file is moved");
    std::os::unix::fs::symlink(&target, dir.join("ontology.yaml")).expect("the link is made");
    let (code, _, err) = run_in(&dir, &["add", "class", "Invoice"]);
    assert_eq!(code, 2);
    assert!(err.contains("is a link to another file"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
