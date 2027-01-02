//! Proposals from SQL files, such as the schema dump of a database. Unlike a table of values, a
//! schema declares its types, keys, allowed values, and comments, so nothing here is guessed. One
//! reader covers PostgreSQL, MySQL, SQLite, and SQL Server dumps: it looks only for the statements
//! that define tables, and passes over everything else.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::Path;

use super::tables::{class_for_stem, table_candidate};
use super::{add_evidence, detail_id, line_at, Candidate, Document};
use crate::names;
use crate::records::is_database;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Word,
    /// A name in quotes, which is never a keyword.
    Name,
    Text,
    Symbol,
}

#[derive(Debug)]
struct Token {
    kind: Kind,
    /// Without its quotes.
    text: String,
    start: usize,
    end: usize,
}

impl Token {
    fn is(&self, word: &str) -> bool {
        matches!(self.kind, Kind::Word | Kind::Symbol) && self.text.eq_ignore_ascii_case(word)
    }

    fn is_name(&self) -> bool {
        matches!(self.kind, Kind::Word | Kind::Name)
    }
}

#[derive(Default)]
pub(super) struct Column {
    pub(super) name: String,
    /// The type as declared, in lower case.
    pub(super) ty: String,
    /// The first number in brackets after the type, such as the 1 of `tinyint(1)`.
    size: String,
    pub(super) values: Vec<String>,
    /// Where the values are declared, when that is not in the column's own definition.
    values_at: Option<Range<usize>>,
    comment: Option<(String, Range<usize>)>,
    pub(super) target: Option<String>,
    /// The column of the target that this one holds, when the reference names it.
    target_column: Option<String>,
    required: bool,
    unique: bool,
    at: Range<usize>,
}

#[derive(Default)]
pub(super) struct Table {
    pub(super) name: String,
    /// With its schema, such as `sales.orders`.
    pub(super) full_name: String,
    at: Range<usize>,
    pub(super) columns: Vec<Column>,
    pub(super) primary: Vec<String>,
    without_rowid: bool,
    comment: Option<(String, Range<usize>)>,
}

impl Table {
    fn column(&mut self, name: &str) -> Option<&mut Column> {
        self.columns
            .iter_mut()
            .find(|column| column.name.eq_ignore_ascii_case(name))
    }
}

pub(super) fn is_sql(document: &Document) -> bool {
    let source = document.source.to_ascii_lowercase();
    source.ends_with(".sql") || is_database(Path::new(&source))
}

pub(super) fn collect_sql_candidates(
    documents: &[Document],
    candidates: &mut BTreeMap<String, Candidate>,
) {
    let found = parsed(documents);
    let classes = classes(&found);
    for (document, tables) in &found {
        let mut add = |candidate: Candidate, at: &Range<usize>| {
            let line = line_at(&document.line_starts, at.start);
            // Review looks for a quote on the line it starts on.
            let quote = document.text[at.clone()].lines().next().unwrap_or_default();
            add_evidence(
                candidates,
                table_candidate(candidate, None),
                document,
                quote,
                line,
            );
        };
        for table in tables {
            if let Some(links) = links(table, tables, &classes) {
                let mut relation = Candidate::new(
                    &links.id(),
                    "relation",
                    &links.name,
                    Some(&links.class),
                    Some(&links.target),
                    None,
                );
                relation.many = true;
                add(relation, &table.at);
                continue;
            }
            let Some(class) = class_of(table) else {
                continue;
            };
            add(
                Candidate::new(&format!("class:{class}"), "class", &class, None, None, None),
                &table.at,
            );
            if let Some((text, at)) = &table.comment {
                add(detail("description", &class, None, vec![text.clone()]), at);
            }
            for column in &table.columns {
                add_column(&class, table, column, &classes, &mut add);
            }
        }
    }
    let mut occupied: BTreeSet<_> = candidates
        .values()
        .filter(|item| matches!(item.kind.as_str(), "attribute" | "relation"))
        .filter_map(|item| Some((item.class.clone()?, item.name.clone())))
        .collect();
    let mut reversed = BTreeSet::new();
    let mut reverse = |class: &str, name: &str, target: &str, base: &str, many: bool| {
        let id = format!("relation:{class}:{name}:{target}");
        let Some(forward) = candidates.get(&id) else {
            return;
        };
        if !reversed.insert(id) {
            return;
        }
        let base = names::to_snake_case(&lower(base));
        let mut reverse_name = base.clone();
        if names::is_reserved(&base) || occupied.contains(&(target.into(), base.clone())) {
            reverse_name = format!("{base}_by_{name}");
        }
        if !names::is_snake_case(&reverse_name)
            || !occupied.insert((target.into(), reverse_name.clone()))
        {
            return;
        }
        let mut back = Candidate::new(
            &format!("relation:{target}:{reverse_name}:{class}"),
            "relation",
            &reverse_name,
            Some(target),
            Some(class),
            None,
        );
        back.inverse = Some(name.into());
        back.many = many;
        back.structural = true;
        back.evidence = forward.evidence.clone();
        for evidence in &mut back.evidence {
            evidence.proposal_id.clone_from(&back.id);
        }
        candidates.insert(back.id.clone(), back);
    };
    for (_, tables) in &found {
        for table in tables {
            if let Some(link) = links(table, tables, &classes) {
                if let Some(base) = table.columns[0].target.as_deref() {
                    reverse(&link.class, &link.name, &link.target, base, true);
                }
            } else if let Some(class) = class_of(table) {
                for column in &table.columns {
                    if let Some((name, Some(target))) = member(table, column, &classes) {
                        let primary = matches!(&table.primary[..], [key] if key == &column.name);
                        reverse(
                            &class,
                            &name,
                            &target,
                            &table.name,
                            !column.unique && !primary,
                        );
                    }
                }
            }
        }
    }
}

