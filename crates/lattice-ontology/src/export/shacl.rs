//! The SHACL export: Turtle shapes, following the mapping table in docs/export.md.
//!
//! A class is a node shape, named `ClassShape`, that targets the instances of its class with
//! `sh:targetClass`. The node shape has one property shape for each attribute and relation of the class,
//! and for each one that the class inherits from its parents, so a child's shape is flattened. A property
//! shape names its property with `sh:path`, which is the same IRI that the OWL export gives the property.
//! A scalar attribute has `sh:datatype`, an enum attribute has `sh:in` with the enum's individuals, and a
//! relation has `sh:class`. `required` is `sh:minCount 1`, and a property that holds one value has
//! `sh:maxCount 1`. `min` and `max` are `sh:minInclusive` and `sh:maxInclusive`, and `pattern` is
//! `sh:pattern`, which SHACL reads as XPath reads it. Descriptions, and the notes on abstract classes and
//! unique attributes, are `sh:description`.
//!
//! `unique` is not in SHACL Core, so Lattice checks it on records and the shapes do not state it.
//! `synonyms`, `unit`, `inverse`, and `examples` are not written.

use super::jsonschema::json_number;
use super::turtle::{literal, xsd_type, Turtle};
use super::{flag, with_notes, ABSTRACT_NOTE, UNIQUE_NOTE};
use crate::schema::{Attribute, Class, Relation, Schema, Text};

const SH: &str = "http://www.w3.org/ns/shacl#";
const XSD: &str = "http://www.w3.org/2001/XMLSchema#";

/// Writes the design as SHACL shapes in Turtle, with a trailing line break. The namespace must already
/// be checked.
pub fn write(schema: &Schema) -> String {
    let namespace = schema.namespace.as_ref().map_or("", |ns| ns.value.as_str());
    let mut turtle = Turtle {
        namespace,
        out: String::new(),
    };
    turtle.prefixes();
    for class in &schema.classes {
        turtle.node_shape(class, schema);
    }
    turtle.into_text()
}

/// The name of the node shape of a class: the class name with `Shape` added. A design that names another
/// class or enum with the same name is refused before this is written.
pub(super) fn shape_name(class: &str) -> String {
    format!("{class}Shape")
}

