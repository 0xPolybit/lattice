//! CSV, JSON, and SQLite import on the validated record write path.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use serde::de::{Error as _, MapAccess, SeqAccess, Visitor};
use serde::Deserializer as _;
use serde_json::Value;
use time::OffsetDateTime;

use super::{ImportWriter, RecordError, RecordEvent, RecordOperation, StoreError};
use crate::query::{self, AttributeInfo, ClassInfo, RelationInfo};
use crate::schema::Schema;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImportMode {
    Fail,
    Skip,
}

#[derive(Debug)]
pub(crate) struct ImportRow {
    pub number: usize,
    pub result: Result<Vec<RecordEvent>, String>,
}

#[derive(Debug)]
pub(crate) struct ImportReport {
    pub imported_rows: usize,
    /// Rows left out because their record was merged into another.
    pub merged_rows: usize,
    pub row_errors: Vec<(usize, String)>,
    pub terminal_error: Option<RecordError>,
    pub warnings: Vec<String>,
}

/// What reading an input file found besides its rows.
#[derive(Debug)]
pub(crate) struct ParsedImport {
    pub terminal_error: Option<RecordError>,
    pub warnings: BTreeSet<String>,
}

#[derive(Debug)]
pub(crate) struct AppendImportReport {
    pub imported_rows: usize,
    pub row_errors: Vec<(usize, String)>,
    pub stopped_on_error: bool,
    pub merged_rows: usize,
    /// The rows that merges left out.
    pub skipped: Vec<String>,
    /// The links that merges moved, each said once.
    pub redirected: BTreeSet<String>,
}

#[derive(Debug)]
struct Members {
    attributes: BTreeMap<String, AttributeInfo>,
    relations: BTreeMap<String, RelationInfo>,
}

struct EventContext<'a> {
    /// Where rows come from, up to the row number: `customers.csv#`.
    origin: String,
    class_name: &'a str,
    id_column: &'a str,
    mappings: &'a BTreeMap<String, String>,
    members: &'a Members,
}

#[cfg(not(feature = "sqlite"))]
pub(crate) const NO_SQLITE: &str =
    "this build of lattice cannot read SQLite databases; build it with --features sqlite";
#[cfg(not(feature = "postgres"))]
pub(crate) const NO_POSTGRES: &str =
    "this build of lattice cannot read PostgreSQL databases; build it with --features postgres";

pub(super) enum Cell {
    Csv(String),
    Json(Value),
}

#[derive(Debug)]
enum JsonImportItem {
    Object(Vec<(String, Value)>),
    NonObject,
}

#[derive(Debug, Clone, Copy)]
struct CsvQuoteIssue {
    prefix_bytes: u64,
    row: usize,
    kind: CsvQuoteIssueKind,
}

#[derive(Debug, Clone, Copy)]
enum CsvQuoteIssueKind {
    UnterminatedQuote,
    TextAfterQuote,
}

/// The extensions of a SQLite database file.
const SQLITE_EXTENSIONS: [&str; 3] = ["db", "sqlite", "sqlite3"];

/// How a command names an environment variable that holds the address of a PostgreSQL database.
pub(crate) const VARIABLE: &str = "env:";

/// Whether a command names a PostgreSQL server, in an environment variable or by its address, which is
/// refused with the reason when it is opened.
pub(crate) fn is_server(path: &Path) -> bool {
    path.to_str().is_some_and(|path| {
        [VARIABLE, "postgres://", "postgresql://"]
            .iter()
            .any(|start| path.starts_with(start))
    })
}

/// Whether a file name is that of a SQLite database.
pub(crate) fn is_database(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            SQLITE_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}

/// Import one CSV, JSON array, or `table` of a SQLite database. Valid rows are appended as one batch while holding the same
/// project lock as ordinary writes. A parse error after valid input preserves its valid prefix.
#[allow(clippy::too_many_arguments)]
pub(crate) fn import_file(
    project_dir: &Path,
    schema: &Schema,
    file_path: &Path,
    table: Option<&str>,
    class_name: &str,
    id_column: &str,
    mappings: &BTreeMap<String, String>,
    mode: ImportMode,
) -> Result<ImportReport, StoreError> {
    let class = importable_class(schema, class_name).map_err(StoreError::Invalid)?;
    let members = members(&class);
    validate_mappings(mappings, &members).map_err(StoreError::Invalid)?;

    let format = file_path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    let is_database = is_database(file_path);
    if table.is_some() && !is_database {
        return Err(StoreError::Invalid(RecordError::at(
            0,
            "a table can only be chosen in a .db, .sqlite, or .sqlite3 file",
        )));
    }
    let mut writer = ImportWriter::new(project_dir, schema, &class, mode);
    let mut add_row = |row| writer.push(row);
    let parsed = match format.as_deref() {
        Some("csv") => parse_csv(
            file_path,
            class_name,
            id_column,
            mappings,
            &members,
            &mut add_row,
        )?,
        Some("json") => parse_json(
            file_path,
            class_name,
            id_column,
            mappings,
            &members,
            &mut add_row,
        )?,
        #[cfg(feature = "sqlite")]
        _ if is_database => parse_sqlite(
            file_path,
            table,
            class_name,
            id_column,
            mappings,
            &members,
            &mut add_row,
        )?,
        #[cfg(not(feature = "sqlite"))]
        _ if is_database => return Err(StoreError::Invalid(RecordError::at(0, NO_SQLITE))),
        _ => {
            return Err(StoreError::Invalid(RecordError::at(
                0,
                "import supports .csv, .json, .db, .sqlite, and .sqlite3 files",
            )))
        }
    };

    finish_import(writer, parsed)
}

