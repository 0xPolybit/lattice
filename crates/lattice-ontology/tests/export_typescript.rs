//! Tests for the TypeScript export: the mapping in docs/export.md, the golden file for the shop example, the exact
//! text of a small design, and the names that TypeScript cannot take, which are refused.
//!
//! The type-checking test is ignored by default: it needs Node and the TypeScript compiler, see its comment.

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

/// The design written as TypeScript. The design must be written.
fn written(text: &str) -> String {
    match export(&schema_of(text), Format::TypeScript) {
        Ok(written) => written,
        Err(error) => panic!("the design should be written, but got {error:?}"),
    }
}

/// The messages of the problems that refuse a design in TypeScript. The design must be refused.
fn refused(text: &str) -> Vec<String> {
    match export(&schema_of(text), Format::TypeScript) {
        Err(ExportError::Problems(found)) => found.into_iter().map(|d| d.message).collect(),
        other => panic!("the design should be refused, but got {other:?}"),
    }
}

#[test]
fn the_shop_example_matches_the_golden_file() {
    let written = written(&repo_file("../../examples/shop/ontology.yaml"));
    assert_eq!(written, repo_file("tests/golden/export/shop.typescript.ts"));
}

#[test]
fn a_small_design_is_written_exactly() {
    let text = design(
        r#"enums:
  Mood:
    description: How a customer feels.
    values: [calm, cross]
classes:
  Person:
    description: A person.
    attributes:
      name: {type: string, required: true}
      nickname: {type: string}
      tags: {type: string, many: true, required: true}
      aliases: {type: string, many: true}
      born: {type: date, required: true}
      mood: {type: Mood}
    relations:
      friend: {to: Person}
"#,
    );
    let expected = r#"/** Models for the shop design, version 0.1.0, written by lattice export typescript. */

/** How a customer feels. */
export type Mood =
  | "calm"
  | "cross";

/** A person. */
export interface Person {
  name: string;
  nickname?: string;
  tags: string[];
  aliases?: string[];
  born: string;
  mood?: Mood;
  /** The identifier of a Person record. */
  friend?: string;
}
"#;
    assert_eq!(written(&text), expected);
}

#[test]
fn a_child_interface_extends_its_parent_and_an_abstract_class_says_so() {
    let text = design(
        r#"classes:
  Party:
    description: A party.
    abstract: true
    attributes:
      name: {type: string, required: true}
  Vip:
    description: A VIP.
    is_a: Party
    attributes:
      tier: {type: string, required: true}
"#,
    );
    let written = written(&text);
    assert!(
        written.contains(
            "/** A party. Abstract: create records of a child class instead. */\nexport interface Party {"
        ),
        "{written}"
    );
    assert!(
        written.contains("export interface Vip extends Party {\n  tier: string;\n}"),
        "{written}"
    );
}

#[test]
fn a_class_without_fields_is_an_empty_interface() {
    let written = written(&design("classes:\n  Marker:\n    description: A marker.\n"));
    assert!(
        written.contains("export interface Marker {}\n"),
        "{written}"
    );
}

#[test]
fn a_property_name_that_is_not_an_identifier_is_quoted() {
    let written = written(&design(
        r#"classes:
  Order:
    description: An order.
    attributes:
      first-name: {type: string, required: true}
      order item: {type: string}
"#,
    ));
    assert!(written.contains("  \"first-name\": string;\n"), "{written}");
    assert!(
        written.contains("  \"order item\"?: string;\n"),
        "{written}"
    );
}

#[test]
fn descriptions_are_one_comment_and_a_comment_end_is_escaped() {
    let written = written(&design(
        r#"classes:
  Thing:
    description: "Ends with */ and\nhas a second line."
    attributes:
      label: {type: string, description: "first */ line"}
"#,
    ));
    assert!(
        written.contains("/** Ends with *\\/ and has a second line. */\n"),
        "{written}"
    );
    assert!(written.contains("  /** first *\\/ line */\n"), "{written}");
}

#[test]
fn enum_values_are_string_literals_whatever_they_hold() {
    let written = written(&design(
        r#"enums:
  Mood:
    values: ["say \"hi\"", "in progress", "back\\slash"]
classes:
  Person:
    description: A person.
    attributes:
      mood: {type: Mood}
"#,
    ));
    assert!(
        written.contains("  | \"say \\\"hi\\\"\"\n  | \"in progress\"\n  | \"back\\\\slash\";"),
        "{written}"
    );
}

#[test]
fn only_what_types_state_is_written() {
    let written = written(&design(
        r#"classes:
  Code:
    description: A code.
    attributes:
      digits: {type: string, pattern: "^\\d+$", synonyms: [tally], examples: ["zebra"]}
      count: {type: integer, min: 1, max: 9, unit: EUR}
"#,
    ));
    for absent in [
        "pattern", "^", "tally", "EUR", "zebra", "minimum", "maximum",
    ] {
        assert!(!written.contains(absent), "{absent}: {written}");
    }
    assert!(written.contains("  count?: number;\n"), "{written}");
}

