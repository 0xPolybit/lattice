//! The `show` command's views of a design: the whole design, or one class with what it inherits.
//!
//! The text is plain, with no colour, so it can be pasted into a message or a review. Both views
//! are built from a schema that has passed the checks, so they never report problems.

use std::fmt;

use crate::names::closest;
use crate::query::{class_review, enum_review, metric_info, review_note};
use crate::schema::{Attribute, Class, Relation, Schema, Spanned, Table};

/// Why a class cannot be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShowError {
    /// No class has this name. `suggestion` is the closest class name, when it is a likely typo.
    UnknownClass {
        name: String,
        suggestion: Option<String>,
    },
}

impl ShowError {
    /// A hint that says what to do, when there is one.
    pub fn help(&self) -> Option<String> {
        match self {
            ShowError::UnknownClass {
                suggestion: Some(name),
                ..
            } => Some(format!("did you mean '{name}'?")),
            ShowError::UnknownClass {
                suggestion: None, ..
            } => None,
        }
    }
}

impl fmt::Display for ShowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShowError::UnknownClass { name, .. } => write!(f, "there is no class named '{name}'"),
        }
    }
}

impl std::error::Error for ShowError {}

/// The whole design: the name and version, the enums, and then each class in the order the file
/// lists them. A class shows only its own members, because its parent is shown as well.
pub fn overview(schema: &Schema) -> String {
    let mut blocks = vec![header(schema)];
    if !schema.enums.is_empty() {
        blocks.push(enums(schema));
    }
    blocks.extend(schema.classes.iter().map(class_block));
    blocks.join("\n")
}

/// One class, with the members it inherits. Each parent comes after the class, nearest first,
/// under a heading that names it. A parent with no members is left out.
pub fn class(schema: &Schema, name: &str) -> Result<String, ShowError> {
    let Some(target) = schema.classes.iter().find(|c| c.name.value == name) else {
        let suggestion =
            closest(name, schema.classes.iter().map(|c| c.name.value.as_str())).map(str::to_string);
        return Err(ShowError::UnknownClass {
            name: name.to_string(),
            suggestion,
        });
    };
    let mut out = class_block(target);
    for parent in ancestors(schema, target) {
        if parent.attributes.is_empty() && parent.relations.is_empty() && parent.metrics.is_empty()
        {
            continue;
        }
        out.push_str(&format!("  inherited from {}\n", parent.name.value));
        push_members(&mut out, parent, 4);
    }
    Ok(out)
}

/// The first lines of the file: the name and version, then the description.
fn header(schema: &Schema) -> String {
    let name = schema.name.as_ref().map_or("", |n| n.value.as_str());
    let mut out = match &schema.version {
        Some(version) => format!("{name} {}\n", version.value),
        None => format!("{name}\n"),
    };
    if let Some(description) = &schema.description {
        out.push_str(&format!("{}\n", description.value));
    }
    out
}

/// The enums and their values. Their descriptions are not shown.
fn enums(schema: &Schema) -> String {
    let width = widest(schema.enums.iter().map(|e| e.name.value.as_str()));
    let mut out = String::from("Enums\n");
    for e in &schema.enums {
        let values: Vec<&str> = e.values.iter().map(|v| v.name.value.as_str()).collect();
        let owner = e.owner.as_ref().map(|owner| owner.value.as_str());
        let note = review_note(owner, enum_review(e).as_ref());
        out.push_str(&format!(
            "  {:<width$}  {}{}\n",
            e.name.value,
            values.join(", "),
            in_brackets(note)
        ));
    }
    out
}

/// A class's heading, its description, and its own members.
fn class_block(class: &Class) -> String {
    let mut out = format!("{}\n", class_heading(class));
    if let Some(description) = &class.description {
        out.push_str(&format!("  {}\n", description.value));
    }
    let owner = class.owner.as_ref().map(|owner| owner.value.as_str());
    if let Some(note) = review_note(owner, class_review(class).as_ref()) {
        out.push_str(&format!("  {note}\n"));
    }
    if let Some(table) = &class.table {
        out.push_str(&format!("  {}\n", stored_in(table)));
    }
    push_members(&mut out, class, 2);
    out
}

/// Where the records are, as `stored in crm.customers: id is customer_id, name is full_name`. A column
/// that has the name of its attribute is not listed.
fn stored_in(table: &Table) -> String {
    let id = table.id.iter().map(|id| format!("id is {}", id.value));
    let columns = table.columns.iter();
    let columns = columns.map(|(name, column)| format!("{} is {}", name.value, column.value));
    let links = table.links.iter().map(|(name, links)| {
        let (table, from, to) = (&links.name.value, &links.from.value, &links.to.value);
        format!("{} is {table} from {from} to {to}", name.value)
    });
    let parts: Vec<_> = id.chain(columns).chain(links).collect();
    let separator = if parts.is_empty() { "" } else { ": " };
    format!(
        "stored in {}{separator}{}",
        table.name.value,
        parts.join(", ")
    )
}