fn finish_import(
    writer: ImportWriter<'_>,
    parsed: ParsedImport,
) -> Result<ImportReport, StoreError> {
    let ParsedImport {
        terminal_error,
        warnings,
    } = parsed;
    if terminal_error
        .as_ref()
        .is_some_and(|error| error.kind == super::RecordErrorKind::Io || error.line == 0)
    {
        return Ok(ImportReport {
            imported_rows: 0,
            merged_rows: 0,
            row_errors: Vec::new(),
            terminal_error,
            warnings: warnings.into_iter().collect(),
        });
    }

    let appended = writer.publish()?;
    let terminal_error = if appended.stopped_on_error {
        None
    } else {
        terminal_error
    };
    let mut warnings: Vec<String> = warnings.into_iter().collect();
    warnings.extend(appended.skipped);
    warnings.extend(appended.redirected);
    Ok(ImportReport {
        imported_rows: appended.imported_rows,
        merged_rows: appended.merged_rows,
        row_errors: appended.row_errors,
        terminal_error,
        warnings,
    })
}

fn importable_class(schema: &Schema, class_name: &str) -> Result<ClassInfo, RecordError> {
    let class = query::class(schema, class_name).map_err(super::query::unknown_class)?;
    if class.is_abstract {
        return Err(RecordError::at(
            0,
            format!("cannot import records into abstract class '{class_name}'"),
        ));
    }
    Ok(class)
}

fn members(class: &ClassInfo) -> Members {
    let mut attributes = BTreeMap::new();
    for attribute in &class.attributes {
        attributes
            .entry(attribute.name.clone())
            .or_insert_with(|| attribute.clone());
    }
    let mut relations = BTreeMap::new();
    for relation in &class.relations {
        relations
            .entry(relation.name.clone())
            .or_insert_with(|| relation.clone());
    }
    Members {
        attributes,
        relations,
    }
}

fn validate_mappings(
    mappings: &BTreeMap<String, String>,
    members: &Members,
) -> Result<(), RecordError> {
    let mut targets = BTreeSet::new();
    for (source, target) in mappings {
        if source.is_empty() || target.is_empty() {
            return Err(RecordError::at(
                0,
                "each --map value must have a non-empty COLUMN=NAME pair",
            ));
        }
        if !members.attributes.contains_key(target) && !members.relations.contains_key(target) {
            return Err(RecordError::at(
                0,
                format!(
                    "--map target '{target}' is not an attribute or relation of the imported class"
                ),
            ));
        }
        if !targets.insert(target) {
            return Err(RecordError::at(
                0,
                format!("more than one input column maps to '{target}'"),
            ));
        }
    }
    Ok(())
}

fn parse_csv(
    path: &Path,
    class_name: &str,
    id_column: &str,
    mappings: &BTreeMap<String, String>,
    members: &Members,
    add_row: &mut dyn FnMut(ImportRow),
) -> Result<ParsedImport, StoreError> {
    let mut file = File::open(path).map_err(|error| {
        StoreError::Io(RecordError::io(
            0,
            format!("cannot read {}: {error}", path.display()),
        ))
    })?;
    let quote_issue =
        find_unterminated_csv_quote(&mut BufReader::new(&mut file)).map_err(|error| {
            StoreError::Io(RecordError::io(
                0,
                format!("cannot read {}: {error}", path.display()),
            ))
        })?;
    file.seek(SeekFrom::Start(0)).map_err(|error| {
        StoreError::Io(RecordError::io(
            0,
            format!("cannot rewind {}: {error}", path.display()),
        ))
    })?;
    if quote_issue.is_some_and(|issue| issue.prefix_bytes == 0) {
        let issue = quote_issue.expect("the issue was checked above");
        return Ok(ParsedImport {
            terminal_error: Some(RecordError::at(0, csv_issue_message(issue.kind, true))),
            warnings: BTreeSet::new(),
        });
    }
    let input: Box<dyn Read> = match quote_issue {
        Some(issue) => Box::new(file.take(issue.prefix_bytes)),
        None => Box::new(file),
    };
    let mut input = BufReader::new(input);
    let has_bom = input
        .fill_buf()
        .map_err(|error| {
            StoreError::Io(RecordError::io(
                0,
                format!("cannot read {}: {error}", path.display()),
            ))
        })?
        .starts_with(&[0xef, 0xbb, 0xbf]);
    if has_bom {
        input.consume(3);
    }
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(false)
        .from_reader(input);
    let headers = match reader.headers() {
        Ok(headers) => headers.clone(),
        Err(error) => {
            return Ok(ParsedImport {
                terminal_error: Some(csv_error(1, error)),
                warnings: BTreeSet::new(),
            })
        }
    };
    let header_names = headers
        .iter()
        .enumerate()
        .map(|(index, header)| {
            let header = if index == 0 {
                header.strip_prefix('\u{feff}').unwrap_or(header)
            } else {
                header
            };
            header.to_string()
        })
        .collect::<Vec<_>>();

    let mut seen = BTreeSet::new();
    if let Some(duplicate) = header_names
        .iter()
        .find(|header| header.is_empty() || !seen.insert((*header).clone()))
    {
        return Ok(ParsedImport {
            terminal_error: Some(RecordError::at(
                0,
                if duplicate.is_empty() {
                    "CSV headers must not be empty"
                } else {
                    "CSV headers must be unique"
                },
            )),
            warnings: BTreeSet::new(),
        });
    }
    if let Err(message) = validate_columns("CSV", &header_names, id_column, mappings, members) {
        return Ok(ParsedImport {
            terminal_error: Some(RecordError::at(0, message)),
            warnings: BTreeSet::new(),
        });
    }

    let mut terminal_error = None;
    let mut warnings = BTreeSet::new();
    let context = EventContext {
        origin: format!("{}#", path.to_string_lossy()),
        class_name,
        id_column,
        mappings,
        members,
    };
    for (index, row) in reader.records().enumerate() {
        let number = index + 1;
        let record = match row {
            Ok(record) => record,
            Err(error) => {
                terminal_error = Some(csv_error(number, error));
                break;
            }
        };
        let fields = header_names
            .iter()
            .enumerate()
            .map(|(column, name)| {
                (
                    name.clone(),
                    Cell::Csv(
                        record
                            .get(column)
                            .expect("CSV row matches its header width")
                            .to_string(),
                    ),
                )
            })
            .collect();
        add_row(ImportRow {
            number,
            result: make_events(fields, number, &context, &mut warnings, false),
        });
    }
    if terminal_error.is_none() {
        if let Some(issue) = quote_issue {
            terminal_error = Some(RecordError::at(
                issue.row,
                csv_issue_message(issue.kind, false),
            ));
        }
    }
    Ok(ParsedImport {
        terminal_error,
        warnings,
    })
}

