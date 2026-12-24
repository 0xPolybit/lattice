//! The canonical layout: how `lattice fmt` writes a design, and how it checks its own work.
//!
//! The layout is fixed. Keys follow the order in docs/schema.md, indentation is two spaces, and mappings
//! are written in block style. A list of text is written on one line when that line is at most
//! 80 characters wide, and otherwise one item per line. A text value is quoted only when it needs
//! quotes, or when YAML would read it as something other than text, such as null, a boolean, a
//! number, or a date. Comments are not kept yet, so a file with a comment is refused rather than
//! changed.

use std::sync::OnceLock;

use regex::Regex;

use crate::report::{load_bytes, load_text, parse_text, Report};
use crate::schema::{
    Attribute, Class, Enum, Metric, Number, Relation, Reviewed, Schema, Spanned, Text,
};
use crate::yaml;

/// The widest line that a list is written on, in flow style.
const LIST_LINE_WIDTH: usize = 80;

/// Why a file is not formatted.
#[derive(Debug)]
pub enum FormatError {
    /// The file has errors, so its layout is not written. The report lists them.
    Invalid(Report),
    /// The file has a comment, which the layout cannot keep yet. `line` is the first one.
    Comment { line: usize },
    /// The new layout did not read back as the same design. The file is not changed.
    NotSafe,
}

/// Formats the bytes of a file, and returns the canonical layout of the design in it.
pub fn format_bytes(bytes: &[u8]) -> Result<String, FormatError> {
    match std::str::from_utf8(bytes) {
        Ok(text) => format_text(text),
        Err(_) => Err(FormatError::Invalid(load_bytes(bytes).1)),
    }
}

/// Formats the text of a file. A file with errors or with a comment is refused. The new layout
/// must read back as the same design, or it is refused too.
pub fn format_text(text: &str) -> Result<String, FormatError> {
    let (schema, report) = load_text(text);
    let schema = match schema {
        Some(schema) if !report.has_errors() => schema,
        _ => return Err(FormatError::Invalid(report)),
    };
    format_authored_schema(text, &schema, false)
}

/// Formats the authored schema after a file-based loader has checked its imports.
///
/// The resulting text keeps the root file's import declarations and never writes imported terms into it.
pub(crate) fn format_authored_text(text: &str) -> Result<String, FormatError> {
    let (schema, report) = parse_text(text);
    let schema = match schema {
        Some(schema) if !report.has_errors() => schema,
        _ => return Err(FormatError::Invalid(report)),
    };
    format_authored_schema(text, &schema, true)
}

fn format_authored_schema(
    text: &str,
    schema: &Schema,
    parse_only: bool,
) -> Result<String, FormatError> {
    if let Some(line) = first_comment_line(text) {
        return Err(FormatError::Comment { line });
    }
    let layout = canonical_text(schema);
    // The layout must not contain a comment either, or the next run would refuse it.
    if first_comment_line(&layout).is_some() {
        return Err(FormatError::NotSafe);
    }
    let (again, again_report) = if parse_only {
        parse_text(&layout)
    } else {
        load_text(&layout)
    };
    match again {
        Some(again) if !again_report.has_errors() && fingerprint(&again) == fingerprint(schema) => {
            Ok(layout)
        }
        _ => Err(FormatError::NotSafe),
    }
}

/// The line of the first comment, counted from 1, or `None`. A `#` that starts a line, or that
/// follows a space, a tab, a carriage return, or a byte-order mark, counts as a comment, even
/// inside quotes. So the check can refuse a file that has no real comment, but it cannot miss a
/// real one.
pub fn first_comment_line(text: &str) -> Option<usize> {
    yaml::lines(text)
        .into_iter()
        .enumerate()
        .find_map(|(index, line)| {
            let mut before: Option<char> = None;
            for ch in line.chars() {
                if ch == '#' && matches!(before, None | Some(' ' | '\t' | '\r' | '\u{feff}')) {
                    return Some(index + 1);
                }
                before = Some(ch);
            }
            None
        })
}

