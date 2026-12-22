//! The named members of one record, stored compactly.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Index;
use std::sync::Arc;

use crate::query as schema_query;
use crate::schema::Schema;

use super::RecordError;

/// Values of a record by member name, in name order: its attribute values, or its relation targets.
///
/// A project can hold millions of records with a few members each, so this is a sorted list that
/// shares the schema's names. A map per record would use several times the memory.
#[derive(Debug, Clone)]
pub struct Members<V> {
    entries: Vec<Member<V>>,
}

#[derive(Debug, Clone)]
struct Member<V> {
    name: Arc<str>,
    value: V,
    /// Physical log line that last changed the member.
    line: usize,
}

impl<V> Default for Members<V> {
    fn default() -> Self {
        Members {
            entries: Vec::new(),
        }
    }
}

/// Compares names and values. The log lines are where the values came from, not what they are.
impl<V: PartialEq> PartialEq for Members<V> {
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

impl<V> Members<V> {
    pub fn get(&self, name: &str) -> Option<&V> {
        self.find(name).ok().map(|index| &self.entries[index].value)
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&str, &V)> {
        self.entries
            .iter()
            .map(|entry| (&*entry.name, &entry.value))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The log line that last changed `name`.
    pub(crate) fn line(&self, name: &str) -> Option<usize> {
        self.find(name).ok().map(|index| self.entries[index].line)
    }

    /// Set every value of `values`, which came from `line`. Other members keep their value.
    pub(super) fn set_all(
        &mut self,
        values: BTreeMap<String, V>,
        line: usize,
        intern: impl Fn(&str) -> Arc<str>,
    ) {
        let mut added = Vec::new();
        for (name, value) in values {
            match self.find(&name) {
                Ok(index) => {
                    self.entries[index].value = value;
                    self.entries[index].line = line;
                }
                Err(_) => added.push(Member {
                    name: intern(&name),
                    value,
                    line,
                }),
            }
        }
        if self.entries.is_empty() {
            added.shrink_to_fit();
            self.entries = added;
        } else if !added.is_empty() {
            self.entries.extend(added);
            self.entries
                .sort_by(|left, right| left.name.cmp(&right.name));
        }
    }

    /// The value of `name`, added when it is missing, with `line` as its last change.
    pub(super) fn entry(&mut self, name: &Arc<str>, line: usize) -> &mut V
    where
        V: Default,
    {
        let index = self.find(name).unwrap_or_else(|index| {
            self.entries.reserve_exact(1);
            self.entries.insert(
                index,
                Member {
                    name: Arc::clone(name),
                    value: V::default(),
                    line,
                },
            );
            index
        });
        self.entries[index].line = line;
        &mut self.entries[index].value
    }

    pub(super) fn remove(&mut self, name: &str) {
        if let Ok(index) = self.find(name) {
            self.entries.remove(index);
        }
    }

    fn find(&self, name: &str) -> Result<usize, usize> {
        self.entries
            .binary_search_by(|entry| (*entry.name).cmp(name))
    }
}

impl<V: Clone> Members<V> {
    pub fn to_map(&self) -> BTreeMap<String, V> {
        self.iter()
            .map(|(name, value)| (name.to_string(), value.clone()))
            .collect()
    }
}

impl<V> Index<&str> for Members<V> {
    type Output = V;

    fn index(&self, name: &str) -> &V {
        self.get(name).expect("the record has this member")
    }
}

/// What replaying a class log needs from the schema: the shared member names, and which relations
/// hold many targets.
pub(crate) struct ClassMembers {
    attributes: BTreeSet<Arc<str>>,
    relation_many: BTreeMap<Arc<str>, bool>,
}

impl ClassMembers {
    pub(crate) fn new(schema: &Schema, class: &str) -> Result<ClassMembers, RecordError> {
        let class_info = schema_query::class(schema, class)
            .map_err(|error| RecordError::at(0, error.to_string()))?;
        let mut relation_many = BTreeMap::new();
        for relation in class_info.relations {
            // A child class's declaration comes first and shadows an inherited relation of the same
            // name. Keep the first entry in the flattened member list.
            relation_many
                .entry(relation.name.into())
                .or_insert(relation.many);
        }
        Ok(ClassMembers {
            attributes: class_info
                .attributes
                .into_iter()
                .map(|attribute| attribute.name.into())
                .collect(),
            relation_many,
        })
    }

    pub(super) fn attribute(&self, name: &str) -> Arc<str> {
        self.attributes
            .get(name)
            .map_or_else(|| Arc::from(name), Arc::clone)
    }

    /// The shared name of a relation and whether it holds many targets, as an unknown one does.
    pub(super) fn relation(&self, name: &str) -> (Arc<str>, bool) {
        self.relation_many.get_key_value(name).map_or_else(
            || (Arc::from(name), true),
            |(name, many)| (Arc::clone(name), *many),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_stay_sorted_and_keep_the_line_of_their_last_change() {
        let map = |items: &[(&str, i32)]| {
            items
                .iter()
                .map(|(name, value)| (name.to_string(), *value))
                .collect::<BTreeMap<_, _>>()
        };
        let mut members = Members::default();
        members.set_all(map(&[("m", 1), ("z", 2)]), 1, |name| name.into());
        members.set_all(map(&[("a", 3), ("n", 4), ("z", 5)]), 2, |name| name.into());
        *members.entry(&Arc::from("b"), 3) = 6;

        assert_eq!(
            members.to_map(),
            map(&[("a", 3), ("b", 6), ("m", 1), ("n", 4), ("z", 5)])
        );
        let lines: Vec<_> = ["a", "b", "m", "n", "z", "q"]
            .map(|name| members.line(name))
            .into();
        assert_eq!(lines, [Some(2), Some(3), Some(1), Some(2), Some(2), None]);

        members.remove("m");
        members.remove("q");
        assert_eq!(members.len(), 4);
        assert_eq!(members.get("m"), None);
        assert_eq!(members["n"], 4);
    }
}
