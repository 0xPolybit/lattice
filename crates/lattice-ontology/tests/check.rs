//! Tests for the rules in docs/schema.md. Each test names the codes it expects.

use std::path::Path;

use lattice_ontology::{check_text, Diagnostic, Report, Severity};

fn repo_file(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

fn codes(report: &Report) -> Vec<&'static str> {
    report.diagnostics.iter().map(|d| d.code).collect()
}

fn with_code<'a>(report: &'a Report, code: &str) -> Vec<&'a Diagnostic> {
    report
        .diagnostics
        .iter()
        .filter(|d| d.code == code)
        .collect()
}

/// The 1-based line and column of the first `needle`, counted in characters.
fn pos_of(text: &str, needle: &str) -> (usize, usize) {
    let index = text
        .find(needle)
        .unwrap_or_else(|| panic!("'{needle}' is not in the text"));
    let before = &text[..index];
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    (line, before[line_start..].chars().count() + 1)
}

/// A file with a valid name and version, followed by the given body.
fn file(body: &str) -> String {
    format!("name: shop\nversion: 0.1.0\n{body}")
}

#[test]
fn the_shop_example_is_clean() {
    let report = check_text(&repo_file("../../examples/shop/ontology.yaml"));
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
}

#[test]
fn a_misspelled_class_is_reported_where_it_is_written_with_a_hint() {
    let text = repo_file("tests/fixtures/shop-typo.yaml");
    let report = check_text(&text);
    assert_eq!(codes(&report), vec!["LAT-E002"]);
    let d = &report.diagnostics[0];
    assert_eq!((d.pos.line, d.pos.col), pos_of(&text, "Custmer"));
    assert_eq!(d.len, "Custmer".len());
    assert_eq!(d.help.as_deref(), Some("did you mean 'Customer'?"));
    assert_eq!(
        d.message,
        "relation 'customer' on class 'Order' points to 'Custmer', which is not a class"
    );
}

#[test]
fn crlf_line_endings_give_the_same_result() {
    let text = repo_file("../../examples/shop/ontology.yaml");
    assert!(check_text(&text.replace('\n', "\r\n"))
        .diagnostics
        .is_empty());
}

#[test]
fn a_byte_order_mark_is_ignored() {
    let text = repo_file("../../examples/shop/ontology.yaml");
    assert!(check_text(&format!("\u{feff}{text}"))
        .diagnostics
        .is_empty());
}

#[test]
fn an_empty_file_has_no_schema() {
    assert_eq!(codes(&check_text("")), vec!["LAT-E015"]);
}

#[test]
fn missing_required_keys_are_reported() {
    let report = check_text("classes:\n  Customer:\n    description: A buyer.\n");
    assert_eq!(codes(&report), vec!["LAT-E015", "LAT-E015"]);
}

#[test]
fn an_empty_list_of_classes_is_reported() {
    assert_eq!(
        codes(&check_text("name: shop\nversion: 0.1.0\nclasses: {}\n")),
        vec!["LAT-E015"]
    );
}

#[test]
fn an_unknown_type_suggests_the_closest_built_in_type() {
    let report = check_text(&file(
        "classes:\n  Customer:\n    description: A buyer.\n    attributes:\n      name: {type: String}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E001"]);
    assert_eq!(
        report.diagnostics[0].help.as_deref(),
        Some("did you mean 'string'?")
    );
}

#[test]
fn a_class_used_as_a_type_is_pointed_to_relations() {
    let report = check_text(&file(
        "classes:\n  Customer:\n    description: A buyer.\n  Order:\n    description: An order.\n    attributes:\n      buyer: {type: Customer}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E001"]);
    assert_eq!(
        report.diagnostics[0].help.as_deref(),
        Some("'Customer' is a class; link to a class with a relation instead")
    );
}

