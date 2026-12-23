//! Records that are probably the same thing: their text matches once case, spacing, and
//! punctuation are ignored. Finding them changes nothing; a person decides what to merge.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

use super::{class_is_or_subclass, Replay};
use crate::query;
use crate::schema::Schema;

/// Two or more records of one class that share a value.
#[derive(Debug, Serialize)]
pub(crate) struct Duplicate {
    pub(crate) class: String,
    pub(crate) attribute: String,
    /// The value as the first of the records writes it.
    pub(crate) value: String,
    pub(crate) ids: Vec<String>,
}

/// The duplicates in `class` and in each of its subclasses. Records of different classes are not
/// compared, because they cannot be merged. Without `by`, the unique text attributes are compared.
pub(crate) fn find_duplicates(
    schema: &Schema,
    records: &BTreeMap<String, Replay>,
    class: &str,
    by: &[String],
) -> Result<Vec<Duplicate>, String> {
    let info = query::class(schema, class).map_err(|error| error.to_string())?;
    let attributes: BTreeSet<&str> = if by.is_empty() {
        info.attributes
            .iter()
            .filter(|attribute| attribute.unique && attribute.ty == "string")
            .map(|attribute| attribute.name.as_str())
            .collect()
    } else {
        by.iter().map(String::as_str).collect()
    };
    if attributes.is_empty() {
        return Err(format!(
            "class '{class}' has no unique text attribute; name one with --by"
        ));
    }
    if let Some(unknown) = attributes
        .iter()
        .find(|name| !info.attributes.iter().any(|a| a.name == **name))
    {
        return Err(format!("unknown attribute '{unknown}' on class '{class}'"));
    }

    let mut found = Vec::new();
    for (class_name, state) in records {
        if !class_is_or_subclass(schema, class_name, class) {
            continue;
        }
        let Ok(info) = query::class(schema, class_name) else {
            continue;
        };
        for &name in &attributes {
            // Only text is loosened: dropping punctuation would make 1.5 equal to 15.
            let text = info
                .attributes
                .iter()
                .any(|a| a.name == name && a.ty == "string");
            let mut groups: BTreeMap<String, (String, BTreeSet<&str>)> = BTreeMap::new();
            for record in state.live_records() {
                let Some(value) = record.attrs.get(name) else {
                    continue;
                };
                let items = value
                    .as_array()
                    .map_or_else(|| vec![value], |items| items.iter().collect());
                for item in items {
                    let shown = match item {
                        Value::String(text) => text.clone(),
                        other => other.to_string(),
                    };
                    let key = if text { key(&shown) } else { shown.clone() };
                    if !key.is_empty() {
                        groups
                            .entry(key)
                            .or_insert_with(|| (shown, BTreeSet::new()))
                            .1
                            .insert(&record.id);
                    }
                }
            }
            found.extend(groups.into_values().filter(|(_, ids)| ids.len() > 1).map(
                |(value, ids)| Duplicate {
                    class: class_name.clone(),
                    attribute: name.to_string(),
                    value,
                    ids: ids.into_iter().map(str::to_string).collect(),
                },
            ));
        }
    }
    Ok(found)
}

fn key(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation())
        .flat_map(char::to_lowercase)
        .collect()
}
