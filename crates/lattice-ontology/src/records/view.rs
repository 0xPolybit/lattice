//! One record with the records that link to it, for `lattice show-record`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;

use super::query::{query_record, QueryRecord};
use super::validation::class_is_or_subclass;
use super::{load_snapshot, parse_timestamp, RecordError, RecordIndex};
use crate::schema::Schema;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct IncomingLink {
    pub class: String,
    pub id: String,
    pub relation: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecordView {
    pub record: QueryRecord,
    /// The records whose relations point at this one, by class, id, and relation name.
    pub linked_from: Vec<IncomingLink>,
}

/// The record `id` of `class` as of `as_of`, or `None` when it does not exist then. Records that
/// link to it are found by reading every class that declares a relation to it or to an ancestor.
pub(crate) fn show_record(
    project_dir: &Path,
    schema: &Schema,
    class: &str,
    id: &str,
    as_of: Option<String>,
) -> Result<Option<RecordView>, RecordError> {
    crate::query::class(schema, class).map_err(|error| RecordError::at(0, error.to_string()))?;
    let as_of = as_of
        .as_deref()
        .map(|value| {
            parse_timestamp(value).map_err(|_| {
                RecordError::at(
                    0,
                    format!(
                        "invalid --as-of timestamp '{value}'; expected RFC 3339, e.g. 2026-11-15T00:00:00Z"
                    ),
                )
            })
        })
        .transpose()?;

    let mut sources = Vec::new();
    for source in &schema.classes {
        let relations: Vec<&str> = source
            .relations
            .iter()
            .filter(|relation| {
                relation
                    .to
                    .as_ref()
                    .is_some_and(|to| class_is_or_subclass(schema, class, &to.value))
            })
            .map(|relation| relation.name.value.as_str())
            .collect();
        if !relations.is_empty() {
            sources.push((source.name.value.as_str(), relations));
        }
    }

    if as_of.is_none() && sources.is_empty() {
        if let Some((index, _lock)) = RecordIndex::load_if_current(project_dir, schema)? {
            let Some(class_index) = index.class_index(class) else {
                return Ok(None);
            };
            let Some(record_index) = index.find_record(class_index, id) else {
                return Ok(None);
            };
            let mut readers = BTreeMap::new();
            let record = index.load_record(project_dir, schema, record_index, &mut readers)?;
            if record.deleted {
                return Ok(None);
            }
            return Ok(Some(RecordView {
                record: query_record(&record, BTreeMap::new()),
                linked_from: Vec::new(),
            }));
        }
    }

    let snapshot = load_snapshot(project_dir, schema, as_of)?;
    let Some(state) = snapshot.get(class) else {
        return Ok(None);
    };
    let Some(record) = state.records.get(id).filter(|record| !record.deleted) else {
        return Ok(None);
    };

    let mut linked_from = BTreeSet::new();
    for (source, relations) in &sources {
        for candidate in &schema.classes {
            if !class_is_or_subclass(schema, &candidate.name.value, source) {
                continue;
            }
            let Some(state) = snapshot.get(&candidate.name.value) else {
                continue;
            };
            for linking in state.live_records() {
                for relation in relations {
                    let targets_this = linking
                        .relations
                        .get(*relation)
                        .is_some_and(|targets| targets.iter().any(|target| target == id));
                    if targets_this {
                        linked_from.insert(IncomingLink {
                            class: linking.class.clone(),
                            id: linking.id.clone(),
                            relation: relation.to_string(),
                        });
                    }
                }
            }
        }
    }
    Ok(Some(RecordView {
        record: query_record(record, BTreeMap::new()),
        linked_from: linked_from.into_iter().collect(),
    }))
}
