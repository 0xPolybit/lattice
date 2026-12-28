//! The append-only record log and its deterministic replay.
//!
//! A project stores one JSON Lines file per class. Each operation is an immutable event; replay
//! applies those events in file order to compute the current state. The library keeps the original
//! timestamp on each event and compares parsed instants for historical reads.

mod check;
#[cfg(feature = "sqlite")]
mod database;
#[cfg(not(feature = "sqlite"))]
#[path = "records/no_database.rs"]
mod database;
mod duplicates;
mod import;
mod index;
mod members;
#[cfg(feature = "sqlite")]
mod postgres;
mod query;
mod questions;
#[cfg(feature = "sqlite")]
mod sqlite_index;
mod store;
mod totals;
mod validation;
mod view;

/// Derived SQLite cache file name under `.lattice/` (ADR-021).
pub(super) const SQLITE_INDEX_FILE: &str = "records-index.sqlite3";

pub(crate) use check::check_data;
pub(crate) use database::Database;
pub(crate) use duplicates::find_duplicates;
#[cfg(feature = "sqlite")]
pub(crate) use import::open_sqlite;
#[cfg(not(feature = "sqlite"))]
pub(crate) use import::NO_SQLITE;
pub(crate) use import::{import_file, is_database, ImportMode};
pub(crate) use index::RecordIndex;
pub(crate) use members::ClassMembers;
pub use members::Members;
pub(crate) use query::{
    parse_filter, parse_sort, query_record, query_records, query_records_from_snapshot,
    query_records_read_only, query_records_with_accelerator, query_records_with_cached_snapshot,
    Accelerator, Operator,
};
pub use query::{FollowedRecord, QueryOptions, QueryRecord};
pub(crate) use questions::{
    read_suite, run_question, run_question_in_snapshot, run_question_on_database, run_suite,
    run_suite_on_database, Question, QuestionSuite, QUESTION_FILE,
};
pub use questions::{QuestionReport, QuestionResult};
pub(crate) use store::{
    append_event, forget_record, load_snapshot, project_lock, ImportWriter, StoreError,
};
pub(crate) use totals::{check_filter, check_total, query_totals, query_totals_from_snapshot};
pub use totals::{TotalsOptions, TotalsRow};
pub(crate) use validation::{class_is_or_subclass, parse_attributes_json, validate_event};
pub(crate) use validation::{resolve_target, TargetResolution};
pub(crate) use view::{show_record, RecordView};

use std::borrow::Cow;
use std::collections::{btree_map, BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Cursor};
use std::path::Path;
use std::sync::{mpsc, Arc, LazyLock};

use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use time::format_description::parse_borrowed as parse_format;
use time::format_description::well_known::Rfc3339;
use time::format_description::FormatDescriptionV3;
use time::{Date, OffsetDateTime};

use crate::files::link_problem;
use crate::names;
use crate::schema::Schema;

/// Starts the `source` of a delete that a merge wrote; the id of the kept record follows.
pub(crate) const MERGE_SOURCE: &str = "merge:";

/// Maximum UTF-8 JSON operation size, excluding an optional LF or CRLF line ending.
pub const MAX_RECORD_LINE_BYTES: usize = 1024 * 1024;

/// One live or deleted record after replaying its class log.
#[derive(Debug, Clone)]
pub struct Record {
    pub class: String,
    pub id: String,
    pub attrs: Members<Value>,
    pub relations: Members<BTreeSet<String>>,
    /// Last physical log line for each live link, grouped by relation.
    pub(crate) relation_target_lines: Members<HashMap<Box<str>, usize>>,
    pub source: Option<String>,
    pub valid_from: Option<String>,
    pub valid_to: Option<String>,
    pub updated_at: OffsetDateTime,
    /// Physical log line that last changed this record.
    pub(crate) updated_line: usize,
    pub deleted: bool,
}

impl PartialEq for Record {
    fn eq(&self, other: &Self) -> bool {
        self.class == other.class
            && self.id == other.id
            && self.attrs == other.attrs
            && self.relations == other.relations
            && self.source == other.source
            && self.valid_from == other.valid_from
            && self.valid_to == other.valid_to
            && self.updated_at == other.updated_at
            && self.deleted == other.deleted
    }
}

impl Record {
    fn empty(class: String, id: String, at: OffsetDateTime, line: usize) -> Record {
        Record {
            class,
            id,
            attrs: Members::default(),
            relations: Members::default(),
            relation_target_lines: Members::default(),
            source: None,
            valid_from: None,
            valid_to: None,
            updated_at: at,
            updated_line: line,
            deleted: false,
        }
    }
}

/// The operation written on one line of a class log.
#[derive(Debug, Clone, PartialEq)]
pub enum RecordOperation {
    /// Create a record, or update only the named attributes.
    Put { attrs: BTreeMap<String, Value> },
    /// Add a relation target.
    Link { relation: String, to: String },
    /// Clear the named attributes.
    Unset { attributes: Vec<String> },
    /// Remove a relation target.
    Unlink { relation: String, to: String },
    /// Hide a record from the current state while keeping its history.
    Delete,
}

/// One validated event from a JSON Lines file.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordEvent {
    pub op: RecordOperation,
    pub class: String,
    pub id: String,
    pub at: OffsetDateTime,
    pub source: Option<String>,
    pub valid_from: Option<String>,
    pub valid_to: Option<String>,
}