#[test]
fn a_name_used_twice_in_one_class_is_reported() {
    let report = check_text(&file(
        "classes:\n  Order:\n    description: An order.\n    attributes:\n      customer: {type: string}\n    relations:\n      customer: {to: Order}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E003"]);
}

#[test]
fn an_unknown_parent_is_reported() {
    let report = check_text(&file(
        "classes:\n  Customer:\n    description: A buyer.\n    is_a: Person\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E002"]);
}

#[test]
fn an_inheritance_cycle_is_reported_once() {
    let report = check_text(&file(
        "classes:\n  A:\n    description: First.\n    is_a: B\n  B:\n    description: Second.\n    is_a: A\n",
    ));
    let cycles = with_code(&report, "LAT-E004");
    assert_eq!(cycles.len(), 1, "{:#?}", report.diagnostics);
    assert_eq!(cycles[0].message, "inheritance cycle: A -> B -> A");
}

#[test]
fn a_class_that_inherits_from_itself_is_reported() {
    let report = check_text(&file(
        "classes:\n  Thing:\n    description: A thing.\n    is_a: Thing\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E004"]);
    assert_eq!(
        report.diagnostics[0].message,
        "class 'Thing' inherits from itself"
    );
}

#[test]
fn enum_values_must_exist_and_be_unique() {
    let report = check_text(&file(
        "enums:\n  Status:\n    values: []\n  Color:\n    values: [red, red]\nclasses:\n  Customer:\n    description: A buyer.\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E005", "LAT-E005"]);
}

#[test]
fn an_invalid_pattern_is_reported() {
    let report = check_text(&file(
        "classes:\n  Customer:\n    description: A buyer.\n    attributes:\n      code: {type: string, pattern: \"[a-z\"}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E006"]);
}

#[test]
fn min_greater_than_max_is_reported() {
    let report = check_text(&file(
        "classes:\n  Product:\n    description: An item.\n    attributes:\n      amount: {type: integer, min: 10, max: 5}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E007"]);
}

#[test]
fn unique_and_many_together_are_reported() {
    let report = check_text(&file(
        "classes:\n  Customer:\n    description: A buyer.\n    attributes:\n      tag: {type: string, unique: true, many: true}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E008"]);
}

#[test]
fn the_old_package_import_form_gets_a_migration_error() {
    let report = check_text(&file(
        "imports:\n  schema-core: \"^1.2\"\nclasses:\n  Customer:\n    description: A buyer.\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E009"]);
    assert!(report.diagnostics[0]
        .message
        .contains("rewrite it as a local path import"));
    assert!(report.diagnostics[0]
        .help
        .as_deref()
        .unwrap()
        .contains("does not infer a path"));
}

#[test]
fn a_reference_to_a_package_cannot_be_checked_yet() {
    let report = check_text(&file(
        "classes:\n  Order:\n    description: An order.\n    relations:\n      buyer: {to: schema-core:Party}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E009"]);
}

#[test]
fn a_class_name_that_is_not_camel_case_gets_a_warning_with_a_suggestion() {
    let report = check_text(&file("classes:\n  customer:\n    description: A buyer.\n"));
    assert_eq!(codes(&report), vec!["LAT-W001"]);
    assert_eq!(
        report.diagnostics[0].help.as_deref(),
        Some("use CamelCase, such as 'Customer'")
    );
    assert!(!report.has_errors());
}

#[test]
fn an_attribute_name_that_is_not_snake_case_gets_a_warning_with_a_suggestion() {
    let report = check_text(&file(
        "classes:\n  Order:\n    description: An order.\n    attributes:\n      placedAt: {type: datetime}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-W001"]);
    assert_eq!(
        report.diagnostics[0].help.as_deref(),
        Some("use snake_case, such as 'placed_at'")
    );
}

#[test]
fn a_class_without_a_description_gets_a_warning() {
    let report = check_text(&file("classes:\n  Customer: {}\n"));
    assert_eq!(codes(&report), vec!["LAT-W002"]);
    assert!(!report.has_errors());
}

