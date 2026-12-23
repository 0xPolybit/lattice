//! Schema-aware checks for record write events.

use std::borrow::Cow;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::hash_map::Entry;
use std::collections::HashMap;

use regex::Regex;
use serde_json::Value;
use time::OffsetDateTime;

use super::index::canonical_value;
use super::{Record, RecordError, RecordEvent, RecordOperation, Replay};
use crate::query::{self, AttributeInfo, ClassInfo};
use crate::schema::{self, Number, Schema};
use crate::show::ancestors;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TargetResolution {
    Live { class: String },
    Deleted { classes: Vec<String> },
    Missing,
    WrongClass { actual: Vec<String> },
    Ambiguous { classes: Vec<String> },
}

pub(crate) fn class_is_or_subclass(schema: &Schema, candidate: &str, parent: &str) -> bool {
    let Some(class) = schema
        .classes
        .iter()
        .find(|class| class.name.value == candidate)
    else {
        return false;
    };
    candidate == parent
        || ancestors(schema, class)
            .iter()
            .any(|ancestor| ancestor.name.value == parent)
}

pub(crate) fn resolve_target(
    schema: &Schema,
    records: &std::collections::BTreeMap<String, Replay>,
    expected_class: &str,
    id: &str,
) -> TargetResolution {
    resolve_target_with_pending_source(schema, records, expected_class, id, None)
}

fn resolve_target_with_pending_source(
    schema: &Schema,
    records: &std::collections::BTreeMap<String, Replay>,
    expected_class: &str,
    id: &str,
    pending_source_class: Option<&str>,
) -> TargetResolution {
    let mut live_accepted = Vec::new();
    let mut deleted_accepted = Vec::new();
    let mut wrong_live_class = Vec::new();
    for (class, state) in records {
        if pending_source_class.is_some_and(|pending| pending == class) {
            continue;
        }
        let Some(record) = state.records.get(id) else {
            continue;
        };
        if class_is_or_subclass(schema, class, expected_class) {
            if record.deleted {
                deleted_accepted.push(class.clone());
            } else {
                live_accepted.push(class.clone());
            }
        } else if !record.deleted {
            wrong_live_class.push(class.clone());
        }
    }
    if let Some(source_class) = pending_source_class {
        if class_is_or_subclass(schema, source_class, expected_class) {
            live_accepted.push(source_class.to_string());
        } else {
            wrong_live_class.push(source_class.to_string());
        }
    }
    live_accepted.sort();
    deleted_accepted.sort();
    wrong_live_class.sort();
    if live_accepted.len() > 1 {
        TargetResolution::Ambiguous {
            classes: live_accepted,
        }
    } else if let Some(class) = live_accepted.into_iter().next() {
        TargetResolution::Live { class }
    } else if !deleted_accepted.is_empty() {
        TargetResolution::Deleted {
            classes: deleted_accepted,
        }
    } else if !wrong_live_class.is_empty() {
        TargetResolution::WrongClass {
            actual: wrong_live_class,
        }
    } else {
        TargetResolution::Missing
    }
}

pub(crate) fn parse_attributes_json(
    text: &str,
) -> Result<std::collections::BTreeMap<String, Value>, RecordError> {
    let attrs: super::UniqueAttrs = serde_json::from_str(text)
        .map_err(|error| RecordError::at(0, format!("invalid JSON attributes object: {error}")))?;
    super::reject_object_values(&attrs.0, 0)?;
    Ok(attrs.0)
}

/// Check an event before appending it. Required members and target existence are deliberately
/// deferred to `check-data`, so records can be assembled in multiple operations.
pub(crate) fn validate_event(
    schema: &Schema,
    event: &RecordEvent,
    current: &std::collections::BTreeMap<String, Replay>,
) -> Result<(), RecordError> {
    let class = query::class(schema, &event.class).map_err(|error| {
        let hint = error
            .help()
            .map_or_else(String::new, |help| format!("; help: {help}"));
        RecordError::at(0, format!("{error}{hint}"))
    })?;
    validate_event_inner(schema, &class, event, current, false, None)
}

/// Check one imported event of `class`, using `unique` instead of scanning every record.
pub(crate) fn validate_import_event(
    schema: &Schema,
    class: &ClassInfo,
    event: &RecordEvent,
    current: &std::collections::BTreeMap<String, Replay>,
    source_will_be_live: bool,
    unique: &UniqueIndex<'_>,
) -> Result<(), RecordError> {
    validate_event_inner(
        schema,
        class,
        event,
        current,
        source_will_be_live,
        Some(unique),
    )
}

