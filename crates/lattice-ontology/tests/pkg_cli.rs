//! Integration tests for `lattice pkg add`, `pkg check`, and `pkg update`.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "lattice-pkg-cli-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("scratch folder is created");
        Self(path)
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

fn run_in(dir: &Path, args: &[&str]) -> (i32, String, String) {
    run_in_env(dir, args, &[])
}

fn run_in_env(dir: &Path, args: &[&str], envs: &[(&str, &str)]) -> (i32, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lattice"));
    command.args(args).current_dir(dir);
    for (key, value) in envs {
        command.env(key, value);
    }
    let output = command.output().expect("the lattice binary runs");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn write_project(root: &Path, body: &str) {
    std::fs::write(root.join("ontology.yaml"), body).expect("project ontology is written");
}

fn write_npm_package(
    root: &Path,
    name: &str,
    version: &str,
    ontology: &str,
    mappings: Option<&str>,
) {
    let package = root.join("node_modules").join(name);
    std::fs::create_dir_all(package.join("ontology")).expect("package folder is created");
    let metadata = serde_json::json!({
        "name": name,
        "version": version,
        "lattice": "ontology/ontology.yaml",
    });
    std::fs::write(
        package.join("package.json"),
        serde_json::to_vec_pretty(&metadata).unwrap(),
    )
    .unwrap();
    std::fs::write(package.join("ontology/ontology.yaml"), ontology).unwrap();
    if let Some(mappings) = mappings {
        std::fs::write(package.join("ontology/mappings.yaml"), mappings).unwrap();
    }
}

const PARTY_ONTOLOGY: &str = "name: acme-cli-party
version: 2.1.0
enums:
  Membership:
    values: [active, paused]
classes:
  Party:
    description: A party.
    attributes:
      name: {type: string, required: true}
      membership: {type: Membership}
";

const APP_BODY: &str = "# project comment
name: app
version: 0.1.0
# classes comment
classes:
  # class comment
  App:
    description: An app.
    relations:
      party: {to: Party}
    attributes:
      membership: {type: Membership}
";

fn lock_json(root: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(root.join("ontology.lock.json")).unwrap()).unwrap()
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn visit(root: &Path, folder: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let mut entries: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap())
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                out.insert(format!("{rel}/"), Vec::new());
                visit(root, &path, out);
            } else {
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out);
    out
}