pub(super) fn class_of(table: &Table) -> Option<String> {
    class_for_stem(&lower(&table.name))
}

fn classes(found: &[(&Document, Vec<Table>)]) -> BTreeSet<String> {
    let tables = found.iter().flat_map(|(_, tables)| tables);
    tables.filter_map(class_of).collect()
}

fn target_class(column: &Column, classes: &BTreeSet<String>) -> Option<String> {
    let target = class_for_stem(&lower(column.target.as_deref()?))?;
    classes.contains(&target).then_some(target)
}

/// The name of a column in the ontology, and the class it leads to when it is a relation.
fn member(
    table: &Table,
    column: &Column,
    classes: &BTreeSet<String>,
) -> Option<(String, Option<String>)> {
    let name = names::to_snake_case(&lower(&column.name));
    if let Some(target) = target_class(column, classes) {
        let short = name.strip_suffix("_id").unwrap_or(&name);
        let is_other = |other: &Column| {
            other.name != column.name && names::to_snake_case(&lower(&other.name)) == short
        };
        let name = if names::is_reserved(short) {
            // Such as a column `ID` that holds the id of a patient.
            names::to_snake_case(&target)
        } else if table.columns.iter().any(is_other) {
            name
        } else {
            short.to_string()
        };
        return names::is_snake_case(&name).then_some((name, Some(target)));
    }
    // The primary key is the record's own id, so it is not an attribute.
    let is_key = matches!(&table.primary[..], [key] if key.eq_ignore_ascii_case(&column.name));
    (!is_key && !names::is_reserved(&name) && names::is_snake_case(&name)).then_some((name, None))
}

/// A relation to many records, whose links are the rows of a table of two references.
struct Links {
    class: String,
    name: String,
    target: String,
    from: String,
    to: String,
}

impl Links {
    fn id(&self) -> String {
        format!("relation:{}:{}:{}", self.class, self.name, self.target)
    }
}

/// Reads `order_products (order_id, product_id)` as the relation `products` of `Order`. A table with
/// anything more to say is a class.
fn links(table: &Table, tables: &[Table], classes: &BTreeSet<String>) -> Option<Links> {
    let [from, to] = &table.columns[..] else {
        return None;
    };
    let class = target_class(from, classes)?;
    let target = target_class(to, classes)?;
    let own = class_of(table)?;
    let is_target = |column: &Column| target_class(column, classes).as_ref() == Some(&own);
    if tables
        .iter()
        .flat_map(|table| &table.columns)
        .any(is_target)
    {
        return None;
    }
    let plain = |name: &str| names::to_snake_case(&lower(name));
    let name = if class == target {
        member(table, to, classes)?.0
    } else {
        plain(to.target.as_deref()?)
    };
    let owner = tables
        .iter()
        .find(|table| class_of(table).as_ref() == Some(&class))?;
    let mut members = owner.columns.iter();
    let is_taken = members
        .any(|column| member(owner, column, classes).is_some_and(|(taken, _)| taken == name))
        || tables.iter().any(|other| {
            // Another table links the same two classes.
            other.name != table.name
                && matches!(&other.columns[..], [a, b]
                if target_class(a, classes).as_ref() == Some(&class)
                    && target_class(b, classes).as_ref() == Some(&target))
        });
    let name = if is_taken { plain(&table.name) } else { name };
    (names::is_snake_case(&name) && !names::is_reserved(&name)).then(|| Links {
        class,
        name,
        target,
        from: from.name.clone(),
        to: to.name.clone(),
    })
}

