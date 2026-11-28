//! Tests for `lattice add` on the inputs that the third review found: a tab before a comment, a
//! quoted scalar that runs over several lines with a `#` line in it, comments indented under an
//! entry, a quoted key, a line break at the end of a file, and an empty flow mapping with spaces.

use lattice_ontology::add::{add_to_text, AttributeSpec, Change, RelationSpec};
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
fn a_tab_before_a_comment_is_a_comment() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\n  A:\n    description: |\t# note\n      text\n      # last line\n";
    let result = add_to_text(original, &attribute("A", "label:string")).expect("added");
    assert_eq!(
        result,
        format!("{original}    attributes:\n      label: {{type: string}}\n")
    );
    assert_checks(&result);

    let original = "name: demo\nversion: 0.1.0\nclasses:\n  A: {}\t# note\n";
    let result = add_to_text(original, &attribute("A", "label:string")).expect("added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  A:\t# note\n    attributes:\n      label: {type: string}\n"
    );
    assert_checks(&result);
}

#[test]
fn a_quoted_scalar_over_several_lines_may_hold_a_hash_line() {
    let original =
        "name: demo\nversion: 0.1.0\nclasses:\n  A:\n    description: \"text\n      # end\"\n";
    let with_class = add_to_text(original, &class("C")).expect("the class is added");
    assert_eq!(with_class, format!("{original}  C: {{}}\n"));
    assert_checks(&with_class);
    let with_attribute = add_to_text(original, &attribute("A", "label:string")).expect("added");
    assert_eq!(
        with_attribute,
        format!("{original}    attributes:\n      label: {{type: string}}\n")
    );
    assert_checks(&with_attribute);
}

#[test]
fn a_comment_indented_under_an_entry_stays_with_that_entry() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\n  A:\n    description: |\n      text\n   # note about A\n";
    let result = add_to_text(original, &class("B")).expect("the class is added");
    assert_eq!(result, format!("{original}  B: {{}}\n"));
    assert_checks(&result);

    let original = "name: demo\nversion: 0.1.0\nclasses:\n  Customer: {}\n  Order:\n    attributes:\n      a: {type: string}\n      # keep with a\n";
    let result = add_to_text(original, &relation("Order", "buyer:Customer:one")).expect("added");
    assert_eq!(
        result,
        format!("{original}    relations:\n      buyer: {{to: Customer}}\n")
    );
    assert_checks(&result);
}

#[test]
fn spacing_before_the_colon_and_a_comment_are_kept_when_a_class_is_opened() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\n  'Customer' : {}  # keep me\n";
    let result = add_to_text(original, &attribute("Customer", "email:string")).expect("added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  'Customer' :  # keep me\n    attributes:\n      email: {type: string}\n"
    );
    assert_checks(&result);
}

#[test]
fn a_line_added_after_a_file_with_no_final_break_takes_the_last_break_used() {
    let original = "name: demo\r\nversion: 0.1.0\nclasses:\n  A:\n    description: A buyer.";
    let result = add_to_text(original, &class("Extra")).expect("the class is added");
    assert_eq!(
        result,
        "name: demo\r\nversion: 0.1.0\nclasses:\n  A:\n    description: A buyer.\n  Extra: {}"
    );
    assert_checks(&result);
}

#[test]
fn an_empty_flow_mapping_with_spaces_is_opened_like_one_without() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\n  Thing: { }\n";
    let result = add_to_text(original, &attribute("Thing", "label:string")).expect("added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  Thing:\n    attributes:\n      label: {type: string}\n"
    );
    assert_checks(&result);

    let original = "name: demo\nversion: 0.1.0\nclasses:\n  Thing:\n    attributes: { }\n";
    let result = add_to_text(original, &attribute("Thing", "label:string")).expect("added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  Thing:\n    attributes:\n      label: {type: string}\n"
    );
    assert_checks(&result);
}