#[test]
fn a_name_that_typescript_cannot_take_is_refused_for_a_class_and_for_an_enum() {
    // A class is an interface. Each of these words is refused as a class name: the predeclared type `string`,
    // and the words that TypeScript reads as operators in a type position.
    for word in ["string", "keyof", "readonly", "unique", "infer", "as"] {
        let found = refused(&design(&format!(
            "classes:\n  {word}:\n    description: A class.\n    attributes:\n      label: {{type: string}}\n"
        )));
        assert_eq!(found.len(), 1, "{word}: {found:?}");
        assert!(
            found[0].starts_with(&format!("the name '{word}' cannot be used in TypeScript")),
            "{word}: {}",
            found[0]
        );
    }
    // An enum is a type alias, so the words that cannot be a type name fail the same way as a class.
    for word in ["keyof", "readonly", "unique", "infer", "as"] {
        let found = refused(&design(&format!(
            "enums:\n  {word}:\n    values: [a]\nclasses:\n  Thing:\n    description: A thing.\n    attributes:\n      kind: {{type: {word}}}\n"
        )));
        assert!(
            found.iter().any(|message| message
                .starts_with(&format!("the name '{word}' cannot be used in TypeScript"))),
            "{word}: {found:?}"
        );
    }
}

#[test]
fn a_hyphen_is_refused_in_a_class_name() {
    let found = refused(&design(
        r#"classes:
  Order-Item:
    description: A name with a hyphen.
    attributes:
      sku: {type: string}
"#,
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("the name 'Order-Item' cannot be used in TypeScript"),
        "{}",
        found[0]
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
            "the name 'Status' is used for both an enum and a class, and TypeScript needs one type"
        ),
        "{}",
        found[0]
    );
}

/// Type-checks the text with the TypeScript compiler under `--strict`. The compiler is named by LATTICE_TSC,
/// as the path of its JavaScript entry point, which is `node_modules/typescript/bin/tsc` in an installed
/// TypeScript package. Node is named by LATTICE_NODE, and it is `node` when that is not set.
fn check_under_strict_mode(name: &str, text: &str) {
    let tsc = std::env::var("LATTICE_TSC").expect("LATTICE_TSC names the compiler's entry point");
    let node = std::env::var("LATTICE_NODE").unwrap_or_else(|_| "node".to_string());
    let dir =
        std::env::temp_dir().join(format!("lattice-typescript-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder is created");
    let file = dir.join("types.ts");
    std::fs::write(&file, text).expect("the types are written");
    let output = std::process::Command::new(node)
        .arg(&tsc)
        .args([
            "--noEmit", "--strict", "--target", "es2022", "--module", "esnext",
        ])
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "the compiler reported errors:\n{stdout}\n--- types ---\n{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The shop's types check under strict mode. The test is ignored by default, because it needs Node and the
/// TypeScript compiler, named by LATTICE_TSC (see `check_under_strict_mode`). Run it with
/// `cargo test -p lattice-ontology -- --ignored`.
#[test]
#[ignore = "needs Node and the TypeScript compiler; see check_under_strict_mode"]
fn the_shop_types_check_under_strict_mode() {
    check_under_strict_mode(
        "shop",
        &written(&repo_file("../../examples/shop/ontology.yaml")),
    );
}

/// Names that TypeScript accepts as a class or an enum, each used in every position that the export writes
/// it: as an interface, as a type alias, as a field's type, and as the parent of an interface. Each name here
/// is one that the export does not refuse, so each must check. The test is ignored by default, like the
/// shop's.
#[test]
#[ignore = "needs Node and the TypeScript compiler; see check_under_strict_mode"]
fn names_that_typescript_accepts_check_in_every_position() {
    let classes = [
        "asserts",
        "is",
        "out",
        "accessor",
        "override",
        "satisfies",
        "declare",
        "namespace",
        "module",
        "global",
        "type",
        "abstract",
        "from",
        "of",
    ];
    let enums = [
        "get",
        "set",
        "require",
        "async",
        "using",
        "constructor",
        "Object",
        "Record",
        "Promise",
        "Array",
        "Date",
    ];
    let mut body = String::new();
    for word in classes {
        body.push_str(&format!(
            "  {word}:\n    description: A class named {word}.\n    attributes:\n      label: {{type: string}}\n"
        ));
        body.push_str(&format!(
            "  Sub_{word}:\n    description: A child of {word}.\n    is_a: {word}\n"
        ));
    }
    let mut enum_body = String::new();
    let mut uses = String::new();
    for word in enums {
        enum_body.push_str(&format!("  {word}:\n    values: [first, second]\n"));
        uses.push_str(&format!("      e_{word}: {{type: {word}}}\n"));
    }
    let text = design(&format!(
        "enums:\n{enum_body}classes:\n{body}  Holder:\n    description: Uses the enums.\n    attributes:\n{uses}"
    ));
    check_under_strict_mode("names", &written(&text));
}
