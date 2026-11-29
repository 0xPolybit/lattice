//! Tests for the Markdown export: the golden file for the shop example, a design that uses every key, the
//! escaping that keeps text as text, the table cells and code spans, and the fact that Markdown refuses no
//! design that checks, where the other formats refuse some.

use std::path::Path;

use lattice_ontology::export::{export, markdown, problems, ExportError, Format};
use lattice_ontology::load_text;
use lattice_ontology::schema::Schema;

/// A design that uses every key the schema reads, so that each one is written.
const CATALOGUE: &str = r#"name: catalogue
version: 1.2.3
description: Things for sale.
namespace: https://example.org/catalogue#
enums:
  Colour:
    description: The colours a product comes in.
    values: [red, green_blue]
classes:
  Item:
    description: A thing for sale.
    abstract: true
    synonyms: [article, good]
    examples: [a mug, a lamp]
  Product:
    description: A product in the catalogue.
    is_a: Item
    attributes:
      sku: {type: string, required: true, unique: true, pattern: '^[A-Z]{3}$', description: 'The stock code.', synonyms: [code], examples: [ABC]}
      price: {type: decimal, required: true, min: 0, max: 1000, unit: EUR}
      tags: {type: string, many: true}
      colour: {type: Colour}
    relations:
      supplier: {to: Supplier, required: true, inverse: supplies, description: 'Who makes it.'}
  Supplier:
    description: 'A maker of products.'
    relations:
      supplies: {to: Product, many: true, inverse: supplier}
"#;

/// The catalogue as Markdown. A table row has six cells, so it has seven pipes that no backslash escapes.
const CATALOGUE_MARKDOWN: &str = r#"# catalogue

Things for sale.

Version `1.2.3`. Namespace `https://example.org/catalogue#`.

## Enums

### Colour

The colours a product comes in.

Values: `red`, `green_blue`.

## Classes

### Item

A thing for sale.

- Abstract: create records of a child class instead.
- Also called article, good.
- Examples: a mug, a lamp.

### Product

A product in the catalogue.

- Extends `Item`.

| Attribute | Type | Required | Many | Constraints | Description |
|---|---|---|---|---|---|
| `sku` | string | yes | no | pattern `^[A-Z]{3}$`; unique; also called code; examples ABC | The stock code. |
| `price` | decimal | yes | no | min `0`; max `1000`; unit EUR |  |
| `tags` | string | no | yes |  |  |
| `colour` | Colour | no | no |  |  |

| Relation | Target | Required | Many | Inverse | Description |
|---|---|---|---|---|---|
| `supplier` | Supplier | yes | no | `supplies` | Who makes it. |

### Supplier

A maker of products.

| Relation | Target | Required | Many | Inverse | Description |
|---|---|---|---|---|---|
| `supplies` | Product | no | yes | `supplier` |  |
"#;

