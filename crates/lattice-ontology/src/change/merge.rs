//! Merging a duplicate record into the one that is kept, as ordinary record operations.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{fail, text_error, ChangeError};
use crate::query;
use crate::records::{
    resolve_target, Record, RecordOperation, Replay, TargetResolution, MERGE_SOURCE,
};
use crate::schema::Schema;

/// One operation of a merge. Only the delete names a source, which records where the duplicate went.
pub(super) struct Step {
    pub(super) class: String,
    pub(super) id: String,
    pub(super) op: RecordOperation,
    pub(super) source: Option<String>,
}

/// The operations that move everything from `other` to `keep`. The kept record's values win, and
/// `notes` says what is dropped.
pub(super) fn steps(
    schema: &Schema,
    records: &BTreeMap<String, Replay>,
    class: &str,
    keep: &str,
    other: &str,
    notes: &mut Vec<String>,
) -> Result<Vec<Step>, ChangeError> {
    let info = query::class(schema, class).map_err(text_error)?;
    if keep == other {
        return fail("a record cannot be merged with itself");
    }
    let live = |id: &str| -> Result<&Record, ChangeError> {
        records
            .get(class)
            .and_then(|state| state.records.get(id))
            .filter(|record| !record.deleted)
            .ok_or_else(|| ChangeError(format!("there is no {class} record with id '{id}'")))
    };
    let (kept, duplicate) = (live(keep)?, live(other)?);
    let step = |class: &str, id: &str, op| Step {
        class: class.to_string(),
        id: id.to_string(),
        op,
        source: None,
    };
    let link = |relation: &str, to: &str| RecordOperation::Link {
        relation: relation.to_string(),
        to: to.to_string(),
    };
    let unlink = |relation: &str, to: &str| RecordOperation::Unlink {
        relation: relation.to_string(),
        to: to.to_string(),
    };
    // Whether the link `to`, on a relation that targets `target`, means a record of this class.
    let means_this_class = |target: &str, to: &str| {
        matches!(resolve_target(schema, records, target, to),
            TargetResolution::Live { class: found } if found == class)
    };

    let mut attrs = BTreeMap::new();
    for (name, theirs) in duplicate.attrs.iter() {
        let Some(attribute) = info.attributes.iter().find(|a| a.name == name) else {
            notes.push(format!(
                "'{name}' of '{other}' is dropped: the class no longer has it"
            ));
            continue;
        };
        match kept.attrs.get(name) {
            None => {
                attrs.insert(name.to_string(), theirs.clone());
            }
            Some(Value::Array(ours)) if attribute.many => {
                let mut all = ours.clone();
                for item in theirs.as_array().into_iter().flatten() {
                    if !all.contains(item) {
                        all.push(item.clone());
                    }
                }
                if all.len() > ours.len() {
                    attrs.insert(name.to_string(), Value::Array(all));
                }
            }
            Some(ours) if ours != theirs => notes.push(format!(
                "{name} {theirs} of '{other}' is dropped: '{keep}' keeps {ours}"
            )),
            Some(_) => {}
        }
    }

    let mut unlinks = Vec::new();
    let mut links = Vec::new();
    for relation in &info.relations {
        let mut ours: BTreeSet<&str> = kept
            .relations
            .get(&relation.name)
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        // A link between the two would become a link from the kept record to itself.
        if ours.contains(other) && means_this_class(&relation.target, other) {
            ours.remove(other);
            unlinks.push(step(class, keep, unlink(&relation.name, other)));
            notes.push(format!(
                "the {} link from '{keep}' to '{other}' is dropped",
                relation.name
            ));
        }
        for to in duplicate
            .relations
            .get(&relation.name)
            .into_iter()
            .flatten()
        {
            if ours.contains(to.as_str()) {
                continue;
            }
            let between =
                (to == keep || to == other) && means_this_class(&relation.target, to.as_str());
            let deleted = matches!(
                resolve_target(schema, records, &relation.target, to),
                TargetResolution::Deleted { .. }
            );
            if between || deleted || (!relation.many && !ours.is_empty()) {
                notes.push(format!(
                    "the {} link from '{other}' to '{to}' is dropped",
                    relation.name
                ));
                continue;
            }
            ours.insert(to);
            links.push(step(class, keep, link(&relation.name, to)));
        }
    }

    let mut steps = unlinks;
    steps.push(Step {
        source: Some(format!("{MERGE_SOURCE}{keep}")),
        ..step(class, other, RecordOperation::Delete)
    });
    // After the delete, so that a unique value of the duplicate is free to take.
    if !attrs.is_empty() {
        steps.push(step(class, keep, RecordOperation::Put { attrs }));
    }
    steps.append(&mut links);

    // Every other record that links to the duplicate links to the kept record instead.
    let mut moved = 0;
    for (source_class, state) in records {
        let Ok(source_info) = query::class(schema, source_class) else {
            continue;
        };
        for record in state.live_records() {
            if source_class == class && (record.id == keep || record.id == other) {
                continue;
            }
            for relation in &source_info.relations {
                let Some(targets) = record.relations.get(&relation.name) else {
                    continue;
                };
                if !targets.contains(other) || !means_this_class(&relation.target, other) {
                    continue;
                }
                moved += 1;
                if relation.many {
                    let op = unlink(&relation.name, other);
                    steps.push(step(source_class, &record.id, op));
                    if targets.contains(keep) {
                        continue;
                    }
                }
                // A link on a relation that holds one target replaces the old one.
                let op = link(&relation.name, keep);
                steps.push(step(source_class, &record.id, op));
            }
        }
    }
    notes.push(format!("{moved} link(s) move from '{other}' to '{keep}'"));
    Ok(steps)
}
