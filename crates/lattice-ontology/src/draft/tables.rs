//! Proposals from CSV and JSON tables. A table is one document, so its structure is the evidence:
//! its file name gives the class, its columns or keys give the attributes, and a column named
//! `<class>_id` that matches another table's class becomes a relation.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::{add_evidence, line_at, Candidate, Document};
use crate::names;

struct Column {
    name: String,
    /// Text that appears verbatim in the document, so the evidence is grounded.
    quote: String,
    line: usize,
    values: Vec<String>,
}

struct Table {
    class: String,
    columns: Vec<Column>,
}

/// Whether the document is a table, so the text passes should not read its cells as prose.
pub(super) fn is_table(document: &Document) -> bool {
    read_table(document).is_some()
}

pub(super) fn collect_table_candidates(
    documents: &[Document],
    candidates: &mut BTreeMap<String, Candidate>,
) {
    let tables: Vec<(&Document, Table)> = documents
        .iter()
        .filter_map(|document| read_table(document).map(|table| (document, table)))
        .collect();
    let classes: BTreeSet<&str> = tables
        .iter()
        .map(|(_, table)| table.class.as_str())
        .collect();
    for (document, table) in &tables {
        let class = table.class.as_str();
        let first = &table.columns[0];
        add_evidence(
            candidates,
            table_candidate(
                Candidate::new(&format!("class:{class}"), "class", class, None, None, None),
                None,
            ),
            document,
            &first.quote,
            first.line,
        );
        for column in &table.columns {
            let base = column
                .name
                .strip_suffix("_id")
                .filter(|base| !base.is_empty());
            let (target, question) = match base.map(names::to_camel_case) {
                Some(reference) if reference != class && classes.contains(reference.as_str()) => {
                    (Some(reference), None)
                }
                Some(reference) if reference != class => {
                    // A near miss such as `custumer_id` is probably a typo: keep it, and ask.
                    match names::closest(&reference, classes.iter().copied())
                        .filter(|near| *near != class)
                    {
                        Some(near) => (
                            Some(near.to_string()),
                            Some(format!(
                                "Is {} on {class} a reference to {near}?",
                                column.name
                            )),
                        ),
                        None => (None, None),
                    }
                }
                _ => (None, None),
            };
            match (base, target) {
                (Some(name), Some(target)) => add_evidence(
                    candidates,
                    table_candidate(
                        Candidate::new(
                            &format!("relation:{class}:{name}:{target}"),
                            "relation",
                            name,
                            Some(class),
                            Some(&target),
                            None,
                        ),
                        question,
                    ),
                    document,
                    &column.quote,
                    column.line,
                ),
                _ => add_evidence(
                    candidates,
                    table_candidate(
                        Candidate::new(
                            &format!("attribute:{class}:{}", column.name),
                            "attribute",
                            &column.name,
                            Some(class),
                            None,
                            Some(infer_type(&column.values)),
                        ),
                        None,
                    ),
                    document,
                    &column.quote,
                    column.line,
                ),
            }
        }
    }
}

fn table_candidate(mut candidate: Candidate, question: Option<String>) -> Candidate {
    candidate.structural = true;
    candidate.question = question;
    candidate
}

fn read_table(document: &Document) -> Option<Table> {
    let path = Path::new(&document.source);
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    let class = class_for_stem(path.file_stem()?.to_str()?)?;
    let columns = match extension.as_str() {
        "csv" => csv_columns(document)?,
        "json" => json_columns(document, false)?,
        "jsonl" => json_columns(document, true)?,
        _ => return None,
    };
    // `id` is the record's own identity, so it is never an attribute or a relation.
    let columns: Vec<Column> = columns
        .into_iter()
        .filter(|column| !names::is_reserved(&column.name))
        .collect();
    (!columns.is_empty()).then_some(Table { class, columns })
}

/// `orders` becomes `Order`, and `customer_orders` becomes `CustomerOrder`.
fn class_for_stem(stem: &str) -> Option<String> {
    let singular = match stem.strip_suffix("ies") {
        Some(base) => format!("{base}y"),
        None if stem.ends_with('s') && !stem.ends_with("ss") => stem[..stem.len() - 1].to_string(),
        None => stem.to_string(),
    };
    let class = names::to_camel_case(&singular);
    names::is_camel_case(&class).then_some(class)
}