impl RecordEvent {
    /// Parse a JSON object and check its operation-specific fields.
    pub fn parse(
        line: &str,
        expected_class: &str,
        line_number: usize,
    ) -> Result<RecordEvent, RecordError> {
        let raw: RawEvent = serde_json::from_str(line).map_err(|error| {
            RecordError::at(line_number, format!("invalid JSON record: {error}"))
        })?;
        let RawEvent {
            op,
            class,
            id,
            attrs,
            relation,
            to,
            at,
            source,
            valid_from,
            valid_to,
            unset,
        } = raw;

        if class != expected_class {
            return Err(RecordError::at(
                line_number,
                format!(
                    "record class '{}' does not match the '{}' class log",
                    class, expected_class
                ),
            ));
        }
        if id.is_empty() {
            return Err(RecordError::at(line_number, "record id must not be empty"));
        }
        let at = parse_timestamp(&at.0).map_err(|message| {
            RecordError::at(line_number, format!("invalid 'at' timestamp: {message}"))
        })?;
        let attrs = attrs.into_option().map(|attrs| attrs.0);
        let relation = relation.into_option();
        let to = to.into_option();
        let source = source.into_option();
        let valid_from = valid_from.into_option();
        if let Some(value) = &valid_from {
            validate_date(value, "valid_from", line_number)?;
        }
        let valid_to = valid_to.into_option();
        if let Some(value) = &valid_to {
            validate_date(value, "valid_to", line_number)?;
        }

        let unset = unset.into_option();
        if unset.is_some() && op.0 != "unset" {
            return Err(RecordError::at(
                line_number,
                "only an 'unset' operation may contain 'unset'",
            ));
        }

        let operation = match op.0.as_ref() {
            "unset" if attrs.is_none() && relation.is_none() && to.is_none() => {
                let attributes = unset
                    .filter(|names| !names.is_empty() && names.iter().all(|n| !n.is_empty()))
                    .ok_or_else(|| {
                        RecordError::at(
                            line_number,
                            "an 'unset' operation needs a list of attribute names in 'unset'",
                        )
                    })?;
                RecordOperation::Unset { attributes }
            }
            "unset" => {
                return Err(RecordError::at(
                    line_number,
                    "an 'unset' operation may not contain 'attrs', 'relation', or 'to'",
                ));
            }
            "put" if relation.is_none() && to.is_none() => {
                let attrs = attrs.ok_or_else(|| {
                    RecordError::at(line_number, "a 'put' operation needs an 'attrs' object")
                })?;
                reject_object_values(&attrs, line_number)?;
                RecordOperation::Put { attrs }
            }
            "link" if attrs.is_none() => RecordOperation::Link {
                relation: required_nonempty(relation, "relation", "link", line_number)?,
                to: required_nonempty(to, "to", "link", line_number)?,
            },
            "unlink" if attrs.is_none() => RecordOperation::Unlink {
                relation: required_nonempty(relation, "relation", "unlink", line_number)?,
                to: required_nonempty(to, "to", "unlink", line_number)?,
            },
            "delete" if attrs.is_none() && relation.is_none() && to.is_none() => {
                RecordOperation::Delete
            }
            "put" => {
                return Err(RecordError::at(
                    line_number,
                    "a 'put' operation may contain only its 'attrs' operation field",
                ));
            }
            "link" => {
                return Err(RecordError::at(
                    line_number,
                    "a 'link' operation needs 'relation' and 'to', and may not contain 'attrs'",
                ));
            }
            "unlink" => {
                return Err(RecordError::at(
                    line_number,
                    "an 'unlink' operation needs 'relation' and 'to', and may not contain 'attrs'",
                ));
            }
            "delete" => {
                return Err(RecordError::at(
                    line_number,
                    "a 'delete' operation may not contain 'attrs', 'relation', or 'to'",
                ));
            }
            other => {
                return Err(RecordError::at(
                    line_number,
                    format!("unknown operation '{other}'; use put, unset, link, unlink, or delete"),
                ));
            }
        };

        Ok(RecordEvent {
            op: operation,
            class,
            id,
            at,
            source,
            valid_from,
            valid_to,
        })
    }

    /// Write this event as one stable JSON object without a trailing newline.
    pub fn to_json_line(&self) -> Result<String, RecordError> {
        class_log_name(&self.class)?;
        if self.id.is_empty() {
            return Err(RecordError::at(0, "record id must not be empty"));
        }
        if let Some(value) = &self.valid_from {
            validate_date(value, "valid_from", 0)?;
        }
        if let Some(value) = &self.valid_to {
            validate_date(value, "valid_to", 0)?;
        }

        let mut line = EventLine {
            at: self.at.format(&Rfc3339).map_err(|error| {
                RecordError::at(0, format!("cannot format event time: {error}"))
            })?,
            attrs: None,
            class: &self.class,
            id: &self.id,
            op: "delete",
            relation: None,
            source: self.source.as_deref(),
            to: None,
            unset: None,
            valid_from: self.valid_from.as_deref(),
            valid_to: self.valid_to.as_deref(),
        };
        match &self.op {
            RecordOperation::Put { attrs } => {
                reject_object_values(attrs, 0)?;
                line.op = "put";
                line.attrs = Some(attrs);
            }
            RecordOperation::Link { relation, to } | RecordOperation::Unlink { relation, to } => {
                require_event_text(relation, "relation")?;
                require_event_text(to, "to")?;
                line.op = match &self.op {
                    RecordOperation::Link { .. } => "link",
                    _ => "unlink",
                };
                line.relation = Some(relation);
                line.to = Some(to);
            }
            RecordOperation::Unset { attributes } => {
                if attributes.is_empty() {
                    return Err(RecordError::at(
                        0,
                        "record event field 'unset' must not be empty",
                    ));
                }
                line.op = "unset";
                line.unset = Some(attributes);
            }
            RecordOperation::Delete => {}
        }
        let line = serde_json::to_string(&line)
            .map_err(|error| RecordError::at(0, format!("cannot encode record event: {error}")))?;
        if line.len() > MAX_RECORD_LINE_BYTES {
            return Err(RecordError::at(
                0,
                format!("record line exceeds the {MAX_RECORD_LINE_BYTES}-byte limit"),
            ));
        }
        Ok(line)
    }
}

/// The written form of an event. The fields are in name order, which keeps written logs stable.
#[derive(Serialize)]
struct EventLine<'a> {
    at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    attrs: Option<&'a BTreeMap<String, Value>>,
    class: &'a str,
    id: &'a str,
    op: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    relation: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    to: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unset: Option<&'a [String]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    valid_from: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    valid_to: Option<&'a str>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEvent<'a> {
    #[serde(borrow)]
    op: Text<'a>,
    class: String,
    id: String,
    #[serde(default)]
    attrs: Present<UniqueAttrs>,
    #[serde(default)]
    relation: Present<String>,
    #[serde(default)]
    to: Present<String>,
    #[serde(borrow)]
    at: Text<'a>,
    #[serde(default)]
    source: Present<String>,
    #[serde(default)]
    valid_from: Present<String>,
    #[serde(default)]
    valid_to: Present<String>,
    #[serde(default)]
    unset: Present<Vec<String>>,
}

/// Text that is only read, borrowed from the line unless it contains an escape.
#[derive(Debug, Deserialize)]
struct Text<'a>(#[serde(borrow)] Cow<'a, str>);

#[derive(Debug, Default)]
enum Present<T> {
    #[default]
    Missing,
    Value(T),
}

impl<T> Present<T> {
    fn into_option(self) -> Option<T> {
        match self {
            Present::Missing => None,
            Present::Value(value) => Some(value),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Present<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        T::deserialize(deserializer).map(Present::Value)
    }
}

#[derive(Debug)]
struct UniqueAttrs(BTreeMap<String, Value>);

impl<'de> Deserialize<'de> for UniqueAttrs {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct UniqueAttrsVisitor;

        impl<'de> Visitor<'de> for UniqueAttrsVisitor {
            type Value = UniqueAttrs;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an object with unique attribute names")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut attrs = BTreeMap::new();
                while let Some((name, value)) = map.next_entry::<String, Value>()? {
                    match attrs.entry(name) {
                        btree_map::Entry::Vacant(slot) => slot.insert(value),
                        btree_map::Entry::Occupied(slot) => {
                            return Err(de::Error::custom(format!(
                                "duplicate attribute name '{}'",
                                slot.key()
                            )));
                        }
                    };
                }
                Ok(UniqueAttrs(attrs))
            }
        }

        deserializer.deserialize_map(UniqueAttrsVisitor)
    }
}

fn required_nonempty(
    value: Option<String>,
    field: &str,
    operation: &str,
    line: usize,
) -> Result<String, RecordError> {
    value.filter(|value| !value.is_empty()).ok_or_else(|| {
        RecordError::at(
            line,
            format!("a '{operation}' operation needs a non-empty '{field}'"),
        )
    })
}

fn require_event_text(value: &str, field: &str) -> Result<(), RecordError> {
    if value.is_empty() {
        Err(RecordError::at(
            0,
            format!("record event field '{field}' must not be empty"),
        ))
    } else {
        Ok(())
    }
}

