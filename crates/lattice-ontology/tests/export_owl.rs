//! Tests for the OWL export: the mapping in docs/export.md, the golden file for the shop example, the output
//! parsed as Turtle by a second parser, and the designs that OWL cannot take, which are refused.

use std::collections::BTreeMap;
use std::path::Path;

use lattice_ontology::export::{export, ExportError, Format};
use lattice_ontology::load_text;
use lattice_ontology::schema::Schema;
use oxrdf::{NamedOrBlankNode, Term, Triple};
use oxttl::TurtleParser;

const NAMESPACE: &str = "https://example.org/shop#";
const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const RDFS_COMMENT: &str = "http://www.w3.org/2000/01/rdf-schema#comment";
const RDFS_DOMAIN: &str = "http://www.w3.org/2000/01/rdf-schema#domain";
const RDFS_RANGE: &str = "http://www.w3.org/2000/01/rdf-schema#range";
const RDFS_SUBCLASS: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
const SKOS_ALT_LABEL: &str = "http://www.w3.org/2004/02/skos/core#altLabel";
const OWL_ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";
const OWL_CLASS: &str = "http://www.w3.org/2002/07/owl#Class";
const OWL_INDIVIDUAL: &str = "http://www.w3.org/2002/07/owl#NamedIndividual";
const OWL_FUNCTIONAL: &str = "http://www.w3.org/2002/07/owl#FunctionalProperty";
const OWL_OBJECT_PROPERTY: &str = "http://www.w3.org/2002/07/owl#ObjectProperty";
const OWL_DATATYPE_PROPERTY: &str = "http://www.w3.org/2002/07/owl#DatatypeProperty";
const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
const OWL_EQUIVALENT_CLASS: &str = "http://www.w3.org/2002/07/owl#equivalentClass";
const OWL_ONE_OF: &str = "http://www.w3.org/2002/07/owl#oneOf";
const RDF_FIRST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#first";
const RDF_REST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#rest";
const RDF_NIL: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#nil";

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

/// Loads a design, which must have no errors.
fn schema_of(text: &str) -> Schema {
    let (schema, report) = load_text(text);
    assert!(!report.has_errors(), "{:#?}", report.diagnostics);
    schema.expect("the design loads")
}

/// The design written as OWL. The design must be written.
fn written(text: &str) -> String {
    match export(&schema_of(text), Format::Owl) {
        Ok(written) => written,
        Err(error) => panic!("the design should be written, but got {error:?}"),
    }
}

