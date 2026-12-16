//! Integration tests for package imports, discovery, constraints, collisions, and digests.

use std::path::{Path, PathBuf};
use std::process::Command;

use lattice_ontology::project::Project;

fn scratch(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "lattice-pkg-imports-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("scratch folder is created");
    path
}

fn clean(path: PathBuf) {
    let _ = std::fs::remove_dir_all(path);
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
    lattice_rel: &str,
    ontology: &str,
    mappings: Option<&str>,
) {
    let package = root.join("node_modules").join(name);
    let ontology_path = package.join(lattice_rel);
    if let Some(parent) = ontology_path.parent() {
        std::fs::create_dir_all(parent).expect("package ontology folder is created");
    }
    std::fs::create_dir_all(&package).expect("package folder is created");
    let metadata = serde_json::json!({
        "name": name,
        "version": version,
        "lattice": lattice_rel,
    });
    std::fs::write(
        package.join("package.json"),
        serde_json::to_vec_pretty(&metadata).unwrap(),
    )
    .expect("package.json is written");
    std::fs::write(&ontology_path, ontology).expect("package ontology is written");
    if let Some(mappings) = mappings {
        let mappings_path = ontology_path
            .parent()
            .expect("ontology has a parent")
            .join("mappings.yaml");
        std::fs::write(mappings_path, mappings).expect("package mappings are written");
    }
}

const PARTY_ONTOLOGY: &str = "name: acme-party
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

fn app_with_package(version: &str) -> String {
    format!(
        "name: app\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: npm\n    version: \"{version}\"\nclasses:\n  App:\n    description: An app.\n    relations:\n      party: {{to: Party}}\n    attributes:\n      membership: {{type: Membership}}\n"
    )
}

