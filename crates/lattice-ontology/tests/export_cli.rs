//! Tests for `lattice export`: what goes to standard output, what goes to standard error, and the
//! exit codes.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lattice(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("lattice runs")
}

fn shop_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/shop")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// An empty folder under the temporary folder. Its name is unique to the test.
fn empty_folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lattice-export-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder is created");
    dir
}

/// A folder under the temporary folder that holds the design as `ontology.yaml`.
fn folder_with(name: &str, design: &str) -> PathBuf {
    let dir = empty_folder(name);
    std::fs::write(dir.join("ontology.yaml"), design).expect("the design is written");
    dir
}

/// A design with a pattern that JSON Schema reads differently from Rust.
const DIGITS: &str = r#"name: shop
version: 0.1.0
description: A test design.
classes:
  Code:
    description: A code.
    attributes:
      digits: {type: string, pattern: "^\\d+$"}
"#;

/// A design with a relation to a class that does not exist.
const UNKNOWN_CLASS: &str = r#"name: shop
version: 0.1.0
description: A test design.
classes:
  Order:
    description: An order.
    relations:
      customer: {to: Custmer, required: true}
"#;

#[test]
fn export_jsonschema_prints_the_golden_file_and_nothing_else() {
    let output = lattice(&shop_dir(), &["export", "jsonschema"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    let golden = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/export/shop.schema.json"),
    )
    .expect("the golden file is read");
    assert_eq!(text(&output.stdout), golden);
}

#[test]
fn an_unknown_format_is_a_usage_error() {
    let output = lattice(&shop_dir(), &["export", "pdf"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}

#[test]
fn export_owl_prints_the_golden_file_and_nothing_else() {
    let output = lattice(&shop_dir(), &["export", "owl"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    let golden = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/export/shop.owl.ttl"),
    )
    .expect("the golden file is read");
    assert_eq!(text(&output.stdout), golden);
}

/// A design without a namespace, which OWL needs.
const NO_NAMESPACE: &str = r#"name: shop
version: 0.1.0
description: A test design.
classes:
  Thing:
    description: A thing.
"#;

#[test]
fn a_design_without_a_namespace_is_refused_for_owl_and_writes_nothing() {
    let dir = folder_with("owl-no-namespace", NO_NAMESPACE);
    let output = lattice(&dir, &["export", "owl"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("LAT-E020"), "{stderr}");
    assert!(
        stderr.contains("lattice export did not write anything."),
        "{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_shacl_prints_the_golden_file_and_nothing_else() {
    let output = lattice(&shop_dir(), &["export", "shacl"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    let golden = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/export/shop.shacl.ttl"),
    )
    .expect("the golden file is read");
    assert_eq!(text(&output.stdout), golden);
}

#[test]
fn export_python_prints_the_golden_file_and_nothing_else() {
    let output = lattice(&shop_dir(), &["export", "python"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    let golden = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/export/shop.python.py"),
    )
    .expect("the golden file is read");
    assert_eq!(text(&output.stdout), golden);
}

#[test]
fn export_typescript_prints_the_golden_file_and_nothing_else() {
    let output = lattice(&shop_dir(), &["export", "typescript"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    let golden = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/export/shop.typescript.ts"),
    )
    .expect("the golden file is read");
    assert_eq!(text(&output.stdout), golden);
}

#[test]
fn export_markdown_prints_the_golden_file_and_nothing_else() {
    let output = lattice(&shop_dir(), &["export", "markdown"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    let golden = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/export/shop.md"),
    )
    .expect("the golden file is read");
    assert_eq!(text(&output.stdout), golden);
}

#[test]
fn a_refused_design_writes_nothing_to_standard_output() {
    let dir = folder_with("digits", DIGITS);
    let output = lattice(&dir, &["export", "jsonschema"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("LAT-E020"), "{stderr}");
    assert!(
        stderr.contains("lattice export did not write anything."),
        "{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_design_with_errors_writes_nothing_to_standard_output() {
    let dir = folder_with("unknown-class", UNKNOWN_CLASS);
    let output = lattice(&dir, &["export", "jsonschema"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    assert!(
        text(&output.stderr).contains("LAT-E002"),
        "{}",
        text(&output.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_without_a_design_is_a_usage_error() {
    let dir = empty_folder("no-design");
    let output = lattice(&dir, &["export", "jsonschema"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(
        text(&output.stderr).contains("cannot read"),
        "{}",
        text(&output.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
