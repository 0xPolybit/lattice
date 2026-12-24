//! The Markdown export: a document of the design for people to read.
//!
//! Unlike the other formats, Markdown can state every key of the design, so each one is written: the imports
//! and their ranges, the enum values, the description and synonyms and examples of a class, its extends and
//! abstract note, and for each attribute and relation its type, its requirement, its count, its constraints
//! (`pattern`, `min`, `max`, `unit`, `unique`, `synonyms`, `examples`), and its inverse. Names and patterns are
//! written as code, and every other text is escaped, so that it reads as text. Nothing is refused, because any
//! text can be a Markdown document.

use super::{flag, ABSTRACT_NOTE};
use crate::query::{class_review, enum_review, metric_info, Review};
use crate::schema::{Attribute, Class, Enum, Import, Metric, Relation, Schema, Text};

/// Writes the design as a Markdown document, with a trailing line break.
pub fn write(schema: &Schema) -> String {
    let name = schema.name.as_ref().map_or("", |name| name.value.as_str());
    let mut out = format!("# {}\n\n", escape(name));
    if let Some(description) = &schema.description {
        out.push_str(&format!("{}\n\n", escape(&description.value)));
    }
    let mut facts = Vec::new();
    if let Some(version) = &schema.version {
        facts.push(format!("Version {}.", code(&version.value)));
    }
    if let Some(namespace) = &schema.namespace {
        facts.push(format!("Namespace {}.", code(&namespace.value)));
    }
    if !facts.is_empty() {
        out.push_str(&format!("{}\n\n", facts.join(" ")));
    }
    if !schema.imports.is_empty() {
        out.push_str(&imports_section(&schema.imports));
    }
    if !schema.mappings.is_empty() {
        out.push_str(&mappings_section(&schema.mappings));
    }
    if !schema.enums.is_empty() {
        out.push_str("## Enums\n\n");
        for enum_def in &schema.enums {
            out.push_str(&enum_section(enum_def));
        }
    }
    out.push_str("## Classes\n\n");
    for class in &schema.classes {
        out.push_str(&class_section(class));
    }
    let mut text = out.trim_end().to_string();
    text.push('\n');
    text
}

/// The imports of the design. Local imports have a path; package imports name their ecosystem and
/// version constraint; the old package form has a version range.
fn imports_section(imports: &[Import]) -> String {
    let mut section = String::from("## Imports\n\n");
    for import in imports {
        if let Some(git) = &import.git {
            let rev = import.rev.as_ref().map_or("", |rev| rev.value.as_str());
            section.push_str(&format!(
                "- git ontology {} at {}, path {}.\n",
                code(&git.value),
                code(rev),
                code(&import.name.value)
            ));
            continue;
        }
        if let (Some(ecosystem), Some(version)) = (&import.ecosystem, &import.version) {
            section.push_str(&format!(
                "- package {} ({}), version {}.\n",
                code(&import.name.value),
                escape(&ecosystem.value),
                code(&version.value)
            ));
            continue;
        }
        match &import.range {
            Some(range) => section.push_str(&format!(
                "- {}, range {}.\n",
                code(&import.name.value),
                code(&range.value)
            )),
            None => section.push_str(&format!("- local ontology {}.\n", code(&import.name.value))),
        }
    }
    section.push('\n');
    section
}

fn enum_section(enum_def: &Enum) -> String {
    let mut section = format!("### {}\n\n", escape(&enum_def.name.value));
    if let Some(description) = &enum_def.description {
        section.push_str(&format!("{}\n\n", escape(&description.value)));
    }
    append_metadata(
        &mut section,
        enum_def.iri.as_ref(),
        enum_def.deprecated.as_ref(),
    );
    let owner = enum_def.owner.as_ref().map(|owner| owner.value.as_str());
    let review = review_sentences(owner, enum_review(enum_def));
    if !review.is_empty() {
        section.push_str(&format!("{}\n\n", review.join(" ")));
    }
    let values: Vec<String> = enum_def
        .values
        .iter()
        .map(|value| code(&value.name.value))
        .collect();
    section.push_str(&format!("Values: {}.\n\n", values.join(", ")));
    for value in &enum_def.values {
        if value.iri.is_some() || value.deprecated.is_some() {
            section.push_str(&format!(
                "- {}{}\n",
                code(&value.name.value),
                metadata(value.iri.as_ref(), value.deprecated.as_ref())
            ));
        }
    }
    if enum_def
        .values
        .iter()
        .any(|value| value.iri.is_some() || value.deprecated.is_some())
    {
        section.push('\n');
    }
    section
}

