//! The schema of a SQLite database as SQL, with what its rows show and its schema does not declare.
//! SQLite needs no types or foreign keys, so many databases leave them out. What is found is written
//! as statements that the SQL reader knows, each with a comment that says it was not declared, so a
//! person sees why it is proposed.

use std::path::Path;

use rusqlite::Connection;

use super::sql::{class_of, tables, Column, Table};
use super::tables::{ENUM_MAX_VALUES, ENUM_MIN_CELLS};
use crate::names;

/// Reads the tables, and never writes. No row is copied, but the few values of a column such as
/// `status` are.
pub(crate) fn schema_text(path: &Path) -> rusqlite::Result<String> {
    let (database, _) = crate::records::open_sqlite(path)?;
    // Full-text search keeps its index in tables of its own, which are no data of the user.
    let declared: Vec<String> = database
        .prepare(
            "SELECT s.sql FROM sqlite_schema s JOIN pragma_table_list l ON l.name = s.name \
             WHERE s.type = 'table' AND l.schema = 'main' AND l.type = 'table' \
             AND s.name NOT LIKE 'sqlite!_%' ESCAPE '!' ORDER BY s.rowid",
        )?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let mut text: String = declared.iter().map(|sql| format!("{sql};\n\n")).collect();
    let mut found = tables(&text);
    for table in &mut found {
        if table.primary.is_empty() {
            if let Some(key) = undeclared_key(&database, table)? {
                text.push_str(&format!(
                    "ALTER TABLE {} ADD PRIMARY KEY /* not declared: each row has its own value */ ({});\n",
                    quoted(&table.name),
                    quoted(&key)
                ));
                table.primary = vec![key];
            }
        }
    }
    for table in &found {
        for column in &table.columns {
            if column.target.is_some() || matches!(&table.primary[..], [key] if *key == column.name)
            {
                continue;
            }
            let fact = match undeclared_reference(&database, table, column, &found)? {
                Some(reference) => Some(reference),
                None if column.values.is_empty() => undeclared_type(&database, table, column)?,
                None => None,
            };
            if let Some(fact) = fact {
                text.push_str(&format!("ALTER TABLE {} {fact};\n", quoted(&table.name)));
            }
        }
    }
    Ok(text)
}

/// The `id` column, or `customer_id` in a table of customers, when it tells the rows apart.
fn undeclared_key(database: &Connection, table: &Table) -> rusqlite::Result<Option<String>> {
    let own = class_of(table).map(|class| format!("{}_id", names::to_snake_case(&class)));
    let named = |name: &str| {
        table
            .columns
            .iter()
            .find(|column| plain(&column.name) == name)
    };
    let Some(column) = named("id").or_else(|| named(own.as_deref()?)) else {
        return Ok(None);
    };
    let (rows, values): (i64, i64) = database.query_row(
        &format!(
            "SELECT COUNT(*), COUNT(DISTINCT NULLIF({}, '')) FROM {}",
            quoted(&column.name),
            quoted(&table.name)
        ),
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok((rows == values).then(|| column.name.clone()))
}

/// `customer_id` leads to the table of customers when its values are ids there.
fn undeclared_reference(
    database: &Connection,
    table: &Table,
    column: &Column,
    tables: &[Table],
) -> rusqlite::Result<Option<String>> {
    let name = plain(&column.name);
    let Some(base) = name.strip_suffix("_id") else {
        return Ok(None);
    };
    let class = names::to_camel_case(base);
    let mut others = tables.iter().filter(|other| other.name != table.name);
    let Some(target) = others.find(|other| class_of(other).as_ref() == Some(&class)) else {
        return Ok(None);
    };
    let [key] = &target.primary[..] else {
        return Ok(None);
    };
    let (values, known): (i64, i64) = database.query_row(
        &format!(
            "SELECT COUNT(*), COUNT(CASE WHEN value IN (SELECT {} FROM {}) THEN 1 END) \
             FROM (SELECT DISTINCT {column} AS value FROM {} WHERE {column} <> '')",
            quoted(key),
            quoted(&target.name),
            quoted(&table.name),
            column = quoted(&column.name)
        ),
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if values > 0 && known == 0 {
        return Ok(None);
    }
    Ok(Some(format!(
        "ADD FOREIGN KEY /* not declared: {known} of its {values} different values are there */ ({}) REFERENCES {} ({})",
        quoted(&column.name),
        quoted(&target.name),
        quoted(key)
    )))
}

/// What the values of a text column, or of one without a type, turn out to be: dates, times, numbers,
/// or a few words that repeat.
fn undeclared_type(
    database: &Connection,
    table: &Table,
    column: &Column,
) -> rusqlite::Result<Option<String>> {
    let is_text = ["char", "clob", "text"]
        .iter()
        .any(|word| column.ty.contains(word));
    if !is_text && !column.ty.is_empty() {
        return Ok(None);
    }
    let name = quoted(&column.name);
    let from = format!("FROM {} WHERE {name} <> ''", quoted(&table.name));
    let (cells, dates, times, whole, numbers): (i64, i64, i64, i64, i64) = database.query_row(
        &format!(
            "SELECT COUNT(*), COUNT(CASE WHEN date({name}) = {name} THEN 1 END), \
             COUNT(CASE WHEN {name} GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9][T ]*' \
             AND length({name}) >= 19 AND datetime({name}) IS NOT NULL THEN 1 END), \
             COUNT(CASE WHEN typeof({name}) = 'integer' THEN 1 END), \
             COUNT(CASE WHEN typeof({name}) IN ('integer', 'real') THEN 1 END) {from}"
        ),
        [],
        |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        },
    )?;
    let ty = match cells {
        0 => return Ok(None),
        _ if dates == cells => "date",
        _ if times == cells => "timestamp",
        _ if whole == cells => "integer",
        _ if numbers == cells => "real",
        _ => {
            let values = repeated_values(database, &name, &from, cells)?;
            return Ok(values.map(|values| {
                let values: Vec<_> = values.iter().map(|value| format!("'{value}'")).collect();
                format!(
                    "ADD CHECK /* not declared: the only values in {cells} rows */ ({name} IN ({}))",
                    values.join(", ")
                )
            }));
        }
    };
    Ok(Some(format!(
        "ALTER COLUMN {name} TYPE /* not declared: true of every value */ {ty}"
    )))
}

/// The values of a column that repeats a few, by the rule that a CSV column follows.
fn repeated_values(
    database: &Connection,
    name: &str,
    from: &str,
    cells: i64,
) -> rusqlite::Result<Option<Vec<String>>> {
    let values: Vec<String> = database
        .prepare(&format!(
            "SELECT DISTINCT CAST({name} AS TEXT) {from} LIMIT {}",
            ENUM_MAX_VALUES + 1
        ))?
        .query_map([], |row| {
            Ok(String::from_utf8_lossy(row.get_ref(0)?.as_bytes()?).into_owned())
        })?
        .collect::<Result<_, _>>()?;
    let cells = usize::try_from(cells).unwrap_or(usize::MAX);
    let mut values = values;
    values.sort();
    Ok((cells >= ENUM_MIN_CELLS
        && (2..=ENUM_MAX_VALUES).contains(&values.len())
        && cells >= 3 * values.len()
        && values.iter().all(|value| names::is_snake_case(value)))
    .then_some(values))
}

fn plain(name: &str) -> String {
    names::to_snake_case(&super::sql::lower(name))
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