impl Turtle<'_> {
    fn prefixes(&mut self) {
        self.out
            .push_str(&format!("@prefix : <{}> .\n", self.namespace));
        for (prefix, iri) in [("sh", SH), ("xsd", XSD)] {
            self.out.push_str(&format!("@prefix {prefix}: <{iri}> .\n"));
        }
        self.out.push('\n');
    }

    fn node_shape(&mut self, class: &Class, schema: &Schema) {
        let mut notes = Vec::new();
        if flag(class.is_abstract.as_ref()) {
            notes.push(ABSTRACT_NOTE.to_string());
        }
        if let Some(note) = &class.deprecated {
            notes.push(format!("Deprecated: {}", note.value));
        }
        let mut statements: Vec<(&'static str, Vec<String>)> = vec![
            ("a", vec!["sh:NodeShape".to_string()]),
            (
                "sh:targetClass",
                vec![self.identity_term(
                    &class.name.value,
                    class.iri.as_ref().map(|iri| iri.value.as_str()),
                )],
            ),
        ];
        push_description(
            &mut statements,
            class.description.as_ref(),
            &notes.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        // The class's own properties come first, then those of its ancestors, each in its declared order.
        let mut owners = vec![class];
        owners.extend(ancestors(class, schema));
        let mut properties: Vec<String> = Vec::new();
        for owner in &owners {
            for attribute in &owner.attributes {
                properties.push(self.attribute_shape(&owner.name.value, attribute, schema));
            }
            for relation in &owner.relations {
                properties.push(self.relation_shape(&owner.name.value, relation, schema));
            }
        }
        if !properties.is_empty() {
            statements.push(("sh:property", properties));
        }
        let subject = self.term(&shape_name(&class.name.value));
        self.block(&subject, &statements);
    }

    /// The property shape of an attribute, as a blank node.
    fn attribute_shape(&self, owner: &str, attribute: &Attribute, schema: &Schema) -> String {
        let ty = attribute.ty.as_ref().map_or("", |ty| ty.value.as_str());
        let mut statements: Vec<(&'static str, Vec<String>)> = vec![(
            "sh:path",
            vec![self.identity_term(
                &format!("{owner}.{}", attribute.name.value),
                attribute.iri.as_ref().map(|iri| iri.value.as_str()),
            )],
        )];
        match schema
            .enums
            .iter()
            .find(|enum_def| enum_def.name.value == ty)
        {
            Some(enum_def) => {
                let members: Vec<String> = enum_def
                    .values
                    .iter()
                    .map(|value| {
                        self.individual_with_iri(
                            ty,
                            &value.name.value,
                            value.iri.as_ref().map(|iri| iri.value.as_str()),
                        )
                    })
                    .collect();
                statements.push(("sh:in", vec![format!("( {} )", members.join(" "))]));
            }
            None => statements.push(("sh:datatype", vec![xsd_type(ty).to_string()])),
        }
        push_counts(
            &mut statements,
            flag(attribute.required.as_ref()),
            flag(attribute.many.as_ref()),
        );
        if let Some(pattern) = &attribute.pattern {
            statements.push(("sh:pattern", vec![literal(&pattern.value)]));
        }
        if let Some(min) = &attribute.min {
            statements.push(("sh:minInclusive", vec![json_number(&min.value.text)]));
        }
        if let Some(max) = &attribute.max {
            statements.push(("sh:maxInclusive", vec![json_number(&max.value.text)]));
        }
        let mut notes = Vec::new();
        if flag(attribute.unique.as_ref()) {
            notes.push(UNIQUE_NOTE.to_string());
        }
        if let Some(note) = &attribute.deprecated {
            notes.push(format!("Deprecated: {}", note.value));
        }
        push_description(
            &mut statements,
            attribute.description.as_ref(),
            &notes.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        blank_node(&statements)
    }

    /// The property shape of a relation, as a blank node. The value must be an instance of the target.
    fn relation_shape(&self, owner: &str, relation: &Relation, schema: &Schema) -> String {
        let target = relation.to.as_ref().map_or("", |to| to.value.as_str());
        let target_iri = schema
            .classes
            .iter()
            .find(|class| class.name.value == target)
            .and_then(|class| class.iri.as_ref())
            .map(|iri| iri.value.as_str());
        let mut statements: Vec<(&'static str, Vec<String>)> = vec![
            (
                "sh:path",
                vec![self.identity_term(
                    &format!("{owner}.{}", relation.name.value),
                    relation.iri.as_ref().map(|iri| iri.value.as_str()),
                )],
            ),
            ("sh:class", vec![self.identity_term(target, target_iri)]),
        ];
        push_counts(
            &mut statements,
            flag(relation.required.as_ref()),
            flag(relation.many.as_ref()),
        );
        let mut notes = Vec::new();
        if let Some(note) = &relation.deprecated {
            notes.push(format!("Deprecated: {}", note.value));
        }
        push_description(
            &mut statements,
            relation.description.as_ref(),
            &notes.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        blank_node(&statements)
    }
}

/// The classes that a class inherits from, nearest parent first.
fn ancestors<'a>(class: &'a Class, schema: &'a Schema) -> Vec<&'a Class> {
    let mut found: Vec<&Class> = Vec::new();
    let mut current = class;
    // The checker refuses an inheritance cycle, so the walk ends at a class with no parent. The bound is
    // a second guard, so that a broken design cannot loop forever.
    while let Some(parent) = &current.is_a {
        if found.len() > schema.classes.len() {
            break;
        }
        let Some(next) = schema
            .classes
            .iter()
            .find(|candidate| candidate.name.value == parent.value)
        else {
            break;
        };
        found.push(next);
        current = next;
    }
    found
}

/// Adds `sh:minCount 1` for a required property and `sh:maxCount 1` for one that holds one value.
fn push_counts(statements: &mut Vec<(&'static str, Vec<String>)>, required: bool, many: bool) {
    if required {
        statements.push(("sh:minCount", vec!["1".to_string()]));
    }
    if !many {
        statements.push(("sh:maxCount", vec!["1".to_string()]));
    }
}

/// Adds the description statement, made of the description and the notes after it, when there is one.
fn push_description(
    statements: &mut Vec<(&'static str, Vec<String>)>,
    description: Option<&Text>,
    notes: &[&str],
) {
    if let Some(text) = with_notes(description.map(|text| text.value.as_str()), notes) {
        statements.push(("sh:description", vec![literal(&text)]));
    }
}

/// A blank node with its statements, written in Turtle as `[ ... ]` with one statement on each line.
fn blank_node(statements: &[(&str, Vec<String>)]) -> String {
    let lines: Vec<String> = statements
        .iter()
        .map(|(predicate, objects)| format!("{predicate} {}", objects.join(", ")))
        .collect();
    format!("[\n        {}\n    ]", lines.join(" ;\n        "))
}
