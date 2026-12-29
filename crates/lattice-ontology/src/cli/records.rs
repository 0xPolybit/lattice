//! The Phase 1 record write and data-check commands.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::{Arg, ArgAction, ArgMatches, Command};
use serde::Deserialize;
use time::OffsetDateTime;

use super::{read_design, Console};
use crate::change::{self, Change};
use crate::records::{
    run_question, run_question_on_database, Accelerator, Database, QueryOptions, QuestionSuite,
    RecordError, RecordErrorKind, RecordEvent, RecordOperation, StoreError, TotalsOptions,
};

pub(super) fn record_command() -> Command {
    Command::new("record")
        .about("Create a record or update its named attributes")
        .arg(
            Arg::new("class")
                .value_name("CLASS")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required(true),
        )
        .arg(
            Arg::new("id")
                .value_name("ID")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required(true),
        )
        .arg(
            Arg::new("attrs")
                .long("attrs")
                .value_name("JSON_OBJECT")
                .default_value("{}")
                .help("The attributes to set, as one JSON object"),
        )
}

pub(super) fn relation_command(name: &'static str, about: &'static str) -> Command {
    Command::new(name)
        .about(about)
        .arg(
            Arg::new("class")
                .value_name("CLASS")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required(true),
        )
        .arg(
            Arg::new("id")
                .value_name("ID")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required(true),
        )
        .arg(
            Arg::new("relation")
                .value_name("RELATION")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required(true),
        )
        .arg(
            Arg::new("target")
                .value_name("TARGET_ID")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required(true),
        )
}

pub(super) fn delete_command() -> Command {
    Command::new("delete")
        .about("Hide a record and clear its current values")
        .arg(
            Arg::new("class")
                .value_name("CLASS")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required(true),
        )
        .arg(
            Arg::new("id")
                .value_name("ID")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required(true),
        )
}

pub(super) fn check_data_command() -> Command {
    Command::new("check-data").about("Check JSONL records against ontology.yaml")
}

pub(super) fn import_command() -> Command {
    Command::new("import")
        .about("Import rows from a CSV file, a JSON array, or a SQLite table")
        .arg(
            Arg::new("file")
                .value_name("FILE")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required_unless_present("all")
                .help("A headered .csv file, a JSON array of objects, or a SQLite .db file"),
        )
        .arg(
            Arg::new("table")
                .long("table")
                .value_name("TABLE")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .help("The table or view to read from a SQLite database"),
        )
        .arg(
            Arg::new("class")
                .long("as")
                .value_name("CLASS")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required_unless_present("all")
                .help("The ontology class for each imported row"),
        )
        .arg(
            Arg::new("id-column")
                .long("id-column")
                .value_name("COLUMN")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required_unless_present("all")
                .help("The input field that supplies each record id"),
        )
        .arg(
            Arg::new("map")
                .long("map")
                .value_name("COLUMN=NAME")
                .action(ArgAction::Append)
                .help("Read a column as another attribute or relation; may be repeated"),
        )
        .arg(
            Arg::new("on-error")
                .long("on-error")
                .value_name("MODE")
                .value_parser(["fail", "skip"])
                .default_value("fail")
                .help("Stop at the first invalid row, or skip invalid rows and continue"),
        )
        .arg(
            Arg::new("all")
                .long("all")
                .action(ArgAction::SetTrue)
                .conflicts_with_all(["file", "table", "class", "id-column", "map", "on-error"])
                .help("Import every entry of imports.json, in order"),
        )
}

/// `--database`, for the commands that can read one instead of the project's records.
pub(super) fn database_arg() -> Arg {
    Arg::new("database")
        .long("database")
        .value_name("FILE")
        .value_parser(clap::value_parser!(PathBuf))
        .help("Read a database instead of records, with the tables named in tables.yaml: a SQLite file, or env:NAME for the PostgreSQL address in an environment variable")
}