/// Live values of the unique attributes of one class, so each imported row avoids a scan of every
/// record. It covers the records of every class that shares each attribute's declaration.
pub(crate) struct UniqueIndex<'a> {
    columns: Vec<UniqueColumn<'a>>,
}

struct UniqueColumn<'a> {
    attribute: &'a AttributeInfo,
    /// The class and id of each record that holds a value, by the value's comparison key.
    holders: HashMap<String, Vec<(&'a str, String)>>,
}

impl<'a> UniqueIndex<'a> {
    pub(crate) fn new(
        schema: &'a Schema,
        class: &'a ClassInfo,
        records: &std::collections::BTreeMap<String, Replay>,
    ) -> Self {
        let columns = effective_attributes(class)
            // Lists of values keep the scan: they are compared as whole lists.
            .filter(|attribute| attribute.unique && !attribute.many)
            .map(|attribute| {
                let mut column = UniqueColumn {
                    attribute,
                    holders: HashMap::new(),
                };
                for candidate in &schema.classes {
                    let name = candidate.name.value.as_str();
                    if shares_attribute(schema, name, attribute) {
                        for record in records.get(name).into_iter().flat_map(Replay::live_records) {
                            column.insert(name, record);
                        }
                    }
                }
                column
            })
            .collect();
        Self { columns }
    }

    /// Add the values of a record of the indexed class.
    pub(crate) fn insert(&mut self, class: &'a ClassInfo, record: &Record) {
        if !record.deleted {
            for column in &mut self.columns {
                column.insert(&class.name, record);
            }
        }
    }

    pub(crate) fn remove(&mut self, record: &Record) {
        for column in &mut self.columns {
            let Some(key) = column.key(record) else {
                continue;
            };
            if let Some(holders) = column.holders.get_mut(&key) {
                holders.retain(|(class, id)| *class != record.class || *id != record.id);
                if holders.is_empty() {
                    column.holders.remove(&key);
                }
            }
        }
    }

    /// Whether another record holds `value`, or `None` when the index does not cover it.
    fn held_by_other(
        &self,
        attribute: &AttributeInfo,
        value: &Value,
        event: &RecordEvent,
    ) -> Option<bool> {
        let column = self
            .columns
            .iter()
            .find(|column| column.attribute.name == attribute.name)?;
        let key = canonical_value(value, &attribute.ty)?;
        Some(column.holders.get(&key).is_some_and(|holders| {
            holders
                .iter()
                .any(|(class, id)| *class != event.class || *id != event.id)
        }))
    }
}

impl<'a> UniqueColumn<'a> {
    fn key(&self, record: &Record) -> Option<String> {
        canonical_value(record.attrs.get(&self.attribute.name)?, &self.attribute.ty)
    }

    fn insert(&mut self, class: &'a str, record: &Record) {
        if let Some(key) = self.key(record) {
            let holder = (class, record.id.clone());
            match self.holders.entry(key) {
                Entry::Occupied(mut holders) => holders.get_mut().push(holder),
                // A unique value nearly always has one holder, so allocate room for exactly one.
                Entry::Vacant(slot) => {
                    slot.insert(vec![holder]);
                }
            }
        }
    }
}

/// The attributes of a class with those that a child declaration hides left out.
fn effective_attributes(class: &ClassInfo) -> impl Iterator<Item = &AttributeInfo> {
    class
        .attributes
        .iter()
        .enumerate()
        .filter(|(index, attribute)| {
            !class.attributes[..*index]
                .iter()
                .any(|earlier| earlier.name == attribute.name)
        })
        .map(|(_, attribute)| attribute)
}

/// Whether `class_name` gets `attribute` from the same declaration, so both share its unique values.
fn shares_attribute(schema: &Schema, class_name: &str, attribute: &AttributeInfo) -> bool {
    class_is_or_subclass(schema, class_name, &attribute.owner)
        && query::class(schema, class_name).is_ok_and(|class| {
            class
                .attributes
                .iter()
                .find(|candidate| candidate.name == attribute.name)
                .is_some_and(|candidate| candidate.owner == attribute.owner)
        })
}

