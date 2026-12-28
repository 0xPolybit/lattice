//! The schema of a database as SQL, with what its rows show and its schema does not declare. SQLite
//! needs no types or foreign keys, and many databases leave them out. What is found is written as
//! statements that the SQL reader knows, each with a comment that says it was not declared, so a
//! person sees why it is proposed.

use std::path::Path;

use super::sql::{class_of, tables, Column, Table};
use super::tables::{ENUM_MAX_VALUES, ENUM_MIN_CELLS};
use crate::names;
use crate::records::{Database, RecordError};

/// Reads the tables, and never writes. No row is copied, but the few values of a column such as
/// `status` are.
pub(crate) fn schema_text(path: &Path) -> Result<String, RecordError> {
    let database = Database::open(path)?;
    let mut text = if database.is_postgres() {
        postgres_schema(&database)?
    } else {
        sqlite_schema(&database)?
    };
    let mut found = tables(&text);
    for table in &mut found {
        if table.primary.is_empty() {
            if let Some(key) = undeclared_key(&database, table)? {
                text.push_str(&format!(
                    "ALTER TABLE {} ADD PRIMARY KEY /* not declared: each row has its own value */ ({});\n",
                    source(table),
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
                text.push_str(&format!("ALTER TABLE {} {fact};\n", source(table)));
            }
        }
    }
    Ok(text)
}

fn sqlite_schema(database: &Database) -> Result<String, RecordError> {
    // Full-text search keeps its index in tables of its own, which are no data of the user.
    let declared = database.texts(
        "SELECT s.sql FROM sqlite_schema s JOIN pragma_table_list l ON l.name = s.name \
         WHERE s.type = 'table' AND l.schema = 'main' AND l.type = 'table' \
         AND s.name NOT LIKE 'sqlite!_%' ESCAPE '!' ORDER BY s.rowid",
    )?;
    Ok(declared
        .iter()
        .map(|row| format!("{};\n\n", row[0]))
        .collect())
}

/// PostgreSQL does not keep the statements that made its tables, so they are written again from what it
/// knows. Tables of extensions, partitions of another table, and those that this user may not read are
/// left out.
fn postgres_schema(database: &Database) -> Result<String, RecordError> {
    const TABLES: &str = "FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE c.relkind IN ('r', 'p', 'f') AND NOT c.relispartition \
         AND n.nspname <> 'information_schema' AND n.nspname !~ '^pg_' \
         AND has_schema_privilege(n.oid, 'USAGE') AND has_table_privilege(c.oid, 'SELECT') \
         AND NOT EXISTS (SELECT 1 FROM pg_depend d \
         WHERE d.classid = 'pg_class'::regclass AND d.objid = c.oid AND d.deptype = 'e')";
    let mut text = String::new();
    let enums = database.texts(&format!(
        "SELECT t.typname, string_agg(quote_literal(e.enumlabel), ', ' ORDER BY e.enumsortorder) \
         FROM pg_type t JOIN pg_enum e ON e.enumtypid = t.oid WHERE t.oid IN \
         (SELECT a.atttypid FROM pg_attribute a WHERE a.attrelid IN (SELECT c.oid {TABLES})) \
         GROUP BY t.oid, t.typname ORDER BY t.oid"
    ))?;
    for row in &enums {
        let (name, values) = (quoted(&row[0]), &row[1]);
        text.push_str(&format!("CREATE TYPE {name} AS ENUM ({values});\n\n"));
    }
    // The type below a domain is what its values are.
    let columns = database.texts(&format!(
        "SELECT a.attrelid, a.attname, format_type(COALESCE(NULLIF(t.typbasetype, 0), t.oid), \
         CASE WHEN t.typbasetype = 0 THEN a.atttypmod ELSE t.typtypmod END), a.attnotnull, \
         col_description(a.attrelid, a.attnum) FROM pg_attribute a JOIN pg_type t ON t.oid = a.atttypid \
         WHERE a.attnum > 0 AND NOT a.attisdropped AND a.attrelid IN (SELECT c.oid {TABLES}) \
         ORDER BY a.attrelid, a.attnum"
    ))?;
    let constraints = database.texts(&format!(
        "SELECT conrelid, pg_get_constraintdef(oid) FROM pg_constraint \
         WHERE contype IN ('p', 'u', 'f', 'c') AND conrelid IN (SELECT c.oid {TABLES}) ORDER BY oid"
    ))?;
    let found = database.texts(&format!(
        "SELECT c.oid, n.nspname, c.relname, pg_table_is_visible(c.oid), \
         obj_description(c.oid, 'pg_class') {TABLES} ORDER BY c.oid"
    ))?;
    for row in &found {
        let [oid, schema, name, visible, comment] = &row[..] else {
            continue;
        };
        let name = if visible == "t" {
            quoted(name)
        } else {
            format!("{}.{}", quoted(schema), quoted(name))
        };
        let own = columns.iter().filter(|column| column[0] == *oid);
        let mut items = Vec::new();
        let mut comments = String::new();
        if !comment.is_empty() {
            comments = format!("COMMENT ON TABLE {name} IS {};\n", literal(comment));
        }
        for column in own {
            let required = if column[3] == "t" { " NOT NULL" } else { "" };
            let own_name = quoted(&column[1]);
            items.push(format!("  {own_name} {}{required}", column[2]));
            if !column[4].is_empty() {
                comments.push_str(&format!(
                    "COMMENT ON COLUMN {name}.{own_name} IS {};\n",
                    literal(&column[4])
                ));
            }
        }
        let rules = constraints.iter().filter(|rule| rule[0] == *oid);
        items.extend(rules.map(|rule| format!("  {}", rule[1])));
        text.push_str(&format!(
            "CREATE TABLE {name} (\n{}\n);\n{comments}\n",
            items.join(",\n")
        ));
    }
    Ok(text)
}

/// The counts that a statement gives in its only row.
fn counts<const N: usize>(database: &Database, sql: &str) -> Result<[i64; N], RecordError> {
    let rows = database.texts(sql)?;
    let row = rows.first().map(Vec::as_slice).unwrap_or_default();
    Ok(std::array::from_fn(|at| {
        row.get(at)
            .and_then(|count| count.parse().ok())
            .unwrap_or(0)
    }))
}

/// A column in a form that can be compared with text, which PostgreSQL does not do for other types.
fn comparable(database: &Database, name: &str) -> String {
    if database.is_postgres() {
        format!("CAST({} AS TEXT)", quoted(name))
    } else {
        quoted(name)
    }
}

/// The `id` column, or `customer_id` in a table of customers, when it tells the rows apart.
fn undeclared_key(database: &Database, table: &Table) -> Result<Option<String>, RecordError> {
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
    let [rows, values] = counts(
        database,
        &format!(
            "SELECT COUNT(*), COUNT(DISTINCT NULLIF({}, '')) FROM {}",
            comparable(database, &column.name),
            source(table)
        ),
    )?;
    Ok((rows == values).then(|| column.name.clone()))
}

/// `customer_id` leads to the table of customers when its values are ids there.
fn undeclared_reference(
    database: &Database,
    table: &Table,
    column: &Column,
    tables: &[Table],
) -> Result<Option<String>, RecordError> {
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
    let [values, known] = counts(
        database,
        &format!(
            "SELECT COUNT(*), COUNT(CASE WHEN value IN (SELECT {} FROM {}) THEN 1 END) \
             FROM (SELECT DISTINCT {column} AS value FROM {} WHERE {column} <> '') AS found",
            comparable(database, key),
            source(target),
            source(table),
            column = comparable(database, &column.name)
        ),
    )?;
    if values > 0 && known == 0 {
        return Ok(None);
    }
    Ok(Some(format!(
        "ADD FOREIGN KEY /* not declared: {known} of its {values} different values are there */ ({}) REFERENCES {} ({})",
        quoted(&column.name),
        source(target),
        quoted(key)
    )))
}

/// What the values of a text column, or of one without a type, turn out to be: dates, times, numbers,
/// or a few words that repeat.
fn undeclared_type(
    database: &Database,
    table: &Table,
    column: &Column,
) -> Result<Option<String>, RecordError> {
    let is_text = ["char", "clob", "text"]
        .iter()
        .any(|word| column.ty.contains(word));
    if !is_text && !column.ty.is_empty() {
        return Ok(None);
    }
    let name = comparable(database, &column.name);
    let from = format!("FROM {} WHERE {name} <> ''", source(table));
    let sql = if database.is_postgres() {
        const DAY: &str = "[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])";
        format!(
            "SELECT COUNT(*), COUNT(CASE WHEN {name} ~ '^{DAY}$' THEN 1 END), \
             COUNT(CASE WHEN {name} ~ '^{DAY}[ T][0-9]{{2}}:[0-9]{{2}}:[0-9]{{2}}([.][0-9]+)?(Z|[+-][0-9]{{2}}:?[0-9]{{2}})?$' THEN 1 END) {from}"
        )
    } else {
        format!(
            "SELECT COUNT(*), COUNT(CASE WHEN date({name}) = {name} THEN 1 END), \
             COUNT(CASE WHEN {name} GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9][T ]*' \
             AND length({name}) >= 19 AND datetime({name}) IS NOT NULL THEN 1 END), \
             COUNT(CASE WHEN typeof({name}) = 'integer' THEN 1 END), \
             COUNT(CASE WHEN typeof({name}) IN ('integer', 'real') THEN 1 END) {from}"
        )
    };
    let [cells, dates, times, whole, numbers] = counts(database, &sql)?;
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
                    "ADD CHECK /* not declared: the only values in {cells} rows */ ({} IN ({}))",
                    quoted(&column.name),
                    values.join(", ")
                )
            }));
        }
    };
    Ok(Some(format!(
        "ALTER COLUMN {} TYPE /* not declared: true of every value */ {ty}",
        quoted(&column.name)
    )))
}

/// The values of a column that repeats a few, by the rule that a CSV column follows.
fn repeated_values(
    database: &Database,
    name: &str,
    from: &str,
    cells: i64,
) -> Result<Option<Vec<String>>, RecordError> {
    let rows = database.texts(&format!(
        "SELECT DISTINCT CAST({name} AS TEXT) {from} LIMIT {}",
        ENUM_MAX_VALUES + 1
    ))?;
    let cells = usize::try_from(cells).unwrap_or(usize::MAX);
    let mut values: Vec<String> = rows.into_iter().flatten().collect();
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

/// The table as SQL writes it, with its schema when it has one.
fn source(table: &Table) -> String {
    match table.full_name.strip_suffix(&format!(".{}", table.name)) {
        Some(schema) => format!("{}.{}", quoted(schema), quoted(&table.name)),
        None => quoted(&table.name),
    }
}

fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}
