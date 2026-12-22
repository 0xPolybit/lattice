//! Tests for the SHACL export: the mapping in docs/export.md, the golden file for the shop example, the shapes
//! read back by oxttl, and the designs that SHACL cannot take, which are refused.

use std::collections::BTreeMap;
use std::path::Path;

use lattice_ontology::export::{export, ExportError, Format};
use lattice_ontology::load_text;
use lattice_ontology::schema::Schema;
use oxrdf::{NamedOrBlankNode, Term, Triple};
use oxttl::TurtleParser;

const NAMESPACE: &str = "https://example.org/shop#";
const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const RDF_FIRST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#first";
const RDF_REST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#rest";
const RDF_NIL: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#nil";
const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
const SH_NODE_SHAPE: &str = "http://www.w3.org/ns/shacl#NodeShape";
const SH_TARGET_CLASS: &str = "http://www.w3.org/ns/shacl#targetClass";
const SH_PROPERTY: &str = "http://www.w3.org/ns/shacl#property";
const SH_PATH: &str = "http://www.w3.org/ns/shacl#path";
const SH_DATATYPE: &str = "http://www.w3.org/ns/shacl#datatype";
const SH_CLASS: &str = "http://www.w3.org/ns/shacl#class";
const SH_IN: &str = "http://www.w3.org/ns/shacl#in";
const SH_MIN_COUNT: &str = "http://www.w3.org/ns/shacl#minCount";
const SH_MAX_COUNT: &str = "http://www.w3.org/ns/shacl#maxCount";
const SH_PATTERN: &str = "http://www.w3.org/ns/shacl#pattern";
const SH_MIN_INCLUSIVE: &str = "http://www.w3.org/ns/shacl#minInclusive";
const SH_MAX_INCLUSIVE: &str = "http://www.w3.org/ns/shacl#maxInclusive";
const SH_DESCRIPTION: &str = "http://www.w3.org/ns/shacl#description";

fn repo_file(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// A design with the namespace of the examples, followed by the given body.
fn design(body: &str) -> String {
    design_with_namespace_line(&format!("namespace: \"{NAMESPACE}\"\n"), body)
}

/// A design with the given line in place of the namespace, followed by the given body.
fn design_with_namespace_line(namespace_line: &str, body: &str) -> String {
    format!("name: shop\nversion: 0.1.0\ndescription: A test design.\n{namespace_line}{body}")
}

/// A design with one class whose one attribute has the given pattern. The backslashes of the pattern
/// are doubled, because the pattern is written in YAML double quotes.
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

/// The design written as SHACL. The design must be written.
fn written(text: &str) -> String {
    match export(&schema_of(text), Format::Shacl) {
        Ok(written) => written,
        Err(error) => panic!("the design should be written, but got {error:?}"),
    }
}

/// The messages of the problems that refuse a design in SHACL. The design must be refused.
fn refused(text: &str) -> Vec<String> {
    match export(&schema_of(text), Format::Shacl) {
        Err(ExportError::Problems(found)) => found.into_iter().map(|d| d.message).collect(),
        other => panic!("the design should be refused, but got {other:?}"),
    }
}

/// The statements of a Turtle text, read by oxttl. The text must parse.
fn triples(turtle: &str) -> Vec<Triple> {
    TurtleParser::new()
        .for_slice(turtle)
        .collect::<Result<Vec<_>, _>>()
        .unwrap_or_else(|error| panic!("the Turtle does not parse: {error}\n{turtle}"))
}

fn full(local: &str) -> String {
    format!("{NAMESPACE}{local}")
}

/// The text of each item, for an expected value.
fn strings<S: AsRef<str>>(items: &[S]) -> Vec<String> {
    items.iter().map(|item| item.as_ref().to_string()).collect()
}

/// A node of the statements as text: an IRI, or a blank node written as `_:` and its label.
fn node_of_subject(subject: &NamedOrBlankNode) -> String {
    match subject {
        NamedOrBlankNode::NamedNode(node) => node.as_str().to_string(),
        NamedOrBlankNode::BlankNode(node) => format!("_:{}", node.as_str()),
    }
}

/// An object of the statements as text: an IRI, a blank node, or a literal in quotes.
fn node_of_object(object: &Term) -> String {
    match object {
        Term::NamedNode(node) => node.as_str().to_string(),
        Term::BlankNode(node) => format!("_:{}", node.as_str()),
        Term::Literal(literal) => format!("\"{}\"", literal.value()),
    }
}

/// Every object that the statements give for this subject and predicate, in order.
fn objects_of(triples: &[Triple], subject: &str, predicate: &str) -> Vec<String> {
    triples
        .iter()
        .filter(|triple| {
            triple.predicate.as_str() == predicate && node_of_subject(&triple.subject) == subject
        })
        .map(|triple| node_of_object(&triple.object))
        .collect()
}

/// Every statement about a term, as a map from each predicate to its objects, sorted. Comparing the
/// whole map shows an extra statement, a missing one, and a wrong object.
fn description_of(triples: &[Triple], subject: &str) -> BTreeMap<String, Vec<String>> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for triple in triples {
        if node_of_subject(&triple.subject) == subject {
            map.entry(triple.predicate.as_str().to_string())
                .or_default()
                .push(node_of_object(&triple.object));
        }
    }
    for objects in map.values_mut() {
        objects.sort();
    }
    map
}