/// The `tables.yaml` of a draft: the table and columns of each accepted proposal. Also names the
/// tables that are left out because no single column tells their rows apart.
pub(super) fn tables_text(
    documents: &[Document],
    accepted: &BTreeSet<&str>,
) -> (Option<String>, Vec<String>) {
    let found = parsed(documents);
    let classes = classes(&found);
    let mut entries: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    let mut without_key = Vec::new();
    // `tables.yaml` splits a name at its dots.
    let usable = |parts: &[&str]| {
        parts
            .iter()
            .all(|part| !part.contains(['"', '.']) && !part.contains(char::is_control))
    };
    for (document, tables) in &found {
        for table in tables {
            let Some(class) = class_of(table) else {
                continue;
            };
            if entries.contains_key(&class)
                || !accepted.contains(format!("class:{class}").as_str())
                || !usable(&[&table.name])
            {
                continue;
            }
            let named_id = table
                .columns
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case("id"));
            let id = match (&table.primary[..], named_id) {
                ([key], _) => key.as_str(),
                // SQLite numbers the rows itself. Reading the database found no better key.
                _ if is_database(Path::new(&document.source)) && !table.without_rowid => "rowid",
                (_, Some(column)) => &column.name,
                _ => {
                    without_key.push(table.full_name.clone());
                    continue;
                }
            };
            let mut entry = serde_json::Map::new();
            entry.insert("table".to_string(), table.full_name.as_str().into());
            if id != "id" {
                entry.insert("id".to_string(), id.into());
            }
            let mut columns = serde_json::Map::new();
            for column in &table.columns {
                let Some((name, target)) = member(table, column, &classes) else {
                    continue;
                };
                let proposal = match target {
                    Some(target) => format!("relation:{class}:{name}:{target}"),
                    None => format!("attribute:{class}:{name}"),
                };
                if name != column.name
                    && usable(&[&column.name])
                    && accepted.contains(proposal.as_str())
                {
                    columns.insert(name, column.name.as_str().into());
                }
            }
            if !columns.is_empty() {
                entry.insert("columns".to_string(), columns.into());
            }
            let mut linked = serde_json::Map::new();
            for other in tables {
                let Some(links) = links(other, tables, &classes) else {
                    continue;
                };
                if links.class == class
                    && usable(&[&other.name, &links.from, &links.to])
                    && accepted.contains(links.id().as_str())
                {
                    linked.insert(
                        links.name,
                        serde_json::json!({"table": other.full_name, "from": links.from, "to": links.to}),
                    );
                }
            }
            if !linked.is_empty() {
                entry.insert("links".to_string(), linked.into());
            }
            entries.insert(class, entry.into());
        }
    }
    let text = (!entries.is_empty())
        .then(|| crate::edit::set_tables("tables: {}\n", entries))
        .and_then(Result::ok);
    (text, without_key)
}

fn parsed(documents: &[Document]) -> Vec<(&Document, Vec<Table>)> {
    documents
        .iter()
        .filter(|document| is_sql(document))
        .map(|document| (document, tables(&document.text)))
        .collect()
}

fn add_column(
    class: &str,
    table: &Table,
    column: &Column,
    classes: &BTreeSet<String>,
    add: &mut dyn FnMut(Candidate, &Range<usize>),
) {
    let Some((name, target)) = member(table, column, classes) else {
        return;
    };
    if let Some(target) = target {
        let mut relation = Candidate::new(
            &format!("relation:{class}:{name}:{target}"),
            "relation",
            &name,
            Some(class),
            Some(&target),
            None,
        );
        relation.required = column.required;
        add(relation, &column.at);
        return;
    }
    let ty = if column.values.is_empty() {
        lattice_type(&column.ty, &column.size)
    } else {
        "string"
    };
    let mut attribute = Candidate::new(
        &format!("attribute:{class}:{name}"),
        "attribute",
        &name,
        Some(class),
        None,
        Some(ty),
    );
    attribute.required = column.required;
    attribute.unique = column.unique;
    add(attribute, &column.at);
    if let Some((text, at)) = &column.comment {
        add(
            detail("description", class, Some(&name), vec![text.clone()]),
            at,
        );
    }
    // An enum of the design holds snake_case values only, so other lists stay plain text.
    if !column.values.is_empty()
        && column
            .values
            .iter()
            .all(|value| names::is_snake_case(value))
    {
        let mut values: Vec<String> = Vec::new();
        for value in &column.values {
            if !values.contains(value) {
                values.push(value.clone());
            }
        }
        add(
            detail("values", class, Some(&name), values),
            column.values_at.as_ref().unwrap_or(&column.at),
        );
    }
}

/// `CUSTOMER_ID` shouts, so its capitals do not separate words as those of `customerId` do.
pub(super) fn lower(name: &str) -> String {
    if name.chars().any(char::is_lowercase) {
        name.to_string()
    } else {
        name.to_lowercase()
    }
}

fn detail(kind: &str, class: &str, attribute: Option<&str>, values: Vec<String>) -> Candidate {
    let mut candidate = Candidate::new(
        &detail_id(kind, class, attribute),
        kind,
        attribute.unwrap_or(class),
        attribute.map(|_| class),
        None,
        None,
    );
    candidate.values = values;
    candidate
}

fn lattice_type(ty: &str, size: &str) -> &'static str {
    match ty {
        // How MySQL stores a boolean.
        "tinyint" if size == "1" => "boolean",
        "bool" | "boolean" | "bit" => "boolean",
        "int" | "integer" | "tinyint" | "smallint" | "mediumint" | "bigint" | "int2" | "int4"
        | "int8" | "serial" | "smallserial" | "bigserial" => "integer",
        "decimal" | "dec" | "numeric" | "number" | "real" | "float" | "float4" | "float8"
        | "double" | "money" | "smallmoney" => "decimal",
        "date" => "date",
        "datetime" | "datetime2" | "smalldatetime" | "datetimeoffset" | "timestamp"
        | "timestamptz" => "datetime",
        _ => "string",
    }
}

