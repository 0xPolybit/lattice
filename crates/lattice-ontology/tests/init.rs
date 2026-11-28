//! Tests for `lattice init`: what it writes, and what it refuses to do.

use std::path::{Path, PathBuf};

use lattice_ontology::check_text;
use lattice_ontology::init::{self, InitError};

/// A folder for one test, removed when the test ends. The name includes the process id, so
/// test runs do not collide.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("lattice-init-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder can be made");
        Scratch(dir)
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

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

fn entry_count(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |entries| entries.count())
}

#[test]
fn the_shop_template_writes_a_project_that_checks_clean() {
    let scratch = Scratch::new("shop");
    let dir = init::create(scratch.path(), "my-shop", "shop").expect("the project is created");
    for file in [
        "ontology.yaml",
        "lattice.toml",
        ".gitignore",
        "data/.gitkeep",
    ] {
        assert!(dir.join(file).is_file(), "missing {file}");
    }
    let ontology = read(&dir.join("ontology.yaml"));
    assert!(ontology.starts_with("name: \"my-shop\"\n"), "{ontology}");
    let report = check_text(&ontology);
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
}

#[test]
fn the_blank_template_checks_clean_and_is_the_default() {
    assert_eq!(init::DEFAULT_TEMPLATE, "blank");
    let scratch = Scratch::new("blank");
    let dir = init::create(scratch.path(), "policy-kb", init::DEFAULT_TEMPLATE).expect("created");
    let report = check_text(&read(&dir.join("ontology.yaml")));
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
}

#[test]
fn a_numeric_name_is_kept_as_text() {
    let scratch = Scratch::new("numeric");
    let dir = init::create(scratch.path(), "2026", "blank").expect("created");
    let report = check_text(&read(&dir.join("ontology.yaml")));
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
}

#[test]
fn a_name_that_is_not_a_package_name_is_refused_and_nothing_is_written() {
    let scratch = Scratch::new("bad-name");
    let error = init::create(scratch.path(), "My Shop", "shop").unwrap_err();
    assert!(matches!(error, InitError::InvalidName(_)), "{error}");
    assert_eq!(entry_count(scratch.path()), 0);
}

#[test]
fn an_unknown_template_is_refused_and_the_choices_are_listed() {
    let scratch = Scratch::new("bad-template");
    let error = init::create(scratch.path(), "demo", "enterprise").unwrap_err();
    let message = error.to_string();
    assert!(message.contains("'enterprise'"), "{message}");
    assert!(message.contains("blank, shop"), "{message}");
    assert_eq!(entry_count(scratch.path()), 0);
}

#[test]
fn a_folder_with_files_in_it_is_left_alone() {
    let scratch = Scratch::new("not-empty");
    let existing = scratch.path().join("shop");
    std::fs::create_dir_all(&existing).expect("the folder is made");
    std::fs::write(existing.join("notes.txt"), "keep me").expect("the file is written");
    let error = init::create(scratch.path(), "shop", "blank").unwrap_err();
    assert!(matches!(error, InitError::NotEmpty(_)), "{error}");
    assert_eq!(read(&existing.join("notes.txt")), "keep me");
    assert!(!existing.join("ontology.yaml").exists());
}

#[test]
fn an_empty_folder_is_used() {
    let scratch = Scratch::new("empty");
    std::fs::create_dir_all(scratch.path().join("demo")).expect("the folder is made");
    assert!(init::create(scratch.path(), "demo", "blank").is_ok());
}

#[test]
fn the_shop_template_is_the_shop_example_with_the_name_filled_in() {
    let example =
        read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/shop/ontology.yaml"));
    let scratch = Scratch::new("matches-example");
    let dir = init::create(scratch.path(), "shop", "shop").expect("created");
    let made = read(&dir.join("ontology.yaml"));
    // Only the first line differs: the template quotes the name.
    let body = |text: &str| text.split_once('\n').map(|(_, rest)| rest.to_string());
    assert_eq!(body(&made), body(&example));
}