#[test]
fn an_npm_package_resolves_by_plain_name_and_locks_in_format_3() {
    let root = scratch("npm-resolve");
    write_npm_package(
        &root,
        "acme-party",
        "2.1.0",
        "ontology/ontology.yaml",
        PARTY_ONTOLOGY,
        None,
    );
    write_project(&root, &app_with_package("^2.1.0"));

    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("ontology.lock.json is missing"), "{out}");

    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let lock: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("ontology.lock.json")).unwrap()).unwrap();
    assert_eq!(lock["format"], 3);
    assert_eq!(lock["imports"], serde_json::json!([]));
    let packages = lock["packages"].as_array().unwrap();
    assert_eq!(packages.len(), 1);
    assert_eq!(packages[0]["name"], "acme-party");
    assert_eq!(packages[0]["ecosystem"], "npm");
    assert_eq!(packages[0]["version"], "2.1.0");
    let digest = packages[0]["digest"].as_str().unwrap();
    assert!(digest.starts_with("blake3:"), "{digest}");
    assert_eq!(digest.len(), 7 + 64);

    let (code, out, err) = run_in(&root, &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&root, &["fmt"]);
    assert_eq!(code, 0, "{out}{err}");
    let formatted = std::fs::read_to_string(root.join("ontology.yaml")).unwrap();
    assert!(formatted.contains("- package: acme-party"), "{formatted}");
    assert!(formatted.contains("ecosystem: npm"), "{formatted}");
    assert!(formatted.contains("version:"), "{formatted}");
    let (code, out, err) = run_in(&root, &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&root, &["show"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Party"), "{out}");
    assert!(out.contains("Membership"), "{out}");
    assert!(!out.contains("acme-party:Party"), "{out}");
    let (code, out, err) = run_in(&root, &["show", "Party"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("A party."), "{out}");
    let (code, out, err) = run_in(&root, &["export", "markdown"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("package `acme-party`"), "{out}");
    assert!(out.contains("npm"), "{out}");
    assert!(out.contains("^2.1.0"), "{out}");
    assert!(out.contains("### Party"), "{out}");

    let project = Project::open(&root).expect("the project opens");
    assert_eq!(project.classes().unwrap(), ["App", "Party"]);
    assert_eq!(project.enums().unwrap()[0].name, "Membership");
    clean(root);
}

#[test]
fn format_2_with_a_package_fails_clearly_and_format_4_is_refused() {
    let root = scratch("lock-formats");
    write_npm_package(
        &root,
        "acme-party",
        "2.1.0",
        "ontology/ontology.yaml",
        PARTY_ONTOLOGY,
        None,
    );
    write_project(&root, &app_with_package("^2.1.0"));
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let lock_path = root.join("ontology.lock.json");
    let good: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();

    std::fs::write(&lock_path, "{\"format\":2,\"imports\":[]}\n").unwrap();
    for output in [
        {
            let (code, out, _) = run_in(&root, &["check"]);
            assert_eq!(code, 1, "{out}");
            out
        },
        {
            let mut downgraded = good.clone();
            downgraded["format"] = serde_json::json!(2);
            std::fs::write(&lock_path, serde_json::to_vec(&downgraded).unwrap()).unwrap();
            let (code, out, _) = run_in(&root, &["check"]);
            assert_eq!(code, 1, "{out}");
            out
        },
    ] {
        assert!(output.contains("missing package entries"), "{output}");
        assert!(output.contains("acme-party"), "{output}");
        assert!(output.contains("lattice lock"), "{output}");
    }

    let mut future = good.clone();
    future["format"] = serde_json::json!(4);
    std::fs::write(&lock_path, serde_json::to_vec(&future).unwrap()).unwrap();
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("unsupported format version"), "{out}");
    assert!(out.contains("4"), "{out}");
    clean(root);
}

#[test]
fn formatting_and_crlf_changes_preserve_the_digest_and_semantic_or_mapping_changes_alter_it() {
    let root = scratch("digest");
    let ontology = "name: acme-party\nversion: 2.1.0\n\nenums:\n  Membership:\n    values: [active, paused]\n\nclasses:\n  Party:\n    description: A party.\n    attributes:\n      name: {type: string, required: true}\n      membership: {type: Membership}\n";
    let mappings = "mappings:\n  - from: Party\n    to: Party.name\n    match: exact\n    evidence: \"the party glossary\"\n";
    write_npm_package(
        &root,
        "acme-party",
        "2.1.0",
        "ontology/ontology.yaml",
        ontology,
        Some(mappings),
    );
    write_project(&root, &app_with_package("^2.1.0"));
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let lock_path = root.join("ontology.lock.json");
    let first: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();
    let first_digest = first["packages"][0]["digest"].as_str().unwrap().to_string();

    // Comments, different spacing, top-level key order, and CRLF are formatting only.
    let formatted = "# comment\r\nclasses:\r\n  Party:\r\n    description: A party.\r\n    attributes:\r\n      name: {type: string, required: true}\r\n      membership: {type: Membership}\r\nversion: 2.1.0\r\nname: acme-party\r\nenums:\r\n  Membership:\r\n    values: [active, paused]\r\n";
    let formatted_mappings =
        "mappings:\r\n  - evidence: \"the party glossary\"\r\n    match: exact\r\n    to: Party.name\r\n    from: Party\r\n";
    let package = root.join("node_modules/acme-party");
    std::fs::write(package.join("ontology/ontology.yaml"), formatted).unwrap();
    std::fs::write(package.join("ontology/mappings.yaml"), formatted_mappings).unwrap();
    let (code, out, err) = run_in(&root, &["check"]);
    assert_eq!(code, 0, "{out}{err}");

    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let second: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();
    assert_eq!(second["packages"][0]["digest"], first_digest);

    // A semantic term change alters the digest and fails the existing lock.
    let semantic = formatted.replace("A party.", "A buying party.");
    let semantic = semantic.replace("required: true", "required: false");
    std::fs::write(package.join("ontology/ontology.yaml"), semantic).unwrap();
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("content changed for package acme-party"),
        "{out}"
    );
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let third: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();
    assert_ne!(third["packages"][0]["digest"], first_digest);

    // Mapping evidence changes alter the digest too.
    let changed_mappings = formatted_mappings.replace("party glossary", "sales handbook");
    std::fs::write(package.join("ontology/mappings.yaml"), changed_mappings).unwrap();
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("content changed for package acme-party"),
        "{out}"
    );
    clean(root);
}