/// The class's name, with what is worth knowing about it in brackets, such as
/// `Customer (child of Party)`.
fn class_heading(class: &Class) -> String {
    let mut notes = Vec::new();
    if is_set(class.is_abstract.as_ref()) {
        notes.push("abstract".to_string());
    }
    if let Some(parent) = &class.is_a {
        notes.push(format!("child of {}", parent.value));
    }
    if notes.is_empty() {
        class.name.value.clone()
    } else {
        format!("{} ({})", class.name.value, notes.join(", "))
    }
}

/// Writes the attributes, the relations, and then the metrics of one class. The headings are indented by
/// `indent` spaces, and the items under them by two more.
fn push_members(out: &mut String, class: &Class, indent: usize) {
    let (attributes, relations) = (&class.attributes, &class.relations);
    let heading = " ".repeat(indent);
    let item = " ".repeat(indent + 2);
    if !attributes.is_empty() {
        out.push_str(&format!("{heading}attributes\n"));
        let name_width = widest(attributes.iter().map(|a| a.name.value.as_str()));
        let type_width = widest(attributes.iter().map(type_name));
        for a in attributes {
            let line = format!(
                "{item}{:<name_width$}  {:<type_width$}  {}",
                a.name.value,
                type_name(a),
                flags(a)
            );
            out.push_str(line.trim_end());
            out.push('\n');
        }
    }
    if !relations.is_empty() {
        out.push_str(&format!("{heading}relations\n"));
        let name_width = widest(relations.iter().map(|r| r.name.value.as_str()));
        let target_width = widest(relations.iter().map(target_name));
        for r in relations {
            let line = format!(
                "{item}{:<name_width$}  -> {:<target_width$}  {}",
                r.name.value,
                target_name(r),
                meaning(r)
            );
            out.push_str(line.trim_end());
            out.push('\n');
        }
    }
    if !class.metrics.is_empty() {
        out.push_str(&format!("{heading}metrics\n"));
        let name_width = widest(class.metrics.iter().map(|m| m.name.value.as_str()));
        for m in &class.metrics {
            let info = metric_info(m, "");
            let note = review_note(info.owned_by.as_deref(), info.review.as_ref());
            out.push_str(&format!(
                "{item}{:<name_width$}  {}{}\n",
                info.name,
                info.definition(),
                in_brackets(note)
            ));
        }
    }
}

fn in_brackets(note: Option<String>) -> String {
    note.map_or_else(String::new, |note| format!("  ({note})"))
}

/// The width of the longest text, counted in characters, so that the columns line up.
fn widest<'a>(texts: impl Iterator<Item = &'a str>) -> usize {
    texts.map(|t| t.chars().count()).max().unwrap_or(0)
}

fn type_name(attribute: &Attribute) -> &str {
    attribute.ty.as_ref().map_or("", |t| t.value.as_str())
}

fn target_name(relation: &Relation) -> &str {
    relation.to.as_ref().map_or("", |t| t.value.as_str())
}

/// The rules on an attribute, in words, in a fixed order, such as `required, min 0, unit EUR`.
fn flags(attribute: &Attribute) -> String {
    let mut words = Vec::new();
    if is_set(attribute.required.as_ref()) {
        words.push("required".to_string());
    }
    if is_set(attribute.unique.as_ref()) {
        words.push("unique".to_string());
    }
    if is_set(attribute.many.as_ref()) {
        words.push("many".to_string());
    }
    if let Some(pattern) = &attribute.pattern {
        words.push(format!("pattern \"{}\"", pattern.value));
    }
    if let Some(min) = &attribute.min {
        words.push(format!("min {}", min.value.text));
    }
    if let Some(max) = &attribute.max {
        words.push(format!("max {}", max.value.text));
    }
    if let Some(unit) = &attribute.unit {
        words.push(format!("unit {}", unit.value));
    }
    words.join(", ")
}

/// How many targets a relation allows, in the words used by docs/schema.md.
fn meaning(relation: &Relation) -> String {
    let words = match (
        is_set(relation.many.as_ref()),
        is_set(relation.required.as_ref()),
    ) {
        (false, true) => "exactly one",
        (false, false) => "zero or one",
        (true, false) => "zero or more",
        (true, true) => "one or more",
    };
    match &relation.inverse {
        Some(inverse) => format!("{words}, inverse {}", inverse.value),
        None => words.to_string(),
    }
}

/// Whether a flag is written as true. A missing flag counts as false.
pub(crate) fn is_set(flag: Option<&Spanned<bool>>) -> bool {
    flag.is_some_and(|f| f.value)
}

