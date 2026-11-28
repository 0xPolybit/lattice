//! Tests for `lattice diff`: each rule that sorts a change into breaking, additive, or cosmetic.

use lattice_ontology::diff::compare;
use lattice_ontology::load_text;

/// The changes from `old` to `new`, as (category, location, message).
fn changes(old: &str, new: &str) -> Vec<(&'static str, String, String)> {
    let (old_schema, old_report) = load_text(old);
    assert!(!old_report.has_errors(), "{:#?}", old_report.diagnostics);
    let (new_schema, new_report) = load_text(new);
    assert!(!new_report.has_errors(), "{:#?}", new_report.diagnostics);
    compare(
        &old_schema.expect("the old design is read"),
        &new_schema.expect("the new design is read"),
    )
    .into_iter()
    .map(|change| (change.category.label(), change.location, change.message))
    .collect()
}

/// Asserts the changes from `old` to `new`, in order.
fn expect(old: &str, new: &str, expected: &[(&str, &str, &str)]) {
    let got = changes(old, new);
    let got: Vec<(&str, &str, &str)> = got
        .iter()
        .map(|(category, location, message)| (*category, location.as_str(), message.as_str()))
        .collect();
    assert_eq!(got, expected, "from {old:?} to {new:?}");
}

/// A design with the given body. Every test starts from this design, and changes a part of it.
fn design(body: &str) -> String {
    format!("name: shop\nversion: 0.1.0\n{body}")
}

fn base() -> String {
    design(
        "classes:\n  Customer:\n    description: A buyer.\n    attributes:\n      name: {type: string, required: true}\n      age: {type: integer, min: 0, max: 130}\n    relations:\n      team: {to: Team}\n  Team:\n    description: A group.\n",
    )
}

/// Replaces one part of a design. It is an error for the part to be missing.
fn replace_once(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the design does not contain {from:?}");
    text.replacen(from, to, 1)
}

#[test]
fn the_same_design_has_no_changes() {
    expect(&base(), &base(), &[]);
}

#[test]
fn a_class_added_is_additive_and_a_class_removed_is_breaking() {
    let with_order = replace_once(
        &base(),
        "  Team:\n",
        "  Order:\n    description: An order.\n  Team:\n",
    );
    expect(
        &base(),
        &with_order,
        &[("additive", "Order", "class added")],
    );
    expect(
        &with_order,
        &base(),
        &[("breaking", "Order", "class removed")],
    );
}

#[test]
fn an_attribute_added_or_removed() {
    let optional = replace_once(
        &base(),
        "      age: {type: integer, min: 0, max: 130}\n",
        "      age: {type: integer, min: 0, max: 130}\n      phone: {type: string}\n",
    );
    expect(
        &base(),
        &optional,
        &[("additive", "Customer.phone", "optional attribute added")],
    );
    let required = replace_once(
        &base(),
        "      age: {type: integer, min: 0, max: 130}\n",
        "      age: {type: integer, min: 0, max: 130}\n      email: {type: string, required: true}\n",
    );
    expect(
        &base(),
        &required,
        &[("breaking", "Customer.email", "required attribute added")],
    );
    let removed = replace_once(
        &base(),
        "      age: {type: integer, min: 0, max: 130}\n",
        "",
    );
    expect(
        &base(),
        &removed,
        &[("breaking", "Customer.age", "attribute removed")],
    );
}

