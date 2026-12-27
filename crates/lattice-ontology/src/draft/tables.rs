//! Proposals from CSV and JSON tables. A table is one document, so its structure is the evidence:
//! its file name gives the class, and its columns or keys give the attributes. A column becomes a
//! relation when it is named `<class>_id`, or when its values are the ids of another table. A text
//! column with a few repeated values also gets a proposed list of allowed values.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use regex::Regex;

use super::sql::{collect_sql_candidates, is_sql};
use super::{add_evidence, detail_id, line_at, Candidate, Document};
use crate::names;

/// A list of allowed values is proposed only from this many filled cells, and only when each value
/// is seen about three times or more, because a short sample says little about what is allowed.
pub(super) const ENUM_MIN_CELLS: usize = 10;
pub(super) const ENUM_MAX_VALUES: usize = 12;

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
    /// The values of the `id` column, or of `<class>_id` when there is no `id`.
    keys: BTreeSet<String>,
}

/// Whether the document is a table or a database schema, so nothing should read it as prose.
pub(super) fn is_table(document: &Document) -> bool {
    is_sql(document) || read_table(document).is_some()
}

pub(super) fn collect_table_candidates(
    documents: &[Document],
    candidates: &mut BTreeMap<String, Candidate>,
) {
    let tables: Vec<(&Document, Table)> = documents
        .iter()
        .filter_map(|document| read_table(document).map(|table| (document, table)))
        .collect();
    let mut keys: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (_, table) in &tables {
        keys.entry(&table.class)
            .or_default()
            .extend(table.keys.iter().map(String::as_str));
    }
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
            if let Some((target, question)) = reference(class, column, &keys) {
                let name = column.name.strip_suffix("_id").unwrap_or(&column.name);
                add_evidence(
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
                );
                continue;
            }
            add_evidence(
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
            );
        }
    }
    collect_allowed_values(&tables, candidates);
    collect_sql_candidates(documents, candidates);
}

/// The class a column refers to, and what to ask when that is not certain.
fn reference(
    class: &str,
    column: &Column,
    keys: &BTreeMap<&str, BTreeSet<&str>>,
) -> Option<(String, Option<String>)> {
    let values = distinct(&column.values);
    let name = &column.name;
    let base = name.strip_suffix("_id").filter(|base| !base.is_empty());
    let named = base.map(names::to_camel_case);
    // A table's own key, such as `customer_id` in customers.csv.
    if named.as_deref() == Some(class) {
        return None;
    }
    if let Some(named) = &named {
        if let Some(ids) = keys.get(named.as_str()) {
            let known = values.iter().filter(|value| ids.contains(*value)).count();
            return match known {
                _ if ids.is_empty() || values.is_empty() || known == values.len() => {
                    Some((named.clone(), None))
                }
                // The name fits but no value does, so linking the records would never work.
                0 => None,
                _ => Some((
                    named.clone(),
                    Some(format!(
                        "Is {name} on {class} a reference to {named}? Only {known} of its {} different values are {named} ids.",
                        values.len()
                    )),
                )),
            };
        }
        // A near miss such as `custumer_id` is probably a typo: keep it, and ask.
        if let Some(near) =
            names::closest(named, keys.keys().copied()).filter(|near| *near != class)
        {
            return Some((
                near.to_string(),
                Some(format!("Is {name} on {class} a reference to {near}?")),
            ));
        }
    }
    // The name says nothing, so the values must. Small whole numbers appear in every table, so they
    // count only in a column that says it holds an id.
    if values.len() < 2 || (base.is_none() && values.iter().all(|v| v.parse::<i64>().is_ok())) {
        return None;
    }
    let mut targets = keys.iter().filter(|(_, ids)| values.is_subset(ids));
    let target = targets.next()?.0;
    if targets.next().is_some() {
        return None;
    }
    Some((
        target.to_string(),
        Some(format!(
            "Is {name} on {class} a reference to {target}? All {} of its different values are {target} ids.",
            values.len()
        )),
    ))
}