fn repo_file(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// Loads a design, which must have no errors.
fn schema_of(text: &str) -> Schema {
    let (schema, report) = load_text(text);
    assert!(!report.has_errors(), "{:#?}", report.diagnostics);
    schema.expect("the design loads")
}

/// The design written as Markdown. Markdown refuses no design, so the export must write it.
fn written(text: &str) -> String {
    match export(&schema_of(text), Format::Markdown) {
        Ok(written) => written,
        Err(error) => panic!("the design should be written, but got {error:?}"),
    }
}

/// The number of pipes in a table row that no backslash escapes. A row of six cells has seven.
fn unescaped_pipes(row: &str) -> usize {
    let mut count = 0;
    let mut escaped = false;
    for c in row.chars() {
        match c {
            '\\' if !escaped => escaped = true,
            '|' if !escaped => count += 1,
            _ => escaped = false,
        }
    }
    count
}

#[test]
fn the_shop_example_is_written_as_the_golden_file() {
    let golden = repo_file("tests/golden/export/shop.md");
    assert_eq!(
        written(&repo_file("../../examples/shop/ontology.yaml")),
        golden
    );
}

#[test]
fn every_key_of_a_design_is_written() {
    assert_eq!(written(CATALOGUE), CATALOGUE_MARKDOWN);
}

#[test]
fn prose_is_escaped_so_that_it_reads_as_text() {
    let text = r#"name: shop
version: 0.1.0
description: '*Bold* and _emphasis_, [links](x), `code`, <b>tags</b>, a|b, a\b, ~strike~ & more.'
classes:
  Thing:
    description: A thing.
"#;
    let expected = r#"# shop

\*Bold\* and \_emphasis\_, \[links\](x), \`code\`, \<b\>tags\</b\>, a\|b, a\\b, \~strike\~ \& more.

Version `0.1.0`.

## Classes

### Thing

A thing.
"#;
    assert_eq!(written(text), expected);
}

#[test]
fn text_that_starts_like_a_block_is_escaped_at_its_start() {
    let text = r#"name: shop
version: 0.1.0
classes:
  Heading:
    description: '# not a heading'
  Bullet:
    description: '- not a list'
  Plus:
    description: '+ not a list'
  Equals:
    description: '= not a heading'
  Quote:
    description: '> not a quote'
  Numbered:
    description: '1. not a list'
  Parenthesised:
    description: '2) not a list'
  Indented:
    description: '    not a code block'
  Year:
    description: '2024 was a year'
"#;
    let expected = r#"# shop

Version `0.1.0`.

## Classes

### Heading

\# not a heading

### Bullet

\- not a list

### Plus

\+ not a list

### Equals

\= not a heading

### Quote

\> not a quote

### Numbered

1\. not a list

### Parenthesised

2\) not a list

### Indented

not a code block

### Year

2024 was a year
"#;
    assert_eq!(written(text), expected);
}

#[test]
fn a_pipe_in_a_table_cell_is_escaped_so_that_the_row_keeps_its_cells() {
    let text = r#"name: shop
version: 0.1.0
classes:
  Code:
    description: A code.
    attributes:
      digits: {type: string, pattern: 'a|b', unique: true, description: 'one | two'}
      price: {type: decimal, unit: 'x|y'}
    relations:
      owner: {to: Code}
"#;
    let expected = r#"# shop

Version `0.1.0`.

## Classes

### Code

A code.

| Attribute | Type | Required | Many | Constraints | Description |
|---|---|---|---|---|---|
| `digits` | string | no | no | pattern `a\|b`; unique | one \| two |
| `price` | decimal | no | no | unit x\|y |  |

| Relation | Target | Required | Many | Inverse | Description |
|---|---|---|---|---|---|
| `owner` | Code | no | no |  |  |
"#;
    let markdown = written(text);
    assert_eq!(markdown, expected);
    for row in markdown.lines().filter(|line| line.starts_with('|')) {
        assert_eq!(unescaped_pipes(row), 7, "{row}");
    }
}

#[test]
fn a_code_span_in_a_cell_is_longer_than_any_backtick_run_inside_it() {
    let text = r#"name: shop
version: 0.1.0
classes:
  Code:
    description: A code.
    attributes:
      quoted: {type: string, pattern: '`a`'}
      plain: {type: string, pattern: 'a``b'}
      ends: {type: string, pattern: '^`'}
"#;
    let expected = r#"# shop

Version `0.1.0`.

## Classes

### Code

A code.

| Attribute | Type | Required | Many | Constraints | Description |
|---|---|---|---|---|---|
| `quoted` | string | no | no | pattern `` `a` `` |  |
| `plain` | string | no | no | pattern ```a``b``` |  |
| `ends` | string | no | no | pattern `` ^` `` |  |
"#;
    assert_eq!(written(text), expected);
}

#[test]
fn a_design_without_a_version_has_no_version_line() {
    // The checks require a version, so this design has an error. The writer still writes no version line.
    let text =
        "name: shop\ndescription: A test design.\nclasses:\n  Thing:\n    description: A thing.\n";
    let (schema, report) = load_text(text);
    assert!(report.has_errors());
    let schema = schema.expect("the reader reads the design");
    assert_eq!(
        markdown::write(&schema),
        "# shop\n\nA test design.\n\n## Classes\n\n### Thing\n\nA thing.\n"
    );
}

#[test]
fn markdown_refuses_no_design_that_checks_where_other_formats_refuse_it() {
    // `from` is a Python keyword, and the pattern is one that JSON Schema and SHACL cannot express.
    let text = r#"name: shop
version: 0.1.0
classes:
  Order:
    description: An order.
    attributes:
      from: {type: string, pattern: '(?i)\d+'}
"#;
    let schema = schema_of(text);
    assert!(problems(&schema, Format::Markdown).is_empty());
    assert!(matches!(
        export(&schema, Format::Python),
        Err(ExportError::Problems(_))
    ));
    assert!(matches!(
        export(&schema, Format::JsonSchema),
        Err(ExportError::Problems(_))
    ));
    assert!(written(text).contains("`from`"));
}

#[test]
fn an_empty_value_is_written_as_empty() {
    let text = r#"name: shop
version: 0.1.0
namespace: ''
classes:
  Code:
    description: A code.
    attributes:
      blank: {type: string, pattern: ''}
"#;
    let expected = r#"# shop

Version `0.1.0`. Namespace (empty).

## Classes

### Code

A code.

| Attribute | Type | Required | Many | Constraints | Description |
|---|---|---|---|---|---|
| `blank` | string | no | no | pattern (empty) |  |
"#;
    assert_eq!(written(text), expected);
}

#[test]
fn a_trailing_hash_in_a_name_is_escaped_so_that_it_stays_in_the_heading() {
    let text = r#"name: shop
version: 0.1.0
classes:
  "Foo #":
    description: A thing.
"#;
    let expected = r#"# shop

Version `0.1.0`.

## Classes

### Foo \#

A thing.
"#;
    assert_eq!(written(text), expected);
}

#[test]
fn a_backslash_before_a_pipe_in_a_pattern_is_written_as_escaped_prose() {
    let text = r#"name: shop
version: 0.1.0
classes:
  Code:
    description: A code.
    attributes:
      digits: {type: string, pattern: 'a\|b', unique: true}
"#;
    let expected = r#"# shop

Version `0.1.0`.

## Classes

### Code

A code.

| Attribute | Type | Required | Many | Constraints | Description |
|---|---|---|---|---|---|
| `digits` | string | no | no | pattern a\\\|b; unique |  |
"#;
    let markdown = written(text);
    assert_eq!(markdown, expected);
    for row in markdown.lines().filter(|line| line.starts_with('|')) {
        assert_eq!(unescaped_pipes(row), 7, "{row}");
    }
}

#[test]
fn an_import_is_written_although_the_checks_refuse_it() {
    // The checks refuse packages in this version, so this design has an error. The writer still writes the import.
    let text = "name: shop\nversion: 0.1.0\nimports:\n  core: '^1.2'\nclasses:\n  Thing:\n    description: A thing.\n";
    let (schema, report) = load_text(text);
    assert!(report.has_errors());
    let schema = schema.expect("the reader reads the design");
    assert_eq!(
        markdown::write(&schema),
        "# shop\n\nVersion `0.1.0`.\n\n## Imports\n\n- `core`, range `^1.2`.\n\n## Classes\n\n### Thing\n\nA thing.\n"
    );
}
