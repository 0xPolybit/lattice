//! Record queries over a locked project snapshot.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::str::FromStr;
use std::sync::LazyLock;

use serde::Serialize;
use serde_json::{Number as JsonNumber, Value};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use super::index::canonical_value;
#[cfg(feature = "sqlite")]
use super::sqlite_index::SqliteIndex;
use super::totals::attribute_values;
use super::validation::Operand;
use super::{load_snapshot, parse_timestamp, Record, RecordError, RecordIndex, Replay};
use crate::query::{self, AttributeInfo};
use crate::schema::{self, Schema};
use crate::show::ShowError;

/// Internal accelerator choice. The public `QueryOptions` shape is intentionally unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Accelerator {
    /// The existing JSONL-backed `.lattice/records-index.bin` equality index.
    #[default]
    EqualityIndex,
    /// The optional derived `.lattice/records-index.sqlite3` cache.
    #[cfg(feature = "sqlite")]
    Sqlite,
}

/// Query controls shared by Rust, Python, Node, and the command line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueryOptions {
    /// Filters written as `attribute=value`, `attribute~text`, or `age>=18`. `status!=paid` keeps what
    /// `status=paid` leaves out, `status=[paid, shipped]` takes any of a list, and `email is missing`
    /// and `email is present` ask for no value or any. A path such as `customer.name=Ada` reads linked
    /// records.
    pub filters: Vec<String>,
    /// Relation names whose targets should be included one level deep.
    pub follow: Vec<String>,
    /// Keeps one record for each value of `for_each`: the one with the largest value of this attribute or
    /// path, such as `placed_at` for the latest order of each customer. Of equal ones, the highest id.
    pub latest: Option<String>,
    /// The attribute or path that `latest` picks a record for, such as `customer.id`.
    pub for_each: Option<String>,
    /// Filters on the records that `latest` picked. `filters` choose the records it picks from.
    pub then_where: Vec<String>,
    /// Inclusive RFC 3339 event-time cutoff.
    pub as_of: Option<String>,
    /// What to order by, most important first: an attribute or path for records, or an entry of
    /// `totals` or `group_by` for totals. `placed_at:desc` puts the largest first. What has no value
    /// is last.
    pub sort: Vec<String>,
    /// The most records, or groups of totals, to return.
    pub limit: Option<usize>,
}

/// A current or historical record returned by a query.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QueryRecord {
    pub class: String,
    pub id: String,
    pub attrs: BTreeMap<String, Value>,
    pub relations: BTreeMap<String, Vec<String>>,
    pub source: Option<String>,
    pub valid_from: Option<String>,
    pub valid_to: Option<String>,
    /// Empty for a row of a database, which does not say when it changed.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub updated_at: String,
    /// Related records keyed by relation name. Related records are not followed again.
    pub followed: BTreeMap<String, Vec<FollowedRecord>>,
}

/// A one-level relation target returned by a query.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FollowedRecord {
    pub class: String,
    pub id: String,
    pub attrs: BTreeMap<String, Value>,
    pub relations: BTreeMap<String, Vec<String>>,
    pub source: Option<String>,
    pub valid_from: Option<String>,
    pub valid_to: Option<String>,
    /// Empty for a row of a database, which does not say when it changed.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Operator {
    Equal,
    Contains,
    Greater,
    GreaterEqual,
    Less,
    LessEqual,
    /// Any value at all.
    Present,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Filter {
    pub(crate) field: String,
    /// One of these is enough. Only `Equal` can have several, and `Present` has none.
    pub(crate) values: Vec<String>,
    pub(crate) operator: Operator,
    /// Takes the records that the rest of the filter leaves out.
    pub(crate) negated: bool,
}

impl std::fmt::Display for Filter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let symbol = match (self.operator, self.negated) {
            (Operator::Present, true) => return write!(f, "{} is missing", self.field),
            (Operator::Present, false) => return write!(f, "{} is present", self.field),
            (Operator::Equal, true) => "!=",
            (Operator::Equal, false) => "=",
            (Operator::Contains, _) => "~",
            (Operator::Greater, _) => ">",
            (Operator::GreaterEqual, _) => ">=",
            (Operator::Less, _) => "<",
            (Operator::LessEqual, _) => "<=",
        };
        match &self.values[..] {
            [value] => write!(f, "{}{symbol}{value}", self.field),
            values => write!(f, "{}{symbol}[{}]", self.field, values.join(", ")),
        }
    }
}

/// Something that records are ordered by.
pub(super) struct SortKey {
    pub(super) reach: Reach,
    pub(super) descending: bool,
}

/// `placed_at:desc` as `placed_at` and whether the largest comes first.
pub(crate) fn parse_sort(text: &str) -> (&str, bool) {
    let text = text.trim();
    match text.rsplit_once(':') {
        Some((field, "desc")) => (field.trim(), true),
        Some((field, "asc")) => (field.trim(), false),
        _ => (text, false),
    }
}

/// Orders items by a value and its type for each entry of `descending`. What has no value is last, and
/// equal items stay in the order they came in.
pub(super) fn sorted<T>(
    items: Vec<T>,
    descending: &[bool],
    keys: impl Fn(&T) -> Vec<Option<(Value, String)>>,
) -> Vec<T> {
    let mut keyed: Vec<_> = items
        .into_iter()
        .map(|item| {
            let keys = keys(&item).into_iter();
            let operands: Vec<_> = keys
                .map(|key| key.map(|(value, ty)| Operand::new(Cow::Owned(value), &ty)))
                .collect();
            (operands, item)
        })
        .collect();
    keyed.sort_by(|(left, _), (right, _)| {
        let pairs = left.iter().zip(right).zip(descending);
        pairs
            .map(|((left, right), descending)| match (left, right) {
                (Some(left), Some(right)) if *descending => right.compare(left),
                (Some(left), Some(right)) => left.compare(right),
                (left, right) => left.is_none().cmp(&right.is_none()),
            })
            .find(|ordering| ordering.is_ne())
            .unwrap_or(Ordering::Equal)
    });
    keyed.into_iter().map(|(_, item)| item).collect()
}

/// One record is kept for each value of `for_each`: the one with the largest `by`.
pub(super) struct Latest {
    pub(super) by: Reach,
    pub(super) for_each: Reach,
    /// What the picked records must match. Only its filters are used.
    pub(super) then: Box<PreparedQuery>,
}

#[derive(Default)]
pub(super) struct PreparedQuery {
    pub(super) candidate_classes: Vec<(String, crate::query::ClassInfo)>,
    pub(super) filters: Vec<Filter>,
    /// Filters on linked records, such as `customer.name=Ada`, with how to get there.
    pub(super) path_filters: Vec<(Filter, Reach)>,
    pub(super) latest: Option<Latest>,
    pub(super) follow: Vec<String>,
    pub(super) as_of: Option<OffsetDateTime>,
    pub(super) sort: Vec<SortKey>,
    pub(super) limit: Option<usize>,
}