/// The messages of the problems that refuse a design in OWL. The design must be refused.
fn refused(text: &str) -> Vec<String> {
    match export(&schema_of(text), Format::Owl) {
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

/// Whether the statements hold this one, with full addresses for the subject, the predicate, and
/// the object.
fn holds(triples: &[Triple], subject: &str, predicate: &str, object: &str) -> bool {
    triples.iter().any(|triple| {
        matches!(&triple.subject, NamedOrBlankNode::NamedNode(s) if s.as_str() == subject)
            && triple.predicate.as_str() == predicate
            && matches!(&triple.object, Term::NamedNode(o) if o.as_str() == object)
    })
}

/// The text of each literal that the statements give for this subject and predicate, in order.
fn literal_values(triples: &[Triple], subject: &str, predicate: &str) -> Vec<String> {
    triples
        .iter()
        .filter_map(|triple| match (&triple.subject, &triple.object) {
            (NamedOrBlankNode::NamedNode(s), Term::Literal(literal))
                if s.as_str() == subject && triple.predicate.as_str() == predicate =>
            {
                Some(literal.value().to_string())
            }
            _ => None,
        })
        .collect()
}

/// A node of the statements as text: an IRI, or a blank node written as `_:` and its label.
fn node_of_subject(subject: &NamedOrBlankNode) -> String {
    match subject {
        NamedOrBlankNode::NamedNode(node) => node.as_str().to_string(),
        NamedOrBlankNode::BlankNode(node) => format!("_:{}", node.as_str()),
    }
}

/// An object of the statements as text: an IRI, a blank node written as `_:` and its label, or a
/// literal written in quotes. Every object is kept, so a literal where a node belongs is seen.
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

/// The subjects that are declared as owl:Ontology, as text. A writer that names two ontologies shows
/// both here.
fn ontologies(triples: &[Triple]) -> Vec<String> {
    triples
        .iter()
        .filter(|triple| {
            triple.predicate.as_str() == RDF_TYPE
                && matches!(&triple.object, Term::NamedNode(o) if o.as_str() == OWL_ONTOLOGY)
        })
        .map(|triple| node_of_subject(&triple.subject))
        .collect()
}

/// The owl:oneOf lists of the class, one for each owl:equivalentClass restriction, each read from its
/// RDF cells in order. A split enum therefore shows as two lists, and a list that loses a member or
/// ends early shows as a short list.
fn one_of_lists(triples: &[Triple], class: &str) -> Vec<Vec<String>> {
    let mut lists = Vec::new();
    for restriction in objects_of(triples, class, OWL_EQUIVALENT_CLASS) {
        for list in objects_of(triples, &restriction, OWL_ONE_OF) {
            let mut members = Vec::new();
            let mut cell = list;
            let mut steps = 0;
            while cell != RDF_NIL {
                steps += 1;
                assert!(steps <= triples.len(), "the list does not end at {cell}");
                let first = objects_of(triples, &cell, RDF_FIRST);
                assert_eq!(first.len(), 1, "a list cell has one first: {cell}");
                members.extend(first);
                let rest = objects_of(triples, &cell, RDF_REST);
                assert_eq!(rest.len(), 1, "a list cell has one rest: {cell}");
                cell = rest.into_iter().next().expect("one rest");
            }
            lists.push(members);
        }
    }
    lists
}

/// Every statement about a term, as a map from each predicate to its objects, sorted. Comparing the
/// whole map shows an extra statement, a missing one, and a wrong object, which `holds` cannot show.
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

/// The text of each item, for an expected description.
fn strings<S: AsRef<str>>(items: &[S]) -> Vec<String> {
    items.iter().map(|item| item.as_ref().to_string()).collect()
}

fn full(local: &str) -> String {
    format!("{NAMESPACE}{local}")
}

#[test]
fn the_shop_example_matches_the_golden_file() {
    let written = written(&repo_file("../../examples/shop/ontology.yaml"));
    assert_eq!(written, repo_file("tests/golden/export/shop.owl.ttl"));
}

#[test]
fn the_shop_example_reads_back_as_the_mapping_in_the_docs() {
    // The writer's output is read, not only the golden file, so a change to the writer is checked too.
    let turtle = written(&repo_file("../../examples/shop/ontology.yaml"));
    let triples = triples(&turtle);
    assert_eq!(ontologies(&triples), vec!["https://example.org/shop#"]);
    assert!(holds(&triples, &full("Customer"), RDF_TYPE, OWL_CLASS));
    assert!(holds(
        &triples,
        &full("Customer.name"),
        RDF_TYPE,
        OWL_DATATYPE_PROPERTY
    ));
    assert!(holds(
        &triples,
        &full("Customer.name"),
        RDF_TYPE,
        OWL_FUNCTIONAL
    ));
    assert!(holds(
        &triples,
        &full("Customer.name"),
        RDFS_DOMAIN,
        &full("Customer")
    ));
    assert!(holds(
        &triples,
        &full("Customer.name"),
        RDFS_RANGE,
        &format!("{XSD}string")
    ));
    assert!(holds(
        &triples,
        &full("Order.status"),
        RDFS_RANGE,
        &full("OrderStatus")
    ));
    assert!(holds(
        &triples,
        &full("Order.customer"),
        RDFS_RANGE,
        &full("Customer")
    ));
    assert!(holds(
        &triples,
        &full("OrderStatus.pending"),
        RDF_TYPE,
        OWL_INDIVIDUAL
    ));
    assert!(holds(
        &triples,
        &full("OrderStatus.pending"),
        RDF_TYPE,
        &full("OrderStatus")
    ));
    // A relation that allows many is not functional, and one that holds one target is.
    assert!(holds(
        &triples,
        &full("Order.items"),
        RDF_TYPE,
        OWL_OBJECT_PROPERTY
    ));
    assert!(!holds(
        &triples,
        &full("Order.items"),
        RDF_TYPE,
        OWL_FUNCTIONAL
    ));
    assert!(holds(
        &triples,
        &full("Order.customer"),
        RDF_TYPE,
        OWL_FUNCTIONAL
    ));
    assert_eq!(
        literal_values(&triples, &full("Customer"), SKOS_ALT_LABEL),
        vec!["client", "buyer"]
    );
    // The enum has exactly one defining restriction, and it is one list of its values, in order.
    assert_eq!(
        objects_of(&triples, &full("OrderStatus"), OWL_EQUIVALENT_CLASS).len(),
        1
    );
    assert_eq!(
        one_of_lists(&triples, &full("OrderStatus")),
        vec![vec![
            full("OrderStatus.pending"),
            full("OrderStatus.paid"),
            full("OrderStatus.shipped"),
            full("OrderStatus.cancelled"),
        ]]
    );
}

#[test]
fn every_scalar_type_has_its_xsd_range() {
    let text = design(
        r#"classes:
  Sample:
    description: A sample.
    attributes:
      text: {type: string}
      count: {type: integer}
      price: {type: decimal}
      active: {type: boolean}
      day: {type: date}
      moment: {type: datetime}
"#,
    );
    let triples = triples(&written(&text));
    for (name, xsd) in [
        ("text", "string"),
        ("count", "integer"),
        ("price", "decimal"),
        ("active", "boolean"),
        ("day", "date"),
        ("moment", "dateTime"),
    ] {
        // Each scalar is a functional datatype property with exactly one range, so a second range fails.
        assert_eq!(
            description_of(&triples, &full(&format!("Sample.{name}"))),
            expected(&[
                (RDF_TYPE, strings(&[OWL_DATATYPE_PROPERTY, OWL_FUNCTIONAL])),
                (RDFS_DOMAIN, strings(&[full("Sample")])),
                (RDFS_RANGE, strings(&[format!("{XSD}{xsd}")])),
            ]),
            "{name}"
        );
    }
}

#[test]
fn descriptions_come_back_as_the_same_text() {
    let description = "Say \"hi\", then \\ leave.\nA tab:\tend. Café ✓";
    let text = design(
        r#"classes:
  Thing:
    description: "Say \"hi\", then \\ leave.\nA tab:\tend. Café ✓"
    attributes:
      label: {type: string}
"#,
    );
    let triples = triples(&written(&text));
    assert_eq!(
        literal_values(&triples, &full("Thing"), RDFS_COMMENT),
        vec![description.to_string()]
    );
}

#[test]
fn enum_values_become_individuals_whatever_characters_they_hold() {
    let text = design(
        r#"enums:
  Mood:
    values: ["plain", "say \"hi\"", "café", "v1.0"]
classes:
  Thing:
    description: A thing.
    attributes:
      mood: {type: Mood}
"#,
    );
    let triples = triples(&written(&text));
    for individual in [
        "Mood.plain",
        "Mood.say%20%22hi%22",
        "Mood.caf%C3%A9",
        "Mood.v1.0",
    ] {
        assert!(
            holds(&triples, &full(individual), RDF_TYPE, OWL_INDIVIDUAL),
            "{individual}"
        );
    }
    // An attribute whose type is an enum is an object property whose range is the enum.
    assert!(holds(
        &triples,
        &full("Thing.mood"),
        RDF_TYPE,
        OWL_OBJECT_PROPERTY
    ));
    assert!(holds(
        &triples,
        &full("Thing.mood"),
        RDFS_RANGE,
        &full("Mood")
    ));
}

#[test]
fn abstract_unique_inheritance_and_many_follow_the_mapping() {
    let text = design(
        r#"classes:
  Party:
    description: A party.
    abstract: true
    attributes:
      name: {type: string, required: true}
  Person:
    description: A person.
    is_a: Party
    attributes:
      code: {type: string, unique: true, description: A code.}
      nicknames: {type: string, many: true}
"#,
    );
    let triples = triples(&written(&text));
    assert_eq!(
        literal_values(&triples, &full("Party"), RDFS_COMMENT),
        vec!["A party. Abstract: create records of a child class instead."]
    );
    assert!(holds(
        &triples,
        &full("Person"),
        RDFS_SUBCLASS,
        &full("Party")
    ));
    assert_eq!(
        literal_values(&triples, &full("Person.code"), RDFS_COMMENT),
        vec!["A code. Unique: no two records may share a value."]
    );
    assert!(holds(
        &triples,
        &full("Person.nicknames"),
        RDF_TYPE,
        OWL_DATATYPE_PROPERTY
    ));
    assert!(!holds(
        &triples,
        &full("Person.nicknames"),
        RDF_TYPE,
        OWL_FUNCTIONAL
    ));
}

#[test]
fn two_classes_with_one_attribute_name_have_two_properties() {
    let text = design(
        r#"classes:
  Customer:
    description: A customer.
    attributes:
      name: {type: string}
  Product:
    description: A product.
    attributes:
      name: {type: string}
"#,
    );
    let triples = triples(&written(&text));
    assert!(holds(
        &triples,
        &full("Customer.name"),
        RDFS_DOMAIN,
        &full("Customer")
    ));
    assert!(holds(
        &triples,
        &full("Product.name"),
        RDFS_DOMAIN,
        &full("Product")
    ));
    assert!(!holds(
        &triples,
        &full("Customer.name"),
        RDFS_DOMAIN,
        &full("Product")
    ));
}

#[test]
fn a_pattern_that_only_json_schema_refuses_is_not_written_in_owl() {
    let text = design(
        r#"classes:
  Code:
    description: A code.
    attributes:
      digits: {type: string, pattern: "^\\d+$"}
"#,
    );
    let turtle = written(&text);
    // The property keeps exactly its type, domain, and range. No note carries the pattern, and the
    // property is not dropped, so either change fails.
    assert_eq!(
        description_of(&triples(&turtle), &full("Code.digits")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_DATATYPE_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Code")])),
            (RDFS_RANGE, strings(&[format!("{XSD}string")])),
        ])
    );
    assert!(!turtle.contains("\\d"), "{turtle}");
}

#[test]
fn the_namespace_is_required_and_must_be_an_address_that_names_join_to() {
    let body = "classes:\n  Thing:\n    description: A thing.\n";
    let missing = refused(&design_with_namespace_line("", body));
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert!(
        missing[0].starts_with("a design needs a namespace to be written in OWL"),
        "{}",
        missing[0]
    );
    for namespace in [
        "example.org/shop#",
        "https://example.org/shop",
        "https://example.org/a b#",
        "urn:shop:",
        "https://example.org/a#b#",
        "https://example.org/%#",
        "https://example.org/a#b/",
    ] {
        let found = refused(&design_with_namespace_line(
            &format!("namespace: \"{namespace}\"\n"),
            body,
        ));
        assert_eq!(found.len(), 1, "{namespace}: {found:?}");
        assert!(
            found[0].starts_with(&format!(
                "the namespace '{namespace}' cannot be used in OWL"
            )),
            "{namespace}: {}",
            found[0]
        );
    }
    // A slash ends a namespace as well as a hash, and the ontology is named by the namespace as written.
    let turtle = written(&design_with_namespace_line(
        "namespace: \"https://example.org/shop/\"\n",
        body,
    ));
    let triples = triples(&turtle);
    assert_eq!(ontologies(&triples), vec!["https://example.org/shop/"]);
    assert!(holds(
        &triples,
        "https://example.org/shop/Thing",
        RDF_TYPE,
        OWL_CLASS
    ));
}

#[test]
fn the_ontology_is_named_by_its_namespace_as_written() {
    // Dropping the separator would give `shop#` and `shop/` one ontology, so the namespace is kept whole.
    let body = "classes:\n  Thing:\n    description: A thing.\n";
    let hash = triples(&written(&design_with_namespace_line(
        "namespace: \"https://example.org/shop#\"\n",
        body,
    )));
    assert_eq!(ontologies(&hash), vec!["https://example.org/shop#"]);
    assert!(holds(
        &hash,
        "https://example.org/shop#Thing",
        RDF_TYPE,
        OWL_CLASS
    ));

    let slash = triples(&written(&design_with_namespace_line(
        "namespace: \"https://example.org/shop/\"\n",
        body,
    )));
    assert_eq!(ontologies(&slash), vec!["https://example.org/shop/"]);

    let slash_hash = triples(&written(&design_with_namespace_line(
        "namespace: \"https://example.org/shop/#\"\n",
        body,
    )));
    assert_eq!(ontologies(&slash_hash), vec!["https://example.org/shop/#"]);
    assert!(holds(
        &slash_hash,
        "https://example.org/shop/#Thing",
        RDF_TYPE,
        OWL_CLASS
    ));
}

#[test]
fn a_split_enum_is_seen_as_two_lists() {
    // The helper must report each list on its own, so that the read-back test fails on a split enum.
    let turtle = "@prefix : <https://example.org/shop#> .\n\
                  @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
                  :OrderStatus owl:equivalentClass [ owl:oneOf (:OrderStatus.pending :OrderStatus.paid) ],\n\
                      [ owl:oneOf (:OrderStatus.shipped :OrderStatus.cancelled) ] .\n";
    let lists = one_of_lists(&triples(turtle), &full("OrderStatus"));
    assert_eq!(
        lists,
        vec![
            vec![full("OrderStatus.pending"), full("OrderStatus.paid")],
            vec![full("OrderStatus.shipped"), full("OrderStatus.cancelled")],
        ]
    );
}

#[test]
fn a_literal_in_a_list_is_seen() {
    // A member that is not an IRI must show up in the list, so that a stray value fails the read-back.
    let turtle = "@prefix : <https://example.org/shop#> .\n\
                  @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
                  :OrderStatus owl:equivalentClass [ owl:oneOf (:OrderStatus.pending \"junk\") ] .\n";
    let lists = one_of_lists(&triples(turtle), &full("OrderStatus"));
    assert_eq!(
        lists,
        vec![vec![full("OrderStatus.pending"), "\"junk\"".to_string()]]
    );
}

#[test]
fn functional_rules_follow_many_for_scalars_relations_and_enums() {
    let text = design(
        r#"enums:
  Status:
    values: [open, closed]
classes:
  Customer:
    description: A customer.
  Order:
    description: An order.
    attributes:
      state: {type: Status}
      statuses: {type: Status, many: true}
      tags: {type: string, many: true}
      total: {type: decimal}
    relations:
      buyer: {to: Customer}
      items: {to: Customer, many: true}
"#,
    );
    let triples = triples(&written(&text));
    let order = |local: &str| full(&format!("Order.{local}"));
    // One enum value is functional, and a list of enum values is not, even though both are enums.
    assert_eq!(
        description_of(&triples, &order("state")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_OBJECT_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Order")])),
            (RDFS_RANGE, strings(&[full("Status")])),
        ])
    );
    assert_eq!(
        description_of(&triples, &order("statuses")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_OBJECT_PROPERTY])),
            (RDFS_DOMAIN, strings(&[full("Order")])),
            (RDFS_RANGE, strings(&[full("Status")])),
        ])
    );
    assert_eq!(
        description_of(&triples, &order("tags")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_DATATYPE_PROPERTY])),
            (RDFS_DOMAIN, strings(&[full("Order")])),
            (RDFS_RANGE, strings(&[format!("{XSD}string")])),
        ])
    );
    assert_eq!(
        description_of(&triples, &order("total")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_DATATYPE_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Order")])),
            (RDFS_RANGE, strings(&[format!("{XSD}decimal")])),
        ])
    );
    assert_eq!(
        description_of(&triples, &order("buyer")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_OBJECT_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Order")])),
            (RDFS_RANGE, strings(&[full("Customer")])),
        ])
    );
    assert_eq!(
        description_of(&triples, &order("items")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_OBJECT_PROPERTY])),
            (RDFS_DOMAIN, strings(&[full("Order")])),
            (RDFS_RANGE, strings(&[full("Customer")])),
        ])
    );
}