/// The description that a test expects: each predicate with its objects, in any order.
fn expected(pairs: &[(&str, Vec<String>)]) -> BTreeMap<String, Vec<String>> {
    pairs
        .iter()
        .map(|(predicate, objects)| {
            let mut objects = objects.clone();
            objects.sort();
            (predicate.to_string(), objects)
        })
        .collect()
}

/// The property shapes of a node shape, keyed by the path of each property, with the full description of
/// each. A property shape is a blank node, so it is found through the `sh:property` of its shape.
fn property_shapes(
    triples: &[Triple],
    shape: &str,
) -> BTreeMap<String, BTreeMap<String, Vec<String>>> {
    objects_of(triples, shape, SH_PROPERTY)
        .into_iter()
        .map(|blank| {
            let description = description_of(triples, &blank);
            let path = description[SH_PATH][0].clone();
            (path, description)
        })
        .collect()
}

/// The members of the RDF list that starts at this node, read cell by cell. A cell that is missing its
/// first or its rest fails the test.
fn list_members(triples: &[Triple], head: &str) -> Vec<String> {
    let mut members = Vec::new();
    let mut cell = head.to_string();
    let mut steps = 0;
    while cell != RDF_NIL {
        steps += 1;
        assert!(steps <= triples.len(), "the list does not end at {cell}");
        let first = objects_of(triples, &cell, RDF_FIRST);
        assert_eq!(first.len(), 1, "a list cell has one first: {cell}");
        members.extend(first);
        let rest = objects_of(triples, &cell, RDF_REST);
        assert_eq!(rest.len(), 1, "a list cell has one rest: {cell}");
        cell = rest[0].clone();
    }
    members
}

#[test]
fn the_shop_example_matches_the_golden_file() {
    let written = written(&repo_file("../../examples/shop/ontology.yaml"));
    assert_eq!(written, repo_file("tests/golden/export/shop.shacl.ttl"));
}

#[test]
fn the_shop_example_has_exactly_the_shapes_of_the_mapping() {
    let triples = triples(&written(&repo_file("../../examples/shop/ontology.yaml")));
    let mut customer = description_of(&triples, &full("CustomerShape"));
    // The property shapes are checked below, one by one, so their blank nodes are set aside here.
    customer.remove(SH_PROPERTY);
    assert_eq!(
        customer,
        expected(&[
            (RDF_TYPE, strings(&[SH_NODE_SHAPE])),
            (SH_TARGET_CLASS, strings(&[full("Customer")])),
            (
                SH_DESCRIPTION,
                strings(&["\"A person or company that buys from the shop.\""])
            ),
        ])
    );
    let customer_properties = property_shapes(&triples, &full("CustomerShape"));
    assert_eq!(
        customer_properties.keys().cloned().collect::<Vec<_>>(),
        vec![full("Customer.email"), full("Customer.name")]
    );
    assert_eq!(
        customer_properties[&full("Customer.name")],
        expected(&[
            (SH_PATH, strings(&[full("Customer.name")])),
            (SH_DATATYPE, strings(&[format!("{XSD}string")])),
            (SH_MIN_COUNT, strings(&["\"1\""])),
            (SH_MAX_COUNT, strings(&["\"1\""])),
        ])
    );
    assert_eq!(
        customer_properties[&full("Customer.email")],
        expected(&[
            (SH_PATH, strings(&[full("Customer.email")])),
            (SH_DATATYPE, strings(&[format!("{XSD}string")])),
            (SH_MIN_COUNT, strings(&["\"1\""])),
            (SH_MAX_COUNT, strings(&["\"1\""])),
            (SH_PATTERN, strings(&["\"^[^@]+@[^@]+$\""])),
            (
                SH_DESCRIPTION,
                strings(&["\"Unique: no two records may share a value.\""])
            ),
        ])
    );

    let product = property_shapes(&triples, &full("ProductShape"));
    assert_eq!(
        product[&full("Product.price")],
        expected(&[
            (SH_PATH, strings(&[full("Product.price")])),
            (SH_DATATYPE, strings(&[format!("{XSD}decimal")])),
            (SH_MIN_COUNT, strings(&["\"1\""])),
            (SH_MAX_COUNT, strings(&["\"1\""])),
            (SH_MIN_INCLUSIVE, strings(&["\"0\""])),
        ])
    );

    let order = property_shapes(&triples, &full("OrderShape"));
    let mut status = order[&full("Order.status")].clone();
    let members = status.remove(SH_IN).expect("the status has sh:in");
    assert_eq!(
        list_members(&triples, &members[0]),
        vec![
            full("OrderStatus.pending"),
            full("OrderStatus.paid"),
            full("OrderStatus.shipped"),
            full("OrderStatus.cancelled"),
        ]
    );
    assert_eq!(
        status,
        expected(&[
            (SH_PATH, strings(&[full("Order.status")])),
            (SH_MIN_COUNT, strings(&["\"1\""])),
            (SH_MAX_COUNT, strings(&["\"1\""])),
        ])
    );
    assert_eq!(
        order[&full("Order.customer")],
        expected(&[
            (SH_PATH, strings(&[full("Order.customer")])),
            (SH_CLASS, strings(&[full("Customer")])),
            (SH_MIN_COUNT, strings(&["\"1\""])),
            (SH_MAX_COUNT, strings(&["\"1\""])),
        ])
    );
    // Items allow many targets, so they neither need one nor are limited to one.
    assert_eq!(
        order[&full("Order.items")],
        expected(&[
            (SH_PATH, strings(&[full("Order.items")])),
            (SH_CLASS, strings(&[full("Product")])),
        ])
    );
}

