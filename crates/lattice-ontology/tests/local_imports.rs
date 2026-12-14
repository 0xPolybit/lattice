//! Integration tests for direct, locked local ontology imports.

use std::path::{Path, PathBuf};
use std::process::Command;

use lattice_ontology::add::{AddError, AttributeSpec, Change, RelationSpec};
use lattice_ontology::project::{Project, ProjectError};
use lattice_ontology::report::{check_text, load_file, write_import_lock};

const SHARED: &str = "name: shared
version: 1.0.0
enums:
  EmploymentType:
    values: [employee, contractor]
  Employee:
    values: [staff]
classes:
  Employee:
    attributes:
      name: {type: string, required: true}
";

const APP: &str = "name: app
version: 0.1.0
imports:
  - path: ../shared/ontology.yaml
classes:
  Contractor:
    description: A contractor.
    is_a: Employee
    attributes:
      agency: {type: string}
    relations:
      employee: {to: Employee}
";

fn folder(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "lattice-local-import-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(path.join("shared")).expect("shared folder is created");
    std::fs::create_dir_all(path.join("app")).expect("app folder is created");
    std::fs::write(path.join("shared/ontology.yaml"), SHARED).expect("shared ontology is written");
    std::fs::write(path.join("app/ontology.yaml"), APP).expect("app ontology is written");
    path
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

fn lock(dir: &Path) {
    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
}

fn clean(path: PathBuf) {
    let _ = std::fs::remove_dir_all(path);
}

#[test]
fn check_requires_a_lock_then_resolves_imported_classes_and_enums() {
    let dir = folder("resolve");
    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("ontology.lock.json is missing"), "{out}");

    lock(&dir);
    let lock_path = dir.join("app/ontology.lock.json");
    let first_lock = std::fs::read(&lock_path).expect("lock file is written");
    assert!(first_lock.ends_with(b"\n"));
    assert!(String::from_utf8_lossy(&first_lock).contains("\"blake3\""));
    assert_eq!(
        write_import_lock(&dir.join("app/ontology.yaml")).unwrap(),
        1
    );
    assert_eq!(std::fs::read(&lock_path).unwrap(), first_lock);

    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    let project = Project::open(&dir.join("app")).expect("the project opens");
    assert_eq!(project.classes().unwrap(), ["Contractor", "Employee"]);
    assert_eq!(project.enums().unwrap()[0].name, "EmploymentType");
    assert_eq!(project.enums().unwrap()[1].name, "Employee");
    assert!(!project
        .report()
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == "LAT-W002"));
    assert_eq!(
        project.class("Contractor").unwrap().parent.as_deref(),
        Some("Employee")
    );
    clean(dir);
}

#[test]
fn changed_import_bytes_make_the_lock_stale_until_explicitly_refreshed() {
    let dir = folder("stale");
    lock(&dir);
    let shared = dir.join("shared/ontology.yaml");
    let mut changed = SHARED.to_string();
    changed.push_str("# changed bytes\n");
    std::fs::write(&shared, changed).expect("shared ontology is changed");

    let loaded = load_file(&dir.join("app/ontology.yaml")).expect("the app is read");
    assert!(loaded.report.has_errors());
    assert!(loaded.report.diagnostics.iter().any(|d| d
        .message
        .contains("does not match the current imports or their contents")));
    let (code, out, _) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}");
    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    clean(dir);
}

#[test]
fn imported_file_checks_reject_name_conflicts() {
    let dir = folder("conflict");
    lock(&dir);
    let app = dir.join("app/ontology.yaml");
    std::fs::write(
        &app,
        "name: app\nversion: 0.1.0\nimports:\n  - path: ../shared/ontology.yaml\nclasses:\n  Employee: {}\n",
    )
    .expect("root ontology has a conflicting term");
    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("repeats the term 'Employee'"), "{out}");
    clean(dir);
}

/// Writes an ontology that imports another file and declares one class.
fn write_importer(path: &Path, import: &str, class: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        format!(
            "name: {class}\nversion: 0.1.0\nimports:\n  - path: {import}\nclasses:\n  {class}: {{}}\n"
        ),
    )
    .expect("the importing ontology is written");
}

#[test]
fn a_missing_import_file_is_refused() {
    let dir = folder("missing-file");
    std::fs::remove_file(dir.join("shared/ontology.yaml")).unwrap();
    std::fs::write(
        dir.join("app/ontology.yaml"),
        "name: app\nversion: 0.1.0\nimports:\n  - path: ../shared/ontology.yaml\nclasses:\n  Contractor: {}\n",
    )
    .unwrap();
    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("cannot read imported ontology"), "{out}");
    clean(dir);
}

