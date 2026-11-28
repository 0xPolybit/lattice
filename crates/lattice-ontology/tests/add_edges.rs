//! Tests for `lattice add` on inputs that the reviews found: a block scalar in a sequence item, a
//! quoted key with a space before its colon, an escaped quote in a key, an enum and a class with
//! the same name, and a file whose line breaks are carriage returns only.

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
fn a_block_scalar_in_a_sequence_item_is_text() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\n  Customer:\n    description: A buyer.\n    examples:\n      - |\n        # text\n";
    let with_class = add_to_text(original, &class("Extra")).expect("the class is added");
    assert_eq!(with_class, format!("{original}  Extra: {{}}\n"));
    assert_checks(&with_class);
    let with_attribute =
        add_to_text(original, &attribute("Customer", "email:string")).expect("added");
    assert_eq!(
        with_attribute,
        format!("{original}    attributes:\n      email: {{type: string}}\n")
    );
    assert_checks(&with_attribute);
}

#[test]
fn a_quoted_key_may_have_a_space_before_its_colon() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\n  'Customer' :\n    description: A buyer.\n  \"Café Order\" :\n    description: An order.\n";
    let result = add_to_text(original, &attribute("Customer", "email:string")).expect("added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  'Customer' :\n    description: A buyer.\n    attributes:\n      email: {type: string}\n  \"Café Order\" :\n    description: An order.\n"
    );
    assert_checks(&result);
    let result = add_to_text(original, &attribute("Café Order", "total:decimal")).expect("added");
    assert!(
        result.contains("    attributes:\n      total: {type: decimal}\n"),
        "{result}"
    );
    assert_checks(&result);
}

#[test]
fn an_escaped_quote_in_a_double_quoted_key_is_read() {
    let original =
        "name: demo\nversion: 0.1.0\nclasses:\n  \"Shop\\\"s bag\":\n    description: A bag.\n";
    let result = add_to_text(original, &attribute("Shop\"s bag", "size:integer")).expect("added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  \"Shop\\\"s bag\":\n    description: A bag.\n    attributes:\n      size: {type: integer}\n"
    );
    assert_checks(&result);
}

#[test]
fn an_enum_can_share_a_name_with_a_class_and_still_be_a_type() {
    let original = "name: demo\nversion: 0.1.0\nenums:\n  Status:\n    values: [open, closed]\nclasses:\n  Status:\n    description: A status record.\n  Customer:\n    description: A buyer.\n";
    let result = add_to_text(original, &attribute("Customer", "stage:Status")).expect("added");
    assert!(
        result.contains("    attributes:\n      stage: {type: Status}\n"),
        "{result}"
    );
    assert_checks(&result);
}

#[test]
fn a_file_with_only_carriage_returns_can_be_added_to() {
    let original = "name: demo\rversion: 0.1.0\rclasses:\r  A:\r    description: A.\r";
    let result = add_to_text(original, &class("B")).expect("the class is added");
    assert_eq!(
        result,
        "name: demo\rversion: 0.1.0\rclasses:\r  A:\r    description: A.\r  B: {}\r"
    );
    assert_checks(&result);
}
