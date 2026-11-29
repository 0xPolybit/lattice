//! The OWL export: Turtle, following the mapping table in docs/04.
//!
//! A class is an `owl:Class`. An enum is a class whose values are listed with `owl:oneOf`, and each
//! value is an individual. A scalar attribute is an `owl:DatatypeProperty` with an XSD range. A
//! relation, and an attribute whose type is an enum, is an `owl:ObjectProperty` whose range is the
//! target class. Each attribute and relation is a property of one class, named `Class.name`, so two
//! classes that each have a `name` attribute have two properties, and no property is shared by
//! accident. A property that holds one value (`many` false) is an `owl:FunctionalProperty`.
//!
//! OWL cannot state `required`, `pattern`, `min`, `max`, `unit`, `inverse`, or `examples`, so they are
//! not written here; SHACL and the checks carry the ones that matter for records. `unique` is written
//! as a note in the comment of its property, because OWL has no statement for it.

use super::{flag, with_notes, ABSTRACT_NOTE, UNIQUE_NOTE};
use crate::schema::{Attribute, Class, Enum, Relation, Schema, Text};

const OWL: &str = "http://www.w3.org/2002/07/owl#";
const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
const SKOS: &str = "http://www.w3.org/2004/02/skos/core#";
const XSD: &str = "http://www.w3.org/2001/XMLSchema#";

/// Writes the design as Turtle, with a trailing line break. The namespace must already be checked.
pub fn write(schema: &Schema) -> String {
    let namespace = schema.namespace.as_ref().map_or("", |ns| ns.value.as_str());
    let mut turtle = Turtle {
        namespace,
        out: String::new(),
    };
    turtle.header(schema);
    for enum_def in &schema.enums {
        turtle.enum_def(enum_def);
    }
    for class in &schema.classes {
        turtle.class(class, schema);
    }
    let mut text = turtle.out;
    while text.ends_with("\n\n") {
        text.pop();
    }
    text
}

/// The text being written, and the namespace that the names of the design are written in.
struct Turtle<'a> {
    namespace: &'a str,
    out: String,
}