#[test]
fn a_changed_type_and_changed_flags() {
    let retyped = replace_once(
        &base(),
        "name: {type: string, required: true}",
        "name: {type: integer, required: true}",
    );
    expect(
        &base(),
        &retyped,
        &[(
            "breaking",
            "Customer.name",
            "type changed from string to integer",
        )],
    );
    let required = replace_once(
        &base(),
        "age: {type: integer, min: 0, max: 130}",
        "age: {type: integer, required: true, min: 0, max: 130}",
    );
    expect(
        &base(),
        &required,
        &[("breaking", "Customer.age", "now required")],
    );
    expect(
        &required,
        &base(),
        &[("additive", "Customer.age", "no longer required")],
    );
    let unique = replace_once(
        &base(),
        "age: {type: integer, min: 0, max: 130}",
        "age: {type: integer, unique: true, min: 0, max: 130}",
    );
    expect(
        &base(),
        &unique,
        &[("breaking", "Customer.age", "now unique")],
    );
    let list = replace_once(
        &base(),
        "age: {type: integer, min: 0, max: 130}",
        "age: {type: integer, many: true, min: 0, max: 130}",
    );
    expect(
        &base(),
        &list,
        &[("breaking", "Customer.age", "now a list")],
    );
    expect(
        &list,
        &base(),
        &[("breaking", "Customer.age", "no longer a list")],
    );
}

#[test]
fn patterns_bounds_units_and_descriptions() {
    let pattern = replace_once(
        &base(),
        "name: {type: string, required: true}",
        "name: {type: string, required: true, pattern: \"^[A-Z]\"}",
    );
    expect(
        &base(),
        &pattern,
        &[("breaking", "Customer.name", "pattern added: ^[A-Z]")],
    );
    expect(
        &pattern,
        &base(),
        &[("additive", "Customer.name", "pattern removed")],
    );
    let other_pattern = replace_once(&pattern, "pattern: \"^[A-Z]\"", "pattern: \"^[a-z]\"");
    expect(
        &pattern,
        &other_pattern,
        &[(
            "breaking",
            "Customer.name",
            "pattern changed from ^[A-Z] to ^[a-z]",
        )],
    );
    let raised = replace_once(&base(), "min: 0", "min: 5");
    expect(
        &base(),
        &raised,
        &[("breaking", "Customer.age", "minimum raised from 0 to 5")],
    );
    expect(
        &raised,
        &base(),
        &[("additive", "Customer.age", "minimum lowered from 5 to 0")],
    );
    let lowered = replace_once(&base(), "max: 130", "max: 100");
    expect(
        &base(),
        &lowered,
        &[(
            "breaking",
            "Customer.age",
            "maximum lowered from 130 to 100",
        )],
    );
    expect(
        &lowered,
        &base(),
        &[("additive", "Customer.age", "maximum raised from 100 to 130")],
    );
    let unit = replace_once(&base(), "max: 130}", "max: 130, unit: years}");
    expect(
        &base(),
        &unit,
        &[("additive", "Customer.age", "unit added: years")],
    );
    let described = replace_once(&base(), "A buyer.", "A customer.");
    expect(
        &base(),
        &described,
        &[("cosmetic", "Customer", "description changed")],
    );
}

#[test]
fn relations_targets_and_inverse_names() {
    let retargeted = replace_once(&base(), "team: {to: Team}", "team: {to: Customer}");
    expect(
        &base(),
        &retargeted,
        &[(
            "breaking",
            "Customer.team",
            "target changed from Team to Customer",
        )],
    );
    let optional = replace_once(
        &base(),
        "      team: {to: Team}\n",
        "      team: {to: Team}\n      friend: {to: Customer}\n",
    );
    expect(
        &base(),
        &optional,
        &[("additive", "Customer.friend", "optional relation added")],
    );
    let required = replace_once(
        &base(),
        "      team: {to: Team}\n",
        "      team: {to: Team}\n      friend: {to: Customer, required: true}\n",
    );
    expect(
        &base(),
        &required,
        &[("breaking", "Customer.friend", "required relation added")],
    );
    let required_team = replace_once(
        &base(),
        "team: {to: Team}",
        "team: {to: Team, required: true}",
    );
    expect(
        &base(),
        &required_team,
        &[("breaking", "Customer.team", "now required")],
    );
    let many = replace_once(&base(), "team: {to: Team}", "team: {to: Team, many: true}");
    expect(
        &base(),
        &many,
        &[("breaking", "Customer.team", "now allows many targets")],
    );
    expect(
        &many,
        &base(),
        &[("breaking", "Customer.team", "now allows only one target")],
    );
    let inverse = replace_once(
        &base(),
        "team: {to: Team}",
        "team: {to: Team, inverse: members}",
    );
    expect(
        &base(),
        &inverse,
        &[("additive", "Customer.team", "inverse name added: members")],
    );
    expect(
        &inverse,
        &base(),
        &[("breaking", "Customer.team", "inverse name removed: members")],
    );
}

