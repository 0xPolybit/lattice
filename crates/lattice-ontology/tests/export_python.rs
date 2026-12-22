//! Tests for the Python export: the mapping in docs/export.md, the golden file for the shop example, the exact text
//! of a small design, and the names that Python cannot take, which are refused.

use std::path::Path;

use lattice_ontology::export::{export, ExportError, Format};
use lattice_ontology::load_text;
use lattice_ontology::schema::Schema;

fn repo_file(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// A design with a name and a version, followed by the given body.
fn design(body: &str) -> String {
    format!("name: shop\nversion: 0.1.0\ndescription: A test design.\n{body}")
}

/// Loads a design, which must have no errors.
fn schema_of(text: &str) -> Schema {
    let (schema, report) = load_text(text);
    assert!(!report.has_errors(), "{:#?}", report.diagnostics);
    schema.expect("the design loads")
}

/// The design written as Python. The design must be written.
fn written(text: &str) -> String {
    match export(&schema_of(text), Format::Python) {
        Ok(written) => written,
        Err(error) => panic!("the design should be written, but got {error:?}"),
    }
}

/// The messages of the problems that refuse a design in Python. The design must be refused.
fn refused(text: &str) -> Vec<String> {
    match export(&schema_of(text), Format::Python) {
        Err(ExportError::Problems(found)) => found.into_iter().map(|d| d.message).collect(),
        other => panic!("the design should be refused, but got {other:?}"),
    }
}

#[test]
fn the_shop_example_matches_the_golden_file() {
    let written = written(&repo_file("../../examples/shop/ontology.yaml"));
    assert_eq!(written, repo_file("tests/golden/export/shop.python.py"));
}

#[test]
fn a_small_design_is_written_exactly() {
    let text = design(
        r#"enums:
  Mood:
    values: [calm, cross]
classes:
  Person:
    description: A person.
    attributes:
      name: {type: string, required: true}
      nickname: {type: string}
      tags: {type: string, many: true, required: true}
      aliases: {type: string, many: true}
      mood: {type: Mood}
    relations:
      friend: {to: Person}
"#,
    );
    let expected = r#""Models for the shop design, version 0.1.0, written by lattice export python."

from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum


class Mood(str, Enum):
    calm = "calm"
    cross = "cross"


@dataclass(kw_only=True)
class Person:
    "A person."

    name: str
    nickname: str | None = None
    tags: list[str]
    aliases: list[str] = field(default_factory=list)
    mood: Mood | None = None
    # The identifier of a Person record.
    friend: str | None = None
"#;
    assert_eq!(written(&text), expected);
}

#[test]
fn an_unused_import_is_not_written() {
    let text = design("classes:\n  Thing:\n    description: A thing.\n    attributes:\n      label: {type: string}\n");
    let written = written(&text);
    assert!(
        written.contains("from dataclasses import dataclass\n"),
        "{written}"
    );
    for unused in ["field", "datetime", "Decimal", "Enum"] {
        assert!(!written.contains(unused), "{unused}: {written}");
    }
}

#[test]
fn a_child_class_comes_after_its_parent_and_names_it_as_its_base() {
    let text = design(
        r#"classes:
  Vip:
    description: A VIP.
    is_a: Party
    attributes:
      tier: {type: string, required: true}
  Party:
    description: A party.
    attributes:
      name: {type: string, required: true}
"#,
    );
    let written = written(&text);
    let parent = written.find("class Party:").expect("the parent is written");
    let child = written
        .find("class Vip(Party):")
        .expect("the child names its parent");
    assert!(parent < child, "{written}");
}

#[test]
fn an_abstract_class_and_a_unique_attribute_carry_their_notes() {
    let text = design(
        r#"classes:
  Party:
    description: A party.
    abstract: true
    attributes:
      code: {type: string, unique: true}
"#,
    );
    let written = written(&text);
    assert!(
        written.contains("    \"A party. Abstract: create records of a child class instead.\"\n"),
        "{written}"
    );
    assert!(
        written.contains(
            "    # Unique: no two records may share a value.\n    code: str | None = None\n"
        ),
        "{written}"
    );
}

#[test]
fn descriptions_are_escaped_and_a_line_break_in_a_comment_becomes_a_space() {
    let text = design(
        r#"classes:
  Thing:
    description: "Say \"hi\", then \\ leave.\nA tab:\tend."
    attributes:
      label: {type: string, description: "first line\nsecond line"}
"#,
    );
    let written = written(&text);
    assert!(
        written.contains("    \"Say \\\"hi\\\", then \\\\ leave.\\nA tab:\\tend.\"\n"),
        "{written}"
    );
    assert!(
        written.contains("    # first line second line\n    label: str | None = None\n"),
        "{written}"
    );
}

#[test]
fn only_what_python_states_is_written() {
    let text = design(
        r#"classes:
  Code:
    description: A code.
    attributes:
      digits: {type: string, pattern: "^\\d+$", synonyms: [tally], examples: ["zebra"]}
      count: {type: integer, min: 1, max: 9, unit: EUR}
"#,
    );
    let written = written(&text);
    for absent in [
        "pattern", "^", "tally", "EUR", "zebra", "ge=", "le=", "minimum", "maximum",
    ] {
        assert!(!written.contains(absent), "{absent}: {written}");
    }
}

#[test]
fn a_name_that_python_cannot_take_is_refused() {
    let found = refused(&design(
        r#"classes:
  Order:
    description: An order.
    attributes:
      from: {type: string}
"#,
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("the name 'from' cannot be used in Python"),
        "{}",
        found[0]
    );
}

#[test]
fn a_hyphen_is_refused_in_a_python_name() {
    let found = refused(&design(
        r#"classes:
  Order:
    description: An order.
    attributes:
      first-name: {type: string}
"#,
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("the name 'first-name' cannot be used in Python"),
        "{}",
        found[0]
    );
}

#[test]
fn a_class_that_shadows_a_name_the_module_uses_is_refused() {
    let found = refused(&design(
        r#"classes:
  str:
    description: A class named like a builtin.
    attributes:
      label: {type: string}
"#,
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("the name 'str' cannot be used in Python"),
        "{}",
        found[0]
    );
}

#[test]
fn an_enum_value_must_be_a_member_name() {
    let found = refused(&design(
        r#"enums:
  Mood:
    values: [calm, in progress, name, mro, __init__]
classes:
  Person:
    description: A person.
    attributes:
      mood: {type: Mood}
"#,
    ));
    // `mro` is refused by Enum itself, at class creation, so the design would not import.
    assert_eq!(found.len(), 4, "{found:?}");
    for (message, value) in found.iter().zip(["in progress", "name", "mro", "__init__"]) {
        assert!(
            message.starts_with(&format!(
                "the value '{value}' of 'Mood' cannot be a member name in Python"
            )),
            "{message}"
        );
    }
}

#[test]
fn a_name_with_two_leading_underscores_is_refused() {
    // A dunder field replaces the method that dataclasses generate, and a name with two leading underscores
    // is mangled inside a class body, so neither can be a field, a class, or an enum.
    let found = refused(&design(
        r#"classes:
  __Thing:
    description: A thing.
    attributes:
      __init__: {type: string}
      __secret: {type: string}
"#,
    ));
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(
        found[0].starts_with("the name '__Thing' cannot be used in Python"),
        "{}",
        found[0]
    );
    assert!(
        found[1].starts_with("the name '__init__' cannot be used in Python"),
        "{}",
        found[1]
    );
    assert!(
        found[2].starts_with("the name '__secret' cannot be used in Python"),
        "{}",
        found[2]
    );
}

#[test]
fn an_enum_and_a_class_with_one_name_are_refused() {
    let found = refused(&design(
        r#"enums:
  Status:
    values: [open, closed]
classes:
  Status:
    description: A class.
    attributes:
      label: {type: string}
"#,
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with(
            "the name 'Status' is used for both an enum and a class, and Python needs one definition"
        ),
        "{}",
        found[0]
    );
}