/// Writes a design in the canonical layout. Every class and enum that `schema` holds is written, so
/// pass one file's own schema: the schema a file loader resolves from local imports would write the
/// imported terms into the file too.
pub fn canonical_text(schema: &Schema) -> String {
    let mut lines: Vec<String> = Vec::new();
    let top = [
        ("name", &schema.name),
        ("version", &schema.version),
        ("description", &schema.description),
        ("namespace", &schema.namespace),
    ];
    for (key, value) in top {
        if let Some(value) = value {
            lines.push(format!("{key}: {}", text_value(&value.value)));
        }
    }
    if !schema.imports.is_empty() {
        section_break(&mut lines);
        lines.push("imports:".to_string());
        for import in &schema.imports {
            if let Some(git) = &import.git {
                lines.push(format!("  - git: {}", text_value(&git.value)));
                if let Some(rev) = &import.rev {
                    lines.push(format!("    rev: {}", text_value(&rev.value)));
                }
                lines.push(format!("    path: {}", text_value(&import.name.value)));
                continue;
            }
            if let (Some(ecosystem), Some(version)) = (&import.ecosystem, &import.version) {
                lines.push(format!("  - package: {}", text_value(&import.name.value)));
                lines.push(format!("    ecosystem: {}", text_value(&ecosystem.value)));
                lines.push(format!("    version: {}", text_value(&version.value)));
                continue;
            }
            match &import.range {
                Some(range) => lines.push(format!(
                    "  {}: {}",
                    text_value(&import.name.value),
                    text_value(&range.value)
                )),
                None => lines.push(format!("  - path: {}", text_value(&import.name.value))),
            }
        }
    }
    if !schema.enums.is_empty() {
        section_break(&mut lines);
        lines.push("enums:".to_string());
        for (index, enum_def) in schema.enums.iter().enumerate() {
            if index > 0 {
                lines.push(String::new());
            }
            enum_lines(enum_def, &mut lines);
        }
    }
    if !schema.classes.is_empty() {
        section_break(&mut lines);
        lines.push("classes:".to_string());
        for (index, class) in schema.classes.iter().enumerate() {
            if index > 0 {
                lines.push(String::new());
            }
            class_lines(class, &mut lines);
        }
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

fn section_break(lines: &mut Vec<String>) {
    if !lines.is_empty() {
        lines.push(String::new());
    }
}

/// What a definition says, in a few characters that change when it does. Its owner and its last review
/// are left out, and a class leaves out its metrics, which are reviewed one by one.
pub fn class_digest(class: &Class) -> String {
    let mut lines = Vec::new();
    let said = Class {
        metrics: Vec::new(),
        owner: None,
        reviewed: None,
        ..class.clone()
    };
    class_lines(&said, &mut lines);
    digest(&lines)
}

/// The same for an enum.
pub fn enum_digest(enum_def: &Enum) -> String {
    let mut lines = Vec::new();
    let said = Enum {
        owner: None,
        reviewed: None,
        ..enum_def.clone()
    };
    enum_lines(&said, &mut lines);
    digest(&lines)
}

/// The same for a metric.
pub fn metric_digest(metric: &Metric) -> String {
    let mut lines = Vec::new();
    let said = Metric {
        owner: None,
        reviewed: None,
        ..metric.clone()
    };
    metric_lines(&said, &mut lines);
    digest(&lines)
}

fn digest(lines: &[String]) -> String {
    blake3::hash(lines.join("\n").as_bytes()).to_hex()[..12].to_string()
}

fn enum_lines(enum_def: &Enum, lines: &mut Vec<String>) {
    lines.push(format!("  {}:", text_value(&enum_def.name.value)));
    enum_values_lines(enum_def, lines);
    if let Some(description) = &enum_def.description {
        lines.push(format!(
            "    description: {}",
            text_value(&description.value)
        ));
    }
    term_metadata_lines(
        4,
        enum_def.iri.as_ref(),
        enum_def.deprecated.as_ref(),
        lines,
    );
    review_lines(
        4,
        enum_def.owner.as_ref(),
        enum_def.reviewed.as_ref(),
        lines,
    );
}

fn review_lines(
    indent: usize,
    owner: Option<&Text>,
    reviewed: Option<&Reviewed>,
    lines: &mut Vec<String>,
) {
    let pad = " ".repeat(indent);
    if let Some(owner) = owner {
        lines.push(format!("{pad}owner: {}", text_value(&owner.value)));
    }
    if let Some(review) = reviewed {
        lines.push(format!("{pad}reviewed:"));
        for (key, value) in [
            ("by", &review.by),
            ("date", &review.date),
            ("digest", &review.digest),
        ] {
            lines.push(format!("{pad}  {key}: {}", text_value(&value.value)));
        }
    }
}

fn class_lines(class: &Class, lines: &mut Vec<String>) {
    let empty = class.description.is_none()
        && class.synonyms.is_empty()
        && class.examples.is_empty()
        && class.is_a.is_none()
        && class.is_abstract.is_none()
        && class.iri.is_none()
        && class.deprecated.is_none()
        && class.attributes.is_empty()
        && class.relations.is_empty()
        && class.metrics.is_empty()
        && class.owner.is_none()
        && class.reviewed.is_none();
    if empty {
        // Written as an empty mapping. A bare `Name:` is read as null by other YAML readers.
        lines.push(format!("  {}: {{}}", text_value(&class.name.value)));
        return;
    }
    lines.push(format!("  {}:", text_value(&class.name.value)));
    if let Some(description) = &class.description {
        lines.push(format!(
            "    description: {}",
            text_value(&description.value)
        ));
    }
    list_line(4, "synonyms", &class.synonyms, lines);
    list_line(4, "examples", &class.examples, lines);
    term_metadata_lines(4, class.iri.as_ref(), class.deprecated.as_ref(), lines);
    review_lines(4, class.owner.as_ref(), class.reviewed.as_ref(), lines);
    if let Some(parent) = &class.is_a {
        lines.push(format!("    is_a: {}", text_value(&parent.value)));
    }
    flag_line(4, "abstract", class.is_abstract.as_ref(), lines);
    if !class.attributes.is_empty() {
        lines.push("    attributes:".to_string());
        for attribute in &class.attributes {
            attribute_lines(attribute, lines);
        }
    }
    if !class.relations.is_empty() {
        lines.push("    relations:".to_string());
        for relation in &class.relations {
            relation_lines(relation, lines);
        }
    }
    if !class.metrics.is_empty() {
        lines.push("    metrics:".to_string());
        for metric in &class.metrics {
            metric_lines(metric, lines);
        }
    }
}

fn attribute_lines(attribute: &Attribute, lines: &mut Vec<String>) {
    lines.push(format!("      {}:", text_value(&attribute.name.value)));
    if let Some(ty) = &attribute.ty {
        lines.push(format!("        type: {}", text_value(&ty.value)));
    }
    flag_line(8, "required", attribute.required.as_ref(), lines);
    flag_line(8, "unique", attribute.unique.as_ref(), lines);
    flag_line(8, "many", attribute.many.as_ref(), lines);
    if let Some(pattern) = &attribute.pattern {
        lines.push(format!("        pattern: {}", text_value(&pattern.value)));
    }
    if let Some(min) = &attribute.min {
        lines.push(format!("        min: {}", min.value.text));
    }
    if let Some(max) = &attribute.max {
        lines.push(format!("        max: {}", max.value.text));
    }
    if let Some(unit) = &attribute.unit {
        lines.push(format!("        unit: {}", text_value(&unit.value)));
    }
    if let Some(description) = &attribute.description {
        lines.push(format!(
            "        description: {}",
            text_value(&description.value)
        ));
    }
    list_line(8, "synonyms", &attribute.synonyms, lines);
    list_line(8, "examples", &attribute.examples, lines);
    term_metadata_lines(
        8,
        attribute.iri.as_ref(),
        attribute.deprecated.as_ref(),
        lines,
    );
}

fn relation_lines(relation: &Relation, lines: &mut Vec<String>) {
    lines.push(format!("      {}:", text_value(&relation.name.value)));
    if let Some(to) = &relation.to {
        lines.push(format!("        to: {}", text_value(&to.value)));
    }
    flag_line(8, "many", relation.many.as_ref(), lines);
    flag_line(8, "required", relation.required.as_ref(), lines);
    if let Some(inverse) = &relation.inverse {
        lines.push(format!("        inverse: {}", text_value(&inverse.value)));
    }
    if let Some(description) = &relation.description {
        lines.push(format!(
            "        description: {}",
            text_value(&description.value)
        ));
    }
    term_metadata_lines(
        8,
        relation.iri.as_ref(),
        relation.deprecated.as_ref(),
        lines,
    );
}

fn metric_lines(metric: &Metric, lines: &mut Vec<String>) {
    lines.push(format!("      {}:", text_value(&metric.name.value)));
    if let Some(total) = &metric.total {
        lines.push(format!("        total: {}", text_value(&total.value)));
    }
    list_line(8, "where", &metric.filters, lines);
    if let Some(description) = &metric.description {
        lines.push(format!(
            "        description: {}",
            text_value(&description.value)
        ));
    }
    list_line(8, "synonyms", &metric.synonyms, lines);
    term_metadata_lines(8, None, metric.deprecated.as_ref(), lines);
    review_lines(8, metric.owner.as_ref(), metric.reviewed.as_ref(), lines);
}

fn enum_values_lines(enum_def: &Enum, lines: &mut Vec<String>) {
    if enum_def
        .values
        .iter()
        .all(|value| value.iri.is_none() && value.deprecated.is_none())
    {
        let names: Vec<Text> = enum_def
            .values
            .iter()
            .map(|value| value.name.clone())
            .collect();
        list_line(4, "values", &names, lines);
        return;
    }
    lines.push("    values:".to_string());
    for value in &enum_def.values {
        lines.push(format!("      - name: {}", text_value(&value.name.value)));
        if let Some(iri) = &value.iri {
            lines.push(format!("        iri: {}", text_value(&iri.value)));
        }
        if let Some(note) = &value.deprecated {
            lines.push(format!("        deprecated: {}", text_value(&note.value)));
        }
    }
}

fn term_metadata_lines(
    indent: usize,
    iri: Option<&Text>,
    deprecated: Option<&Text>,
    lines: &mut Vec<String>,
) {
    if let Some(iri) = iri {
        lines.push(format!(
            "{}iri: {}",
            " ".repeat(indent),
            text_value(&iri.value)
        ));
    }
    if let Some(note) = deprecated {
        lines.push(format!(
            "{}deprecated: {}",
            " ".repeat(indent),
            text_value(&note.value)
        ));
    }
}

fn flag_line(indent: usize, key: &str, flag: Option<&Spanned<bool>>, lines: &mut Vec<String>) {
    if let Some(flag) = flag {
        lines.push(format!("{}{key}: {}", " ".repeat(indent), flag.value));
    }
}

/// A list of text. It is written on one line when that line fits in `LIST_LINE_WIDTH` characters,
/// and otherwise one item per line.
fn list_line(indent: usize, key: &str, items: &[Text], lines: &mut Vec<String>) {
    if items.is_empty() {
        return;
    }
    let pad = " ".repeat(indent);
    let values: Vec<String> = items.iter().map(|item| text_value(&item.value)).collect();
    let flow = format!("{pad}{key}: [{}]", values.join(", "));
    if flow.chars().count() <= LIST_LINE_WIDTH {
        lines.push(flow);
    } else {
        lines.push(format!("{pad}{key}:"));
        for value in &values {
            lines.push(format!("{pad}  - {value}"));
        }
    }
}

/// A text value, written plainly when YAML reads the same text back as text, and in double
/// quotes otherwise.
pub fn text_value(text: &str) -> String {
    static PLAIN: OnceLock<Regex> = OnceLock::new();
    let plain = PLAIN.get_or_init(|| {
        Regex::new(r"^[A-Za-z0-9_][A-Za-z0-9_ ./()+-]*$").expect("the pattern is valid")
    });
    if plain.is_match(text) && !text.ends_with(' ') && !reads_as_other_than_text(text) {
        text.to_string()
    } else {
        quoted(text)
    }
}

/// Text that YAML 1.1 or 1.2 reads as something other than text: null, a boolean, a number, an
/// infinity, or a date. Such a value is quoted, so that other YAML readers keep it as text.
fn reads_as_other_than_text(text: &str) -> bool {
    static OTHER: OnceLock<Regex> = OnceLock::new();
    let other = OTHER.get_or_init(|| {
        Regex::new(concat!(
            r"^(?i:null|true|false|yes|no|on|off|y|n)$|^~$",
            r"|^[+-]?(\.[0-9]+|[0-9][0-9_]*(\.[0-9_]*)?)([eE][+-]?[0-9]+)?$",
            r"|^0[xXoObB][0-9a-fA-F_]+$",
            r"|^[+-]?\.(?i:inf|nan)$",
            r"|^[0-9]{4}-[0-9]",
        ))
        .expect("the pattern is valid")
    });
    other.is_match(text)
}

/// The text in double quotes, with the characters that need escaping written as escapes.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            // A `#` after a space or a byte-order mark would look like a comment, so it is
            // written as an escape. The text it stands for is the same.
            '#' if out.ends_with(' ') || out.ends_with('\u{feff}') => out.push_str("\\x23"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\x{:02X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Describes every part of a design, except where each part was written. Two designs with the
/// same fingerprint have the same meaning, which is what `format_text` checks before it returns.
pub fn fingerprint(schema: &Schema) -> String {
    let mut out = String::new();
    out.push_str(&format!("name {:?}\n", text_of(&schema.name)));
    out.push_str(&format!("version {:?}\n", text_of(&schema.version)));
    out.push_str(&format!("description {:?}\n", text_of(&schema.description)));
    out.push_str(&format!("namespace {:?}\n", text_of(&schema.namespace)));
    for import in &schema.imports {
        out.push_str(&format!(
            "import {:?} range {:?} git {:?} rev {:?} ecosystem {:?} version {:?}\n",
            import.name.value,
            text_of(&import.range),
            text_of(&import.git),
            text_of(&import.rev),
            text_of(&import.ecosystem),
            text_of(&import.version)
        ));
    }
    for mapping in &schema.mappings {
        out.push_str(&format!(
            "mapping {:?} -> {:?} {:?} evidence {:?}\n",
            mapping.from.value, mapping.to.value, mapping.match_type.value, mapping.evidence.value,
        ));
    }
    for enum_def in &schema.enums {
        out.push_str(&format!(
            "enum {:?} iri {:?} deprecated {:?} values {:?} description {:?}\n",
            enum_def.name.value,
            text_of(&enum_def.iri),
            text_of(&enum_def.deprecated),
            enum_def
                .values
                .iter()
                .map(|value| (
                    value.name.value.as_str(),
                    text_of(&value.iri),
                    text_of(&value.deprecated),
                ))
                .collect::<Vec<_>>(),
            text_of(&enum_def.description),
        ));
        push_review(&mut out, &enum_def.owner, &enum_def.reviewed);
    }
    for class in &schema.classes {
        out.push_str(&format!(
            "class {:?} iri {:?} deprecated {:?} description {:?} synonyms {:?} examples {:?} is_a {:?} abstract {:?}\n",
            class.name.value,
            text_of(&class.iri),
            text_of(&class.deprecated),
            text_of(&class.description),
            texts_of(&class.synonyms),
            texts_of(&class.examples),
            text_of(&class.is_a),
            flag_of(class.is_abstract.as_ref()),
        ));
        push_review(&mut out, &class.owner, &class.reviewed);
        for attribute in &class.attributes {
            out.push_str(&format!(
                "attribute {:?} of {:?} iri {:?} deprecated {:?} type {:?} required {:?} unique {:?} many {:?} \
                 pattern {:?} min {:?} max {:?} unit {:?} description {:?} synonyms {:?} \
                 examples {:?}\n",
                attribute.name.value,
                class.name.value,
                text_of(&attribute.iri),
                text_of(&attribute.deprecated),
                text_of(&attribute.ty),
                flag_of(attribute.required.as_ref()),
                flag_of(attribute.unique.as_ref()),
                flag_of(attribute.many.as_ref()),
                text_of(&attribute.pattern),
                number_of(attribute.min.as_ref()),
                number_of(attribute.max.as_ref()),
                text_of(&attribute.unit),
                text_of(&attribute.description),
                texts_of(&attribute.synonyms),
                texts_of(&attribute.examples),
            ));
        }
        for relation in &class.relations {
            out.push_str(&format!(
                "relation {:?} of {:?} iri {:?} deprecated {:?} to {:?} many {:?} required {:?} inverse {:?} \
                 description {:?}\n",
                relation.name.value,
                class.name.value,
                text_of(&relation.iri),
                text_of(&relation.deprecated),
                text_of(&relation.to),
                flag_of(relation.many.as_ref()),
                flag_of(relation.required.as_ref()),
                text_of(&relation.inverse),
                text_of(&relation.description),
            ));
        }
        for metric in &class.metrics {
            out.push_str(&format!(
                "metric {:?} of {:?} deprecated {:?} total {:?} where {:?} description {:?} synonyms {:?}\n",
                metric.name.value,
                class.name.value,
                text_of(&metric.deprecated),
                text_of(&metric.total),
                texts_of(&metric.filters),
                text_of(&metric.description),
                texts_of(&metric.synonyms),
            ));
            push_review(&mut out, &metric.owner, &metric.reviewed);
        }
    }
    out
}

/// Writes nothing for a term with neither, which keeps older fingerprints as they were.
fn push_review(out: &mut String, owner: &Option<Text>, reviewed: &Option<Reviewed>) {
    if owner.is_some() || reviewed.is_some() {
        let review = reviewed
            .as_ref()
            .map(|r| (&r.by.value, &r.date.value, &r.digest.value));
        out.push_str(&format!("owner {:?} reviewed {review:?}\n", text_of(owner)));
    }
}

fn text_of(text: &Option<Text>) -> Option<&str> {
    text.as_ref().map(|t| t.value.as_str())
}

fn texts_of(items: &[Text]) -> Vec<&str> {
    items.iter().map(|t| t.value.as_str()).collect()
}

fn flag_of(flag: Option<&Spanned<bool>>) -> Option<bool> {
    flag.map(|f| f.value)
}

fn number_of(number: Option<&Spanned<Number>>) -> Option<&str> {
    number.map(|n| n.value.text.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_written_plainly_and_anything_else_is_quoted() {
        assert_eq!(text_value("shop"), "shop");
        assert_eq!(text_value("A small online shop."), "A small online shop.");
        assert_eq!(text_value("0.1.0"), "0.1.0");
        assert_eq!(text_value(""), "\"\"");
        assert_eq!(text_value("^[^@]+$"), "\"^[^@]+$\"");
        assert_eq!(
            text_value("https://example.org/shop#"),
            "\"https://example.org/shop#\""
        );
        assert_eq!(text_value("say \"hi\""), "\"say \\\"hi\\\"\"");
    }

    #[test]
    fn words_and_numbers_that_yaml_reads_as_other_things_are_quoted() {
        for text in [
            "null",
            "Null",
            "~",
            "true",
            "No",
            "y",
            "2026",
            "1.5",
            "1e3",
            "0x1F",
            "2026-11-28",
        ] {
            assert!(reads_as_other_than_text(text), "{text}");
            assert_eq!(text_value(text), format!("\"{text}\""), "{text}");
        }
        for text in ["shop", "0.1.0", "EUR", "Order"] {
            assert!(!reads_as_other_than_text(text), "{text}");
        }
    }

    #[test]
    fn a_hash_after_a_space_is_written_as_an_escape() {
        assert_eq!(quoted("a # b"), "\"a \\x23 b\"");
        assert_eq!(quoted("\u{feff}#"), "\"\u{feff}\\x23\"");
        assert_eq!(
            quoted("https://example.org/shop#"),
            "\"https://example.org/shop#\""
        );
    }

    #[test]
    fn comments_are_found_where_yaml_starts_them() {
        assert_eq!(first_comment_line("a: b # c\n"), Some(1));
        assert_eq!(first_comment_line("a: b\n  # c\n"), Some(2));
        assert_eq!(first_comment_line("a: b\r# c\r"), Some(2));
        assert_eq!(first_comment_line("a: b\t# c\n"), Some(1));
        assert_eq!(first_comment_line("\u{feff}# c\n"), Some(1));
        assert_eq!(first_comment_line("a#b: c\nns: https://x.org/y#\n"), None);
    }

    #[test]
    fn the_layout_is_fixed_whatever_order_the_file_uses() {
        let text = "classes:\n  Party:\n    attributes:\n      name: {required: true, type: string}\n    abstract: true\n  Customer:\n    is_a: Party\n    description: \"A buyer\"\nenums:\n  Colour:\n    values: [red, \"blue\"]\nname: \"shop\"\nversion: 0.1.0\n";
        let (schema, report) = load_text(text);
        assert!(!report.has_errors(), "{:#?}", report.diagnostics);
        let layout = canonical_text(&schema.expect("the file is read"));
        assert_eq!(
            layout,
            "name: shop\nversion: 0.1.0\n\nenums:\n  Colour:\n    values: [red, blue]\n\nclasses:\n  Party:\n    abstract: true\n    attributes:\n      name:\n        type: string\n        required: true\n\n  Customer:\n    description: A buyer\n    is_a: Party\n"
        );
        assert_eq!(format_text(&layout).expect("it formats"), layout);
    }
}
