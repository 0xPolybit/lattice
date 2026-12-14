//! The Python export: dataclasses, following the mapping table in docs/04.
//!
//! An enum is a `str` and `Enum` subclass whose members are the design's values. A class is a dataclass
//! with keyword-only fields, so the order of the fields and their defaults never clash, and a child class
//! is a subclass of its parent, so it has the parent's fields. A scalar attribute is a typed field: `str`,
//! `int`, `Decimal`, `bool`, `date`, or `datetime`. An attribute whose type is an enum is typed with the
//! enum, and a relation is a string identifier of its target. A field that is not required is optional,
//! and a field that holds many values is a list. The description, and the notes on abstract classes and
//! unique attributes, are docstrings and comments.
//!
//! Dataclasses cannot state `pattern`, `min`, `max`, `unit`, `unique`, `inverse`, `synonyms`, or
//! `examples`, so they are not written. The output needs Python 3.10 or later, for `kw_only` and for the
//! `X | None` annotations.

use super::{flag, with_notes, ABSTRACT_NOTE, UNIQUE_NOTE};
use crate::schema::{Attribute, Class, Enum, Relation, Schema};

/// The Python keywords, which a name in the design cannot be.
pub(super) const KEYWORDS: [&str; 35] = [
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

/// The names that the generated module itself uses: the imports, and the builtins in its annotations. A
/// design name that is one of these would shadow it.
pub(super) const RESERVED: [&str; 11] = [
    "Decimal",
    "Enum",
    "annotations",
    "bool",
    "date",
    "datetime",
    "dataclass",
    "field",
    "int",
    "list",
    "str",
];

/// Writes the design as Python dataclasses, with a trailing line break. The names must already be checked.
pub fn write(schema: &Schema) -> String {
    let name = schema.name.as_ref().map_or("", |name| name.value.as_str());
    let version = schema
        .version
        .as_ref()
        .map_or("", |version| version.value.as_str());
    let uses = Uses::of(schema);
    let mut out = format!(
        "{}\n\nfrom __future__ import annotations\n\n",
        py_string(&format!(
            "Models for the {name} design, version {version}, written by lattice export python."
        ))
    );
    out.push_str(&imports(&uses));
    out.push_str("\n\n\n");
    let mut blocks: Vec<String> = Vec::new();
    for enum_def in &schema.enums {
        blocks.push(enum_block(enum_def));
    }
    for class in classes_parents_first(schema) {
        blocks.push(class_block(class));
    }
    out.push_str(&blocks.join("\n\n\n"));
    out.push('\n');
    out
}

/// Which imports the module needs, decided by the names it uses.
struct Uses {
    date: bool,
    datetime: bool,
    decimal: bool,
    field: bool,
    enums: bool,
}

impl Uses {
    fn of(schema: &Schema) -> Uses {
        let mut uses = Uses {
            date: false,
            datetime: false,
            decimal: false,
            field: false,
            enums: !schema.enums.is_empty(),
        };
        for class in &schema.classes {
            for attribute in &class.attributes {
                match attribute.ty.as_ref().map_or("", |ty| ty.value.as_str()) {
                    "date" => uses.date = true,
                    "datetime" => uses.datetime = true,
                    "decimal" => uses.decimal = true,
                    _ => {}
                }
                if !flag(attribute.required.as_ref()) && flag(attribute.many.as_ref()) {
                    uses.field = true;
                }
            }
            for relation in &class.relations {
                if !flag(relation.required.as_ref()) && flag(relation.many.as_ref()) {
                    uses.field = true;
                }
            }
        }
        uses
    }
}

fn imports(uses: &Uses) -> String {
    let mut lines = vec![if uses.field {
        "from dataclasses import dataclass, field".to_string()
    } else {
        "from dataclasses import dataclass".to_string()
    }];
    match (uses.date, uses.datetime) {
        (true, true) => lines.push("from datetime import date, datetime".to_string()),
        (true, false) => lines.push("from datetime import date".to_string()),
        (false, true) => lines.push("from datetime import datetime".to_string()),
        (false, false) => {}
    }
    if uses.decimal {
        lines.push("from decimal import Decimal".to_string());
    }
    if uses.enums {
        lines.push("from enum import Enum".to_string());
    }
    lines.join("\n")
}

/// An enum: a `str` and `Enum` subclass with one member for each value.
fn enum_block(enum_def: &Enum) -> String {
    let mut lines = vec![format!("class {}(str, Enum):", enum_def.name.value)];
    if let Some(description) = &enum_def.description {
        lines.push(format!("    {}", py_string(&description.value)));
        lines.push(String::new());
    }
    for value in &enum_def.values {
        let note = term_note(value.iri.as_ref(), value.deprecated.as_ref());
        let comment = note.map_or(String::new(), |note| format!("  # {note}"));
        lines.push(format!(
            "    {} = {}{comment}",
            value.name.value,
            py_string(&value.name.value)
        ));
    }
    lines.join("\n")
}

/// A class: a keyword-only dataclass, with its docstring and its own fields. A child class names its parent.
fn class_block(class: &Class) -> String {
    let base = class
        .is_a
        .as_ref()
        .map_or(String::new(), |parent| format!("({})", parent.value));
    let mut lines = vec!["@dataclass(kw_only=True)".to_string()];
    lines.push(format!("class {}{base}:", class.name.value));
    let mut notes = Vec::new();
    if flag(class.is_abstract.as_ref()) {
        notes.push(ABSTRACT_NOTE.to_string());
    }
    if let Some(note) = term_note(class.iri.as_ref(), class.deprecated.as_ref()) {
        notes.push(note);
    }
    let mut body: Vec<String> = Vec::new();
    if let Some(description) = with_notes(
        class.description.as_ref().map(|text| text.value.as_str()),
        &notes.iter().map(String::as_str).collect::<Vec<_>>(),
    ) {
        body.push(format!("    {}", py_string(&description)));
    }
    let mut fields: Vec<String> = Vec::new();
    for attribute in &class.attributes {
        fields.extend(attribute_lines(attribute));
    }
    for relation in &class.relations {
        fields.extend(relation_lines(relation));
    }
    if !body.is_empty() && !fields.is_empty() {
        body.push(String::new());
    }
    body.extend(fields);
    if body.is_empty() {
        body.push("    pass".to_string());
    }
    lines.extend(body);
    lines.join("\n")
}

/// The lines of an attribute's field: its comment, then the field itself.
fn attribute_lines(attribute: &Attribute) -> Vec<String> {
    let ty = attribute.ty.as_ref().map_or("", |ty| ty.value.as_str());
    let base = python_scalar(ty).unwrap_or(ty);
    let mut notes = Vec::new();
    if flag(attribute.unique.as_ref()) {
        notes.push(UNIQUE_NOTE.to_string());
    }
    if let Some(note) = term_note(attribute.iri.as_ref(), attribute.deprecated.as_ref()) {
        notes.push(note);
    }
    let mut lines = comment_lines(with_notes(
        attribute
            .description
            .as_ref()
            .map(|text| text.value.as_str()),
        &notes.iter().map(String::as_str).collect::<Vec<_>>(),
    ));
    lines.push(field_line(
        &attribute.name.value,
        base,
        flag(attribute.many.as_ref()),
        flag(attribute.required.as_ref()),
    ));
    lines
}

/// The lines of a relation's field. A relation holds the identifier of its target.
fn relation_lines(relation: &Relation) -> Vec<String> {
    let target = relation.to.as_ref().map_or("", |to| to.value.as_str());
    let description = relation.description.as_ref().map_or_else(
        || format!("The identifier of a {target} record."),
        |text| text.value.clone(),
    );
    let mut description = description;
    if let Some(note) = term_note(relation.iri.as_ref(), relation.deprecated.as_ref()) {
        description.push_str(&format!(" {note}"));
    }
    let mut lines = comment_lines(Some(description));
    lines.push(field_line(
        &relation.name.value,
        "str",
        flag(relation.many.as_ref()),
        flag(relation.required.as_ref()),
    ));
    lines
}

fn term_note(
    iri: Option<&crate::schema::Text>,
    deprecated: Option<&crate::schema::Text>,
) -> Option<String> {
    let mut notes = Vec::new();
    if let Some(iri) = iri {
        notes.push(format!("identity IRI: {}", iri.value));
    }
    if let Some(note) = deprecated {
        notes.push(format!("deprecated: {}", note.value));
    }
    (!notes.is_empty()).then(|| notes.join("; "))
}

/// One field: a required value has no default, an optional one is `None`, and a list of values is empty.
fn field_line(name: &str, base: &str, many: bool, required: bool) -> String {
    match (many, required) {
        (true, true) => format!("    {name}: list[{base}]"),
        (true, false) => format!("    {name}: list[{base}] = field(default_factory=list)"),
        (false, true) => format!("    {name}: {base}"),
        (false, false) => format!("    {name}: {base} | None = None"),
    }
}

/// Comment lines above a field. The text is kept on one line, because a comment cannot hold a line break.
fn comment_lines(text: Option<String>) -> Vec<String> {
    match text {
        Some(text) => {
            let one_line: String = text
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            vec![format!("    # {one_line}")]
        }
        None => Vec::new(),
    }
}

/// The Python type of a scalar of the design, or `None` when the name is not a scalar.
pub(super) fn python_scalar(ty: &str) -> Option<&'static str> {
    match ty {
        "string" => Some("str"),
        "integer" => Some("int"),
        "decimal" => Some("Decimal"),
        "boolean" => Some("bool"),
        "date" => Some("date"),
        "datetime" => Some("datetime"),
        _ => None,
    }
}

