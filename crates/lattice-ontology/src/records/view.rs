//! One record with the records that link to it, for `lattice show-record`.

use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;

use super::query::{query_records, QueryOptions, QueryRecord};
use super::validation::class_is_or_subclass;
use super::RecordError;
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
    let options = QueryOptions {
        filters: Vec::new(),
        follow: Vec::new(),
        as_of,
    };
    let Some(record) = query_records(project_dir, schema, class, &options)?
        .into_iter()
        .find(|record| record.id == id && record.class == class)
    else {
        return Ok(None);
    };

    let mut linked_from = BTreeSet::new();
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
        if relations.is_empty() {
            continue;
        }
        for linking in query_records(project_dir, schema, &source.name.value, &options)? {
            for relation in &relations {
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
    Ok(Some(RecordView {
        record,
        linked_from: linked_from.into_iter().collect(),
    }))
}