fn class_section(class: &Class) -> String {
    let mut section = format!("### {}\n\n", escape(&class.name.value));
    if let Some(description) = &class.description {
        section.push_str(&format!("{}\n\n", escape(&description.value)));
    }
    append_metadata(&mut section, class.iri.as_ref(), class.deprecated.as_ref());
    let mut bullets: Vec<String> = Vec::new();
    if let Some(parent) = &class.is_a {
        bullets.push(format!("Extends {}.", code(&parent.value)));
    }
    if flag(class.is_abstract.as_ref()) {
        bullets.push(escape(ABSTRACT_NOTE));
    }
    if !class.synonyms.is_empty() {
        bullets.push(format!("Also called {}.", texts(&class.synonyms)));
    }
    if !class.examples.is_empty() {
        bullets.push(format!("Examples: {}.", texts(&class.examples)));
    }
    let owner = class.owner.as_ref().map(|owner| owner.value.as_str());
    bullets.extend(review_sentences(owner, class_review(class)));
    for bullet in &bullets {
        section.push_str(&format!("- {bullet}\n"));
    }
    if !bullets.is_empty() {
        section.push('\n');
    }
    if !class.attributes.is_empty() {
        section.push_str(&attribute_table(&class.attributes));
    }
    if !class.relations.is_empty() {
        section.push_str(&relation_table(&class.relations));
    }
    if !class.metrics.is_empty() {
        section.push_str(&metric_table(&class.metrics));
    }
    section
}

fn review_sentences(owner: Option<&str>, review: Option<Review>) -> Vec<String> {
    let owner = owner.map(|owner| format!("Owner: {}.", escape(owner)));
    let review = review.map(|review| {
        let state = if review.current {
            "Reviewed"
        } else {
            "Changed since the review"
        };
        format!(
            "{state} by {} on {}.",
            escape(&review.by),
            escape(&review.date)
        )
    });
    owner.into_iter().chain(review).collect()
}

fn metric_table(metrics: &[Metric]) -> String {
    let mut table = String::from("| Metric | Total | Description |\n|---|---|---|\n");
    for metric in metrics {
        let info = metric_info(metric, "");
        let mut notes: Vec<String> = Vec::new();
        if let Some(description) = &metric.description {
            notes.push(escape(&description.value));
        }
        if !metric.synonyms.is_empty() {
            notes.push(format!("Also called {}.", texts(&metric.synonyms)));
        }
        if let Some(note) = &metric.deprecated {
            notes.push(format!("Deprecated: {}", escape(&note.value)));
        }
        notes.extend(review_sentences(
            info.owned_by.as_deref(),
            info.review.clone(),
        ));
        table.push_str(&format!(
            "| {} | {} | {} |\n",
            table_code(&metric.name.value),
            table_code(&info.definition()),
            notes.join(" "),
        ));
    }
    table.push('\n');
    table
}

fn attribute_table(attributes: &[Attribute]) -> String {
    let mut table = String::from(
        "| Attribute | Type | Required | Many | Constraints | Description |\n|---|---|---|---|---|---|\n",
    );
    for attribute in attributes {
        let ty = attribute.ty.as_ref().map_or("", |ty| ty.value.as_str());
        let description = attribute
            .description
            .as_ref()
            .map_or(String::new(), |text| escape(&text.value));
        table.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            table_code(&attribute.name.value),
            escape(ty),
            yes_no(flag(attribute.required.as_ref())),
            yes_no(flag(attribute.many.as_ref())),
            constraints(attribute),
            description,
        ));
    }
    table.push('\n');
    table
}