pub(super) fn query_command() -> Command {
    let command = Command::new("query")
        .about("Find records by their attributes, follow relations, and work out totals")
        .arg(
            Arg::new("class")
                .value_name("CLASS")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .help("Class to search, such as Order")
                .required(true),
        )
        .arg(
            Arg::new("where")
                .long("where")
                .value_name("FILTER")
                .action(ArgAction::Append)
                .help("Filter with FIELD=VALUE, FIELD!=VALUE, FIELD~TEXT, FIELD>=VALUE, 'FIELD=[A, B]' for any of a list, or 'FIELD is missing' or 'FIELD is present'; may be repeated. FIELD can be id, and can go through relations, as in customer.name"),
        )
        .arg(
            Arg::new("follow")
                .long("follow")
                .value_name("RELATION")
                .action(ArgAction::Append)
                .help("Include one level of related records; may be repeated"),
        )
        .arg(
            Arg::new("latest")
                .long("latest")
                .value_name("FIELD")
                .requires("for-each")
                .help("Keep one record for each value of --for-each: the one with the largest FIELD, as in --latest placed_at --for-each customer.id"),
        )
        .arg(
            Arg::new("for-each")
                .long("for-each")
                .value_name("FIELD")
                .requires("latest")
                .help("The field that --latest keeps a record for, such as customer.id"),
        )
        .arg(
            Arg::new("then-where")
                .long("then-where")
                .value_name("FILTER")
                .action(ArgAction::Append)
                .requires("latest")
                .help("Filter the records that --latest kept; --where chooses the ones it picks from; may be repeated"),
        )
        .arg(
            Arg::new("total")
                .long("total")
                .value_name("TOTAL")
                .action(ArgAction::Append)
                .conflicts_with("follow")
                .help("Show a total instead of records: count, sum:FIELD, average:FIELD, min:FIELD, max:FIELD, distinct:FIELD (how many different values), or a metric such as revenue; FIELD * FIELD multiplies, and TOTAL / TOTAL divides; may be repeated"),
        )
        .arg(
            Arg::new("group-by")
                .long("group-by")
                .value_name("FIELD")
                .action(ArgAction::Append)
                .conflicts_with("follow")
                .help("Show totals for each value of FIELD, such as status or placed_at:month; may be repeated"),
        )
        .arg(
            Arg::new("having")
                .long("having")
                .value_name("FILTER")
                .action(ArgAction::Append)
                .conflicts_with("follow")
                .help("Show only the groups whose total matches, as in 'sum:price>100'; takes the filters of --where on any --total or --group-by of the command; may be repeated"),
        )
        .arg(
            Arg::new("count-groups")
                .long("count-groups")
                .value_name("FIELD")
                .conflicts_with("follow")
                .help("Count the groups of FIELD instead of listing them, after --having; FIELD is one of the --group-by fields, and there is a count for each group of the others"),
        )
        .arg(
            Arg::new("sort")
                .long("sort")
                .value_name("FIELD")
                .action(ArgAction::Append)
                .help("Order by FIELD, or by a total or group of the answer; add :desc for the largest first, as in placed_at:desc; may be repeated"),
        )
        .arg(
            Arg::new("limit")
                .long("limit")
                .value_name("NUMBER")
                .value_parser(clap::value_parser!(usize))
                .help("Show this many records or groups at most"),
        )
        .arg(
            Arg::new("as-of")
                .long("as-of")
                .value_name("TIMESTAMP")
                .help("Read records as known at this RFC 3339 time, e.g. 2026-11-15T00:00:00Z"),
        )
        .arg(
            Arg::new("format")
                .long("format")
                .value_name("FORMAT")
                .value_parser(["table", "json", "csv"])
                .default_value("table")
                .help("Output as a table, JSON, or CSV"),
        )
        .arg(database_arg());
    #[cfg(feature = "sqlite")]
    let command = command.arg(
        Arg::new("accelerator")
            .long("accelerator")
            .value_name("NAME")
            .value_parser(["sqlite"])
            .conflicts_with("database")
            .help("Use an optional derived record cache (sqlite); JSONL stays authoritative"),
    );
    command
}

pub(super) fn forget_command() -> Command {
    Command::new("forget")
        .about("Permanently remove every log operation for one record")
        .arg(
            Arg::new("class")
                .value_name("CLASS")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .help("Class that contains the record")
                .required(true),
        )
        .arg(
            Arg::new("id")
                .value_name("ID")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .help("Record ID within that class")
                .required(true),
        )
        .arg(
            Arg::new("yes")
                .long("yes")
                .short('y')
                .action(ArgAction::SetTrue)
                .help("Skip the interactive confirmation"),
        )
}

/// The file `lattice import --all` reads: its entries run in order.
const IMPORT_LIST: &str = "imports.json";