/// The id of a record, which a query can use like an attribute. No attribute can have this name.
static ID: LazyLock<AttributeInfo> = LazyLock::new(|| AttributeInfo {
    name: "id".to_string(),
    iri: None,
    deprecated: None,
    owner: String::new(),
    ty: "string".to_string(),
    required: true,
    unique: true,
    many: false,
    pattern: None,
    min: None,
    max: None,
    unit: None,
    description: None,
    synonyms: Vec::new(),
    examples: Vec::new(),
});

pub(super) fn attribute_named<'a>(
    attributes: &'a [AttributeInfo],
    name: &str,
) -> Option<&'a AttributeInfo> {
    if name == ID.name {
        return Some(&ID);
    }
    attributes.iter().find(|item| item.name == name)
}

/// An attribute, reached from a record through zero or more relations, such as `customer.name`.
pub(super) struct Reach {
    /// For each relation on the way: its name, and its target for each class that has it.
    pub(super) steps: Vec<(String, BTreeMap<String, String>)>,
    /// The attribute, for each class that can be at the end of the way.
    pub(super) ends: BTreeMap<String, AttributeInfo>,
    /// Whether one record can reach several values.
    pub(super) many: bool,
}

impl Reach {
    pub(super) fn new(
        schema: &Schema,
        class_name: &str,
        start: &[(String, crate::query::ClassInfo)],
        path: &str,
    ) -> Result<Self, RecordError> {
        let mut classes: Vec<(String, crate::query::ClassInfo)> = start.to_vec();
        let mut at = class_name.to_string();
        let mut many = false;
        let mut steps = Vec::new();
        let parts: Vec<&str> = path.trim().split('.').collect();
        let (attribute, relations) = parts.split_last().expect("split gives one part at least");
        for name in relations {
            let found: Vec<_> = classes
                .iter()
                .filter_map(|(class, info)| {
                    let relation = info.relations.iter().find(|item| item.name == *name)?;
                    Some((class.clone(), relation))
                })
                .collect();
            if found.is_empty() {
                let known = classes.iter().flat_map(|(_, info)| &info.relations);
                return Err(RecordError::at(
                    0,
                    format!(
                        "unknown relation '{name}' on class '{at}'{}",
                        did_you_mean(name, known.map(|item| item.name.as_str()))
                    ),
                ));
            }
            many |= found.iter().any(|(_, relation)| relation.many);
            let targets: BTreeMap<String, String> = found
                .into_iter()
                .map(|(class, relation)| (class, relation.target.clone()))
                .collect();
            at = targets.values().next().cloned().unwrap_or_default();
            classes = schema
                .classes
                .iter()
                .map(|class| class.name.value.as_str())
                .filter(|class| {
                    targets
                        .values()
                        .any(|target| is_same_or_subclass(schema, class, target))
                })
                .map(|class| {
                    query::class(schema, class)
                        .map(|info| (class.to_string(), info))
                        .map_err(unknown_class)
                })
                .collect::<Result<_, _>>()?;
            steps.push((name.to_string(), targets));
        }
        let ends: BTreeMap<String, AttributeInfo> = classes
            .iter()
            .filter_map(|(class, info)| {
                let found = attribute_named(&info.attributes, attribute)?;
                Some((class.clone(), found.clone()))
            })
            .collect();
        if ends.is_empty() {
            let relation = classes
                .iter()
                .any(|(_, info)| info.relations.iter().any(|item| item.name == *attribute));
            let known = classes.iter().flat_map(|(_, info)| &info.attributes);
            let help = if relation {
                format!(
                    "; it is a relation, so name an attribute of its records, such as {path}.name"
                )
            } else {
                did_you_mean(attribute, known.map(|item| item.name.as_str()))
            };
            return Err(RecordError::at(
                0,
                format!("unknown attribute '{attribute}' on class '{at}'{help}"),
            ));
        }
        many |= ends.values().any(|attribute| attribute.many);
        Ok(Self { steps, ends, many })
    }

    pub(super) fn types(&self) -> impl Iterator<Item = &str> {
        self.ends.values().map(|attribute| attribute.ty.as_str())
    }

    pub(super) fn ty(&self) -> &str {
        self.types().next().unwrap_or_default()
    }

    /// The classes that can be at the end of the way.
    pub(super) fn classes(&self) -> impl Iterator<Item = &str> {
        self.ends.keys().map(String::as_str)
    }

    /// The records at the end of the way. One that is reached twice is listed twice.
    pub(super) fn records<'a>(
        &self,
        snapshot: &'a BTreeMap<String, Replay>,
        schema: &Schema,
        record: &'a Record,
    ) -> Vec<&'a Record> {
        let mut reached = vec![record];
        for (relation, targets) in &self.steps {
            reached = reached
                .into_iter()
                .filter_map(|record| {
                    Some((targets.get(&record.class)?, record.relations.get(relation)?))
                })
                .flat_map(|(target, ids)| {
                    ids.iter()
                        .flat_map(move |id| matching_targets(snapshot, schema, target, id))
                })
                .collect();
        }
        reached
    }

    /// The values at the end of the way, each with its type.
    pub(super) fn values<'a>(
        &'a self,
        snapshot: &'a BTreeMap<String, Replay>,
        schema: &Schema,
        record: &'a Record,
    ) -> Vec<(Cow<'a, Value>, &'a str)> {
        self.records(snapshot, schema, record)
            .into_iter()
            .filter_map(|record| Some((record, self.ends.get(&record.class)?)))
            .flat_map(|(record, attribute)| {
                attribute_values(record, attribute)
                    .into_iter()
                    .map(|value| (value, attribute.ty.as_str()))
            })
            .collect()
    }

    /// The value and its type, for a way that is not `many`.
    fn value(
        &self,
        snapshot: &BTreeMap<String, Replay>,
        schema: &Schema,
        record: &Record,
    ) -> Option<(Value, String)> {
        let found = self.values(snapshot, schema, record).into_iter().next();
        found.map(|(value, ty)| (value.into_owned(), ty.to_string()))
    }
}

/// A class lookup that failed, with its hint.
pub(super) fn unknown_class(error: ShowError) -> RecordError {
    let help = error
        .help()
        .map_or_else(String::new, |help| format!("; {help}"));
    RecordError::at(0, format!("{error}{help}"))
}

pub(super) fn did_you_mean<'a>(name: &str, known: impl Iterator<Item = &'a str>) -> String {
    crate::names::closest(name, known)
        .map_or_else(String::new, |close| format!("; did you mean '{close}'?"))
}

