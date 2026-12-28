//! Queries on a SQLite database whose tables and columns are named in `tables.yaml`. A query becomes
//! SQL, so the database does the work, and the answer is the one that the same rows give as records.

use std::cell::{Cell as Counter, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Number as JsonNumber, Value};
use time::format_description::well_known::Rfc3339;
use time::UtcOffset;

use super::import::{open_sqlite, parse_attribute_cell, sqlite_datetime, sqlite_text, Cell};
use super::query::{
    attribute_named, is_same_or_subclass, parse_filter_value, prepare_query, sorted, Filter,
    PreparedQuery, Reach,
};
use super::totals::{Decimal, Function, GroupKey, Measure, Part, Plan, Side, Source};
use super::{
    parse_timestamp, FollowedRecord, Operator, QueryOptions, QueryRecord, RecordError,
    TotalsOptions, TotalsRow,
};
use crate::query::{AttributeInfo, ClassInfo, RelationInfo};
use crate::schema::{Schema, Table};

/// A SQLite database, opened read-only.
pub(crate) struct Database {
    connection: Connection,
    path: PathBuf,
    tables: Vec<String>,
    /// The columns of each table that was used, with their declared types.
    columns: RefCell<BTreeMap<String, Columns>>,
    /// The columns whose values were found to fit their attribute.
    checked: RefCell<BTreeSet<String>>,
    statements: RefCell<Vec<String>>,
    notes: RefCell<BTreeSet<String>>,
}

type Columns = Rc<Vec<(String, String)>>;

/// A class and where its records are.
#[derive(Clone)]
struct Stored<'a> {
    class: &'a str,
    info: Rc<ClassInfo>,
    table: &'a Table,
    /// The table as it is written in SQL.
    source: String,
    columns: Columns,
}

/// How the rows of one class lead to those of another.
enum Link {
    /// A column of the first with the id of the second.
    Column(String),
    /// A column of the second with the id of the first.
    Inverse(String),
    /// A table with both ids.
    Table {
        source: String,
        from: String,
        to: String,
    },
}

/// One way from a row to the end of a path.
#[derive(Clone)]
struct Way<'a> {
    /// `table AS name ON condition`, in order.
    joins: Vec<String>,
    end: Stored<'a>,
    alias: String,
    /// Whether it leads to one row at most.
    to_one: bool,
}

/// A value at the end of a way.
struct Reached {
    joins: Vec<String>,
    value: String,
    to_one: bool,
}

struct Loaded {
    id: String,
    /// What it is ordered by.
    keys: Vec<Option<Value>>,
    attrs: BTreeMap<String, Value>,
    relations: BTreeMap<String, BTreeSet<String>>,
}

/// Which rows of a class a query is about.
#[derive(Default)]
struct Rows {
    /// `WHERE`, and with a limit also what puts the rows in order.
    matching: String,
    /// The tables that hold what the rows are ordered by, when `matching` does not have them.
    joins: String,
    /// The values that the rows are ordered by, with their types.
    keys: Vec<(String, String)>,
    order: String,
    limited: bool,
}

/// The alias of the table that a statement starts from.
const START: &str = "t0";

impl Database {
    pub(crate) fn open(path: &Path) -> Result<Self, RecordError> {
        let cannot_read =
            |error| RecordError::io(0, format!("cannot read {}: {error}", path.display()));
        let (connection, tables) = open_sqlite(path).map_err(cannot_read)?;
        // Every statement of an answer reads the same state of the database.
        connection.execute_batch("BEGIN").map_err(cannot_read)?;
        Ok(Self {
            connection,
            path: path.to_path_buf(),
            tables,
            columns: RefCell::default(),
            checked: RefCell::default(),
            statements: RefCell::default(),
            notes: RefCell::default(),
        })
    }

    /// The SQL that was run since this was last asked.
    pub(crate) fn take_sql(&self) -> Vec<String> {
        self.statements.take()
    }

    /// What the answers since this was last asked leave out.
    pub(crate) fn take_notes(&self) -> Vec<String> {
        self.notes.take().into_iter().collect()
    }

    pub(crate) fn query_records(
        &self,
        schema: &Schema,
        class: &str,
        options: &QueryOptions,
    ) -> Result<Vec<QueryRecord>, RecordError> {
        let query = prepare_query(schema, class, options)?;
        let sql = Compiler::new(self, schema, &query)?;
        let mut found = Vec::new();
        let mut places = Vec::new();
        for stored in sql.stored(
            query
                .candidate_classes
                .iter()
                .map(|(name, _)| name.as_str()),
        )? {
            let Some(condition) = sql.matching(&stored, START, &query)? else {
                continue;
            };
            let rows = sql.select(&stored, &condition, &query)?;
            let mut followed = Vec::new();
            for name in &query.follow {
                let relation = stored.info.relations.iter().find(|item| item.name == *name);
                let targets = match relation {
                    Some(relation) => sql.follow(&stored, relation, &query, &rows)?,
                    None => HashMap::new(),
                };
                followed.push((name, targets));
            }
            for record in sql.load(&stored, &rows)? {
                let followed = followed
                    .iter()
                    .map(|(name, targets)| {
                        let ids = record.relations.get(*name).into_iter().flatten();
                        let records = ids.filter_map(|id| targets.get(id)).flatten().cloned();
                        ((*name).clone(), records.collect())
                    })
                    .collect();
                places.push(record.keys);
                found.push(QueryRecord {
                    class: stored.class.to_string(),
                    id: record.id,
                    attrs: record.attrs,
                    relations: lists(record.relations),
                    source: None,
                    valid_from: None,
                    valid_to: None,
                    updated_at: String::new(),
                    followed,
                });
            }
        }
        // Each class came in order, and together they are put in order again.
        let descending: Vec<_> = query.sort.iter().map(|key| key.descending).collect();
        let types: Vec<_> = query.sort.iter().map(|key| key.reach.ty()).collect();
        let found = sorted(
            places.into_iter().zip(found).collect(),
            &descending,
            |(keys, _)| {
                let keys = keys.iter().zip(&types);
                keys.map(|(value, ty)| Some((value.clone()?, ty.to_string())))
                    .collect()
            },
        );
        let found = found.into_iter().map(|(_, record)| record);
        Ok(found.take(query.limit.unwrap_or(usize::MAX)).collect())
    }

    pub(crate) fn query_totals(
        &self,
        schema: &Schema,
        class: &str,
        options: &QueryOptions,
        wanted: &TotalsOptions,
    ) -> Result<Vec<TotalsRow>, RecordError> {
        let plan = Plan::new(schema, class, options, wanted)?;
        Compiler::new(self, schema, &plan.query)?.totals(&plan)
    }