fn distinct(values: &[String]) -> BTreeSet<&str> {
    values
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .collect()
}

/// Proposes a list of allowed values for a text column that repeats a few of them, with the first
/// place each value was seen. Tables of the same class are read together.
fn collect_allowed_values(
    tables: &[(&Document, Table)],
    candidates: &mut BTreeMap<String, Candidate>,
) {
    let mut columns: BTreeMap<(&str, &str), Vec<(&Document, &Column)>> = BTreeMap::new();
    for (document, table) in tables {
        for column in &table.columns {
            columns
                .entry((&table.class, &column.name))
                .or_default()
                .push((document, column));
        }
    }
    for ((class, name), found) in columns {
        let is_text = candidates
            .get(&format!("attribute:{class}:{name}"))
            .is_some_and(|attribute| attribute.ty.as_deref() == Some("string"));
        let cells = found
            .iter()
            .flat_map(|(_, column)| &column.values)
            .filter(|value| !value.trim().is_empty())
            .count();
        let values: BTreeSet<&str> = found
            .iter()
            .flat_map(|(_, column)| distinct(&column.values))
            .collect();
        if !is_text
            || cells < ENUM_MIN_CELLS
            || !(2..=ENUM_MAX_VALUES).contains(&values.len())
            || cells < 3 * values.len()
            || !values.iter().all(|value| names::is_snake_case(value))
        {
            continue;
        }
        let candidate = || {
            let mut candidate = table_candidate(
                Candidate::new(
                    &detail_id("values", class, Some(name)),
                    "values",
                    name,
                    Some(class),
                    None,
                    None,
                ),
                None,
            );
            candidate.values = values.iter().map(|value| value.to_string()).collect();
            candidate
        };
        for value in &values {
            let Some((document, start, quote)) = found.iter().find_map(|(document, column)| {
                find_cell(document, column, value).map(|(start, quote)| (*document, start, quote))
            }) else {
                continue;
            };
            let line = line_at(&document.line_starts, start);
            add_evidence(candidates, candidate(), document, &quote, line);
        }
    }
}

/// Where a value first stands in the text, as a cell or as the value of the column's JSON key.
fn find_cell(document: &Document, column: &Column, value: &str) -> Option<(usize, String)> {
    let value = regex::escape(value);
    let pattern = if document.source.to_ascii_lowercase().ends_with(".csv") {
        format!(r#"(?m)(?:^|[,"])[ \t]*({value})[ \t]*(?:[,"\r]|$)"#)
    } else {
        // The quote already holds the key's quotation marks.
        format!(
            r#"({}[ \t]*:[ \t]*"{value}")"#,
            regex::escape(&column.quote)
        )
    };
    let found = Regex::new(&pattern)
        .ok()?
        .captures(&document.text)?
        .get(1)?;
    Some((found.start(), found.as_str().to_string()))
}

pub(super) fn table_candidate(mut candidate: Candidate, question: Option<String>) -> Candidate {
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
    let own_key = format!("{}_id", names::to_snake_case(&class));
    let keys = columns
        .iter()
        .find(|column| column.name == "id")
        .or_else(|| columns.iter().find(|column| column.name == own_key))
        .map(|column| distinct(&column.values).into_iter().map(str::to_string))
        .into_iter()
        .flatten()
        .collect();
    // `id` is the record's own identity, so it is never an attribute or a relation.
    let columns: Vec<Column> = columns
        .into_iter()
        .filter(|column| !names::is_reserved(&column.name))
        .collect();
    (!columns.is_empty()).then_some(Table {
        class,
        columns,
        keys,
    })
}

/// `orders` becomes `Order`, and `customer_orders` becomes `CustomerOrder`.
pub(super) fn class_for_stem(stem: &str) -> Option<String> {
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