/// Checks the columns that every row of a CSV file or a table shares.
fn validate_columns(
    input: &str,
    columns: &[String],
    id_column: &str,
    mappings: &BTreeMap<String, String>,
    members: &Members,
) -> Result<(), String> {
    let has = |name: &str| columns.iter().any(|column| column == name);
    if !has(id_column) {
        return Err(format!("{input} is missing id column '{id_column}'"));
    }
    if let Some(source) = mappings.keys().find(|source| !has(source)) {
        return Err(format!("{input} is missing mapped input column '{source}'"));
    }
    validate_column_collisions(
        columns.iter().map(String::as_str),
        id_column,
        mappings,
        members,
    )
}

/// Opens a SQLite database read-only, with the names of its tables and views.
#[cfg(feature = "sqlite")]
pub(crate) fn open_sqlite(path: &Path) -> rusqlite::Result<(rusqlite::Connection, Vec<String>)> {
    use rusqlite::{Connection, OpenFlags};

    let database = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let tables = database
        .prepare(
            "SELECT name FROM sqlite_schema WHERE type IN ('table', 'view') \
             AND name NOT LIKE 'sqlite!_%' ESCAPE '!' ORDER BY name",
        )?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    Ok((database, tables))
}

/// Reads one table or view of a SQLite database, which is opened read-only.
#[cfg(feature = "sqlite")]
fn parse_sqlite(
    path: &Path,
    table: Option<&str>,
    class_name: &str,
    id_column: &str,
    mappings: &BTreeMap<String, String>,
    members: &Members,
    add_row: &mut dyn FnMut(ImportRow),
) -> Result<ParsedImport, StoreError> {
    let cannot_read = |error: rusqlite::Error| {
        StoreError::Io(RecordError::io(
            0,
            format!("cannot read {}: {error}", path.display()),
        ))
    };
    let invalid = |message: String| StoreError::Invalid(RecordError::at(0, message));

    let (database, tables) = open_sqlite(path).map_err(cannot_read)?;
    let choices = if tables.is_empty() {
        "the database has no tables".to_string()
    } else {
        format!("the database has: {}", tables.join(", "))
    };
    let Some(table) = table else {
        return Err(invalid(format!("choose a table with --table; {choices}")));
    };
    // SQLite ignores the case of a table name.
    let Some(table) = tables.iter().find(|name| name.eq_ignore_ascii_case(table)) else {
        return Err(invalid(format!("no table '{table}'; {choices}")));
    };

    let mut statement = database
        .prepare(&format!("SELECT * FROM \"{}\"", table.replace('"', "\"\"")))
        .map_err(cannot_read)?;
    let columns: Vec<String> = statement.column_names().map(str::to_string).collect();
    validate_columns(
        &format!("table '{table}'"),
        &columns,
        id_column,
        mappings,
        members,
    )
    .map_err(invalid)?;

    let context = EventContext {
        origin: format!("{}#table={table}&", path.to_string_lossy()),
        class_name,
        id_column,
        mappings,
        members,
    };
    let mut warnings = BTreeSet::new();
    let mut terminal_error = None;
    let mut rows = statement.query([]).map_err(cannot_read)?;
    for number in 1.. {
        let row = match rows.next() {
            Ok(Some(row)) => row,
            Ok(None) => break,
            Err(error) => {
                terminal_error = Some(RecordError::io(
                    number,
                    format!("cannot read table '{table}': {error}"),
                ));
                break;
            }
        };
        let fields = columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let target = mappings.get(column).unwrap_or(column);
                let attribute = members.attributes.get(target);
                let is_used = attribute.is_some()
                    || members.relations.contains_key(target)
                    || column == id_column;
                let text = if is_used {
                    let value = row.get_ref(index).map_err(|error| error.to_string())?;
                    sqlite_text(value, attribute.map(|attribute| attribute.ty.as_str()))
                        .map_err(|problem| format!("column '{column}' {problem}"))?
                } else {
                    String::new()
                };
                Ok((column.clone(), Cell::Csv(text)))
            })
            .collect::<Result<Vec<_>, String>>();
        add_row(ImportRow {
            number,
            result: fields
                .and_then(|fields| make_events(fields, number, &context, &mut warnings, false)),
        });
    }
    Ok(ParsedImport {
        terminal_error,
        warnings,
    })
}