pub(super) fn prepare_query(
    schema: &Schema,
    class_name: &str,
    options: &QueryOptions,
) -> Result<PreparedQuery, RecordError> {
    query::class(schema, class_name).map_err(unknown_class)?;
    let candidate_classes = schema
        .classes
        .iter()
        .filter(|class| is_same_or_subclass(schema, &class.name.value, class_name))
        .map(|class| {
            query::class(schema, &class.name.value)
                .map(|info| (class.name.value.clone(), info))
                .map_err(unknown_class)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let filters = options
        .filters
        .iter()
        .map(|filter| parse_filter(filter))
        .collect::<Result<Vec<_>, _>>()?;
    let mut path_filters = Vec::new();
    let mut own_filters = Vec::new();
    for filter in filters {
        let reach = |path: &str| Reach::new(schema, class_name, &candidate_classes, path);
        let reach = match reach(&filter.field) {
            // `customer is missing` asks for the record that a relation leads to.
            Err(error) if filter.operator == Operator::Present => {
                reach(&format!("{}.{}", filter.field, ID.name)).map_err(|_| error)?
            }
            found => found?,
        };
        if !filter.values.iter().all(|value| {
            reach.ends.values().any(|attribute| {
                valid_operator(attribute, filter.operator)
                    && parse_filter_value(schema, attribute, value).is_ok()
            })
        }) {
            return Err(RecordError::at(
                0,
                format!(
                    "filter '{}' has an invalid operator or value for the matching attributes",
                    filter.field
                ),
            ));
        }
        if reach.steps.is_empty() {
            own_filters.push(filter);
        } else {
            path_filters.push((filter, reach));
        }
    }
    for relation in &options.follow {
        if !candidate_classes.iter().any(|(_, info)| {
            info.relations
                .iter()
                .any(|candidate| candidate.name == *relation)
        }) {
            let known = candidate_classes
                .iter()
                .flat_map(|(_, info)| &info.relations)
                .map(|candidate| candidate.name.as_str());
            return Err(RecordError::at(
                0,
                format!(
                    "unknown relation '{relation}' on class '{class_name}'{}",
                    did_you_mean(relation, known)
                ),
            ));
        }
    }
    let as_of = options
        .as_of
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
    let single = |field: &str, action: &str| {
        let reach = Reach::new(schema, class_name, &candidate_classes, field)?;
        if reach.many {
            return Err(RecordError::at(
                0,
                format!("cannot {action} '{field}': one record can have several of its values"),
            ));
        }
        Ok(reach)
    };
    let latest = match (&options.latest, &options.for_each) {
        (Some(by), Some(for_each)) => {
            let then = QueryOptions {
                filters: options.then_where.clone(),
                ..QueryOptions::default()
            };
            Some(Latest {
                by: single(by, "pick the latest by")?,
                for_each: single(for_each, "pick a record for each")?,
                then: Box::new(prepare_query(schema, class_name, &then)?),
            })
        }
        (None, None) if options.then_where.is_empty() => None,
        (None, None) => {
            return Err(RecordError::at(
                0,
                "then-where filters the records that latest and for-each pick; without those, use where",
            ))
        }
        _ => {
            return Err(RecordError::at(
                0,
                "latest and for-each go together, as in latest placed_at for each customer.id",
            ))
        }
    };
    let mut sort = Vec::new();
    for text in &options.sort {
        let (field, descending) = parse_sort(text);
        let reach = single(field, "sort by")?;
        sort.push(SortKey { reach, descending });
    }
    Ok(PreparedQuery {
        candidate_classes,
        filters: own_filters,
        path_filters,
        latest,
        follow: options.follow.clone(),
        as_of,
        sort,
        limit: options.limit,
    })
}

/// The live records a query selects, with their class, by class and then id.
pub(super) fn matching_records<'a>(
    snapshot: &'a BTreeMap<String, Replay>,
    schema: &Schema,
    prepared: &'a PreparedQuery,
) -> Vec<(&'a crate::query::ClassInfo, &'a Record)> {
    // Each path filter, read for every class it can end at.
    let path_filters: Vec<(&Filter, &Reach, BTreeMap<&str, ClassFilter<'_>>)> = prepared
        .path_filters
        .iter()
        .map(|(filter, reach)| {
            let ends = reach.ends.iter().filter_map(|(class, attribute)| {
                class_filter(filter, attribute, schema).map(|filter| (class.as_str(), filter))
            });
            (filter, reach, ends.collect())
        })
        .collect();
    let mut found = Vec::new();
    for (candidate_class, class_info) in &prepared.candidate_classes {
        let Some(state) = snapshot.get(candidate_class) else {
            continue;
        };
        let Some(filters) = class_filters(&prepared.filters, &class_info.attributes, schema) else {
            continue;
        };
        found.extend(
            state
                .live_records()
                .filter(|record| filters.iter().all(|filter| filter.matches(record)))
                .filter(|record| {
                    path_filters.iter().all(|(filter, reach, ends)| {
                        let found = reach
                            .records(snapshot, schema, record)
                            .iter()
                            .any(|end| ends.get(end.class.as_str()).is_some_and(|f| f.finds(end)));
                        found != filter.negated
                    })
                })
                .map(|record| (class_info, record)),
        );
    }
    match &prepared.latest {
        Some(latest) => latest.pick(snapshot, schema, found),
        None => found,
    }
}

type Matching<'a> = Vec<(&'a crate::query::ClassInfo, &'a Record)>;

impl Latest {
    /// The picked records that match `then`, in the order they came in. A record that has no value for
    /// `by` or `for_each` is not picked.
    fn pick<'a>(
        &self,
        snapshot: &BTreeMap<String, Replay>,
        schema: &Schema,
        found: Matching<'a>,
    ) -> Matching<'a> {
        let mut last = found.clone();
        // A longer id is higher, so 10 comes after 9.
        last.sort_by_key(|(_, record)| (record.id.chars().count(), &record.id));
        last.retain(|(_, record)| self.by.value(snapshot, schema, record).is_some());
        let last = sorted(last, &[false], |(_, record)| {
            vec![self.by.value(snapshot, schema, record)]
        });
        let mut picked = BTreeMap::new();
        for (_, record) in last {
            let key = self.for_each.value(snapshot, schema, record);
            if let Some(key) = key.and_then(|(value, ty)| canonical_value(&value, &ty)) {
                picked.insert(key, std::ptr::from_ref(record));
            }
        }
        let picked: HashSet<_> = picked.into_values().collect();
        let then: HashSet<_> = matching_records(snapshot, schema, &self.then)
            .into_iter()
            .map(|(_, record)| std::ptr::from_ref(record))
            .collect();
        let mut found = found;
        found.retain(|(_, record)| {
            let record = std::ptr::from_ref(*record);
            picked.contains(&record) && then.contains(&record)
        });
        found
    }
}