#[derive(Deserialize)]
struct ImportList {
    imports: Vec<ImportEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportEntry {
    file: String,
    #[serde(default)]
    table: Option<String>,
    #[serde(rename = "as")]
    class: String,
    id_column: String,
    #[serde(default)]
    map: BTreeMap<String, String>,
    #[serde(default)]
    on_error: Option<String>,
}

pub(super) fn import_from_args(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    if args.get_flag("all") {
        return import_list(console);
    }
    let mut mappings = BTreeMap::new();
    if let Some(values) = args.get_many::<String>("map") {
        for value in values {
            let Some((source, target)) = value.split_once('=') else {
                console.warn_line(format!("lattice: invalid --map value '{value}'"));
                console.warn_line("help: use --map COLUMN=NAME");
                return 2;
            };
            if source.is_empty() || target.is_empty() || target.contains('=') {
                console.warn_line(format!("lattice: invalid --map value '{value}'"));
                console.warn_line("help: use --map COLUMN=NAME with non-empty names");
                return 2;
            }
            if mappings
                .insert(source.to_string(), target.to_string())
                .is_some()
            {
                console.warn_line(format!(
                    "lattice: input column '{source}' is mapped more than once"
                ));
                return 2;
            }
        }
    }

    let mode = match string_arg(args, "on-error").as_str() {
        "skip" => crate::records::ImportMode::Skip,
        _ => crate::records::ImportMode::Fail,
    };
    import_one(
        &string_arg(args, "file"),
        args.get_one::<String>("table").map(String::as_str),
        &string_arg(args, "class"),
        &string_arg(args, "id-column"),
        &mappings,
        mode,
        console,
    )
}

/// Runs every entry of `imports.json` in order. Each entry is its own all-or-nothing import, so
/// a failure stops the list and leaves the entries before it imported.
fn import_list(console: &mut Console<'_>) -> u8 {
    let text = match std::fs::read_to_string(IMPORT_LIST) {
        Ok(text) => text,
        Err(error) => {
            console.warn_line(format!("lattice: cannot read {IMPORT_LIST}: {error}"));
            return 2;
        }
    };
    let list: ImportList = match serde_json::from_str(&text) {
        Ok(list) => list,
        Err(error) => {
            console.warn_line(format!("lattice: {IMPORT_LIST} is not valid: {error}"));
            console.warn_line(
                "help: write {\"imports\": [{\"file\": \"data.csv\", \"as\": \"Class\", \"id_column\": \"id\"}]}",
            );
            return 2;
        }
    };
    if list.imports.is_empty() {
        console.warn_line(format!("lattice: {IMPORT_LIST} has no entries"));
        return 2;
    }
    let total = list.imports.len();
    for (index, entry) in list.imports.iter().enumerate() {
        let mode = match entry.on_error.as_deref() {
            None | Some("fail") => crate::records::ImportMode::Fail,
            Some("skip") => crate::records::ImportMode::Skip,
            Some(other) => {
                console.warn_line(format!(
                    "lattice: {IMPORT_LIST} entry {} has on_error '{other}'; use fail or skip",
                    index + 1
                ));
                return 2;
            }
        };
        let code = import_one(
            &entry.file,
            entry.table.as_deref(),
            &entry.class,
            &entry.id_column,
            &entry.map,
            mode,
            console,
        );
        if code != 0 {
            console.say_line(format!(
                "Stopped at entry {} of {total} in {IMPORT_LIST}; entries before it were imported.",
                index + 1
            ));
            return code;
        }
    }
    console.say_line(format!("Ran {total} import(s) from {IMPORT_LIST}."));
    0
}

fn import_one(
    file: &str,
    table: Option<&str>,
    class: &str,
    id_column: &str,
    mappings: &BTreeMap<String, String>,
    mode: crate::records::ImportMode,
    console: &mut Console<'_>,
) -> u8 {
    let extension = Path::new(file)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(
        extension.as_deref(),
        Some("csv" | "json" | "db" | "sqlite" | "sqlite3")
    ) {
        console.warn_line("lattice: import supports .csv, .json, and SQLite files");
        console.warn_line(
            "help: choose a file with a .csv, .json, .db, .sqlite, or .sqlite3 extension",
        );
        return 2;
    }

    let schema = match read_design(Path::new("ontology.yaml"), console) {
        Ok(schema) => schema,
        Err(code) => return code,
    };
    match crate::records::import_file(
        Path::new("."),
        &schema,
        Path::new(file),
        table,
        class,
        id_column,
        mappings,
        mode,
    ) {
        Ok(report) => {
            let file = match table {
                Some(table) => format!("{file}: {table}"),
                None => file.to_string(),
            };
            for warning in &report.warnings {
                console.warn_line(format!("warning: {file}: {warning}"));
            }
            for (row, message) in &report.row_errors {
                console.warn_line(format!("error: {file}: row {row}: {message}"));
            }
            if let Some(error) = &report.terminal_error {
                if error.line == 0 {
                    console.warn_line(format!("error: {file}: {}", error.message));
                } else {
                    console.warn_line(format!(
                        "error: {file}: row {}: {}",
                        error.line, error.message
                    ));
                }
            }
            if let Some(error) = &report.terminal_error {
                if error.kind == RecordErrorKind::Io {
                    console.say_line(
                        "Import aborted before writing rows because the input could not be read completely.",
                    );
                    return 2;
                }
                if error.line == 0 {
                    console.say_line("Import stopped before processing any rows.");
                    return 1;
                }
            }
            let failed = !report.row_errors.is_empty() || report.terminal_error.is_some();
            let rejected_rows =
                report.row_errors.len() + usize::from(report.terminal_error.is_some());
            let merged = match report.merged_rows {
                0 => String::new(),
                count => format!("; skipped {count} merged row(s)"),
            };
            console.say_line(format!(
                "Imported {} row(s) into {class}; rejected {} row(s){merged}.",
                report.imported_rows, rejected_rows
            ));
            if let Some(error) = &report.terminal_error {
                console.say_line(format!(
                    "Input stopped at row {}; later input was not processed.",
                    error.line
                ));
                return match error.kind {
                    RecordErrorKind::Invalid => 1,
                    RecordErrorKind::Io => 2,
                };
            }
            if failed {
                1
            } else {
                0
            }
        }
        Err(StoreError::Invalid(error)) => {
            console.warn_line(format!("lattice: {error}"));
            1
        }
        Err(StoreError::Io(error)) => {
            console.warn_line(format!("lattice: {error}"));
            2
        }
    }
}

pub(super) fn show_record_command() -> Command {
    Command::new("show-record")
        .about("Show one record with its relations and the records that link to it")
        .arg(
            Arg::new("class")
                .value_name("CLASS")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required(true),
        )
        .arg(
            Arg::new("id")
                .value_name("ID")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required(true),
        )
        .arg(
            Arg::new("as-of")
                .long("as-of")
                .value_name("TIMESTAMP")
                .help("Show the record as it was at this RFC 3339 time"),
        )
        .arg(
            Arg::new("format")
                .long("format")
                .value_name("FORMAT")
                .value_parser(["text", "json"])
                .default_value("text"),
        )
}

pub(super) fn show_record_from_args(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let class = string_arg(args, "class");
    let id = string_arg(args, "id");
    let schema = match read_design(Path::new("ontology.yaml"), console) {
        Ok(schema) => schema,
        Err(code) => return code,
    };
    let view = match crate::records::show_record(
        Path::new("."),
        &schema,
        &class,
        &id,
        args.get_one::<String>("as-of").cloned(),
    ) {
        Ok(Some(view)) => view,
        Ok(None) => {
            console.warn_line(format!("lattice: no {class} record with id '{id}'"));
            return 1;
        }
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            return match error.kind {
                RecordErrorKind::Invalid => 1,
                RecordErrorKind::Io => 2,
            };
        }
    };
    let rendered = if string_arg(args, "format") == "json" {
        serde_json::to_string_pretty(&view).map_err(|error| error.to_string())
    } else {
        Ok(render_record_text(&view, &schema))
    };
    match rendered {
        Ok(text) => {
            console.say(&text);
            if !text_ends_with_newline(&text) {
                console.say("\n");
            }
            0
        }
        Err(message) => {
            console.warn_line(format!("lattice: {message}"));
            2
        }
    }
}