#[test]
fn a_missing_or_extra_lock_entry_is_refused() {
    let dir = folder("lock-entries");
    lock(&dir);
    let lock_path = dir.join("app/ontology.lock.json");
    let original: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lock_path).unwrap()).unwrap();

    let mut missing = original.clone();
    missing["imports"] = serde_json::json!([]);
    std::fs::write(&lock_path, serde_json::to_vec(&missing).unwrap()).unwrap();
    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("no entry for ../shared/ontology.yaml"),
        "{out}"
    );

    let mut extra = original;
    extra["imports"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "path": "../ghost/ontology.yaml",
            "blake3": "0".repeat(64),
        }));
    std::fs::write(&lock_path, serde_json::to_vec(&extra).unwrap()).unwrap();
    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("stale entry for ../ghost/ontology.yaml"),
        "{out}"
    );
    clean(dir);
}

#[test]
fn a_mapping_diagnostic_names_mappings_yaml_and_its_line() {
    let dir = folder("mapping-source");
    lock(&dir);
    std::fs::write(
        dir.join("app/mappings.yaml"),
        "mappings:\n  - from: Contractor\n    to: Employee\n    match: near\n    evidence: \"the team glossary\"\n",
    )
    .unwrap();
    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("mapping match type 'near' is not supported"),
        "{out}"
    );
    assert!(out.contains("mappings.yaml:4:"), "{out}");
    assert!(!out.contains("ontology.yaml:4:"), "{out}");
    clean(dir);
}

#[test]
fn a_two_file_cycle_is_refused_and_named() {
    let dir = folder("cycle-two");
    write_importer(&dir.join("a/ontology.yaml"), "../b/ontology.yaml", "A");
    write_importer(&dir.join("b/ontology.yaml"), "../a/ontology.yaml", "B");
    std::fs::write(
        dir.join("app/ontology.yaml"),
        "name: app\nversion: 0.1.0\nimports:\n  - path: ../a/ontology.yaml\nclasses:\n  App: {}\n",
    )
    .unwrap();

    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("import cycle:"), "{out}");
    assert!(
        out.contains("../a/ontology.yaml -> ../b/ontology.yaml -> ../a/ontology.yaml"),
        "{out}"
    );

    let (code, _, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("import cycle:"), "{err}");
    assert!(!dir.join("app/ontology.lock.json").exists());
    clean(dir);
}

#[test]
fn a_three_file_cycle_is_refused_and_named() {
    let dir = folder("cycle-three");
    write_importer(&dir.join("a/ontology.yaml"), "../b/ontology.yaml", "A");
    write_importer(&dir.join("b/ontology.yaml"), "../c/ontology.yaml", "B");
    write_importer(&dir.join("c/ontology.yaml"), "../a/ontology.yaml", "C");
    std::fs::write(
        dir.join("app/ontology.yaml"),
        "name: app\nversion: 0.1.0\nimports:\n  - path: ../a/ontology.yaml\nclasses:\n  App: {}\n",
    )
    .unwrap();

    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains(
            "../a/ontology.yaml -> ../b/ontology.yaml -> ../c/ontology.yaml -> ../a/ontology.yaml"
        ),
        "{out}"
    );
    clean(dir);
}

#[test]
fn a_depth_two_import_is_used_by_the_root_and_locked() {
    let dir = folder("depth-two");
    std::fs::create_dir_all(dir.join("level1")).unwrap();
    std::fs::create_dir_all(dir.join("level2")).unwrap();
    std::fs::write(
        dir.join("level2/ontology.yaml"),
        "name: level2\nversion: 1.0.0\nclasses:\n  Employee:\n    attributes:\n      name: {type: string, required: true}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("level1/ontology.yaml"),
        "name: level1\nversion: 1.0.0\nimports:\n  - path: ../level2/ontology.yaml\nclasses:\n  Department: {}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("app/ontology.yaml"),
        "name: app\nversion: 0.1.0\nimports:\n  - path: ../level1/ontology.yaml\nclasses:\n  Contractor:\n    is_a: Employee\n",
    )
    .unwrap();

    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let lock: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("app/ontology.lock.json")).unwrap())
            .unwrap();
    assert_eq!(lock["format"], 2);
    let paths: Vec<&str> = lock["imports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        paths,
        ["../level1/ontology.yaml", "../level2/ontology.yaml"]
    );

    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    let project = Project::open(&dir.join("app")).expect("the project opens");
    assert_eq!(
        project.classes().unwrap(),
        ["Contractor", "Department", "Employee"]
    );
    clean(dir);
}