fn validate_date(value: &str, field: &str, line: usize) -> Result<(), RecordError> {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[0..4].iter().any(|byte| !byte.is_ascii_digit())
        || bytes[4] != b'-'
        || bytes[5..7].iter().any(|byte| !byte.is_ascii_digit())
        || bytes[7] != b'-'
        || bytes[8..10].iter().any(|byte| !byte.is_ascii_digit())
    {
        return Err(RecordError::at(
            line,
            format!("invalid '{field}' date '{value}': expected YYYY-MM-DD"),
        ));
    }
    static FORMAT: LazyLock<FormatDescriptionV3<'static>> = LazyLock::new(|| {
        parse_format::<3>("[year]-[month]-[day]").expect("the ISO date format description is valid")
    });
    Date::parse(value, &*FORMAT).map_err(|error| {
        RecordError::at(line, format!("invalid '{field}' date '{value}': {error}"))
    })?;
    Ok(())
}

fn reject_object_values(attrs: &BTreeMap<String, Value>, line: usize) -> Result<(), RecordError> {
    if let Some((name, _)) = attrs.iter().find(|(_, value)| contains_object(value)) {
        return Err(RecordError::at(
            line,
            format!(
                "attribute '{name}' contains a JSON object; only scalar and array values are supported"
            ),
        ));
    }
    Ok(())
}

fn contains_object(value: &Value) -> bool {
    match value {
        Value::Object(_) => true,
        Value::Array(values) => values.iter().any(contains_object),
        _ => false,
    }
}

/// A problem in a JSON Lines log, with the one-based line number when available.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordError {
    pub line: usize,
    pub message: String,
    pub kind: RecordErrorKind,
}

/// Whether a record error is invalid data/usage or a filesystem/input failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordErrorKind {
    Invalid,
    Io,
}

impl RecordError {
    fn at(line: usize, message: impl Into<String>) -> RecordError {
        RecordError {
            line,
            message: message.into(),
            kind: RecordErrorKind::Invalid,
        }
    }

    fn io(line: usize, message: impl Into<String>) -> RecordError {
        RecordError {
            line,
            message: message.into(),
            kind: RecordErrorKind::Io,
        }
    }

    fn with_context(mut self, context: impl AsRef<str>) -> RecordError {
        self.message = format!("{}: {}", context.as_ref(), self.message);
        self
    }
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            write!(f, "{}", self.message)
        } else {
            write!(f, "line {}: {}", self.line, self.message)
        }
    }
}

impl std::error::Error for RecordError {}

/// A timestamp earlier than the latest timestamp seen on a preceding line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayWarning {
    pub line: usize,
    pub message: String,
}

/// The record state and ordering warnings produced by replaying one class log.
#[derive(Debug, Clone, PartialEq)]
pub struct Replay {
    /// Includes deleted records, whose `deleted` field is true.
    pub records: BTreeMap<String, Record>,
    pub warnings: Vec<ReplayWarning>,
}

impl Replay {
    pub fn live_records(&self) -> impl Iterator<Item = &Record> {
        self.records.values().filter(|record| !record.deleted)
    }

    /// The id that the record `id` was merged into, following later merges of that one.
    pub(crate) fn merged_into<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        let mut seen = BTreeSet::new();
        let mut at = id;
        // `seen` stops at a loop, which only a hand-edited log can hold.
        while let Some(next) = self
            .records
            .get(at)
            .filter(|record| record.deleted && seen.insert(at))
            .and_then(|record| record.source.as_deref()?.strip_prefix(MERGE_SOURCE))
        {
            at = next;
        }
        (at != id).then_some(at)
    }
}

/// Parse a zoned RFC 3339 timestamp and normalize it to an instant.
pub fn parse_timestamp(value: &str) -> Result<OffsetDateTime, String> {
    OffsetDateTime::parse(value, &Rfc3339).map_err(|error| error.to_string())
}

const MAX_CLASS_LOG_NAME_BYTES: usize = 240;

/// The safe file name for one schema class, such as `customer_order.jsonl`.
///
/// Nonconforming names use a stable digest so they cannot escape `data/` or collide with the
/// snake-case files used by ordinary CamelCase names. Reserved Windows device names and long
/// names use the same digest form.
pub fn class_log_name(class: &str) -> Result<String, RecordError> {
    let snake = if names::is_camel_case(class) {
        names::to_snake_case(class)
    } else {
        return Ok(digest_class_log_name(class));
    };
    let file = format!("{snake}.jsonl");
    if file.len() > MAX_CLASS_LOG_NAME_BYTES || is_windows_device_name(&snake) {
        return Ok(digest_class_log_name(class));
    }
    Ok(file)
}

fn digest_class_log_name(class: &str) -> String {
    format!("class-{:016x}.jsonl", stable_hash(class.as_bytes()))
}

fn stable_hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}

fn is_windows_device_name(stem: &str) -> bool {
    let stem = stem.split_once('.').map_or(stem, |(stem, _)| stem);
    let stem = stem.trim_end_matches([' ', '.']).to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|suffix| {
                suffix.len() == 1 && matches!(suffix.as_bytes()[0], b'1'..=b'9')
            })
        })
}

/// Resolve every class to a safe file name and reject names that collide on case-insensitive file systems.
pub fn class_log_names(schema: &Schema) -> Result<BTreeMap<String, String>, RecordError> {
    let mut names_by_class = BTreeMap::new();
    let mut class_by_folded_file = BTreeMap::new();
    for class in &schema.classes {
        let file = class_log_name(&class.name.value)?;
        let folded = file.to_ascii_lowercase();
        if let Some(existing) = class_by_folded_file.insert(folded, class.name.value.clone()) {
            return Err(RecordError::at(
                0,
                format!(
                    "classes '{existing}' and '{}' map to the same record file '{file}'",
                    class.name.value
                ),
            ));
        }
        names_by_class.insert(class.name.value.clone(), file);
    }
    Ok(names_by_class)
}

