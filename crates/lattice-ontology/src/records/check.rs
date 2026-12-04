//! Whole-project validation for loaded record state.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::validation::{
    resolve_target, typed_compare, validate_attribute_value, TargetResolution,
};
use super::{Record, RecordEvent, RecordOperation, Replay};
use crate::query::{self, AttributeInfo, RelationInfo};
use crate::schema::Schema;

#[derive(Debug, Default)]
pub(crate) struct DataCheck {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

pub(crate) fn check_data(schema: &Schema, records: &BTreeMap<String, Replay>) -> DataCheck {
    let mut report = DataCheck::default();
    for class_def in &schema.classes {
        let class_name = &class_def.name.value;
        let Some(class_state) = records.get(class_name) else {
            continue;
        };
        let Ok(class_info) = query::class(schema, class_name) else {
            continue;
        };
        let log_name =
            super::class_log_name(class_name).unwrap_or_else(|_| format!("{class_name}.jsonl"));
        for warning in &class_state.warnings {
            report.warnings.push(format!(
                "data/{log_name}: line {}: {}",
                warning.line, warning.message
            ));
        }

        let mut attributes = BTreeMap::<String, AttributeInfo>::new();
        for attribute in class_info.attributes {
            attributes
                .entry(attribute.name.clone())
                .or_insert(attribute);
        }
        let mut relations = BTreeMap::<String, RelationInfo>::new();
        for relation in class_info.relations {
            relations.entry(relation.name.clone()).or_insert(relation);
        }

        for record in class_state.live_records() {
            if class_info.is_abstract {
                report.errors.push(record_error(
                    record,
                    record.updated_line,
                    &format!("belongs to abstract class '{class_name}'"),
                ));
            }
            check_record_attributes(schema, record, &attributes, &mut report.errors);
            check_record_relations(schema, record, &relations, records, &mut report.errors);
        }
    }
    check_unique_attributes(schema, records, &mut report.errors);
    report
}

fn check_record_attributes(
    schema: &Schema,
    record: &Record,
    attributes: &BTreeMap<String, AttributeInfo>,
    errors: &mut Vec<String>,
) {
    for (name, value) in &record.attrs {
        let Some(attribute) = attributes.get(name) else {
            errors.push(record_error(
                record,
                record
                    .attribute_lines
                    .get(name)
                    .copied()
                    .unwrap_or(record.updated_line),
                &format!("has unknown attribute '{name}'"),
            ));
            continue;
        };
        let event = validation_event(record);
        if let Err(error) = validate_attribute_value(schema, &event, attribute, value) {
            errors.push(format!(
                "{}: {}",
                record_log_location(
                    record,
                    record
                        .attribute_lines
                        .get(name)
                        .copied()
                        .unwrap_or(record.updated_line)
                ),
                error.message
            ));
        }
    }
    for attribute in attributes.values().filter(|attribute| attribute.required) {
        let missing = record
            .attrs
            .get(&attribute.name)
            .is_none_or(|value| value.as_array().is_some_and(Vec::is_empty));
        if missing {
            errors.push(record_error(
                record,
                record.updated_line,
                &format!("is missing required attribute '{}'", attribute.name),
            ));
        }
    }
}

fn check_record_relations(
    schema: &Schema,
    record: &Record,
    relations: &BTreeMap<String, RelationInfo>,
    records: &BTreeMap<String, Replay>,
    errors: &mut Vec<String>,
) {
    for name in record.relations.keys() {
        if !relations.contains_key(name) {
            errors.push(record_error(
                record,
                record
                    .relation_lines
                    .get(name)
                    .copied()
                    .unwrap_or(record.updated_line),
                &format!("has unknown relation '{name}'"),
            ));
        }
    }
    for relation in relations.values() {
        let targets = record.relations.get(&relation.name);
        let targets = targets.into_iter().flat_map(|targets| targets.iter());
        let target_ids: Vec<&String> = targets.collect();
        if relation.required && target_ids.is_empty() {
            errors.push(record_error(
                record,
                record.updated_line,
                &format!("is missing required relation '{}'", relation.name),
            ));
        }
        for target_id in target_ids {
            let line = record
                .relation_target_lines
                .get(&(relation.name.clone(), target_id.clone()))
                .copied()
                .or_else(|| record.relation_lines.get(&relation.name).copied())
                .unwrap_or(record.updated_line);
            match resolve_target(schema, records, &relation.target, target_id) {
                TargetResolution::Missing => errors.push(record_error(
                    record,
                    line,
                    &format!(
                        "relation '{}' points to missing '{}:{}'",
                        relation.name, relation.target, target_id
                    ),
                )),
                TargetResolution::Deleted { classes } => errors.push(record_error(
                    record,
                    line,
                    &format!(
                        "relation '{}' points to deleted target '{}' in class(es) {}",
                        relation.name,
                        target_id,
                        classes.join(", ")
                    ),
                )),
                TargetResolution::WrongClass { actual } => errors.push(record_error(
                    record,
                    line,
                    &format!(
                        "relation '{}' expects '{}:{}', but the id exists as '{}'",
                        relation.name,
                        relation.target,
                        target_id,
                        actual.join("/")
                    ),
                )),
                TargetResolution::Ambiguous { classes } => errors.push(record_error(
                    record,
                    line,
                    &format!(
                        "relation '{}' target id '{}' is ambiguous across classes {}",
                        relation.name,
                        target_id,
                        classes.join(", ")
                    ),
                )),
                TargetResolution::Live { .. } => {}
            }
        }
    }
}

fn check_unique_attributes(
    schema: &Schema,
    records: &BTreeMap<String, Replay>,
    errors: &mut Vec<String>,
) {
    let mut checked = BTreeSet::new();
    for class_def in &schema.classes {
        let class_name = &class_def.name.value;
        let Ok(class_info) = query::class(schema, class_name) else {
            continue;
        };
        for attribute in class_info
            .attributes
            .iter()
            .filter(|attribute| attribute.unique)
        {
            if !checked.insert((attribute.owner.clone(), attribute.name.clone())) {
                continue;
            }
            let mut values: Vec<(&Record, &Value)> = records
                .iter()
                .filter(|(candidate, _)| {
                    super::validation::class_is_or_subclass(schema, candidate, &attribute.owner)
                })
                .filter_map(|(candidate, state)| {
                    let effective = query::class(schema, candidate).ok()?;
                    effective
                        .attributes
                        .iter()
                        .find(|item| item.name == attribute.name)
                        .is_some_and(|item| item.owner == attribute.owner)
                        .then_some(state)
                })
                .flat_map(|state| state.live_records())
                .filter_map(|record| {
                    let value = record.attrs.get(&attribute.name)?;
                    validate_attribute_value(schema, &validation_event(record), attribute, value)
                        .is_ok()
                        .then_some((record, value))
                })
                .collect();
            values.sort_by(|(_, left), (_, right)| typed_compare(left, right, &attribute.ty));
            for pair in values.windows(2) {
                if typed_compare(pair[0].1, pair[1].1, &attribute.ty) == Ordering::Equal {
                    let left_line = pair[0]
                        .0
                        .attribute_lines
                        .get(&attribute.name)
                        .copied()
                        .unwrap_or(pair[0].0.updated_line);
                    let right_line = pair[1]
                        .0
                        .attribute_lines
                        .get(&attribute.name)
                        .copied()
                        .unwrap_or(pair[1].0.updated_line);
                    errors.push(format!(
                        "{} and {} share unique attribute '{}' declared on class '{}'",
                        record_location(pair[0].0, left_line),
                        record_location(pair[1].0, right_line),
                        attribute.name,
                        attribute.owner
                    ));
                }
            }
        }
    }
}

fn record_location(record: &Record, line: usize) -> String {
    format!(
        "{}: record '{}:{}'",
        record_log_location(record, line),
        record.class,
        record.id
    )
}

fn record_log_location(record: &Record, line: usize) -> String {
    let log_name =
        super::class_log_name(&record.class).unwrap_or_else(|_| format!("{}.jsonl", record.class));
    format!("data/{log_name}: line {line}")
}

fn record_error(record: &Record, line: usize, message: &str) -> String {
    format!("{} {message}", record_location(record, line))
}

fn validation_event(record: &Record) -> RecordEvent {
    RecordEvent {
        op: RecordOperation::Put {
            attrs: BTreeMap::new(),
        },
        class: record.class.clone(),
        id: record.id.clone(),
        at: record.updated_at,
        source: record.source.clone(),
        valid_from: record.valid_from.clone(),
        valid_to: record.valid_to.clone(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn shop_schema() -> Schema {
        let text = include_str!("../../../../examples/shop/ontology.yaml");
        let (schema, report) = crate::report::load_text(text);
        assert!(!report.has_errors(), "{}", crate::report::summary(&report));
        schema.unwrap()
    }

    fn inheritance_schema() -> Schema {
        let text = r#"
name: inheritance-test
version: 0.1.0
classes:
  Animal:
    abstract: true
  Mammal:
    is_a: Animal
  Dog:
    is_a: Mammal
  Cat:
    is_a: Animal
  Person:
    attributes:
      email: {type: string, unique: true}
  Customer:
    is_a: Person
  Employee:
    is_a: Person
  Holder:
    relations:
      pets: {to: Animal, many: true}
  Product: {}
"#;
        let (schema, report) = crate::report::load_text(text);
        assert!(!report.has_errors(), "{}", crate::report::summary(&report));
        schema.unwrap()
    }

    fn shadowed_unique_schema() -> Schema {
        let text = r#"
name: shadowed-unique-test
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
  Employee:
    is_a: Person
"#;
        let (schema, report) = crate::report::load_text(text);
        assert!(!report.has_errors(), "{}", crate::report::summary(&report));
        schema.unwrap()
    }

    fn replay_text(schema: &Schema, class: &str, text: &str) -> Replay {
        super::super::replay(Cursor::new(text), class, schema, None).unwrap()
    }

    #[test]
    fn reports_required_members_duplicate_unique_values_and_dangling_targets() {
        let schema = shop_schema();
        let empty = Replay {
            records: BTreeMap::new(),
            warnings: Vec::new(),
        };
        let mut records = BTreeMap::from([
            ("Customer".to_string(), empty.clone()),
            ("Product".to_string(), empty.clone()),
            ("Order".to_string(), empty),
        ]);
        records.insert(
            "Customer".to_string(),
            super::super::replay(
                Cursor::new(concat!(
                    r#"{"op":"put","class":"Customer","id":"c-1","attrs":{"name":"Ada","email":"ada@example.org"},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"Customer","id":"c-2","attrs":{"name":"Ada 2","email":"ada@example.org"},"at":"2026-11-28T09:01:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"Customer","id":"c-deleted","attrs":{"name":"Deleted","email":"deleted@example.org"},"at":"2026-11-28T09:02:00Z"}"#,
                    "\n",
                    r#"{"op":"delete","class":"Customer","id":"c-deleted","at":"2026-11-28T09:03:00Z"}"#,
                    "\n",
                    r#"{"op":"delete","class":"Customer","id":"ghost","at":"2026-11-28T09:04:00Z"}"#,
                )),
                "Customer",
                &schema,
                None,
            )
            .unwrap(),
        );
        records.insert(
            "Order".to_string(),
            super::super::replay(
                Cursor::new(concat!(
                    r#"{"op":"put","class":"Order","id":"o-1","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"link","class":"Order","id":"o-1","relation":"customer","to":"c-deleted","at":"2026-11-28T09:01:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"Order","id":"o-2","attrs":{"unknown":"value"},"at":"2026-11-28T09:02:00Z"}"#,
                    "\n",
                    r#"{"op":"link","class":"Order","id":"o-2","relation":"customer","to":"missing","at":"2026-11-28T09:03:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"Order","id":"o-3","attrs":{},"at":"2026-11-28T09:04:00Z"}"#,
                    "\n",
                    r#"{"op":"link","class":"Order","id":"o-3","relation":"customer","to":"ghost","at":"2026-11-28T09:05:00Z"}"#,
                )),
                "Order",
                &schema,
                None,
            )
            .unwrap(),
        );

        let report = check_data(&schema, &records);
        assert!(report
            .errors
            .iter()
            .any(|error| error.contains("unique attribute 'email'")));
        assert!(report
            .errors
            .iter()
            .any(|error| error.contains("missing required attribute 'placed_at'")));
        assert!(report
            .errors
            .iter()
            .any(|error| error.contains("missing required attribute 'status'")));
        assert!(report
            .errors
            .iter()
            .any(|error| error.contains("has unknown attribute 'unknown'")));
        assert!(report
            .errors
            .iter()
            .any(|error| error.contains("points to missing 'Customer:missing'")));
        assert!(report
            .errors
            .iter()
            .any(|error| error
                .contains("points to deleted target 'c-deleted' in class(es) Customer")));
        assert!(report
            .errors
            .iter()
            .any(|error| error.contains("points to missing 'Customer:ghost'")));
        assert!(!report
            .errors
            .iter()
            .any(|error| error.contains("points to deleted target 'ghost' in class(es) Customer")));
    }

    #[test]
    fn relation_targets_accept_subclasses_and_report_wrong_missing_or_ambiguous_ids() {
        let schema = inheritance_schema();
        let mut records = schema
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
            .collect::<BTreeMap<_, _>>();
        records.insert(
            "Dog".to_string(),
            replay_text(
                &schema,
                "Dog",
                r#"{"op":"put","class":"Dog","id":"dog-1","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
            ),
        );
        records.insert(
            "Mammal".to_string(),
            replay_text(
                &schema,
                "Mammal",
                r#"{"op":"put","class":"Mammal","id":"mammal-1","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
            ),
        );
        records.insert(
            "Cat".to_string(),
            replay_text(
                &schema,
                "Cat",
                concat!(
                    r#"{"op":"put","class":"Cat","id":"shared","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"Cat","id":"dog-1","attrs":{},"at":"2026-11-28T09:01:00Z"}"#,
                    "\n",
                    r#"{"op":"delete","class":"Cat","id":"dog-1","at":"2026-11-28T09:02:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"Cat","id":"deleted-both","attrs":{},"at":"2026-11-28T09:03:00Z"}"#,
                    "\n",
                    r#"{"op":"delete","class":"Cat","id":"deleted-both","at":"2026-11-28T09:04:00Z"}"#
                ),
            ),
        );
        records.insert(
            "Dog".to_string(),
            replay_text(
                &schema,
                "Dog",
                concat!(
                    r#"{"op":"put","class":"Dog","id":"dog-1","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"Dog","id":"shared","attrs":{},"at":"2026-11-28T09:01:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"Dog","id":"deleted-both","attrs":{},"at":"2026-11-28T09:02:00Z"}"#,
                    "\n",
                    r#"{"op":"delete","class":"Dog","id":"deleted-both","at":"2026-11-28T09:03:00Z"}"#,
                ),
            ),
        );
        records.insert(
            "Product".to_string(),
            replay_text(
                &schema,
                "Product",
                concat!(
                    r#"{"op":"put","class":"Product","id":"wrong","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"Product","id":"wrong-deleted","attrs":{},"at":"2026-11-28T09:01:00Z"}"#,
                    "\n",
                    r#"{"op":"delete","class":"Product","id":"wrong-deleted","at":"2026-11-28T09:02:00Z"}"#
                ),
            ),
        );
        records.insert(
            "Holder".to_string(),
            replay_text(
                &schema,
                "Holder",
                concat!(
                    r#"{"op":"put","class":"Holder","id":"h-1","attrs":{},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"link","class":"Holder","id":"h-1","relation":"pets","to":"dog-1","at":"2026-11-28T09:01:00Z"}"#,
                    "\n",
                    r#"{"op":"link","class":"Holder","id":"h-1","relation":"pets","to":"mammal-1","at":"2026-11-28T09:02:00Z"}"#,
                    "\n",
                    r#"{"op":"link","class":"Holder","id":"h-1","relation":"pets","to":"shared","at":"2026-11-28T09:03:00Z"}"#,
                    "\n",
                    r#"{"op":"link","class":"Holder","id":"h-1","relation":"pets","to":"wrong","at":"2026-11-28T09:04:00Z"}"#,
                    "\n",
                    r#"{"op":"link","class":"Holder","id":"h-1","relation":"pets","to":"missing","at":"2026-11-28T09:05:00Z"}"#,
                    "\n",
                    r#"{"op":"link","class":"Holder","id":"h-1","relation":"pets","to":"deleted-both","at":"2026-11-28T09:06:00Z"}"#,
                    "\n",
                    r#"{"op":"link","class":"Holder","id":"h-1","relation":"pets","to":"wrong-deleted","at":"2026-11-28T09:07:00Z"}"#,
                ),
            ),
        );

        let report = check_data(&schema, &records);
        assert!(!report
            .errors
            .iter()
            .any(|error| error.contains("dog-1") || error.contains("mammal-1")));
        assert!(report.errors.iter().any(|error| {
            error.contains("data/holder.jsonl: line 4")
                && error.contains("ambiguous across classes Cat, Dog")
        }));
        assert!(report.errors.iter().any(|error| {
            error.contains("data/holder.jsonl: line 5")
                && error.contains("expects 'Animal:wrong', but the id exists as 'Product'")
        }));
        assert!(report.errors.iter().any(|error| {
            error.contains("data/holder.jsonl: line 6")
                && error.contains("points to missing 'Animal:missing'")
        }));
        assert!(report.errors.iter().any(|error| {
            error.contains("data/holder.jsonl: line 7")
                && error.contains("points to deleted target 'deleted-both' in class(es) Cat, Dog")
        }));
        assert!(report.errors.iter().any(|error| {
            error.contains("data/holder.jsonl: line 8")
                && error.contains("points to missing 'Animal:wrong-deleted'")
        }));
    }

    #[test]
    fn inherited_unique_values_are_checked_across_subclasses() {
        let schema = inheritance_schema();
        let mut records = BTreeMap::from_iter(schema.classes.iter().map(|class| {
            (
                class.name.value.clone(),
                Replay {
                    records: BTreeMap::new(),
                    warnings: Vec::new(),
                },
            )
        }));
        records.insert(
            "Person".to_string(),
            replay_text(
                &schema,
                "Person",
                r#"{"op":"put","class":"Person","id":"p-1","attrs":{"email":"same@example.org"},"at":"2026-11-28T09:00:00Z"}"#,
            ),
        );
        records.insert(
            "Customer".to_string(),
            replay_text(
                &schema,
                "Customer",
                r#"{"op":"put","class":"Customer","id":"c-1","attrs":{"email":"same@example.org"},"at":"2026-11-28T09:00:00Z"}"#,
            ),
        );
        records.insert(
            "Employee".to_string(),
            replay_text(
                &schema,
                "Employee",
                r#"{"op":"put","class":"Employee","id":"e-1","attrs":{"email":"same@example.org"},"at":"2026-11-28T09:00:00Z"}"#,
            ),
        );

        let report = check_data(&schema, &records);
        assert_eq!(
            report
                .errors
                .iter()
                .filter(|error| error.contains("share unique attribute 'email'"))
                .count(),
            2
        );
        assert!(report.errors.iter().any(|error| {
            error.contains("data/person.jsonl: line 1")
                && error.contains("data/employee.jsonl: line 1")
                && error.contains("declared on class 'Person'")
        }));
    }

    #[test]
    fn a_child_override_shadows_the_parent_unique_declaration_and_type() {
        let schema = shadowed_unique_schema();
        let mut records = BTreeMap::from_iter(schema.classes.iter().map(|class| {
            (
                class.name.value.clone(),
                Replay {
                    records: BTreeMap::new(),
                    warnings: Vec::new(),
                },
            )
        }));
        records.insert(
            "Person".to_string(),
            replay_text(
                &schema,
                "Person",
                r#"{"op":"put","class":"Person","id":"p-1","attrs":{"key":"same"},"at":"2026-11-28T09:00:00Z"}"#,
            ),
        );
        records.insert(
            "Customer".to_string(),
            replay_text(
                &schema,
                "Customer",
                r#"{"op":"put","class":"Customer","id":"c-1","attrs":{"key":"same"},"at":"2026-11-28T09:00:00Z"}"#,
            ),
        );
        records.insert(
            "NumericCustomer".to_string(),
            replay_text(
                &schema,
                "NumericCustomer",
                concat!(
                    r#"{"op":"put","class":"NumericCustomer","id":"n-1","attrs":{"key":1},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"NumericCustomer","id":"n-2","attrs":{"key":2},"at":"2026-11-28T09:01:00Z"}"#,
                ),
            ),
        );
        records.insert(
            "Employee".to_string(),
            replay_text(
                &schema,
                "Employee",
                r#"{"op":"put","class":"Employee","id":"e-1","attrs":{"key":"same"},"at":"2026-11-28T09:00:00Z"}"#,
            ),
        );

        let report = check_data(&schema, &records);
        let unique_errors: Vec<_> = report
            .errors
            .iter()
            .filter(|error| error.contains("share unique attribute 'key'"))
            .collect();
        assert_eq!(unique_errors.len(), 1, "{:?}", report.errors);
        assert!(unique_errors[0].contains("data/employee.jsonl"));
        assert!(unique_errors[0].contains("data/person.jsonl"));
    }

    #[test]
    fn invalid_attribute_types_are_reported_once_and_do_not_create_unique_errors() {
        let schema = shop_schema();
        let empty = Replay {
            records: BTreeMap::new(),
            warnings: Vec::new(),
        };
        let mut records = BTreeMap::from([
            ("Customer".to_string(), empty),
            (
                "Product".to_string(),
                Replay {
                    records: BTreeMap::new(),
                    warnings: Vec::new(),
                },
            ),
            (
                "Order".to_string(),
                Replay {
                    records: BTreeMap::new(),
                    warnings: Vec::new(),
                },
            ),
        ]);
        records.insert(
            "Customer".to_string(),
            replay_text(
                &schema,
                "Customer",
                concat!(
                    r#"{"op":"put","class":"Customer","id":"c-1","attrs":{"name":"One","email":123},"at":"2026-11-28T09:00:00Z"}"#,
                    "\n",
                    r#"{"op":"put","class":"Customer","id":"c-2","attrs":{"name":"Two","email":456},"at":"2026-11-28T09:01:00Z"}"#,
                ),
            ),
        );

        let report = check_data(&schema, &records);
        let type_errors: Vec<_> = report
            .errors
            .iter()
            .filter(|error| error.contains("attribute 'email' must be a string"))
            .collect();
        assert_eq!(type_errors.len(), 2, "{:?}", report.errors);
        assert!(type_errors
            .iter()
            .all(|error| error.starts_with("data/customer.jsonl: line ")));
        assert!(type_errors
            .iter()
            .all(|error| error.matches("record 'Customer:").count() == 1));
        assert!(!report
            .errors
            .iter()
            .any(|error| error.contains("share unique attribute 'email'")));
    }
}