#[test]
fn exact_and_caret_constraints_and_zero_versions_are_enforced() {
    let cases = [
        ("2.1.0", "2.1.0", true),
        ("2.1.1", "2.1.0", false),
        ("2.1.0", "^2.1.0", true),
        ("2.9.9", "^2.1.0", true),
        ("3.0.0", "^2.1.0", false),
        ("2.0.9", "^2.1.0", false),
        ("0.2.3", "^0.2.0", true),
        ("0.3.0", "^0.2.3", false),
        ("0.0.3", "^0.0.3", true),
        ("0.0.4", "^0.0.3", false),
    ];
    for (index, (version, constraint, passes)) in cases.iter().enumerate() {
        let root = scratch(&format!("constraints-{index}"));
        let ontology = format!(
            "name: acme-party\nversion: {version}\nclasses:\n  Party:\n    description: A party.\n"
        );
        write_npm_package(
            &root,
            "acme-party",
            version,
            "ontology/ontology.yaml",
            &ontology,
            None,
        );
        write_project(
            &root,
            &format!(
                "name: app\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: npm\n    version: \"{constraint}\"\nclasses:\n  App:\n    description: An app.\n    relations:\n      party: {{to: Party}}\n"
            ),
        );
        let (code, out, _) = run_in(&root, &["check"]);
        if *passes {
            assert_eq!(code, 1, "{version} {constraint}: {out}");
            assert!(out.contains("ontology.lock.json is missing"), "{out}");
            let (code, out, err) = run_in(&root, &["lock"]);
            assert_eq!(code, 0, "{version} {constraint}: {out}{err}");
        } else {
            assert_eq!(code, 1, "{version} {constraint}: {out}");
            assert!(
                out.contains("does not satisfy version")
                    || out.contains("conflicting version constraints"),
                "{version} {constraint}: {out}"
            );
            assert!(!root.join("ontology.lock.json").exists());
        }
        clean(root);
    }
}

#[test]
fn unsupported_constraints_and_embedded_imports_are_refused() {
    let root = scratch("invalid-constraints");
    write_npm_package(
        &root,
        "acme-party",
        "2.1.0",
        "ontology/ontology.yaml",
        PARTY_ONTOLOGY,
        None,
    );
    for constraint in [
        "^2.1.0-beta.1",
        "2.x",
        "*",
        "^2 || ^3",
        "latest",
        "git+https://example.org/acme-party.git",
        ">=2.0.0",
    ] {
        write_project(&root, &app_with_package(constraint));
        let (code, out, _) = run_in(&root, &["check"]);
        assert_eq!(code, 1, "{constraint}: {out}");
        assert!(out.contains("version constraint"), "{constraint}: {out}");
        assert!(!root.join("ontology.lock.json").exists(), "{constraint}");
    }
    clean(root);

    let root = scratch("package-local");
    let package = "name: acme-party\nversion: 2.1.0\nimports:\n  - path: ../shared.yaml\nclasses:\n  Party:\n    description: A party.\n";
    write_npm_package(
        &root,
        "acme-party",
        "2.1.0",
        "ontology/ontology.yaml",
        package,
        None,
    );
    write_project(&root, &app_with_package("^2.1.0"));
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("may import only packages"), "{out}");
    assert!(out.contains("local import"), "{out}");
    clean(root);

    let root = scratch("package-git");
    let package = "name: acme-party\nversion: 2.1.0\nimports:\n  - git: https://example.org/shared.git\n    rev: 0123456789abcdef0123456789abcdef01234567\n    path: ontology.yaml\nclasses:\n  Party:\n    description: A party.\n";
    write_npm_package(
        &root,
        "acme-party",
        "2.1.0",
        "ontology/ontology.yaml",
        package,
        None,
    );
    write_project(&root, &app_with_package("^2.1.0"));
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("may import only packages"), "{out}");
    assert!(out.contains("Git import"), "{out}");
    clean(root);
}

#[test]
fn conflicting_constraints_and_conflicting_versions_name_both_importing_paths() {
    let root = scratch("constraint-conflict");
    write_npm_package(
        &root,
        "acme-party",
        "2.1.0",
        "ontology/ontology.yaml",
        PARTY_ONTOLOGY,
        None,
    );
    std::fs::create_dir_all(root.join("child")).unwrap();
    write_project(
        &root,
        "name: app\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: npm\n    version: \"2.1.0\"\n  - path: child/ontology.yaml\nclasses:\n  App:\n    description: An app.\n",
    );
    std::fs::write(
        root.join("child/ontology.yaml"),
        "name: child\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: npm\n    version: \"2.0.0\"\nclasses:\n  Child:\n    description: A child.\n",
    )
    .unwrap();
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("conflicting version constraints"), "{out}");
    assert!(out.contains("ontology.yaml"), "{out}");
    assert!(out.contains("child/ontology.yaml"), "{out}");
    clean(root);

    let root = scratch("version-conflict");
    write_npm_package(
        &root,
        "acme-party",
        "2.1.0",
        "ontology/ontology.yaml",
        PARTY_ONTOLOGY,
        None,
    );
    std::fs::create_dir_all(root.join("child")).unwrap();
    write_project(
        &root,
        "name: app\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: npm\n    version: \"^2.1.0\"\n  - path: child/ontology.yaml\nclasses:\n  App:\n    description: An app.\n",
    );
    std::fs::write(
        root.join("child/ontology.yaml"),
        "name: child\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: npm\n    version: \"^2.2.0\"\nclasses:\n  Child:\n    description: A child.\n",
    )
    .unwrap();
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("does not satisfy version"), "{out}");
    assert!(out.contains("ontology.yaml"), "{out}");
    assert!(out.contains("child/ontology.yaml"), "{out}");
    clean(root);
}

