//! Apache Ossie is a one-way projection to its semantic model, which describes tables: a class becomes a
//! dataset, a relation becomes a foreign key or a table of links, and a metric becomes SQL.
//!
//! Its version 0.3.0 is a draft, and the version in the file must be exactly the one a reader knows.

use std::collections::{HashMap, HashSet};

use super::is_identifier;
use crate::canon::text_value;
use crate::diagnostic::Diagnostic;
use crate::query::{class, AttributeInfo, ClassInfo, MetricInfo, RelationInfo};
use crate::records::{parse_filter, Operator};
use crate::schema::{LinkTable, Schema, Table, Text};

const VERSION: &str = "0.3.0.dev0";

/// Words that Ossie's SQL or a common database does not take as a plain name.
const SQL_WORDS: &str =
    "all analyse analyze and any array as asc between both by case cast check collate column \
    constraint create cross current current_date current_role current_time current_timestamp \
    current_user default deferrable delete desc distinct do drop else end except exists \
    extract false fetch for foreign from full grant group having ilike in initially inner \
    insert intersect into is join lateral leading left like limit natural not null offset on \
    only or order outer placing primary references returning right row rows select \
    session_user set some table then to trailing true try_cast union unique update user using \
    values when where window with";

fn is_sql_word(name: &str) -> bool {
    SQL_WORDS
        .split(' ')
        .any(|word| word.eq_ignore_ascii_case(name))
}

/// `Order` is a word of SQL, so its dataset is `Orders`.
fn dataset_name(class: &str) -> String {
    format!("{class}{}", if is_sql_word(class) { "s" } else { "" })
}

fn field_name(name: &str) -> String {
    format!("{name}{}", if is_sql_word(name) { "_" } else { "" })
}

/// A table or a column as SQL names it.
fn sql_name(name: &str) -> String {
    if is_identifier(name) && !is_sql_word(name) {
        name.to_string()
    } else {
        format!("\"{name}\"")
    }
}

/// `crm.customers`, with quotes where a part needs them.
fn source(table: &str) -> String {
    table.split('.').map(sql_name).collect::<Vec<_>>().join(".")
}

fn table<'a>(schema: &'a Schema, class: &str) -> Option<&'a Table> {
    let class = schema.classes.iter().find(|item| item.name.value == class);
    class?.table.as_ref()
}

/// The table, from column, and to column of a relation's links, which may be under its inverse.
fn link_table<'a>(
    schema: &'a Schema,
    info: &ClassInfo,
    relation: &RelationInfo,
) -> Option<(&'a str, &'a str, &'a str)> {
    let columns = |links: &'a LinkTable| {
        let LinkTable { name, from, to } = links;
        (name.value.as_str(), from.value.as_str(), to.value.as_str())
    };
    let own = table(schema, &info.name).and_then(|table| table.link_table(&relation.name));
    own.map(columns).or_else(|| {
        let inverse = relation.inverse.as_ref()?;
        let (name, from, to) = columns(table(schema, &relation.target)?.link_table(inverse)?);
        Some((name, to, from))
    })
}

/// A class with its inherited members, where its own come first and replace those of the same name.
fn resolved(schema: &Schema, name: &str) -> ClassInfo {
    let mut info = class(schema, name).expect("the class is in the schema");
    let mut seen = HashSet::new();
    info.attributes
        .retain(|item| seen.insert(item.name.clone()));
    seen.clear();
    info.relations.retain(|item| seen.insert(item.name.clone()));
    info.metrics.retain(|item| item.owner == name);
    info
}

/// Whether the links of a relation need a table of their own. A relation to one record is a column, and
/// links that the other class also declares are written once.
fn has_link_table(schema: &Schema, info: &ClassInfo, relation: &RelationInfo) -> bool {
    relation.many
        && !relation.inverse.as_ref().is_some_and(|inverse| {
            relation.owner == info.name
                && resolved(schema, &relation.target)
                    .relations
                    .iter()
                    .any(|other| {
                        other.name == *inverse
                            && other.target == info.name
                            && (!other.many
                                || (&relation.target, inverse) < (&info.name, &relation.name))
                    })
        })
}

