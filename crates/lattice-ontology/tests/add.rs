//! Tests for `lattice add`: where the new lines go, what is kept, and what is refused.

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
fn a_new_class_goes_after_the_last_class() {
    let original = read_fixture("shop-no-comments.yaml");
    let result = add_to_text(&original, &class("Invoice")).expect("the class is added");
    assert_eq!(result, format!("{original}  Invoice: {{}}\n"));
    assert_checks(&result);
}

#[test]
fn a_new_attribute_goes_after_the_last_attribute_of_its_class() {
    let original = read_fixture("shop-no-comments.yaml");
    let result = add_to_text(&original, &attribute("Order", "total:decimal:required"))
        .expect("the attribute is added");
    let expected = original.replace(
        "      status:    {type: OrderStatus, required: true}\n",
        "      status:    {type: OrderStatus, required: true}\n      total: {type: decimal, required: true}\n",
    );
    assert_eq!(result, expected);
    assert_checks(&result);
}

#[test]
fn a_new_relation_goes_after_the_last_relation_of_its_class() {
    let original = read_fixture("shop-no-comments.yaml");
    let result = add_to_text(&original, &relation("Order", "payer:Customer:one:required"))
        .expect("the relation is added");
    let expected = original.replace(
        "      items:    {to: Product, many: true}\n",
        "      items:    {to: Product, many: true}\n      payer: {to: Customer, required: true}\n",
    );
    assert_eq!(result, expected);
    assert_checks(&result);
}

#[test]
fn a_class_with_no_members_is_opened_for_its_first_attribute() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\n  Thing: {}\n";
    let result =
        add_to_text(original, &attribute("Thing", "label:string")).expect("the attribute is added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  Thing:\n    attributes:\n      label: {type: string}\n"
    );
    assert_checks(&result);
}

#[test]
fn an_empty_attributes_section_is_opened_for_its_first_attribute() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\n  Thing:\n    attributes: {}\n";
    let result =
        add_to_text(original, &attribute("Thing", "label:string")).expect("the attribute is added");
    assert_eq!(
        result,
        "name: demo\nversion: 0.1.0\nclasses:\n  Thing:\n    attributes:\n      label: {type: string}\n"
    );
    assert_checks(&result);
}

#[test]
fn comments_and_the_rest_of_the_file_are_kept() {
    let original = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/shop/ontology.yaml"),
    )
    .expect("the shop example is read");
    assert!(original.contains("# exactly one customer"));
    let result = add_to_text(&original, &class("Invoice")).expect("the class is added");
    assert!(result.starts_with(&original), "{result}");
    assert_checks(&result);
}

#[test]
fn windows_line_endings_are_kept() {
    let original =
        "name: shop\r\nversion: 0.1.0\r\nclasses:\r\n  Customer:\r\n    description: A buyer.\r\n";
    let result = add_to_text(original, &class("Invoice")).expect("the class is added");
    assert_eq!(
        result,
        "name: shop\r\nversion: 0.1.0\r\nclasses:\r\n  Customer:\r\n    description: A buyer.\r\n  Invoice: {}\r\n"
    );
    assert_checks(&result);
}

#[test]
fn a_file_without_a_final_line_break_is_left_without_one() {
    let original = "name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    description: A buyer.";
    let result = add_to_text(original, &class("Invoice")).expect("the class is added");
    assert_eq!(
        result,
        "name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    description: A buyer.\n  Invoice: {}"
    );
    assert_checks(&result);
}

#[test]
fn a_class_that_already_exists_is_refused() {
    let original = read_fixture("shop-no-comments.yaml");
    let error = add_to_text(&original, &class("Customer")).unwrap_err();
    assert!(
        matches!(error, AddError::ClassExists(ref name) if name == "Customer"),
        "{error}"
    );
}

#[test]
fn a_class_name_must_be_camel_case() {
    let original = read_fixture("shop-no-comments.yaml");
    let error = add_to_text(&original, &class("invoice")).unwrap_err();
    assert!(
        matches!(error, AddError::BadName { kind: "class", .. }),
        "{error}"
    );
    assert_eq!(
        error.help().as_deref(),
        Some("class names use CamelCase, such as CustomerOrder")
    );
}

#[test]
fn an_unknown_class_gets_the_closest_name_as_a_hint() {
    let original = read_fixture("shop-no-comments.yaml");
    let error = add_to_text(&original, &attribute("Custmer", "total:decimal")).unwrap_err();
    assert_eq!(
        error.help().as_deref(),
        Some("did you mean 'Customer'?"),
        "{error}"
    );
}