/// Load every class log from a project directory. A missing `data/` directory or class log means
/// that class has no records yet; other filesystem errors are reported with the affected path.
pub fn load_project_records(
    project_dir: &Path,
    schema: &Schema,
    as_of: Option<OffsetDateTime>,
) -> Result<BTreeMap<String, Replay>, RecordError> {
    let names_by_class = class_log_names(schema)?;
    let mut loaded = BTreeMap::new();

    match fs::metadata(project_dir) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Err(RecordError::io(
                0,
                format!(
                    "cannot read records from {}: path is not a directory",
                    project_dir.display()
                ),
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            for class in &schema.classes {
                let class_name = &class.name.value;
                loaded.insert(
                    class_name.clone(),
                    replay(Cursor::new([]), class_name, schema, as_of)?,
                );
            }
            return Ok(loaded);
        }
        Err(error) => {
            return Err(RecordError::io(
                0,
                format!("cannot access {}: {error}", project_dir.display()),
            ));
        }
    }
    let data_dir = project_dir.join("data");

    match fs::symlink_metadata(&data_dir) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(RecordError::io(
                0,
                format!(
                    "cannot read records from {}: directory is a symbolic link",
                    data_dir.display()
                ),
            ));
        }
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Err(RecordError::io(
                0,
                format!(
                    "cannot read records from {}: path is not a directory",
                    data_dir.display()
                ),
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            for class in &schema.classes {
                let class_name = &class.name.value;
                loaded.insert(
                    class_name.clone(),
                    replay(Cursor::new([]), class_name, schema, as_of)?,
                );
            }
            return Ok(loaded);
        }
        Err(error) => {
            return Err(RecordError::io(
                0,
                format!("cannot access {}: {error}", data_dir.display()),
            ));
        }
    }

    let expected_files: BTreeSet<&str> = names_by_class.values().map(String::as_str).collect();
    let expected_by_folded: BTreeMap<String, &str> = names_by_class
        .values()
        .map(|name| (name.to_ascii_lowercase(), name.as_str()))
        .collect();
    let mut seen_folded = BTreeMap::<String, String>::new();
    for entry in fs::read_dir(&data_dir).map_err(|error| {
        RecordError::io(0, format!("cannot list {}: {error}", data_dir.display()))
    })? {
        let entry = entry.map_err(|error| {
            RecordError::io(
                0,
                format!("cannot read an entry in {}: {error}", data_dir.display()),
            )
        })?;
        let file_name = entry.file_name();
        let file_name = file_name.to_string_lossy();
        if !file_name.to_ascii_lowercase().ends_with(".jsonl") {
            continue;
        }
        let folded = file_name.to_ascii_lowercase();
        if let Some(previous) = seen_folded.insert(folded.clone(), file_name.to_string()) {
            if previous != file_name {
                return Err(RecordError::at(
                    0,
                    format!(
                        "{} conflicts with '{previous}' because record log names differ only by case",
                        entry.path().display()
                    ),
                ));
            }
        }
        if expected_files.contains(file_name.as_ref()) {
            continue;
        }
        if let Some(expected) = expected_by_folded.get(&folded) {
            let expected_path = data_dir.join(expected);
            match fs::metadata(&expected_path) {
                // On a case-insensitive filesystem, this is the expected class log under a
                // different spelling; opening the canonical path below still reaches the file.
                Ok(_) => continue,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Err(RecordError::at(
                        0,
                        format!(
                            "{} differs only by case from the expected record log '{}'; rename it to the expected name",
                            entry.path().display(), expected
                        ),
                    ));
                }
                Err(error) => {
                    return Err(RecordError::io(
                        0,
                        format!("cannot access {}: {error}", expected_path.display()),
                    ));
                }
            }
        }
        return Err(RecordError::at(
            0,
            format!(
                "{} is an orphan record log for a class not present in ontology.yaml",
                entry.path().display()
            ),
        ));
    }

    for class in &schema.classes {
        let class_name = &class.name.value;
        let log_path = data_dir.join(&names_by_class[class_name]);
        if let Some(problem) = link_problem(&log_path) {
            return Err(RecordError::io(
                0,
                format!("{}: {problem}", log_path.display()),
            ));
        }
        let replayed = match File::open(&log_path) {
            Ok(file) => {
                replay(BufReader::new(file), class_name, schema, as_of).map_err(|error| {
                    error.with_context(format!("{} (class '{class_name}')", log_path.display()))
                })?
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                replay(Cursor::new([]), class_name, schema, as_of)?
            }
            Err(error) => {
                return Err(RecordError::io(
                    0,
                    format!("cannot read {}: {error}", log_path.display()),
                ));
            }
        };
        loaded.insert(class_name.clone(), replayed);
    }

    Ok(loaded)
}

/// Replay a class log from its beginning. `as_of` is inclusive and is compared as an instant;
/// eligible events still replay in physical file order.
pub fn replay<R: BufRead>(
    reader: R,
    expected_class: &str,
    schema: &Schema,
    as_of: Option<OffsetDateTime>,
) -> Result<Replay, RecordError> {
    let members = ClassMembers::new(schema, expected_class)?;

    let mut state = Replay {
        records: BTreeMap::new(),
        warnings: Vec::new(),
    };
    let mut latest_at: Option<OffsetDateTime> = None;
    let mut reader = reader;
    let mut apply = |events: ParsedBatch| -> Result<(), RecordError> {
        for (line_number, event) in events {
            let event = event?;
            if latest_at.is_some_and(|latest| event.at < latest) {
                state.warnings.push(ReplayWarning {
                    line: line_number,
                    message: "the 'at' timestamp is earlier than a preceding line".to_string(),
                });
            }
            if latest_at.is_none_or(|latest| event.at > latest) {
                latest_at = Some(event.at);
            }
            if as_of.is_some_and(|cutoff| event.at > cutoff) {
                continue;
            }
            apply_event(&mut state.records, event, &members, line_number);
        }
        Ok(())
    };

    let first = read_batch(&mut reader, 1);
    if first.last {
        apply(parse_batch(first, expected_class))?;
        return Ok(state);
    }

    // Parsing is most of the work, so a long log is parsed on several threads. Batches are taken
    // back in the order they were read, which keeps the result and the first error the same.
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_REPLAY_WORKERS);
    std::thread::scope(|scope| {
        let mut lanes = Vec::with_capacity(workers);
        for _ in 0..workers {
            let (send_batch, batches) = mpsc::sync_channel::<LineBatch>(2);
            let (send_events, events) = mpsc::sync_channel(2);
            scope.spawn(move || {
                for batch in batches {
                    if send_events
                        .send(parse_batch(batch, expected_class))
                        .is_err()
                    {
                        break;
                    }
                }
            });
            lanes.push((send_batch, events));
        }

        let mut next = Some(first);
        let (mut sent, mut received) = (0usize, 0usize);
        loop {
            while sent - received < workers * 2 {
                let Some(batch) = next.take() else { break };
                if !batch.last {
                    next = Some(read_batch(&mut reader, batch.first_line + batch.lines));
                }
                lanes[sent % workers]
                    .0
                    .send(batch)
                    .expect("a parser runs until its batches end");
                sent += 1;
            }
            if sent == received {
                return Ok(());
            }
            let events = lanes[received % workers]
                .1
                .recv()
                .expect("a parser returns every batch");
            received += 1;
            apply(events)?;
        }
    })?;
    Ok(state)
}

/// Complete lines of a class log, up to a batch size, for one parser.
struct LineBatch {
    bytes: Vec<u8>,
    first_line: usize,
    lines: usize,
    /// Why the line after this batch could not be read.
    error: Option<RecordError>,
    /// Whether the log ends with this batch.
    last: bool,
}

/// One event or error per line, with its line number. Nothing follows an error.
type ParsedBatch = Vec<(usize, Result<RecordEvent, RecordError>)>;

const REPLAY_BATCH_BYTES: usize = 64 * 1024;
const MAX_REPLAY_WORKERS: usize = 4;

fn read_batch<R: BufRead>(reader: &mut R, first_line: usize) -> LineBatch {
    let mut batch = LineBatch {
        bytes: Vec::new(),
        first_line,
        lines: 0,
        error: None,
        last: false,
    };
    let mut line = Vec::new();
    while !batch.last && batch.bytes.len() < REPLAY_BATCH_BYTES {
        line.clear();
        match read_bounded_line(reader, &mut line, first_line + batch.lines) {
            Ok(true) => {
                batch.bytes.extend_from_slice(&line);
                batch.lines += 1;
            }
            Ok(false) => batch.last = true,
            Err(error) => {
                batch.error = Some(error);
                batch.last = true;
            }
        }
    }
    batch
}