#[test]
fn a_child_shape_is_flattened_and_a_relation_counts_its_targets() {
    let text = design(
        r#"classes:
  Party:
    description: A party.
    attributes:
      name: {type: string, required: true}
  Person:
    description: A person.
    is_a: Party
    attributes:
      born: {type: date}
    relations:
      friend: {to: Party}
"#,
    );
    let triples = triples(&written(&text));
    let person = property_shapes(&triples, &full("PersonShape"));
    assert_eq!(
        person.keys().cloned().collect::<Vec<_>>(),
        vec![
            full("Party.name"),
            full("Person.born"),
            full("Person.friend")
        ]
    );
    assert_eq!(
        person[&full("Party.name")],
        expected(&[
            (SH_PATH, strings(&[full("Party.name")])),
            (SH_DATATYPE, strings(&[format!("{XSD}string")])),
            (SH_MIN_COUNT, strings(&["\"1\""])),
            (SH_MAX_COUNT, strings(&["\"1\""])),
        ])
    );
    assert_eq!(
        person[&full("Person.friend")],
        expected(&[
            (SH_PATH, strings(&[full("Person.friend")])),
            (SH_CLASS, strings(&[full("Party")])),
            (SH_MAX_COUNT, strings(&["\"1\""])),
        ])
    );
    // The parent's own shape has only its own property.
    assert_eq!(
        property_shapes(&triples, &full("PartyShape"))
            .keys()
            .cloned()
            .collect::<Vec<_>>(),
        vec![full("Party.name")]
    );
}

#[test]
fn an_enum_attribute_is_sh_in_and_a_many_one_has_no_count() {
    let text = design(
        r#"enums:
  Status:
    values: [open, closed]
classes:
  Order:
    description: An order.
    attributes:
      state: {type: Status, required: true}
      statuses: {type: Status, many: true}
"#,
    );
    let triples = triples(&written(&text));
    let order = property_shapes(&triples, &full("OrderShape"));
    let mut state = order[&full("Order.state")].clone();
    let members = state.remove(SH_IN).expect("sh:in");
    assert_eq!(
        list_members(&triples, &members[0]),
        vec![full("Status.open"), full("Status.closed")]
    );
    assert_eq!(
        state,
        expected(&[
            (SH_PATH, strings(&[full("Order.state")])),
            (SH_MIN_COUNT, strings(&["\"1\""])),
            (SH_MAX_COUNT, strings(&["\"1\""])),
        ])
    );
    let mut statuses = order[&full("Order.statuses")].clone();
    statuses.remove(SH_IN).expect("sh:in");
    assert_eq!(
        statuses,
        expected(&[(SH_PATH, strings(&[full("Order.statuses")]))])
    );
}

