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

#[test]
fn fmt_rewrites_the_file_once_and_then_leaves_it_alone() {
    let dir = empty_folder("fmt-rewrite");
    std::fs::write(
        dir.join("ontology.yaml"),
        "version: 0.1.0\nname: \"shop\"\nclasses:\n  Customer:\n    description: A buyer\n",
    )
    .expect("the file is written");
    let (code, out, err) = run_in(&dir, &["fmt"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("Formatted ontology.yaml."), "{out}");
    assert_eq!(
        std::fs::read_to_string(dir.join("ontology.yaml")).expect("the file is read"),
        "name: shop\nversion: 0.1.0\n\nclasses:\n  Customer:\n    description: A buyer\n"
    );
    let (code, out, _) = run_in(&dir, &["fmt", "--check"]);
    assert_eq!(code, 0);
    assert!(out.contains("already formatted"), "{out}");
    assert_eq!(
        std::fs::read_dir(&dir).expect("the folder is read").count(),
        1,
        "a temporary file was left behind"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fmt_on_a_folder_without_an_ontology_file_is_a_usage_error() {
    let dir = empty_folder("fmt-missing");
    let (code, _, err) = run_in(&dir, &["fmt"]);
    assert_eq!(code, 2);
    assert!(err.contains("cannot read ontology.yaml"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fmt_refuses_a_comment_after_a_byte_order_mark_and_leaves_the_file_alone() {
    let dir = empty_folder("fmt-bom-comment");
    let original = "\u{feff}# header\nname: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    description: A buyer\n";
    std::fs::write(dir.join("ontology.yaml"), original).expect("the file is written");
    let (code, _, err) = run_in(&dir, &["fmt"]);
    assert_eq!(code, 2);
    assert!(err.contains("Line 1 has a '#'"), "{err}");
    assert_eq!(
        std::fs::read_to_string(dir.join("ontology.yaml")).expect("the file is read"),
        original
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn fmt_keeps_the_permissions_of_the_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = empty_folder("fmt-permissions");
    let path = dir.join("ontology.yaml");
    std::fs::write(
        &path,
        "version: 0.1.0\nname: shop\nclasses:\n  Customer: {}\n",
    )
    .expect("the file is written");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .expect("the permissions are set");
    let (code, out, err) = run_in(&dir, &["fmt"]);
    assert_eq!(code, 0, "{out}{err}");
    let mode = std::fs::metadata(&path)
        .expect("the file has metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn fmt_will_not_replace_a_link() {
    let dir = empty_folder("fmt-link");
    let target = dir.join("target.yaml");
    let original = "version: 0.1.0\nname: shop\nclasses:\n  Customer: {}\n";
    std::fs::write(&target, original).expect("the target is written");
    std::os::unix::fs::symlink(&target, dir.join("ontology.yaml")).expect("the link is made");
    let (code, _, err) = run_in(&dir, &["fmt"]);
    assert_eq!(code, 2);
    assert!(err.contains("is a link to another file"), "{err}");
    assert_eq!(
        std::fs::read_to_string(&target).expect("the target is read"),
        original
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn fmt_will_not_replace_a_file_that_has_two_names() {
    let dir = empty_folder("fmt-hard-link");
    let path = dir.join("ontology.yaml");
    let original = "version: 0.1.0\nname: shop\nclasses:\n  Customer: {}\n";
    std::fs::write(&path, original).expect("the file is written");
    std::fs::hard_link(&path, dir.join("other.yaml")).expect("the second name is made");
    let (code, _, err) = run_in(&dir, &["fmt"]);
    assert_eq!(code, 2);
    assert!(err.contains("more than one name"), "{err}");
    assert_eq!(
        std::fs::read_to_string(&path).expect("the file is read"),
        original
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fmt_check_reports_a_change_without_writing_it() {
    let dir = empty_folder("fmt-check");
    let original = "version: 0.1.0\nname: shop\nclasses:\n  Customer:\n    description: A buyer\n";
    std::fs::write(dir.join("ontology.yaml"), original).expect("the file is written");
    let (code, out, _) = run_in(&dir, &["fmt", "--check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("would change"), "{out}");
    assert_eq!(
        std::fs::read_to_string(dir.join("ontology.yaml")).expect("the file is read"),
        original
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fmt_refuses_a_file_with_a_comment_and_leaves_it_alone() {
    let dir = empty_folder("fmt-comment");
    let original =
        std::fs::read(shop_example().join("ontology.yaml")).expect("the shop example is read");
    std::fs::write(dir.join("ontology.yaml"), &original).expect("the copy is written");
    let (code, _, err) = run_in(&dir, &["fmt"]);
    assert_eq!(code, 2);
    assert!(err.contains("fmt cannot keep comments yet"), "{err}");
    assert_eq!(
        std::fs::read(dir.join("ontology.yaml")).expect("the file is read"),
        original
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fmt_refuses_a_file_with_errors_and_leaves_it_alone() {
    let dir = empty_folder("fmt-errors");
    let original =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shop-typo.yaml"))
            .expect("the fixture is read");
    std::fs::write(dir.join("ontology.yaml"), &original).expect("the copy is written");
    let (code, out, _) = run_in(&dir, &["fmt"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("error[LAT-E002]"), "{out}");
    assert!(
        out.contains("lattice fmt did not change the file."),
        "{out}"
    );
    assert_eq!(
        std::fs::read(dir.join("ontology.yaml")).expect("the file is read"),
        original
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_without_an_ontology_says_how_to_fix_it() {
    let dir = std::env::temp_dir().join(format!("lattice-empty-folder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .arg("check")
        .current_dir(&dir)
        .output()
        .expect("the lattice binary runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("lattice init"), "{stderr}");
}