/// A SQLite value as the text a CSV cell would hold. SQLite has no boolean or datetime type, so
/// those are read from how they are usually stored.
#[cfg(feature = "sqlite")]
pub(super) fn sqlite_text(
    value: rusqlite::types::ValueRef<'_>,
    ty: Option<&str>,
) -> Result<String, String> {
    use rusqlite::types::ValueRef;

    match value {
        ValueRef::Null => Ok(String::new()),
        ValueRef::Integer(number @ (0 | 1)) if ty == Some("boolean") => {
            Ok((number == 1).to_string())
        }
        ValueRef::Integer(number) => Ok(number.to_string()),
        ValueRef::Real(number) => Ok(format!("{number:?}")),
        ValueRef::Text(text) => {
            let text = std::str::from_utf8(text)
                .map_err(|_| "holds text that is not UTF-8".to_string())?;
            Ok(if ty == Some("datetime") {
                sqlite_datetime(text)
            } else {
                text.to_string()
            })
        }
        ValueRef::Blob(_) => Err("holds binary data, which cannot be imported".to_string()),
    }
}

/// Writes SQLite's `2026-12-05 09:00:00` as `2026-12-05T09:00:00Z`. SQLite's own date functions
/// read a time without an offset as UTC. Any other text is left for the record check to judge.
#[cfg(feature = "sqlite")]
pub(super) fn sqlite_datetime(text: &str) -> String {
    let (Some(date), Some(separator), Some(time)) =
        (text.get(..10), text.get(10..11), text.get(11..))
    else {
        return text.to_string();
    };
    if !matches!(separator, " " | "T") {
        return text.to_string();
    }
    let has_offset = time.contains(['Z', 'z', '+', '-']);
    format!("{date}T{time}{}", if has_offset { "" } else { "Z" })
}

fn csv_error(row: usize, error: csv::Error) -> RecordError {
    let message = format!("invalid CSV input: {error}");
    if error.is_io_error() {
        RecordError::io(row, message)
    } else {
        RecordError::at(row, message)
    }
}

fn csv_issue_message(kind: CsvQuoteIssueKind, header: bool) -> &'static str {
    match (kind, header) {
        (CsvQuoteIssueKind::UnterminatedQuote, true) => {
            "unterminated quoted field in the CSV header"
        }
        (CsvQuoteIssueKind::UnterminatedQuote, false) => "unterminated quoted field in CSV record",
        (CsvQuoteIssueKind::TextAfterQuote, true) => {
            "unexpected text after a closing quote in the CSV header"
        }
        (CsvQuoteIssueKind::TextAfterQuote, false) => {
            "unexpected text after a closing quote in CSV record"
        }
    }
}

fn find_unterminated_csv_quote(reader: &mut impl Read) -> std::io::Result<Option<CsvQuoteIssue>> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum State {
        FieldStart,
        Unquoted,
        Quoted,
        AfterQuote,
    }

    struct Scanner {
        state: State,
        offset: u64,
        record_start: u64,
        completed_records: usize,
        record_has_content: bool,
        pending_cr: bool,
    }

    impl Scanner {
        fn feed(&mut self, byte: u8) -> Option<CsvQuoteIssue> {
            if self.pending_cr {
                self.pending_cr = false;
                if byte == b'\n' {
                    self.offset += 1;
                    self.record_start = self.offset;
                    return None;
                }
            }
            self.state = match (self.state, byte) {
                (State::FieldStart, b'\r' | b'\n')
                | (State::Unquoted, b'\r' | b'\n')
                | (State::AfterQuote, b'\r' | b'\n') => {
                    if self.record_has_content {
                        self.completed_records += 1;
                    }
                    self.record_start = self.offset + 1;
                    self.record_has_content = false;
                    self.pending_cr = byte == b'\r';
                    State::FieldStart
                }
                (State::FieldStart, b'"') => {
                    self.record_has_content = true;
                    State::Quoted
                }
                (State::FieldStart, b',') => {
                    self.record_has_content = true;
                    State::FieldStart
                }
                (State::FieldStart, _) => {
                    self.record_has_content = true;
                    State::Unquoted
                }
                (State::Unquoted, b',') => State::FieldStart,
                (State::Unquoted, _) => {
                    self.record_has_content = true;
                    State::Unquoted
                }
                (State::Quoted, b'"') => State::AfterQuote,
                (State::Quoted, _) => {
                    self.record_has_content = true;
                    State::Quoted
                }
                (State::AfterQuote, b'"') => State::Quoted,
                (State::AfterQuote, b',') => State::FieldStart,
                (State::AfterQuote, _) => {
                    return Some(CsvQuoteIssue {
                        prefix_bytes: self.record_start,
                        row: self.completed_records,
                        kind: CsvQuoteIssueKind::TextAfterQuote,
                    });
                }
            };
            self.offset += 1;
            None
        }
    }

    let mut scanner = Scanner {
        state: State::FieldStart,
        offset: 0,
        record_start: 0,
        completed_records: 0,
        record_has_content: false,
        pending_cr: false,
    };
    let mut prefix = [0u8; 3];
    let mut prefix_len = 0;
    while prefix_len < prefix.len() {
        let read = reader.read(&mut prefix[prefix_len..])?;
        if read == 0 {
            break;
        }
        prefix_len += read;
    }
    let has_bom = prefix_len == 3 && prefix == [0xef, 0xbb, 0xbf];
    if has_bom {
        scanner.offset = 3;
    } else {
        for byte in &prefix[..prefix_len] {
            if let Some(issue) = scanner.feed(*byte) {
                return Ok(Some(issue));
            }
        }
    }
    let mut buffer = [0u8; 8192];
    loop {
        let length = reader.read(&mut buffer)?;
        if length == 0 {
            break;
        }
        for byte in &buffer[..length] {
            if let Some(issue) = scanner.feed(*byte) {
                return Ok(Some(issue));
            }
        }
    }
    if scanner.state == State::Quoted {
        Ok(Some(CsvQuoteIssue {
            prefix_bytes: scanner.record_start,
            row: scanner.completed_records,
            kind: CsvQuoteIssueKind::UnterminatedQuote,
        }))
    } else {
        Ok(None)
    }
}

