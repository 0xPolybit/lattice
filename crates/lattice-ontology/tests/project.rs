//! Tests for the `Project` facade. Each operation gives what the command gives, a design with errors is
//! refused by every operation with its report, and the schema query lists each class's own and inherited
//! members, with the class that declares each one.

use std::path::{Path, PathBuf};

use lattice_ontology::add::{add_to_text, Change};
use lattice_ontology::canon::{self, FormatError};
use lattice_ontology::diff::Category;
use lattice_ontology::export::{export, Format};
use lattice_ontology::project::{OpenError, Project, ProjectError};
use lattice_ontology::query::{AttributeInfo, ClassInfo, EnumInfo, RelationInfo};
use lattice_ontology::show::{self, ShowError};

/// The shop example, in its folder.
fn shop_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/shop")
}

/// An empty folder under the temporary folder. Its name is unique to the test.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lattice-project-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder is created");
    dir
}

/// A design with one class and no errors.
const SMALL: &str = "name: shop
version: 0.1.0
description: A test design.
classes:
  Customer:
    description: A buyer.
    attributes:
      name: {type: string, required: true}
      email: {type: string}
";

/// SMALL without the email attribute.
const SMALL_WITHOUT_EMAIL: &str = "name: shop
version: 0.1.0
description: A test design.
classes:
  Customer:
    description: A buyer.
    attributes:
      name: {type: string, required: true}
";

/// A design with a relation to a class that does not exist.
const BROKEN: &str = "name: shop
version: 0.1.0
description: A test design.
classes:
  Order:
    description: An order.
    relations:
      customer: {to: Custmer, required: true}
";

/// A parent and a child, with an attribute and a relation in the parent.
const PARTIES: &str = "name: demo
version: 0.1.0
classes:
  Party:
    description: A person or organisation.
    abstract: true
    synonyms: [agent]
    attributes:
      name: {type: string, required: true}
    relations:
      owns: {to: Asset, many: true}
  Asset:
    description: Something that can be owned.
  Customer:
    is_a: Party
    description: A buyer.
    attributes:
      email: {type: string, required: true, unique: true, pattern: '^[^@]+@[^@]+$'}
";

/// Asserts that an operation refused a design with errors, and that its report has an error.
fn refused_with_errors<T: std::fmt::Debug>(result: Result<T, ProjectError>) {
    match result {
        Err(ProjectError::Invalid(report)) => assert!(report.has_errors(), "{report:?}"),
        other => panic!("the design should be refused, but got {other:?}"),
    }
}

fn attribute(name: &str, owner: &str, ty: &str) -> AttributeInfo {
    AttributeInfo {
        name: name.to_string(),
        iri: None,
        deprecated: None,
        owner: owner.to_string(),
        ty: ty.to_string(),
        required: false,
        unique: false,
        many: false,
        pattern: None,
        min: None,
        max: None,
        unit: None,
        description: None,
        synonyms: Vec::new(),
        examples: Vec::new(),
    }
}

fn relation(name: &str, owner: &str, target: &str) -> RelationInfo {
    RelationInfo {
        name: name.to_string(),
        iri: None,
        deprecated: None,
        owner: owner.to_string(),
        target: target.to_string(),
        required: false,
        many: false,
        inverse: None,
        description: None,
    }
}

#[test]
fn open_reads_the_design_in_a_folder_and_checks_it() {
    let project = Project::open(&shop_dir()).expect("the shop opens");
    assert!(!project.report().has_errors());
    assert!(project.schema().is_some());
    assert!(project
        .path()
        .expect("the design was read from a file")
        .ends_with("ontology.yaml"));
    assert_eq!(project.classes().unwrap(), ["Customer", "Product", "Order"]);
}

