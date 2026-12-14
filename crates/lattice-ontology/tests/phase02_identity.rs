use std::path::PathBuf;

use lattice_ontology::diff::Category;
use lattice_ontology::export::Format;
use lattice_ontology::project::Project;
use lattice_ontology::report::check_text;

const IDENTIFIED: &str = "name: people
version: 1.0.0
enums:
  Status:
    iri: https://example.org/terms/status
    deprecated: Use CurrentStatus.
    values:
      - name: old
        iri: https://example.org/terms/status/old
        deprecated: Use Status.current.
      - current
classes:
  Person:
    description: A person.
    iri: https://example.org/terms/person
    deprecated: Use Human.
    attributes:
      name:
        type: string
        iri: https://example.org/terms/person/name
        deprecated: Use display_name.
    relations:
      friend:
        to: Person
        iri: https://example.org/terms/person/friend
";

fn folder(label: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("lattice-phase02-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the temporary project exists");
    folder
}

#[test]
fn identity_and_deprecation_metadata_survive_formatting_and_queries() {
    let project = Project::from_text(IDENTIFIED);
    assert!(!project.report().has_errors(), "{:?}", project.report());

    let formatted = project.canonical_text().expect("the ontology formats");
    assert!(formatted.contains("iri: \"https://example.org/terms/person\""));
    assert!(formatted.contains("deprecated: Use Human."));
    assert!(formatted.contains("- name: old"));
    assert!(!Project::from_text(&formatted).report().has_errors());

    let class = project.class("Person").expect("the class is queryable");
    assert_eq!(
        class.iri.as_deref(),
        Some("https://example.org/terms/person")
    );
    assert_eq!(class.deprecated.as_deref(), Some("Use Human."));
    assert_eq!(
        class.attributes[0].iri.as_deref(),
        Some("https://example.org/terms/person/name")
    );
    assert_eq!(
        class.relations[0].iri.as_deref(),
        Some("https://example.org/terms/person/friend")
    );
    let status = &project.enums().unwrap()[0];
    assert_eq!(
        status.iri.as_deref(),
        Some("https://example.org/terms/status")
    );
    assert_eq!(
        status.value_details[0].iri.as_deref(),
        Some("https://example.org/terms/status/old")
    );
    assert_eq!(
        status.value_details[0].deprecated.as_deref(),
        Some("Use Status.current.")
    );
}

#[test]
fn identity_iris_must_be_absolute_and_deprecation_notes_non_empty() {
    let report = check_text(
        "name: people\nversion: 1.0.0\nclasses:\n  Person:\n    description: A person.\n    iri: person\n    deprecated: '  '\n",
    );
    let errors: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == "LAT-E021")
        .collect();
    assert_eq!(errors.len(), 2, "{:?}", report.diagnostics);
    assert!(errors.iter().all(|error| error.help.is_some()));
}

#[test]
fn a_rename_that_keeps_its_iri_is_cosmetic_and_dropping_an_iri_is_breaking() {
    let old = Project::from_text(
        "name: people\nversion: 1.0.0\nclasses:\n  Person:\n    description: A person.\n    iri: https://example.org/terms/person\n",
    );
    let renamed = Project::from_text(
        "name: people\nversion: 1.0.0\nclasses:\n  Human:\n    description: A person.\n    iri: https://example.org/terms/person\n",
    );
    let changes = old.diff(&renamed).unwrap();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].category, Category::Cosmetic);
    assert!(changes[0].message.contains("renamed from Person to Human"));

    let without_iri = Project::from_text(
        "name: people\nversion: 1.0.0\nclasses:\n  Person:\n    description: A person.\n",
    );
    let changes = old.diff(&without_iri).unwrap();
    assert!(changes.iter().any(|change| {
        change.category == Category::Breaking && change.message == "identity IRI removed"
    }));
}

#[test]
fn a_changed_identity_iri_is_reported_as_a_breaking_identity_change() {
    let old = Project::from_text(
        "name: people\nversion: 1.0.0\nclasses:\n  Person:\n    description: A person.\n    iri: https://example.org/terms/person\n",
    );
    let new = Project::from_text(
        "name: people\nversion: 1.0.0\nclasses:\n  Person:\n    description: A person.\n    iri: https://example.org/terms/human\n",
    );
    let changes = old.diff(&new).unwrap();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].category, Category::Breaking);
    assert_eq!(
        changes[0].message,
        "identity IRI changed from https://example.org/terms/person to https://example.org/terms/human"
    );
}