#[test]
fn comments_and_synonyms_are_written_for_enums_relations_and_attributes() {
    let text = design(
        r#"enums:
  Mood:
    description: How a customer feels.
    values: [calm, cross]
classes:
  Shop:
    description: A shop.
  Customer:
    description: A customer.
    attributes:
      nickname: {type: string, description: A name used in the shop., synonyms: [handle, alias]}
      mood: {type: Mood}
    relations:
      favourite: {to: Shop, description: The shop they prefer.}
"#,
    );
    let triples = triples(&written(&text));
    assert_eq!(
        objects_of(&triples, &full("Mood"), RDFS_COMMENT),
        strings(&["\"How a customer feels.\""])
    );
    assert_eq!(
        description_of(&triples, &full("Customer.nickname")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_DATATYPE_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Customer")])),
            (RDFS_RANGE, strings(&[format!("{XSD}string")])),
            (RDFS_COMMENT, strings(&["\"A name used in the shop.\""])),
            (SKOS_ALT_LABEL, strings(&["\"handle\"", "\"alias\""])),
        ])
    );
    assert_eq!(
        description_of(&triples, &full("Customer.mood")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_OBJECT_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Customer")])),
            (RDFS_RANGE, strings(&[full("Mood")])),
        ])
    );
    assert_eq!(
        description_of(&triples, &full("Customer.favourite")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_OBJECT_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Customer")])),
            (RDFS_RANGE, strings(&[full("Shop")])),
            (RDFS_COMMENT, strings(&["\"The shop they prefer.\""])),
        ])
    );
}

