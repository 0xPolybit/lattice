//! Tests for the `lattice` command line: exit codes and the printed output.

use std::path::{Path, PathBuf};
use std::process::Command;

fn lattice(args: &[&str]) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("the lattice binary runs");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

#[test]
fn check_passes_on_the_shop_example() {
    let (code, out) = lattice(&["check", "../../examples/shop"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.ends_with("0 errors, 0 warnings, 0 hints\n"), "{out}");
}

#[test]
fn check_fails_on_a_typo_and_prints_the_code_and_the_hint() {
    let (code, out) = lattice(&["check", "tests/fixtures/shop-typo.yaml"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("error[LAT-E002]"), "{out}");
    assert!(out.contains("help: did you mean 'Customer'?"), "{out}");
    assert!(out.ends_with("1 error, 0 warnings, 0 hints\n"), "{out}");
}

#[test]
fn a_missing_file_is_a_usage_error() {
    let (code, _) = lattice(&["check", "no-such-file.yaml"]);
    assert_eq!(code, 2);
}

/// Runs the binary with `dir` as the working folder. Returns the exit code and stdout.
fn lattice_in(dir: &Path, args: &[&str]) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("the lattice binary runs");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

/// An empty folder for one test. Any earlier run's folder is cleared first.
fn empty_folder(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lattice-cli-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder is made");
    dir
}

#[test]
fn init_then_check_works_from_the_command_line() {
    let dir = empty_folder("init-check");
    let (code, out) = lattice_in(&dir, &["init", "demo", "--template", "shop"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("Created demo/ from the shop template."),
        "{out}"
    );
    let (code, out) = lattice_in(&dir, &["check", "demo"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.ends_with("0 errors, 0 warnings, 0 hints\n"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn init_uses_the_blank_template_when_none_is_named() {
    let dir = empty_folder("init-default");
    let (code, out) = lattice_in(&dir, &["init", "policy-kb"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("from the blank template"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn init_with_a_bad_name_is_a_usage_error() {
    let dir = empty_folder("init-bad-name");
    let (code, _) = lattice_in(&dir, &["init", "My Shop"]);
    assert_eq!(code, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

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

/// The shop example folder, which checks clean.
fn shop_example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/shop")
}

#[test]
fn show_prints_the_whole_design_of_a_new_project() {
    let dir = empty_folder("show-all");
    let (code, out) = lattice_in(&dir, &["init", "demo", "--template", "shop"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = lattice_in(&dir.join("demo"), &["show"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.starts_with("demo 0.1.0\n"), "{out}");
    assert!(out.contains("\nOrder\n"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn show_with_a_class_name_prints_only_that_class() {
    let (code, out, err) = run_in(&shop_example(), &["show", "Order"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("Order\n"), "{out}");
    assert!(
        out.contains("    customer  -> Customer  exactly one\n"),
        "{out}"
    );
    assert!(!out.contains("Enums"), "{out}");
}

#[test]
fn show_with_a_misspelled_class_suggests_the_right_name() {
    let (code, _, err) = run_in(&shop_example(), &["show", "Ordr"]);
    assert_eq!(code, 2);
    assert!(
        err.contains("lattice: there is no class named 'Ordr' in ontology.yaml"),
        "{err}"
    );
    assert!(err.contains("help: did you mean 'Order'?"), "{err}");
}

#[test]
fn show_on_a_file_with_errors_lists_them_and_exits_1() {
    let dir = empty_folder("show-errors");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shop-typo.yaml"),
        dir.join("ontology.yaml"),
    )
    .expect("the fixture is copied");
    let (code, out, _) = run_in(&dir, &["show"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("error[LAT-E002]"), "{out}");
    assert!(out.ends_with("1 error, 0 warnings, 0 hints\n"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn show_without_an_ontology_file_is_a_usage_error() {
    let dir = empty_folder("show-missing");
    let (code, _, err) = run_in(&dir, &["show"]);
    assert_eq!(code, 2);
    assert!(err.contains("cannot read ontology.yaml"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