fn parse_json(
    path: &Path,
    class_name: &str,
    id_column: &str,
    mappings: &BTreeMap<String, String>,
    members: &Members,
    add_row: &mut dyn FnMut(ImportRow),
) -> Result<ParsedImport, StoreError> {
    let file = File::open(path).map_err(|error| {
        StoreError::Io(RecordError::io(
            0,
            format!("cannot read {}: {error}", path.display()),
        ))
    })?;
    let mut input = BufReader::new(file);
    let has_bom = input
        .fill_buf()
        .map_err(|error| {
            StoreError::Io(RecordError::io(
                0,
                format!("cannot read {}: {error}", path.display()),
            ))
        })?
        .starts_with(&[0xef, 0xbb, 0xbf]);
    if has_bom {
        input.consume(3);
    }
    let mut json_columns = BTreeSet::new();
    let mut warnings = BTreeSet::new();
    let context = EventContext {
        origin: format!("{}#", path.to_string_lossy()),
        class_name,
        id_column,
        mappings,
        members,
    };
    let mut number = 0;
    let mut add_item = |item| {
        number += 1;
        let result = match item {
            JsonImportItem::Object(fields) => {
                for (name, _) in &fields {
                    if !json_columns.contains(name) {
                        json_columns.insert(name.clone());
                    }
                }
                let fields = fields
                    .into_iter()
                    .map(|(name, value)| (name, Cell::Json(value)))
                    .collect();
                make_events(fields, number, &context, &mut warnings, true)
            }
            JsonImportItem::NonObject => Err("each JSON array item must be an object".to_string()),
        };
        add_row(ImportRow { number, result });
    };
    let mut deserializer = serde_json::Deserializer::from_reader(input);
    let parsed = deserializer.deserialize_seq(JsonArrayReader {
        add_item: &mut add_item,
    });
    let terminal_error = match parsed {
        Err(error) => Some(json_error(number + 1, "invalid JSON array", error)),
        Ok(()) => deserializer
            .end()
            .err()
            .map(|error| json_error(number + 1, "unexpected text after JSON array", error)),
    };
    let terminal_error = match terminal_error {
        Some(error) => Some(error),
        None => mappings
            .keys()
            .find(|source| !json_columns.contains(source.as_str()))
            .map(|source| {
                RecordError::at(
                    0,
                    format!("JSON array has no input field for mapped column '{source}'"),
                )
            }),
    };
    Ok(ParsedImport {
        terminal_error,
        warnings,
    })
}

fn json_error(row: usize, context: &str, error: serde_json::Error) -> RecordError {
    let message = format!("{context}: {error}");
    if error.is_io() {
        RecordError::io(row, message)
    } else {
        RecordError::at(row, message)
    }
}

struct JsonArrayReader<'a> {
    add_item: &'a mut dyn FnMut(JsonImportItem),
}

impl<'de> Visitor<'de> for JsonArrayReader<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("an array of JSON objects")
    }

    fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        while let Some(raw) = sequence.next_element::<Box<serde_json::value::RawValue>>()? {
            if raw.get().trim_start().starts_with('{') {
                let object = parse_json_object(raw.get(), 0).map_err(A::Error::custom)?;
                (self.add_item)(JsonImportItem::Object(object.0));
            } else {
                (self.add_item)(JsonImportItem::NonObject);
            }
        }
        Ok(())
    }
}

struct JsonObjectParser(Vec<(String, Value)>);

struct JsonObjectVisitor {
    depth: usize,
}