    /// Runs a statement that is shown with the answer.
    fn run<T>(
        &self,
        sql: String,
        read: impl FnMut(&rusqlite::Row<'_>) -> Result<T, RecordError>,
    ) -> Result<Vec<T>, RecordError> {
        let rows = self.rows(&sql, read);
        self.statements.borrow_mut().push(sql);
        rows
    }

    fn rows<T>(
        &self,
        sql: &str,
        mut read: impl FnMut(&rusqlite::Row<'_>) -> Result<T, RecordError>,
    ) -> Result<Vec<T>, RecordError> {
        let failed = |error| {
            invalid(format!(
                "the database cannot run this query: {error}\n{sql}"
            ))
        };
        let mut statement = self.connection.prepare(sql).map_err(failed)?;
        let mut rows = statement.query([]).map_err(failed)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next().map_err(failed)? {
            found.push(read(row)?);
        }
        Ok(found)
    }

    /// The table as SQL writes it, and its columns. SQLite ignores the case of a name.
    fn table(&self, name: &str) -> Result<(String, Columns), RecordError> {
        let plain = match name.split_once('.') {
            Some((part, rest)) if part.eq_ignore_ascii_case("main") => rest,
            _ => name,
        };
        let known = self
            .tables
            .iter()
            .find(|item| item.eq_ignore_ascii_case(plain));
        let Some(known) = known else {
            return Err(invalid(format!(
                "{} has no table '{name}', which tables.yaml names; it has: {}",
                self.path.display(),
                self.tables.join(", ")
            )));
        };
        let source = quoted(known);
        if let Some(columns) = self.columns.borrow().get(known) {
            return Ok((source, columns.clone()));
        }
        let sql = format!(
            // SQLite numbers the rows of most tables, which is an id for one that has no other.
            "SELECT name, type FROM pragma_table_xinfo({name}) WHERE hidden <> 1 \
             UNION ALL SELECT 'rowid', 'INTEGER' FROM pragma_table_list \
             WHERE schema = 'main' AND name = {name} AND type = 'table' AND wr = 0",
            name = text(known)
        );
        let columns = self.rows(&sql, |row| {
            let read = |index| {
                row.get::<_, String>(index)
                    .map_err(|error| invalid(error.to_string()))
            };
            Ok((read(0)?, read(1)?))
        })?;
        let columns = Rc::new(columns);
        self.columns
            .borrow_mut()
            .insert(known.clone(), columns.clone());
        Ok((source, columns))
    }
}

/// Writes the SQL of one query.
struct Compiler<'a> {
    database: &'a Database,
    schema: &'a Schema,
    aliases: Counter<usize>,
}

impl<'a> Compiler<'a> {
    fn new(
        database: &'a Database,
        schema: &'a Schema,
        query: &PreparedQuery,
    ) -> Result<Self, RecordError> {
        if query.as_of.is_some() {
            return Err(invalid(
                "a database has no history to read with --as-of; import its rows to keep one",
            ));
        }
        Ok(Self {
            database,
            schema,
            aliases: Counter::new(0),
        })
    }

    fn alias(&self) -> String {
        self.aliases.set(self.aliases.get() + 1);
        format!("t{}", self.aliases.get())
    }