fn query_from_snapshot(
    snapshot: &BTreeMap<String, Replay>,
    schema: &Schema,
    prepared: &PreparedQuery,
) -> Vec<QueryRecord> {
    let mut found = matching_records(snapshot, schema, prepared);
    if !prepared.sort.is_empty() {
        let descending: Vec<_> = prepared.sort.iter().map(|key| key.descending).collect();
        found = sorted(found, &descending, |(_, record)| {
            let keys = prepared
                .sort
                .iter()
                .map(|key| key.reach.value(snapshot, schema, record));
            keys.collect()
        });
    }
    found.truncate(prepared.limit.unwrap_or(usize::MAX));
    found
        .into_iter()
        .map(|(class_info, record)| {
            let mut followed = BTreeMap::new();
            for relation_name in &prepared.follow {
                let relation = class_info
                    .relations
                    .iter()
                    .find(|relation| relation.name == *relation_name);
                let targets = relation
                    .into_iter()
                    .flat_map(|relation| {
                        record
                            .relations
                            .get(relation_name)
                            .into_iter()
                            .flatten()
                            .flat_map(|id| matching_targets(snapshot, schema, &relation.target, id))
                    })
                    .map(followed_record)
                    .collect();
                followed.insert(relation_name.clone(), targets);
            }
            query_record(record, followed)
        })
        .collect()
}

/// Run a deterministic query against one consistent project snapshot.
pub(crate) fn query_records(
    project_dir: &std::path::Path,
    schema: &Schema,
    class_name: &str,
    options: &QueryOptions,
) -> Result<Vec<QueryRecord>, RecordError> {
    query_records_with_accelerator(
        project_dir,
        schema,
        class_name,
        options,
        Accelerator::default(),
    )
}

/// Try the selected index for a prepared query. `None` means the caller should use a snapshot.
fn query_with_index(
    project_dir: &std::path::Path,
    schema: &Schema,
    prepared: &PreparedQuery,
    accelerator: Accelerator,
) -> Result<Option<Vec<QueryRecord>>, RecordError> {
    if prepared.as_of.is_some()
        || !prepared.filters.iter().any(is_indexed)
        || !prepared.path_filters.is_empty()
        || prepared.latest.is_some()
        || !prepared.sort.is_empty()
        || prepared.limit.is_some()
    {
        return Ok(None);
    }
    #[cfg(feature = "sqlite")]
    if accelerator == Accelerator::Sqlite {
        if let Some((index, index_lock)) = SqliteIndex::load_or_build(project_dir, schema)? {
            let candidates = indexed_candidates(
                &index,
                &prepared.candidate_classes,
                &prepared.filters,
                schema,
            )?;
            let result = match candidates {
                Some(candidates) => Some(query_from_index(
                    project_dir,
                    schema,
                    &prepared.candidate_classes,
                    &prepared.filters,
                    &prepared.follow,
                    &index,
                    candidates,
                )?),
                None => None,
            };
            drop(index_lock);
            drop(index);
            return Ok(result);
        }
    }
    let _ = accelerator;
    let (index, _index_lock) = RecordIndex::load_or_build(project_dir, schema)?;
    if let Some(candidates) = indexed_candidates(
        &index,
        &prepared.candidate_classes,
        &prepared.filters,
        schema,
    )? {
        return query_from_index(
            project_dir,
            schema,
            &prepared.candidate_classes,
            &prepared.filters,
            &prepared.follow,
            &index,
            candidates,
        )
        .map(Some);
    }
    Ok(None)
}

/// Run a query with an explicit internal accelerator choice.
pub(crate) fn query_records_with_accelerator(
    project_dir: &std::path::Path,
    schema: &Schema,
    class_name: &str,
    options: &QueryOptions,
    accelerator: Accelerator,
) -> Result<Vec<QueryRecord>, RecordError> {
    let prepared = prepare_query(schema, class_name, options)?;
    if let Some(records) = query_with_index(project_dir, schema, &prepared, accelerator)? {
        return Ok(records);
    }
    query_snapshot(project_dir, schema, &prepared)
}

/// Run a query with an explicit accelerator, reusing `snapshot` when the index cannot serve it.
/// Callers must only reuse a snapshot loaded for the same `as_of` time.
pub(crate) fn query_records_with_cached_snapshot(
    project_dir: &std::path::Path,
    schema: &Schema,
    class_name: &str,
    options: &QueryOptions,
    accelerator: Accelerator,
    snapshot: &mut Option<BTreeMap<String, Replay>>,
) -> Result<Vec<QueryRecord>, RecordError> {
    let prepared = prepare_query(schema, class_name, options)?;
    if let Some(records) = query_with_index(project_dir, schema, &prepared, accelerator)? {
        return Ok(records);
    }
    if snapshot.is_none() {
        *snapshot = Some(load_snapshot(project_dir, schema, prepared.as_of)?);
    }
    let loaded = snapshot.as_ref().expect("snapshot was loaded");
    Ok(query_from_snapshot(loaded, schema, &prepared))
}

fn query_snapshot(
    project_dir: &std::path::Path,
    schema: &Schema,
    prepared: &PreparedQuery,
) -> Result<Vec<QueryRecord>, RecordError> {
    let snapshot = load_snapshot(project_dir, schema, prepared.as_of)?;
    Ok(query_from_snapshot(&snapshot, schema, prepared))
}

/// Run a query against a snapshot the caller already loaded.
pub(crate) fn query_records_from_snapshot(
    snapshot: &BTreeMap<String, Replay>,
    schema: &Schema,
    class_name: &str,
    options: &QueryOptions,
) -> Result<Vec<QueryRecord>, RecordError> {
    let prepared = prepare_query(schema, class_name, options)?;
    Ok(query_from_snapshot(snapshot, schema, &prepared))
}

/// Run the same query against the JSONL logs without taking the project lock or reading or writing
/// the rebuildable index. Used by read-only callers such as the MCP server.
pub(crate) fn query_records_read_only(
    project_dir: &std::path::Path,
    schema: &Schema,
    class_name: &str,
    options: &QueryOptions,
) -> Result<Vec<QueryRecord>, RecordError> {
    let prepared = prepare_query(schema, class_name, options)?;
    let snapshot = super::load_project_records(project_dir, schema, prepared.as_of)?;
    Ok(query_from_snapshot(&snapshot, schema, &prepared))
}

pub(super) trait QueryLookup {
    fn classes(&self) -> &[String];
    fn record_count(&self) -> usize;
    fn class_index(&self, class: &str) -> Option<u32>;
    fn attribute_index(&self, attribute: &str) -> Option<u32>;
    fn has_attribute_index(&self, class: u32, attribute: u32) -> bool;
    fn posting(
        &self,
        class: u32,
        attribute: u32,
        value: &str,
    ) -> Result<Option<Vec<u32>>, RecordError>;
    fn find_record(&self, class: u32, id: &str) -> Result<Option<u32>, RecordError>;
    fn sort_candidates(
        &self,
        candidates: &mut [u32],
        class_order: &BTreeMap<&str, usize>,
    ) -> Result<(), RecordError>;
    fn load_record(
        &self,
        project_dir: &std::path::Path,
        schema: &Schema,
        record_index: u32,
        readers: &mut BTreeMap<u32, BufReader<File>>,
    ) -> Result<Record, RecordError>;
}

impl QueryLookup for RecordIndex {
    fn classes(&self) -> &[String] {
        RecordIndex::classes(self)
    }

    fn record_count(&self) -> usize {
        RecordIndex::record_count(self)
    }

    fn class_index(&self, class: &str) -> Option<u32> {
        RecordIndex::class_index(self, class)
    }