/// Every table that the text defines, with what later statements add to it.
pub(super) fn tables(text: &str) -> Vec<Table> {
    let tokens = tokens(text);
    let mut tables: Vec<Table> = Vec::new();
    let mut types: BTreeMap<String, (Vec<String>, Range<usize>)> = BTreeMap::new();
    let mut at = 0;
    while at < tokens.len() {
        let rest = &tokens[at..];
        at += 1;
        if starts(rest, &["create"]) {
            // Such as CREATE TEMPORARY TABLE.
            let Some(offset) = (1..4).find(|&i| rest.get(i).is_some_and(|t| t.is("table"))) else {
                if starts(rest, &["create", "type"]) {
                    read_type(rest, &mut types);
                }
                continue;
            };
            let mut name = offset + 1;
            if starts(&rest[name..], &["if", "not", "exists"]) {
                name += 3;
            }
            let Some((path, open)) = path(rest, name) else {
                continue;
            };
            let Some(body) = group(rest, open) else {
                continue;
            };
            let close = open + body.len() + 1;
            let mut table = Table {
                name: path.last().cloned().unwrap_or_default(),
                full_name: path.join("."),
                at: rest[0].start..rest[open - 1].end,
                ..Table::default()
            };
            for item in items(body) {
                read_item(item, &mut table);
            }
            // MySQL keeps the comment of a table among its options.
            let options = &rest[close..];
            let end = options
                .iter()
                .position(|token| token.is(";") || token.is("create"))
                .unwrap_or(options.len());
            table.comment = comment(&options[..end]);
            table.without_rowid = options[..end].iter().any(|token| token.is("rowid"));
            tables.push(table);
            at += close;
        } else if starts(rest, &["alter", "table"]) {
            let only = if starts(&rest[2..], &["only"]) { 3 } else { 2 };
            let Some((path, next)) = path(rest, only) else {
                continue;
            };
            let end = rest
                .iter()
                .position(|token| token.is(";"))
                .unwrap_or(rest.len());
            let Some(table) = find(&mut tables, &path) else {
                continue;
            };
            for item in items(rest.get(next..end).unwrap_or_default()) {
                if starts(item, &["add"]) {
                    read_constraint(&item[1..], table);
                } else if starts(item, &["alter", "column"]) {
                    read_column_type(item, table);
                }
            }
        } else if starts(rest, &["comment", "on"]) {
            let Some((mut path, next)) = path(rest, 3) else {
                continue;
            };
            let Some(text) = rest.get(next + 1).filter(|token| token.kind == Kind::Text) else {
                continue;
            };
            let comment = described(&text.text, rest[0].start..text.end);
            if rest[2].is("table") {
                if let Some(table) = find(&mut tables, &path) {
                    table.comment = comment;
                }
            } else if rest[2].is("column") {
                let name = path.pop().unwrap_or_default();
                if let Some(column) = find(&mut tables, &path).and_then(|table| table.column(&name))
                {
                    column.comment = comment;
                }
            }
        }
    }
    for column in tables.iter_mut().flat_map(|table| &mut table.columns) {
        if let Some((values, at)) = types.get(&column.ty) {
            column.values = values.clone();
            column.values_at = Some(at.clone());
        }
    }
    use_referenced_keys(&mut tables);
    tables
}

/// A reference can lead to another unique column than the primary key, such as `cards (uuid)`. A class has
/// one id, so it is the column that most references hold, and the others are no relations.
fn use_referenced_keys(tables: &mut [Table]) {
    for at in 0..tables.len() {
        let name = tables[at].name.clone();
        let mut held: BTreeMap<String, usize> = BTreeMap::new();
        let leads_here = |column: &Column| {
            let target = column.target.as_ref();
            target.is_some_and(|target| target.eq_ignore_ascii_case(&name))
        };
        for column in tables.iter().flat_map(|table| &table.columns) {
            if let Some(key) = column.target_column.as_ref().filter(|_| leads_here(column)) {
                *held.entry(key.to_lowercase()).or_default() += 1;
            }
        }
        let is_primary =
            |key: &str| matches!(&tables[at].primary[..], [own] if own.eq_ignore_ascii_case(key));
        let most = held
            .iter()
            .max_by_key(|(key, count)| (**count, is_primary(key)));
        let Some(key) = most.map(|(key, _)| key.clone()) else {
            continue;
        };
        if !is_primary(&key) {
            let Some(column) = tables[at].column(&key) else {
                continue;
            };
            tables[at].primary = vec![column.name.clone()];
        }
        for column in tables.iter_mut().flat_map(|table| &mut table.columns) {
            let other = column.target_column.as_ref();
            if leads_here(column) && other.is_some_and(|other| !other.eq_ignore_ascii_case(&key)) {
                column.target = None;
            }
        }
    }
}