/// The constraints of an attribute, in the order the design lists them, separated by semicolons.
fn constraints(attribute: &Attribute) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(pattern) = &attribute.pattern {
        parts.push(format!("pattern {}", table_code(&pattern.value)));
    }
    if let Some(min) = &attribute.min {
        parts.push(format!("min {}", table_code(&min.value.text)));
    }
    if let Some(max) = &attribute.max {
        parts.push(format!("max {}", table_code(&max.value.text)));
    }
    if let Some(unit) = &attribute.unit {
        parts.push(format!("unit {}", escape(&unit.value)));
    }
    if flag(attribute.unique.as_ref()) {
        parts.push("unique".to_string());
    }
    if !attribute.synonyms.is_empty() {
        parts.push(format!("also called {}", texts(&attribute.synonyms)));
    }
    if !attribute.examples.is_empty() {
        parts.push(format!("examples {}", texts(&attribute.examples)));
    }
    if let Some(iri) = &attribute.iri {
        parts.push(format!("IRI {}", code(&iri.value)));
    }
    if let Some(note) = &attribute.deprecated {
        parts.push(format!("deprecated: {}", escape(&note.value)));
    }
    parts.join("; ")
}

fn relation_table(relations: &[Relation]) -> String {
    let mut table =
        String::from("| Relation | Target | Required | Many | Inverse | Description |\n|---|---|---|---|---|---|\n");
    for relation in relations {
        let target = relation.to.as_ref().map_or("", |to| to.value.as_str());
        let inverse = relation
            .inverse
            .as_ref()
            .map_or(String::new(), |inverse| table_code(&inverse.value));
        let mut description = relation
            .description
            .as_ref()
            .map_or(String::new(), |text| escape(&text.value));
        description.push_str(&metadata(
            relation.iri.as_ref(),
            relation.deprecated.as_ref(),
        ));
        table.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            table_code(&relation.name.value),
            escape(target),
            yes_no(flag(relation.required.as_ref())),
            yes_no(flag(relation.many.as_ref())),
            inverse,
            description,
        ));
    }
    table.push('\n');
    table
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}

fn mappings_section(mappings: &[crate::schema::Mapping]) -> String {
    let mut section = String::from("## Mappings\n\n");
    for mapping in mappings {
        section.push_str(&format!(
            "- {} **{}** {} — {}\n",
            code(&mapping.from.value),
            escape(&mapping.match_type.value),
            code(&mapping.to.value),
            escape(&mapping.evidence.value),
        ));
    }
    section.push('\n');
    section
}

fn append_metadata(section: &mut String, iri: Option<&Text>, deprecated: Option<&Text>) {
    let notes = metadata(iri, deprecated);
    if !notes.is_empty() {
        section.push_str(&format!("{notes}\n\n"));
    }
}

fn metadata(iri: Option<&Text>, deprecated: Option<&Text>) -> String {
    let mut parts = Vec::new();
    if let Some(iri) = iri {
        parts.push(format!("IRI {}", code(&iri.value)));
    }
    if let Some(note) = deprecated {
        parts.push(format!("Deprecated: {}", escape(&note.value)));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" ({})", parts.join("; "))
    }
}

/// Text that is read as a list of texts, each escaped and separated by commas.
fn texts(items: &[Text]) -> String {
    items
        .iter()
        .map(|item| escape(&item.value))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Text as prose or as a table cell. The characters that Markdown reads inside a line are escaped with a
/// backslash, which a reader shows without the backslash, and a line break becomes a space, so a cell stays
/// one line. The ends are trimmed, as a Markdown paragraph trims them, so the text cannot start an indented
/// code block. A `#` is escaped wherever it is, so that a name ending in ` #` keeps the `#` in its heading.
/// A line that starts with a list or numbered-item mark is escaped at its start.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\n' | '\r' => out.push(' '),
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '~' | '&' | '#' => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    escape_start(out.trim())
}