/// The parents of a class, nearest first. The walk stops at a parent that is not in the file,
/// or that repeats, so it always ends, even on a file with an inheritance cycle.
pub(crate) fn ancestors<'a>(schema: &'a Schema, class: &'a Class) -> Vec<&'a Class> {
    let mut found: Vec<&'a Class> = Vec::new();
    let mut current: &'a Class = class;
    while let Some(parent_name) = &current.is_a {
        let Some(parent) = schema
            .classes
            .iter()
            .find(|c| c.name.value == parent_name.value)
        else {
            break;
        };
        let repeats = parent.name.value == class.name.value
            || found.iter().any(|f| f.name.value == parent.name.value);
        if repeats {
            break;
        }
        found.push(parent);
        current = parent;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::load_text;

    /// Joins lines into one text, with a line break after each.
    fn lines(parts: &[&str]) -> String {
        let mut text = parts.join("\n");
        text.push('\n');
        text
    }

    /// Reads a design that must have no errors.
    fn design(text: &str) -> Schema {
        let (schema, report) = load_text(text);
        assert!(!report.has_errors(), "{:#?}", report.diagnostics);
        schema.expect("the file is read")
    }

    #[test]
    fn the_overview_lists_the_header_the_enums_and_the_classes_in_order() {
        let schema = design(&lines(&[
            "name: shop",
            "version: 0.1.0",
            "description: A small shop.",
            "enums:",
            "  Colour:",
            "    values: [red, blue]",
            "classes:",
            "  Product:",
            "    attributes:",
            "      colour: {type: Colour}",
            "  Shelf:",
            "    description: Where products go.",
        ]));
        assert_eq!(
            overview(&schema),
            lines(&[
                "shop 0.1.0",
                "A small shop.",
                "",
                "Enums",
                "  Colour  red, blue",
                "",
                "Product",
                "  attributes",
                "    colour  Colour",
                "",
                "Shelf",
                "  Where products go.",
            ])
        );
    }

    #[test]
    fn relations_say_how_many_targets_they_allow() {
        let schema = design(&lines(&[
            "name: demo",
            "version: 0.1.0",
            "classes:",
            "  Thing:",
            "    relations:",
            "      a: {to: Other}",
            "      b: {to: Other, required: true}",
            "      c: {to: Other, many: true}",
            "      d: {to: Other, many: true, required: true}",
            "      e: {to: Other, inverse: links}",
            "  Other:",
            "    description: Another thing.",
        ]));
        assert_eq!(
            class(&schema, "Thing").unwrap(),
            lines(&[
                "Thing",
                "  relations",
                "    a  -> Other  zero or one",
                "    b  -> Other  exactly one",
                "    c  -> Other  zero or more",
                "    d  -> Other  one or more",
                "    e  -> Other  zero or one, inverse links",
            ])
        );
    }

    #[test]
    fn a_class_shows_what_it_inherits_under_its_parent() {
        let schema = design(&lines(&[
            "name: demo",
            "version: 0.1.0",
            "classes:",
            "  Party:",
            "    description: A person or organisation.",
            "    abstract: true",
            "    attributes:",
            "      name: {type: string, required: true}",
            "  Customer:",
            "    is_a: Party",
            "    attributes:",
            "      email: {type: string, required: true, unique: true}",
        ]));
        assert_eq!(
            class(&schema, "Customer").unwrap(),
            lines(&[
                "Customer (child of Party)",
                "  attributes",
                "    email  string  required, unique",
                "  inherited from Party",
                "    attributes",
                "      name  string  required",
            ])
        );
        assert_eq!(
            class(&schema, "Party").unwrap(),
            lines(&[
                "Party (abstract)",
                "  A person or organisation.",
                "  attributes",
                "    name  string  required",
            ])
        );
    }

    #[test]
    fn attribute_rules_are_written_in_words() {
        let schema = design(&lines(&[
            "name: demo",
            "version: 0.1.0",
            "classes:",
            "  Product:",
            "    attributes:",
            "      price: {type: decimal, required: true, min: 0, max: 100.5, unit: EUR}",
            "      tags: {type: string, many: true}",
            "      code: {type: string, pattern: \"^[A-Z]{3}$\", unique: true}",
        ]));
        assert_eq!(
            class(&schema, "Product").unwrap(),
            lines(&[
                "Product",
                "  attributes",
                "    price  decimal  required, min 0, max 100.5, unit EUR",
                "    tags   string   many",
                "    code   string   unique, pattern \"^[A-Z]{3}$\"",
            ])
        );
    }

    #[test]
    fn an_unknown_class_gets_a_suggestion_only_for_a_likely_typo() {
        let schema = design(&lines(&[
            "name: demo",
            "version: 0.1.0",
            "classes:",
            "  Customer:",
            "    description: A buyer.",
        ]));
        let error = class(&schema, "Custmer").unwrap_err();
        assert_eq!(
            error,
            ShowError::UnknownClass {
                name: "Custmer".to_string(),
                suggestion: Some("Customer".to_string()),
            }
        );
        assert_eq!(error.help().as_deref(), Some("did you mean 'Customer'?"));

        let error = class(&schema, "Zebra").unwrap_err();
        assert_eq!(error.help(), None);
        assert_eq!(error.to_string(), "there is no class named 'Zebra'");
    }
}