fn csv_columns(document: &Document) -> Option<Vec<Column>> {
    let header_line = document.text.lines().next()?;
    let mut reader = csv::Reader::from_reader(document.text.as_bytes());
    let headers = reader.headers().ok()?.clone();
    let rows: Vec<csv::StringRecord> = reader.records().collect::<Result<_, _>>().ok()?;
    Some(
        headers
            .iter()
            .enumerate()
            .filter_map(|(index, header)| {
                let name = names::to_snake_case(header.trim());
                names::is_snake_case(&name).then(|| Column {
                    name,
                    quote: header_line.to_string(),
                    line: 1,
                    values: rows
                        .iter()
                        .filter_map(|row| row.get(index))
                        .map(str::to_string)
                        .collect(),
                })
            })
            .collect(),
    )
}

/// The objects of a JSON array, or of a JSON Lines file (one object per line).
fn json_rows(document: &Document, lines: bool) -> Option<Vec<serde_json::Value>> {
    if lines {
        document
            .text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).ok())
            .collect()
    } else {
        let value: serde_json::Value = serde_json::from_str(&document.text).ok()?;
        value.as_array().cloned()
    }
}

/// Reads flat objects. The keys of the first object are the columns.
fn json_columns(document: &Document, lines: bool) -> Option<Vec<Column>> {
    let rows = json_rows(document, lines)?;
    let first = rows.first()?.as_object()?;
    Some(
        first
            .keys()
            .filter_map(|key| {
                let name = names::to_snake_case(key);
                if !names::is_snake_case(&name) {
                    return None;
                }
                let quote = format!("\"{key}\"");
                let position = document.text.find(&quote)?;
                Some(Column {
                    name,
                    line: line_at(&document.line_starts, position),
                    quote,
                    values: rows
                        .iter()
                        .filter_map(|row| row.get(key.as_str()))
                        .filter_map(json_text)
                        .collect(),
                })
            })
            .collect(),
    )
}

fn json_text(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Number(_) | serde_json::Value::Bool(_) => Some(value.to_string()),
        _ => None,
    }
}

/// The most specific type every non-empty value fits, falling back to string.
fn infer_type(values: &[String]) -> &'static str {
    let values: Vec<&str> = values
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .collect();
    if values.is_empty() {
        "string"
    } else if values.iter().all(|value| value.parse::<i64>().is_ok()) {
        "integer"
    } else if values.iter().all(|value| is_decimal(value)) {
        "decimal"
    } else if values
        .iter()
        .all(|value| value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("false"))
    {
        "boolean"
    } else if values.iter().all(|value| is_iso_date(value)) {
        "date"
    } else if values.iter().all(|value| {
        time::OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339).is_ok()
    }) {
        "datetime"
    } else {
        "string"
    }
}

/// Plain decimal notation only, so that `NaN` and `inf` stay strings.
fn is_decimal(value: &str) -> bool {
    value.parse::<f64>().is_ok()
        && value
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))
}

fn is_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn infers_the_most_specific_type() {
        assert_eq!(infer_type(&values(&["1", "22", ""])), "integer");
        assert_eq!(infer_type(&values(&["1.5", "2"])), "decimal");
        assert_eq!(infer_type(&values(&["NaN"])), "string");
        assert_eq!(infer_type(&values(&["true", "FALSE"])), "boolean");
        assert_eq!(infer_type(&values(&["2026-01-15"])), "date");
        assert_eq!(infer_type(&values(&["2026-01-15T10:00:00Z"])), "datetime");
        assert_eq!(infer_type(&values(&["2026-01-15", "soon"])), "string");
        assert_eq!(infer_type(&[]), "string");
    }

    #[test]
    fn class_names_come_from_file_stems() {
        assert_eq!(class_for_stem("orders").as_deref(), Some("Order"));
        assert_eq!(class_for_stem("categories").as_deref(), Some("Category"));
        assert_eq!(class_for_stem("address").as_deref(), Some("Address"));
        assert_eq!(
            class_for_stem("customer_orders").as_deref(),
            Some("CustomerOrder")
        );
    }
}