fn validate_event_inner(
    schema: &Schema,
    class: &ClassInfo,
    event: &RecordEvent,
    current: &std::collections::BTreeMap<String, Replay>,
    source_will_be_live: bool,
    unique: Option<&UniqueIndex<'_>>,
) -> Result<(), RecordError> {
    if class.is_abstract {
        return Err(RecordError::at(
            0,
            format!("cannot write a record for abstract class '{}'", event.class),
        ));
    }

    match &event.op {
        RecordOperation::Put { attrs } => {
            for (name, value) in attrs {
                let attribute = class
                    .attributes
                    .iter()
                    .find(|attribute| attribute.name == *name)
                    .ok_or_else(|| {
                        let hint = crate::names::closest(
                            name,
                            class
                                .attributes
                                .iter()
                                .map(|attribute| attribute.name.as_str()),
                        )
                        .map_or_else(String::new, |suggestion| {
                            format!("; did you mean '{suggestion}'?")
                        });
                        RecordError::at(
                            0,
                            format!(
                                "unknown attribute '{name}' on class '{}'{}",
                                event.class, hint
                            ),
                        )
                    })?;
                validate_attribute_value(schema, &event.class, &event.id, attribute, value)?;
                if attribute.unique
                    && unique_value_exists(schema, current, unique, event, attribute, value)
                {
                    return Err(RecordError::at(
                        0,
                        format!(
                            "value for unique attribute '{name}' already belongs to another live record in '{}' and its subclasses",
                            attribute.owner
                        ),
                    ));
                }
            }
        }
        RecordOperation::Link { relation, .. } | RecordOperation::Unlink { relation, .. } => {
            if !class
                .relations
                .iter()
                .any(|member| member.name == *relation)
            {
                let hint = crate::names::closest(
                    relation,
                    class.relations.iter().map(|member| member.name.as_str()),
                )
                .map_or_else(String::new, |suggestion| {
                    format!("; did you mean '{suggestion}'?")
                });
                return Err(RecordError::at(
                    0,
                    format!(
                        "unknown relation '{relation}' on class '{}'{}",
                        event.class, hint
                    ),
                ));
            }
            if !source_will_be_live
                && current
                    .get(&event.class)
                    .and_then(|state| state.records.get(&event.id))
                    .is_some_and(|record| record.deleted)
            {
                return Err(RecordError::at(
                    0,
                    format!(
                        "cannot change relations on deleted record '{}:{}'",
                        event.class, event.id
                    ),
                ));
            }
            if let RecordOperation::Link { relation, to } = &event.op {
                let target_class = class
                    .relations
                    .iter()
                    .find(|member| member.name == *relation)
                    .expect("the relation was checked above")
                    .target
                    .clone();
                let target = if source_will_be_live && to == &event.id {
                    resolve_target_with_imported_source(
                        schema,
                        current,
                        &target_class,
                        to,
                        &event.class,
                    )
                } else {
                    resolve_target(schema, current, &target_class, to)
                };
                match target {
                    TargetResolution::Deleted { classes } => {
                        return Err(RecordError::at(
                            0,
                            format!(
                                "relation '{relation}' points to deleted target '{to}' in class(es) {}",
                                classes.join(", ")
                            ),
                        ));
                    }
                    TargetResolution::WrongClass { actual } => {
                        return Err(RecordError::at(
                            0,
                            format!(
                                "relation '{relation}' expects '{target_class}:{to}', but the id exists as '{}'",
                                actual.join("/"),
                            ),
                        ));
                    }
                    TargetResolution::Ambiguous { classes } => {
                        return Err(RecordError::at(
                            0,
                            format!("relation '{relation}' target id '{to}' is ambiguous across classes {}", classes.join(", ")),
                        ));
                    }
                    TargetResolution::Live { .. } | TargetResolution::Missing => {}
                }
            }
        }
        RecordOperation::Unset { attributes } => {
            let record = current
                .get(&event.class)
                .and_then(|state| state.records.get(&event.id))
                .filter(|record| !record.deleted)
                .ok_or_else(|| {
                    RecordError::at(
                        0,
                        format!(
                            "cannot unset attributes of missing record '{}:{}'",
                            event.class, event.id
                        ),
                    )
                })?;
            // A value left over from an attribute the design no longer has can be cleared too.
            if let Some(name) = attributes.iter().find(|name| {
                record.attrs.get(name).is_none()
                    && !class.attributes.iter().any(|a| a.name == **name)
            }) {
                return Err(RecordError::at(
                    0,
                    format!("unknown attribute '{name}' on class '{}'", event.class),
                ));
            }
        }
        RecordOperation::Delete => {
            let existing = current
                .get(&event.class)
                .and_then(|state| state.records.get(&event.id));
            if existing.is_none_or(|record| record.deleted) {
                return Err(RecordError::at(
                    0,
                    format!(
                        "cannot delete missing record '{}:{}'",
                        event.class, event.id
                    ),
                ));
            }
        }
    }

    Ok(())
}