/// The names that the file needs, each of which must be a plain SQL name and used once, whatever its case.
pub(super) fn name_problems(schema: &Schema, found: &mut Vec<Diagnostic>) {
    let mut problem = |at: &Text, message: String, help: &str| {
        found.push(Diagnostic::new("LAT-E020", at.pos, at.len, message).with_help(help));
    };
    let mut datasets = HashMap::new();
    let mut metrics = HashMap::new();
    for item in &schema.classes {
        let members = item.attributes.iter().map(|attribute| &attribute.name);
        let members = members.chain(item.relations.iter().map(|relation| &relation.name));
        let members = members.chain(item.metrics.iter().map(|metric| &metric.name));
        for name in std::iter::once(&item.name).chain(members) {
            if !is_identifier(&name.value) {
                problem(
                    name,
                    format!("the name '{}' cannot be used in Apache Ossie: a name must be letters, digits, and underscores", name.value),
                    "rename it, such as 'OrderItem' or 'order_item'",
                );
            }
        }
        let info = resolved(schema, &item.name.value);
        let mut names = vec![dataset_name(&info.name)];
        let linked = info.relations.iter();
        let linked = linked.filter(|relation| has_link_table(schema, &info, relation));
        names.extend(linked.map(|relation| format!("{}_{}", info.name, relation.name)));
        for name in names {
            if let Some(other) = datasets.insert(name.to_lowercase(), &item.name.value) {
                problem(
                    &item.name,
                    format!("'{}' and '{other}' both need a dataset named '{name}' in Apache Ossie, which ignores case", item.name.value),
                    "rename one of the classes",
                );
            }
        }
        let mut fields = HashSet::from(["id".to_string()]);
        let names = info.attributes.iter().map(|attribute| &attribute.name);
        for name in names.chain(info.relations.iter().map(|relation| &relation.name)) {
            if !fields.insert(field_name(name).to_lowercase()) {
                problem(
                    &item.name,
                    format!("'{}' has two fields named '{name}' in Apache Ossie, which ignores case and calls the identifier 'id'", item.name.value),
                    "rename one of the fields",
                );
            }
        }
        for metric in &item.metrics {
            let name = metric.name.value.to_lowercase();
            if let Some(other) = metrics.insert(name, &item.name.value) {
                problem(
                    &metric.name,
                    format!("the metric '{}' is also on '{other}', and Apache Ossie needs a different name for each metric", metric.name.value),
                    "rename one of them, such as 'order_revenue'",
                );
            }
        }
    }
}

/// Writes one checked schema as an Ossie semantic model.
pub fn write(schema: &Schema) -> String {
    let name = schema
        .name
        .as_ref()
        .map_or("ontology", |name| name.value.as_str());
    let mut out = format!("version: {VERSION}\nname: {}\n", text_value(name));
    let mut is_placed = true;
    line(
        &mut out,
        0,
        "description",
        schema.description.as_ref().map(|text| &text.value),
    );
    out.push_str("datasets:\n");
    let mut relationships = String::new();
    let mut metrics = String::new();
    let mut left_out = String::new();
    for item in &schema.classes {
        let info = resolved(schema, &item.name.value);
        let dataset = dataset_name(&info.name);
        let table = table(schema, &info.name);
        let column = |name: &str| table.map_or(name.to_string(), |t| t.column(name).to_string());
        let mut place = |table: Option<&str>, class: &str| {
            is_placed &= table.is_some();
            table.map_or_else(
                || format!("{}.public.{}", sql_name(name), sql_name(class)),
                source,
            )
        };
        let from = place(table.map(|table| table.name.value.as_str()), &info.name);
        start_dataset(&mut out, &dataset, &from, "id");
        let unique: Vec<_> = info
            .attributes
            .iter()
            .filter(|attribute| attribute.unique && !attribute.many)
            .collect();
        if !unique.is_empty() {
            out.push_str("    unique_keys:\n");
            for attribute in unique {
                out.push_str(&format!(
                    "      - [{}]\n",
                    text_value(&field_name(&attribute.name))
                ));
            }
        }
        line(&mut out, 4, "description", info.description.as_ref());
        ai_context(
            &mut out,
            4,
            &info.synonyms,
            deprecated(info.deprecated.as_ref()),
        );
        out.push_str("    fields:\n");
        let id = table.map_or("id", Table::id_column);
        start_field(&mut out, "id", id, "String");
        for attribute in &info.attributes {
            start_field(
                &mut out,
                &attribute.name,
                &column(&attribute.name),
                field_type(attribute),
            );
            line(&mut out, 8, "description", attribute.description.as_ref());
            ai_context(
                &mut out,
                8,
                &attribute.synonyms,
                instructions(schema, attribute),
            );
        }
        for relation in info.relations.iter().filter(|relation| !relation.many) {
            start_field(&mut out, &relation.name, &column(&relation.name), "String");
            line(&mut out, 8, "description", relation.description.as_ref());
            ai_context(&mut out, 8, &[], deprecated(relation.deprecated.as_ref()));
            relationship(
                &mut relationships,
                &format!("{}_{}", info.name, relation.name),
                (&dataset, &field_name(&relation.name)),
                &relation.target,
            );
        }
        for relation in &info.relations {
            if has_link_table(schema, &info, relation) {
                let links = format!("{}_{}", info.name, relation.name);
                let placed = link_table(schema, &info, relation);
                let from = place(placed.map(|(table, _, _)| table), &links);
                let (_, from_column, to_column) = placed.unwrap_or(("", "from_id", "to_id"));
                start_dataset(&mut out, &links, &from, "from_id, to_id");
                line(&mut out, 4, "description", relation.description.as_ref());
                ai_context(&mut out, 4, &[], deprecated(relation.deprecated.as_ref()));
                out.push_str("    fields:\n");
                for (field, column, target) in [
                    ("from_id", from_column, &info.name),
                    ("to_id", to_column, &relation.target),
                ] {
                    start_field(&mut out, field, column, "String");
                    relationship(
                        &mut relationships,
                        &format!("{links}_{}", field.trim_end_matches("_id")),
                        (&links, field),
                        target,
                    );
                }
            }
        }
        for metric in &info.metrics {
            match metric_sql(schema, &info, metric) {
                Some((sql, datatype)) => {
                    metrics.push_str(&format!(
                        "  - name: {}\n    expression:\n      sql: {}\n    datatype: {datatype}\n",
                        text_value(&metric.name),
                        text_value(&sql)
                    ));
                    line(&mut metrics, 4, "description", metric.description.as_ref());
                    ai_context(
                        &mut metrics,
                        4,
                        &metric.synonyms,
                        deprecated(metric.deprecated.as_ref()),
                    );
                }
                None => left_out.push_str(&format!(
                    "# Left out, because Ossie would work it out differently: {}.{} is {}\n",
                    info.name,
                    metric.name,
                    text_value(&metric.definition())
                )),
            }
        }
    }
    for (key, entries) in [("relationships", relationships), ("metrics", metrics)] {
        if !entries.is_empty() {
            out.push_str(&format!("{key}:\n{entries}"));
        }
    }
    let note = if is_placed {
        ""
    } else {
        "# Lattice does not know where all your data is. Name each table in tables.yaml, or change its source here.\n"
    };
    format!("{note}{out}{left_out}")
}