/// Attributes, then each relation with its target's class, then the records linked to it. Each
/// value is the record's current state, or its state at `--as-of`.
fn render_record_text(view: &crate::records::RecordView, schema: &crate::schema::Schema) -> String {
    let record = &view.record;
    let mut text = format!("{} {}\n", record.class, record.id);
    for (name, value) in &record.attrs {
        let shown = match value {
            serde_json::Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        text.push_str(&format!("  {name}: {shown}\n"));
    }
    let relation_target = schema
        .classes
        .iter()
        .find(|class| class.name.value == record.class)
        .map(|class| class.relations.as_slice())
        .unwrap_or_default();
    for (name, targets) in &record.relations {
        let target_class = relation_target
            .iter()
            .find(|relation| relation.name.value == *name)
            .and_then(|relation| relation.to.as_ref())
            .map_or("?", |to| to.value.as_str());
        for target in targets {
            text.push_str(&format!("  {name}: {target} ({target_class})\n"));
        }
    }
    text.push_str(&format!(
        "  source: {}\n  last changed: {}\n",
        record.source.as_deref().unwrap_or("none"),
        record.updated_at
    ));
    if view.linked_from.is_empty() {
        text.push_str("Linked from: nothing\n");
    } else {
        text.push_str("Linked from:\n");
        for link in &view.linked_from {
            text.push_str(&format!(
                "  {} {} (via {})\n",
                link.class, link.id, link.relation
            ));
        }
    }
    text
}

pub(super) fn query_from_args(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let class = string_arg(args, "class");
    let options = QueryOptions {
        filters: args
            .get_many::<String>("where")
            .map(|values| values.cloned().collect())
            .unwrap_or_default(),
        follow: args
            .get_many::<String>("follow")
            .map(|values| values.cloned().collect())
            .unwrap_or_default(),
        latest: args.get_one::<String>("latest").cloned(),
        for_each: args.get_one::<String>("for-each").cloned(),
        then_where: args
            .get_many::<String>("then-where")
            .map(|values| values.cloned().collect())
            .unwrap_or_default(),
        as_of: args.get_one::<String>("as-of").cloned(),
        sort: args
            .get_many::<String>("sort")
            .map(|values| values.cloned().collect())
            .unwrap_or_default(),
        limit: args.get_one::<usize>("limit").copied(),
    };
    let schema = match read_design(Path::new("ontology.yaml"), console) {
        Ok(schema) => schema,
        Err(code) => return code,
    };
    let accelerator = {
        #[cfg(feature = "sqlite")]
        {
            if args.get_one::<String>("accelerator").map(String::as_str) == Some("sqlite") {
                Accelerator::Sqlite
            } else {
                Accelerator::EqualityIndex
            }
        }
        #[cfg(not(feature = "sqlite"))]
        {
            Accelerator::EqualityIndex
        }
    };
    let list = |name: &str| -> Vec<String> {
        args.get_many::<String>(name)
            .map(|values| values.cloned().collect())
            .unwrap_or_default()
    };
    let wanted = TotalsOptions {
        totals: list("total"),
        group_by: list("group-by"),
        having: list("having"),
        count_groups: args.get_one::<String>("count-groups").cloned(),
    };
    if wanted != TotalsOptions::default() {
        return totals_from_args(args, &schema, &class, &options, &wanted, console);
    }
    let format = string_arg(args, "format");
    if let Some(path) = args.get_one::<PathBuf>("database") {
        return on_database(path, console, |database| {
            let records = database.query_records(&schema, &class, &options)?;
            Ok(render_records(&records, &format))
        });
    }
    let records = match crate::records::query_records_with_accelerator(
        Path::new("."),
        &schema,
        &class,
        &options,
        accelerator,
    ) {
        Ok(records) => records,
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            return match error.kind {
                RecordErrorKind::Invalid => 1,
                RecordErrorKind::Io => 2,
            };
        }
    };
    say_rendered(render_records(&records, &format), console)
}