impl Turtle<'_> {
    fn header(&mut self, schema: &Schema) {
        self.out
            .push_str(&format!("@prefix : <{}> .\n", self.namespace));
        for (prefix, iri) in [("owl", OWL), ("rdfs", RDFS), ("skos", SKOS), ("xsd", XSD)] {
            self.out.push_str(&format!("@prefix {prefix}: <{iri}> .\n"));
        }
        self.out.push('\n');
        // The ontology is named by its namespace exactly as written. Dropping the '#' or '/' at the end
        // would give `shop#` and `shop/` one ontology, so two vocabularies would claim one name.
        let ontology = self.namespace;
        let mut statements: Vec<(&'static str, Vec<String>)> =
            vec![("a", vec!["owl:Ontology".to_string()])];
        if let Some(version) = &schema.version {
            statements.push(("owl:versionInfo", vec![literal(&version.value)]));
        }
        if let Some(description) = &schema.description {
            statements.push(("rdfs:comment", vec![literal(&description.value)]));
        }
        self.block(&format!("<{ontology}>"), &statements);
    }

    fn enum_def(&mut self, enum_def: &Enum) {
        let class = self.term(&enum_def.name.value);
        let members: Vec<String> = enum_def
            .values
            .iter()
            .map(|value| self.individual(&enum_def.name.value, &value.value))
            .collect();
        let mut statements: Vec<(&'static str, Vec<String>)> =
            vec![("a", vec!["owl:Class".to_string()])];
        push_comment(&mut statements, enum_def.description.as_ref(), &[]);
        statements.push((
            "owl:equivalentClass",
            vec![format!(
                "[\n        a owl:Class ;\n        owl:oneOf ( {} )\n    ]",
                members.join(" ")
            )],
        ));
        self.block(&class, &statements);
        for member in &members {
            self.block(
                member,
                &[("a", vec!["owl:NamedIndividual".to_string(), class.clone()])],
            );
        }
    }

    fn class(&mut self, class: &Class, schema: &Schema) {
        let note: &[&str] = if flag(class.is_abstract.as_ref()) {
            &[ABSTRACT_NOTE]
        } else {
            &[]
        };
        let mut statements: Vec<(&'static str, Vec<String>)> =
            vec![("a", vec!["owl:Class".to_string()])];
        if let Some(parent) = &class.is_a {
            statements.push(("rdfs:subClassOf", vec![self.term(&parent.value)]));
        }
        push_comment(&mut statements, class.description.as_ref(), note);
        push_synonyms(&mut statements, &class.synonyms);
        let subject = self.term(&class.name.value);
        self.block(&subject, &statements);
        for attribute in &class.attributes {
            self.attribute(&class.name.value, attribute, schema);
        }
        for relation in &class.relations {
            self.relation(&class.name.value, relation);
        }
    }

    fn attribute(&mut self, class: &str, attribute: &Attribute, schema: &Schema) {
        let ty = attribute.ty.as_ref().map_or("", |ty| ty.value.as_str());
        let is_enum = schema
            .enums
            .iter()
            .any(|enum_def| enum_def.name.value == ty);
        let (kind, range) = if is_enum {
            ("owl:ObjectProperty", self.term(ty))
        } else {
            ("owl:DatatypeProperty", xsd_type(ty).to_string())
        };
        let note: &[&str] = if flag(attribute.unique.as_ref()) {
            &[UNIQUE_NOTE]
        } else {
            &[]
        };
        let mut statements: Vec<(&'static str, Vec<String>)> =
            vec![("a", types(kind, !flag(attribute.many.as_ref())))];
        statements.push(("rdfs:domain", vec![self.term(class)]));
        statements.push(("rdfs:range", vec![range]));
        push_comment(&mut statements, attribute.description.as_ref(), note);
        push_synonyms(&mut statements, &attribute.synonyms);
        let subject = self.term(&format!("{class}.{}", attribute.name.value));
        self.block(&subject, &statements);
    }

    fn relation(&mut self, class: &str, relation: &Relation) {
        let target = relation.to.as_ref().map_or("", |to| to.value.as_str());
        let mut statements: Vec<(&'static str, Vec<String>)> = vec![(
            "a",
            types("owl:ObjectProperty", !flag(relation.many.as_ref())),
        )];
        statements.push(("rdfs:domain", vec![self.term(class)]));
        statements.push(("rdfs:range", vec![self.term(target)]));
        push_comment(&mut statements, relation.description.as_ref(), &[]);
        let subject = self.term(&format!("{class}.{}", relation.name.value));
        self.block(&subject, &statements);
    }

    /// The term for a name of the design: a prefixed name when the name is simple, and a full address
    /// otherwise.
    fn term(&self, local: &str) -> String {
        if is_prefixed_name(local) {
            format!(":{local}")
        } else {
            format!("<{}{local}>", self.namespace)
        }
    }

    /// The term for one value of an enum. The value is percent-encoded, so any text names an individual.
    fn individual(&self, enum_name: &str, value: &str) -> String {
        self.term(&format!("{enum_name}.{}", percent_encode(value)))
    }

    /// Writes one subject with its statements. The first statement shares the subject's line, and each
    /// later statement is indented under it.
    fn block(&mut self, subject: &str, statements: &[(&str, Vec<String>)]) {
        self.out.push_str(subject);
        for (index, (predicate, objects)) in statements.iter().enumerate() {
            self.out.push_str(if index == 0 { " " } else { " ;\n    " });
            self.out.push_str(predicate);
            self.out.push(' ');
            self.out.push_str(&objects.join(", "));
        }
        self.out.push_str(" .\n\n");
    }
}

/// The types of a property: its kind, and the functional type when the property holds one value.
fn types(kind: &str, functional: bool) -> Vec<String> {
    let mut types = vec![kind.to_string()];
    if functional {
        types.push("owl:FunctionalProperty".to_string());
    }
    types
}

/// Adds the comment statement, made of the description and the notes after it, when there is one.
fn push_comment(
    statements: &mut Vec<(&'static str, Vec<String>)>,
    description: Option<&Text>,
    notes: &[&str],
) {
    if let Some(comment) = with_notes(description.map(|text| text.value.as_str()), notes) {
        statements.push(("rdfs:comment", vec![literal(&comment)]));
    }
}

/// Adds the synonyms as `skos:altLabel` statements, when there are any.
fn push_synonyms(statements: &mut Vec<(&'static str, Vec<String>)>, synonyms: &[Text]) {
    if !synonyms.is_empty() {
        statements.push((
            "skos:altLabel",
            synonyms
                .iter()
                .map(|synonym| literal(&synonym.value))
                .collect(),
        ));
    }
}

/// The XSD type for a scalar type of the design. Any other name is written as a plain string.
fn xsd_type(ty: &str) -> &'static str {
    match ty {
        "integer" => "xsd:integer",
        "decimal" => "xsd:decimal",
        "boolean" => "xsd:boolean",
        "date" => "xsd:date",
        "datetime" => "xsd:dateTime",
        _ => "xsd:string",
    }
}

/// A Turtle string literal. Quotes, backslashes, line breaks, tabs, and other control characters are
/// escaped, and other text is written as it is.
fn literal(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The text with every byte except letters, digits, and `-._~` written as a percent escape.
fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Whether a name can be written as a prefixed name, `:name`. It starts with a letter or an underscore,
/// holds letters, digits, underscores, hyphens, and dots, and does not end in a dot.
fn is_prefixed_name(name: &str) -> bool {
    let starts_well = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    starts_well
        && !name.ends_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

#[cfg(test)]
mod tests {
    use super::{is_prefixed_name, literal, percent_encode};

    #[test]
    fn literals_escape_what_turtle_needs() {
        assert_eq!(literal("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(literal("back\\slash"), "\"back\\\\slash\"");
        assert_eq!(literal("a\nb\tc\rd"), "\"a\\nb\\tc\\rd\"");
        assert_eq!(literal("bell\u{7}"), "\"bell\\u0007\"");
        assert_eq!(literal("café"), "\"café\"");
    }

    #[test]
    fn values_are_percent_encoded_except_plain_characters() {
        assert_eq!(percent_encode("pending"), "pending");
        assert_eq!(percent_encode("say \"hi\""), "say%20%22hi%22");
        assert_eq!(percent_encode("café"), "caf%C3%A9");
        assert_eq!(percent_encode("v1.0_~-"), "v1.0_~-");
    }

    #[test]
    fn only_simple_names_are_prefixed() {
        assert!(is_prefixed_name("Customer.name"));
        assert!(is_prefixed_name("_private"));
        assert!(!is_prefixed_name("1st"));
        assert!(!is_prefixed_name("-x"));
        assert!(!is_prefixed_name("end."));
        assert!(!is_prefixed_name("a b"));
    }
}