/// A line that starts with `-`, `+`, or `=`, or with digits and a `.` or `)`, would start a list, a numbered item,
/// or an underline, so its first mark is escaped.
fn escape_start(text: &str) -> String {
    let digits = text.chars().take_while(|c| c.is_ascii_digit()).count();
    let mut chars = text.chars();
    match chars.next() {
        Some(mark @ ('-' | '+' | '=')) => format!("\\{mark}{}", chars.as_str()),
        Some(first) if first.is_ascii_digit() => {
            let rest = &text[digits..];
            match rest.chars().next() {
                Some(mark @ ('.' | ')')) => {
                    format!("{}\\{mark}{}", &text[..digits], &rest[mark.len_utf8()..])
                }
                _ => text.to_string(),
            }
        }
        _ => text.to_string(),
    }
}

/// Text as a code span. A code span cannot be empty, so empty text is written as the words `(empty)`. The fence is
/// one backtick longer than the longest run of backticks in the text, so the text cannot end the span. A space pads
/// each side when the text starts or ends with a backtick, or when it starts and ends with a space and is not all
/// spaces, since a reader removes one space from each side of a span that has both.
fn code(text: &str) -> String {
    if text.is_empty() {
        return "(empty)".to_string();
    }
    let one_line: String = text
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    let mut longest = 0;
    let mut run = 0;
    for c in one_line.chars() {
        if c == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    let fence = "`".repeat(longest + 1);
    let all_spaces = one_line.chars().all(|c| c == ' ');
    let padded = one_line.starts_with('`')
        || one_line.ends_with('`')
        || (!all_spaces && one_line.starts_with(' ') && one_line.ends_with(' '));
    if padded {
        format!("{fence} {one_line} {fence}")
    } else {
        format!("{fence}{one_line}{fence}")
    }
}

/// Text as a code span in a table cell. A pipe ends a cell even inside a code span, so each pipe is escaped with a
/// backslash, which a table reader removes before it shows the code. Table readers differ on a backslash before a
/// pipe, so text that has one is written as escaped prose, which every reader shows the same way.
fn table_code(text: &str) -> String {
    if text.contains("\\|") {
        return escape(text);
    }
    code(text).replace('|', "\\|")
}

#[cfg(test)]
mod tests {
    use super::{code, escape, table_code};

    #[test]
    fn prose_escapes_markdown_marks_and_keeps_one_line() {
        assert_eq!(escape("a*b_c"), "a\\*b\\_c");
        assert_eq!(escape("x | y"), "x \\| y");
        assert_eq!(escape("two\nlines"), "two lines");
        assert_eq!(escape("café"), "café");
        assert_eq!(escape("A small shop."), "A small shop.");
        assert_eq!(escape("# not a heading"), "\\# not a heading");
        assert_eq!(escape("- not a list"), "\\- not a list");
        assert_eq!(escape("1. not a list"), "1\\. not a list");
        assert_eq!(escape("2024 was a year"), "2024 was a year");
        assert_eq!(escape("    not code"), "not code");
    }

    #[test]
    fn a_code_span_is_longer_than_any_backtick_run_inside_it() {
        assert_eq!(code("plain"), "`plain`");
        assert_eq!(code("a`b"), "``a`b``");
        assert_eq!(code("a``b"), "```a``b```");
        assert_eq!(code("`edge`"), "`` `edge` ``");
        assert_eq!(code(" a "), "`  a  `");
        assert_eq!(code(" a"), "` a`");
        assert_eq!(table_code("a|b"), "`a\\|b`");
    }

    #[test]
    fn empty_and_all_space_text_is_written_without_a_broken_span() {
        assert_eq!(code(""), "(empty)");
        assert_eq!(code(" "), "` `");
        assert_eq!(code("  "), "`  `");
    }

    #[test]
    fn a_backslash_before_a_pipe_is_written_as_escaped_prose_in_a_cell() {
        assert_eq!(table_code("a\\|b"), "a\\\\\\|b");
    }
}