fn render_records(records: &[crate::records::QueryRecord], format: &str) -> Result<String, String> {
    match format {
        "json" => serde_json::to_string_pretty(records).map_err(|error| error.to_string()),
        "csv" => render_records_csv(records),
        _ => render_records_table(records),
    }
}

/// Answers a query from a database. The SQL goes to standard error, so the output is the same as
/// without a database.
fn on_database(
    path: &Path,
    console: &mut Console<'_>,
    answer: impl FnOnce(&Database) -> Result<Result<String, String>, RecordError>,
) -> u8 {
    let answered = Database::open(path).and_then(|database| {
        let rendered = answer(&database)?;
        Ok((rendered, database))
    });
    match answered {
        Ok((rendered, database)) => {
            for note in database.take_notes() {
                console.warn_line(format!("note: {note}"));
            }
            for sql in database.take_sql() {
                console.warn_line(format!("{sql};\n"));
            }
            say_rendered(rendered, console)
        }
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            match error.kind {
                RecordErrorKind::Invalid => 1,
                RecordErrorKind::Io => 2,
            }
        }
    }
}

fn totals_from_args(
    args: &ArgMatches,
    schema: &crate::schema::Schema,
    class: &str,
    options: &QueryOptions,
    wanted: &TotalsOptions,
    console: &mut Console<'_>,
) -> u8 {
    let format = string_arg(args, "format");
    if let Some(path) = args.get_one::<PathBuf>("database") {
        return on_database(path, console, |database| {
            let rows = database.query_totals(schema, class, options, wanted)?;
            Ok(render_totals_as(&rows, wanted, &format))
        });
    }
    let load = crate::records::load_snapshot;
    let rows =
        match crate::records::query_totals(Path::new("."), schema, class, options, wanted, load) {
            Ok(rows) => rows,
            Err(error) => {
                console.warn_line(format!("lattice: {error}"));
                return match error.kind {
                    RecordErrorKind::Invalid => 1,
                    RecordErrorKind::Io => 2,
                };
            }
        };
    say_rendered(render_totals_as(&rows, wanted, &format), console)
}

fn render_totals_as(
    rows: &[crate::records::TotalsRow],
    wanted: &TotalsOptions,
    format: &str,
) -> Result<String, String> {
    match format {
        "json" => serde_json::to_string_pretty(rows).map_err(|error| error.to_string()),
        "csv" => render_totals(rows, wanted, b','),
        _ => render_totals(rows, wanted, b'\t'),
    }
}

