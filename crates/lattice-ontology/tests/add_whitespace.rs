//! Tests for `lattice add` on whitespace: a tab after a colon is a separator, and opening an empty
//! mapping keeps the whitespace around it.

use lattice_ontology::add::{add_to_text, AttributeSpec, Change};
use lattice_ontology::load_text;

fn class(name: &str) -> Change {
    Change::Class {
        name: name.to_string(),
    }
}

fn attribute(class: &str, spec: &str) -> Change {
    Change::Attribute {
        class: class.to_string(),
        spec: AttributeSpec::parse(spec).expect("the spec is valid"),
    }
}

/// The result must read back with no errors.
fn assert_checks(text: &str) {
    let (schema, report) = load_text(text);
    assert!(
        schema.is_some() && !report.has_errors(),
        "{:#?}",
        report.diagnostics
    );
}

#[test]
fn a_tab_after_the_colon_is_a_separator() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\t\n  A:\n    description: A.\n";
    let result = add_to_text(original, &class("B")).expect("the class is added");
    assert_eq!(result, format!("{original}  B: {{}}\n"));
    assert_checks(&result);

    let original = "name: demo\nversion: 0.1.0\nclasses:\n  A:\t{}\n";
    let result = add_to_text(original, &attribute("A", "label:string")).expect("added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  A:\n    attributes:\n      label: {type: string}\n"
    );
    assert_checks(&result);

    let original = "name: demo\nversion: 0.1.0\nclasses:\n  A:\n    attributes:\t{}\n";
    let result = add_to_text(original, &attribute("A", "label:string")).expect("added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  A:\n    attributes:\n      label: {type: string}\n"
    );
    assert_checks(&result);
}

#[test]
fn the_whitespace_around_an_opened_mapping_is_kept() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\n  A: {}   \n";
    let result = add_to_text(original, &attribute("A", "label:string")).expect("added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  A:   \n    attributes:\n      label: {type: string}\n"
    );
    assert_checks(&result);
}