fn resolve_target_with_imported_source(
    schema: &Schema,
    records: &std::collections::BTreeMap<String, Replay>,
    expected_class: &str,
    id: &str,
    source_class: &str,
) -> TargetResolution {
    resolve_target_with_pending_source(schema, records, expected_class, id, Some(source_class))
}

fn unique_value_exists(
    schema: &Schema,
    records: &std::collections::BTreeMap<String, Replay>,
    unique: Option<&UniqueIndex<'_>>,
    event: &RecordEvent,
    attribute: &AttributeInfo,
    value: &Value,
) -> bool {
    if let Some(held) = unique.and_then(|index| index.held_by_other(attribute, value, event)) {
        return held;
    }
    records.iter().any(|(class_name, state)| {
        if !shares_attribute(schema, class_name, attribute) {
            return false;
        }
        state.live_records().any(|record| {
            !(record.class == event.class && record.id == event.id)
                && record
                    .attrs
                    .get(&attribute.name)
                    .is_some_and(|existing| typed_equal(existing, value, &attribute.ty))
        })
    })
}

pub(crate) fn validate_attribute_value(
    schema: &Schema,
    class: &str,
    id: &str,
    attribute: &AttributeInfo,
    value: &Value,
) -> Result<(), RecordError> {
    if attribute.many {
        let values = value.as_array().ok_or_else(|| {
            issue(
                class,
                id,
                &attribute.name,
                "must be a JSON array because the attribute is many-valued",
            )
        })?;
        for (index, value) in values.iter().enumerate() {
            validate_scalar(schema, class, id, attribute, value).map_err(|error| {
                RecordError::at(0, format!("{} (array item {})", error.message, index + 1))
            })?;
        }
    } else {
        validate_scalar(schema, class, id, attribute, value)?;
    }
    Ok(())
}

fn validate_scalar(
    schema: &Schema,
    class: &str,
    id: &str,
    attribute: &AttributeInfo,
    value: &Value,
) -> Result<(), RecordError> {
    let name = &attribute.name;
    let validation_error = match attribute.ty.as_str() {
        "string" => (!value.is_string()).then(|| "must be a string".to_string()),
        "integer" | "decimal" => (!value.is_number()).then(|| "must be a JSON number".to_string()),
        "boolean" => (!value.is_boolean()).then(|| "must be a boolean".to_string()),
        "date" => (!value.is_string()).then(|| "must be a YYYY-MM-DD string".to_string()),
        "datetime" => {
            (!value.is_string()).then(|| "must be an RFC 3339 timestamp string".to_string())
        }
        enum_name => match value.as_str() {
            None => Some(format!("must be a string value from enum '{enum_name}'")),
            Some(text) => schema
                .enums
                .iter()
                .find(|item| item.name.value == enum_name)
                .filter(|item| item.values.iter().any(|member| member.name.value == text))
                .is_none()
                .then(|| format!("is not a valid value of enum '{enum_name}'")),
        },
    };
    if let Some(message) = validation_error {
        return Err(issue(class, id, name, &message));
    }

    match attribute.ty.as_str() {
        "string" => {
            if let Some(pattern) = &attribute.pattern {
                let text = value.as_str().expect("string type was checked");
                if !matches_pattern(pattern, text) {
                    return Err(issue(
                        class,
                        id,
                        name,
                        &format!("does not match pattern '{pattern}'"),
                    ));
                }
            }
        }
        "date" => {
            let text = value.as_str().expect("date type was checked");
            super::validate_date(text, name, 0)
                .map_err(|error| issue(class, id, name, &error.message))?;
        }
        "datetime" => {
            let text = value.as_str().expect("datetime type was checked");
            super::parse_timestamp(text).map_err(|error| {
                issue(
                    class,
                    id,
                    name,
                    &format!("has invalid datetime value '{text}': {error}"),
                )
            })?;
        }
        "integer" | "decimal" => {
            let number_text = value
                .as_number()
                .expect("number type was checked")
                .to_string();
            let number = schema::parse_number(&number_text).map_err(|_| {
                issue(
                    class,
                    id,
                    name,
                    &format!("has an unsupported number '{number_text}'"),
                )
            })?;
            if attribute.ty == "integer" && !number.is_integer_value() {
                return Err(issue(class, id, name, "must be a whole number"));
            }
            if attribute
                .min
                .as_ref()
                .is_some_and(|minimum| number.compare(minimum) == Ordering::Less)
            {
                return Err(issue(class, id, name, "is below its minimum"));
            }
            if attribute
                .max
                .as_ref()
                .is_some_and(|maximum| number.compare(maximum) == Ordering::Greater)
            {
                return Err(issue(class, id, name, "is above its maximum"));
            }
        }
        _ => {}
    }
    Ok(())
}