fn line(out: &mut String, indent: usize, key: &str, value: Option<&String>) {
    if let Some(value) = value {
        out.push_str(&format!(
            "{}{key}: {}\n",
            " ".repeat(indent),
            text_value(value)
        ));
    }
}

fn start_dataset(out: &mut String, dataset: &str, source: &str, key: &str) {
    out.push_str(&format!(
        "  - name: {}\n    source: {}\n    primary_key: [{key}]\n",
        text_value(dataset),
        text_value(source)
    ));
}

fn start_field(out: &mut String, name: &str, column: &str, datatype: &str) {
    out.push_str(&format!(
        "      - name: {}\n        expression:\n          sql: {}\n        datatype: {datatype}\n",
        text_value(&field_name(name)),
        text_value(&sql_name(column))
    ));
}

/// Many rows of the first dataset match one row of the class, by its identifier.
fn relationship(out: &mut String, name: &str, (from, column): (&str, &str), to: &str) {
    out.push_str(&format!(
        "  - name: {}\n    from: {}\n    to: {}\n    from_columns: [{}]\n    to_columns: [id]\n",
        text_value(name),
        text_value(from),
        text_value(&dataset_name(to)),
        text_value(column)
    ));
}

fn ai_context(out: &mut String, indent: usize, synonyms: &[String], instructions: Option<String>) {
    if synonyms.is_empty() && instructions.is_none() {
        return;
    }
    let pad = " ".repeat(indent);
    out.push_str(&format!("{pad}ai_context:\n"));
    line(out, indent + 2, "instructions", instructions.as_ref());
    if !synonyms.is_empty() {
        let synonyms: Vec<_> = synonyms.iter().map(|synonym| text_value(synonym)).collect();
        out.push_str(&format!("{pad}  synonyms: [{}]\n", synonyms.join(", ")));
    }
}

fn deprecated(note: Option<&String>) -> Option<String> {
    note.map(|note| format!("Deprecated: {note}"))
}

/// What Ossie has no key for and a reader of the numbers needs.
fn instructions(schema: &Schema, attribute: &AttributeInfo) -> Option<String> {
    let values = schema
        .enums
        .iter()
        .find(|item| item.name.value == attribute.ty)
        .map(|item| {
            let values: Vec<_> = item
                .values
                .iter()
                .map(|value| value.name.value.as_str())
                .collect();
            format!("One of: {}.", values.join(", "))
        });
    let unit = attribute.unit.as_ref().map(|unit| format!("In {unit}."));
    let notes: Vec<_> = [values, unit, deprecated(attribute.deprecated.as_ref())]
        .into_iter()
        .flatten()
        .collect();
    (!notes.is_empty()).then(|| notes.join(" "))
}