/// The table with this name and schema, or else the first with this name.
fn find<'a>(tables: &'a mut [Table], path: &[String]) -> Option<&'a mut Table> {
    let full_name = path.join(".");
    let at = tables
        .iter()
        .position(|table| table.full_name.eq_ignore_ascii_case(&full_name));
    let named = |table: &Table| {
        path.last()
            .is_some_and(|name| table.name.eq_ignore_ascii_case(name))
    };
    let at = at.or_else(|| tables.iter().position(named))?;
    tables.get_mut(at)
}

/// `CREATE TYPE order_status AS ENUM ('pending', 'paid')`, as PostgreSQL writes it.
fn read_type(tokens: &[Token], types: &mut BTreeMap<String, (Vec<String>, Range<usize>)>) {
    let Some((path, next)) = path(tokens, 2) else {
        return;
    };
    if !starts(&tokens[next..], &["as", "enum"]) {
        return;
    }
    if let Some(body) = group(tokens, next + 2) {
        let end = tokens[next + 2 + body.len()].end;
        types.insert(
            path.last().cloned().unwrap_or_default().to_lowercase(),
            (texts(body), tokens[0].start..end),
        );
    }
}

/// One column or one constraint of a table.
fn read_item(item: &[Token], table: &mut Table) {
    let Some(first) = item.first() else {
        return;
    };
    let is_index = (first.is("key") || first.is("index"))
        && (1..3).any(|i| {
            item.get(i).is_some_and(|token| token.is("("))
                && item.get(i + 1).is_some_and(Token::is_name)
        });
    let is_constraint = [
        "constraint",
        "primary",
        "foreign",
        "unique",
        "check",
        "exclude",
        "fulltext",
        "spatial",
        "like",
    ]
    .iter()
    .any(|word| first.is(word));
    if is_index {
        return;
    }
    if is_constraint {
        read_constraint(item, table);
        return;
    }
    if !first.is_name() {
        return;
    }
    let mut column = Column {
        name: first.text.clone(),
        at: first.start..item[item.len() - 1].end,
        ..Column::default()
    };
    if let Some((path, next)) = path(item, 1) {
        column.ty = path.last().cloned().unwrap_or_default().to_lowercase();
        if let Some(arguments) = group(item, next) {
            column.size = arguments
                .first()
                .map(|t| t.text.clone())
                .unwrap_or_default();
            if column.ty == "enum" {
                column.values = texts(arguments);
            }
        }
    }
    column.comment = comment(item);
    let mut depth = 0;
    for (index, token) in item.iter().enumerate() {
        depth += i32::from(token.is("(")) - i32::from(token.is(")"));
        // Not inside a check, where these words can be one side of a choice.
        if depth == 0 {
            column.required |= starts(&item[index..], &["not", "null"]);
            column.unique |= index > 0 && token.is("unique");
        }
        if token.is("references") {
            (column.target, column.target_column) = reference(&item[index..]);
        }
    }
    if item
        .windows(2)
        .any(|pair| starts(pair, &["primary", "key"]))
    {
        table.primary = vec![column.name.clone()];
        column.required = true;
    }
    table.columns.push(column);
    read_checks(item, table);
}

/// `ALTER COLUMN placed_at TYPE timestamp`.
fn read_column_type(item: &[Token], table: &mut Table) {
    let Some(name) = item
        .get(2)
        .filter(|_| item.get(3).is_some_and(|t| t.is("type")))
    else {
        return;
    };
    let ty = path(item, 4).and_then(|(path, _)| path.last().cloned());
    if let Some((column, ty)) = table.column(&name.text).zip(ty) {
        column.ty = ty.to_lowercase();
        column.at = item[0].start..item[item.len() - 1].end;
    }
}

/// `PRIMARY KEY (id)`, `FOREIGN KEY (customer_id) REFERENCES customers (id)`, or a check.
fn read_constraint(item: &[Token], table: &mut Table) {
    for index in 0..item.len() {
        let rest = &item[index..];
        let is_primary = starts(rest, &["primary", "key"]);
        let is_unique = rest[0].is("unique");
        if !is_primary && !is_unique && !starts(rest, &["foreign", "key"]) {
            continue;
        }
        // SQL Server puts CLUSTERED before the columns, and MySQL a name.
        let Some(columns) = (1..5).find_map(|i| group(rest, i)) else {
            continue;
        };
        let columns: Vec<String> = columns
            .iter()
            .filter(|token| token.is_name() && !token.is("asc") && !token.is("desc"))
            .map(|token| token.text.clone())
            .collect();
        if is_primary {
            for name in &columns {
                table
                    .column(name)
                    .into_iter()
                    .for_each(|c| c.required = true);
            }
            table.primary = columns;
        } else if let [name] = &columns[..] {
            // Lattice has no word for a key of several columns.
            if is_unique {
                table.column(name).into_iter().for_each(|c| c.unique = true);
                continue;
            }
            let at = rest.iter().position(|token| token.is("references"));
            let (target, target_column) = at.map(|at| reference(&rest[at..])).unwrap_or_default();
            let at = item[0].start..item[item.len() - 1].end;
            if let Some(column) = table.column(name) {
                column.target = target;
                column.target_column = target_column;
                column.at = at;
            }
        }
    }
    read_checks(item, table);
}