impl<'de> Visitor<'de> for JsonObjectVisitor {
    type Value = JsonObjectParser;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON object row")
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut fields = Vec::new();
        let mut seen = BTreeSet::new();
        while let Some(name) = map.next_key::<String>()? {
            if !seen.insert(name.clone()) {
                return Err(A::Error::custom(format!(
                    "duplicate JSON key '{name}' in input row"
                )));
            }
            let raw = map.next_value::<Box<serde_json::value::RawValue>>()?;
            let value =
                parse_raw_json_value(raw.get(), self.depth + 1).map_err(A::Error::custom)?;
            fields.push((name, value));
        }
        Ok(JsonObjectParser(fields))
    }
}

struct JsonArrayParser(Vec<Value>);

struct JsonArrayVisitor {
    depth: usize,
}

impl<'de> Visitor<'de> for JsonArrayVisitor {
    type Value = JsonArrayParser;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON array value")
    }

    fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut values = Vec::new();
        while let Some(raw) = sequence.next_element::<Box<serde_json::value::RawValue>>()? {
            values.push(parse_raw_json_value(raw.get(), self.depth + 1).map_err(A::Error::custom)?);
        }
        Ok(JsonArrayParser(values))
    }
}

fn parse_json_object(raw: &str, depth: usize) -> Result<JsonObjectParser, String> {
    let mut deserializer = serde_json::Deserializer::from_str(raw);
    let parsed = deserializer
        .deserialize_map(JsonObjectVisitor { depth })
        .map_err(|error| error.to_string())?;
    deserializer.end().map_err(|error| error.to_string())?;
    Ok(parsed)
}

fn parse_json_array(raw: &str, depth: usize) -> Result<JsonArrayParser, String> {
    let mut deserializer = serde_json::Deserializer::from_str(raw);
    let parsed = deserializer
        .deserialize_seq(JsonArrayVisitor { depth })
        .map_err(|error| error.to_string())?;
    deserializer.end().map_err(|error| error.to_string())?;
    Ok(parsed)
}

fn parse_raw_json_value(raw: &str, depth: usize) -> Result<Value, String> {
    if depth > 128 {
        return Err("JSON values may not be nested more than 128 levels".to_string());
    }
    match raw.trim_start().as_bytes().first() {
        Some(b'{') => parse_json_object(raw, depth)
            .map(|object| Value::Object(object.0.into_iter().collect::<serde_json::Map<_, _>>())),
        Some(b'[') => parse_json_array(raw, depth).map(|array| Value::Array(array.0)),
        _ => serde_json::from_str::<Value>(raw).map_err(|error| error.to_string()),
    }
}

fn make_events(
    fields: Vec<(String, Cell)>,
    row_number: usize,
    context: &EventContext<'_>,
    warnings: &mut BTreeSet<String>,
    validate_columns: bool,
) -> Result<Vec<RecordEvent>, String> {
    if validate_columns {
        validate_column_collisions(
            fields.iter().map(|(name, _)| name.as_str()),
            context.id_column,
            context.mappings,
            context.members,
        )?;
    }

    let mut id = None;
    let mut attributes = BTreeMap::new();
    let mut links = BTreeSet::<(String, String)>::new();

    for (column, cell) in fields {
        if column == context.id_column {
            id = Some(parse_id(&cell)?);
            if let Some(attribute) = context.members.attributes.get(&column) {
                if !matches!(&cell, Cell::Csv(value) if value.is_empty()) {
                    attributes.insert(column.clone(), parse_attribute_cell(&cell, attribute)?);
                }
            }
        }
        let target = context
            .mappings
            .get(&column)
            .map_or(column.as_str(), String::as_str);
        if let Some(attribute) = context.members.attributes.get(target) {
            if matches!(&cell, Cell::Csv(value) if value.is_empty()) {
                continue;
            }
            attributes.insert(target.to_string(), parse_attribute_cell(&cell, attribute)?);
        } else if let Some(relation) = context.members.relations.get(target) {
            if matches!(&cell, Cell::Csv(value) if value.is_empty()) {
                continue;
            }
            for target_id in parse_relation_cell(&cell, relation)? {
                links.insert((target.to_string(), target_id));
            }
        } else if column != context.id_column {
            warnings.insert(format!("ignored unknown input column '{column}'"));
        }
    }

    let id = id.ok_or_else(|| format!("missing id column '{}'", context.id_column))?;
    if id.is_empty() {
        return Err(format!(
            "id column '{}' must not be empty",
            context.id_column
        ));
    }
    let source = format!("import:{}row={row_number}", context.origin);
    let at = OffsetDateTime::now_utc();
    let mut events = Vec::with_capacity(1 + links.len());
    events.push(RecordEvent {
        op: RecordOperation::Put { attrs: attributes },
        class: context.class_name.to_string(),
        id: id.clone(),
        at,
        source: Some(source.clone()),
        valid_from: None,
        valid_to: None,
    });
    for (relation, to) in links {
        events.push(RecordEvent {
            op: RecordOperation::Link { relation, to },
            class: context.class_name.to_string(),
            id: id.clone(),
            at,
            source: Some(source.clone()),
            valid_from: None,
            valid_to: None,
        });
    }
    Ok(events)
}