#[test]
fn add_defaults_to_exact_constraint_preserves_comments_and_locks_format_3() {
    let scratch = Scratch::new("add-exact");
    let root = scratch.path();
    write_npm_package(root, "acme-cli-party", "2.1.0", PARTY_ONTOLOGY, None);
    write_project(root, APP_BODY);

    let (code, out, err) = run_in(root, &["pkg", "add", "acme-cli-party"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("acme-cli-party"), "{out}");
    assert!(out.contains("npm"), "{out}");
    assert!(out.contains("2.1.0"), "{out}");
    assert!(out.contains("constraint '2.1.0'"), "{out}");
    assert!(out.contains("ontology.lock.json"), "{out}");

    let ontology = std::fs::read_to_string(root.join("ontology.yaml")).unwrap();
    for original in [
        "# project comment",
        "# classes comment",
        "# class comment",
        "name: app",
        "version: 0.1.0",
        "  App:",
        "    description: An app.",
        "      party: {to: Party}",
    ] {
        assert!(
            ontology.contains(original),
            "{original:?} missing in:\n{ontology}"
        );
    }
    assert!(ontology.contains("- package: acme-cli-party"), "{ontology}");
    assert!(ontology.contains("ecosystem: npm"), "{ontology}");
    assert!(ontology.contains("version: 2.1.0\n"), "{ontology}");

    let lock = lock_json(root);
    assert_eq!(lock["format"], 3);
    assert_eq!(lock["imports"], serde_json::json!([]));
    assert_eq!(lock["packages"][0]["name"], "acme-cli-party");
    assert_eq!(lock["packages"][0]["ecosystem"], "npm");
    assert_eq!(lock["packages"][0]["version"], "2.1.0");
    assert!(lock["packages"][0]["digest"]
        .as_str()
        .unwrap()
        .starts_with("blake3:"));

    let (code, out, err) = run_in(root, &["pkg", "check"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Package check passed"), "{out}");
    assert!(out.contains("acme-cli-party"), "{out}");

    // Adding the same package again is a refusal and changes neither file.
    let before_ontology = std::fs::read(root.join("ontology.yaml")).unwrap();
    let before_lock = std::fs::read(root.join("ontology.lock.json")).unwrap();
    let (code, out, err) = run_in(
        root,
        &["pkg", "add", "acme-cli-party", "--constraint", "^2.1.0"],
    );
    assert_ne!(code, 0, "{out}{err}");
    assert!(
        out.contains("already imported") || err.contains("already imported"),
        "{out}{err}"
    );
    assert_eq!(
        std::fs::read(root.join("ontology.yaml")).unwrap(),
        before_ontology
    );
    assert_eq!(
        std::fs::read(root.join("ontology.lock.json")).unwrap(),
        before_lock
    );
}

#[test]
fn add_with_explicit_caret_and_ecosystem_writes_the_given_constraint() {
    let scratch = Scratch::new("add-caret");
    let root = scratch.path();
    write_npm_package(
        root,
        "acme-cli-party",
        "2.9.3",
        PARTY_ONTOLOGY.replace("2.1.0", "2.9.3").as_str(),
        None,
    );
    write_project(root, APP_BODY);
    let (code, out, err) = run_in(
        root,
        &[
            "pkg",
            "add",
            "acme-cli-party",
            "--constraint",
            "^2.1.0",
            "--ecosystem",
            "npm",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let ontology = std::fs::read_to_string(root.join("ontology.yaml")).unwrap();
    assert!(ontology.contains("version: \"^2.1.0\""), "{ontology}");
    let lock = lock_json(root);
    assert_eq!(lock["format"], 3);
    assert_eq!(lock["packages"][0]["version"], "2.9.3");
    let (code, out, err) = run_in(root, &["check"]);
    assert_eq!(code, 0, "{out}{err}");
}

#[test]
fn add_rejects_mismatched_constraint_and_leaves_both_files_byte_identical() {
    let scratch = Scratch::new("add-mismatch");
    let root = scratch.path();
    write_npm_package(root, "acme-cli-party", "2.1.0", PARTY_ONTOLOGY, None);
    write_project(root, APP_BODY);
    let before_ontology = std::fs::read(root.join("ontology.yaml")).unwrap();
    let (code, out, _) = run_in(
        root,
        &["pkg", "add", "acme-cli-party", "--constraint", "^3.0.0"],
    );
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("does not satisfy version"), "{out}");
    assert!(out.contains("LAT-E009"), "{out}");
    assert_eq!(
        std::fs::read(root.join("ontology.yaml")).unwrap(),
        before_ontology
    );
    assert!(!root.join("ontology.lock.json").exists());

    // A malformed constraint is a usage error and also writes nothing.
    let (code, _out, err) = run_in(
        root,
        &["pkg", "add", "acme-cli-party", "--constraint", "latest"],
    );
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("not supported"), "{err}");
    assert_eq!(
        std::fs::read(root.join("ontology.yaml")).unwrap(),
        before_ontology
    );
    assert!(!root.join("ontology.lock.json").exists());
}

#[test]
fn add_refuses_a_bad_constraint_without_touching_an_existing_lock() {
    let scratch = Scratch::new("add-existing-lock");
    let root = scratch.path();
    write_npm_package(
        root,
        "acme-other-party",
        "2.1.0",
        "name: acme-other-party\nversion: 2.1.0\nclasses:\n  OtherParty:\n    description: Another party.\n",
        None,
    );
    write_project(
        root,
        "name: app\nversion: 0.1.0\nimports:\n  - package: acme-other-party\n    ecosystem: npm\n    version: \"^2.1.0\"\nclasses:\n  App:\n    description: An app.\n",
    );
    let (code, out, err) = run_in(root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let before_ontology = std::fs::read(root.join("ontology.yaml")).unwrap();
    let before_lock = std::fs::read(root.join("ontology.lock.json")).unwrap();
    write_npm_package(root, "acme-cli-party", "2.1.0", PARTY_ONTOLOGY, None);

    let (code, out, err) = run_in(
        root,
        &["pkg", "add", "acme-cli-party", "--constraint", "^3.0.0"],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("does not satisfy version"), "{out}");
    assert_eq!(
        std::fs::read(root.join("ontology.yaml")).unwrap(),
        before_ontology
    );
    assert_eq!(
        std::fs::read(root.join("ontology.lock.json")).unwrap(),
        before_lock
    );
}

#[test]
fn add_refuses_write_failure_without_changing_either_file() {
    let scratch = Scratch::new("add-write-failure");
    let root = scratch.path();
    write_npm_package(root, "acme-cli-party", "2.1.0", PARTY_ONTOLOGY, None);
    write_project(root, APP_BODY);
    let before_ontology = std::fs::read(root.join("ontology.yaml")).unwrap();
    // A directory at the lock path cannot be replaced.
    std::fs::create_dir(root.join("ontology.lock.json")).unwrap();
    let (code, _out, err) = run_in(root, &["pkg", "add", "acme-cli-party"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("not changed"), "{err}");
    assert_eq!(
        std::fs::read(root.join("ontology.yaml")).unwrap(),
        before_ontology
    );
    assert!(root.join("ontology.lock.json").is_dir());
}

#[test]
fn check_is_read_only_and_detects_changed_ontology_and_mappings() {
    let scratch = Scratch::new("check-change");
    let root = scratch.path();
    let mappings = "mappings:\n  - from: Party\n    to: Party.name\n    match: exact\n    evidence: \"glossary\"\n";
    write_npm_package(
        root,
        "acme-cli-party",
        "2.1.0",
        PARTY_ONTOLOGY,
        Some(mappings),
    );
    write_project(root, APP_BODY);
    let (code, out, err) = run_in(root, &["pkg", "add", "acme-cli-party"]);
    assert_eq!(code, 0, "{out}{err}");

    let before = snapshot(root);
    let (code, out, err) = run_in(root, &["pkg", "check"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(snapshot(root) == before, "pkg check changed project files");

    // A changed installed ontology is detected and nothing is written.
    let package_ontology = root.join("node_modules/acme-cli-party/ontology/ontology.yaml");
    let changed_ontology = PARTY_ONTOLOGY.replace("A party.", "A changed party.");
    std::fs::write(&package_ontology, &changed_ontology).unwrap();
    let before = snapshot(root);
    let (code, out, err) = run_in(root, &["pkg", "check"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.contains("content changed for package acme-cli-party"),
        "{out}"
    );
    assert!(out.contains("Package check failed"), "{out}");
    assert!(
        snapshot(root) == before,
        "failed pkg check changed project files"
    );

    // Refresh, then a changed mappings file is detected too.
    let (code, out, err) = run_in(root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(root, &["pkg", "check"]);
    assert_eq!(code, 0, "{out}{err}");
    std::fs::write(
        root.join("node_modules/acme-cli-party/ontology/mappings.yaml"),
        mappings.replace("glossary", "different glossary"),
    )
    .unwrap();
    let before = snapshot(root);
    let (code, out, err) = run_in(root, &["pkg", "check"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.contains("content changed for package acme-cli-party"),
        "{out}"
    );
    assert!(
        snapshot(root) == before,
        "failed pkg check changed project files"
    );
}

#[test]
fn check_reports_malformed_and_stale_locks_and_io_errors() {
    let scratch = Scratch::new("check-lock-errors");
    let root = scratch.path();
    write_npm_package(root, "acme-cli-party", "2.1.0", PARTY_ONTOLOGY, None);
    write_project(root, APP_BODY);
    let (code, out, err) = run_in(root, &["pkg", "add", "acme-cli-party"]);
    assert_eq!(code, 0, "{out}{err}");

    std::fs::write(root.join("ontology.lock.json"), "{ not json\n").unwrap();
    let (code, out, err) = run_in(root, &["pkg", "check"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("ontology.lock.json is invalid"), "{out}");

    let mut stale = lock_json_for_bad(root);
    stale["format"] = serde_json::json!(2);
    std::fs::write(
        root.join("ontology.lock.json"),
        serde_json::to_vec(&stale).unwrap(),
    )
    .unwrap();
    let (code, out, err) = run_in(root, &["pkg", "check"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("format 2"), "{out}");
    assert!(out.contains("missing package entries"), "{out}");

    // Recreate a valid lock, then make it stale by dropping the package entry.
    std::fs::remove_file(root.join("ontology.lock.json")).unwrap();
    let (code, out, err) = run_in(root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let mut stale = lock_json(root);
    stale["packages"] = serde_json::json!([]);
    std::fs::write(
        root.join("ontology.lock.json"),
        serde_json::to_vec(&stale).unwrap(),
    )
    .unwrap();
    let (code, out, err) = run_in(root, &["pkg", "check"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.contains("missing package entry for acme-cli-party"),
        "{out}"
    );

    // Missing project file and usage errors return 2.
    let missing = Scratch::new("check-missing");
    let (code, _out, err) = run_in(missing.path(), &["pkg", "check"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("cannot read"), "{err}");
    let (code, _out, err) = run_in(missing.path(), &["pkg", "bogus"]);
    assert_eq!(code, 2, "{err}");
    assert!(
        err.contains("unrecognized") || err.contains("Usage"),
        "{err}"
    );

    // PATH may be the ontology file itself.
    let file = root.join("ontology.yaml");
    let (code, out, err) = run_in(root, &["pkg", "check", file.to_str().unwrap()]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.contains("missing package entry for acme-cli-party"),
        "{out}"
    );
}

fn lock_json_for_bad(root: &Path) -> serde_json::Value {
    // Reads a fresh valid lock created by `lattice lock` without reusing the malformed bytes.
    let (code, out, err) = run_in(root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    lock_json(root)
}

/// Builds a project with two direct packages A and B, where A depends on dep, and returns it.
fn update_fixture() -> Scratch {
    let scratch = Scratch::new("update");
    let root = scratch.path();
    std::fs::create_dir_all(root.join("shared")).unwrap();
    std::fs::write(
        root.join("shared/ontology.yaml"),
        "name: shared\nversion: 1.0.0\nclasses:\n  Shared:\n    description: Shared.\n",
    )
    .unwrap();
    write_npm_package(
        root,
        "dep",
        "1.0.0",
        "name: dep\nversion: 1.0.0\nclasses:\n  Dep:\n    description: A dependency.\n",
        None,
    );
    write_npm_package(
        root,
        "consumer",
        "1.0.0",
        "name: consumer\nversion: 1.0.0\nimports:\n  - package: dep\n    ecosystem: npm\n    version: \"^1.0.0\"\nclasses:\n  Consumer:\n    description: A consumer.\n",
        None,
    );
    write_npm_package(
        root,
        "other",
        "1.0.0",
        "name: other\nversion: 1.0.0\nclasses:\n  Other:\n    description: Another package.\n",
        None,
    );
    write_project(
        root,
        "name: app\nversion: 0.1.0\nimports:\n  - path: shared/ontology.yaml\nclasses:\n  App:\n    description: An app.\n",
    );
    let (code, out, err) = run_in(root, &["pkg", "add", "consumer", "--constraint", "^1.0.0"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(root, &["pkg", "add", "other", "--constraint", "^1.0.0"]);
    assert_eq!(code, 0, "{out}{err}");
    scratch
}

#[test]
fn update_refreshes_target_and_transitive_entries_preserving_unrelated_files() {
    let scratch = update_fixture();
    let root = scratch.path();
    let before_ontology = std::fs::read(root.join("ontology.yaml")).unwrap();
    let before_lock = lock_json(root);
    let old_consumer = before_lock["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == "consumer")
        .unwrap()
        .clone();
    let old_dep = before_lock["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == "dep")
        .unwrap()
        .clone();
    let old_other = before_lock["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == "other")
        .unwrap()
        .clone();
    let old_digest = old_consumer["digest"].as_str().unwrap().to_string();
    let old_dep_digest = old_dep["digest"].as_str().unwrap().to_string();
    let (code, out, err) = run_in(root, &["pkg", "check"]);
    assert_eq!(code, 0, "{out}{err}");

    // Change the target's digest without changing its version and bump its dependency within range.
    write_npm_package(
        root,
        "consumer",
        "1.0.0",
        "name: consumer\nversion: 1.0.0\nimports:\n  - package: dep\n    ecosystem: npm\n    version: \"^1.0.0\"\nclasses:\n  Consumer:\n    description: A changed consumer.\n",
        None,
    );
    write_npm_package(
        root,
        "dep",
        "1.1.0",
        "name: dep\nversion: 1.1.0\nclasses:\n  Dep:\n    description: A newer dependency.\n",
        None,
    );
    let (code, out, err) = run_in(root, &["pkg", "update", "consumer"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Updated package 'consumer'"), "{out}");
    assert!(out.contains("version 1.0.0 -> 1.0.0"), "{out}");
    assert!(out.contains(&old_digest), "{out}");
    assert!(out.contains("Refreshed 2 package entry(ies)"), "{out}");
    assert_eq!(
        std::fs::read(root.join("ontology.yaml")).unwrap(),
        before_ontology
    );

    let lock = lock_json(root);
    let packages = lock["packages"].as_array().unwrap();
    let names: Vec<&str> = packages
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["consumer", "dep", "other"]);
    let consumer = packages
        .iter()
        .find(|entry| entry["name"] == "consumer")
        .unwrap();
    let dep = packages
        .iter()
        .find(|entry| entry["name"] == "dep")
        .unwrap();
    let other = packages
        .iter()
        .find(|entry| entry["name"] == "other")
        .unwrap();
    assert_ne!(consumer["digest"], old_consumer["digest"]);
    assert_eq!(consumer["version"], "1.0.0");
    assert_eq!(dep["version"], "1.1.0");
    assert_ne!(dep["digest"], old_dep_digest);
    assert_eq!(other, &old_other);
    assert_eq!(lock["imports"], before_lock["imports"]);

    let (code, out, err) = run_in(root, &["pkg", "check"]);
    assert_eq!(code, 0, "{out}{err}");

    // Running update again reports unchanged and keeps the lock bytes the same.
    let before_unchanged = std::fs::read(root.join("ontology.lock.json")).unwrap();
    let (code, out, err) = run_in(root, &["pkg", "update", "consumer"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("is unchanged"), "{out}");
    assert_eq!(
        std::fs::read(root.join("ontology.lock.json")).unwrap(),
        before_unchanged
    );
}

#[test]
fn update_refuses_a_version_outside_the_authored_constraint_without_writes() {
    let scratch = update_fixture();
    let root = scratch.path();
    write_npm_package(
        root,
        "consumer",
        "2.0.0",
        "name: consumer\nversion: 2.0.0\nclasses:\n  Consumer:\n    description: A major consumer.\n",
        None,
    );
    let before_ontology = std::fs::read(root.join("ontology.yaml")).unwrap();
    let before_lock = std::fs::read(root.join("ontology.lock.json")).unwrap();
    let (code, out, err) = run_in(root, &["pkg", "update", "consumer"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("does not satisfy version"), "{out}");
    assert!(out.contains("LAT-E009"), "{out}");
    assert!(out.contains("did not change"), "{out}");
    assert_eq!(
        std::fs::read(root.join("ontology.yaml")).unwrap(),
        before_ontology
    );
    assert_eq!(
        std::fs::read(root.join("ontology.lock.json")).unwrap(),
        before_lock
    );

    // A transitive package is not a direct import.
    let (code, out, err) = run_in(root, &["pkg", "update", "dep"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.contains("not a direct package import") || err.contains("not a direct package import"),
        "{out}{err}"
    );
    assert_eq!(
        std::fs::read(root.join("ontology.lock.json")).unwrap(),
        before_lock
    );
}

#[test]
fn errors_for_missing_packages_bad_metadata_and_unsupported_ecosystem_do_not_write() {
    let scratch = Scratch::new("errors");
    let root = scratch.path();
    write_project(root, APP_BODY);
    let before = std::fs::read(root.join("ontology.yaml")).unwrap();

    let (code, out, err) = run_in(root, &["pkg", "add", "not-installed-anywhere"]);
    assert_eq!(code, 1, "{out}{err}");
    let combined = format!("{out}{err}");
    assert!(
        combined.contains("cannot find installed package") || combined.contains("cannot load"),
        "{combined}"
    );
    assert!(combined.contains("install"), "{combined}");
    assert_eq!(std::fs::read(root.join("ontology.yaml")).unwrap(), before);
    assert!(!root.join("ontology.lock.json").exists());

    let (code, _out, err) = run_in(
        root,
        &[
            "pkg",
            "add",
            "not-installed-anywhere",
            "--ecosystem",
            "cargo",
        ],
    );
    assert_eq!(code, 2, "{err}");
    assert!(!root.join("ontology.lock.json").exists());

    // Metadata version and ontology version disagree.
    let mismatch =
        "name: acme-cli-party\nversion: 9.9.9\nclasses:\n  Party:\n    description: A party.\n";
    write_npm_package(root, "acme-cli-party", "2.1.0", mismatch, None);
    let (code, out, err) = run_in(root, &["pkg", "add", "acme-cli-party"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.contains("does not match its ontology top-level version"),
        "{out}"
    );
    assert_eq!(std::fs::read(root.join("ontology.yaml")).unwrap(), before);
    assert!(!root.join("ontology.lock.json").exists());
}

fn python_executable() -> Option<String> {
    if let Ok(value) = std::env::var("LATTICE_PYTHON") {
        if !value.trim().is_empty() {
            return Some(value);
        }
    }
    for candidate in ["python3", "python"] {
        let output = Command::new(candidate).arg("--version").output();
        if output.is_ok_and(|output| output.status.success()) {
            return Some(candidate.to_string());
        }
    }
    None
}

fn write_python_package(
    site: &Path,
    name: &str,
    version: &str,
    ontology_package: &str,
    ontology: &str,
) -> (String, String) {
    let package_dir = site.join(ontology_package);
    std::fs::create_dir_all(package_dir.join("ontology")).unwrap();
    std::fs::write(package_dir.join("ontology/ontology.yaml"), ontology).unwrap();
    let rel = format!("{ontology_package}/ontology/ontology.yaml");
    let dist_info = site.join(format!("{name}-{version}.dist-info"));
    std::fs::create_dir_all(&dist_info).unwrap();
    std::fs::write(
        dist_info.join("METADATA"),
        format!("Metadata-Version: 2.1\nName: {name}\nVersion: {version}\n"),
    )
    .unwrap();
    std::fs::write(
        dist_info.join("entry_points.txt"),
        format!("[lattice.ontology]\nontology = {rel}\n"),
    )
    .unwrap();
    std::fs::write(dist_info.join("RECORD"), format!("{rel}\n")).unwrap();
    (
        package_dir
            .join("ontology/ontology.yaml")
            .to_string_lossy()
            .into_owned(),
        rel,
    )
}

#[test]
fn python_package_add_check_and_update_work_offline_with_explicit_or_inferred_ecosystem() {
    let Some(python) = python_executable() else {
        return;
    };
    let scratch = Scratch::new("python");
    let root = scratch.path();
    let site = root.join("site");
    let ontology = "name: acme-py-cli\nversion: 1.0.0\nclasses:\n  PyThing:\n    description: A Python ontology class.\n";
    let (ontology_path, _rel) =
        write_python_package(&site, "acme-py-cli", "1.0.0", "acme_py_cli", ontology);
    write_project(
        root,
        "name: app\nversion: 0.1.0\nclasses:\n  App:\n    description: An app.\n    relations:\n      thing: {to: PyThing}\n",
    );
    let python_path = site.to_string_lossy().into_owned();
    let envs = [
        ("LATTICE_PYTHON", python.as_str()),
        ("PYTHONPATH", python_path.as_str()),
    ];
    let (code, out, err) = run_in_env(root, &["pkg", "add", "acme-py-cli"], &envs);
    assert_eq!(code, 0, "{out}{err}");
    let lock = lock_json(root);
    assert_eq!(lock["packages"][0]["ecosystem"], "pypi");
    assert_eq!(lock["packages"][0]["version"], "1.0.0");
    let (code, out, err) = run_in_env(root, &["pkg", "check"], &envs);
    assert_eq!(code, 0, "{out}{err}");

    std::fs::write(
        &ontology_path,
        "name: acme-py-cli\nversion: 1.0.0\nclasses:\n  PyThing:\n    description: A changed Python ontology class.\n",
    )
    .unwrap();
    let (code, out, err) = run_in_env(root, &["pkg", "check"], &envs);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.contains("content changed for package acme-py-cli"),
        "{out}"
    );
    let (code, out, err) = run_in_env(root, &["pkg", "update", "acme-py-cli"], &envs);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in_env(root, &["pkg", "check"], &envs);
    assert_eq!(code, 0, "{out}{err}");
}

#[test]
fn ambiguity_between_ecosystems_is_refused_until_explicit_ecosystem() {
    let Some(python) = python_executable() else {
        return;
    };
    let scratch = Scratch::new("ambiguous");
    let root = scratch.path();
    let site = root.join("site");
    write_npm_package(
        root,
        "acme-dual-cli",
        "1.0.0",
        "name: acme-dual-cli\nversion: 1.0.0\nclasses:\n  Dual:\n    description: An npm dual package.\n",
        None,
    );
    write_python_package(
        &site,
        "acme-dual-cli",
        "1.0.0",
        "acme_dual_cli",
        "name: acme-dual-cli\nversion: 1.0.0\nclasses:\n  Dual:\n    description: A pypi dual package.\n",
    );
    write_project(
        root,
        "name: app\nversion: 0.1.0\nclasses:\n  App:\n    description: An app.\n    relations:\n      dual: {to: Dual}\n",
    );
    let python_path = site.to_string_lossy().into_owned();
    let envs = [
        ("LATTICE_PYTHON", python.as_str()),
        ("PYTHONPATH", python_path.as_str()),
    ];
    let (code, out, err) = run_in_env(root, &["pkg", "add", "acme-dual-cli"], &envs);
    assert_eq!(code, 2, "{out}{err}");
    assert!(err.contains("both npm and pypi"), "{err}");
    assert!(err.contains("--ecosystem"), "{err}");
    assert!(!root.join("ontology.lock.json").exists());

    let (code, out, err) = run_in_env(
        root,
        &["pkg", "add", "acme-dual-cli", "--ecosystem", "npm"],
        &envs,
    );
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(lock_json(root)["packages"][0]["ecosystem"], "npm");

    let scratch = Scratch::new("ambiguous-pypi");
    let root = scratch.path();
    let site = root.join("site");
    write_npm_package(
        root,
        "acme-dual-cli",
        "1.0.0",
        "name: acme-dual-cli\nversion: 1.0.0\nclasses:\n  Dual:\n    description: An npm dual package.\n",
        None,
    );
    write_python_package(
        &site,
        "acme-dual-cli",
        "1.0.0",
        "acme_dual_cli",
        "name: acme-dual-cli\nversion: 1.0.0\nclasses:\n  Dual:\n    description: A pypi dual package.\n",
    );
    write_project(
        root,
        "name: app\nversion: 0.1.0\nclasses:\n  App:\n    description: An app.\n    relations:\n      dual: {to: Dual}\n",
    );
    let python_path = site.to_string_lossy().into_owned();
    let envs = [
        ("LATTICE_PYTHON", python.as_str()),
        ("PYTHONPATH", python_path.as_str()),
    ];
    let (code, out, err) = run_in_env(
        root,
        &["pkg", "add", "acme-dual-cli", "--ecosystem", "pypi"],
        &envs,
    );
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(lock_json(root)["packages"][0]["ecosystem"], "pypi");
}

fn run_mcp(dir: &Path, input: &str, envs: &[(&str, &str)]) -> (i32, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lattice"));
    command
        .arg("mcp")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in envs {
        command.env(key, value);
    }
    let mut child = command.spawn().expect("lattice mcp starts");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().expect("lattice mcp exits");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn mcp_keeps_its_tools_and_cannot_change_a_package_project() {
    let scratch = Scratch::new("mcp-package");
    let root = scratch.path();
    write_npm_package(root, "acme-cli-party", "2.1.0", PARTY_ONTOLOGY, None);
    write_project(root, APP_BODY);
    let (code, out, err) = run_in(root, &["pkg", "add", "acme-cli-party"]);
    assert_eq!(code, 0, "{out}{err}");
    let before = snapshot(root);

    let messages = [
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"pkg_add","arguments":{"name":"other"}}}),
        serde_json::json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"check_schema","arguments":{}}}),
    ];
    let input: String = messages
        .iter()
        .map(|message| format!("{}\n", serde_json::to_string(message).unwrap()))
        .collect();
    let (code, stdout, stderr) = run_mcp(root, &input, &[]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let responses: Vec<serde_json::Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses.len(), 4, "{stdout}");
    let tools = responses[1]["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "list_schema",
            "find_terms",
            "show_schema",
            "check_schema",
            "query_records",
            "find_duplicates",
            "export_schema",
            "draft_proposals",
            "run_questions",
            "read_questions",
            "propose_changes"
        ]
    );
    assert_eq!(responses[2]["error"]["code"], -32602);
    assert_eq!(responses[3]["result"]["isError"], false);
    assert!(snapshot(root) == before, "MCP changed the package project");
}