/// One line per group: its values, then its totals, in the order they were asked for.
fn render_totals(
    rows: &[crate::records::TotalsRow],
    wanted: &TotalsOptions,
    delimiter: u8,
) -> Result<String, String> {
    let (groups, totals) = wanted.columns();
    let cell = |value: Option<&serde_json::Value>| match value {
        None | Some(serde_json::Value::Null) => String::new(),
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(value) => value.to_string(),
    };
    let mut writer = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .from_writer(Vec::new());
    writer
        .write_record(groups.iter().chain(&totals))
        .map_err(|error| error.to_string())?;
    for row in rows {
        let group = groups.iter().map(|name| cell(row.group.get(*name)));
        let totals = totals.iter().map(|name| cell(row.totals.get(*name)));
        writer
            .write_record(group.chain(totals))
            .map_err(|error| error.to_string())?;
    }
    let bytes = writer
        .into_inner()
        .map_err(|error| error.into_error().to_string())?;
    String::from_utf8(bytes).map_err(|error| error.to_string())
}

fn say_rendered(rendered: Result<String, String>, console: &mut Console<'_>) -> u8 {
    match rendered {
        Ok(text) => {
            console.say(&text);
            if !text_ends_with_newline(&text) {
                console.say("\n");
            }
            0
        }
        Err(error) => {
            console.warn_line(format!("lattice: cannot encode query output: {error}"));
            2
        }
    }
}

pub(super) fn forget_from_args(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let class = string_arg(args, "class");
    let id = string_arg(args, "id");
    let schema = match read_design(Path::new("ontology.yaml"), console) {
        Ok(schema) => schema,
        Err(code) => return code,
    };
    if !schema.classes.iter().any(|item| item.name.value == class) {
        console.warn_line(format!("lattice: unknown class '{class}'"));
        return 1;
    }
    let snapshot = match crate::records::load_snapshot(Path::new("."), &schema, None) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            return match error.kind {
                RecordErrorKind::Invalid => 1,
                RecordErrorKind::Io => 2,
            };
        }
    };
    if !snapshot
        .get(&class)
        .is_some_and(|state| state.records.contains_key(&id))
    {
        console.warn_line(format!("lattice: record '{class}:{id}' does not exist"));
        return 1;
    }
    // Removing the record reads the logs again under the write lock.
    drop(snapshot);
    let log_name = match crate::records::class_log_name(&class) {
        Ok(name) => name,
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            return 1;
        }
    };
    console.say_line(format!(
        "This permanently removes every operation for '{class}:{id}'."
    ));
    console.say_line(format!("Files to change: data/{log_name}"));
    if let Err(code) = confirm(args, console) {
        return code;
    }
    match crate::records::forget_record(Path::new("."), &schema, &class, &id) {
        Ok(report) => {
            console.say_line(format!(
                "Forgot {class}:{id}; removed {} operation(s) from data/{}.",
                report.removed_operations, report.log_name
            ));
            0
        }
        Err(StoreError::Invalid(error)) => {
            console.warn_line(format!("lattice: {error}"));
            1
        }
        Err(StoreError::Io(error)) => {
            console.warn_line(format!("lattice: {error}"));
            2
        }
    }
}

/// Asks before a change unless `--yes` was given. The error is the exit code to stop with.
fn confirm(args: &ArgMatches, console: &mut Console<'_>) -> Result<(), u8> {
    if args.get_flag("yes") {
        return Ok(());
    }
    console.say_line("Continue? [y/N]");
    let mut answer = String::new();
    match std::io::stdin().read_line(&mut answer) {
        Ok(_) if matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") => Ok(()),
        Ok(_) => {
            console.say_line("Canceled.");
            Err(0)
        }
        Err(error) => {
            console.warn_line(format!("lattice: cannot read confirmation: {error}"));
            Err(2)
        }
    }
}

pub(super) fn duplicates_command() -> Command {
    Command::new("duplicates")
        .about("Find records that are probably the same thing")
        .arg(Arg::new("class").value_name("CLASS").required(true))
        .arg(
            Arg::new("by")
                .long("by")
                .value_name("ATTRIBUTE")
                .action(ArgAction::Append)
                .help("Compare this attribute instead of the unique text ones; may be repeated"),
        )
}

pub(super) fn duplicates_from_args(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let class = string_arg(args, "class");
    let by: Vec<String> = args
        .get_many::<String>("by")
        .map(|values| values.cloned().collect())
        .unwrap_or_default();
    let schema = match read_design(Path::new("ontology.yaml"), console) {
        Ok(schema) => schema,
        Err(code) => return code,
    };
    let records = match crate::records::load_snapshot(Path::new("."), &schema, None) {
        Ok(records) => records,
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            return match error.kind {
                RecordErrorKind::Invalid => 1,
                RecordErrorKind::Io => 2,
            };
        }
    };
    let found = match crate::records::find_duplicates(&schema, &records, &class, &by) {
        Ok(found) => found,
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            return 1;
        }
    };
    if found.is_empty() {
        console.say_line("No duplicates found.");
        return 0;
    }
    for group in &found {
        console.say_line(format!(
            "{} {} \"{}\": {}",
            group.class,
            group.attribute,
            group.value.escape_debug(),
            group.ids.join(", ")
        ));
    }
    console.say_line("To merge two, keeping the first: lattice merge <CLASS> <KEEP_ID> <OTHER_ID>");
    0
}