fn parse_batch(batch: LineBatch, expected_class: &str) -> ParsedBatch {
    let mut events = Vec::with_capacity(batch.lines + 1);
    for (index, line) in batch
        .bytes
        .split_inclusive(|byte| *byte == b'\n')
        .enumerate()
    {
        let line_number = batch.first_line + index;
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        let mut line = line.strip_suffix(b"\r").unwrap_or(line);
        if line_number == 1 {
            line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
        }
        let event = std::str::from_utf8(line)
            .map_err(|error| {
                RecordError::at(line_number, format!("record line is not UTF-8: {error}"))
            })
            .and_then(|line| RecordEvent::parse(line, expected_class, line_number));
        let failed = event.is_err();
        events.push((line_number, event));
        if failed {
            return events;
        }
    }
    if let Some(error) = batch.error {
        events.push((batch.first_line + batch.lines, Err(error)));
    }
    events
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    line: &mut Vec<u8>,
    line_number: usize,
) -> Result<bool, RecordError> {
    loop {
        let (length, has_newline) = {
            let available = reader.fill_buf().map_err(|error| {
                RecordError::io(line_number, format!("cannot read log: {error}"))
            })?;
            if available.is_empty() {
                if line.len() > MAX_RECORD_LINE_BYTES {
                    return Err(RecordError::at(
                        line_number,
                        format!("record line exceeds the {MAX_RECORD_LINE_BYTES}-byte limit"),
                    ));
                }
                return Ok(!line.is_empty());
            }
            let newline = available.iter().position(|byte| *byte == b'\n');
            let length = newline.map_or(available.len(), |index| index + 1);
            if line.len().saturating_add(length) > MAX_RECORD_LINE_BYTES + 2 {
                return Err(RecordError::at(
                    line_number,
                    format!("record line exceeds the {MAX_RECORD_LINE_BYTES}-byte limit"),
                ));
            }
            line.extend_from_slice(&available[..length]);
            (length, newline.is_some())
        };
        reader.consume(length);
        if has_newline {
            let content_len =
                line.len() - 1 - usize::from(line.len() >= 2 && line.ends_with(b"\r\n"));
            if content_len > MAX_RECORD_LINE_BYTES {
                return Err(RecordError::at(
                    line_number,
                    format!("record line exceeds the {MAX_RECORD_LINE_BYTES}-byte limit"),
                ));
            }
            return Ok(true);
        }
        if line.len() > MAX_RECORD_LINE_BYTES + 1
            || (line.len() == MAX_RECORD_LINE_BYTES + 1 && !line.ends_with(b"\r"))
        {
            return Err(RecordError::at(
                line_number,
                format!("record line exceeds the {MAX_RECORD_LINE_BYTES}-byte limit"),
            ));
        }
    }
}

