//! Integration tests for package lock writing, format 2/3 behavior, and package verification.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use lattice_ontology::project::Project;
use lattice_ontology::report::load_file;
use std::io::Write;

fn scratch(label: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("lattice-pkg-lock-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("scratch folder is created");
    path
}

fn clean(path: PathBuf) {
    let _ = std::fs::remove_dir_all(path);
}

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

fn write_npm_package(root: &Path, name: &str, version: &str, ontology: &str) {
    let package = root.join("node_modules").join(name);
    std::fs::create_dir_all(package.join("ontology")).unwrap();
    std::fs::write(
        package.join("package.json"),
        serde_json::json!({
            "name": name,
            "version": version,
            "lattice": "ontology/ontology.yaml",
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(package.join("ontology/ontology.yaml"), ontology).unwrap();
}

const ALPHA_ONTOLOGY: &str =
    "name: alpha\nversion: 1.0.0\nclasses:\n  Alpha:\n    description: Alpha.\n";
const ZETA_ONTOLOGY: &str =
    "name: zeta\nversion: 1.0.0\nclasses:\n  Zeta:\n    description: Zeta.\n";

fn root_with_imports(imports: &str) -> String {
    format!("name: app\nversion: 0.1.0\nimports:\n{imports}classes:\n  App:\n    description: An app.\n")
}

#[test]
fn lock_upgrades_to_format_3_orders_packages_and_returns_to_format_2_or_no_lock() {
    let root = scratch("lifecycle");
    std::fs::create_dir_all(root.join("shared")).unwrap();
    std::fs::write(
        root.join("shared/ontology.yaml"),
        "name: shared\nversion: 1.0.0\nclasses:\n  Shared:\n    description: Shared.\n",
    )
    .unwrap();
    write_npm_package(&root, "alpha", "1.0.0", ALPHA_ONTOLOGY);
    write_npm_package(&root, "zeta", "1.0.0", ZETA_ONTOLOGY);
    let local_import = "  - path: shared/ontology.yaml\n";
    let zeta_import = "  - package: zeta\n    ecosystem: npm\n    version: \"^1.0.0\"\n";
    let alpha_import = "  - package: alpha\n    ecosystem: npm\n    version: \"^1.0.0\"\n";
    let lock_path = root.join("ontology.lock.json");

    std::fs::write(root.join("ontology.yaml"), root_with_imports(local_import)).unwrap();
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let local_only = std::fs::read(&lock_path).unwrap();
    let local_json: serde_json::Value = serde_json::from_slice(&local_only).unwrap();
    assert_eq!(local_json["format"], 2);
    assert!(local_json.get("packages").is_none());

    std::fs::write(
        root.join("ontology.yaml"),
        root_with_imports(&format!("{local_import}{zeta_import}")),
    )
    .unwrap();
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let mixed: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();
    assert_eq!(mixed["format"], 3);
    assert_eq!(mixed["imports"], local_json["imports"]);
    let names: Vec<&str> = mixed["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["zeta"]);

    std::fs::write(
        root.join("ontology.yaml"),
        root_with_imports(&format!("{local_import}{zeta_import}{alpha_import}")),
    )
    .unwrap();
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let both: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();
    assert_eq!(both["format"], 3);
    let names: Vec<&str> = both["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["alpha", "zeta"]);
    let (code, out, err) = run_in(&root, &["check"]);
    assert_eq!(code, 0, "{out}{err}");

    // Removing the package imports returns to the exact format 2 bytes from before.
    std::fs::write(root.join("ontology.yaml"), root_with_imports(local_import)).unwrap();
    let (code, out, _err) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("stale entry for package alpha"), "{out}");
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(std::fs::read(&lock_path).unwrap(), local_only);

    // Removing all imports removes the lock file.
    std::fs::write(root.join("ontology.yaml"), root_with_imports("")).unwrap();
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("imports nothing"), "{out}");
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!lock_path.exists());
    let (code, out, err) = run_in(&root, &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    clean(root);
}

#[test]
fn a_changed_installed_package_fails_normal_operations_until_lock_refreshes() {
    let root = scratch("changed-package");
    write_npm_package(
        &root,
        "acme-party",
        "1.0.0",
        "name: acme-party\nversion: 1.0.0\nclasses:\n  Party:\n    description: A party.\n",
    );
    std::fs::write(
        root.join("ontology.yaml"),
        "name: app\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: npm\n    version: \"^1.0.0\"\nclasses:\n  App:\n    description: An app.\n    relations:\n      party: {to: Party}\n",
    )
    .unwrap();
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let lock_path = root.join("ontology.lock.json");
    let locked = std::fs::read(&lock_path).unwrap();

    std::fs::write(
        root.join("node_modules/acme-party/ontology/ontology.yaml"),
        "name: acme-party\nversion: 1.0.0\nclasses:\n  Party:\n    description: A changed party.\n",
    )
    .unwrap();

    let loaded = load_file(&root.join("ontology.yaml")).expect("the project is read");
    assert!(loaded.report.has_errors());
    assert!(loaded.report.diagnostics.iter().any(|diagnostic| diagnostic
        .message
        .contains("content changed for package acme-party")));

    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("content changed for package acme-party"),
        "{out}"
    );
    let (code, out, _) = run_in(&root, &["show"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("content changed for package acme-party"),
        "{out}"
    );
    let (code, _, err) = run_in(&root, &["export", "markdown"]);
    assert_eq!(code, 1, "{err}");
    assert!(
        err.contains("content changed for package acme-party"),
        "{err}"
    );
    let (code, out, _) = run_in(&root, &["fmt"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("content changed for package acme-party"),
        "{out}"
    );
    let original = std::fs::read(root.join("ontology.yaml")).unwrap();
    let (code, out, _) = run_in(&root, &["add", "class", "Extra"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("content changed for package acme-party"),
        "{out}"
    );
    assert_eq!(std::fs::read(root.join("ontology.yaml")).unwrap(), original);
    assert_eq!(std::fs::read(&lock_path).unwrap(), locked);

    let project = Project::open(&root).expect("the project opens");
    assert!(project.report().has_errors());
    assert!(project.classes().is_err());

    // MCP check_schema uses the same resolution and reports the stale package without writing.
    let message = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"check_schema\",\"arguments\":{}}}\n";
    let mut child = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .arg("mcp")
        .current_dir(&root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("mcp starts");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(message.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let response: serde_json::Value =
        serde_json::from_slice(output.stdout.split(|byte| *byte == b'\n').next().unwrap()).unwrap();
    let text = response["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("content changed for package acme-party"),
        "{text}"
    );
    assert_eq!(std::fs::read(&lock_path).unwrap(), locked);

    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let refreshed = std::fs::read(&lock_path).unwrap();
    assert_ne!(refreshed, locked);
    let (code, out, err) = run_in(&root, &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    clean(root);
}

#[test]
fn package_dependencies_resolve_and_have_their_own_lock_entries() {
    let root = scratch("dependencies");
    write_npm_package(
        &root,
        "dep",
        "1.0.0",
        "name: dep\nversion: 1.0.0\nclasses:\n  DepTerm:\n    description: A dependency term.\n",
    );
    write_npm_package(
        &root,
        "consumer",
        "1.0.0",
        "name: consumer\nversion: 1.0.0\nimports:\n  - package: dep\n    ecosystem: npm\n    version: \"^1.0.0\"\nclasses:\n  Consumer:\n    description: A consumer.\n    relations:\n      dep: {to: DepTerm}\n",
    );
    std::fs::write(
        root.join("ontology.yaml"),
        "name: app\nversion: 0.1.0\nimports:\n  - package: consumer\n    ecosystem: npm\n    version: \"^1.0.0\"\nclasses:\n  App:\n    description: An app.\n    relations:\n      consumer: {to: Consumer}\n",
    )
    .unwrap();
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let lock_path = root.join("ontology.lock.json");
    let lock: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();
    let packages = lock["packages"].as_array().unwrap();
    let names: Vec<&str> = packages
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["consumer", "dep"]);
    let consumer_digest = packages[0]["digest"].as_str().unwrap().to_string();
    let dep_digest = packages[1]["digest"].as_str().unwrap().to_string();
    let (code, out, err) = run_in(&root, &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&root, &["show"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("DepTerm"), "{out}");

    std::fs::write(
        root.join("node_modules/dep/ontology/ontology.yaml"),
        "name: dep\nversion: 1.0.0\nclasses:\n  DepTerm:\n    description: A changed dependency term.\n",
    )
    .unwrap();
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("content changed for package dep"), "{out}");
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let refreshed: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();
    assert_eq!(refreshed["packages"][0]["digest"], consumer_digest);
    assert_ne!(refreshed["packages"][1]["digest"], dep_digest);
    clean(root);
}

#[test]
fn tampered_package_lock_entries_are_reported() {
    let root = scratch("tampered");
    write_npm_package(
        &root,
        "acme-party",
        "1.0.0",
        "name: acme-party\nversion: 1.0.0\nclasses:\n  Party:\n    description: A party.\n",
    );
    std::fs::write(
        root.join("ontology.yaml"),
        "name: app\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: npm\n    version: \"^1.0.0\"\nclasses:\n  App:\n    description: An app.\n",
    )
    .unwrap();
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let lock_path = root.join("ontology.lock.json");
    let original: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();

    let mut bad_digest = original.clone();
    bad_digest["packages"][0]["digest"] = serde_json::json!("blake3:0000");
    std::fs::write(&lock_path, serde_json::to_vec(&bad_digest).unwrap()).unwrap();
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("content changed for package acme-party"),
        "{out}"
    );

    let mut bad_version = original.clone();
    bad_version["packages"][0]["version"] = serde_json::json!("1.0.1");
    std::fs::write(&lock_path, serde_json::to_vec(&bad_version).unwrap()).unwrap();
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("version changed for package acme-party"),
        "{out}"
    );

    let mut missing = original.clone();
    missing["packages"] = serde_json::json!([]);
    std::fs::write(&lock_path, serde_json::to_vec(&missing).unwrap()).unwrap();
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("missing package entry for acme-party"),
        "{out}"
    );

    let mut stale = original;
    stale["packages"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "name": "ghost",
            "ecosystem": "npm",
            "version": "1.0.0",
            "digest": "blake3:0000",
        }));
    std::fs::write(&lock_path, serde_json::to_vec(&stale).unwrap()).unwrap();
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("stale entry for package ghost"), "{out}");
    clean(root);
}