/// The table and column of `REFERENCES customers (id)`.
fn reference(tokens: &[Token]) -> (Option<String>, Option<String>) {
    let Some((path, next)) = path(tokens, 1) else {
        return (None, None);
    };
    let column = group(tokens, next).and_then(<[Token]>::first);
    (path.last().cloned(), column.map(|token| token.text.clone()))
}

/// `CHECK (status IN ('pending', 'paid'))`, also as PostgreSQL rewrites it, with `= ANY (ARRAY[…])`.
fn read_checks(item: &[Token], table: &mut Table) {
    for index in 0..item.len() {
        let Some(check) = item[index]
            .is("check")
            .then(|| group(item, index + 1))
            .flatten()
        else {
            continue;
        };
        let says = |word: &str| check.iter().any(|token| token.is(word));
        if !(says("in") || says("any")) || ["and", "or", "not"].iter().any(|word| says(word)) {
            continue;
        }
        let Some(name) = check.iter().find(|token| token.is_name()) else {
            continue;
        };
        if let Some(column) = table.column(&name.text) {
            column.values = texts(check);
            column.values_at = Some(item[0].start..item[item.len() - 1].end);
        }
    }
}

/// `COMMENT 'text'` or `COMMENT='text'`.
fn comment(tokens: &[Token]) -> Option<(String, Range<usize>)> {
    let at = tokens.iter().position(|token| token.is("comment"))?;
    let text = tokens[at + 1..]
        .iter()
        .take(2)
        .find(|token| token.kind == Kind::Text)?;
    described(&text.text, tokens[at].start..text.end)
}

fn described(text: &str, at: Range<usize>) -> Option<(String, Range<usize>)> {
    let text = text.trim();
    (!text.is_empty()).then(|| (text.to_string(), at))
}

fn texts(tokens: &[Token]) -> Vec<String> {
    tokens
        .iter()
        .filter(|token| token.kind == Kind::Text)
        .map(|token| token.text.clone())
        .collect()
}

fn starts(tokens: &[Token], words: &[&str]) -> bool {
    tokens.len() >= words.len() && tokens.iter().zip(words).all(|(token, word)| token.is(word))
}

/// The parts of a dotted name such as `public.orders`, and the index after it.
fn path(tokens: &[Token], mut at: usize) -> Option<(Vec<String>, usize)> {
    let mut parts = Vec::new();
    loop {
        let token = tokens.get(at).filter(|token| token.is_name())?;
        parts.push(token.text.clone());
        at += 1;
        if !tokens.get(at).is_some_and(|token| token.is(".")) {
            return Some((parts, at));
        }
        at += 1;
    }
}

/// What stands between the bracket at `open` and the one that closes it.
fn group(tokens: &[Token], open: usize) -> Option<&[Token]> {
    if !tokens.get(open)?.is("(") {
        return None;
    }
    let mut depth = 0;
    for (index, token) in tokens.iter().enumerate().skip(open) {
        if token.is("(") {
            depth += 1;
        } else if token.is(")") {
            depth -= 1;
            if depth == 0 {
                return Some(&tokens[open + 1..index]);
            }
        }
    }
    None
}

/// Splits at the commas that are not inside brackets.
fn items(tokens: &[Token]) -> Vec<&[Token]> {
    let mut depth = 0;
    tokens
        .split(|token| {
            if token.is("(") {
                depth += 1;
            } else if token.is(")") {
                depth -= 1;
            }
            depth == 0 && token.is(",")
        })
        .collect()
}