#[test]
fn a_changed_transitive_import_is_refused_until_lock_is_refreshed() {
    let dir = folder("transitive-lock");
    std::fs::create_dir_all(dir.join("level1")).unwrap();
    std::fs::create_dir_all(dir.join("level2")).unwrap();
    std::fs::write(
        dir.join("level2/ontology.yaml"),
        "name: level2\nversion: 1.0.0\nclasses:\n  Employee: {}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("level1/ontology.yaml"),
        "name: level1\nversion: 1.0.0\nimports:\n  - path: ../level2/ontology.yaml\nclasses:\n  Department: {}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("app/ontology.yaml"),
        "name: app\nversion: 0.1.0\nimports:\n  - path: ../level1/ontology.yaml\nclasses:\n  Contractor: {}\n",
    )
    .unwrap();
    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");

    std::fs::write(
        dir.join("level2/ontology.yaml"),
        "name: level2\nversion: 1.0.1\nclasses:\n  Employee: {}\n",
    )
    .unwrap();
    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("does not match the current imports"), "{out}");
    assert!(
        out.contains("content changed for ../level2/ontology.yaml"),
        "{out}"
    );

    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    clean(dir);
}

#[test]
fn lock_refuses_a_root_schema_that_does_not_resolve_against_its_imports() {
    let dir = folder("invalid-root");
    std::fs::write(
        dir.join("app/ontology.yaml"),
        "name: app\nversion: 0.1.0\nimports:\n  - path: ../shared/ontology.yaml\nclasses:\n  Contractor:\n    is_a: MissingClass\n",
    )
    .expect("invalid root ontology is written");
    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("is not a class"), "{err}");
    assert!(!dir.join("app/ontology.lock.json").exists());
    clean(dir);
}

#[test]
fn text_only_check_explains_that_imports_need_a_file_context() {
    let report = check_text(
        "name: app\nversion: 0.1.0\nimports:\n  - path: ../shared/ontology.yaml\nclasses:\n  Contractor: {}\n",
    );
    let import = report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "LAT-E009")
        .expect("text check reports unresolved local import");
    assert!(import
        .message
        .contains("cannot be resolved without its ontology file"));
    assert!(import.help.as_deref().unwrap().contains("text-only checks"));
}

#[test]
fn absolute_import_paths_are_rejected() {
    let absolute = std::env::current_dir()
        .unwrap()
        .join("shared/ontology.yaml")
        .to_string_lossy()
        .into_owned();
    let path = serde_json::to_string(&absolute).unwrap();
    let report = check_text(&format!(
        "name: app\nversion: 0.1.0\nimports:\n  - path: {path}\nclasses:\n  Contractor: {{}}\n"
    ));
    let import = report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "LAT-E009")
        .expect("absolute import path is an error");
    assert!(import.message.contains("must be relative"));
}

#[test]
fn old_package_imports_get_an_explicit_migration_error_without_a_lock() {
    let dir = folder("migration");
    let app = dir.join("app/ontology.yaml");
    std::fs::write(
        &app,
        "name: app\nversion: 0.1.0\nimports:\n  shared-package: \"^1.0\"\nclasses:\n  Contractor: {}\n",
    )
    .expect("old package import is written");
    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("package import 'shared-package' is not supported"),
        "{out}"
    );
    assert!(
        out.contains("does not infer a path from the package name"),
        "{out}"
    );
    let (code, _, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 1, "{err}");
    assert!(
        err.contains("package import 'shared-package' is not supported"),
        "{err}"
    );
    assert!(!dir.join("app/ontology.lock.json").exists());
    clean(dir);
}