pub(super) fn merge_command() -> Command {
    Command::new("merge")
        .about("Merge a duplicate record into another")
        .arg(Arg::new("class").value_name("CLASS").required(true))
        .arg(
            Arg::new("keep")
                .value_name("KEEP_ID")
                .help("The record that stays; its values win")
                .required(true),
        )
        .arg(
            Arg::new("other")
                .value_name("OTHER_ID")
                .help("The record that is merged into it and deleted")
                .required(true),
        )
        .arg(
            Arg::new("yes")
                .long("yes")
                .short('y')
                .action(ArgAction::SetTrue)
                .help("Skip the interactive confirmation"),
        )
}

pub(super) fn merge_from_args(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let changes = [Change::Merge {
        class: string_arg(args, "class"),
        keep: string_arg(args, "keep"),
        other: string_arg(args, "other"),
    }];
    let preview = match change::preview(Path::new("."), &changes) {
        Ok(preview) => preview,
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            return 1;
        }
    };
    for note in &preview.notes {
        console.say_line(note);
    }
    for problem in &preview.problems {
        console.say_line(format!("New problem: {problem}"));
    }
    for question in &preview.failing {
        console.say_line(format!("Question that would fail: {question}"));
    }
    let files: Vec<&str> = preview.files.iter().map(|f| f.file.as_str()).collect();
    console.say_line(format!("Files to change: {}", files.join(", ")));
    if let Err(code) = confirm(args, console) {
        return code;
    }
    match change::apply(Path::new("."), &changes, &preview.base) {
        Ok(_) => {
            console.say_line("Merged.");
            0
        }
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            1
        }
    }
}

fn render_records_table(records: &[crate::records::QueryRecord]) -> Result<String, String> {
    let mut output = String::from("CLASS\tID\tATTRS\tRELATIONS\tFOLLOWED\n");
    for record in records {
        let attrs = serde_json::to_string(&record.attrs).map_err(|error| error.to_string())?;
        let relations =
            serde_json::to_string(&record.relations).map_err(|error| error.to_string())?;
        let followed =
            serde_json::to_string(&record.followed).map_err(|error| error.to_string())?;
        output.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            escape_table_cell(&record.class),
            escape_table_cell(&record.id),
            attrs,
            relations,
            followed
        ));
    }
    Ok(output)
}

fn escape_table_cell(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\t' => escaped.push_str("\\t"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            character if character.is_control() => {
                escaped.push_str(&format!("\\u{{{:x}}}", character as u32));
            }
            character => escaped.push(character),
        }
    }
    escaped
}

fn render_records_csv(records: &[crate::records::QueryRecord]) -> Result<String, String> {
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer
        .write_record([
            "class",
            "id",
            "attrs",
            "relations",
            "followed",
            "source",
            "valid_from",
            "valid_to",
            "updated_at",
        ])
        .map_err(|error| error.to_string())?;
    for record in records {
        let attrs = serde_json::to_string(&record.attrs).map_err(|error| error.to_string())?;
        let relations =
            serde_json::to_string(&record.relations).map_err(|error| error.to_string())?;
        let followed =
            serde_json::to_string(&record.followed).map_err(|error| error.to_string())?;
        writer
            .write_record([
                record.class.as_str(),
                record.id.as_str(),
                attrs.as_str(),
                relations.as_str(),
                followed.as_str(),
                record.source.as_deref().unwrap_or_default(),
                record.valid_from.as_deref().unwrap_or_default(),
                record.valid_to.as_deref().unwrap_or_default(),
                record.updated_at.as_str(),
            ])
            .map_err(|error| error.to_string())?;
    }
    let bytes = writer
        .into_inner()
        .map_err(|error| error.into_error().to_string())?;
    String::from_utf8(bytes).map_err(|error| error.to_string())
}

fn text_ends_with_newline(text: &str) -> bool {
    text.ends_with('\n')
}