#[test]
fn bounds_are_written_as_turtle_numbers() {
    let text = design(
        r#"classes:
  Product:
    description: A product.
    attributes:
      price: {type: decimal, min: +3, max: 5.}
"#,
    );
    let triples = triples(&written(&text));
    let product = property_shapes(&triples, &full("ProductShape"));
    assert_eq!(
        product[&full("Product.price")],
        expected(&[
            (SH_PATH, strings(&[full("Product.price")])),
            (SH_DATATYPE, strings(&[format!("{XSD}decimal")])),
            (SH_MAX_COUNT, strings(&["\"1\""])),
            (SH_MIN_INCLUSIVE, strings(&["\"3\""])),
            (SH_MAX_INCLUSIVE, strings(&["\"5.0\""])),
        ])
    );
}

#[test]
fn a_pattern_that_xpath_reads_the_same_way_is_written_with_its_text() {
    for pattern in [
        "^[a-z]{2}-[0-9]{3}$",
        "^\\.\\*$",
        "^(ab|cd)+$",
        "^[^@]+@[^@]+$",
        "^\\$\\^$",
        "^\\d+\\D$",
        "^[^a]$",
        "^[a-z]$",
        "^[-a]$",
        "^[a-z-]$",
        "^[a-z0-9_-]$",
        "^a.b$",
        "^a+?$",
        "^a{2,3}?$",
    ] {
        let triples = triples(&written(&with_pattern(pattern)));
        let word = property_shapes(&triples, &full("WordShape"));
        assert_eq!(
            word[&full("Word.text")].get(SH_PATTERN),
            Some(&strings(&[format!("\"{pattern}\"")])),
            "{pattern}"
        );
    }
}

#[test]
fn patterns_that_xpath_reads_differently_are_refused_and_named() {
    let cases = [
        ("^\\x41$", "\\x"),
        ("^\\f$", "\\f"),
        ("^\\s$", "\\s"),
        ("^\\w$", "\\w"),
        ("^[a^]$", "an unescaped ^ inside a class"),
        ("^[a-b-c]$", "a dash that is not a range"),
        ("^(?:ab)$", "(?...)"),
    ];
    for (pattern, name) in cases {
        let found = refused(&with_pattern(pattern));
        assert_eq!(found.len(), 1, "{pattern}: {found:?}");
        assert!(
            found[0].contains(&format!("uses {name},")),
            "{pattern}: {}",
            found[0]
        );
        assert!(found[0].contains("SHACL"), "{pattern}: {}", found[0]);
    }
}

#[test]
fn a_pattern_that_json_schema_writes_can_be_refused_for_shacl() {
    // `\x41` is a hexadecimal escape in ECMA-262, which JSON Schema reads, and XPath has no such escape.
    let text = schema_of(&with_pattern("^\\x41$"));
    assert!(export(&text, Format::JsonSchema).is_ok());
    assert!(!refused(&with_pattern("^\\x41$")).is_empty());
}

#[test]
fn a_property_name_must_be_plain_for_shacl() {
    let found = refused(&design(
        r#"classes:
  Order:
    description: An order.
    attributes:
      order item: {type: string}
"#,
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("the name 'order item' cannot be used in SHACL"),
        "{}",
        found[0]
    );
}

#[test]
fn a_shape_name_that_another_class_has_is_refused() {
    let found = refused(&design(
        r#"classes:
  Customer:
    description: A customer.
  CustomerShape:
    description: A class, whose name is the name of the shape of Customer.
"#,
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("the shape of 'Customer' would be named 'CustomerShape'"),
        "{}",
        found[0]
    );
}

#[test]
fn unique_and_abstract_are_notes_and_synonyms_are_not_written() {
    let text = design(
        r#"classes:
  Party:
    description: A party.
    abstract: true
    attributes:
      code: {type: string, unique: true, synonyms: [tag]}
"#,
    );
    let turtle = written(&text);
    assert!(!turtle.contains("sh:unique"), "{turtle}");
    assert!(!turtle.contains("altLabel"), "{turtle}");
    let triples = triples(&turtle);
    assert_eq!(
        objects_of(&triples, &full("PartyShape"), SH_DESCRIPTION),
        strings(&["\"A party. Abstract: create records of a child class instead.\""])
    );
    let code = property_shapes(&triples, &full("PartyShape"));
    assert_eq!(
        code[&full("Party.code")].get(SH_DESCRIPTION),
        Some(&strings(&["\"Unique: no two records may share a value.\""]))
    );
}

#[test]
fn the_namespace_is_required_for_shacl() {
    let found = refused(&design_with_namespace_line(
        "",
        "classes:\n  Thing:\n    description: A thing.\n",
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("a design needs a namespace to be written in SHACL"),
        "{}",
        found[0]
    );
}