#[test]
fn fmt_and_file_add_preserve_imports_and_use_imported_terms() {
    let dir = folder("fmt-add");
    lock(&dir);
    let project_before_fmt = Project::open(&dir.join("app")).expect("the project opens");
    let canonical = project_before_fmt
        .canonical_text()
        .expect("the authored root can be formatted");
    assert!(canonical.contains("- path: \"../shared/ontology.yaml\""));
    assert!(!canonical.contains("EmploymentType:"));
    assert!(!canonical.contains("Employee:"));

    let (code, out, err) = run_in(&dir.join("app"), &["fmt"]);
    assert_eq!(code, 0, "{out}{err}");
    let formatted = std::fs::read_to_string(dir.join("app/ontology.yaml")).unwrap();
    assert!(
        formatted.contains("  - path: \"../shared/ontology.yaml\""),
        "{formatted}"
    );
    assert!(!formatted.contains("EmploymentType:"), "{formatted}");
    assert!(!formatted.contains("Employee:"), "{formatted}");

    let mut project = Project::open(&dir.join("app")).expect("the formatted project opens");
    let edit = Change::Relation {
        class: "Contractor".to_string(),
        spec: RelationSpec::parse("manager:Employee:one").unwrap(),
    };
    project
        .add_to_file(&edit)
        .expect("a local class can point at an imported class");
    assert_eq!(project.classes().unwrap(), ["Contractor", "Employee"]);
    assert!(matches!(
        project.add_text(&Change::Class {
            name: "Temporary".to_string()
        }),
        Err(ProjectError::TextAddWithImports)
    ));
    let (code, out, err) = run_in(
        &dir.join("app"),
        &["add", "attr", "Contractor", "kind:EmploymentType"],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    clean(dir);
}

#[test]
fn file_add_class_keeps_imported_terms_after_the_new_class() {
    let dir = folder("add-class");
    lock(&dir);
    let mut project = Project::open(&dir.join("app")).expect("the project opens");
    project
        .add_to_file(&Change::Class {
            name: "Vendor".to_string(),
        })
        .expect("a class can be added beside an import");
    assert_eq!(
        project.classes().unwrap(),
        ["Contractor", "Vendor", "Employee"]
    );
    let root = std::fs::read_to_string(dir.join("app/ontology.yaml")).unwrap();
    assert!(root.contains("Vendor: {}"), "{root}");
    assert!(!root.contains("Employee:"), "{root}");
    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    clean(dir);
}

#[test]
fn add_refuses_to_change_a_class_from_an_import() {
    let dir = folder("imported-class");
    lock(&dir);
    let app = dir.join("app/ontology.yaml");
    let before = std::fs::read_to_string(&app).unwrap();
    let mut project = Project::open(&dir.join("app")).expect("the project opens");
    let attribute = Change::Attribute {
        class: "Employee".to_string(),
        spec: AttributeSpec::parse("badge:string").unwrap(),
    };
    assert!(matches!(
        project.add_to_file(&attribute),
        Err(ProjectError::Add(AddError::ImportedClass(name))) if name == "Employee"
    ));
    assert!(matches!(
        project.add_to_file(&Change::Class {
            name: "Employee".to_string()
        }),
        Err(ProjectError::Add(AddError::ImportedClass(name))) if name == "Employee"
    ));
    assert_eq!(std::fs::read_to_string(&app).unwrap(), before);

    let (code, out, err) = run_in(
        &dir.join("app"),
        &["add", "attr", "Employee", "badge:string"],
    );
    assert_eq!(code, 2, "{out}{err}");
    assert!(
        err.contains("the class 'Employee' is defined in an imported ontology"),
        "{err}"
    );
    assert!(err.contains("change the imported ontology"), "{err}");
    assert_eq!(std::fs::read_to_string(&app).unwrap(), before);
    clean(dir);
}

#[test]
fn a_broken_lock_is_reported_and_lock_repairs_it() {
    let dir = folder("broken-lock");
    lock(&dir);
    let lock_path = dir.join("app/ontology.lock.json");
    std::fs::write(
        &lock_path,
        "{\"format\": 1, \"imports\": [], \"extra\": true}",
    )
    .expect("the lock is replaced with an invalid one");
    let loaded = load_file(&dir.join("app/ontology.yaml")).expect("the app is read");
    assert!(loaded.report.has_errors());
    assert!(loaded
        .report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.message.contains("ontology.lock.json is invalid")));

    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    clean(dir);
}

#[test]
fn a_repeated_import_path_is_an_error() {
    let dir = folder("repeated");
    let app = dir.join("app/ontology.yaml");
    std::fs::write(
        &app,
        "name: app\nversion: 0.1.0\nimports:\n  - path: ../shared/ontology.yaml\n  - path: ../shared/ontology.yaml\nclasses:\n  Contractor:\n    description: A contractor.\n",
    )
    .expect("the app repeats an import");
    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("is repeated"), "{out}");
    let (code, _, _) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 1);
    assert!(!dir.join("app/ontology.lock.json").exists());
    clean(dir);
}

#[test]
fn changing_an_import_path_makes_the_lock_stale() {
    let dir = folder("path-change");
    lock(&dir);
    std::fs::create_dir_all(dir.join("shared2")).unwrap();
    std::fs::write(dir.join("shared2/ontology.yaml"), SHARED).expect("the shared copy is written");
    std::fs::write(
        dir.join("app/ontology.yaml"),
        "name: app\nversion: 0.1.0\nimports:\n  - path: ../shared2/ontology.yaml\nclasses:\n  Contractor:\n    description: A contractor.\n",
    )
    .expect("the app points at the copy");
    let loaded = load_file(&dir.join("app/ontology.yaml")).expect("the app is read");
    assert!(loaded.report.has_errors());
    assert!(loaded.report.diagnostics.iter().any(|diagnostic| diagnostic
        .message
        .contains("does not match the current imports or their contents")));
    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    clean(dir);
}