#[test]
fn package_cycles_are_refused_and_named() {
    let root = scratch("cycle");
    write_npm_package(
        &root,
        "alpha",
        "1.0.0",
        "ontology/ontology.yaml",
        "name: alpha\nversion: 1.0.0\nimports:\n  - package: beta\n    ecosystem: npm\n    version: \"^1.0.0\"\nclasses:\n  Alpha:\n    description: Alpha.\n",
        None,
    );
    write_npm_package(
        &root,
        "beta",
        "1.0.0",
        "ontology/ontology.yaml",
        "name: beta\nversion: 1.0.0\nimports:\n  - package: alpha\n    ecosystem: npm\n    version: \"^1.0.0\"\nclasses:\n  Beta:\n    description: Beta.\n",
        None,
    );
    write_project(
        &root,
        "name: app\nversion: 0.1.0\nimports:\n  - package: alpha\n    ecosystem: npm\n    version: \"^1.0.0\"\nclasses:\n  App:\n    description: An app.\n",
    );
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("package import cycle"), "{out}");
    assert!(out.contains("alpha -> beta -> alpha"), "{out}");
    assert!(!root.join("ontology.lock.json").exists());
    clean(root);
}

#[test]
fn class_and_enum_collisions_name_both_sources_and_namespaces_stay_separate() {
    let root = scratch("collision");
    write_npm_package(
        &root,
        "acme-party",
        "2.1.0",
        "ontology/ontology.yaml",
        PARTY_ONTOLOGY,
        None,
    );
    write_project(
        &root,
        "name: app\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: npm\n    version: \"^2.1.0\"\nclasses:\n  Party:\n    description: A local party.\n",
    );
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("repeats the term 'Party'"), "{out}");
    assert!(out.contains("package 'acme-party'"), "{out}");
    assert!(out.contains("ontology.yaml"), "{out}");

    // Class and enum names remain separate namespaces.
    write_project(
        &root,
        "name: app\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: npm\n    version: \"^2.1.0\"\nclasses:\n  Membership:\n    description: A class with the same name as the imported enum.\n",
    );
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&root, &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    clean(root);

    let root = scratch("enum-collision");
    let package = "name: acme-party\nversion: 2.1.0\nenums:\n  Status:\n    values: [open, closed]\nclasses:\n  Party:\n    description: A party.\n";
    write_npm_package(
        &root,
        "acme-party",
        "2.1.0",
        "ontology/ontology.yaml",
        package,
        None,
    );
    write_project(
        &root,
        "name: app\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: npm\n    version: \"^2.1.0\"\nenums:\n  Status:\n    values: [one, two]\nclasses:\n  App:\n    description: An app.\n    attributes:\n      status: {type: Status}\n",
    );
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("repeats the term 'Status'"), "{out}");
    assert!(out.contains("package 'acme-party'"), "{out}");
    assert!(out.contains("ontology.yaml"), "{out}");
    clean(root);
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

struct PythonPackageSpec<'a> {
    name: &'a str,
    version: &'a str,
    metadata_name: &'a str,
    entry_points: &'a str,
    files: &'a [&'a str],
    ontology: &'a str,
    mappings: Option<&'a str>,
}

fn write_python_package(site: &Path, spec: PythonPackageSpec<'_>) {
    let package_dir = site.join(spec.name.replace('-', "_"));
    std::fs::create_dir_all(package_dir.join("ontology")).unwrap();
    std::fs::write(package_dir.join("ontology/ontology.yaml"), spec.ontology).unwrap();
    if let Some(mappings) = spec.mappings {
        std::fs::write(package_dir.join("ontology/mappings.yaml"), mappings).unwrap();
    }
    let dist_info = site.join(format!("{}-{}.dist-info", spec.name, spec.version));
    std::fs::create_dir_all(&dist_info).unwrap();
    std::fs::write(
        dist_info.join("METADATA"),
        format!(
            "Metadata-Version: 2.1\nName: {}\nVersion: {}\n",
            spec.metadata_name, spec.version
        ),
    )
    .unwrap();
    std::fs::write(dist_info.join("entry_points.txt"), spec.entry_points).unwrap();
    let record = spec.files.join("\n") + "\n";
    std::fs::write(dist_info.join("RECORD"), record).unwrap();
}