/// Whether `text` matches a schema pattern. Compiling a pattern costs far more than matching it, so
/// each thread keeps the patterns it has compiled.
fn matches_pattern(pattern: &str, text: &str) -> bool {
    thread_local! {
        static COMPILED: RefCell<HashMap<String, Regex>> = RefCell::new(HashMap::new());
    }
    COMPILED.with_borrow_mut(|compiled| {
        if !compiled.contains_key(pattern) {
            let regex =
                Regex::new(pattern).expect("schema checking already validated this pattern");
            compiled.insert(pattern.to_string(), regex);
        }
        compiled[pattern].is_match(text)
    })
}

fn typed_equal(left: &Value, right: &Value, ty: &str) -> bool {
    typed_compare(left, right, ty) == Ordering::Equal
}

pub(crate) fn typed_compare(left: &Value, right: &Value, ty: &str) -> Ordering {
    Operand::new(Cow::Borrowed(left), ty).compare(&Operand::new(Cow::Borrowed(right), ty))
}

/// A value read once for comparisons with other values of the same schema type.
pub(crate) struct Operand<'a> {
    pub(crate) value: Cow<'a, Value>,
    parsed: Parsed,
}

enum Parsed {
    Number(Box<Number>),
    Time(OffsetDateTime),
    /// The value is compared as it is written.
    Plain,
}

impl<'a> Operand<'a> {
    pub(crate) fn new(value: Cow<'a, Value>, ty: &str) -> Self {
        let parsed = match ty {
            "integer" | "decimal" => value
                .as_number()
                .and_then(|number| schema::parse_number(&number.to_string()).ok())
                .map(|number| Parsed::Number(Box::new(number))),
            "datetime" => value
                .as_str()
                .and_then(|text| super::parse_timestamp(text).ok())
                .map(Parsed::Time),
            _ => None,
        };
        Self {
            value,
            parsed: parsed.unwrap_or(Parsed::Plain),
        }
    }

    pub(crate) fn compare(&self, other: &Operand<'_>) -> Ordering {
        match (&self.parsed, &other.parsed) {
            (Parsed::Number(left), Parsed::Number(right)) => left.compare(right),
            (Parsed::Time(left), Parsed::Time(right)) => left.cmp(right),
            _ => match (&*self.value, &*other.value) {
                (Value::Bool(left), Value::Bool(right)) => left.cmp(right),
                (Value::String(left), Value::String(right)) => left.cmp(right),
                (left, right) => left.to_string().cmp(&right.to_string()),
            },
        }
    }
}