fn field_type(attribute: &AttributeInfo) -> &'static str {
    if attribute.many {
        return "Opaque";
    }
    match attribute.ty.as_str() {
        "integer" => "Integer",
        "decimal" => "Decimal",
        "boolean" => "Boolean",
        "date" => "Date",
        "datetime" => "DateTimeTz",
        _ => "String",
    }
}

/// A metric as SQL with the type of its result, or `None` when no SQL that every reader takes gives the
/// same number. SQL adds up each row of a table once, so a total of linked records is not the same.
fn metric_sql(
    schema: &Schema,
    info: &ClassInfo,
    metric: &MetricInfo,
) -> Option<(String, &'static str)> {
    let Some((top, bottom)) = metric.total.split_once('/') else {
        return total_sql(info, &metric.total, &metric.filters);
    };
    // The class as it is written has the metrics that it inherits too.
    let metrics = class(schema, &info.name).ok()?.metrics;
    let side = |part: &str| {
        let named = metrics.iter().find(|other| other.name == part.trim());
        let (total, mut filters) = named.map_or((part, Vec::new()), |other| {
            (other.total.as_str(), other.filters.clone())
        });
        filters.extend(metric.filters.iter().cloned());
        total_sql(info, total, &filters).map(|(sql, _)| sql)
    };
    Some((
        format!("{} / NULLIF({}, 0)", side(top)?, side(bottom)?),
        "Decimal",
    ))
}

/// One total of the records that match all the filters.
fn total_sql(info: &ClassInfo, total: &str, filters: &[String]) -> Option<(String, &'static str)> {
    let dataset = dataset_name(&info.name);
    let field = |name: &str| {
        info.attributes
            .iter()
            .find(|attribute| attribute.name == name && !attribute.many)
            .map(|attribute| {
                (
                    format!("{dataset}.{}", field_name(name)),
                    field_type(attribute),
                )
            })
    };
    let total = total.trim();
    let (mut sql, datatype) = if total == "count" {
        (format!("COUNT({dataset}.id)"), "Integer")
    } else {
        let (function, path) = total.split_once(':')?;
        let (column, datatype) = match path.split_once('*') {
            None => field(path.trim())?,
            Some((left, right)) => {
                let (left, left_type) = field(left.trim())?;
                let (right, right_type) = field(right.trim())?;
                let datatype = if left_type == right_type {
                    left_type
                } else {
                    "Decimal"
                };
                (format!("{left} * {right}"), datatype)
            }
        };
        match function {
            "average" => (format!("AVG({column})"), "Decimal"),
            "distinct" => (format!("COUNT(DISTINCT {column})"), "Integer"),
            _ => (
                format!("{}({column})", function.to_ascii_uppercase()),
                datatype,
            ),
        }
    };
    let conditions = filters
        .iter()
        .map(|filter| {
            let filter = parse_filter(filter).ok()?;
            let (column, datatype) = field(&filter.field)?;
            if filter.operator == Operator::Present {
                let not = if filter.negated { "" } else { "NOT " };
                return Some(format!("{column} IS {not}NULL"));
            }
            let mut values = Vec::new();
            for value in &filter.values {
                let text = format!("'{}'", value.replace('\'', "''"));
                values.push(match (datatype, filter.operator) {
                    ("String", Operator::Contains) => {
                        return Some(format!("CONTAINS({column}, {text})"))
                    }
                    ("String", Operator::Equal) => text,
                    ("Integer" | "Decimal" | "Boolean", _) => value.to_ascii_uppercase(),
                    ("Date", _) => format!("DATE {text}"),
                    // Databases sort text differently, and Ossie has no literal for a moment in time.
                    _ => return None,
                });
            }
            let value = values.join(", ");
            let one = values.len() == 1;
            let operator = match filter.operator {
                // SQL leaves out a row with no value, which is not one of the values either.
                Operator::Equal if filter.negated && one => {
                    return Some(format!("({column} <> {value} OR {column} IS NULL)"))
                }
                Operator::Equal if filter.negated => {
                    return Some(format!("({column} NOT IN ({value}) OR {column} IS NULL)"))
                }
                Operator::Equal if !one => return Some(format!("{column} IN ({value})")),
                Operator::Equal | Operator::Contains | Operator::Present => "=",
                Operator::Greater => ">",
                Operator::GreaterEqual => ">=",
                Operator::Less => "<",
                Operator::LessEqual => "<=",
            };
            Some(format!("{column} {operator} {value}"))
        })
        .collect::<Option<Vec<_>>>()?;
    if !conditions.is_empty() {
        sql.push_str(&format!(" FILTER (WHERE {})", conditions.join(" AND ")));
    }
    Some((sql, datatype))
}