fn validate_column_collisions<'a>(
    columns: impl IntoIterator<Item = &'a str>,
    id_column: &str,
    mappings: &BTreeMap<String, String>,
    members: &Members,
) -> Result<(), String> {
    let mut claimed = BTreeMap::<String, String>::new();
    for column in columns {
        if column == id_column && members.attributes.contains_key(column) {
            claim_target(&mut claimed, column, column)?;
        }
        let target = mappings.get(column).map_or(column, String::as_str);
        if members.attributes.contains_key(target) || members.relations.contains_key(target) {
            claim_target(&mut claimed, target, column)?;
        }
    }
    Ok(())
}

fn claim_target(
    claimed: &mut BTreeMap<String, String>,
    target: &str,
    source: &str,
) -> Result<(), String> {
    if let Some(previous) = claimed.get(target) {
        if previous != source {
            return Err(format!(
                "input columns '{previous}' and '{source}' both provide '{target}'"
            ));
        }
    } else {
        claimed.insert(target.to_string(), source.to_string());
    }
    Ok(())
}

fn parse_id(cell: &Cell) -> Result<String, String> {
    match cell {
        Cell::Csv(value) if !value.is_empty() => Ok(value.clone()),
        Cell::Csv(_) => Err("id column must not be empty".to_string()),
        Cell::Json(Value::String(value)) if !value.is_empty() => Ok(value.clone()),
        Cell::Json(Value::String(_)) => Err("id column must not be empty".to_string()),
        Cell::Json(_) => Err("JSON id values must be non-empty strings".to_string()),
    }
}

pub(super) fn parse_attribute_cell(
    cell: &Cell,
    attribute: &AttributeInfo,
) -> Result<Value, String> {
    match cell {
        Cell::Json(value) => Ok(value.clone()),
        Cell::Csv(text) if attribute.many => serde_json::from_str(text).map_err(|error| {
            format!(
                "attribute '{}' must contain a JSON array: {error}",
                attribute.name
            )
        }),
        Cell::Csv(text) => match attribute.ty.as_str() {
            "string" | "date" | "datetime" => Ok(Value::String(text.clone())),
            ty if ty == "integer" || ty == "decimal" || ty == "boolean" => {
                serde_json::from_str(text).map_err(|error| {
                    format!(
                        "attribute '{}' has an invalid {ty} value: {error}",
                        attribute.name
                    )
                })
            }
            _ => Ok(Value::String(text.clone())),
        },
    }
}

fn parse_relation_cell(cell: &Cell, relation: &RelationInfo) -> Result<Vec<String>, String> {
    let values = match cell {
        Cell::Csv(text) if relation.many => {
            let value: Value = serde_json::from_str(text).map_err(|error| {
                format!(
                    "relation '{}' must contain a JSON array: {error}",
                    relation.name
                )
            })?;
            parse_relation_value(value, relation)?
        }
        Cell::Csv(text) => vec![text.clone()],
        Cell::Json(value) => parse_relation_value(value.clone(), relation)?,
    };
    if values.iter().any(String::is_empty) {
        return Err(format!(
            "relation '{}' target ids must not be empty",
            relation.name
        ));
    }
    Ok(values)
}