#[test]
fn python_and_typescript_carry_identity_and_deprecation_notes() {
    let project = Project::from_text(
        "name: people\nversion: 1.0.0\nenums:\n  Status:\n    iri: https://example.org/terms/status\n    deprecated: Use CurrentStatus.\n    values:\n      - name: old\n        iri: https://example.org/terms/status/old\n        deprecated: Use current.\n      - current\nclasses:\n  Person:\n    description: A person.\n    iri: https://example.org/terms/person\n    deprecated: Use Human.\n    attributes:\n      name:\n        type: string\n        iri: https://example.org/terms/person/name\n        deprecated: Use display_name.\n    relations:\n      friend:\n        to: Person\n        deprecated: Use knows.\n",
    );
    let python = project.export(Format::Python).unwrap();
    assert!(
        python.contains("identity IRI: https://example.org/terms/status"),
        "{python}"
    );
    assert!(
        python.contains("deprecated: Use CurrentStatus."),
        "{python}"
    );

    let typescript = project.export(Format::TypeScript).unwrap();
    for note in [
        "identity IRI: https://example.org/terms/person",
        "deprecated: Use Human.",
        "identity IRI: https://example.org/terms/person/name",
        "deprecated: Use display_name.",
        "deprecated: Use knows.",
        "deprecated: Use current.",
    ] {
        assert!(typescript.contains(note), "{typescript}");
    }
}

#[test]
fn shacl_carries_deprecation_notes_in_shape_descriptions() {
    let project = Project::from_text(
        "name: people\nversion: 1.0.0\nnamespace: \"https://example.org/people#\"\nclasses:\n  Person:\n    description: A person.\n    deprecated: Use Human.\n    attributes:\n      name:\n        type: string\n        description: The name.\n        deprecated: Use display_name.\n    relations:\n      friend:\n        to: Person\n        deprecated: Use knows.\n",
    );
    let shacl = project.export(Format::Shacl).unwrap();
    assert!(
        shacl.contains("A person. Deprecated: Use Human."),
        "{shacl}"
    );
    assert!(
        shacl.contains("The name. Deprecated: Use display_name."),
        "{shacl}"
    );
    assert!(shacl.contains("Deprecated: Use knows."), "{shacl}");
}