    /// The tables of the classes. One that has no table has no records here.
    fn stored<'n>(
        &self,
        classes: impl Iterator<Item = &'n str>,
    ) -> Result<Vec<Stored<'a>>, RecordError> {
        let mut found: Vec<Stored<'a>> = Vec::new();
        let mut without = Vec::new();
        for name in classes {
            let class = self
                .schema
                .classes
                .iter()
                .find(|item| item.name.value == name);
            let class = class.expect("the class is in the schema");
            let Some(table) = &class.table else {
                without.push(name);
                continue;
            };
            let (source, columns) = self.database.table(&table.name.value)?;
            if let Some(other) = found.iter().find(|other| other.source == source) {
                return Err(invalid(format!(
                    "'{}' and '{name}' both name the table '{}' in tables.yaml, so its rows would be counted twice; give each class a table or view of its own",
                    other.class, table.name.value
                )));
            }
            let info =
                crate::query::class(self.schema, name).map_err(super::query::unknown_class)?;
            found.push(Stored {
                class: &class.name.value,
                info: Rc::new(info),
                table,
                source,
                columns,
            });
        }
        if found.is_empty() {
            return Err(invalid(format!(
                "'{}' has no table; name it in tables.yaml",
                without.first().copied().unwrap_or_default()
            )));
        }
        for name in without {
            self.note(format!(
                "'{name}' has no table in tables.yaml, so its own records are not in the answer"
            ));
        }
        Ok(found)
    }

    fn targets(&self, target: &str) -> Result<Vec<Stored<'a>>, RecordError> {
        let classes = self
            .schema
            .classes
            .iter()
            .map(|class| class.name.value.as_str());
        self.stored(classes.filter(|class| is_same_or_subclass(self.schema, class, target)))
    }

    fn note(&self, note: String) {
        self.database.notes.borrow_mut().insert(note);
    }

    /// The conditions of a query on the rows of one class, or `None` when no row can match.
    fn matching(
        &self,
        stored: &Stored<'a>,
        alias: &str,
        query: &PreparedQuery,
    ) -> Result<Option<Vec<String>>, RecordError> {
        let mut conditions = Vec::new();
        let mut found = Vec::new();
        for filter in &query.filters {
            let attribute = attribute_named(&stored.info.attributes, &filter.field);
            let condition = match attribute {
                Some(attribute) => self.condition(stored, alias, filter, attribute)?,
                None => None,
            };
            found.push((filter, condition));
        }
        for (filter, reach) in &query.path_filters {
            let condition = self.linked(stored, alias, &reach.steps, filter, reach)?;
            found.push((filter, condition));
        }
        for (filter, condition) in found {
            conditions.push(match condition {
                // A comparison with no value is neither true nor false in SQL.
                Some(condition) if filter.negated => format!("({condition}) IS NOT TRUE"),
                Some(condition) => condition,
                None if filter.negated => continue,
                None => return Ok(None),
            });
        }
        Ok(Some(conditions))
    }

    /// Whether a row leads to one that a filter matches.
    fn linked(
        &self,
        from: &Stored<'a>,
        alias: &str,
        steps: &[(String, BTreeMap<String, String>)],
        filter: &Filter,
        reach: &Reach,
    ) -> Result<Option<String>, RecordError> {
        let Some(((relation, targets), rest)) = steps.split_first() else {
            return match reach.ends.get(from.class) {
                Some(attribute) => self.condition(from, alias, filter, attribute),
                None => Ok(None),
            };
        };
        let Some(target) = targets.get(from.class) else {
            return Ok(None);
        };
        let relation = relation_named(from, relation);
        let mut any = Vec::new();
        for to in self.targets(target)? {
            let link = self.link(from, relation, &to)?;
            let next = self.alias();
            let Some(condition) = self.linked(&to, &next, rest, filter, reach)? else {
                continue;
            };
            let rows = |column: &str| {
                format!(
                    "SELECT {next}.{column} FROM {} AS {next} WHERE {condition}",
                    to.source
                )
            };
            let id = self.id(from)?;
            any.push(match link {
                Link::Column(column) => format!("{alias}.{column} IN ({})", rows(&self.id(&to)?)),
                Link::Inverse(column) => format!("{alias}.{id} IN ({})", rows(&column)),
                Link::Table {
                    source,
                    from,
                    to: other,
                } => format!(
                    "{alias}.{id} IN (SELECT {from} FROM {source} WHERE {other} IN ({}))",
                    rows(&self.id(&to)?)
                ),
            });
        }
        Ok(match any.len() {
            0 | 1 => any.pop(),
            _ => Some(format!("({})", any.join(" OR "))),
        })
    }

    /// A filter on a column before it is negated, or `None` when no value of it fits the attribute.
    fn condition(
        &self,
        stored: &Stored<'a>,
        alias: &str,
        filter: &Filter,
        attribute: &AttributeInfo,
    ) -> Result<Option<String>, RecordError> {
        if filter.operator == Operator::Present {
            let value = self.value(stored, alias, attribute)?;
            return Ok(Some(format!("{value} IS NOT NULL")));
        }
        let mut any = Vec::new();
        for value in &filter.values {
            any.extend(self.comparison(stored, alias, filter.operator, value, attribute)?);
        }
        Ok(match any.len() {
            0 | 1 => any.pop(),
            _ => Some(format!("({})", any.join(" OR "))),
        })
    }

    fn comparison(
        &self,
        stored: &Stored<'a>,
        alias: &str,
        operator: Operator,
        wanted: &str,
        attribute: &AttributeInfo,
    ) -> Result<Option<String>, RecordError> {
        let Ok(expected) = parse_filter_value(self.schema, attribute, wanted) else {
            return Ok(None);
        };
        let value = self.value(stored, alias, attribute)?;
        let (column, kind) = self.column(stored, &attribute.name)?;
        let column = format!("{alias}.{column}");
        let literal = match (&expected, attribute.ty.as_str()) {
            (Value::String(time), "datetime") => {
                let time = parse_timestamp(time).expect("the filter value was checked");
                let time = time.to_offset(UtcOffset::UTC).format(&Rfc3339);
                let time = time.map_err(|error| invalid(error.to_string()))?;
                format!("datetime({}, 'subsec')", text(&time))
            }
            (Value::String(value), _) => text(value),
            (Value::Bool(value), _) => text(&value.to_string()),
            (value, _) => value.to_string(),
        };
        let operator = match operator {
            Operator::Present => return Ok(None),
            Operator::Contains => {
                return Ok(Some(format!("instr({column}, {literal}) > 0")));
            }
            Operator::Equal => {
                // The plain column, where it gives the same answer, lets the database use an index.
                let number = matches!(attribute.ty.as_str(), "integer" | "decimal");
                let plain = match kind {
                    Kind::Text => {
                        !number && !matches!(attribute.ty.as_str(), "datetime" | "boolean")
                    }
                    Kind::Number => number,
                    Kind::Unknown => false,
                };
                if plain {
                    return Ok(Some(format!("{column} = {literal}")));
                }
                // An id such as 12 in a column of numbers.
                let whole = wanted.parse::<i64>().ok();
                let whole = whole.filter(|whole| whole.to_string() == wanted);
                if let (Kind::Number, "string", Some(whole)) = (kind, attribute.ty.as_str(), whole)
                {
                    return Ok(Some(format!("{column} = {whole}")));
                }
                "="
            }
            Operator::Greater => ">",
            Operator::GreaterEqual => ">=",
            Operator::Less => "<",
            Operator::LessEqual => "<=",
        };
        Ok(Some(format!("{value} {operator} {literal}")))
    }

    /// The column of a member, or the error that it is not there.
    fn column(&self, stored: &Stored<'a>, member: &str) -> Result<(String, Kind), RecordError> {
        self.find_column(stored, member).ok_or_else(|| {
            let columns: Vec<_> = stored.columns.iter().map(|(name, _)| name.as_str()).collect();
            invalid(format!(
                "table '{}' has no column '{}' for {}.{member}; it has: {}. Name the right one in tables.yaml",
                stored.table.name.value,
                column_name(stored, member),
                stored.class,
                columns.join(", ")
            ))
        })
    }

    fn find_column(&self, stored: &Stored<'a>, member: &str) -> Option<(String, Kind)> {
        let name = column_name(stored, member);
        let found = stored
            .columns
            .iter()
            .find(|(item, _)| item.eq_ignore_ascii_case(name));
        found.map(|(name, ty)| (quoted(name), Kind::of(ty)))
    }

    fn id(&self, stored: &Stored<'a>) -> Result<String, RecordError> {
        Ok(self.column(stored, "id")?.0)
    }

    /// The value of an attribute, read the way an import reads it: empty text is no value, and a time
    /// is in UTC.
    fn value(
        &self,
        stored: &Stored<'a>,
        alias: &str,
        attribute: &AttributeInfo,
    ) -> Result<String, RecordError> {
        if attribute.many {
            return Err(invalid(format!(
                "{}.{} holds several values, and a query on a database cannot filter, total, or group by those",
                stored.class, attribute.name
            )));
        }
        let (name, kind) = self.column(stored, &attribute.name)?;
        let column = format!("{alias}.{name}");
        self.check_values(stored, &name, attribute)?;
        Ok(match (attribute.ty.as_str(), kind) {
            ("integer" | "decimal", Kind::Number) => format!("NULLIF({column}, '')"),
            ("integer" | "decimal", _) => format!("CAST(NULLIF({column}, '') AS NUMERIC)"),
            ("boolean", _) => format!(
                "CASE WHEN {column} IN (1, 'true') THEN 'true' WHEN {column} IN (0, 'false') THEN 'false' END"
            ),
            ("datetime", _) => format!("datetime({column}, 'subsec')"),
            (_, Kind::Text) if attribute.name == "id" => column,
            (_, Kind::Text) => format!("NULLIF({column}, '')"),
            _ if attribute.name == "id" => format!("CAST({column} AS TEXT)"),
            _ => format!("NULLIF(CAST({column} AS TEXT), '')"),
        })
    }

    /// Refuses a column with a value that SQL would read as something else without saying so: it adds
    /// `1,200.00` as 1, and leaves out a date such as `12/05/2026`.
    fn check_values(
        &self,
        stored: &Stored<'a>,
        column: &str,
        attribute: &AttributeInfo,
    ) -> Result<(), RecordError> {
        let wrong = match attribute.ty.as_str() {
            "integer" | "decimal" => format!(
                "typeof({column}) = 'blob' OR (typeof({column}) = 'text' AND ({column} GLOB '*[^0-9.eE+-]*' OR {column} NOT GLOB '*[0-9]*'))"
            ),
            "boolean" => format!("{column} NOT IN (0, 1, 'true', 'false')"),
            "date" => format!("date({column}) IS NOT {column}"),
            "datetime" => format!("typeof({column}) <> 'text' OR datetime({column}) IS NULL"),
            _ => return Ok(()),
        };
        let key = format!("{}.{column} {}", stored.source, attribute.ty);
        if self.database.checked.borrow().contains(&key) {
            return Ok(());
        }
        let sql = format!(
            "SELECT CAST({column} AS TEXT) FROM {} WHERE {column} IS NOT NULL AND {column} <> '' AND ({wrong}) LIMIT 1",
            stored.source
        );
        let found = self
            .database
            .connection
            .query_row(&sql, [], |row| {
                Ok(String::from_utf8_lossy(row.get_ref(0)?.as_bytes()?).into_owned())
            })
            .optional()
            .map_err(|error| invalid(format!("cannot read the database: {error}")))?;
        if let Some(found) = found {
            return Err(invalid(format!(
                "column {column} of table '{}' holds '{found}', which cannot be read as the {} of {}.{}",
                stored.table.name.value, attribute.ty, stored.class, attribute.name
            )));
        }
        self.database.checked.borrow_mut().insert(key);
        Ok(())
    }

    fn link(
        &self,
        from: &Stored<'a>,
        relation: &RelationInfo,
        to: &Stored<'a>,
    ) -> Result<Link, RecordError> {
        if let Some(link) = self.find_link(from, relation, to)? {
            return Ok(link);
        }
        if !relation.many {
            self.column(from, &relation.name)?;
        }
        Err(invalid(format!(
            "tables.yaml does not say where the links of {}.{} are; add them under 'links', or name the column of its inverse",
            from.class, relation.name
        )))
    }

    /// Where the links of a relation are: in a table of their own, or in a column on either side.
    fn find_link(
        &self,
        from: &Stored<'a>,
        relation: &RelationInfo,
        to: &Stored<'a>,
    ) -> Result<Option<Link>, RecordError> {
        let inverse = to.info.relations.iter().find(|item| {
            (relation.inverse.as_ref() == Some(&item.name)
                || item.inverse.as_ref() == Some(&relation.name))
                && is_same_or_subclass(self.schema, from.class, &item.target)
        });
        let table = |links: &crate::schema::LinkTable, swap: bool| {
            let (source, columns) = self.database.table(&links.name.value)?;
            let column = |name: &str| {
                let found = columns
                    .iter()
                    .find(|(item, _)| item.eq_ignore_ascii_case(name));
                found.map(|(name, _)| quoted(name)).ok_or_else(|| {
                    invalid(format!(
                        "table '{}' has no column '{name}', which tables.yaml names in 'links'",
                        links.name.value
                    ))
                })
            };
            let (from, to) = (column(&links.from.value)?, column(&links.to.value)?);
            let (from, to) = if swap { (to, from) } else { (from, to) };
            Ok(Some(Link::Table { source, from, to }))
        };
        if let Some(links) = from.table.link_table(&relation.name) {
            return table(links, false);
        }
        if let Some(links) = inverse.and_then(|item| to.table.link_table(&item.name)) {
            return table(links, true);
        }
        if !relation.many {
            if let Some((column, _)) = self.find_column(from, &relation.name) {
                return Ok(Some(Link::Column(column)));
            }
        }
        let column = inverse
            .filter(|item| !item.many)
            .and_then(|item| self.find_column(to, &item.name));
        Ok(column.map(|(column, _)| Link::Inverse(column)))
    }

    /// The rows that meet the conditions, in the order of a query and no more than its limit.
    fn select(
        &self,
        stored: &Stored<'a>,
        conditions: &[String],
        query: &PreparedQuery,
    ) -> Result<Rows, RecordError> {
        let mut select = Select::default();
        let mut keys = Vec::new();
        let mut order = String::new();
        for key in &query.sort {
            let values = self.reached(stored, START, &key.reach)?;
            let value = if is_direct(&values) {
                select.join(values)
            } else {
                let alias = self.each(stored, &mut select, &values, "MIN(value) AS value")?;
                format!("{alias}.value")
            };
            let direction = if key.descending { " DESC" } else { "" };
            order.push_str(&format!("{value}{direction} NULLS LAST, "));
            keys.push((value, key.reach.ty().to_string()));
        }
        let (id, kind) = self.column(stored, "id")?;
        order = match kind {
            Kind::Text => format!("\nORDER BY {order}{START}.{id}"),
            _ => format!("\nORDER BY {order}CAST({START}.{id} AS TEXT)"),
        };
        let joins: String = select
            .joins
            .iter()
            .map(|join| format!("\n{join}"))
            .collect();
        let matching = where_clause(conditions);
        Ok(match query.limit {
            Some(limit) => Rows {
                matching: format!("{joins}{matching}{order}\nLIMIT {limit}"),
                keys,
                limited: true,
                ..Rows::default()
            },
            None => Rows {
                matching,
                joins,
                keys,
                order,
                limited: false,
            },
        })
    }

    /// Works out something about the values of each row first, so its links do not repeat it. Gives the
    /// name of the table that holds it.
    fn each(
        &self,
        stored: &Stored<'a>,
        select: &mut Select,
        values: &[Reached],
        columns: &str,
    ) -> Result<String, RecordError> {
        let id = self.id(stored)?;
        let rows = values.iter().map(|item| {
            format!(
                "SELECT {START}.{id} AS id, {} AS value FROM {} AS {START}{}",
                item.value,
                stored.source,
                joined("JOIN", &item.joins)
            )
        });
        let rows = rows.collect::<Vec<_>>().join(" UNION ALL ");
        let alias = self.alias();
        select.joins.push(format!(
            "LEFT JOIN (SELECT id, {columns} FROM ({rows}) GROUP BY id) AS {alias} ON {alias}.id = {START}.{id}"
        ));
        Ok(alias)
    }

    /// The rows of a class with everything they hold.
    fn load(&self, stored: &Stored<'a>, rows: &Rows) -> Result<Vec<Loaded>, RecordError> {
        let mut attributes: Vec<&AttributeInfo> = Vec::new();
        for attribute in &stored.info.attributes {
            if !attributes.iter().any(|item| item.name == attribute.name) {
                attributes.push(attribute);
            }
        }
        let mut relations: Vec<&RelationInfo> = Vec::new();
        for relation in &stored.info.relations {
            if !relations.iter().any(|item| item.name == relation.name) {
                relations.push(relation);
            }
        }
        let missing = |member: &str| -> Result<(), RecordError> {
            if stored
                .table
                .columns
                .iter()
                .any(|(name, _)| name.value == member)
            {
                return self.column(stored, member).map(drop);
            }
            self.note(format!(
                "tables.yaml has no place for {}.{member}, and table '{}' has no column of that name, so it is left out",
                stored.class, stored.table.name.value
            ));
            Ok(())
        };
        let id = self.id(stored)?;
        let mut columns = vec![format!("{START}.{id}")];
        let mut held = Vec::new();
        for attribute in attributes {
            match self.find_column(stored, &attribute.name) {
                Some((column, _)) => {
                    columns.push(format!("{START}.{column}"));
                    held.push(attribute);
                }
                None => missing(&attribute.name)?,
            }
        }
        let mut to_one = Vec::new();
        let mut linked = Vec::new();
        for relation in relations {
            let column = self.find_column(stored, &relation.name);
            match column
                .filter(|_| !relation.many && stored.table.link_table(&relation.name).is_none())
            {
                Some((column, _)) => {
                    columns.push(format!("{START}.{column}"));
                    to_one.push(relation);
                }
                None => linked.push(relation),
            }
        }
        let first_key = columns.len();
        columns.extend(rows.keys.iter().map(|(value, _)| value.clone()));
        let Rows {
            joins,
            matching,
            order,
            ..
        } = rows;
        let sql = format!(
            "SELECT {}\nFROM {} AS {START}{joins}{matching}{order}",
            columns.join(", "),
            stored.source
        );
        let mut records = self.database.run(sql, |row| {
            let read = |index: usize, ty: Option<&str>| {
                let value = row.get_ref(index).map_err(|error| error.to_string())?;
                sqlite_text(value, ty)
            };
            let id = read(0, None).map_err(|problem| {
                invalid(format!(
                    "the id of a row in '{}' {problem}",
                    stored.table.name.value
                ))
            })?;
            if id.is_empty() {
                return Err(invalid(format!(
                    "table '{}' has a row without an id",
                    stored.table.name.value
                )));
            }
            let wrong = |member: &str, problem: String| {
                invalid(format!("{}:{id} {member}: {problem}", stored.class))
            };
            let mut attrs = BTreeMap::new();
            for (index, attribute) in held.iter().enumerate() {
                let value = read(index + 1, Some(&attribute.ty))
                    .and_then(|value| {
                        (!value.is_empty())
                            .then(|| parse_attribute_cell(&Cell::Csv(value), attribute))
                            .transpose()
                    })
                    .map_err(|problem| wrong(&attribute.name, problem))?;
                attrs.extend(value.map(|value| (attribute.name.clone(), value)));
            }
            let mut relations = BTreeMap::new();
            for (index, relation) in to_one.iter().enumerate() {
                let target = read(held.len() + index + 1, None)
                    .map_err(|problem| wrong(&relation.name, problem))?;
                if !target.is_empty() {
                    relations.insert(relation.name.clone(), BTreeSet::from([target]));
                }
            }
            let mut keys = Vec::new();
            for (index, (_, ty)) in rows.keys.iter().enumerate() {
                let value = row
                    .get_ref(first_key + index)
                    .map_err(|error| invalid(error.to_string()))?;
                let value = Answer::read(value)?.value(ty)?;
                keys.push((!value.is_null()).then_some(value));
            }
            Ok(Loaded {
                id,
                keys,
                attrs,
                relations,
            })
        })?;
        for relation in linked {
            // Nothing asked for this relation, so one that has no place is left out.
            let Some(pairs) = self.pairs(stored, relation, &id, matching)? else {
                missing(&relation.name)?;
                continue;
            };
            for record in &mut records {
                if let Some(targets) = pairs.get(&record.id) {
                    record
                        .relations
                        .insert(relation.name.clone(), targets.clone());
                }
            }
        }
        Ok(records)
    }

    /// The ids that each matching row is linked to, or `None` when the links are in no table.
    fn pairs(
        &self,
        from: &Stored<'a>,
        relation: &RelationInfo,
        id: &str,
        matching: &str,
    ) -> Result<Option<HashMap<String, BTreeSet<String>>>, RecordError> {
        let ids = if matching.is_empty() {
            "IS NOT NULL".to_string()
        } else {
            let matching = matching.trim_start();
            format!(
                "IN (SELECT {START}.{id} FROM {} AS {START} {matching})",
                from.source
            )
        };
        let mut statements = BTreeSet::new();
        let in_database = self.schema.classes.iter().any(|class| {
            class.table.is_some()
                && is_same_or_subclass(self.schema, &class.name.value, &relation.target)
        });
        if !in_database {
            return Ok(None);
        }
        for to in self.targets(&relation.target)? {
            let (source, first, second) = match self.find_link(from, relation, &to)? {
                Some(Link::Table { source, from, to }) => (source, from, to),
                Some(Link::Inverse(column)) => (to.source.clone(), column, self.id(&to)?),
                Some(Link::Column(_)) | None => continue,
            };
            statements.insert(format!(
                "SELECT {first}, {second}\nFROM {source}\nWHERE {first} {ids}"
            ));
        }
        if statements.is_empty() {
            return Ok(None);
        }
        let mut found: HashMap<String, BTreeSet<String>> = HashMap::new();
        for sql in statements {
            let pairs = self.database.run(sql, |row| {
                let read = |index| {
                    let value = row
                        .get_ref(index)
                        .map_err(|error| invalid(error.to_string()))?;
                    sqlite_text(value, None).map_err(|problem| {
                        invalid(format!("{}.{} {problem}", from.class, relation.name))
                    })
                };
                Ok((read(0)?, read(1)?))
            })?;
            for (from, to) in pairs {
                if !to.is_empty() {
                    found.entry(from).or_default().insert(to);
                }
            }
        }
        Ok(Some(found))
    }

    /// The records that the matching rows are linked to, by id.
    fn follow(
        &self,
        from: &Stored<'a>,
        relation: &RelationInfo,
        query: &PreparedQuery,
        matching: &Rows,
    ) -> Result<HashMap<String, Vec<FollowedRecord>>, RecordError> {
        let mut found: HashMap<String, Vec<FollowedRecord>> = HashMap::new();
        let mut targets = self.targets(&relation.target)?;
        targets.sort_by_key(|to| to.class);
        for to in targets {
            let alias = self.alias();
            let conditions = if matching.limited {
                let id = self.id(from)?;
                Some(vec![format!(
                    "{alias}.{id} IN (SELECT {START}.{id} FROM {} AS {START}{})",
                    from.source, matching.matching
                )])
            } else {
                self.matching(from, &alias, query)?
            };
            let Some(conditions) = conditions else {
                continue;
            };
            let rows = |column: &str| {
                let matching = where_clause(&conditions).replace('\n', " ");
                format!(
                    "SELECT {alias}.{column} FROM {} AS {alias}{matching}",
                    from.source
                )
            };
            let (id, from_id) = (self.id(&to)?, self.id(from)?);
            let condition = match self.link(from, relation, &to)? {
                Link::Column(column) => format!("{START}.{id} IN ({})", rows(&column)),
                Link::Inverse(column) => format!("{START}.{column} IN ({})", rows(&from_id)),
                Link::Table { source, from, to } => format!(
                    "{START}.{id} IN (SELECT {to} FROM {source} WHERE {from} IN ({}))",
                    rows(&from_id)
                ),
            };
            let rows = self.select(&to, &[condition], &PreparedQuery::default())?;
            for record in self.load(&to, &rows)? {
                found
                    .entry(record.id.clone())
                    .or_default()
                    .push(FollowedRecord {
                        class: to.class.to_string(),
                        id: record.id,
                        attrs: record.attrs,
                        relations: lists(record.relations),
                        source: None,
                        valid_from: None,
                        valid_to: None,
                        updated_at: String::new(),
                    });
            }
        }
        Ok(found)
    }

    /// Every way along the relations of a path.
    fn ways(
        &self,
        from: &Stored<'a>,
        alias: &str,
        reach: &Reach,
    ) -> Result<Vec<Way<'a>>, RecordError> {
        let mut ways = vec![Way {
            joins: Vec::new(),
            end: from.clone(),
            alias: alias.to_string(),
            to_one: true,
        }];
        for (relation, targets) in &reach.steps {
            let mut longer = Vec::new();
            for way in ways {
                let Some(target) = targets.get(way.end.class) else {
                    continue;
                };
                let relation = relation_named(&way.end, relation);
                for to in self.targets(target)? {
                    let mut way = way.clone();
                    let (last, next) = (way.alias, self.alias());
                    let (id, last_id) = (self.id(&to)?, self.id(&way.end)?);
                    let source = &to.source;
                    match self.link(&way.end, relation, &to)? {
                        Link::Column(column) => way.joins.push(format!(
                            "{source} AS {next} ON {next}.{id} = {last}.{column}"
                        )),
                        Link::Inverse(column) => {
                            way.to_one = false;
                            way.joins.push(format!(
                                "{source} AS {next} ON {next}.{column} = {last}.{last_id}"
                            ));
                        }
                        Link::Table {
                            source: links,
                            from,
                            to,
                        } => {
                            way.to_one = false;
                            let link = self.alias();
                            // Two records are linked once, however many rows say so.
                            way.joins.push(format!(
                                "(SELECT DISTINCT {from}, {to} FROM {links}) AS {link} ON {link}.{from} = {last}.{last_id}"
                            ));
                            way.joins
                                .push(format!("{source} AS {next} ON {next}.{id} = {link}.{to}"));
                        }
                    }
                    way.alias = next;
                    way.end = to;
                    longer.push(way);
                }
            }
            ways = longer;
        }
        Ok(ways)
    }

    fn reached(
        &self,
        from: &Stored<'a>,
        alias: &str,
        reach: &Reach,
    ) -> Result<Vec<Reached>, RecordError> {
        let mut found = Vec::new();
        for way in self.ways(from, alias, reach)? {
            if let Some(attribute) = reach.ends.get(way.end.class) {
                found.push(Reached {
                    value: self.value(&way.end, &way.alias, attribute)?,
                    joins: way.joins,
                    to_one: way.to_one,
                });
            }
        }
        Ok(found)
    }

    /// The values that a total reads, for the rows of one class.
    fn source(&self, from: &Stored<'a>, source: &Source) -> Result<Vec<Reached>, RecordError> {
        let (base, left, right) = match source {
            Source::Values(reach) => return self.reached(from, START, reach),
            Source::Product { base, left, right } => (base, left, right),
        };
        let mut found = Vec::new();
        for way in self.ways(from, START, base)? {
            let rights = self.reached(&way.end, &way.alias, right)?;
            for left in self.reached(&way.end, &way.alias, left)? {
                for right in &rights {
                    found.push(Reached {
                        joins: [&way.joins[..], &left.joins, &right.joins].concat(),
                        value: format!("{} * {}", left.value, right.value),
                        to_one: way.to_one && left.to_one && right.to_one,
                    });
                }
            }
        }
        Ok(found)
    }

    fn totals(&self, plan: &Plan) -> Result<Vec<TotalsRow>, RecordError> {
        let names = plan
            .query
            .candidate_classes
            .iter()
            .map(|(name, _)| name.as_str());
        let mut classes = Vec::new();
        for stored in self.stored(names)? {
            if let Some(conditions) = self.matching(&stored, START, &plan.query)? {
                classes.push((stored, conditions));
            }
        }
        // Each class gives the same columns: the groups of a row, and what it adds to each total.
        let mut selects: Vec<Select> = classes.iter().map(|_| Select::default()).collect();
        let mut outer = Vec::new();
        for key in &plan.keys {
            self.key(key, &classes, &mut selects)?;
            outer.push((String::new(), key.label.clone()));
        }
        for measure in &plan.measures {
            for side in measure.sides() {
                self.side(side, measure, &classes, &mut selects, &mut outer)?;
            }
        }
        let rows = if classes.is_empty() {
            // No row can match, which is one row of empty totals when there are no groups.
            let empty = plan
                .keys
                .is_empty()
                .then(|| vec![Answer::Null; outer.len()]);
            empty.into_iter().collect()
        } else {
            let sql = statement(plan.keys.len(), &classes, &selects, &outer);
            self.database.run(sql, |row| {
                (0..outer.len())
                    .map(|index| {
                        let value = row
                            .get_ref(index)
                            .map_err(|error| invalid(error.to_string()))?;
                        Answer::read(value)
                    })
                    .collect()
            })?
        };
        let labels = || plan.keys.iter().map(|key| key.label.clone());
        let mut found = Vec::new();
        for row in rows {
            let mut cells = row.into_iter();
            let mut group = Vec::new();
            for key in &plan.keys {
                group.push(cells.next().unwrap_or(Answer::Null).value(key.ty())?);
            }
            let mut totals = BTreeMap::new();
            for measure in &plan.measures {
                totals.insert(measure.label.clone(), total(measure, &mut cells)?);
            }
            found.push(TotalsRow {
                group: labels().zip(group).collect(),
                totals,
            });
        }
        Ok(plan.arrange(found))
    }

    fn key(
        &self,
        key: &GroupKey,
        classes: &[(Stored<'a>, Vec<String>)],
        selects: &mut [Select],
    ) -> Result<(), RecordError> {
        let mut reached = Vec::new();
        for (stored, _) in classes {
            let mut values = self.reached(stored, START, &key.reach)?;
            let format = match key.part {
                None => None,
                Some(Part::Year) => Some("%Y"),
                Some(Part::Month) => Some("%Y-%m"),
                Some(Part::Day) => Some("%Y-%m-%d"),
            };
            if let Some(format) = format {
                for item in &mut values {
                    item.value = format!("strftime('{format}', {})", item.value);
                }
            }
            reached.push(values);
        }
        for ((stored, _), (select, values)) in classes.iter().zip(selects.iter_mut().zip(reached)) {
            if is_direct(&values) {
                let value = select.join(values);
                select.columns.push(value);
                continue;
            }
            let id = self.id(stored)?;
            let rows = values.iter().map(|item| {
                format!(
                    "SELECT {START}.{id} AS id, {value} AS value FROM {} AS {START}{} WHERE {value} IS NOT NULL",
                    stored.source,
                    joined("JOIN", &item.joins),
                    value = item.value
                )
            });
            // UNION leaves out repeats, so a record is in each of its groups once.
            let mut rows = rows.collect::<Vec<_>>().join(" UNION ");
            if values.len() == 1 {
                rows = rows.replacen("SELECT", "SELECT DISTINCT", 1);
            }
            let alias = self.alias();
            select.joins.push(format!(
                "LEFT JOIN ({rows}) AS {alias} ON {alias}.id = {START}.{id}"
            ));
            select.columns.push(format!("{alias}.value"));
        }
        Ok(())
    }

    fn side(
        &self,
        side: &Side,
        measure: &Measure,
        classes: &[(Stored<'a>, Vec<String>)],
        selects: &mut [Select],
        outer: &mut Vec<(String, String)>,
    ) -> Result<(), RecordError> {
        let label = &measure.label;
        // What a metric is about, for each class: `None` when none of its rows are.
        let mut only = Vec::new();
        for (stored, _) in classes {
            let mut conditions = Some(Vec::new());
            for query in &side.only {
                let more = self.matching(stored, START, query)?;
                conditions = conditions.zip(more).map(|(all, more)| [all, more].concat());
            }
            only.push(conditions);
        }
        let when = |conditions: &Option<Vec<String>>, value: String| match conditions {
            None => "NULL".to_string(),
            Some(all) if all.is_empty() => value,
            Some(all) => format!("CASE WHEN {} THEN {value} END", all.join(" AND ")),
        };
        let Some((function, source)) = &side.of else {
            for (select, only) in selects.iter_mut().zip(&only) {
                select.columns.push(when(only, "1".to_string()));
            }
            outer.push(("COUNT".to_string(), label.clone()));
            return Ok(());
        };
        let mut reached = Vec::new();
        for (stored, _) in classes {
            reached.push(self.source(stored, source)?);
        }
        let aggregate = match function {
            Function::Sum | Function::Average => "SUM",
            Function::Min => "MIN",
            Function::Max => "MAX",
        };
        let average = matches!(function, Function::Average);
        let direct = reached.iter().all(|values| is_direct(values));
        for (index, values) in reached.into_iter().enumerate() {
            let (stored, select, only) = (&classes[index].0, &mut selects[index], &only[index]);
            if direct {
                let value = select.join(values);
                if average {
                    select.columns.push(when(only, value.clone()));
                }
                select.columns.push(when(only, value));
                continue;
            }
            if values.is_empty() {
                select.columns.push("NULL".to_string());
                if average {
                    select.columns.push("NULL".to_string());
                }
                continue;
            }
            let count = if average { ", COUNT(value) AS n" } else { "" };
            let columns = format!("{aggregate}(value) AS value{count}");
            let alias = self.each(stored, select, &values, &columns)?;
            select.columns.push(when(only, format!("{alias}.value")));
            if average {
                select.columns.push(when(only, format!("{alias}.n")));
            }
        }
        outer.push((aggregate.to_string(), label.clone()));
        if average {
            // An average is its sum and its count, and is divided at the end.
            let count = if direct { "COUNT" } else { "SUM" };
            outer.push((count.to_string(), format!("{label} (count)")));
        }
        Ok(())
    }
}

/// The columns that the rows of one class give, and the tables they need.
#[derive(Default)]
struct Select {
    columns: Vec<String>,
    joins: Vec<String>,
}

impl Select {
    /// Joins the tables of a value that each row has one of at most.
    fn join(&mut self, values: Vec<Reached>) -> String {
        let Some(item) = values.into_iter().next() else {
            return "NULL".to_string();
        };
        self.joins
            .extend(item.joins.iter().map(|join| format!("LEFT JOIN {join}")));
        item.value
    }
}

fn is_direct(values: &[Reached]) -> bool {
    values.len() <= 1 && values.iter().all(|item| item.to_one)
}

/// The statement for all totals. `outer` has the function and the name of each column; the first
/// `keys` columns are the groups.
fn statement(
    keys: usize,
    classes: &[(Stored<'_>, Vec<String>)],
    selects: &[Select],
    outer: &[(String, String)],
) -> String {
    let rows = |(stored, conditions): &(Stored<'_>, Vec<String>), select: &Select| {
        let joins: String = select
            .joins
            .iter()
            .map(|join| format!("\n{join}"))
            .collect();
        format!(
            "\nFROM {} AS {START}{joins}{}",
            stored.source,
            where_clause(conditions)
        )
    };
    let (columns, from) = if let ([class], [select]) = (classes, selects) {
        (select.columns.clone(), rows(class, select))
    } else {
        let names: Vec<_> = (1..=outer.len())
            .map(|number| format!("c{number}"))
            .collect();
        let each = classes.iter().zip(selects).map(|(class, select)| {
            let columns = select.columns.iter().zip(&names);
            let columns: Vec<_> = columns
                .map(|(column, name)| format!("{column} AS {name}"))
                .collect();
            format!("SELECT {}{}", columns.join(", "), rows(class, select))
        });
        let each = each.collect::<Vec<_>>().join("\nUNION ALL\n");
        (names, format!("\nFROM (\n{each}\n)"))
    };
    let columns = columns
        .iter()
        .zip(outer)
        .map(|(column, (function, label))| {
            let column = match function.as_str() {
                "" => column.clone(),
                "COUNT" if column == "1" => "COUNT(*)".to_string(),
                function => format!("{function}({column})"),
            };
            format!("{column} AS {}", quoted(label))
        });
    let mut sql = format!("SELECT {}{from}", columns.collect::<Vec<_>>().join(", "));
    if keys > 0 {
        let numbers: Vec<_> = (1..=keys).map(|number| number.to_string()).collect();
        let numbers = numbers.join(", ");
        sql.push_str(&format!("\nGROUP BY {numbers}\nORDER BY {numbers}"));
    }
    sql
}

/// The value of a measure from the columns of its sides.
fn total(
    measure: &Measure,
    cells: &mut impl Iterator<Item = Answer>,
) -> Result<Value, RecordError> {
    let mut next = || cells.next().unwrap_or(Answer::Null);
    let mut fractions = Vec::new();
    let one = Decimal::whole(1);
    let zero = Decimal::whole(0);
    for side in measure.sides() {
        let found = next();
        fractions.push(match &side.of {
            None => (found.number(false)?.unwrap_or(zero), one),
            Some((Function::Sum, _)) => (found.number(true)?.unwrap_or(zero), one),
            Some((Function::Average, _)) => (
                found.number(true)?.unwrap_or(zero),
                next().number(false)?.unwrap_or(zero),
            ),
            Some((_, source)) => {
                let ty = match source {
                    Source::Values(reach) => reach.ty(),
                    Source::Product { .. } => "decimal",
                };
                if measure.bottom.is_none() && matches!(source, Source::Values(_)) {
                    return found.value(ty);
                }
                match found.number(matches!(source, Source::Product { .. }))? {
                    Some(number) => (number, one),
                    None => (zero, zero),
                }
            }
        });
    }
    measure.divide(&fractions)
}

/// A value of a result, which outlives its row.
#[derive(Clone)]
enum Answer {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
}

impl Answer {
    fn read(value: ValueRef<'_>) -> Result<Self, RecordError> {
        Ok(match value {
            ValueRef::Null => Answer::Null,
            ValueRef::Integer(number) => Answer::Integer(number),
            ValueRef::Real(number) => Answer::Real(number),
            ValueRef::Text(_) | ValueRef::Blob(_) => Answer::Text(
                sqlite_text(value, None)
                    .map_err(|problem| invalid(format!("a column of the answer {problem}")))?,
            ),
        })
    }

    /// A number that the database added up is a float, which has 15 digits that can be relied on.
    /// Rounding to those gives 59.99 where adding floats gave 59.989999999999995.
    fn json_number(&self, rounded: bool) -> Result<Option<Value>, RecordError> {
        let text = match self {
            Answer::Null => return Ok(None),
            Answer::Integer(number) => number.to_string(),
            Answer::Real(number) if rounded => format!("{number:.14e}"),
            Answer::Real(number) => format!("{number:?}"),
            Answer::Text(text) => text.clone(),
        };
        match JsonNumber::from_str(&text) {
            Ok(number) => Ok(Some(Value::Number(number))),
            Err(_) => Err(invalid(format!(
                "the database gave '{text}', which is not a number"
            ))),
        }
    }

    fn number(&self, rounded: bool) -> Result<Option<Decimal>, RecordError> {
        let Some(value) = self.json_number(rounded)? else {
            return Ok(None);
        };
        let number = Decimal::read(&value);
        number
            .map(Some)
            .ok_or_else(|| invalid(format!("'{value}' has too many digits")))
    }

    fn value(&self, ty: &str) -> Result<Value, RecordError> {
        Ok(match (self, ty) {
            (Answer::Null, _) => Value::Null,
            (_, "integer" | "decimal") => self.json_number(false)?.unwrap_or_default(),
            (Answer::Text(text), "boolean") => Value::Bool(text == "true"),
            (Answer::Text(text), "datetime") => {
                // It ends in thousandths, as in `09:00:00.500`.
                let text = text.trim_end_matches('0');
                let text = text.strip_suffix('.').unwrap_or(text);
                Value::from(sqlite_datetime(text))
            }
            (Answer::Text(text), _) => Value::from(text.as_str()),
            (Answer::Integer(number), _) => Value::from(number.to_string()),
            (Answer::Real(number), _) => Value::from(format!("{number:?}")),
        })
    }
}

/// How SQLite compares the values of a column, from its declared type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Number,
    Text,
    /// A column of a view that is worked out, or one without a type.
    Unknown,
}

impl Kind {
    /// The rules of <https://sqlite.org/datatype3.html#determination_of_column_affinity>.
    fn of(declared: &str) -> Self {
        let declared = declared.to_ascii_uppercase();
        let has = |words: &[&str]| words.iter().any(|word| declared.contains(word));
        if has(&["INT"]) {
            Kind::Number
        } else if has(&["CHAR", "CLOB", "TEXT"]) {
            Kind::Text
        } else if declared.is_empty() || has(&["BLOB"]) {
            Kind::Unknown
        } else {
            Kind::Number
        }
    }
}

fn column_name<'s>(stored: &'s Stored<'_>, member: &'s str) -> &'s str {
    if member == "id" {
        stored.table.id_column()
    } else {
        stored.table.column(member)
    }
}

fn relation_named<'s>(stored: &'s Stored<'_>, name: &str) -> &'s RelationInfo {
    let mut relations = stored.info.relations.iter();
    let found = relations.find(|relation| relation.name == name);
    found.expect("the path was checked")
}

fn where_clause(conditions: &[String]) -> String {
    if conditions.is_empty() {
        String::new()
    } else {
        format!("\nWHERE {}", conditions.join(" AND "))
    }
}

fn joined(word: &str, joins: &[String]) -> String {
    joins.iter().map(|join| format!(" {word} {join}")).collect()
}

fn lists(relations: BTreeMap<String, BTreeSet<String>>) -> BTreeMap<String, Vec<String>> {
    let relations = relations.into_iter();
    relations
        .map(|(name, targets)| (name, targets.into_iter().collect()))
        .collect()
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn text(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn invalid(message: impl Into<String>) -> RecordError {
    RecordError::at(0, message)
}