fn tokens(text: &str) -> Vec<Token> {
    // Only MySQL quotes names with backticks and escapes quotes with a backslash.
    let backslash_escapes = text.contains('`');
    let mut tokens: Vec<Token> = Vec::new();
    let mut statement = 0;
    let mut at = 0;
    while let Some(first) = text[at..].chars().next() {
        let rest = &text[at..];
        let start = at;
        let (kind, value) = match first {
            _ if first.is_whitespace() => {
                at += first.len_utf8();
                continue;
            }
            _ if rest.starts_with("--") => {
                at += rest.find('\n').unwrap_or(rest.len());
                continue;
            }
            _ if rest.starts_with("/*") => {
                at += rest.find("*/").map_or(rest.len(), |end| end + 2);
                continue;
            }
            '\'' => {
                let (value, length) = quoted(rest, '\'', backslash_escapes);
                at += length;
                (Kind::Text, value)
            }
            '"' | '`' => {
                let (value, length) = quoted(rest, first, false);
                at += length;
                (Kind::Name, value)
            }
            '[' if bracketed(rest).is_some() => {
                let name = bracketed(rest).unwrap_or_default();
                at += name.len() + 2;
                (Kind::Name, name.to_string())
            }
            '$' if dollar_quote(rest).is_some() => {
                // The body of a PostgreSQL function.
                at += dollar_quote(rest).unwrap_or(rest.len());
                continue;
            }
            _ if first.is_alphanumeric() || first == '_' => {
                let end = rest
                    .find(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
                    .unwrap_or(rest.len());
                at += end;
                (Kind::Word, rest[..end].to_string())
            }
            _ => {
                at += first.len_utf8();
                (Kind::Symbol, first.to_string())
            }
        };
        tokens.push(Token {
            kind,
            text: value,
            start,
            end: at,
        });
        if first == ';' {
            // The rows of a PostgreSQL dump follow as plain text, up to a line that holds `\.`.
            if starts(&tokens[statement..], &["copy"])
                && tokens[statement..].iter().any(|token| token.is("stdin"))
            {
                at += text[at..]
                    .find("\n\\.")
                    .map_or(text.len() - at, |end| end + 3);
            }
            statement = tokens.len();
        }
    }
    tokens
}

/// The text in quotes at the start of `rest`, where a doubled quote stands for one, and its length.
fn quoted(rest: &str, quote: char, backslash_escapes: bool) -> (String, usize) {
    let mut value = String::new();
    let mut characters = rest.char_indices().skip(1).peekable();
    while let Some((at, character)) = characters.next() {
        if character == quote {
            if characters.next_if(|(_, next)| *next == quote).is_none() {
                return (value, at + 1);
            }
            value.push(quote);
        } else if character == '\\' && backslash_escapes {
            value.extend(characters.next().map(|(_, escaped)| escaped));
        } else {
            value.push(character);
        }
    }
    (value, rest.len())
}

/// `[Order Items]`, as SQL Server quotes a name, but not the `[]` or `[3]` of a PostgreSQL array.
fn bracketed(rest: &str) -> Option<&str> {
    let name = &rest[1..rest.find(']')?];
    (name.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | ' ')))
    .then_some(name)
}