#[test]
fn enum_values_and_enum_removal() {
    let old = design(
        "enums:\n  Colour:\n    values: [red, blue]\nclasses:\n  Shirt:\n    attributes:\n      colour: {type: Colour}\n",
    );
    let new = design(
        "enums:\n  Colour:\n    values: [red, green]\nclasses:\n  Shirt:\n    attributes:\n      colour: {type: Colour}\n",
    );
    expect(
        &old,
        &new,
        &[
            ("additive", "Colour", "value added: green"),
            ("breaking", "Colour", "value removed: blue"),
        ],
    );
    let without = design("classes:\n  Shirt:\n    attributes:\n      colour: {type: string}\n");
    expect(
        &old,
        &without,
        &[
            ("breaking", "Colour", "enum removed"),
            (
                "breaking",
                "Shirt.colour",
                "type changed from Colour to string",
            ),
        ],
    );
}

#[test]
fn parents_and_abstract_classes() {
    let inherits = replace_once(
        &base(),
        "  Customer:\n    description: A buyer.\n",
        "  Customer:\n    description: A buyer.\n    is_a: Team\n",
    );
    expect(
        &base(),
        &inherits,
        &[("breaking", "Customer", "now inherits from Team")],
    );
    expect(
        &inherits,
        &base(),
        &[("breaking", "Customer", "no longer inherits from Team")],
    );
    let abstract_class = replace_once(
        &base(),
        "  Customer:\n    description: A buyer.\n",
        "  Customer:\n    description: A buyer.\n    abstract: true\n",
    );
    expect(
        &base(),
        &abstract_class,
        &[(
            "breaking",
            "Customer",
            "now abstract, so records cannot be created directly",
        )],
    );
    expect(
        &abstract_class,
        &base(),
        &[("additive", "Customer", "no longer abstract")],
    );
}

#[test]
fn namespaces_and_package_names() {
    let with_namespace = replace_once(
        &base(),
        "version: 0.1.0\n",
        "version: 0.1.0\nnamespace: https://example.org/shop#\n",
    );
    expect(
        &base(),
        &with_namespace,
        &[(
            "additive",
            "shop",
            "namespace added: https://example.org/shop#",
        )],
    );
    expect(
        &with_namespace,
        &base(),
        &[("breaking", "shop", "namespace removed")],
    );
    let moved = replace_once(
        &with_namespace,
        "https://example.org/shop#",
        "https://example.org/store#",
    );
    expect(
        &with_namespace,
        &moved,
        &[(
            "breaking",
            "shop",
            "namespace changed from https://example.org/shop# to https://example.org/store#",
        )],
    );
    let renamed = replace_once(&base(), "name: shop", "name: store");
    expect(
        &base(),
        &renamed,
        &[(
            "breaking",
            "store",
            "package name changed from shop to store",
        )],
    );
}

#[test]
fn a_rename_is_a_removal_and_an_addition() {
    let renamed = replace_once(&base(), "  Customer:\n", "  Buyer:\n");
    expect(
        &base(),
        &renamed,
        &[
            ("additive", "Buyer", "class added"),
            ("breaking", "Customer", "class removed"),
        ],
    );
}

#[test]
fn compare_keeps_the_new_design_order_for_changes() {
    let (old, _) = load_text(&base());
    let (new, _) = load_text(&replace_once(
        &base(),
        "age: {type: integer, min: 0, max: 130}",
        "age: {type: integer, min: 5, max: 130}",
    ));
    let changes = compare(&old.expect("read"), &new.expect("read"));
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].location, "Customer.age");
}
