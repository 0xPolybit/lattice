//! Tests for `lattice add` on the layout of a file: line breaks, quotes, block scalars, comments,
//! indentation, the byte-order mark, and the rules that the other add tests do not reach.

use std::path::Path;

use lattice_ontology::add::{add_to_text, AddError, AttributeSpec, Change, RelationSpec};
use lattice_ontology::load_text;

fn read_fixture(name: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(root.join("tests/fixtures").join(name))
        .unwrap_or_else(|e| panic!("cannot read the fixture {name}: {e}"))
}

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

fn relation(class: &str, spec: &str) -> Change {
    Change::Relation {
        class: class.to_string(),
        spec: RelationSpec::parse(spec).expect("the spec is valid"),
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
fn a_file_with_mixed_line_breaks_keeps_each_break() {
    let original = "name: demo\r\nversion: 0.1.0\nclasses:\n  A:\n    description: A.\n";
    let result = add_to_text(original, &class("B")).expect("the class is added");
    assert_eq!(
        result,
        "name: demo\r\nversion: 0.1.0\nclasses:\n  A:\n    description: A.\n  B: {}\n"
    );
    assert_checks(&result);
}

#[test]
fn four_space_indentation_is_followed() {
    let original =
        "name: demo\nversion: 0.1.0\nclasses:\n    Thing:\n        description: A thing.\n";
    let result =
        add_to_text(original, &attribute("Thing", "label:string")).expect("the attribute is added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n    Thing:\n        description: A thing.\n        attributes:\n            label: {type: string}\n"
    );
    assert_checks(&result);
}

#[test]
fn a_single_quoted_class_name_is_found() {
    let original =
        "name: demo\nversion: 0.1.0\nclasses:\n  'Customer':\n    description: A buyer.\n";
    let result = add_to_text(original, &attribute("Customer", "email:string"))
        .expect("the attribute is added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  'Customer':\n    description: A buyer.\n    attributes:\n      email: {type: string}\n"
    );
    assert_checks(&result);
}

#[test]
fn a_doubled_quote_inside_a_single_quoted_name_is_read_as_one_quote() {
    let original =
        "name: demo\nversion: 0.1.0\nclasses:\n  'Shop''s bag':\n    description: A bag.\n";
    let result = add_to_text(original, &attribute("Shop's bag", "size:integer"))
        .expect("the attribute is added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  'Shop''s bag':\n    description: A bag.\n    attributes:\n      size: {type: integer}\n"
    );
    assert_checks(&result);
}

#[test]
fn a_double_quoted_class_name_with_accents_is_found() {
    let original =
        "name: demo\nversion: 0.1.0\nclasses:\n  \"Café Order\":\n    description: An order.\n";
    let result = add_to_text(original, &attribute("Café Order", "total:decimal"))
        .expect("the attribute is added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  \"Café Order\":\n    description: An order.\n    attributes:\n      total: {type: decimal}\n"
    );
    assert_checks(&result);
}

#[test]
fn a_block_scalar_with_a_hash_line_is_text_and_entries_go_after_it() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\n  Customer:\n    description: |\n      A buyer.\n      # a hash line in the text\n";
    let with_class = add_to_text(original, &class("Invoice")).expect("the class is added");
    assert_eq!(with_class, format!("{original}  Invoice: {{}}\n"));
    assert_checks(&with_class);
    let with_attribute = add_to_text(original, &attribute("Customer", "email:string"))
        .expect("the attribute is added");
    assert_eq!(
        with_attribute,
        format!("{original}    attributes:\n      email: {{type: string}}\n")
    );
    assert_checks(&with_attribute);
}

#[test]
fn comments_after_the_last_entry_stay_after_the_new_section() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\n  Customer:\n    description: A buyer.\n    # trailing note\n";
    let result = add_to_text(original, &attribute("Customer", "email:string"))
        .expect("the attribute is added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  Customer:\n    description: A buyer.\n    attributes:\n      email: {type: string}\n    # trailing note\n"
    );
    assert_checks(&result);
}

#[test]
fn a_missing_relations_section_is_made_for_the_first_relation() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\n  Customer:\n    attributes:\n      name: {type: string}\n";
    let result = add_to_text(original, &relation("Customer", "buyer:Customer:one"))
        .expect("the relation is added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  Customer:\n    attributes:\n      name: {type: string}\n    relations:\n      buyer: {to: Customer}\n"
    );
    assert_checks(&result);
}

#[test]
fn a_byte_order_mark_is_kept_at_the_start() {
    let original = "\u{feff}name: demo\nversion: 0.1.0\nclasses:\n  Thing: {}\n";
    let result =
        add_to_text(original, &attribute("Thing", "label:string")).expect("the attribute is added");
    assert_eq!(
        result,
        "\u{feff}name: demo\nversion: 0.1.0\nclasses:\n  Thing:\n    attributes:\n      label: {type: string}\n"
    );
    assert_checks(&result);
}

#[test]
fn an_attribute_cannot_reuse_a_relation_name_in_the_same_class() {
    let original = read_fixture("shop-no-comments.yaml");
    let error = add_to_text(&original, &attribute("Order", "customer:string")).unwrap_err();
    assert!(matches!(error, AddError::Duplicate { .. }), "{error}");
}

#[test]
fn every_reserved_name_is_refused() {
    let original = read_fixture("shop-no-comments.yaml");
    for name in ["op", "at", "source", "class"] {
        let error =
            add_to_text(&original, &attribute("Customer", &format!("{name}:string"))).unwrap_err();
        assert!(
            matches!(error, AddError::Reserved(ref reserved) if reserved == name),
            "{name}: {error}"
        );
    }
}

#[test]
fn an_enum_can_be_the_type_of_a_new_attribute() {
    let original = read_fixture("shop-no-comments.yaml");
    let result = add_to_text(&original, &attribute("Order", "stage:OrderStatus"))
        .expect("the attribute is added");
    assert!(
        result.contains("      stage: {type: OrderStatus}\n"),
        "{result}"
    );
    assert_checks(&result);
}

#[test]
fn a_class_used_as_a_type_is_explained_with_a_relation() {
    let original = read_fixture("shop-no-comments.yaml");
    let error = add_to_text(&original, &attribute("Customer", "order:Order")).unwrap_err();
    assert!(
        matches!(error, AddError::TypeIsClass(ref ty) if ty == "Order"),
        "{error}"
    );
    assert!(
        error
            .help()
            .unwrap_or_default()
            .contains("add rel CLASS name:Order:one"),
        "{error}"
    );
}