#[test]
fn a_reserved_name_is_refused() {
    let original = read_fixture("shop-no-comments.yaml");
    let error = add_to_text(&original, &attribute("Customer", "id:string")).unwrap_err();
    assert!(
        matches!(error, AddError::Reserved(ref name) if name == "id"),
        "{error}"
    );
}

#[test]
fn an_attribute_name_must_be_snake_case() {
    let original = read_fixture("shop-no-comments.yaml");
    let error = add_to_text(&original, &attribute("Customer", "Total:string")).unwrap_err();
    assert!(
        matches!(
            error,
            AddError::BadName {
                kind: "attribute",
                ..
            }
        ),
        "{error}"
    );
}

#[test]
fn an_unknown_type_gets_the_closest_type_as_a_hint() {
    let original = read_fixture("shop-no-comments.yaml");
    let error = add_to_text(&original, &attribute("Product", "total:deciml")).unwrap_err();
    assert_eq!(
        error.help().as_deref(),
        Some("did you mean 'decimal'?"),
        "{error}"
    );
}

#[test]
fn a_name_already_used_in_the_class_is_refused() {
    let original = read_fixture("shop-no-comments.yaml");
    let error = add_to_text(&original, &attribute("Customer", "name:string")).unwrap_err();
    assert!(
        matches!(error, AddError::Duplicate { ref class, ref name } if class == "Customer" && name == "name"),
        "{error}"
    );
    let error = add_to_text(&original, &relation("Order", "items:Product:many")).unwrap_err();
    assert!(matches!(error, AddError::Duplicate { .. }), "{error}");
}

#[test]
fn unique_and_many_together_are_refused() {
    let original = read_fixture("shop-no-comments.yaml");
    let error =
        add_to_text(&original, &attribute("Product", "tags:string:unique:many")).unwrap_err();
    assert!(matches!(error, AddError::UniqueAndMany), "{error}");
}

#[test]
fn an_unknown_relation_target_gets_the_closest_class_as_a_hint() {
    let original = read_fixture("shop-no-comments.yaml");
    let error = add_to_text(&original, &relation("Order", "buyer:Custmer:one")).unwrap_err();
    assert_eq!(
        error.help().as_deref(),
        Some("did you mean 'Customer'?"),
        "{error}"
    );
}

#[test]
fn a_package_target_is_refused() {
    let original = read_fixture("shop-no-comments.yaml");
    let error =
        add_to_text(&original, &relation("Order", "party:schema-core:Party:one")).unwrap_err();
    assert!(
        matches!(error, AddError::PackageTarget(ref target) if target == "schema-core:Party"),
        "{error}"
    );
}

#[test]
fn a_bad_attribute_spec_is_refused() {
    assert!(AttributeSpec::parse("total").is_err());
    assert!(AttributeSpec::parse("total:decimal:shiny").is_err());
    assert!(AttributeSpec::parse("total:decimal:required:required").is_err());
}

#[test]
fn a_bad_relation_spec_is_refused() {
    assert!(RelationSpec::parse("customer:Customer").is_err());
    assert!(RelationSpec::parse("customer:Customer:two").is_err());
    assert!(RelationSpec::parse("customer:Customer:one:unique").is_err());
}

#[test]
fn a_file_with_errors_is_refused_and_nothing_is_added() {
    let original = read_fixture("shop-typo.yaml");
    let error = add_to_text(&original, &class("Invoice")).unwrap_err();
    assert!(matches!(error, AddError::Invalid { .. }), "{error}");
}

#[test]
fn a_class_written_on_one_line_is_refused_for_a_new_attribute() {
    let original = "name: demo\nversion: 0.1.0\nclasses:\n  Thing: {description: A thing.}\n";
    let error = add_to_text(original, &attribute("Thing", "label:string")).unwrap_err();
    assert!(matches!(error, AddError::Layout(_)), "{error}");
}

#[test]
fn classes_written_on_one_line_are_refused_for_a_new_class() {
    let original = "name: demo\nversion: 0.1.0\nclasses: {Thing: {}}\n";
    let error = add_to_text(original, &class("Invoice")).unwrap_err();
    assert!(matches!(error, AddError::Layout(_)), "{error}");
}

#[test]
fn attributes_written_on_one_line_are_refused_for_a_new_attribute() {
    let original =
        "name: demo\nversion: 0.1.0\nclasses:\n  Thing:\n    attributes: {label: {type: string}}\n";
    let error = add_to_text(original, &attribute("Thing", "size:integer")).unwrap_err();
    assert!(matches!(error, AddError::Layout(_)), "{error}");
}
