//! The Phase 02 verification matrix: twenty import and identity change cases, each with the diff
//! category it must produce and the `diff --fail-on breaking` outcome.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Case {
    name: &'static str,
    kind: Kind,
    old: String,
    new: String,
    old_mappings: Option<&'static str>,
    new_mappings: Option<&'static str>,
    expected: &'static [(&'static str, &'static str)],
    breaking: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    ImportAdded,
    ImportRemoved,
    ImportChanged,
    StaleLock,
}

fn design(body: &str) -> String {
    format!("name: matrix\nversion: 0.1.0\n{body}")
}

fn class(name: &str, metadata: &str, attributes: &str) -> String {
    design(&format!(
        "classes:\n  {name}:\n    description: A buyer.\n{metadata}{attributes}"
    ))
}

fn one_class(metadata: &str, attributes: &str) -> String {
    class("Customer", metadata, attributes)
}

const IRIS: &str = "    iri: https://example.org/customer\n";

fn cases() -> Vec<Case> {
    let name_attribute = "    attributes:\n      name: {type: string, required: true}\n";
    let base = one_class(IRIS, name_attribute);
    let mapping = "mappings:\n  - from: Customer\n    to: Customer.name\n    match: exact\n    evidence: \"the customer glossary\"\n";
    let other_evidence = "mappings:\n  - from: Customer\n    to: Customer.name\n    match: exact\n    evidence: \"the sales handbook\"\n";
    let other_match = "mappings:\n  - from: Customer\n    to: Customer.name\n    match: close\n    evidence: \"the customer glossary\"\n";
    vec![
        Case {
            name: "class created",
            kind: Kind::Text,
            old: base.clone(),
            new: format!(
                "{}  Tag:\n    description: A label.\n",
                class("Customer", IRIS, name_attribute)
            ),
            old_mappings: None,
            new_mappings: None,
            expected: &[("additive", "class added")],
            breaking: false,
        },
        Case {
            name: "enum created",
            kind: Kind::Text,
            old: base.clone(),
            new: design(
                "enums:\n  Status:\n    values: [open, closed]\nclasses:\n  Customer:\n    description: A buyer.\n    iri: https://example.org/customer\n    attributes:\n      name: {type: string, required: true}\n",
            ),
            old_mappings: None,
            new_mappings: None,
            expected: &[("additive", "enum added")],
            breaking: false,
        },
        Case {
            name: "attribute created",
            kind: Kind::Text,
            old: base.clone(),
            new: one_class(
                IRIS,
                "    attributes:\n      name: {type: string, required: true}\n      email: {type: string}\n",
            ),
            old_mappings: None,
            new_mappings: None,
            expected: &[("additive", "optional attribute added")],
            breaking: false,
        },
        Case {
            name: "class renamed with a stable IRI",
            kind: Kind::Text,
            old: class("Customer", IRIS, name_attribute),
            new: class("Client", IRIS, name_attribute),
            old_mappings: None,
            new_mappings: None,
            expected: &[("cosmetic", "renamed from Customer to Client")],
            breaking: false,
        },
        Case {
            name: "attribute renamed with a stable IRI",
            kind: Kind::Text,
            old: one_class(
                IRIS,
                "    attributes:\n      name: {type: string, required: true, iri: https://example.org/customer/name}\n",
            ),
            new: one_class(
                IRIS,
                "    attributes:\n      full_name: {type: string, required: true, iri: https://example.org/customer/name}\n",
            ),
            old_mappings: None,
            new_mappings: None,
            expected: &[("cosmetic", "renamed from name to full_name")],
            breaking: false,
        },
        Case {
            name: "enum value renamed with a stable IRI",
            kind: Kind::Text,
            old: design(
                "enums:\n  Status:\n    values:\n      - name: open\n        iri: https://example.org/status/open\n      - closed\nclasses:\n  Customer:\n    description: A buyer.\n",
            ),
            new: design(
                "enums:\n  Status:\n    values:\n      - name: active\n        iri: https://example.org/status/open\n      - closed\nclasses:\n  Customer:\n    description: A buyer.\n",
            ),
            old_mappings: None,
            new_mappings: None,
            expected: &[("cosmetic", "renamed from open to active")],
            breaking: false,
        },
        Case {
            name: "rename that loses the IRI",
            kind: Kind::Text,
            old: class("Customer", IRIS, ""),
            new: class("Client", "", ""),
            old_mappings: None,
            new_mappings: None,
            expected: &[("breaking", "class removed"), ("additive", "class added")],
            breaking: true,
        },
        Case {
            name: "IRI changed",
            kind: Kind::Text,
            old: class("Customer", IRIS, ""),
            new: class("Customer", "    iri: https://example.org/buyer\n", ""),
            old_mappings: None,
            new_mappings: None,
            expected: &[("breaking", "identity IRI changed")],
            breaking: true,
        },
        Case {
            name: "IRI added",
            kind: Kind::Text,
            old: class("Customer", "", ""),
            new: class("Customer", IRIS, ""),
            old_mappings: None,
            new_mappings: None,
            expected: &[("additive", "identity IRI added")],
            breaking: false,
        },
        Case {
            name: "deprecation note added",
            kind: Kind::Text,
            old: one_class(IRIS, ""),
            new: one_class(
                &format!("{IRIS}    deprecated: Use Client instead.\n"),
                "",
            ),
            old_mappings: None,
            new_mappings: None,
            expected: &[("cosmetic", "deprecation note changed")],
            breaking: false,
        },
        Case {
            name: "deprecation note changed",
            kind: Kind::Text,
            old: one_class(
                &format!("{IRIS}    deprecated: Use Client instead.\n"),
                "",
            ),
            new: one_class(
                &format!("{IRIS}    deprecated: Use Buyer instead.\n"),
                "",
            ),
            old_mappings: None,
            new_mappings: None,
            expected: &[("cosmetic", "deprecation note changed")],
            breaking: false,
        },
        Case {
            name: "deprecation note removed",
            kind: Kind::Text,
            old: one_class(
                &format!("{IRIS}    deprecated: Use Client instead.\n"),
                "",
            ),
            new: one_class(IRIS, ""),
            old_mappings: None,
            new_mappings: None,
            expected: &[("cosmetic", "deprecation note changed")],
            breaking: false,
        },
        Case {
            name: "mapping added",
            kind: Kind::Text,
            old: base.clone(),
            new: base.clone(),
            old_mappings: None,
            new_mappings: Some(mapping),
            expected: &[("additive", "mapping added")],
            breaking: false,
        },
        Case {
            name: "mapping removed",
            kind: Kind::Text,
            old: base.clone(),
            new: base.clone(),
            old_mappings: Some(mapping),
            new_mappings: None,
            expected: &[("breaking", "mapping removed")],
            breaking: true,
        },
        Case {
            name: "mapping evidence changed",
            kind: Kind::Text,
            old: base.clone(),
            new: base.clone(),
            old_mappings: Some(mapping),
            new_mappings: Some(other_evidence),
            expected: &[("cosmetic", "mapping evidence changed")],
            breaking: false,
        },
        Case {
            name: "mapping match changed",
            kind: Kind::Text,
            old: base.clone(),
            new: base.clone(),
            old_mappings: Some(mapping),
            new_mappings: Some(other_match),
            expected: &[("breaking", "mapping match changed")],
            breaking: true,
        },
        Case {
            name: "import added",
            kind: Kind::ImportAdded,
            old: one_class(IRIS, name_attribute),
            new: design(
                "imports:\n  - path: ../shared1/ontology.yaml\nclasses:\n  Customer:\n    description: A buyer.\n    iri: https://example.org/customer\n    attributes:\n      name: {type: string, required: true}\n",
            ),
            old_mappings: None,
            new_mappings: None,
            expected: &[("additive", "import added")],
            breaking: false,
        },
        Case {
            name: "import removed",
            kind: Kind::ImportRemoved,
            old: design(
                "imports:\n  - path: ../shared1/ontology.yaml\nclasses:\n  Customer:\n    description: A buyer.\n    iri: https://example.org/customer\n    attributes:\n      name: {type: string, required: true}\n",
            ),
            new: one_class(IRIS, name_attribute),
            old_mappings: None,
            new_mappings: None,
            expected: &[("breaking", "import removed")],
            breaking: true,
        },
        Case {
            name: "import changed",
            kind: Kind::ImportChanged,
            old: design(
                "imports:\n  - path: ../shared1/ontology.yaml\nclasses:\n  Customer:\n    description: A buyer.\n    iri: https://example.org/customer\n",
            ),
            new: design(
                "imports:\n  - path: ../shared2/ontology.yaml\nclasses:\n  Customer:\n    description: A buyer.\n    iri: https://example.org/customer\n",
            ),
            old_mappings: None,
            new_mappings: None,
            expected: &[("breaking", "import removed"), ("additive", "import added")],
            breaking: true,
        },
        Case {
            name: "stale lock",
            kind: Kind::StaleLock,
            old: one_class(IRIS, ""),
            new: design(
                "imports:\n  - path: ../shared1/ontology.yaml\nclasses:\n  Customer:\n    description: A buyer.\n    iri: https://example.org/customer\n",
            ),
            old_mappings: None,
            new_mappings: None,
            expected: &[("", "ontology.lock.json does not match")],
            breaking: true,
        },
    ]
}

