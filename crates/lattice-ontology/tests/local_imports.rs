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
fn imported_file_checks_reject_transitive_imports_and_name_conflicts() {
    let dir = folder("transitive");
    std::fs::write(
        dir.join("shared/ontology.yaml"),
        "name: shared\nversion: 1.0.0\nimports:\n  - path: ../../other/ontology.yaml\nclasses:\n  Employee: {}\n",
    )
    .expect("shared ontology is changed");
    let (code, out, err) = run_in(&dir.join("app"), &["lock"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("has imports"), "{err}");
    assert!(!dir.join("app/ontology.lock.json").exists());

    std::fs::write(dir.join("shared/ontology.yaml"), SHARED).expect("shared ontology is restored");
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
    assert!(out.contains("No direct local imports found"), "{out}");
    assert!(!dir.join("app/ontology.lock.json").exists());
    clean(dir);
}