    fn attribute_index(&self, attribute: &str) -> Option<u32> {
        RecordIndex::attribute_index(self, attribute)
    }

    fn has_attribute_index(&self, class: u32, attribute: u32) -> bool {
        RecordIndex::has_attribute_index(self, class, attribute)
    }

    fn posting(
        &self,
        class: u32,
        attribute: u32,
        value: &str,
    ) -> Result<Option<Vec<u32>>, RecordError> {
        Ok(RecordIndex::posting(self, class, attribute, value).map(<[u32]>::to_vec))
    }

    fn find_record(&self, class: u32, id: &str) -> Result<Option<u32>, RecordError> {
        Ok(RecordIndex::find_record(self, class, id))
    }

    fn sort_candidates(
        &self,
        candidates: &mut [u32],
        class_order: &BTreeMap<&str, usize>,
    ) -> Result<(), RecordError> {
        candidates.sort_unstable_by(|left, right| {
            let left_class = self.record_class(*left).unwrap_or_default();
            let right_class = self.record_class(*right).unwrap_or_default();
            class_order
                .get(left_class)
                .cmp(&class_order.get(right_class))
                .then_with(|| self.record_id(*left).cmp(&self.record_id(*right)))
        });
        Ok(())
    }

    fn load_record(
        &self,
        project_dir: &std::path::Path,
        schema: &Schema,
        record_index: u32,
        readers: &mut BTreeMap<u32, BufReader<File>>,
    ) -> Result<Record, RecordError> {
        RecordIndex::load_record(self, project_dir, schema, record_index, readers)
    }
}

#[cfg(feature = "sqlite")]
impl QueryLookup for SqliteIndex {
    fn classes(&self) -> &[String] {
        SqliteIndex::classes(self)
    }

    fn record_count(&self) -> usize {
        SqliteIndex::record_count(self)
    }

    fn class_index(&self, class: &str) -> Option<u32> {
        SqliteIndex::class_index(self, class)
    }

    fn attribute_index(&self, attribute: &str) -> Option<u32> {
        SqliteIndex::attribute_index(self, attribute)
    }

    fn has_attribute_index(&self, class: u32, attribute: u32) -> bool {
        SqliteIndex::has_attribute_index(self, class, attribute)
    }

    fn posting(
        &self,
        class: u32,
        attribute: u32,
        value: &str,
    ) -> Result<Option<Vec<u32>>, RecordError> {
        SqliteIndex::posting(self, class, attribute, value)
    }

    fn find_record(&self, class: u32, id: &str) -> Result<Option<u32>, RecordError> {
        SqliteIndex::find_record(self, class, id)
    }

    fn sort_candidates(
        &self,
        candidates: &mut [u32],
        class_order: &BTreeMap<&str, usize>,
    ) -> Result<(), RecordError> {
        SqliteIndex::sort_candidates(self, candidates, class_order)
    }

    fn load_record(
        &self,
        project_dir: &std::path::Path,
        schema: &Schema,
        record_index: u32,
        readers: &mut BTreeMap<u32, BufReader<File>>,
    ) -> Result<Record, RecordError> {
        SqliteIndex::load_record(self, project_dir, schema, record_index, readers)
    }
}

/// Whether the index can find the records of a filter: those with one value.
fn is_indexed(filter: &Filter) -> bool {
    filter.operator == Operator::Equal && !filter.negated && filter.values.len() == 1
}

fn indexed_candidates(
    index: &dyn QueryLookup,
    candidate_classes: &[(String, crate::query::ClassInfo)],
    filters: &[Filter],
    schema: &Schema,
) -> Result<Option<Vec<u32>>, RecordError> {
    let mut best: Option<Vec<u32>> = None;
    for filter in filters.iter().filter(|filter| is_indexed(filter)) {
        let wanted = &filter.values[0];
        let mut candidates = Vec::new();
        let mut complete = true;
        for (class, info) in candidate_classes {
            if filter.field == ID.name {
                if let Some(class) = index.class_index(class) {
                    candidates.extend(index.find_record(class, wanted)?);
                }
                continue;
            }
            let Some(attribute) = info
                .attributes
                .iter()
                .find(|attribute| attribute.name == filter.field)
            else {
                continue;
            };
            let expected = match parse_filter_value(schema, attribute, wanted) {
                Ok(value) => value,
                Err(_) => continue,
            };
            let (Some(class_index), Some(attribute_index)) = (
                index.class_index(class),
                index.attribute_index(&filter.field),
            ) else {
                return Ok(None);
            };
            if !index.has_attribute_index(class_index, attribute_index) {
                complete = false;
                break;
            }
            let Some(value) = super::index::canonical_value(&expected, &attribute.ty) else {
                complete = false;
                break;
            };
            if let Some(records) = index.posting(class_index, attribute_index, &value)? {
                candidates.extend_from_slice(&records);
            }
        }
        if complete {
            candidates.sort_unstable();
            candidates.dedup();
            if best
                .as_ref()
                .is_none_or(|current| candidates.len() < current.len())
            {
                best = Some(candidates);
            }
        }
    }
    Ok(best.filter(|records| records.len() <= (index.record_count() / 16).max(1024)))
}

fn query_from_index(
    project_dir: &std::path::Path,
    schema: &Schema,
    candidate_classes: &[(String, crate::query::ClassInfo)],
    filters: &[Filter],
    follow_relations: &[String],
    index: &dyn QueryLookup,
    mut candidates: Vec<u32>,
) -> Result<Vec<QueryRecord>, RecordError> {
    let class_order = candidate_classes
        .iter()
        .enumerate()
        .map(|(position, (class, _))| (class.as_str(), position))
        .collect::<BTreeMap<_, _>>();
    index.sort_candidates(&mut candidates, &class_order)?;

    let mut readers = BTreeMap::<u32, BufReader<File>>::new();
    let mut loaded = BTreeMap::<u32, Record>::new();
    let mut results = Vec::new();
    for candidate in candidates {
        let record = indexed_record(
            index,
            project_dir,
            schema,
            candidate,
            &mut readers,
            &mut loaded,
        )?;
        let Some((_, class_info)) = candidate_classes
            .iter()
            .find(|(class, _)| class == &record.class)
        else {
            continue;
        };
        let matches = class_filters(filters, &class_info.attributes, schema)
            .is_some_and(|filters| filters.iter().all(|filter| filter.matches(&record)));
        if !matches {
            continue;
        }
        let mut followed = BTreeMap::new();
        for relation_name in follow_relations {
            let relation = class_info
                .relations
                .iter()
                .find(|relation| relation.name == *relation_name);
            let mut targets = Vec::new();
            if let Some(relation) = relation {
                if let Some(ids) = record.relations.get(relation_name) {
                    for id in ids {
                        for target_class in index
                            .classes()
                            .iter()
                            .filter(|class| is_same_or_subclass(schema, class, &relation.target))
                        {
                            let Some(class_index) = index.class_index(target_class) else {
                                continue;
                            };
                            let Some(target_index) = index.find_record(class_index, id)? else {
                                continue;
                            };
                            let target = indexed_record(
                                index,
                                project_dir,
                                schema,
                                target_index,
                                &mut readers,
                                &mut loaded,
                            )?;
                            targets.push(followed_record(&target));
                        }
                    }
                }
            }
            followed.insert(relation_name.clone(), targets);
        }
        results.push(query_record(&record, followed));
    }
    Ok(results)
}