pub(super) fn write_from_args(operation: &str, args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let class = string_arg(args, "class");
    let id = string_arg(args, "id");
    let record_op = match operation {
        "put" => {
            let attrs = match crate::records::parse_attributes_json(&string_arg(args, "attrs")) {
                Ok(attrs) => attrs,
                Err(error) => {
                    console.warn_line(format!("lattice: {error}"));
                    console.warn_line("help: pass --attrs followed by a valid JSON object");
                    return 2;
                }
            };
            RecordOperation::Put { attrs }
        }
        "link" => RecordOperation::Link {
            relation: string_arg(args, "relation"),
            to: string_arg(args, "target"),
        },
        "unlink" => RecordOperation::Unlink {
            relation: string_arg(args, "relation"),
            to: string_arg(args, "target"),
        },
        "delete" => RecordOperation::Delete,
        _ => return 2,
    };

    let schema = match read_design(Path::new("ontology.yaml"), console) {
        Ok(schema) => schema,
        Err(code) => return code,
    };
    let event = RecordEvent {
        op: record_op,
        class: class.clone(),
        id: id.clone(),
        at: OffsetDateTime::now_utc(),
        source: None,
        valid_from: None,
        valid_to: None,
    };
    match crate::records::append_event(Path::new("."), &schema, &event) {
        Ok(()) => {
            console.say_line(format!("Recorded {operation} for {class}:{id}."));
            0
        }
        Err(StoreError::Invalid(error)) => {
            console.warn_line(format!("lattice: {error}"));
            1
        }
        Err(StoreError::Io(error)) => {
            console.warn_line(format!("lattice: {error}"));
            2
        }
    }
}

pub(super) fn check_data(console: &mut Console<'_>) -> u8 {
    let schema = match read_design(Path::new("ontology.yaml"), console) {
        Ok(schema) => schema,
        Err(code) => return code,
    };
    let records = match crate::records::load_snapshot(Path::new("."), &schema, None) {
        Ok(records) => records,
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            return match error.kind {
                RecordErrorKind::Invalid => 1,
                RecordErrorKind::Io => 2,
            };
        }
    };
    let report = crate::records::check_data(&schema, &records);
    for warning in &report.warnings {
        console.warn_line(format!("warning: {warning}"));
    }
    for error in &report.errors {
        console.warn_line(format!("error: {error}"));
    }
    if report.errors.is_empty() {
        console.say_line("Record data is valid.");
        0
    } else {
        console.warn_line(format!("Record data has {} error(s).", report.errors.len()));
        1
    }
}

fn string_arg(args: &ArgMatches, key: &str) -> String {
    args.get_one::<String>(key)
        .expect("argument is required or has a clap default")
        .clone()
}

pub(super) fn test_questions(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let path = string_arg(args, "file");
    if !Path::new(&path).exists() {
        console.warn_line(format!(
            "lattice: no {path} here. Write your questions in that file (see examples/shop/competency-questions.json), or run from the project folder."
        ));
        return 2;
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            console.warn_line(format!("lattice: cannot read '{path}': {error}"));
            return 2;
        }
    };
    let suite: QuestionSuite = match serde_json::from_str(&text) {
        Ok(suite) => suite,
        Err(error) => {
            console.warn_line(format!("lattice: invalid question file '{path}': {error}"));
            return 1;
        }
    };
    if suite.questions.is_empty() {
        console.warn_line("lattice: question file contains no questions");
        return 1;
    }
    let schema = match read_design(Path::new("ontology.yaml"), console) {
        Ok(schema) => schema,
        Err(code) => return code,
    };
    let database = match args
        .get_one::<PathBuf>("database")
        .map(|path| Database::open(path))
    {
        None => None,
        Some(Ok(database)) => Some(database),
        Some(Err(error)) => {
            console.warn_line(format!("lattice: {error}"));
            return match error.kind {
                RecordErrorKind::Invalid => 1,
                RecordErrorKind::Io => 2,
            };
        }
    };
    let mut failed = false;
    let question_numbers = args.get_flag("question-numbers");
    let mut snapshot = None;
    for (index, item) in suite.questions.into_iter().enumerate() {
        let label = item.question.clone();
        let result = match &database {
            Some(database) => run_question_on_database(&schema, database, index + 1, item),
            None => run_question(
                Path::new("."),
                &schema,
                index + 1,
                item,
                Accelerator::EqualityIndex,
                &mut snapshot,
            ),
        };
        let result = match result {
            Ok(result) => result,
            Err(error) => {
                if question_numbers {
                    console.warn_line(format!("lattice: question {} could not run", index + 1));
                } else {
                    console.warn_line(format!("lattice: {label}: {error}"));
                }
                return if error.kind == RecordErrorKind::Io {
                    2
                } else {
                    1
                };
            }
        };
        if question_numbers {
            let outcome = if result.passed { "PASS" } else { "FAIL" };
            console.say_line(format!("{outcome} question {}", index + 1));
        } else if result.passed {
            console.say_line(format!("PASS {}", result.question));
        } else {
            console.say_line(format!(
                "FAIL {}\nExpected: {}\nActual: {}",
                result.question, result.expected, result.actual
            ));
            for sql in database.iter().flat_map(Database::take_sql) {
                console.say_line(format!("{sql};"));
            }
        }
        if let Some(database) = &database {
            database.take_sql();
        }
        failed |= !result.passed;
    }
    u8::from(failed)
}