fn issue(class: &str, id: &str, member: &str, message: &str) -> RecordError {
    RecordError::at(
        0,
        format!("record '{class}:{id}' attribute '{member}' {message}"),
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::records::{Members, Record};

    fn schema() -> Schema {
        let text = "name: validation-test\nversion: 0.1.0\nenums:\n  Status:\n    values: [open, closed]\nclasses:\n  Entry:\n    description: A record to validate.\n    attributes:\n      code: {type: string, unique: true, pattern: '^[A-Z]+$'}\n      qty: {type: integer, min: 1, max: 10}\n      amount: {type: decimal}\n      status: {type: Status}\n      day: {type: date}\n      started_at: {type: datetime}\n      enabled: {type: boolean}\n      labels: {type: string, many: true}\n      precise: {type: decimal, min: 9007199254740993}\n";
        let (schema, report) = crate::report::load_text(text);
        assert!(!report.has_errors(), "{}", crate::report::summary(&report));
        schema.unwrap()
    }

    fn event(id: &str, attrs: BTreeMap<String, Value>) -> RecordEvent {
        RecordEvent {
            op: RecordOperation::Put { attrs },
            class: "Entry".to_string(),
            id: id.to_string(),
            at: super::super::parse_timestamp("2026-11-28T09:00:00Z").unwrap(),
            source: None,
            valid_from: None,
            valid_to: None,
        }
    }

    fn current() -> BTreeMap<String, Replay> {
        BTreeMap::from([(
            "Entry".to_string(),
            Replay {
                records: BTreeMap::new(),
                warnings: Vec::new(),
            },
        )])
    }

    fn inheritance_schema() -> Schema {
        let text = r#"
name: validation-inheritance
version: 0.1.0
classes:
  Person:
    attributes:
      email: {type: string, unique: true}
  Customer:
    is_a: Person
  Animal:
    abstract: true
  Dog:
    is_a: Animal
  Cat:
    is_a: Animal
  Holder:
    relations:
      pet: {to: Animal}
  Product: {}
"#;
        let (schema, report) = crate::report::load_text(text);
        assert!(!report.has_errors(), "{}", crate::report::summary(&report));
        schema.unwrap()
    }

    fn shadowed_unique_schema() -> Schema {
        let text = r#"
name: validation-shadowed-unique
version: 0.1.0
classes:
  Person:
    attributes:
      key: {type: string, unique: true}
  Customer:
    is_a: Person
    attributes:
      key: {type: string}
  NumericCustomer:
    is_a: Person
    attributes:
      key: {type: integer, unique: true}
"#;
        let (schema, report) = crate::report::load_text(text);
        assert!(!report.has_errors(), "{}", crate::report::summary(&report));
        schema.unwrap()
    }

    fn empty_states(schema: &Schema) -> BTreeMap<String, Replay> {
        schema
            .classes
            .iter()
            .map(|class| {
                (
                    class.name.value.clone(),
                    Replay {
                        records: BTreeMap::new(),
                        warnings: Vec::new(),
                    },
                )
            })
            .collect()
    }

    fn event_for(class: &str, id: &str, op: RecordOperation) -> RecordEvent {
        RecordEvent {
            op,
            class: class.to_string(),
            id: id.to_string(),
            at: super::super::parse_timestamp("2026-11-28T09:00:00Z").unwrap(),
            source: None,
            valid_from: None,
            valid_to: None,
        }
    }

    #[test]
    fn write_validation_accepts_schema_typed_values() {
        let attrs = BTreeMap::from([
            ("code".to_string(), Value::String("ABC".to_string())),
            ("qty".to_string(), serde_json::from_str("3.0").unwrap()),
            (
                "amount".to_string(),
                serde_json::from_str("0.10000000000000000002").unwrap(),
            ),
            ("status".to_string(), Value::String("open".to_string())),
            ("day".to_string(), Value::String("2026-11-28".to_string())),
            (
                "started_at".to_string(),
                Value::String("2026-11-28T09:00:00+01:00".to_string()),
            ),
        ]);
        validate_event(&schema(), &event("e-1", attrs), &current()).unwrap();
    }

    #[test]
    fn write_validation_enforces_types_patterns_bounds_enums_and_unique_values() {
        let schema = schema();
        let bad_pattern = event(
            "e-1",
            BTreeMap::from([("code".to_string(), Value::String("lower".to_string()))]),
        );
        assert!(validate_event(&schema, &bad_pattern, &current())
            .unwrap_err()
            .message
            .contains("pattern"));

        let fractional_integer = event(
            "e-1",
            BTreeMap::from([("qty".to_string(), serde_json::from_str("3.5").unwrap())]),
        );
        assert!(validate_event(&schema, &fractional_integer, &current())
            .unwrap_err()
            .message
            .contains("whole number"));

        let too_large = event(
            "e-1",
            BTreeMap::from([("qty".to_string(), serde_json::json!(11))]),
        );
        assert!(validate_event(&schema, &too_large, &current())
            .unwrap_err()
            .message
            .contains("maximum"));

        let unknown_enum = event(
            "e-1",
            BTreeMap::from([("status".to_string(), Value::String("pending".to_string()))]),
        );
        assert!(validate_event(&schema, &unknown_enum, &current())
            .unwrap_err()
            .message
            .contains("enum"));

        let mut state = current();
        let mut record = Record {
            class: "Entry".to_string(),
            id: "e-existing".to_string(),
            attrs: Members::default(),
            relations: Members::default(),
            relation_target_lines: Default::default(),
            source: None,
            valid_from: None,
            valid_to: None,
            updated_at: super::super::parse_timestamp("2026-11-28T09:00:00Z").unwrap(),
            updated_line: 1,
            deleted: false,
        };
        *record.attrs.entry(&"amount".into(), 1) = serde_json::json!(1);
        state
            .get_mut("Entry")
            .unwrap()
            .records
            .insert(record.id.clone(), record);
        let duplicate = event(
            "e-new",
            BTreeMap::from([("code".to_string(), Value::String("UNIQUE".to_string()))]),
        );
        let mut state_with_unique = state.clone();
        let existing = state_with_unique
            .get_mut("Entry")
            .unwrap()
            .records
            .get_mut("e-existing")
            .unwrap();
        *existing.attrs.entry(&"code".into(), 1) = Value::String("UNIQUE".to_string());
        assert!(validate_event(&schema, &duplicate, &state_with_unique)
            .unwrap_err()
            .message
            .contains("unique"));

        let same_id_update = event(
            "e-existing",
            BTreeMap::from([("code".to_string(), Value::String("UNIQUE".to_string()))]),
        );
        assert!(validate_event(&schema, &same_id_update, &state_with_unique).is_ok());
    }

    #[test]
    fn write_validation_checks_boolean_many_bounds_exact_numbers_and_dates() {
        let schema = schema();
        let valid = event(
            "e-1",
            BTreeMap::from([
                ("enabled".to_string(), Value::Bool(true)),
                ("labels".to_string(), serde_json::json!(["new", "reviewed"])),
                (
                    "precise".to_string(),
                    serde_json::from_str("9007199254740993").unwrap(),
                ),
            ]),
        );
        validate_event(&schema, &valid, &current()).unwrap();

        let below_min = event(
            "e-1",
            BTreeMap::from([(
                "precise".to_string(),
                serde_json::from_str("9007199254740992").unwrap(),
            )]),
        );
        assert!(validate_event(&schema, &below_min, &current())
            .unwrap_err()
            .message
            .contains("below its minimum"));

        for (name, value, expected) in [
            ("enabled", serde_json::json!("true"), "must be a boolean"),
            ("labels", serde_json::json!("one"), "JSON array"),
            ("labels", serde_json::json!(["one", 2]), "array item 2"),
            ("day", serde_json::json!("2026-02-30"), "invalid 'day' date"),
            (
                "started_at",
                serde_json::json!("2026-11-28T09:00:00"),
                "has invalid datetime value '2026-11-28T09:00:00'",
            ),
        ] {
            let candidate = event("e-1", BTreeMap::from([(name.to_string(), value)]));
            let error = validate_event(&schema, &candidate, &current()).unwrap_err();
            assert!(
                error.message.contains(expected),
                "{name}: {}",
                error.message
            );
        }
    }

    #[test]
    fn inherited_unique_values_are_rejected_on_child_writes() {
        let schema = inheritance_schema();
        let mut states = empty_states(&schema);
        let person_log = r#"{"op":"put","class":"Person","id":"p-1","attrs":{"email":"same@example.org"},"at":"2026-11-28T09:00:00Z"}"#;
        states.insert(
            "Person".to_string(),
            super::super::replay(std::io::Cursor::new(person_log), "Person", &schema, None)
                .unwrap(),
        );

        let child_write = event_for(
            "Customer",
            "c-1",
            RecordOperation::Put {
                attrs: BTreeMap::from([(
                    "email".to_string(),
                    Value::String("same@example.org".to_string()),
                )]),
            },
        );
        let error = validate_event(&schema, &child_write, &states).unwrap_err();
        assert!(error.message.contains("unique attribute 'email'"));
        assert!(error.message.contains("'Person' and its subclasses"));
    }

    #[test]
    fn a_child_unique_override_uses_its_own_type_and_scope() {
        let schema = shadowed_unique_schema();
        let mut states = empty_states(&schema);
        states.insert(
            "Person".to_string(),
            super::super::replay(
                std::io::Cursor::new(
                    r#"{"op":"put","class":"Person","id":"p-1","attrs":{"key":"same"},"at":"2026-11-28T09:00:00Z"}"#,
                ),
                "Person",
                &schema,
                None,
            )
            .unwrap(),
        );
        states.insert(
            "NumericCustomer".to_string(),
            super::super::replay(
                std::io::Cursor::new(
                    r#"{"op":"put","class":"NumericCustomer","id":"n-1","attrs":{"key":1},"at":"2026-11-28T09:00:00Z"}"#,
                ),
                "NumericCustomer",
                &schema,
                None,
            )
            .unwrap(),
        );

        let valid_distinct = event_for(
            "NumericCustomer",
            "n-2",
            RecordOperation::Put {
                attrs: BTreeMap::from([("key".to_string(), serde_json::json!(2))]),
            },
        );
        assert!(validate_event(&schema, &valid_distinct, &states).is_ok());

        let shadowed_parent_constraint = event_for(
            "Customer",
            "c-1",
            RecordOperation::Put {
                attrs: BTreeMap::from([("key".to_string(), Value::String("same".to_string()))]),
            },
        );
        assert!(validate_event(&schema, &shadowed_parent_constraint, &states).is_ok());

        let duplicate = event_for(
            "NumericCustomer",
            "n-3",
            RecordOperation::Put {
                attrs: BTreeMap::from([("key".to_string(), serde_json::json!(1))]),
            },
        );
        assert!(validate_event(&schema, &duplicate, &states)
            .unwrap_err()
            .message
            .contains("unique attribute 'key'"));
    }

    #[test]
    fn known_subclass_targets_are_allowed_but_wrong_or_deleted_targets_are_refused() {
        let schema = inheritance_schema();
        let mut states = empty_states(&schema);
        states.insert(
            "Dog".to_string(),
            super::super::replay(
                std::io::Cursor::new(concat!(
                    r#"{"op":"put","class":"Dog","id":"d-1","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"Dog","id":"d-deleted","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"delete","class":"Dog","id":"d-deleted","at":"2026-11-28T09:01:00Z"}"#
                )),
                "Dog",
                &schema,
                None,
            )
            .unwrap(),
        );
        states.insert(
            "Cat".to_string(),
            super::super::replay(
                std::io::Cursor::new(concat!(
                    r#"{"op":"put","class":"Cat","id":"d-1","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"delete","class":"Cat","id":"d-1","at":"2026-11-28T09:01:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"Cat","id":"d-deleted","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"delete","class":"Cat","id":"d-deleted","at":"2026-11-28T09:01:00Z"}"#
                )),
                "Cat",
                &schema,
                None,
            )
            .unwrap(),
        );
        states.insert(
            "Product".to_string(),
            super::super::replay(
                std::io::Cursor::new(concat!(
                    r#"{"op":"put","class":"Product","id":"p-1","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"Product","id":"p-deleted","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"delete","class":"Product","id":"p-deleted","at":"2026-11-28T09:01:00Z"}"#
                )),
                "Product",
                &schema,
                None,
            )
            .unwrap(),
        );
        states.insert(
            "Person".to_string(),
            super::super::replay(
                std::io::Cursor::new(concat!(
                    r#"{"op":"put","class":"Person","id":"p-deleted","attrs":{"email":"old@example.org"},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"delete","class":"Person","id":"p-deleted","at":"2026-11-28T09:01:00Z"}"#
                )),
                "Person",
                &schema,
                None,
            )
            .unwrap(),
        );

        let link = |target: &str| {
            event_for(
                "Holder",
                "h-1",
                RecordOperation::Link {
                    relation: "pet".to_string(),
                    to: target.to_string(),
                },
            )
        };
        assert!(validate_event(&schema, &link("d-1"), &states).is_ok());
        assert!(validate_event(&schema, &link("missing"), &states).is_ok());
        assert!(validate_event(&schema, &link("p-deleted"), &states).is_ok());
        assert!(validate_event(&schema, &link("p-1"), &states)
            .unwrap_err()
            .message
            .contains("id exists as 'Product'"));
        assert!(validate_event(&schema, &link("d-deleted"), &states)
            .unwrap_err()
            .message
            .contains("points to deleted target 'd-deleted' in class(es) Cat, Dog"));
    }
}