fn indexed_record(
    index: &dyn QueryLookup,
    project_dir: &std::path::Path,
    schema: &Schema,
    record_index: u32,
    readers: &mut BTreeMap<u32, BufReader<File>>,
    loaded: &mut BTreeMap<u32, Record>,
) -> Result<Record, RecordError> {
    if let Some(record) = loaded.get(&record_index) {
        return Ok(record.clone());
    }
    let record = index.load_record(project_dir, schema, record_index, readers)?;
    loaded.insert(record_index, record.clone());
    Ok(record)
}

pub(crate) fn parse_filter(text: &str) -> Result<Filter, RecordError> {
    let operators = [
        ("!=", Operator::Equal),
        (">=", Operator::GreaterEqual),
        ("<=", Operator::LessEqual),
        ("~", Operator::Contains),
        ("=", Operator::Equal),
        (">", Operator::Greater),
        ("<", Operator::Less),
    ];
    let Some((at, symbol, operator)) = operators
        .iter()
        .filter_map(|(symbol, operator)| text.find(symbol).map(|at| (at, *symbol, *operator)))
        .min_by_key(|(at, symbol, _)| (*at, usize::MAX - symbol.len()))
    else {
        let words = [(" is missing", true), (" is present", false)];
        let found = words.into_iter().find_map(|(words, negated)| {
            Some(Filter {
                field: text.trim().strip_suffix(words)?.trim().to_string(),
                values: Vec::new(),
                operator: Operator::Present,
                negated,
            })
        });
        return found.ok_or_else(|| {
            RecordError::at(
                0,
                format!(
                    "invalid filter '{text}'; use FIELD=VALUE, FIELD!=VALUE, FIELD~TEXT, or 'FIELD is missing'"
                ),
            )
        });
    };
    let field = text[..at].trim();
    let value = text[at + symbol.len()..].trim();
    let list = value
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .filter(|_| operator == Operator::Equal);
    let values: Vec<String> = match list {
        Some(list) => list.split(',').map(|value| value.trim().into()).collect(),
        None => vec![value.to_string()],
    };
    if field.is_empty() || values.iter().any(String::is_empty) {
        return Err(RecordError::at(
            0,
            format!(
                "invalid filter '{text}'; field and value must not be empty. For records with no value, write '{} is missing'",
                if field.is_empty() { "FIELD" } else { field }
            ),
        ));
    }
    Ok(Filter {
        field: field.to_string(),
        values,
        operator,
        negated: symbol == "!=",
    })
}

/// A filter with its values read as the type the attribute has in one class.
pub(super) struct ClassFilter<'a> {
    attribute: Cow<'a, AttributeInfo>,
    operator: Operator,
    expected: Vec<Operand<'static>>,
    negated: bool,
}

/// The filters for the records of one class, or `None` when no record of the class can match.
fn class_filters<'a>(
    filters: &[Filter],
    attributes: &'a [AttributeInfo],
    schema: &Schema,
) -> Option<Vec<ClassFilter<'a>>> {
    filters
        .iter()
        .filter_map(|filter| {
            let found = attribute_named(attributes, &filter.field)
                .and_then(|attribute| class_filter(filter, attribute, schema));
            // What no record of the class can be, none of them is.
            (found.is_some() || !filter.negated).then_some(found)
        })
        .collect()
}

fn class_filter<'a>(
    filter: &Filter,
    attribute: &'a AttributeInfo,
    schema: &Schema,
) -> Option<ClassFilter<'a>> {
    let expected: Vec<_> = filter
        .values
        .iter()
        .filter_map(|value| parse_filter_value(schema, attribute, value).ok())
        .map(|value| Operand::new(Cow::Owned(value), &attribute.ty))
        .collect();
    (filter.operator == Operator::Present || !expected.is_empty()).then_some(ClassFilter {
        attribute: Cow::Borrowed(attribute),
        operator: filter.operator,
        expected,
        negated: filter.negated,
    })
}

/// A filter on a column of the answer instead of an attribute.
pub(super) fn column_filter(
    schema: &Schema,
    filter: &Filter,
    ty: &str,
) -> Result<ClassFilter<'static>, RecordError> {
    let column = AttributeInfo {
        name: filter.field.clone(),
        ty: ty.to_string(),
        ..ID.clone()
    };
    if !valid_operator(&column, filter.operator) {
        return Err(RecordError::at(
            0,
            format!(
                "'{filter}' looks for text, and '{}' is not text",
                column.name
            ),
        ));
    }
    let expected = filter
        .values
        .iter()
        .map(|value| {
            let value = parse_filter_value(schema, &column, value)?;
            Ok(Operand::new(Cow::Owned(value), ty))
        })
        .collect::<Result<_, _>>()?;
    Ok(ClassFilter {
        attribute: Cow::Owned(column),
        operator: filter.operator,
        expected,
        negated: filter.negated,
    })
}

impl ClassFilter<'_> {
    /// Whether one value matches. `null` is no value.
    pub(super) fn matches_value(&self, value: &Value) -> bool {
        (!value.is_null() && self.holds(value)) != self.negated
    }

    fn matches(&self, record: &Record) -> bool {
        self.finds(record) != self.negated
    }

    /// Whether the record has a value that the filter names, before it is negated.
    fn finds(&self, record: &Record) -> bool {
        let id = (self.attribute.name == ID.name).then(|| Value::from(record.id.as_str()));
        let Some(value) = id.as_ref().or(record.attrs.get(&self.attribute.name)) else {
            return false;
        };
        let mut found = values(value, self.attribute.many);
        found.any(|value| self.holds(value))
    }

    fn holds(&self, value: &Value) -> bool {
        if self.operator == Operator::Present {
            return true;
        }
        let operand = Operand::new(Cow::Borrowed(value), &self.attribute.ty);
        self.expected.iter().any(|expected| {
            let ordering = || operand.compare(expected);
            match self.operator {
                Operator::Equal => ordering().is_eq(),
                Operator::Greater => ordering().is_gt(),
                Operator::GreaterEqual => ordering().is_ge(),
                Operator::Less => ordering().is_lt(),
                Operator::LessEqual => ordering().is_le(),
                Operator::Contains => value
                    .as_str()
                    .zip(expected.value.as_str())
                    .is_some_and(|(value, query)| value.contains(query)),
                Operator::Present => true,
            }
        })
    }
}