#[test]
fn a_unit_on_a_text_attribute_gets_a_warning() {
    let report = check_text(&file(
        "classes:\n  Customer:\n    description: A buyer.\n    attributes:\n      name: {type: string, unit: kg}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-W003"]);
}

#[test]
fn a_reserved_name_is_an_error() {
    let report = check_text(&file(
        "classes:\n  Customer:\n    description: A buyer.\n    attributes:\n      id: {type: string}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E019"]);
}

#[test]
fn a_bad_package_name_and_version_are_errors() {
    let report =
        check_text("name: Shop\nversion: 1.0\nclasses:\n  Customer:\n    description: A buyer.\n");
    assert_eq!(codes(&report), vec!["LAT-E018", "LAT-E018"]);
}

#[test]
fn an_unknown_key_is_reported_with_the_closest_key() {
    let report = check_text(&file(
        "classes:\n  Customer:\n    description: A buyer.\n    attributes:\n      email: {type: string, requird: true}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E017"]);
    assert_eq!(
        report.diagnostics[0].help.as_deref(),
        Some("did you mean 'required'?")
    );
}

#[test]
fn a_missing_type_is_reported() {
    let report = check_text(&file(
        "classes:\n  Customer:\n    description: A buyer.\n    attributes:\n      email: {required: true}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E015"]);
}

#[test]
fn a_quoted_boolean_is_reported() {
    let report = check_text(&file(
        "classes:\n  Customer:\n    description: A buyer.\n    attributes:\n      email: {type: string, required: \"true\"}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E016"]);
    assert_eq!(
        report.diagnostics[0].help.as_deref(),
        Some("write true or false, without quotes")
    );
}

#[test]
fn a_limit_on_a_text_attribute_is_reported() {
    let report = check_text(&file(
        "classes:\n  Customer:\n    description: A buyer.\n    attributes:\n      name: {type: string, min: 0}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E016"]);
}

#[test]
fn an_unused_class_and_enum_get_hints() {
    let report = check_text(&file(
        "enums:\n  Unused:\n    values: [one]\nclasses:\n  Customer: {description: A buyer.}\n  Order:\n    description: An order.\n    relations:\n      customer: {to: Customer}\n  Lonely:\n    description: Nothing links here.\n",
    ));
    let hints = with_code(&report, "LAT-H001");
    assert_eq!(hints.len(), 2, "{:#?}", report.diagnostics);
    assert!(hints.iter().all(|d| d.severity() == Severity::Hint));
    assert!(!report.has_errors());
}

#[test]
fn hints_are_hidden_while_there_are_errors() {
    let report = check_text(&file(
        "enums:\n  Unused:\n    values: [one]\nclasses:\n  Customer: {description: A buyer.}\n  Order:\n    description: An order.\n    relations:\n      customer: {to: Custmer}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E002"]);
}

#[test]
fn a_tag_cannot_turn_a_boolean_into_text() {
    let report = check_text(&file(
        "classes:\n  Customer:\n    description: A buyer.\n    attributes:\n      email: {type: string, required: !!str true}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E012"]);
}

#[test]
fn bounds_too_large_for_a_float_are_still_compared_exactly() {
    let report = check_text(&file(
        "classes:\n  Product:\n    description: An item.\n    attributes:\n      value: {type: integer, min: 9007199254740993, max: 9007199254740992}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E007"]);
    let report = check_text(&file(
        "classes:\n  Product:\n    description: An item.\n    attributes:\n      price: {type: decimal, min: 0.10000000000000000002, max: 0.1}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E007"]);
}

#[test]
fn a_reserved_name_is_an_error_for_an_inverse_relation_too() {
    let report = check_text(&file(
        "classes:\n  Customer:\n    description: A buyer.\n  Order:\n    description: An order.\n    relations:\n      customer: {to: Customer, inverse: id}\n",
    ));
    assert_eq!(codes(&report), vec!["LAT-E019"]);
}