fn run_in(dir: &Path, arguments: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(arguments)
        .current_dir(dir)
        .output()
        .expect("the lattice binary runs");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn folder(index: usize) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "lattice-phase02-matrix-{}-{index}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("the case folder is created");
    path
}

fn write_shared(root: &Path, name: &str) {
    let folder = root.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("ontology.yaml"),
        "name: shared\nversion: 1.0.0\nclasses:\n  Employee:\n    description: An employee.\n",
    )
    .unwrap();
}

fn write_project(path: &Path, case: &Case, new: bool) {
    std::fs::create_dir_all(path).unwrap();
    std::fs::write(
        path.join("ontology.yaml"),
        if new { &case.new } else { &case.old },
    )
    .unwrap();
    let mappings = if new {
        case.new_mappings
    } else {
        case.old_mappings
    };
    if let Some(mappings) = mappings {
        std::fs::write(path.join("mappings.yaml"), mappings).unwrap();
    }
}

#[test]
fn the_phase02_verification_matrix_has_the_expected_categories_and_outcomes() {
    let cases = cases();
    assert_eq!(cases.len(), 20, "the matrix must hold twenty cases");
    for (index, case) in cases.iter().enumerate() {
        let root = folder(index);
        let before = root.join("before");
        let after = root.join("after");
        write_shared(&root, "shared1");
        if case.kind == Kind::ImportChanged {
            write_shared(&root, "shared2");
        }
        write_project(&before, case, false);
        write_project(&after, case, true);

        match case.kind {
            Kind::Text => {}
            Kind::ImportAdded => {
                let (code, out, err) = run_in(&after, &["lock"]);
                assert_eq!(code, 0, "{}: {out}{err}", case.name);
            }
            Kind::ImportRemoved => {
                let (code, out, err) = run_in(&before, &["lock"]);
                assert_eq!(code, 0, "{}: {out}{err}", case.name);
            }
            Kind::ImportChanged => {
                for project in [&before, &after] {
                    let (code, out, err) = run_in(project, &["lock"]);
                    assert_eq!(code, 0, "{}: {out}{err}", case.name);
                }
            }
            Kind::StaleLock => {
                let (code, out, err) = run_in(&after, &["lock"]);
                assert_eq!(code, 0, "{}: {out}{err}", case.name);
                std::fs::write(
                    root.join("shared1/ontology.yaml"),
                    "name: shared\nversion: 1.0.1\nclasses:\n  Employee:\n    description: An employee.\n",
                )
                .unwrap();
            }
        }

        let (code, out, err) = run_in(&root, &["diff", "before", "after", "--fail-on", "breaking"]);
        let expected_code = i32::from(case.breaking);
        assert_eq!(
            code, expected_code,
            "{}: expected exit {expected_code}\n{out}{err}",
            case.name
        );
        for (category, fragment) in case.expected {
            let found = if category.is_empty() {
                out.contains(fragment)
            } else {
                out.lines()
                    .any(|line| line.starts_with(category) && line.contains(fragment))
            };
            assert!(
                found,
                "{}: expected {category} '{fragment}'\n{out}{err}",
                case.name
            );
        }
        let _ = std::fs::remove_dir_all(root);
    }
}