fn valid_operator(attribute: &AttributeInfo, operator: Operator) -> bool {
    match operator {
        Operator::Equal | Operator::Present => true,
        Operator::Contains => attribute.ty == "string",
        Operator::Greater | Operator::GreaterEqual | Operator::Less | Operator::LessEqual => {
            matches!(
                attribute.ty.as_str(),
                "string" | "date" | "datetime" | "integer" | "decimal"
            )
        }
    }
}

pub(super) fn values(value: &Value, many: bool) -> Box<dyn Iterator<Item = &Value> + '_> {
    match (many, value.as_array()) {
        (true, Some(values)) => Box::new(values.iter()),
        (true, None) => Box::new(std::iter::once(value)),
        (false, _) => Box::new(std::iter::once(value)),
    }
}

pub(super) fn parse_filter_value(
    schema: &Schema,
    attribute: &AttributeInfo,
    raw: &str,
) -> Result<Value, RecordError> {
    let invalid = || {
        RecordError::at(
            0,
            format!(
                "invalid filter value '{raw}' for attribute '{}' of type '{}'",
                attribute.name, attribute.ty
            ),
        )
    };
    match attribute.ty.as_str() {
        "integer" | "decimal" => {
            let number = schema::parse_number(raw).map_err(|_| invalid())?;
            if attribute.ty == "integer" && !number.is_integer_value() {
                return Err(invalid());
            }
            let json_number = JsonNumber::from_str(raw.strip_prefix('+').unwrap_or(raw))
                .map_err(|_| invalid())?;
            Ok(Value::Number(json_number))
        }
        "boolean" => match raw {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => Err(invalid()),
        },
        "date" => {
            super::validate_date(raw, &attribute.name, 0)?;
            Ok(Value::String(raw.to_string()))
        }
        "datetime" => {
            parse_timestamp(raw).map_err(|_| invalid())?;
            Ok(Value::String(raw.to_string()))
        }
        "string" => Ok(Value::String(raw.to_string())),
        enum_name => {
            let valid = schema
                .enums
                .iter()
                .find(|item| item.name.value == enum_name)
                .is_some_and(|item| item.values.iter().any(|value| value.name.value == raw));
            if valid {
                Ok(Value::String(raw.to_string()))
            } else {
                Err(invalid())
            }
        }
    }
}

pub(super) fn is_same_or_subclass(schema: &Schema, candidate: &str, target: &str) -> bool {
    let mut current = Some(candidate);
    while let Some(name) = current {
        if name == target {
            return true;
        }
        current = schema
            .classes
            .iter()
            .find(|class| class.name.value == name)
            .and_then(|class| class.is_a.as_ref())
            .map(|parent| parent.value.as_str());
    }
    false
}

fn matching_targets<'a>(
    snapshot: &'a BTreeMap<String, Replay>,
    schema: &Schema,
    target_class: &str,
    id: &str,
) -> Vec<&'a Record> {
    snapshot
        .iter()
        .filter(|(class, _)| is_same_or_subclass(schema, class, target_class))
        .filter_map(|(_, replay)| replay.records.get(id))
        .filter(|record| !record.deleted)
        .collect()
}

pub(crate) fn query_record(
    record: &Record,
    followed: BTreeMap<String, Vec<FollowedRecord>>,
) -> QueryRecord {
    QueryRecord {
        class: record.class.clone(),
        id: record.id.clone(),
        attrs: record.attrs.to_map(),
        relations: relation_values(record),
        source: record.source.clone(),
        valid_from: record.valid_from.clone(),
        valid_to: record.valid_to.clone(),
        updated_at: format_timestamp(record.updated_at),
        followed,
    }
}

fn followed_record(record: &Record) -> FollowedRecord {
    FollowedRecord {
        class: record.class.clone(),
        id: record.id.clone(),
        attrs: record.attrs.to_map(),
        relations: relation_values(record),
        source: record.source.clone(),
        valid_from: record.valid_from.clone(),
        valid_to: record.valid_to.clone(),
        updated_at: format_timestamp(record.updated_at),
    }
}

fn relation_values(record: &Record) -> BTreeMap<String, Vec<String>> {
    record
        .relations
        .iter()
        .map(|(name, targets)| (name.to_string(), targets.iter().cloned().collect()))
        .collect()
}