/// The classes in an order where each class comes after its parent, so that every base is defined before
/// the class that names it. Each class appears once.
fn classes_parents_first(schema: &Schema) -> Vec<&Class> {
    let mut done: Vec<&Class> = Vec::new();
    for class in &schema.classes {
        visit(class, schema, &mut done, 0);
    }
    done
}

fn visit<'a>(class: &'a Class, schema: &'a Schema, done: &mut Vec<&'a Class>, depth: usize) {
    if done.iter().any(|seen| seen.name.value == class.name.value) || depth > schema.classes.len() {
        return;
    }
    if let Some(parent) = &class.is_a {
        if let Some(next) = schema
            .classes
            .iter()
            .find(|candidate| candidate.name.value == parent.value)
        {
            visit(next, schema, done, depth + 1);
        }
    }
    done.push(class);
}

/// A Python string literal in double quotes. Quotes, backslashes, and control characters are escaped.
pub(super) fn py_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::py_string;

    #[test]
    fn strings_escape_quotes_backslashes_and_controls() {
        assert_eq!(py_string("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(py_string("back\\slash"), "\"back\\\\slash\"");
        assert_eq!(py_string("a\nb\tc\rd"), "\"a\\nb\\tc\\rd\"");
        assert_eq!(py_string("bell\u{7}"), "\"bell\\x07\"");
        assert_eq!(py_string("café"), "\"café\"");
    }
}