fn parse_relation_value(value: Value, relation: &RelationInfo) -> Result<Vec<String>, String> {
    if relation.many {
        let Value::Array(values) = value else {
            return Err(format!(
                "many-valued relation '{}' must contain an array of string ids",
                relation.name
            ));
        };
        values
            .into_iter()
            .map(|value| match value {
                Value::String(value) => Ok(value),
                _ => Err(format!(
                    "many-valued relation '{}' must contain only string ids",
                    relation.name
                )),
            })
            .collect()
    } else {
        match value {
            Value::String(value) => Ok(vec![value]),
            _ => Err(format!(
                "single-valued relation '{}' must contain one string id",
                relation.name
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::load_text;
    use time::OffsetDateTime;

    fn schema() -> Schema {
        let text = include_str!("../../../../examples/shop/ontology.yaml");
        let (schema, report) = load_text(text);
        assert!(!report.has_errors(), "{}", crate::report::summary(&report));
        schema.unwrap()
    }

    fn empty_path(suffix: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "lattice-import-test-{}-{}",
            std::process::id(),
            suffix
        ))
    }

    #[test]
    fn imported_unique_values_follow_the_declaration_a_class_uses() {
        let (schema, report) = load_text(
            "name: import-unique\nversion: 0.1.0\nclasses:\n  Person:\n    attributes:\n      \
             code: {type: string, unique: true}\n      badge: {type: integer, unique: true}\n  \
             Guest:\n    is_a: Person\n    attributes:\n      code: {type: string}\n",
        );
        assert!(!report.has_errors(), "{}", crate::report::summary(&report));
        let schema = schema.unwrap();
        let root = empty_path("unique-declarations");
        std::fs::create_dir_all(root.join("data")).unwrap();
        std::fs::write(
            root.join("data/guest.jsonl"),
            "{\"op\":\"put\",\"class\":\"Guest\",\"id\":\"g-1\",\"attrs\":{\"code\":\"a\",\"badge\":7},\
             \"at\":\"2026-11-28T09:00:00Z\"}\n",
        )
        .unwrap();
        let rows = root.join("people.csv");
        std::fs::write(
            &rows,
            "id,code,badge\np-1,a,1\np-2,a,2\np-3,b,7.0\np-4,c,1\n",
        )
        .unwrap();

        let report = import_file(
            &root,
            &schema,
            &rows,
            None,
            "Person",
            "id",
            &BTreeMap::new(),
            ImportMode::Skip,
        )
        .unwrap();

        // Guest declares its own `code`, so its value does not block p-1. It inherits `badge`.
        assert_eq!(report.imported_rows, 1);
        let failed: Vec<_> = report
            .row_errors
            .iter()
            .map(|(row, message)| (*row, message.split('\'').nth(1).unwrap()))
            .collect();
        assert_eq!(failed, [(2, "code"), (3, "badge"), (4, "badge")]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn csv_rows_use_schema_types_maps_relations_and_source_rows() {
        let schema = schema();
        let path = empty_path("rows.csv");
        std::fs::write(
            &path,
            "email,full_name,unknown\nada@example.org,Ada,ignored\n",
        )
        .unwrap();
        let members = members(&importable_class(&schema, "Customer").unwrap());
        let mut rows = Vec::new();
        let mappings = BTreeMap::from([("full_name".to_string(), "name".to_string())]);
        let parsed = parse_csv(
            &path,
            "Customer",
            "email",
            &mappings,
            &members,
            &mut |row| rows.push(row),
        )
        .unwrap();
        let events = rows[0].result.as_ref().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].id, "ada@example.org");
        let expected_source = format!("import:{}#row=1", path.display());
        assert_eq!(events[0].source.as_deref(), Some(expected_source.as_str()));
        assert_eq!(
            events[0].op,
            RecordOperation::Put {
                attrs: BTreeMap::from([
                    (
                        "email".to_string(),
                        Value::String("ada@example.org".to_string())
                    ),
                    ("name".to_string(), Value::String("Ada".to_string())),
                ])
            }
        );
        assert!(parsed
            .warnings
            .contains("ignored unknown input column 'unknown'"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn json_array_preserves_native_values_and_keeps_valid_prefix_on_parse_error() {
        let schema = schema();
        let path = empty_path("rows.json");
        std::fs::write(
            &path,
            r#"[{"id":"sku-1","sku":"sku-1","price":12.50},{"id":,"sku":"sku-2"}]"#,
        )
        .unwrap();
        let members = members(&importable_class(&schema, "Product").unwrap());
        let mut rows = Vec::new();
        let parsed = parse_json(
            &path,
            "Product",
            "id",
            &BTreeMap::new(),
            &members,
            &mut |row| rows.push(row),
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].result.is_ok());
        assert!(parsed.terminal_error.is_some());
        let events = rows[0].result.as_ref().unwrap();
        assert_eq!(events[0].id, "sku-1");
        assert!(matches!(
            &events[0].op,
            RecordOperation::Put { attrs } if attrs.get("price").is_some_and(Value::is_number)
        ));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn csv_many_attributes_and_relations_require_json_arrays() {
        let schema = schema();
        let members = members(&importable_class(&schema, "Order").unwrap());
        let attribute = AttributeInfo {
            name: "tags".to_string(),
            owner: "Order".to_string(),
            ty: "string".to_string(),
            required: false,
            unique: false,
            many: true,
            pattern: None,
            min: None,
            max: None,
            unit: None,
            iri: None,
            deprecated: None,
            description: None,
            synonyms: Vec::new(),
            examples: Vec::new(),
        };
        assert_eq!(
            parse_attribute_cell(&Cell::Csv("[\"priority\"]".to_string()), &attribute).unwrap(),
            serde_json::json!(["priority"])
        );
        let relation = &members.relations["items"];
        assert_eq!(
            parse_relation_cell(&Cell::Csv("[\"sku-1\",\"sku-2\"]".to_string()), relation).unwrap(),
            vec!["sku-1", "sku-2"]
        );
        assert!(parse_relation_cell(&Cell::Csv("sku-1,sku-2".to_string()), relation).is_err());
    }

    #[test]
    fn input_read_errors_abort_before_any_rows_are_published() {
        let schema = schema();
        let path = empty_path("read-error-project");
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        let event = RecordEvent {
            op: RecordOperation::Put {
                attrs: BTreeMap::from([
                    ("name".to_string(), Value::String("Ada".to_string())),
                    (
                        "email".to_string(),
                        Value::String("ada@example.org".to_string()),
                    ),
                ]),
            },
            class: "Customer".to_string(),
            id: "c-1".to_string(),
            at: OffsetDateTime::now_utc(),
            source: None,
            valid_from: None,
            valid_to: None,
        };
        let class = importable_class(&schema, "Customer").unwrap();
        let mut writer = ImportWriter::new(&path, &schema, &class, ImportMode::Skip);
        writer.push(ImportRow {
            number: 1,
            result: Err("invalid earlier row".to_string()),
        });
        writer.push(ImportRow {
            number: 2,
            result: Ok(vec![event]),
        });
        let parsed = ParsedImport {
            terminal_error: Some(RecordError::io(3, "injected mid-read failure")),
            warnings: BTreeSet::new(),
        };

        let report = finish_import(writer, parsed).unwrap();
        assert_eq!(report.imported_rows, 0);
        assert!(report.row_errors.is_empty());
        assert_eq!(
            report.terminal_error.as_ref().unwrap().kind,
            super::super::RecordErrorKind::Io
        );
        assert!(!path.join("data/customer.jsonl").exists());
        let _ = std::fs::remove_dir_all(path);
    }
}