fn format_timestamp(value: OffsetDateTime) -> String {
    value
        .format(&Rfc3339)
        .expect("RFC 3339 can format a valid event timestamp")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use super::*;
    use crate::records::{RecordEvent, RecordOperation};

    fn schema() -> Schema {
        let text = "name: query-test\nversion: 0.1.0\nclasses:\n  Party:\n    description: A party.\n    abstract: true\n    attributes:\n      name: {type: string}\n      rank: {type: integer}\n    relations:\n      owns: {to: Asset, many: true}\n  Customer:\n    is_a: Party\n    description: A customer.\n  Asset:\n    description: An asset.\n    attributes:\n      sku: {type: string}\n";
        let (schema, report) = crate::report::load_text(text);
        assert!(!report.has_errors(), "{}", crate::report::summary(&report));
        schema.unwrap()
    }

    fn event(class: &str, id: &str, at: &str, op: RecordOperation) -> RecordEvent {
        RecordEvent {
            op,
            class: class.to_string(),
            id: id.to_string(),
            at: parse_timestamp(at).unwrap(),
            source: None,
            valid_from: None,
            valid_to: None,
        }
    }

    fn write_event(root: &std::path::Path, schema: &Schema, event: &RecordEvent) {
        super::super::append_event(root, schema, event).unwrap();
    }

    #[test]
    fn query_filters_exact_values_follows_relations_and_reads_as_of() {
        let root = std::env::temp_dir().join(format!("lattice-query-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let schema = schema();
        write_event(
            &root,
            &schema,
            &event(
                "Customer",
                "c-1",
                "2026-11-28T09:00:00Z",
                RecordOperation::Put {
                    attrs: BTreeMap::from([
                        (
                            "name".to_string(),
                            Value::String("Ada Lovelace".to_string()),
                        ),
                        ("rank".to_string(), Value::Number(7.into())),
                    ]),
                },
            ),
        );
        write_event(
            &root,
            &schema,
            &event(
                "Asset",
                "a-1",
                "2026-11-28T09:01:00Z",
                RecordOperation::Put {
                    attrs: BTreeMap::from([(
                        "sku".to_string(),
                        Value::String("widget-1".to_string()),
                    )]),
                },
            ),
        );
        write_event(
            &root,
            &schema,
            &event(
                "Customer",
                "c-1",
                "2026-11-28T09:02:00Z",
                RecordOperation::Link {
                    relation: "owns".to_string(),
                    to: "a-1".to_string(),
                },
            ),
        );

        let results = query_records(
            &root,
            &schema,
            "Party",
            &QueryOptions {
                filters: vec!["rank>=7".to_string(), "name~Ada".to_string()],
                follow: vec!["owns".to_string()],
                as_of: Some("2026-11-28T09:02:00Z".to_string()),
                ..QueryOptions::default()
            },
        )
        .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].class, "Customer");
        assert_eq!(results[0].followed["owns"][0].id, "a-1");
        assert_eq!(results[0].followed["owns"][0].attrs["sku"], "widget-1");
        assert!(results[0].relations["owns"].contains(&"a-1".to_string()));

        let before_link = query_records(
            &root,
            &schema,
            "Party",
            &QueryOptions {
                as_of: Some("2026-11-28T09:01:30Z".to_string()),
                follow: vec!["owns".to_string()],
                ..QueryOptions::default()
            },
        )
        .unwrap();
        assert!(before_link[0].followed["owns"].is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn query_uses_exact_decimal_ordering_and_rejects_invalid_filters_without_records() {
        let root =
            std::env::temp_dir().join(format!("lattice-query-decimal-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let (schema, report) = crate::report::load_text(
            "name: exact\nversion: 0.1.0\nclasses:\n  Item:\n    description: Item.\n    attributes:\n      amount: {type: decimal}\n",
        );
        assert!(!report.has_errors());
        let project_schema = schema.unwrap();
        write_event(
            &root,
            &project_schema,
            &event(
                "Item",
                "i-1",
                "2026-11-28T09:00:00Z",
                RecordOperation::Put {
                    attrs: BTreeMap::from([(
                        "amount".to_string(),
                        Value::Number(JsonNumber::from_str("0.10000000000000000002").unwrap()),
                    )]),
                },
            ),
        );
        assert_eq!(
            query_records(
                &root,
                &project_schema,
                "Item",
                &QueryOptions {
                    filters: vec!["amount>0.1".to_string()],
                    ..QueryOptions::default()
                }
            )
            .unwrap()
            .len(),
            1
        );
        assert_eq!(
            query_records(
                &root,
                &project_schema,
                "Item",
                &QueryOptions {
                    filters: vec!["amount=0.100000000000000000020".to_string()],
                    ..QueryOptions::default()
                }
            )
            .unwrap()
            .len(),
            1
        );
        assert!(query_records(
            &root,
            &project_schema,
            "Item",
            &QueryOptions {
                filters: vec!["amount>=not-a-number".to_string()],
                ..QueryOptions::default()
            }
        )
        .is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn equality_index_rebuilds_after_log_updates_and_index_corruption() {
        let root = std::env::temp_dir().join(format!(
            "lattice-query-index-{}-{}",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let schema = schema();
        write_event(
            &root,
            &schema,
            &event(
                "Customer",
                "c-1",
                "2026-11-28T09:00:00Z",
                RecordOperation::Put {
                    attrs: BTreeMap::from([
                        ("name".to_string(), Value::String("Ada".to_string())),
                        ("rank".to_string(), Value::Number(7.into())),
                    ]),
                },
            ),
        );
        write_event(
            &root,
            &schema,
            &event(
                "Asset",
                "a-1",
                "2026-11-28T09:01:00Z",
                RecordOperation::Put {
                    attrs: BTreeMap::from([("sku".to_string(), Value::String("S-1".to_string()))]),
                },
            ),
        );
        write_event(
            &root,
            &schema,
            &event(
                "Customer",
                "c-1",
                "2026-11-28T09:02:00Z",
                RecordOperation::Link {
                    relation: "owns".to_string(),
                    to: "a-1".to_string(),
                },
            ),
        );
        let options = QueryOptions {
            filters: vec!["rank=7".to_string()],
            follow: vec!["owns".to_string()],
            ..QueryOptions::default()
        };
        let first = query_records(&root, &schema, "Party", &options).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].followed["owns"][0].id, "a-1");

        fs::write(root.join(".lattice").join("records-index.bin"), b"corrupt").unwrap();
        write_event(
            &root,
            &schema,
            &event(
                "Customer",
                "c-2",
                "2026-11-28T09:03:00Z",
                RecordOperation::Put {
                    attrs: BTreeMap::from([
                        ("name".to_string(), Value::String("Grace".to_string())),
                        ("rank".to_string(), Value::Number(7.into())),
                    ]),
                },
            ),
        );
        let updated = query_records(&root, &schema, "Party", &options).unwrap();
        assert_eq!(updated.len(), 2);
        assert!(updated.iter().any(|record| record.id == "c-2"));
        assert!(updated
            .iter()
            .find(|record| record.id == "c-2")
            .unwrap()
            .followed["owns"]
            .is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn equality_query_falls_back_for_high_cardinality_attributes() {
        let root = std::env::temp_dir().join(format!(
            "lattice-query-cardinality-{}-{}",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        fs::create_dir_all(root.join("data")).unwrap();
        let (loaded_schema, report) = crate::report::load_text(
            "name: query-test\nversion: 0.1.0\nclasses:\n  Item:\n    description: An item.\n    attributes:\n      label: {type: string}\n",
        );
        assert!(!report.has_errors());
        let schema = loaded_schema.unwrap();
        fs::write(root.join("ontology.yaml"), "name: query-test\nversion: 0.1.0\nclasses:\n  Item:\n    description: An item.\n    attributes:\n      label: {type: string}\n").unwrap();
        let mut log = String::new();
        for index in 0..1025 {
            let event = event(
                "Item",
                &format!("i-{index:04}"),
                "2026-11-28T09:00:00Z",
                RecordOperation::Put {
                    attrs: BTreeMap::from([(
                        "label".to_string(),
                        Value::String(format!("item-{index}")),
                    )]),
                },
            );
            log.push_str(&event.to_json_line().unwrap());
            log.push('\n');
        }
        fs::write(root.join("data").join("item.jsonl"), log).unwrap();
        let records = query_records(
            &root,
            &schema,
            "Item",
            &QueryOptions {
                filters: vec!["label=item-1024".to_string()],
                ..QueryOptions::default()
            },
        )
        .unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id, "i-1024");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parent_query_can_filter_on_an_attribute_declared_by_a_subclass() {
        let root =
            std::env::temp_dir().join(format!("lattice-query-subclass-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let (loaded_schema, report) = crate::report::load_text(
            "name: query-test\nversion: 0.1.0\nclasses:\n  Person:\n    description: A person.\n    abstract: true\n  Customer:\n    is_a: Person\n    description: A customer.\n    attributes:\n      tier: {type: integer}\n",
        );
        assert!(!report.has_errors(), "{}", crate::report::summary(&report));
        let project_schema = loaded_schema.unwrap();
        write_event(
            &root,
            &project_schema,
            &event(
                "Customer",
                "c-1",
                "2026-11-28T09:00:00Z",
                RecordOperation::Put {
                    attrs: BTreeMap::from([("tier".to_string(), Value::Number(2.into()))]),
                },
            ),
        );
        let records = query_records(
            &root,
            &project_schema,
            "Person",
            &QueryOptions {
                filters: vec!["tier>=2".to_string()],
                ..QueryOptions::default()
            },
        )
        .unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id, "c-1");
        assert!(query_records(
            &root,
            &schema(),
            "Party",
            &QueryOptions {
                filters: vec!["rank~7".to_string()],
                ..QueryOptions::default()
            },
        )
        .is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