/// The length of `$$…$$` or `$tag$…$tag$` at the start of `rest`.
fn dollar_quote(rest: &str) -> Option<usize> {
    let tag = &rest[..rest[1..].find('$')? + 2];
    if !tag[1..tag.len() - 1]
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_')
    {
        return None;
    }
    Some(rest[tag.len()..].find(tag)? + 2 * tag.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(sql: &str) -> Document {
        Document {
            id: "doc:shop.sql".to_string(),
            source: "shop.sql".to_string(),
            text: sql.to_string(),
            line_starts: super::super::line_starts(sql),
        }
    }

    fn draft(sql: &str) -> Vec<String> {
        let mut candidates = BTreeMap::new();
        collect_sql_candidates(&[document(sql)], &mut candidates);
        candidates
            .into_values()
            .map(|item| {
                assert!(!item.type_conflict, "{}", item.id);
                let more = item.ty.unwrap_or(item.values.join(","));
                let required = if item.required { " required" } else { "" };
                let unique = if item.unique { " unique" } else { "" };
                format!("{} {more}{required}{unique}", item.id)
                    .trim()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn a_table_of_two_references_is_a_relation_and_the_tables_are_named() {
        let sql = "CREATE TABLE sales.orders (order_no int PRIMARY KEY, PlacedAt text);
CREATE TABLE products (id int PRIMARY KEY);
CREATE TABLE order_products (order_no int REFERENCES sales.orders, product_id int REFERENCES products);
CREATE TABLE prices (product_id int REFERENCES products, day date, PRIMARY KEY (product_id, day));
ALTER TABLE sales.orders ALTER COLUMN PlacedAt TYPE timestamp;";
        let found = draft(sql);
        assert_eq!(
            found,
            [
                "attribute:Order:placed_at datetime",
                "attribute:Price:day date required",
                "class:Order",
                "class:Price",
                "class:Product",
                "relation:Order:products:Product",
                "relation:Price:product:Product  required",
                "relation:Product:orders:Order",
                "relation:Product:prices:Price",
            ]
        );
        let ids = found.iter().filter_map(|item| item.split(' ').next());
        let (text, without_key) = tables_text(&[document(sql)], &ids.collect());
        assert_eq!(without_key, ["prices"]);
        assert_eq!(
            text.unwrap(),
            "tables:
  Order:
    columns: {placed_at: PlacedAt}
    id: order_no
    links:
      products: {from: order_no, to: product_id, table: order_products}
    table: sales.orders
  Product: {table: products}
"
        );
    }

    #[test]
    fn a_postgres_dump_is_read_past_its_rows_and_functions() {
        let found = draft(
            r#"
CREATE FUNCTION public.touch() RETURNS trigger AS $$ BEGIN; CREATE TABLE no (a int); $$;
CREATE TYPE public.order_status AS ENUM ('pending', 'paid');
CREATE TABLE public.customers (
    id integer NOT NULL,
    "fullName" character varying(80) NOT NULL DEFAULT 'x, y'::character varying,
    tier text,
    tags text[] CHECK (tags IS NOT NULL OR id > 1),
    CONSTRAINT tier_check CHECK (((tier)::text = ANY ((ARRAY['gold'::text, 'basic'::text])::text[])))
);
COMMENT ON TABLE public.customers IS 'A person who''s buying.';
COPY public.customers (id, "fullName") FROM stdin;
1	it's CREATE TABLE nope (a int);
\.
CREATE TABLE public.orders (
    id bigint NOT NULL,
    customer_id integer,
    status public.order_status DEFAULT 'pending'::public.order_status,
    total numeric(10,2) UNIQUE,
    placed_at timestamp with time zone
);
COMMENT ON COLUMN public.orders.total IS 'With tax.';
ALTER TABLE ONLY public.orders ADD CONSTRAINT orders_pkey PRIMARY KEY (id);
ALTER TABLE ONLY public.orders
    ADD CONSTRAINT fk FOREIGN KEY (customer_id) REFERENCES public.customers(id) ON DELETE CASCADE;
"#,
        );
        assert_eq!(
            found,
            [
                "attribute:Customer:full_name string required",
                "attribute:Customer:tags string",
                "attribute:Customer:tier string",
                "attribute:Order:placed_at datetime",
                "attribute:Order:status string",
                "attribute:Order:total decimal unique",
                "class:Customer",
                "class:Order",
                "description:Customer A person who's buying.",
                "description:Order.total With tax.",
                "relation:Customer:orders:Order",
                "relation:Order:customer:Customer",
                "values:Customer.tier gold,basic",
                "values:Order.status pending,paid",
            ]
        );
    }

    #[test]
    fn mysql_sqlite_and_sql_server_dumps_are_read() {
        let found = draft(
            r"
CREATE TABLE `orders` (
  `order_no` int(11) NOT NULL AUTO_INCREMENT,
  `active` tinyint(1) DEFAULT '1',
  `size` enum('small','large') COMMENT 'It\'s the box',
  `buyer` int DEFAULT NULL,
  PRIMARY KEY (`order_no`),
  KEY `by_buyer` (`buyer`),
  UNIQUE KEY `one` (`active`),
  UNIQUE KEY `two` (`size`,`buyer`),
  CONSTRAINT `fk` FOREIGN KEY (`buyer`) REFERENCES `buyers` (`id`)
) ENGINE=InnoDB COMMENT='What was bought';
INSERT INTO `orders` VALUES (1,'it\'s');
CREATE TABLE buyers (id INTEGER PRIMARY KEY, key text, joined DATE);",
        );
        assert_eq!(
            found,
            [
                "attribute:Buyer:joined date",
                "attribute:Buyer:key string",
                "attribute:Order:active boolean unique",
                "attribute:Order:size string",
                "class:Buyer",
                "class:Order",
                "description:Order What was bought",
                "description:Order.size It's the box",
                "relation:Buyer:orders:Order",
                "relation:Order:buyer:Buyer",
                "values:Order.size small,large",
            ]
        );
        assert_eq!(
            draft("CREATE TABLE [dbo].[Order Items] ([Id] [int] NOT NULL, [Qty] [int], CONSTRAINT [PK] PRIMARY KEY CLUSTERED ([Id] ASC))\nGO\nCREATE TABLE [dbo].[Notes] ([Body] [nvarchar](max) CHECK (Body NOT IN ('x')), [OrderItemId] [int] REFERENCES [dbo].[Order Items]([Id]))\nGO"),
            [
                "attribute:Note:body string",
                "attribute:OrderItem:qty integer",
                "class:Note",
                "class:OrderItem",
                "relation:Note:order_item:OrderItem",
                "relation:OrderItem:notes:Note",
            ]
        );
    }

    #[test]
    fn names_in_capitals_are_read_as_words() {
        assert_eq!(
            draft("CREATE TABLE BUYERS (ID NUMBER(10) PRIMARY KEY, FULL_NAME VARCHAR2(80)); CREATE TABLE SALES (BUYER_ID NUMBER(10) REFERENCES BUYERS);"),
            [
                "attribute:Buyer:full_name string",
                "class:Buyer",
                "class:Sale",
                "relation:Buyer:sales:Sale",
                "relation:Sale:buyer:Buyer",
            ]
        );
    }

    #[test]
    fn broken_sql_proposes_nothing_and_never_panics() {
        for sql in [
            "",
            "CREATE TABLE",
            "CREATE TABLE t",
            "CREATE TABLE t (",
            "CREATE TABLE t (a int",
            "CREATE TABLE t AS SELECT 1",
            "CREATE TYPE t AS ENUM",
            "CREATE TYPE t AS ENUM ('a",
            "ALTER TABLE",
            "ALTER TABLE t",
            "COMMENT ON",
            "COMMENT ON TABLE t IS",
            "$",
            "$é$",
            "[",
            "'",
            "/*",
        ] {
            assert!(draft(sql).is_empty(), "{sql}");
        }
        assert_eq!(draft("CREATE TABLE t (, a, CHECK, PRIMARY KEY);").len(), 2);
    }
}