#[test]
fn linkml_projects_mappings_on_attributes_and_relations() {
    let folder = folder("linkml-slot-mappings");
    std::fs::write(
        folder.join("ontology.yaml"),
        "name: people\nversion: 1.0.0\nnamespace: \"https://example.org/people#\"\nenums:\n  Status:\n    values:\n      - name: old\n        iri: https://example.org/terms/status/old\n      - current\nclasses:\n  Person:\n    description: A person.\n    attributes:\n      email:\n        type: string\n        iri: https://example.org/terms/person/email\n      status: {type: Status}\n    relations:\n      friend: {to: Person}\n  Human:\n    description: A human.\n    attributes:\n      mail:\n        type: string\n        iri: https://example.org/terms/human/mail\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("mappings.yaml"),
        "mappings:\n  - from: Person.email\n    to: Human.mail\n    match: exact\n    evidence: Both are email addresses.\n  - from: Person.friend\n    to: Person\n    match: close\n    evidence: Both link people.\n",
    )
    .unwrap();
    let project = Project::open(&folder).unwrap();
    assert!(!project.report().has_errors(), "{:?}", project.report());
    let linkml = project.export(Format::LinkML).unwrap();
    assert!(
        linkml.contains("exact_mappings: [\"https://example.org/terms/human/mail\"]"),
        "{linkml}"
    );
    assert!(
        linkml.contains("close_mappings: [\"https://example.org/people#Person\"]"),
        "{linkml}"
    );
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn linkml_does_not_invent_a_meaning_for_a_value_without_an_iri() {
    let folder = folder("linkml-meaning");
    std::fs::write(
        folder.join("ontology.yaml"),
        "name: people\nversion: 1.0.0\nnamespace: \"https://example.org/people#\"\nenums:\n  Status:\n    values:\n      - name: old\n        iri: https://example.org/terms/status/old\n      - current\nclasses:\n  Person:\n    description: A person.\n    attributes:\n      status: {type: Status}\n",
    )
    .unwrap();
    let project = Project::open(&folder).unwrap();
    let linkml = project.export(Format::LinkML).unwrap();
    assert!(
        linkml.contains("meaning: \"https://example.org/terms/status/old\""),
        "{linkml}"
    );
    assert!(!linkml.contains("Status.current"), "{linkml}");
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_rename_with_a_stable_iri_keeps_its_mappings() {
    let folder = folder("mapping-rename");
    let write = |name: &str, class: &str, from: &str| {
        std::fs::write(
            folder.join(format!("{name}/ontology.yaml")),
            format!(
                "name: people\nversion: 1.0.0\nclasses:\n  {class}:\n    description: A person.\n    iri: https://example.org/terms/person\n  Human:\n    description: A human.\n    iri: https://example.org/terms/human\n"
            ),
        )
        .unwrap();
        std::fs::write(
            folder.join(format!("{name}/mappings.yaml")),
            format!(
                "mappings:\n  - from: {from}\n    to: Human\n    match: close\n    evidence: Both describe people.\n"
            ),
        )
        .unwrap();
    };
    std::fs::create_dir_all(folder.join("old")).unwrap();
    std::fs::create_dir_all(folder.join("new")).unwrap();
    write("old", "Person", "Person");
    write("new", "Human2", "Human2");

    let old = Project::open(&folder.join("old")).unwrap();
    let new = Project::open(&folder.join("new")).unwrap();
    assert!(!old.report().has_errors(), "{:?}", old.report());
    assert!(!new.report().has_errors(), "{:?}", new.report());
    let changes = old.diff(&new).unwrap();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].category, Category::Cosmetic);
    assert!(changes[0].message.contains("renamed from Person to Human2"));
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_mapping_evidence_change_is_cosmetic() {
    let folder = folder("mapping-evidence");
    let write = |name: &str, evidence: &str| {
        std::fs::write(
            folder.join(format!("{name}/ontology.yaml")),
            "name: people\nversion: 1.0.0\nclasses:\n  Person:\n    description: A person.\n  Human:\n    description: A human.\n",
        )
        .unwrap();
        std::fs::write(
            folder.join(format!("{name}/mappings.yaml")),
            format!(
                "mappings:\n  - from: Person\n    to: Human\n    match: close\n    evidence: {evidence}\n"
            ),
        )
        .unwrap();
    };
    std::fs::create_dir_all(folder.join("old")).unwrap();
    std::fs::create_dir_all(folder.join("new")).unwrap();
    write("old", "Shared definitions.");
    write("new", "Shared examples.");

    let old = Project::open(&folder.join("old")).unwrap();
    let new = Project::open(&folder.join("new")).unwrap();
    let changes = old.diff(&new).unwrap();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].category, Category::Cosmetic);
    assert_eq!(
        changes[0].message,
        "mapping evidence changed: Person -> Human"
    );
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn mappings_need_existing_terms_and_evidence_and_linkml_projects_them() {
    let folder = folder("mappings");
    std::fs::write(
        folder.join("ontology.yaml"),
        "name: people\nversion: 1.0.0\nclasses:\n  Person:\n    description: A person.\n    iri: https://example.org/terms/person\n  Human:\n    description: A person.\n    iri: https://example.org/terms/human\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("mappings.yaml"),
        "mappings:\n  - from: Person\n    to: Human\n    match: close\n    evidence: Shared definitions in the domain glossary.\n",
    )
    .unwrap();
    let project = Project::open(&folder).expect("the project file is readable");
    assert!(!project.report().has_errors(), "{:?}", project.report());
    let linkml = project.export(Format::LinkML).expect("LinkML is written");
    assert!(linkml.contains("class_uri: \"https://example.org/terms/person\""));
    assert!(linkml.contains("close_mappings: [\"https://example.org/terms/human\"]"));

    std::fs::write(
        folder.join("mappings.yaml"),
        "mappings:\n  - from: Person\n    to: Missing\n    match: exact\n    evidence: ''\n",
    )
    .unwrap();
    let invalid = Project::open(&folder).unwrap();
    assert!(invalid.report().has_errors());
    assert!(invalid
        .report()
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.message.contains("does not exist")));
    assert!(invalid
        .report()
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.message.contains("non-empty evidence")));
    let _ = std::fs::remove_dir_all(folder);
}