#[test]
fn a_python_package_is_found_by_metadata_only_query_and_checked_against_its_file_list() {
    let Some(python) = python_executable() else {
        return;
    };
    let root = scratch("python");
    let site = root.join("site");
    let rel_ontology = "acme_party/ontology/ontology.yaml";
    write_python_package(
        &site,
        PythonPackageSpec {
            name: "acme-party",
            version: "2.1.0",
            metadata_name: "acme-party",
            entry_points: "[lattice.ontology]\nontology = acme_party/ontology/ontology.yaml\n",
            files: &[rel_ontology],
            ontology: PARTY_ONTOLOGY,
            mappings: None,
        },
    );
    write_project(
        &root,
        "name: app\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: pypi\n    version: \"^2.1.0\"\nclasses:\n  App:\n    description: An app.\n    relations:\n      party: {to: Party}\n",
    );
    let envs = [
        ("LATTICE_PYTHON", python.as_str()),
        ("PYTHONPATH", site.to_str().unwrap()),
    ];
    let (code, out, err) = run_in_env(&root, &["lock"], &envs);
    assert_eq!(code, 0, "{out}{err}");
    let lock: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("ontology.lock.json")).unwrap()).unwrap();
    assert_eq!(lock["format"], 3);
    assert_eq!(lock["packages"][0]["ecosystem"], "pypi");
    assert_eq!(lock["packages"][0]["version"], "2.1.0");
    let (code, out, err) = run_in_env(&root, &["check"], &envs);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in_env(&root, &["show"], &envs);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Party"), "{out}");
    clean(root);

    // Mappings beside the ontology must be in the installed file list; a file on disk alone is refused.
    let root = scratch("python-mappings");
    let site = root.join("site");
    write_python_package(
        &site,
        PythonPackageSpec {
            name: "acme-party",
            version: "2.1.0",
            metadata_name: "acme-party",
            entry_points: "[lattice.ontology]\nontology = acme_party/ontology/ontology.yaml\n",
            files: &[rel_ontology],
            ontology: PARTY_ONTOLOGY,
            mappings: Some(
                "mappings:\n  - from: Party\n    to: Party.name\n    match: exact\n    evidence: \"glossary\"\n",
            ),
        },
    );
    write_project(
        &root,
        "name: app\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: pypi\n    version: \"^2.1.0\"\nclasses:\n  App:\n    description: An app.\n",
    );
    let envs = [
        ("LATTICE_PYTHON", python.as_str()),
        ("PYTHONPATH", site.to_str().unwrap()),
    ];
    let (code, out, _) = run_in_env(&root, &["check"], &envs);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("installed file list"), "{out}");
    clean(root);

    // Mappings listed by the distribution are loaded, checked, and included in the digest.
    let root = scratch("python-mappings-ok");
    let site = root.join("site");
    let mappings_rel = "acme_party/ontology/mappings.yaml";
    write_python_package(
        &site,
        PythonPackageSpec {
            name: "acme-party",
            version: "2.1.0",
            metadata_name: "acme-party",
            entry_points: "[lattice.ontology]\nontology = acme_party/ontology/ontology.yaml\n",
            files: &[rel_ontology, mappings_rel],
            ontology: PARTY_ONTOLOGY,
            mappings: Some(
                "mappings:\n  - from: Party\n    to: Party.name\n    match: exact\n    evidence: \"glossary\"\n",
            ),
        },
    );
    write_project(
        &root,
        "name: app\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: pypi\n    version: \"^2.1.0\"\nclasses:\n  App:\n    description: An app.\n",
    );
    let envs = [
        ("LATTICE_PYTHON", python.as_str()),
        ("PYTHONPATH", site.to_str().unwrap()),
    ];
    let (code, out, err) = run_in_env(&root, &["lock"], &envs);
    assert_eq!(code, 0, "{out}{err}");
    let lock_path = root.join("ontology.lock.json");
    let first: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();
    let digest = first["packages"][0]["digest"].as_str().unwrap().to_string();
    let (code, out, err) = run_in_env(&root, &["check"], &envs);
    assert_eq!(code, 0, "{out}{err}");
    std::fs::write(
        site.join("acme_party/ontology/mappings.yaml"),
        "mappings:\n  - from: Party\n    to: Party.name\n    match: exact\n    evidence: \"changed glossary\"\n",
    )
    .unwrap();
    let (code, out, _) = run_in_env(&root, &["check"], &envs);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("content changed for package acme-party"),
        "{out}"
    );
    let (code, out, err) = run_in_env(&root, &["lock"], &envs);
    assert_eq!(code, 0, "{out}{err}");
    let refreshed: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();
    assert_ne!(refreshed["packages"][0]["digest"], digest);
    clean(root);

    // The ontology itself must be listed, metadata must match the ontology, and one entry point is required.
    let root = scratch("python-metadata");
    let site = root.join("site");
    write_python_package(
        &site,
        PythonPackageSpec {
            name: "acme-party",
            version: "2.1.0",
            metadata_name: "acme_party",
            entry_points: "[lattice.ontology]\nontology = acme_party/ontology/ontology.yaml\n",
            files: &[rel_ontology],
            ontology: PARTY_ONTOLOGY,
            mappings: None,
        },
    );
    write_project(
        &root,
        "name: app\nversion: 0.1.0\nimports:\n  - package: acme-party\n    ecosystem: pypi\n    version: \"^2.1.0\"\nclasses:\n  App:\n    description: An app.\n",
    );
    let envs = [
        ("LATTICE_PYTHON", python.as_str()),
        ("PYTHONPATH", site.to_str().unwrap()),
    ];
    let (code, out, _) = run_in_env(&root, &["check"], &envs);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("metadata name"), "{out}");
    clean(root);
}

