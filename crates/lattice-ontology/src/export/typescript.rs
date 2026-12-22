//! The TypeScript export: interfaces and union types, following the mapping table in docs/export.md.
//!
//! An enum is a union of its values as string literals. A class is an interface, and a child class extends
//! its parent. A scalar attribute is typed `string`, `number`, or `boolean`. A date or a datetime is a
//! `string`, as it is in JSON, and a decimal is a `number`. An attribute whose type is an enum is typed with
//! the enum, and a relation is a `string` identifier of its target. A field that is not required is
//! optional, and a field that holds many values is an array. A property name that is not an identifier is
//! quoted, so any name can be written. The description, and the notes on abstract classes and unique
//! attributes, are JSDoc comments.
//!
//! Types cannot state `pattern`, `min`, `max`, `unit`, `unique`, `inverse`, `synonyms`, or `examples`, so
//! they are not written.

use super::jsonschema::quote;
use super::{flag, is_identifier, term_note, with_notes, ABSTRACT_NOTE, UNIQUE_NOTE};
use crate::schema::{Attribute, Class, Enum, Relation, Schema};

/// The words that a class or an enum cannot be named. These are the reserved words of JavaScript, the names
/// that TypeScript predeclares as types, and the words that TypeScript reads as operators in a type position
/// (`keyof`, `readonly`, `unique`, and `infer`). `as` cannot name an enum, because it becomes a type alias.
/// Each entry was checked with the TypeScript 5.9 compiler under `--strict`, in an interface, a type alias,
/// and a field that uses the name as a type.
pub(super) const RESERVED: &[&str] = &[
    "as",
    "infer",
    "keyof",
    "readonly",
    "unique",
    "any",
    "await",
    "bigint",
    "boolean",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "never",
    "new",
    "null",
    "number",
    "object",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "string",
    "super",
    "switch",
    "symbol",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "undefined",
    "unknown",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

/// Writes the design as TypeScript types, with a trailing line break. The names must already be checked.
pub fn write(schema: &Schema) -> String {
    let name = schema.name.as_ref().map_or("", |name| name.value.as_str());
    let version = schema
        .version
        .as_ref()
        .map_or("", |version| version.value.as_str());
    let mut blocks: Vec<String> = vec![jsdoc(&format!(
        "Models for the {name} design, version {version}, written by lattice export typescript."
    ))];
    for enum_def in &schema.enums {
        blocks.push(enum_block(enum_def));
    }
    for class in &schema.classes {
        blocks.push(interface_block(class));
    }
    let mut out = blocks.join("\n\n");
    out.push('\n');
    out
}

/// An enum: a union of its values, one value on each line.
fn enum_block(enum_def: &Enum) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut notes = Vec::new();
    if let Some(note) = term_note(enum_def.iri.as_ref(), enum_def.deprecated.as_ref()) {
        notes.push(note);
    }
    if let Some(description) = with_notes(
        enum_def
            .description
            .as_ref()
            .map(|text| text.value.as_str()),
        &notes.iter().map(String::as_str).collect::<Vec<_>>(),
    ) {
        lines.push(jsdoc(&description));
    }
    lines.push(format!("export type {} =", enum_def.name.value));
    let last = enum_def.values.len().saturating_sub(1);
    for (index, value) in enum_def.values.iter().enumerate() {
        if let Some(note) = term_note(value.iri.as_ref(), value.deprecated.as_ref()) {
            lines.push(format!("  // {}", line_comment(&note)));
        }
        let end = if index == last { ";" } else { "" };
        lines.push(format!("  | {}{end}", quote(&value.name.value)));
    }
    lines.join("\n")
}