#[test]
fn open_a_folder_without_a_design_is_an_error() {
    let dir = folder("no-design");
    assert!(matches!(Project::open(&dir), Err(OpenError::Read { .. })));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_design_with_errors_is_refused_by_every_operation_with_its_report() {
    let project = Project::from_text(BROKEN);
    assert!(project.report().has_errors());
    assert!(project.schema().is_none());
    assert!(project
        .report()
        .diagnostics
        .iter()
        .any(|d| d.code == "LAT-E002"));
    refused_with_errors(project.show());
    refused_with_errors(project.show_class("Order"));
    refused_with_errors(project.canonical_text());
    refused_with_errors(project.export(Format::Markdown));
    refused_with_errors(project.classes());
    refused_with_errors(project.enums());
    refused_with_errors(project.class("Order"));
    refused_with_errors(project.add_text(&Change::Class {
        name: "Shelf".to_string(),
    }));
    refused_with_errors(project.diff(&Project::from_text(SMALL)));
    refused_with_errors(Project::from_text(SMALL).diff(&project));
}

#[test]
fn show_prints_what_the_show_command_prints() {
    let project = Project::open(&shop_dir()).unwrap();
    let schema = project.schema().expect("the shop has no errors");
    assert_eq!(project.show().unwrap(), show::overview(schema));
    assert_eq!(
        project.show_class("Order").unwrap(),
        show::class(schema, "Order").unwrap()
    );
}

#[test]
fn an_unknown_class_is_refused_with_the_closest_name() {
    let project = Project::open(&shop_dir()).unwrap();
    match project.class("Custmer") {
        Err(ProjectError::Class(ShowError::UnknownClass { suggestion, .. })) => {
            assert_eq!(suggestion.as_deref(), Some("Customer"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        project.show_class("Custmer").unwrap_err().to_string(),
        "there is no class named 'Custmer'"
    );
}

#[test]
fn a_class_lists_its_own_members_and_the_members_it_inherits_under_their_owner() {
    let project = Project::from_text(PARTIES);
    assert_eq!(
        project.class("Customer").unwrap(),
        ClassInfo {
            name: "Customer".to_string(),
            iri: None,
            deprecated: None,
            description: Some("A buyer.".to_string()),
            parent: Some("Party".to_string()),
            is_abstract: false,
            synonyms: Vec::new(),
            examples: Vec::new(),
            attributes: vec![
                AttributeInfo {
                    required: true,
                    unique: true,
                    pattern: Some("^[^@]+@[^@]+$".to_string()),
                    ..attribute("email", "Customer", "string")
                },
                AttributeInfo {
                    required: true,
                    ..attribute("name", "Party", "string")
                },
            ],
            relations: vec![RelationInfo {
                many: true,
                ..relation("owns", "Party", "Asset")
            }],
            metrics: Vec::new(),
            owned_by: None,
            review: None,
        }
    );
    assert_eq!(
        project.class("Party").unwrap(),
        ClassInfo {
            name: "Party".to_string(),
            iri: None,
            deprecated: None,
            description: Some("A person or organisation.".to_string()),
            parent: None,
            is_abstract: true,
            synonyms: vec!["agent".to_string()],
            examples: Vec::new(),
            attributes: vec![AttributeInfo {
                required: true,
                ..attribute("name", "Party", "string")
            }],
            relations: vec![RelationInfo {
                many: true,
                ..relation("owns", "Party", "Asset")
            }],
            metrics: Vec::new(),
            owned_by: None,
            review: None,
        }
    );
}

#[test]
fn enums_are_listed_with_their_values_in_file_order() {
    let project = Project::open(&shop_dir()).unwrap();
    assert_eq!(
        project.enums().unwrap(),
        vec![EnumInfo {
            name: "OrderStatus".to_string(),
            iri: None,
            deprecated: None,
            description: None,
            owned_by: None,
            review: None,
            values: ["pending", "paid", "shipped", "cancelled"]
                .map(String::from)
                .to_vec(),
            value_details: ["pending", "paid", "shipped", "cancelled"]
                .map(|name| lattice_ontology::query::EnumValueInfo {
                    name: name.to_string(),
                    iri: None,
                    deprecated: None,
                })
                .to_vec(),
        }]
    );
}

#[test]
fn every_format_is_what_the_export_function_writes() {
    let project = Project::open(&shop_dir()).unwrap();
    let schema = project.schema().expect("the shop has no errors");
    for format in Format::ALL {
        assert_eq!(
            project.export(format).unwrap(),
            export(schema, format).unwrap(),
            "{format:?}"
        );
    }
}

#[test]
fn a_format_that_cannot_express_the_design_refuses_it_with_the_count() {
    let project = Project::from_text(
        "name: shop
version: 0.1.0
classes:
  Order:
    description: An order.
    attributes:
      from: {type: string}
",
    );
    let error = project.export(Format::Python).unwrap_err();
    assert!(matches!(error, ProjectError::Export(_)), "{error:?}");
    assert!(
        error
            .to_string()
            .starts_with("the design has 1 problem(s) that this format cannot express"),
        "{error}"
    );
}

#[test]
fn diff_lists_what_changed_between_two_designs() {
    let before = Project::from_text(SMALL);
    let after = Project::from_text(SMALL_WITHOUT_EMAIL);
    let changes = before.diff(&after).unwrap();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].category, Category::Breaking);
    assert_eq!(changes[0].location, "Customer.email");
}

#[test]
fn add_text_returns_the_design_with_the_item_and_leaves_the_design_unchanged() {
    let project = Project::from_text(SMALL);
    let change = Change::Class {
        name: "Shelf".to_string(),
    };
    let edited = project.add_text(&change).unwrap();
    assert_eq!(edited, add_to_text(SMALL, &change).unwrap());
    assert_eq!(project.text(), SMALL);
    assert_eq!(
        Project::from_text(&edited).classes().unwrap(),
        ["Customer", "Shelf"]
    );
}

#[test]
fn add_to_file_writes_the_item_and_describes_the_written_design() {
    let dir = folder("add-to-file");
    std::fs::write(dir.join("ontology.yaml"), SMALL).expect("the design is written");
    let mut project = Project::open(&dir).unwrap();
    project
        .add_to_file(&Change::Class {
            name: "Shelf".to_string(),
        })
        .unwrap();
    assert_eq!(project.classes().unwrap(), ["Customer", "Shelf"]);
    let on_disk = std::fs::read_to_string(dir.join("ontology.yaml")).unwrap();
    assert!(on_disk.contains("Shelf:"), "{on_disk}");
    assert_eq!(project.text(), on_disk);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_design_that_was_not_read_from_a_file_cannot_be_changed_on_disk() {
    let mut project = Project::from_text(SMALL);
    let result = project.add_to_file(&Change::Class {
        name: "Shelf".to_string(),
    });
    assert!(matches!(result, Err(ProjectError::NoFile)), "{result:?}");
    assert_eq!(project.text(), SMALL);
}

#[test]
fn canonical_text_is_the_layout_that_fmt_writes_and_a_comment_is_refused() {
    let project = Project::from_text(SMALL);
    assert_eq!(
        project.canonical_text().unwrap(),
        canon::format_text(SMALL).unwrap()
    );
    // The shop has comments, which the layout cannot keep yet.
    let shop = Project::open(&shop_dir()).unwrap();
    assert!(matches!(
        shop.canonical_text(),
        Err(ProjectError::Format(FormatError::Comment { .. }))
    ));
}

#[test]
fn a_refusal_says_what_went_wrong_in_words() {
    assert_eq!(
        ProjectError::NoFile.to_string(),
        "the design was not read from a file, so it cannot be changed on disk"
    );
    let message = Project::from_text(BROKEN).show().unwrap_err().to_string();
    assert!(message.starts_with("the design has errors ("), "{message}");
    assert!(message.contains("1 error"), "{message}");
}

#[test]
fn a_file_with_errors_is_refused_by_add_to_file_with_its_report_and_is_not_changed() {
    let dir = folder("add-broken");
    std::fs::write(dir.join("ontology.yaml"), BROKEN).expect("the design is written");
    let mut project = Project::open(&dir).unwrap();
    let result = project.add_to_file(&Change::Class {
        name: "Shelf".to_string(),
    });
    assert!(
        matches!(&result, Err(ProjectError::Invalid(report)) if report.has_errors()),
        "{result:?}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("ontology.yaml")).unwrap(),
        BROKEN
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_change_to_a_missing_file_is_named_by_its_own_name_and_leaves_the_project_as_it_was() {
    let dir = folder("add-missing");
    let path = dir.join("design.yaml");
    std::fs::write(&path, SMALL).expect("the design is written");
    let mut project = Project::open(&path).unwrap();
    std::fs::remove_file(&path).expect("the file is removed");
    let error = project
        .add_to_file(&Change::Class {
            name: "Shelf".to_string(),
        })
        .expect_err("a missing file cannot be changed");
    assert!(matches!(error, ProjectError::File { .. }), "{error:?}");
    assert!(error.to_string().contains("design.yaml"), "{error}");
    assert!(!error.to_string().contains("ontology.yaml"), "{error}");
    assert_eq!(project.text(), SMALL);
    assert_eq!(project.classes().unwrap(), ["Customer"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn open_reads_a_design_file_by_its_own_name() {
    let dir = folder("open-file");
    let path = dir.join("design.yaml");
    std::fs::write(&path, SMALL).expect("the design is written");
    let project = Project::open(&path).expect("the file opens");
    assert_eq!(project.path(), Some(path.as_path()));
    assert_eq!(project.classes().unwrap(), ["Customer"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_is_not_utf8_is_reported_and_not_checked() {
    let dir = folder("open-bytes");
    std::fs::write(
        dir.join("ontology.yaml"),
        b"name: shop\nversion: 0.1.0\ndescription: caf\xe9\n",
    )
    .expect("the file is written");
    let project = Project::open(&dir).expect("the file opens");
    assert!(project
        .report()
        .diagnostics
        .iter()
        .any(|d| d.code == "LAT-E010"));
    assert!(project.schema().is_none());
    assert!(project.text().contains('\u{fffd}'));
    refused_with_errors(project.show());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A grandparent, a parent, and a child, so that the child inherits through two levels.
const CHAIN: &str = "name: demo
version: 0.1.0
classes:
  Root:
    description: The root.
    attributes:
      code: {type: string, required: true, unique: true}
  Party:
    is_a: Root
    description: A person or organisation.
    attributes:
      name: {type: string, required: true}
  Customer:
    is_a: Party
    description: A buyer.
    attributes:
      email: {type: string}
";

#[test]
fn a_class_inherits_through_every_ancestor_and_each_member_names_its_owner() {
    let project = Project::from_text(CHAIN);
    let customer = project.class("Customer").unwrap();
    assert_eq!(customer.parent.as_deref(), Some("Party"));
    assert_eq!(
        customer.attributes,
        vec![
            attribute("email", "Customer", "string"),
            AttributeInfo {
                required: true,
                ..attribute("name", "Party", "string")
            },
            AttributeInfo {
                required: true,
                unique: true,
                ..attribute("code", "Root", "string")
            },
        ]
    );
}

#[test]
fn a_design_whose_parents_do_not_resolve_is_refused_by_the_query() {
    let cycle = Project::from_text(
        "name: demo
version: 0.1.0
classes:
  Alpha:
    is_a: Beta
    description: A.
  Beta:
    is_a: Alpha
    description: B.
",
    );
    refused_with_errors(cycle.class("Alpha"));
    let missing = Project::from_text(
        "name: demo
version: 0.1.0
classes:
  Alpha:
    is_a: Missing
    description: A.
",
    );
    refused_with_errors(missing.class("Alpha"));
}

#[test]
fn a_quoted_hash_is_refused_by_the_layout_with_the_commands_advice() {
    let project = Project::from_text(
        "name: shop
version: 0.1.0
classes:
  Note:
    description: \"A # sign\"
",
    );
    let error = project.canonical_text().unwrap_err();
    assert!(
        matches!(error, ProjectError::Format(FormatError::Comment { .. })),
        "{error:?}"
    );
    let message = error.to_string();
    assert!(
        message.contains("'#' that may start a comment"),
        "{message}"
    );
    assert!(message.contains(r"write it as \x23"), "{message}");
}