pub(crate) fn apply_event(
    records: &mut BTreeMap<String, Record>,
    event: RecordEvent,
    members: &ClassMembers,
    line_number: usize,
) {
    if matches!(
        &event.op,
        RecordOperation::Unset { .. } | RecordOperation::Unlink { .. } | RecordOperation::Delete
    ) && !records.contains_key(&event.id)
    {
        return;
    }
    let record = match records.entry(event.id) {
        btree_map::Entry::Vacant(slot) => {
            let id = slot.key().clone();
            slot.insert(Record::empty(event.class, id, event.at, line_number))
        }
        btree_map::Entry::Occupied(slot) => slot.into_mut(),
    };

    if let RecordOperation::Put { .. } = &event.op {
        // A delete cleared every other field, except where a merged record went.
        if record.deleted {
            record.source = None;
        }
        record.deleted = false;
    } else if record.deleted {
        // A delete remains effective until a later put re-creates the record.
        return;
    }

    record.updated_at = event.at;
    record.updated_line = line_number;
    if let Some(source) = event.source {
        record.source = Some(source);
    }
    if let Some(valid_from) = event.valid_from {
        record.valid_from = Some(valid_from);
    }
    if let Some(valid_to) = event.valid_to {
        record.valid_to = Some(valid_to);
    }

    match event.op {
        RecordOperation::Put { attrs } => {
            record
                .attrs
                .set_all(attrs, line_number, |name| members.attribute(name));
        }
        RecordOperation::Link { relation, to } => {
            let (name, many) = members.relation(&relation);
            let targets = record.relations.entry(&name, line_number);
            let lines = record.relation_target_lines.entry(&name, line_number);
            if !many {
                targets.clear();
                lines.clear();
            }
            lines.insert(to.as_str().into(), line_number);
            targets.insert(to);
        }
        RecordOperation::Unset { attributes } => {
            for name in &attributes {
                record.attrs.remove(name);
            }
        }
        RecordOperation::Unlink { relation, to } => {
            if record.relations.get(&relation).is_some() {
                let name = Arc::from(&*relation);
                let targets = record.relations.entry(&name, line_number);
                record
                    .relation_target_lines
                    .entry(&name, line_number)
                    .remove(to.as_str());
                targets.remove(&to);
                if targets.is_empty() {
                    record.relations.remove(&relation);
                    record.relation_target_lines.remove(&relation);
                }
            }
        }
        RecordOperation::Delete => {
            record.attrs = Members::default();
            record.relations = Members::default();
            record.relation_target_lines = Members::default();
            record
                .source
                .take_if(|source| !source.starts_with(MERGE_SOURCE));
            record.valid_from = None;
            record.valid_to = None;
            record.deleted = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn shop_schema() -> Schema {
        let text = include_str!("../../../examples/shop/ontology.yaml");
        let (schema, report) = crate::report::load_text(text);
        assert!(!report.has_errors(), "{}", crate::report::summary(&report));
        schema.expect("the shop design has a schema")
    }

    fn replay_order(log: &str, as_of: Option<&str>) -> Replay {
        let cutoff = as_of.map(|value| parse_timestamp(value).unwrap());
        replay(Cursor::new(log.as_bytes()), "Order", &shop_schema(), cutoff).unwrap()
    }

    #[test]
    fn project_loader_treats_missing_data_directory_and_class_logs_as_empty() {
        let root = std::env::temp_dir().join(format!(
            "lattice-record-loader-{}-{}",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        let schema = shop_schema();

        let missing_project = root.join("missing-project");
        let loaded = load_project_records(&missing_project, &schema, None).unwrap();
        assert!(loaded.values().all(|class| class.records.is_empty()));

        std::fs::create_dir_all(&root).unwrap();
        let loaded = load_project_records(&root, &schema, None).unwrap();
        assert!(loaded.values().all(|class| class.records.is_empty()));

        let data_dir = root.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(
            data_dir.join(class_log_name("Order").unwrap()),
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"pending"},"at":"2026-11-28T09:00:00Z"}"#,
        )
        .unwrap();

        let loaded = load_project_records(&root, &schema, None).unwrap();
        assert_eq!(loaded["Order"].live_records().count(), 1);
        assert!(loaded
            .iter()
            .filter(|(class, _)| class.as_str() != "Order")
            .all(|(_, replay)| replay.records.is_empty()));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn project_loader_reports_class_log_path_and_line_for_bad_records() {
        let root = std::env::temp_dir().join(format!(
            "lattice-record-loader-error-{}-{}",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        let data_dir = root.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let schema = shop_schema();
        std::fs::write(
            data_dir.join(class_log_name("Product").unwrap()),
            r#"{"op":"delete","class":"Product","id":"p-1","at":"2026-11-28T09:00:00Z"}"#,
        )
        .unwrap();
        std::fs::write(
            data_dir.join(class_log_name("Order").unwrap()),
            "{not json}\n",
        )
        .unwrap();

        let error = load_project_records(&root, &schema, None).unwrap_err();
        assert_eq!(error.line, 1);
        assert_eq!(error.kind, RecordErrorKind::Invalid);
        assert!(error.message.contains("class 'Order'"));
        assert!(error.message.contains("order.jsonl"));
        assert!(error.message.contains("invalid JSON record"));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn project_loader_rejects_a_data_path_that_is_not_a_directory() {
        let root = std::env::temp_dir().join(format!(
            "lattice-record-loader-file-{}-{}",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("data"), "not a directory").unwrap();

        let error = load_project_records(&root, &shop_schema(), None).unwrap_err();
        assert_eq!(error.kind, RecordErrorKind::Io);
        assert!(error.message.contains("data"));
        assert!(error.message.contains("not a directory"));

        std::fs::remove_dir_all(root).unwrap();

        let project_file = std::env::temp_dir().join(format!(
            "lattice-record-project-file-{}-{}",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        std::fs::write(&project_file, "not a project directory").unwrap();
        let error = load_project_records(&project_file, &shop_schema(), None).unwrap_err();
        assert_eq!(error.kind, RecordErrorKind::Io);
        assert!(error.message.contains("not a directory"));
        std::fs::remove_file(project_file).unwrap();
    }

    #[test]
    fn project_loader_rejects_orphan_jsonl_logs() {
        let root = std::env::temp_dir().join(format!(
            "lattice-record-orphan-{}-{}",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        let data_dir = root.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let orphan = data_dir.join("renamed_class.jsonl");
        std::fs::write(&orphan, "").unwrap();

        let error = load_project_records(&root, &shop_schema(), None).unwrap_err();
        assert_eq!(error.kind, RecordErrorKind::Invalid);
        assert!(error.message.contains("renamed_class.jsonl"));
        assert!(error.message.contains("orphan record log"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn class_names_map_to_safe_stable_log_names() {
        assert_eq!(
            class_log_name("CustomerOrder").unwrap(),
            "customer_order.jsonl"
        );
        let invalid_name = class_log_name("../Order").unwrap();
        assert!(invalid_name.starts_with("class-"));
        assert!(!invalid_name.contains('/') && !invalid_name.contains('\\'));
        assert_eq!(class_log_name("customer_order").unwrap().len(), 28);
        for device in ["Con", "Nul", "Aux", "Com1", "Lpt9"] {
            assert!(class_log_name(device).unwrap().starts_with("class-"));
        }
        let long_name = format!("A{}", "B".repeat(400));
        let long_file = class_log_name(&long_name).unwrap();
        assert!(long_file.starts_with("class-"));
        assert!(long_file.len() <= MAX_CLASS_LOG_NAME_BYTES);

        let mut duplicate_classes = shop_schema();
        duplicate_classes
            .classes
            .push(duplicate_classes.classes[0].clone());
        assert!(class_log_names(&duplicate_classes)
            .unwrap_err()
            .message
            .contains("same record file"));
    }

    #[test]
    fn replay_merges_puts_and_applies_relation_cardinality() {
        let log = concat!(
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"pending"},"at":"2026-11-28T09:00:00Z"}"#,
            "\n",
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{"placed_at":"2026-11-28T09:05:00Z"},"at":"2026-11-28T09:01:00Z"}"#,
            "\n",
            r#"{"op":"link","class":"Order","id":"o-1","relation":"customer","to":"c-1","at":"2026-11-28T09:02:00Z"}"#,
            "\n",
            r#"{"op":"link","class":"Order","id":"o-1","relation":"customer","to":"c-2","at":"2026-11-28T09:03:00Z"}"#,
            "\n",
            r#"{"op":"link","class":"Order","id":"o-1","relation":"items","to":"p-1","at":"2026-11-28T09:04:00Z"}"#,
            "\n",
            r#"{"op":"link","class":"Order","id":"o-1","relation":"items","to":"p-2","at":"2026-11-28T09:05:00Z"}"#,
            "\n",
            r#"{"op":"unlink","class":"Order","id":"o-1","relation":"items","to":"p-1","at":"2026-11-28T09:06:00Z"}"#,
        );
        let replayed = replay_order(log, None);
        let order = replayed.records.get("o-1").unwrap();
        assert_eq!(
            order.attrs.get("status"),
            Some(&Value::String("pending".to_string()))
        );
        assert_eq!(
            order.attrs.get("placed_at"),
            Some(&Value::String("2026-11-28T09:05:00Z".to_string()))
        );
        assert_eq!(
            order.relations["customer"]
                .iter()
                .cloned()
                .collect::<Vec<_>>(),
            vec!["c-2"]
        );
        assert_eq!(
            order.relations["items"].iter().cloned().collect::<Vec<_>>(),
            vec!["p-2"]
        );
    }

    #[test]
    fn record_equality_ignores_diagnostic_source_lines() {
        let schema = shop_schema();
        let event = r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"pending"},"at":"2026-11-28T09:00:00Z"}"#;
        let first = replay(Cursor::new(event), "Order", &schema, None).unwrap();
        let shifted = replay(
            Cursor::new(concat!(
                r#"{"op":"put","class":"Order","id":"o-other","attrs":{},"at":"2026-11-28T08:00:00Z"}"#,
                "\n",
                r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"pending"},"at":"2026-11-28T09:00:00Z"}"#,
            )),
            "Order",
            &schema,
            None,
        )
        .unwrap();

        assert_ne!(
            first.records["o-1"].updated_line,
            shifted.records["o-1"].updated_line
        );
        assert_eq!(first.records["o-1"], shifted.records["o-1"]);
    }

    #[test]
    fn delete_hides_a_record_and_a_later_put_recreates_it_cleanly() {
        let log = concat!(
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"pending"},"at":"2026-11-28T09:00:00Z","source":"seed","valid_from":"2026-11-01"}"#,
            "\n",
            r#"{"op":"link","class":"Order","id":"o-1","relation":"customer","to":"c-1","at":"2026-11-28T09:01:00Z"}"#,
            "\n",
            r#"{"op":"delete","class":"Order","id":"o-1","at":"2026-11-28T09:02:00Z"}"#,
            "\n",
            r#"{"op":"link","class":"Order","id":"o-1","relation":"customer","to":"c-between","at":"2026-11-28T09:02:30Z"}"#,
            "\n",
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"paid"},"at":"2026-11-28T09:03:00Z"}"#,
        );
        let before_delete = replay_order(log, Some("2026-11-28T09:01:00Z"));
        assert_eq!(
            before_delete.records["o-1"].attrs["status"],
            Value::String("pending".to_string())
        );
        assert_eq!(
            before_delete.records["o-1"].relations["customer"],
            BTreeSet::from(["c-1".to_string()])
        );

        let through_delete = replay_order(log, Some("2026-11-28T09:02:30Z"));
        let deleted = &through_delete.records["o-1"];
        assert!(deleted.deleted);
        assert!(deleted.attrs.is_empty());
        assert!(deleted.relations.is_empty());
        assert!(deleted.source.is_none());
        assert!(deleted.valid_from.is_none());
        assert_eq!(through_delete.live_records().count(), 0);

        let replayed = replay_order(log, None);
        let order = replayed.records.get("o-1").unwrap();
        assert!(!order.deleted);
        assert_eq!(
            order.attrs.to_map(),
            BTreeMap::from([("status".to_string(), Value::String("paid".to_string()))])
        );
        assert!(order.relations.is_empty());
    }

    #[test]
    fn repeated_links_keep_only_the_latest_live_source_lines() {
        let mut log = String::new();
        for (op, target) in [("link", "a"), ("link", "a"), ("link", "b"), ("unlink", "b")] {
            log.push_str(&format!(r#"{{"op":"{op}","class":"Order","id":"o","relation":"items","to":"{target}","at":"2026-01-01T00:00:00Z"}}"#));
            log.push('\n');
        }
        let state = replay_order(&log, None);
        let lines = &state.records["o"].relation_target_lines["items"];
        assert_eq!(lines.len(), 1);
        assert_eq!(lines["a"], 2);
    }

    #[test]
    fn unlink_for_an_unknown_id_does_not_create_a_record() {
        let log = r#"{"op":"unlink","class":"Order","id":"missing","relation":"items","to":"p-1","at":"2026-11-28T09:00:00Z"}"#;
        let replayed = replay_order(log, None);
        assert!(replayed.records.is_empty());
        assert_eq!(replayed.live_records().count(), 0);
    }

    #[test]
    fn delete_for_an_unknown_id_does_not_create_a_tombstone() {
        let log = r#"{"op":"delete","class":"Order","id":"missing","at":"2026-11-28T09:00:00Z"}"#;
        let replayed = replay_order(log, None);
        assert!(replayed.records.is_empty());
        assert_eq!(replayed.live_records().count(), 0);
    }

    #[test]
    fn as_of_is_inclusive_and_normalizes_time_zone_offsets() {
        let log = concat!(
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"pending"},"at":"2026-11-28T10:00:00+01:00"}"#,
            "\n",
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"paid"},"at":"2026-11-28T09:00:01Z"}"#,
        );
        let at_first = replay_order(log, Some("2026-11-28T09:00:00Z"));
        assert_eq!(
            at_first.records["o-1"].attrs["status"],
            Value::String("pending".to_string())
        );
        let after_first = replay_order(log, Some("2026-11-28T09:00:01Z"));
        assert_eq!(
            after_first.records["o-1"].attrs["status"],
            Value::String("paid".to_string())
        );
    }

    #[test]
    fn replay_reports_out_of_order_timestamps_and_malformed_lines() {
        let log = concat!(
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{},"at":"2026-11-28T09:00:02Z"}"#,
            "\n",
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{},"at":"2026-11-28T09:00:01Z"}"#,
        );
        assert_eq!(replay_order(log, None).warnings[0].line, 2);
        let out_of_order = concat!(
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{},"at":"2026-11-28T10:00:00Z"}"#,
            "\n",
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
            "\n",
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{},"at":"2026-11-28T09:30:00Z"}"#,
        );
        assert_eq!(
            replay_order(out_of_order, None)
                .warnings
                .iter()
                .map(|warning| warning.line)
                .collect::<Vec<_>>(),
            vec![2, 3]
        );
        let error = replay(
            Cursor::new("{\"op\":\"put\"}\n"),
            "Order",
            &shop_schema(),
            None,
        )
        .unwrap_err();
        assert_eq!(error.line, 1);
        assert!(error.message.contains("invalid JSON record"));

        let equal_timestamps = concat!(
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"pending"},"at":"2026-11-28T09:00:00Z"}"#,
            "\n",
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"paid"},"at":"2026-11-28T09:00:00Z"}"#,
        );
        let equal = replay_order(equal_timestamps, None);
        assert!(equal.warnings.is_empty());
        assert_eq!(equal.records["o-1"].attrs["status"], "paid");

        let mismatch = replay(
            Cursor::new(
                r#"{"op":"delete","class":"Product","id":"p-1","at":"2026-11-28T09:00:00Z"}"#,
            ),
            "Order",
            &shop_schema(),
            None,
        )
        .unwrap_err();
        assert_eq!(mismatch.line, 1);
        assert!(mismatch
            .message
            .contains("does not match the 'Order' class log"));
    }

    #[test]
    fn event_parser_requires_a_zoned_time_and_rejects_unknown_fields() {
        let without_zone =
            r#"{"op":"delete","class":"Order","id":"o-1","at":"2026-11-28T09:00:00"}"#;
        assert!(RecordEvent::parse(without_zone, "Order", 4)
            .unwrap_err()
            .message
            .contains("timestamp"));
        let extra = r#"{"op":"delete","class":"Order","id":"o-1","at":"2026-11-28T09:00:00Z","extra":true}"#;
        assert!(RecordEvent::parse(extra, "Order", 5)
            .unwrap_err()
            .message
            .contains("unknown field"));

        let duplicate_field =
            r#"{"op":"delete","class":"Order","id":"o-1","id":"o-2","at":"2026-11-28T09:00:00Z"}"#;
        assert!(RecordEvent::parse(duplicate_field, "Order", 6)
            .unwrap_err()
            .message
            .contains("duplicate field"));
        let duplicate_attr = r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"pending","status":"paid"},"at":"2026-11-28T09:00:00Z"}"#;
        assert!(RecordEvent::parse(duplicate_attr, "Order", 7)
            .unwrap_err()
            .message
            .contains("duplicate attribute"));
        let explicit_null = r#"{"op":"put","class":"Order","id":"o-1","attrs":{},"relation":null,"at":"2026-11-28T09:00:00Z"}"#;
        assert!(RecordEvent::parse(explicit_null, "Order", 8).is_err());
    }

    #[test]
    fn event_encoding_round_trips_exact_json_numbers() {
        let attrs = BTreeMap::from([(
            "count".to_string(),
            serde_json::from_str::<Value>("0.10000000000000000002").unwrap(),
        )]);
        let event = RecordEvent {
            op: RecordOperation::Put { attrs },
            class: "Order".to_string(),
            id: "o-1".to_string(),
            at: parse_timestamp("2026-11-28T09:00:00Z").unwrap(),
            source: Some("test".to_string()),
            valid_from: Some("2026-11-01".to_string()),
            valid_to: Some("2026-12-01".to_string()),
        };
        let line = event.to_json_line().unwrap();
        assert!(line.contains("0.10000000000000000002"));
        let parsed = RecordEvent::parse(&line, "Order", 1).unwrap();
        assert_eq!(parsed, event);
        assert!(RecordEvent {
            id: String::new(),
            ..event.clone()
        }
        .to_json_line()
        .unwrap_err()
        .message
        .contains("id must not be empty"));
        assert!(RecordEvent {
            valid_from: Some("not-a-date".to_string()),
            ..event
        }
        .to_json_line()
        .unwrap_err()
        .message
        .contains("valid_from"));
    }

    #[test]
    fn event_encoder_enforces_the_replay_line_limit_after_json_escaping() {
        let base_event = RecordEvent {
            op: RecordOperation::Put {
                attrs: BTreeMap::from([("value".to_string(), Value::String(String::new()))]),
            },
            class: "Order".to_string(),
            id: "o-1".to_string(),
            at: parse_timestamp("2026-11-28T09:00:00Z").unwrap(),
            source: None,
            valid_from: None,
            valid_to: None,
        };
        let base_length = base_event.to_json_line().unwrap().len();
        let remaining = MAX_RECORD_LINE_BYTES - base_length;
        let escaped_value = format!(
            "{}{}",
            "\n".repeat(remaining / 2),
            "x".repeat(remaining % 2)
        );
        let boundary = RecordEvent {
            op: RecordOperation::Put {
                attrs: BTreeMap::from([(
                    "value".to_string(),
                    Value::String(escaped_value.clone()),
                )]),
            },
            ..base_event.clone()
        };
        let line = boundary.to_json_line().unwrap();
        assert_eq!(line.len(), MAX_RECORD_LINE_BYTES);
        assert!(replay(Cursor::new(line.as_bytes()), "Order", &shop_schema(), None).is_ok());

        let oversized = RecordEvent {
            op: RecordOperation::Put {
                attrs: BTreeMap::from([(
                    "value".to_string(),
                    Value::String(format!("{escaped_value}x")),
                )]),
            },
            ..base_event
        };
        assert!(oversized
            .to_json_line()
            .unwrap_err()
            .message
            .contains("byte limit"));
    }

    #[test]
    fn valid_dates_require_unsigned_four_digit_years() {
        for date in ["+2026-01-01", "-2026-01-01", "10000-01-01"] {
            assert!(validate_date(date, "valid_from", 1).is_err(), "{date}");
        }
        assert!(validate_date("2026-01-01", "valid_from", 1).is_ok());
    }

    /// A log of many parser batches must replay as if it were read line by line.
    #[test]
    fn a_long_log_replays_in_order_and_reports_its_first_error() {
        let line = |index: usize| {
            format!(
                r#"{{"op":"put","class":"Order","id":"o-{}","attrs":{{"status":"s{index}"}},"at":"2026-11-28T09:00:{:02}Z"}}"#,
                index % 700,
                if index == 6_000 { 0 } else { 1 }
            )
        };
        let mut lines: Vec<String> = (1..=8_000).map(line).collect();
        let log = format!("\u{feff}{}\r\n", lines.join("\r\n"));
        assert!(log.len() > 8 * REPLAY_BATCH_BYTES);

        let replayed = replay_order(&log, None);
        assert_eq!(replayed.records.len(), 700);
        for last in 7_301..=8_000 {
            let record = &replayed.records[&format!("o-{}", last % 700)];
            assert_eq!(record.attrs["status"], format!("s{last}"));
            assert_eq!(record.updated_line, last);
        }
        let warnings: Vec<_> = replayed.warnings.iter().map(|item| item.line).collect();
        assert_eq!(warnings, [6_000]);

        lines[7_500] = "x".repeat(MAX_RECORD_LINE_BYTES + 1);
        for (index, message) in [(7_499, "invalid JSON"), (3_000, "must not be empty")] {
            let error = |lines: &[String]| {
                let log = lines.join("\n");
                replay(Cursor::new(log), "Order", &shop_schema(), None).unwrap_err()
            };
            if index == 7_499 {
                let oversized = error(&lines);
                assert_eq!(oversized.line, 7_501);
                assert!(oversized.message.contains("byte limit"), "{oversized}");
                lines[index] = "{".to_string();
            } else {
                lines[index] = lines[index].replace("o-201", "");
            }
            let first = error(&lines);
            assert_eq!(first.line, index + 1);
            assert!(first.message.contains(message), "{first}");
        }
    }

    #[test]
    fn replay_accepts_a_bom_and_rejects_blank_or_oversized_lines() {
        let event = r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"pending"},"at":"2026-11-28T09:00:00Z"}"#;
        let with_bom = format!("\u{feff}{event}\n");
        assert_eq!(
            replay_order(&with_bom, None).records["o-1"].attrs["status"],
            Value::String("pending".to_string())
        );
        // Whitespace-only lines are invalid JSON rather than ignored; assert through the raw API.
        let blank_error = replay(
            Cursor::new(format!("{event}\n\n")),
            "Order",
            &shop_schema(),
            None,
        )
        .unwrap_err();
        assert_eq!(blank_error.line, 2);

        let oversized = format!("{{{}", " ".repeat(MAX_RECORD_LINE_BYTES));
        let error = replay(Cursor::new(oversized), "Order", &shop_schema(), None).unwrap_err();
        assert!(error.message.contains("byte limit"));
    }

    #[test]
    fn child_relation_cardinality_shadows_the_parent() {
        let text = "name: shadow-test\nversion: 0.1.0\nclasses:\n  Parent:\n    description: Parent.\n    relations:\n      items: {to: Target, many: true}\n  Child:\n    description: Child.\n    is_a: Parent\n    relations:\n      items: {to: Target}\n  Target:\n    description: Target.\n";
        let (schema, report) = crate::report::load_text(text);
        assert!(
            !report.has_errors(),
            "{}",
            crate::report::render(&report, "test", text)
        );
        let schema = schema.unwrap();
        let log = concat!(
            r#"{"op":"link","class":"Child","id":"c-1","relation":"items","to":"t-1","at":"2026-11-28T09:00:00Z"}"#,
            "\n",
            r#"{"op":"link","class":"Child","id":"c-1","relation":"items","to":"t-2","at":"2026-11-28T09:01:00Z"}"#,
        );
        let replayed = replay(Cursor::new(log), "Child", &schema, None).unwrap();
        assert_eq!(replayed.records["c-1"].relations["items"].len(), 1);
    }

    #[test]
    fn unset_clears_a_value_and_reads_back() {
        let lines = [
            r#"{"op":"put","class":"Order","id":"o-1","attrs":{"status":"paid","placed_at":"2026-11-28T09:00:00Z"},"at":"2026-11-28T09:00:00Z"}"#,
            r#"{"at":"2026-11-28T09:01:00Z","class":"Order","id":"o-1","op":"unset","unset":["status"]}"#,
        ];
        let event = RecordEvent::parse(lines[1], "Order", 2).unwrap();
        assert_eq!(event.to_json_line().unwrap(), lines[1]);
        let schema = crate::load_text(include_str!("../../../examples/shop/ontology.yaml"))
            .0
            .unwrap();
        let state = replay(Cursor::new(lines.join("\n")), "Order", &schema, None).unwrap();
        assert_eq!(state.records["o-1"].attrs.get("status"), None);
        assert!(state.records["o-1"].attrs.get("placed_at").is_some());
        let bad = r#"{"op":"put","class":"Order","id":"o-1","attrs":{},"unset":["x"],"at":"2026-11-28T09:00:00Z"}"#;
        assert!(RecordEvent::parse(bad, "Order", 1).is_err());
    }
}