/// An interface: a class, with its JSDoc and its own fields. A child class extends its parent.
fn interface_block(class: &Class) -> String {
    let extends = class
        .is_a
        .as_ref()
        .map_or(String::new(), |parent| format!(" extends {}", parent.value));
    let mut notes = Vec::new();
    if flag(class.is_abstract.as_ref()) {
        notes.push(ABSTRACT_NOTE.to_string());
    }
    if let Some(note) = term_note(class.iri.as_ref(), class.deprecated.as_ref()) {
        notes.push(note);
    }
    let mut lines: Vec<String> = Vec::new();
    if let Some(description) = with_notes(
        class.description.as_ref().map(|text| text.value.as_str()),
        &notes.iter().map(String::as_str).collect::<Vec<_>>(),
    ) {
        lines.push(jsdoc(&description));
    }
    let mut fields: Vec<String> = Vec::new();
    for attribute in &class.attributes {
        fields.extend(attribute_lines(attribute));
    }
    for relation in &class.relations {
        fields.extend(relation_lines(relation));
    }
    let name = &class.name.value;
    if fields.is_empty() {
        lines.push(format!("export interface {name}{extends} {{}}"));
    } else {
        lines.push(format!("export interface {name}{extends} {{"));
        lines.extend(fields);
        lines.push("}".to_string());
    }
    lines.join("\n")
}

/// The lines of an attribute's field: its JSDoc, then the field itself.
fn attribute_lines(attribute: &Attribute) -> Vec<String> {
    let ty = attribute.ty.as_ref().map_or("", |ty| ty.value.as_str());
    let base = typescript_scalar(ty).unwrap_or(ty);
    let mut notes = Vec::new();
    if flag(attribute.unique.as_ref()) {
        notes.push(UNIQUE_NOTE.to_string());
    }
    if let Some(note) = term_note(attribute.iri.as_ref(), attribute.deprecated.as_ref()) {
        notes.push(note);
    }
    let mut lines = field_doc(with_notes(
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
    let mut description = relation.description.as_ref().map_or_else(
        || format!("The identifier of a {target} record."),
        |text| text.value.clone(),
    );
    if let Some(note) = term_note(relation.iri.as_ref(), relation.deprecated.as_ref()) {
        description.push_str(&format!(" {note}"));
    }
    let mut lines = field_doc(Some(description));
    lines.push(field_line(
        &relation.name.value,
        "string",
        flag(relation.many.as_ref()),
        flag(relation.required.as_ref()),
    ));
    lines
}

/// One field, indented under its interface. An optional field has a `?` after its name.
fn field_line(name: &str, base: &str, many: bool, required: bool) -> String {
    let ty = if many {
        format!("{base}[]")
    } else {
        base.to_string()
    };
    let mark = if required { "" } else { "?" };
    format!("  {}{mark}: {ty};", property_name(name))
}

/// A property name: as it is when it is an identifier, and quoted otherwise.
fn property_name(name: &str) -> String {
    if is_identifier(name) {
        name.to_string()
    } else {
        quote(name)
    }
}

/// The TypeScript type of a scalar of the design, or `None` when the name is not a scalar.
fn typescript_scalar(ty: &str) -> Option<&'static str> {
    match ty {
        "string" | "date" | "datetime" => Some("string"),
        "integer" | "decimal" => Some("number"),
        "boolean" => Some("boolean"),
        _ => None,
    }
}

/// A JSDoc comment on one line. A line break becomes a space, and a `*/` is escaped, so that the text cannot
/// end the comment early.
fn jsdoc(text: &str) -> String {
    let one_line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    format!("/** {} */", one_line.replace("*/", "*\\/"))
}

/// A one-line comment's text: a control character becomes a space, so the comment cannot run on.
fn line_comment(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// The JSDoc line above a field, indented under its interface, when there is a description or a note.
fn field_doc(text: Option<String>) -> Vec<String> {
    match text {
        Some(text) => vec![format!("  {}", jsdoc(&text))],
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{is_identifier, quote};

    #[test]
    fn identifiers_are_ascii_names_that_do_not_start_with_a_digit() {
        assert!(is_identifier("Order_item"));
        assert!(is_identifier("_private"));
        assert!(!is_identifier("1st"));
        assert!(!is_identifier("first-name"));
        assert!(!is_identifier(""));
        assert_eq!(quote("first-name"), "\"first-name\"");
    }
}
