//! Tests for the `lattice` command line: exit codes and the printed output.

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
