//! The Phase 1 record write and data-check commands.

use std::path::Path;

use clap::{Arg, ArgAction, ArgMatches, Command};
use time::OffsetDateTime;

use super::{read_design, Console};
use crate::records::{RecordErrorKind, RecordEvent, RecordOperation, StoreError};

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
        .about("Import rows from a CSV or JSON array file")
        .arg(
            Arg::new("file")
                .value_name("FILE")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required(true)
                .help("A headered .csv file or a JSON array of objects"),
        )
        .arg(
            Arg::new("class")
                .long("as")
                .value_name("CLASS")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required(true)
                .help("The ontology class for each imported row"),
        )
        .arg(
            Arg::new("id-column")
                .long("id-column")
                .value_name("COLUMN")
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .required(true)
                .help("The input field that supplies each record id"),
        )
        .arg(
            Arg::new("map")
                .long("map")
                .value_name("COLUMN=ATTRIBUTE")
                .action(ArgAction::Append)
                .help("Rename an input column to an attribute; may be repeated"),
        )
        .arg(
            Arg::new("on-error")
                .long("on-error")
                .value_name("MODE")
                .value_parser(["fail", "skip"])
                .default_value("fail")
                .help("Stop at the first invalid row, or skip invalid rows and continue"),
        )
}

pub(super) fn import_from_args(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let file = string_arg(args, "file");
    let class = string_arg(args, "class");
    let id_column = string_arg(args, "id-column");
    let extension = Path::new(&file)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(extension.as_deref(), Some("csv" | "json")) {
        console.warn_line("lattice: import supports .csv and .json files");
        console.warn_line("help: choose a file with a .csv or .json extension");
        return 2;
    }

    let mut mappings = std::collections::BTreeMap::new();
    if let Some(values) = args.get_many::<String>("map") {
        for value in values {
            let Some((source, target)) = value.split_once('=') else {
                console.warn_line(format!("lattice: invalid --map value '{value}'"));
                console.warn_line("help: use --map COLUMN=ATTRIBUTE");
                return 2;
            };
            if source.is_empty() || target.is_empty() || target.contains('=') {
                console.warn_line(format!("lattice: invalid --map value '{value}'"));
                console.warn_line("help: use --map COLUMN=ATTRIBUTE with non-empty names");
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

    let schema = match read_design(Path::new("ontology.yaml"), console) {
        Ok(schema) => schema,
        Err(code) => return code,
    };
    let mode = match string_arg(args, "on-error").as_str() {
        "skip" => crate::records::ImportMode::Skip,
        _ => crate::records::ImportMode::Fail,
    };
    match crate::records::import_file(
        Path::new("."),
        &schema,
        Path::new(&file),
        &class,
        &id_column,
        &mappings,
        mode,
    ) {
        Ok(report) => {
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
            console.say_line(format!(
                "Imported {} row(s) into {class}; rejected {} row(s).",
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
        console.say_line(format!(
            "Record data is valid ({} record classes checked).",
            records.len()
        ));
        0
    } else {
        console.warn_line(format!("Record data has {} error(s).", report.errors.len()));
        1
    }
}

fn string_arg(args: &ArgMatches, key: &str) -> String {
    args.get_one::<String>(key).cloned().unwrap_or_default()
}