#[test]
fn the_shop_example_has_exactly_the_statements_of_the_mapping() {
    let triples = triples(&written(&repo_file("../../examples/shop/ontology.yaml")));
    assert_eq!(ontologies(&triples), vec!["https://example.org/shop#"]);
    assert_eq!(
        description_of(&triples, &full("Customer")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_CLASS])),
            (
                RDFS_COMMENT,
                strings(&["\"A person or company that buys from the shop.\""])
            ),
            (SKOS_ALT_LABEL, strings(&["\"client\"", "\"buyer\""])),
        ])
    );
    assert_eq!(
        description_of(&triples, &full("Product")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_CLASS])),
            (RDFS_COMMENT, strings(&["\"Something the shop sells.\""])),
        ])
    );
    assert_eq!(
        description_of(&triples, &full("Order")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_CLASS])),
            (
                RDFS_COMMENT,
                strings(&["\"A purchase made by one customer.\""])
            ),
        ])
    );
    let unique = "\"Unique: no two records may share a value.\"";
    assert_eq!(
        description_of(&triples, &full("Customer.name")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_DATATYPE_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Customer")])),
            (RDFS_RANGE, strings(&[format!("{XSD}string")])),
        ])
    );
    assert_eq!(
        description_of(&triples, &full("Customer.email")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_DATATYPE_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Customer")])),
            (RDFS_RANGE, strings(&[format!("{XSD}string")])),
            (RDFS_COMMENT, strings(&[unique])),
        ])
    );
    assert_eq!(
        description_of(&triples, &full("Product.sku")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_DATATYPE_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Product")])),
            (RDFS_RANGE, strings(&[format!("{XSD}string")])),
            (RDFS_COMMENT, strings(&[unique])),
        ])
    );
    assert_eq!(
        description_of(&triples, &full("Product.price")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_DATATYPE_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Product")])),
            (RDFS_RANGE, strings(&[format!("{XSD}decimal")])),
        ])
    );
    assert_eq!(
        description_of(&triples, &full("Order.placed_at")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_DATATYPE_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Order")])),
            (RDFS_RANGE, strings(&[format!("{XSD}dateTime")])),
        ])
    );
    assert_eq!(
        description_of(&triples, &full("Order.status")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_OBJECT_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Order")])),
            (RDFS_RANGE, strings(&[full("OrderStatus")])),
        ])
    );
    assert_eq!(
        description_of(&triples, &full("Order.customer")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_OBJECT_PROPERTY, OWL_FUNCTIONAL])),
            (RDFS_DOMAIN, strings(&[full("Order")])),
            (RDFS_RANGE, strings(&[full("Customer")])),
        ])
    );
    assert_eq!(
        description_of(&triples, &full("Order.items")),
        expected(&[
            (RDF_TYPE, strings(&[OWL_OBJECT_PROPERTY])),
            (RDFS_DOMAIN, strings(&[full("Order")])),
            (RDFS_RANGE, strings(&[full("Product")])),
        ])
    );
}

#[test]
fn a_property_name_must_be_plain_for_owl() {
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
        found[0].starts_with("the name 'order item' cannot be used in OWL"),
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
            "the name 'Status' is used for both an enum and a class, and OWL needs one definition"
        ),
        "{}",
        found[0]
    );
}
