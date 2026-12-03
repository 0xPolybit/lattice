//! The Phase 1 record write and data-check commands.

use std::path::Path;

use clap::{Arg, ArgMatches, Command};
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
