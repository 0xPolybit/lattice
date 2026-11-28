//! More tests for `lattice diff`: units, imports, the order of changes, lists that are compared
//! without order, bounds that are added or removed, and the remaining kinds of change.

use lattice_ontology::diff::compare;
use lattice_ontology::load_text;

/// The changes from `old` to `new`, as (category, location, message). An import is reported as a
/// finding by the checker, but the design is still read, so the comparison goes on.
fn changes(old: &str, new: &str) -> Vec<(&'static str, String, String)> {
    let (old_schema, _) = load_text(old);
    let (new_schema, _) = load_text(new);
    compare(
        &old_schema.expect("the old design is read"),
        &new_schema.expect("the new design is read"),
    )
    .into_iter()
    .map(|change| (change.category.label(), change.location, change.message))
    .collect()
}

fn expect(old: &str, new: &str, expected: &[(&str, &str, &str)]) {
    let got = changes(old, new);
    let got: Vec<(&str, &str, &str)> = got
        .iter()
        .map(|(category, location, message)| (*category, location.as_str(), message.as_str()))
        .collect();
    assert_eq!(got, expected, "from {old:?} to {new:?}");
}

fn design(body: &str) -> String {
    format!("name: shop\nversion: 0.1.0\n{body}")
}

fn base() -> String {
    design(
        "classes:\n  Customer:\n    description: A buyer.\n    attributes:\n      name: {type: string, required: true}\n      age: {type: integer, min: 0, max: 130}\n    relations:\n      team: {to: Team}\n  Team:\n    description: A group.\n",
    )
}

fn replace_once(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the design does not contain {from:?}");
    text.replacen(from, to, 1)
}

#[test]
fn a_changed_unit_is_breaking_and_a_removed_unit_is_breaking() {
    let years = replace_once(&base(), "max: 130}", "max: 130, unit: years}");
    let months = replace_once(&years, "unit: years", "unit: months");
    expect(
        &years,
        &months,
        &[(
            "breaking",
            "Customer.age",
            "unit changed from years to months",
        )],
    );
    expect(
        &years,
        &base(),
        &[("breaking", "Customer.age", "unit removed: years")],
    );
}

#[test]
fn imports_are_added_removed_and_moved() {
    let without = design("classes:\n  Customer:\n    description: A buyer.\n");
    let with_import =
        design("imports:\n  acme-hr: \"^2.1\"\nclasses:\n  Customer:\n    description: A buyer.\n");
    expect(
        &without,
        &with_import,
        &[("additive", "shop", "import added: acme-hr ^2.1")],
    );
    expect(
        &with_import,
        &without,
        &[("breaking", "shop", "import removed: acme-hr")],
    );
    let moved = replace_once(&with_import, "\"^2.1\"", "\"^3.0\"");
    expect(
        &with_import,
        &moved,
        &[(
            "breaking",
            "shop",
            "import acme-hr range changed from ^2.1 to ^3.0",
        )],
    );
}

#[test]
fn enum_values_added_come_before_values_removed() {
    let old = design(
        "enums:\n  Colour:\n    values: [red, blue]\nclasses:\n  Shirt:\n    attributes:\n      colour: {type: Colour}\n",
    );
    let new = design(
        "enums:\n  Colour:\n    values: [green, red]\nclasses:\n  Shirt:\n    attributes:\n      colour: {type: Colour}\n",
    );
    expect(
        &old,
        &new,
        &[
            ("additive", "Colour", "value added: green"),
            ("breaking", "Colour", "value removed: blue"),
        ],
    );
}

#[test]
fn attributes_added_come_before_attributes_removed() {
    let old = design(
        "classes:\n  Box:\n    attributes:\n      a: {type: string}\n      b: {type: string}\n",
    );
    let new = design(
        "classes:\n  Box:\n    attributes:\n      c: {type: string}\n      a: {type: string}\n",
    );
    expect(
        &old,
        &new,
        &[
            ("additive", "Box.c", "optional attribute added"),
            ("breaking", "Box.b", "attribute removed"),
        ],
    );
}

#[test]
fn synonyms_are_compared_without_their_order() {
    let with_synonyms = replace_once(
        &base(),
        "  Customer:\n    description: A buyer.\n",
        "  Customer:\n    description: A buyer.\n    synonyms: [client, buyer]\n",
    );
    let reordered = replace_once(
        &with_synonyms,
        "synonyms: [client, buyer]",
        "synonyms: [buyer, client]",
    );
    expect(&with_synonyms, &reordered, &[]);
    let changed = replace_once(
        &with_synonyms,
        "synonyms: [client, buyer]",
        "synonyms: [client, shopper]",
    );
    expect(
        &with_synonyms,
        &changed,
        &[("cosmetic", "Customer", "synonyms changed")],
    );
}

#[test]
fn a_minimum_or_maximum_that_is_added_or_removed() {
    let no_min = replace_once(
        &base(),
        "age: {type: integer, min: 0, max: 130}",
        "age: {type: integer, max: 130}",
    );
    expect(
        &base(),
        &no_min,
        &[("additive", "Customer.age", "minimum removed")],
    );
    expect(
        &no_min,
        &base(),
        &[("breaking", "Customer.age", "minimum added: 0")],
    );
    let no_max = replace_once(&base(), ", max: 130}", "}");
    expect(
        &base(),
        &no_max,
        &[("additive", "Customer.age", "maximum removed")],
    );
    expect(
        &no_max,
        &base(),
        &[("breaking", "Customer.age", "maximum added: 130")],
    );
}

#[test]
fn a_unique_flag_that_is_turned_off_is_additive() {
    let unique = replace_once(
        &base(),
        "name: {type: string, required: true}",
        "name: {type: string, required: true, unique: true}",
    );
    expect(
        &unique,
        &base(),
        &[("additive", "Customer.name", "no longer unique")],
    );
}

#[test]
fn an_inverse_name_that_changes() {
    let members = replace_once(
        &base(),
        "team: {to: Team}",
        "team: {to: Team, inverse: members}",
    );
    let staff = replace_once(&members, "inverse: members", "inverse: staff");
    expect(
        &members,
        &staff,
        &[(
            "breaking",
            "Customer.team",
            "inverse name changed from members to staff",
        )],
    );
}

#[test]
fn a_new_version_label_alone_is_no_change() {
    let newer = replace_once(&base(), "version: 0.1.0", "version: 0.2.0");
    expect(&base(), &newer, &[]);
}

#[test]
fn an_enum_that_is_added_or_described() {
    let without_enum = design("classes:\n  Customer:\n    description: A buyer.\n");
    let with_enum = design(
        "enums:\n  Colour:\n    description: A colour.\n    values: [red]\nclasses:\n  Customer:\n    description: A buyer.\n",
    );
    expect(
        &without_enum,
        &with_enum,
        &[("additive", "Colour", "enum added")],
    );
    let described = replace_once(&with_enum, "A colour.", "A colour of a shirt.");
    expect(
        &with_enum,
        &described,
        &[("cosmetic", "Colour", "description changed")],
    );
}

#[test]
fn a_package_description_is_cosmetic() {
    let described = replace_once(
        &base(),
        "version: 0.1.0\n",
        "version: 0.1.0\ndescription: A shop.\n",
    );
    expect(
        &base(),
        &described,
        &[("cosmetic", "shop", "description changed")],
    );
}

#[test]
fn an_unchanged_enum_is_no_change() {
    let enums = design(
        "enums:\n  Colour:\n    values: [red, blue]\nclasses:\n  Customer:\n    description: A buyer.\n",
    );
    expect(&enums, &enums, &[]);
}