#[test]
fn lock_digests_ignore_readme_examples_and_dependency_contents() {
    let root = scratch("digest-exclusions");
    let package = root.join("node_modules/acme-party");
    write_npm_package(
        &root,
        "acme-party",
        "2.1.0",
        "ontology/ontology.yaml",
        PARTY_ONTOLOGY,
        None,
    );
    std::fs::write(package.join("README.md"), "first readme").unwrap();
    std::fs::create_dir_all(package.join("examples")).unwrap();
    std::fs::write(package.join("examples/sample.jsonl"), "{}\n").unwrap();
    write_project(&root, &app_with_package("^2.1.0"));
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let lock_path = root.join("ontology.lock.json");
    let first = std::fs::read(&lock_path).unwrap();
    let first_json: serde_json::Value = serde_json::from_slice(&first).unwrap();
    let digest = first_json["packages"][0]["digest"]
        .as_str()
        .unwrap()
        .to_string();

    std::fs::write(package.join("README.md"), "second readme").unwrap();
    std::fs::write(
        package.join("examples/sample.jsonl"),
        "{\"changed\":true}\n",
    )
    .unwrap();
    let (code, out, err) = run_in(&root, &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let second: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();
    assert_eq!(second["packages"][0]["digest"], digest);
    clean(root);
}

#[test]
fn package_metadata_must_match_ontology_and_paths_may_not_escape_or_use_links() {
    let root = scratch("bad-metadata");
    write_npm_package(
        &root,
        "acme-party",
        "2.2.0",
        "ontology/ontology.yaml",
        PARTY_ONTOLOGY,
        None,
    );
    write_project(&root, &app_with_package("^2.1.0"));
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("metadata version"), "{out}");
    clean(root);

    let root = scratch("escape");
    let package = root.join("node_modules/acme-party");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(
        package.join("package.json"),
        "{\"name\":\"acme-party\",\"version\":\"2.1.0\",\"lattice\":\"../outside.yaml\"}",
    )
    .unwrap();
    std::fs::write(root.join("outside.yaml"), PARTY_ONTOLOGY).unwrap();
    write_project(&root, &app_with_package("^2.1.0"));
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("invalid") || out.contains("not allowed"),
        "{out}"
    );
    clean(root);

    let root = scratch("missing-file");
    write_npm_package(
        &root,
        "acme-party",
        "2.1.0",
        "ontology/ontology.yaml",
        PARTY_ONTOLOGY,
        None,
    );
    std::fs::remove_file(root.join("node_modules/acme-party/ontology/ontology.yaml")).unwrap();
    write_project(&root, &app_with_package("^2.1.0"));
    let (code, out, _) = run_in(&root, &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("missing"), "{out}");
    clean(root);
}
