//! Tests for the JSON Schema export: the mapping in docs/export.md, the golden file for the shop example,
//! the output parsed as JSON, and the designs that JSON Schema would read differently, which are
//! refused.

use std::path::Path;

use lattice_ontology::export::{export, ExportError, Format};
use lattice_ontology::load_text;
use lattice_ontology::schema::Schema;
use serde_json::{json, Value};

fn repo_file(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// A design with a name and a version, followed by the given body.
fn design(body: &str) -> String {
    format!("name: shop\nversion: 0.1.0\ndescription: A test design.\n{body}")
}

/// A design with one class, whose one attribute has the given pattern. The backslashes of the
/// pattern are doubled, because the pattern is written in YAML double quotes.
fn with_pattern(pattern: &str) -> String {
    let quoted = pattern.replace('\\', "\\\\");
    design(&format!(
        "classes:\n  Word:\n    description: A word.\n    attributes:\n      text: {{type: string, pattern: \"{quoted}\"}}\n"
    ))
}

/// Loads a design, which must have no errors.
fn schema_of(text: &str) -> Schema {
    let (schema, report) = load_text(text);
    assert!(!report.has_errors(), "{:#?}", report.diagnostics);
    schema.expect("the design loads")
}

/// The design written as JSON Schema, with the same text parsed as JSON. The design must be written,
/// and the output must be valid JSON.
fn parsed(text: &str) -> (String, Value) {
    let written = match export(&schema_of(text), Format::JsonSchema) {
        Ok(written) => written,
        Err(error) => panic!("the design should be written, but got {error:?}"),
    };
    let value: Value = serde_json::from_str(&written)
        .unwrap_or_else(|e| panic!("the output is not valid JSON: {e}\n{written}"));
    (written, value)
}

/// The messages of the problems that refuse a design. The design must be refused.
fn refused(text: &str) -> Vec<String> {
    match export(&schema_of(text), Format::JsonSchema) {
        Err(ExportError::Problems(found)) => found.into_iter().map(|d| d.message).collect(),
        other => panic!("the design should be refused, but got {other:?}"),
    }
}

#[test]
fn the_shop_example_matches_the_golden_file() {
    let (written, _) = parsed(&repo_file("../../examples/shop/ontology.yaml"));
    assert_eq!(written, repo_file("tests/golden/export/shop.schema.json"));
}

#[test]
fn every_number_spelling_becomes_a_json_number() {
    for (spelling, expected) in [
        ("01", 1.0),
        ("00.5", 0.5),
        ("-01", -1.0),
        ("+.5", 0.5),
        ("1E+3", 1000.0),
        ("0.0e-0", 0.0),
        ("5.", 5.0),
        ("-0", 0.0),
    ] {
        let body = format!(
            "classes:\n  Product:\n    description: A product.\n    attributes:\n      price: {{type: decimal, min: {spelling}}}\n"
        );
        let (_, value) = parsed(&design(&body));
        assert_eq!(
            value["$defs"]["Product"]["properties"]["price"]["minimum"].as_f64(),
            Some(expected),
            "{spelling}"
        );
    }
}

#[test]
fn lists_and_references_follow_the_mapping() {
    let (_, value) = parsed(&design(
        r#"enums:
  Tag:
    values: [new, sale]
classes:
  Party:
    description: A party.
    attributes:
      name: {type: string, required: true}
  Order:
    description: An order.
    is_a: Party
    attributes:
      tags: {type: Tag, many: true, required: true}
      notes: {type: string, many: true}
    relations:
      customer: {to: Party, required: true}
      items: {to: Party, many: true, required: true}
  Empty:
    description: An empty class.
"#,
    ));
    let defs = &value["$defs"];
    assert_eq!(defs["Tag"], json!({"enum": ["new", "sale"]}));
    assert_eq!(defs["Party"]["required"], json!(["name"]));
    assert_eq!(defs["Order"]["allOf"][0], json!({"$ref": "#/$defs/Party"}));
    let order = &defs["Order"]["allOf"][1];
    assert_eq!(order["required"], json!(["tags", "customer", "items"]));
    assert_eq!(
        order["properties"]["tags"],
        json!({"type": "array", "items": {"$ref": "#/$defs/Tag"}, "minItems": 1})
    );
    assert_eq!(
        order["properties"]["notes"],
        json!({"type": "array", "items": {"type": "string"}})
    );
    assert_eq!(
        order["properties"]["customer"],
        json!({"type": "string", "description": "The identifier of a Party record."})
    );
    assert_eq!(
        order["properties"]["items"],
        json!({"type": "array", "items": {"type": "string", "description": "The identifier of a Party record."}, "minItems": 1})
    );
    assert_eq!(
        defs["Empty"],
        json!({"type": "object", "description": "An empty class."})
    );
}

#[test]
fn abstract_classes_dates_and_unique_follow_the_mapping() {
    let (written, value) = parsed(&design(
        r#"classes:
  Party:
    description: A party.
    abstract: true
    attributes:
      name: {type: string}
  Event:
    description: An event.
    attributes:
      day: {type: date}
      starts_at: {type: datetime}
      code: {type: string, unique: true}
  Product:
    description: A product.
    attributes:
      price: {type: decimal, min: +3, max: 5.}
"#,
    ));
    let defs = &value["$defs"];
    assert_eq!(
        defs["Party"]["description"],
        "A party. Abstract: create records of a child class instead."
    );
    assert_eq!(
        defs["Event"]["properties"]["day"],
        json!({"type": "string", "format": "date"})
    );
    assert_eq!(
        defs["Event"]["properties"]["starts_at"],
        json!({"type": "string", "format": "date-time"})
    );
    assert_eq!(
        defs["Event"]["properties"]["code"],
        json!({"type": "string"})
    );
    assert_eq!(
        defs["Product"]["properties"]["price"],
        json!({"type": "number", "minimum": 3, "maximum": 5.0})
    );
    assert!(!written.contains("unique"), "{written}");
}

#[test]
fn enum_values_are_written_as_json_strings_whatever_characters_they_hold() {
    let (_, value) = parsed(&design(
        r#"enums:
  Mood:
    values: ["plain", "say \"hi\"", "back\\slash", "tab\there", "new\nline", "café"]
classes:
  Thing:
    description: A thing.
    attributes:
      mood: {type: Mood}
"#,
    ));
    assert_eq!(
        value["$defs"]["Mood"]["enum"],
        json!([
            "plain",
            "say \"hi\"",
            "back\\slash",
            "tab\there",
            "new\nline",
            "café"
        ])
    );
}

#[test]
fn patterns_that_read_the_same_way_are_written_as_they_are() {
    for pattern in [
        "^[:alpha:]+$",
        "^[^@]+@[^@]+$",
        "^[a-z]{2}-[0-9]{3}$",
        "^\\x41\\u0042\\n$",
        "^[\\]x]$",
        "^[\\-a]$",
        "^a*?$",
        "^(?:ab)*$",
    ] {
        let (_, value) = parsed(&with_pattern(pattern));
        assert_eq!(
            value["$defs"]["Word"]["properties"]["text"]["pattern"],
            pattern
        );
    }
}

#[test]
fn patterns_that_json_schema_reads_differently_are_refused_and_named() {
    let cases = [
        ("^\\d+$", "uses \\d,"),
        ("^[[:alpha:]]+$", "uses the POSIX class [:alpha:],"),
        ("^[0-9&&[^4]]+$", "uses the set operation &&,"),
        ("^[a-z--[aeiou]]+$", "uses the set operation --,"),
        ("^[a-z[0-9]]+$", "uses a class inside a class,"),
        ("^[]a]$", "uses a ] at the start of a class,"),
        ("^\\u{41}$", "uses \\u{...},"),
        ("^\\<word\\>$", "uses \\<,"),
        ("^\\-$", "uses \\-,"),
        ("^\\#$", "uses \\#,"),
        ("^\\_$", "uses \\_,"),
        ("^\\a$", "uses \\a,"),
        ("^a]$", "uses a ] outside a class,"),
        ("^.$", "uses the dot (.),"),
        ("^(?i)a$", "uses (?...),"),
        ("^😀$", "uses the character U+1F600,"),
        ("^a*+$", "uses the quantifier + after another quantifier,"),
        ("^a**$", "uses the quantifier * after another quantifier,"),
        (
            "^a{2}{3}$",
            "uses the quantifier {3} after another quantifier,",
        ),
        ("^?$", "uses the quantifier ? after ^ or $,"),
    ];
    for (pattern, expected) in cases {
        let found = refused(&with_pattern(pattern));
        assert_eq!(found.len(), 1, "{pattern}: {found:?}");
        assert!(found[0].contains(expected), "{pattern}: {}", found[0]);
    }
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
        found[0].starts_with("the name 'Status' is used for both an enum and a class"),
        "{}",
        found[0]
    );
}

#[test]
fn a_name_with_a_space_is_refused_because_this_export_takes_plain_names() {
    let found = refused(&design(
        r#"classes:
  Order Item:
    description: A name with a space.
    attributes:
      sku: {type: string}
"#,
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("the name 'Order Item' cannot be used in JSON Schema"),
        "{}",
        found[0]
    );
}