#[test]
fn removing_all_imports_makes_an_existing_lock_stale_and_lock_removes_it() {
    let dir = folder("stale-empty");
    lock(&dir);
    std::fs::write(
        dir.join("app/ontology.yaml"),
        "name: app\nversion: 0.1.0\nclasses:\n  Contractor:\n    description: A contractor.\n",
    )
    .expect("the app removes its import");

    let loaded = load_file(&dir.join("app/ontology.yaml")).expect("the app is read");
    assert!(loaded.report.has_errors());
    assert!(loaded
        .report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.message.contains("imports nothing")));
    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");

    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!dir.join("app/ontology.lock.json").exists());
    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    clean(dir);
}

#[test]
fn lock_without_imports_creates_no_lock_file() {
    let dir = folder("no-imports");
    std::fs::write(
        dir.join("app/ontology.yaml"),
        "name: app\nversion: 0.1.0\nclasses:\n  Contractor:\n    description: A contractor.\n",
    )
    .expect("the app has no imports");
    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("No imports found"), "{out}");
    assert!(!dir.join("app/ontology.lock.json").exists());
    clean(dir);
}

#[test]
fn a_transitive_import_finding_names_the_importing_file_and_line() {
    let dir = folder("transitive-source");
    std::fs::create_dir_all(dir.join("middle")).unwrap();
    std::fs::create_dir_all(dir.join("broken")).unwrap();
    std::fs::write(
        dir.join("middle/ontology.yaml"),
        "name: middle\nversion: 1.0.0\n# The import that fails is on line five.\nimports:\n  - path: ../broken/ontology.yaml\nclasses:\n  Middle: {}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("broken/ontology.yaml"),
        "name: broken\nversion: 1.0.0\nclasses:\n  Broken:\n    is_a: Missing\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("app/ontology.yaml"),
        "name: app\nversion: 0.1.0\nimports:\n  - path: ../middle/ontology.yaml\nclasses:\n  App: {}\n",
    )
    .unwrap();

    let (code, out, _) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("imported ontology ../broken/ontology.yaml has errors")
            || out.contains("imported ontology ..\\broken\\ontology.yaml has errors"),
        "{out}"
    );
    let expected = format!("middle{}ontology.yaml:5:", std::path::MAIN_SEPARATOR);
    assert!(
        out.contains(&expected),
        "the finding names the importing file and line: {out}"
    );
    clean(dir);
}

#[test]
fn a_diamond_import_loads_the_shared_file_once_without_a_cycle() {
    let dir = folder("diamond");
    std::fs::create_dir_all(dir.join("base")).unwrap();
    std::fs::create_dir_all(dir.join("left")).unwrap();
    std::fs::create_dir_all(dir.join("right")).unwrap();
    std::fs::write(
        dir.join("base/ontology.yaml"),
        "name: base\nversion: 1.0.0\nclasses:\n  Employee: {}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("left/ontology.yaml"),
        "name: left\nversion: 1.0.0\nimports:\n  - path: ../base/ontology.yaml\nclasses:\n  Left:\n    is_a: Employee\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("right/ontology.yaml"),
        "name: right\nversion: 1.0.0\nimports:\n  - path: ../base/ontology.yaml\nclasses:\n  Right:\n    is_a: Employee\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("app/ontology.yaml"),
        "name: app\nversion: 0.1.0\nimports:\n  - path: ../left/ontology.yaml\n  - path: ../right/ontology.yaml\nclasses:\n  App: {}\n",
    )
    .unwrap();

    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!out.contains("cycle"), "{out}");
    let lock: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("app/ontology.lock.json")).unwrap())
            .unwrap();
    let paths: Vec<&str> = lock["imports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        paths,
        [
            "../left/ontology.yaml",
            "../base/ontology.yaml",
            "../right/ontology.yaml"
        ],
        "the shared file is recorded once and each path is relative"
    );

    let (code, out, err) = run_in(&dir.join("app"), &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    let project = Project::open(&dir.join("app")).expect("the project opens");
    assert_eq!(
        project.classes().unwrap(),
        ["App", "Left", "Employee", "Right"]
    );
    clean(dir);
}
