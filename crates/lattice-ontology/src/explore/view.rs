//! The data behind each JSON route. It reads the design and the logs without the project lock or any
//! index, and keeps one loaded snapshot until a project file changes.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{json, Value};

use crate::canon;
use crate::project::Project;
use crate::query::{self, ClassInfo};
use crate::records::{
    check_data, find_duplicates, load_project_records, parse_timestamp, query_record,
    resolve_target, run_suite, Record, Replay, TargetResolution, QUESTION_FILE,
};
use crate::report::summary;
use crate::schema::Schema;
use crate::yaml;

const PAGE_LIMIT: usize = 500;
/// How many records linked by one relation are sent with a record; the rest are only counted.
const LINKS_SHOWN: usize = 50;
/// How many groups of duplicates are sent; the rest are only counted.
const DUPLICATES_SHOWN: usize = 100;

type Key = (String, String);

/// A link to or from a record: the relation name and the record at the other end.
type Link = (String, Key);

/// Where a link comes from, kept small because there is one for every link: positions in
/// `Loaded::classes` and `Loaded::relations`, and the record ID.
struct Source {
    class: u32,
    relation: u32,
    id: Box<str>,
}

type Stamp = Vec<(PathBuf, u64, Option<SystemTime>)>;

pub(super) struct View {
    project_dir: PathBuf,
    loaded: Option<Loaded>,
}

struct Loaded {
    stamp: Stamp,
    as_of: Option<String>,
    project: Project,
    /// Why the records cannot be read, if they cannot. The lists below are then empty.
    record_error: Option<String>,
    records: BTreeMap<String, Replay>,
    /// For each class, the class that each of its relations points to.
    targets: BTreeMap<String, BTreeMap<String, String>>,
    classes: Vec<String>,
    relations: Vec<String>,
    /// The links that end at each record, by class position and ID. Outgoing links are read from
    /// the record itself when they are asked for.
    incoming: HashMap<(u32, Box<str>), Vec<Source>>,
    link_counts: BTreeMap<String, usize>,
}

impl View {
    pub(super) fn new(project_dir: PathBuf) -> View {
        View {
            project_dir,
            loaded: None,
        }
    }

    /// Drops what was read, so that the next answer reads the files again.
    pub(super) fn forget(&mut self) {
        self.loaded = None;
    }

    /// The answer of one route, or `None` when there is no such route or record.
    pub(super) fn get(
        &mut self,
        route: &str,
        query: &[(String, String)],
    ) -> Result<Option<Value>, String> {
        let param = |name: &str| {
            query
                .iter()
                .find(|(key, value)| key == name && !value.is_empty())
                .map(|(_, value)| value.as_str())
        };
        if route == "design" {
            return design(&self.project_dir).map(Some);
        }
        if route == "proposals" {
            let waiting: Vec<Value> = crate::proposals::list(&self.project_dir)
                .into_iter()
                .map(|p| json!({"id": p.id, "summary": p.summary}))
                .collect();
            return Ok(Some(json!({ "proposals": waiting })));
        }
        let number = |name: &str, default: usize| {
            param(name)
                .and_then(|value| value.parse().ok())
                .unwrap_or(default)
        };
        let hidden: HashSet<&str> = query
            .iter()
            .filter(|(key, _)| key == "hide")
            .map(|(_, value)| value.as_str())
            .collect();
        self.load(param("as_of"))?;
        let project_dir = self.project_dir.clone();
        let loaded = self.loaded.as_ref().expect("the project was just loaded");
        Ok(match route {
            "project" => Some(loaded.project_summary()),
            "records" => Some(loaded.page(
                param("class"),
                &hidden,
                param("q"),
                number("offset", 0),
                number("limit", 50).min(PAGE_LIMIT),
            )),
            "record" => match (param("class"), param("id")) {
                (Some(class), Some(id)) => loaded.detail(class, id),
                _ => None,
            },
            "graph" => {
                Some(loaded.sample(param("q"), &hidden, number("limit", 60).min(PAGE_LIMIT)))
            }
            "neighbors" => match (param("class"), param("id")) {
                (Some(class), Some(id)) => {
                    loaded.neighbors(class, id, number("limit", 60).min(PAGE_LIMIT))
                }
                _ => None,
            },
            "questions" => Some(loaded.questions(&project_dir)?),
            "checks" => Some(loaded.checks()),
            "duplicates" => Some(loaded.duplicates(param("class"), param("by"))),
            _ => None,
        })
    }

    pub(super) fn chat_context(
        &mut self,
        references: &[super::chat::Reference],
    ) -> Result<String, String> {
        use super::chat::Reference;

        if references.len() > 12 {
            return Err("select at most 12 project references".into());
        }
        let date = references.iter().find_map(Reference::as_of);
        if date.is_some()
            && references.iter().any(|reference| {
                matches!(reference, Reference::Record { .. } | Reference::Link { .. })
                    && reference.as_of() != date
            })
        {
            return Err("select records and links from the same date".into());
        }
        self.load(date)?;
        let loaded = self.loaded.as_ref().expect("the project was just loaded");
        let summary = loaded.project_summary();
        let mut resolved = Vec::with_capacity(references.len());
        for reference in references {
            let value = match reference {
                Reference::Class { name } => find_named(&summary["classes"], name),
                Reference::Enum { name } => find_named(&summary["enums"], name),
                Reference::Attribute { class, name } => find_named(&summary["classes"], class)
                    .and_then(|class| find_named(&class["attributes"], name)),
                Reference::Relation { class, name } => find_named(&summary["classes"], class)
                    .and_then(|class| find_named(&class["relations"], name)),
                Reference::Metric { class, name } => find_named(&summary["classes"], class)
                    .and_then(|class| find_named(&class["metrics"], name)),
                Reference::EnumValue { name, value } => find_named(&summary["enums"], name)
                    .filter(|item| item["values"].as_array().is_some_and(|values| values.iter().any(|item| item == value)))
                    .map(|_| json!({"enum": name, "value": value})),
                Reference::Document { id, source } => super::documents::excerpt(&self.project_dir, id, source)?,
                Reference::Question { number, text } => {
                    let authored = design(&self.project_dir)?;
                    number.checked_sub(1).and_then(|index| authored["questions"]["questions"].get(index))
                        .filter(|question| question["question"] == text.as_str()).cloned()
                }
                Reference::Record { class, id, .. } => loaded.detail(class, id),
                Reference::Link { class, id, relation, target_class, target_id, .. } => {
                    loaded.record(class, id).filter(|record| loaded.outgoing(record).iter().any(
                        |(name, target)| name == relation && &target.0 == target_class && &target.1 == target_id
                    )).map(|_| json!({"from": loaded.detail(class, id), "to": loaded.detail(target_class, target_id), "relation": relation}))
                }
            }
            .ok_or_else(|| {
                "a project reference is no longer available. Remove it and select it again."
                    .to_string()
            })?;
            resolved.push(json!({ "reference": reference, "data": value }));
        }
        let text = serde_json::to_string(&resolved).map_err(|error| error.to_string())?;
        if text.len() > 256 * 1024 {
            return Err("the selected project context exceeds 256 KiB. Select fewer items.".into());
        }
        Ok(text)
    }

    fn load(&mut self, as_of: Option<&str>) -> Result<(), String> {
        let stamp = stamp(&self.project_dir);
        if self
            .loaded
            .as_ref()
            .is_some_and(|loaded| loaded.stamp == stamp && loaded.as_of.as_deref() == as_of)
        {
            return Ok(());
        }
        let instant = as_of
            .map(parse_timestamp)
            .transpose()
            .map_err(|_| "expected an RFC 3339 time, such as 2026-11-15T00:00:00Z".to_string())?;
        // Release the old snapshot first, so that a large project is not held twice.
        self.loaded = None;
        let project = Project::open(&self.project_dir).map_err(|error| error.to_string())?;
        let (records, record_error) = match project.schema() {
            None => (BTreeMap::new(), None),
            Some(schema) => match load_project_records(&self.project_dir, schema, instant) {
                Ok(records) => (records, None),
                Err(error) => (BTreeMap::new(), Some(error.to_string())),
            },
        };
        let classes: Vec<String> = records.keys().cloned().collect();
        let mut loaded = Loaded {
            stamp,
            as_of: as_of.map(str::to_string),
            targets: project.schema().map_or_else(BTreeMap::new, |schema| {
                classes
                    .iter()
                    .map(|class| (class.clone(), relation_targets(schema, class)))
                    .collect()
            }),
            project,
            record_error,
            records,
            classes,
            relations: Vec::new(),
            incoming: HashMap::new(),
            link_counts: BTreeMap::new(),
        };
        loaded.index_links();
        self.loaded = Some(loaded);
        Ok(())
    }
}

/// What the files say, for the forms that edit them: `ontology.yaml` and `mappings.yaml` as they
/// are written, without imported classes, and the question file.
fn design(project_dir: &Path) -> Result<Value, String> {
    let read = |name: &str| match fs::read_to_string(project_dir.join(name)) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read {name}: {error}")),
    };
    let yaml = |name: &str| {
        Ok::<_, String>(match read(name)? {
            Some(text) => yaml::read(&text)
                .map_err(|error| format!("{name}: {}", error.message))?
                .as_ref()
                .map_or(Value::Null, authored),
            None => Value::Null,
        })
    };
    let questions = read(QUESTION_FILE)?
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .unwrap_or(Value::Null);
    Ok(json!({
        "ontology": yaml("ontology.yaml")?,
        "mappings": yaml("mappings.yaml")?,
        "questions": questions,
    }))
}

/// A node of the file as JSON. A word without quotes is a boolean or a number where it reads as one.
fn find_named(items: &Value, name: &str) -> Option<Value> {
    items
        .as_array()?
        .iter()
        .find(|item| item["name"] == name)
        .cloned()
}

fn authored(node: &yaml::Node) -> Value {
    match &node.value {
        yaml::Value::Scalar(scalar) if !scalar.quoted => {
            serde_json::from_str::<Value>(&scalar.text)
                .ok()
                .filter(|value| value.is_boolean() || value.is_number())
                .unwrap_or_else(|| Value::from(scalar.text.as_str()))
        }
        yaml::Value::Scalar(scalar) => Value::from(scalar.text.as_str()),
        yaml::Value::Seq(items) => items.iter().map(authored).collect(),
        yaml::Value::Map(entries) => Value::Object(
            entries
                .iter()
                .map(|entry| (entry.key.clone(), authored(&entry.value)))
                .collect(),
        ),
    }
}

/// The size and time of each project file, to notice a change.
fn stamp(project_dir: &Path) -> Stamp {
    let mut files = vec![
        project_dir.join("ontology.yaml"),
        project_dir.join("ontology.lock.json"),
        project_dir.join("mappings.yaml"),
        project_dir.join("tables.yaml"),
    ];
    if let Ok(entries) = fs::read_dir(project_dir.join("data")) {
        files.extend(entries.flatten().map(|entry| entry.path()));
    }
    files.sort();
    files
        .into_iter()
        .filter_map(|path| {
            let metadata = fs::metadata(&path).ok()?;
            Some((path, metadata.len(), metadata.modified().ok()))
        })
        .collect()
}

fn relation_targets(schema: &Schema, class: &str) -> BTreeMap<String, String> {
    query::class(schema, class)
        .map(|info| {
            info.relations
                .into_iter()
                .map(|relation| (relation.name, relation.target))
                .collect()
        })
        .unwrap_or_default()
}

/// What a record is called on screen: its `name` or `title`, or else its ID.
fn label(record: &Record) -> &str {
    ["name", "title"]
        .iter()
        .find_map(|key| record.attrs.get(key).and_then(Value::as_str))
        .unwrap_or(&record.id)
}

fn matches(record: &Record, needle: &str) -> bool {
    let contains = |text: &str| text.to_lowercase().contains(needle);
    contains(&record.id)
        || record.attrs.iter().any(|(_, value)| match value {
            Value::String(text) => contains(text),
            other => contains(&other.to_string()),
        })
}

fn class_json(schema: &Schema, info: ClassInfo, count: usize) -> Value {
    let find = |name: &str| schema.classes.iter().find(|class| class.name.value == name);
    let metric_digest = |owner: &str, name: &str| {
        let metric = find(owner)?.metrics.iter().find(|m| m.name.value == name)?;
        Some(canon::metric_digest(metric))
    };
    json!({
        "owner": info.owned_by,
        "review": info.review,
        "digest": find(&info.name).map(canon::class_digest),
        "name": info.name,
        "description": info.description,
        "parent": info.parent,
        "abstract": info.is_abstract,
        "synonyms": info.synonyms,
        "count": count,
        "attributes": info.attributes.iter().map(|item| json!({
            "name": item.name,
            "type": item.ty,
            "required": item.required,
            "unique": item.unique,
            "many": item.many,
            "unit": item.unit,
            "pattern": item.pattern,
            "min": item.min.as_ref().map(|number| number.text.clone()),
            "max": item.max.as_ref().map(|number| number.text.clone()),
            "description": item.description,
        })).collect::<Vec<_>>(),
        "relations": info.relations.iter().map(|item| json!({
            "name": item.name,
            "target": item.target,
            "required": item.required,
            "many": item.many,
            "description": item.description,
        })).collect::<Vec<_>>(),
        "metrics": info.metrics.iter().map(|item| json!({
            "name": item.name,
            "definition": item.definition(),
            "owner": item.owned_by,
            "review": item.review,
            "digest": metric_digest(&item.owner, &item.name),
            "synonyms": item.synonyms,
            "description": item.description,
        })).collect::<Vec<_>>(),
    })
}

impl Loaded {
    fn record(&self, class: &str, id: &str) -> Option<&Record> {
        self.records
            .get(class)?
            .records
            .get(id)
            .filter(|record| !record.deleted)
    }

    fn live(&self) -> impl Iterator<Item = &Record> {
        self.records.values().flat_map(Replay::live_records)
    }

    fn class_position(&self, class: &str) -> u32 {
        self.classes
            .binary_search_by(|name| name.as_str().cmp(class))
            .map_or(u32::MAX, |position| position as u32)
    }

    /// The links from a record to live records, by relation name and ID.
    fn outgoing(&self, record: &Record) -> Vec<Link> {
        let (Some(schema), Some(targets)) =
            (self.project.schema(), self.targets.get(&record.class))
        else {
            return Vec::new();
        };
        let mut links = Vec::new();
        for (relation, ids) in record.relations.iter() {
            let Some(expected) = targets.get(relation) else {
                continue;
            };
            for id in ids {
                if let TargetResolution::Live { class } =
                    resolve_target(schema, &self.records, expected, id)
                {
                    links.push((relation.to_string(), (class, id.clone())));
                }
            }
        }
        links
    }

    fn index_links(&mut self) {
        let mut incoming: HashMap<(u32, Box<str>), Vec<Source>> = HashMap::new();
        let mut relations: Vec<String> = Vec::new();
        let mut link_counts: BTreeMap<String, usize> = BTreeMap::new();
        for record in self.live() {
            for (relation, (class, id)) in self.outgoing(record) {
                let position = relations
                    .iter()
                    .position(|name| *name == relation)
                    .unwrap_or_else(|| {
                        relations.push(relation.clone());
                        relations.len() - 1
                    });
                incoming
                    .entry((self.class_position(&class), id.into()))
                    .or_default()
                    .push(Source {
                        class: self.class_position(&record.class),
                        relation: position as u32,
                        id: record.id.as_str().into(),
                    });
                *link_counts.entry(relation).or_default() += 1;
            }
        }
        self.incoming = incoming;
        self.relations = relations;
        self.link_counts = link_counts;
    }

    fn incoming<'a>(&'a self, key: &Key) -> impl Iterator<Item = Link> + 'a {
        self.incoming
            .get(&(self.class_position(&key.0), key.1.as_str().into()))
            .into_iter()
            .flatten()
            .map(|source| {
                (
                    self.relations[source.relation as usize].clone(),
                    (
                        self.classes[source.class as usize].clone(),
                        source.id.to_string(),
                    ),
                )
            })
    }

    fn node(&self, key: &Key) -> Value {
        let text = self.record(&key.0, &key.1).map_or(key.1.as_str(), label);
        json!({ "class": key.0, "id": key.1, "label": text })
    }

    fn project_summary(&self) -> Value {
        let schema = self.project.schema();
        let classes: Vec<Value> = schema
            .map(|schema| {
                query::classes(schema)
                    .iter()
                    .filter_map(|name| {
                        let count = self
                            .records
                            .get(name)
                            .map_or(0, |state| state.live_records().count());
                        Some(class_json(schema, query::class(schema, name).ok()?, count))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let enums: Vec<Value> = schema
            .map(|schema| {
                query::enums(schema)
                    .into_iter()
                    .zip(&schema.enums)
                    .map(|(item, written)| {
                        json!({
                            "name": item.name,
                            "description": item.description,
                            "values": item.values,
                            "owner": item.owned_by,
                            "review": item.review,
                            "digest": canon::enum_digest(written),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        json!({
            "name": schema.map(|schema| schema.name.as_ref().map(|name| name.value.as_str())),
            "errors": self.project.report().has_errors(),
            "record_error": self.record_error,
            "classes": classes,
            "enums": enums,
            "relations": self.link_counts,
            "records": self.live().count(),
            "links": self.link_counts.values().sum::<usize>(),
        })
    }

    fn page(
        &self,
        class: Option<&str>,
        hidden: &HashSet<&str>,
        search: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Value {
        let needle = search.map(str::to_lowercase);
        let mut total = 0;
        let mut rows = Vec::new();
        for record in self
            .live()
            .filter(|record| class.is_none_or(|class| record.class == class))
            .filter(|record| !hidden.contains(record.class.as_str()))
            .filter(|record| {
                needle
                    .as_deref()
                    .is_none_or(|needle| matches(record, needle))
            })
        {
            if total >= offset && rows.len() < limit {
                let mut row = json!(query_record(record, BTreeMap::new()));
                row["label"] = json!(label(record));
                rows.push(row);
            }
            total += 1;
        }
        json!({ "total": total, "rows": rows })
    }

    fn detail(&self, class: &str, id: &str) -> Option<Value> {
        let record = self.record(class, id)?;
        let key = (class.to_string(), id.to_string());
        // Each side lists a few records per relation and counts them all.
        let side =
            |links: &mut dyn Iterator<Item = Link>| -> (Vec<Value>, BTreeMap<String, usize>) {
                let mut shown = Vec::new();
                let mut counts: BTreeMap<String, usize> = BTreeMap::new();
                for (relation, other) in links {
                    let count = counts.entry(relation.clone()).or_default();
                    *count += 1;
                    if *count <= LINKS_SHOWN {
                        let mut node = self.node(&other);
                        node["relation"] = json!(relation);
                        shown.push(node);
                    }
                }
                (shown, counts)
            };
        let (out, out_counts) = side(&mut self.outgoing(record).into_iter());
        let (linked_from, in_counts) = side(&mut self.incoming(&key));
        Some(json!({
            "record": query_record(record, BTreeMap::new()),
            "label": label(record),
            "out": out,
            "in": linked_from,
            "out_counts": out_counts,
            "in_counts": in_counts,
        }))
    }

    /// The nodes, and the links that join two of them, with the ends given as node positions.
    fn graph(&self, keys: &[Key], total: usize) -> Value {
        let position: HashMap<&Key, usize> = keys.iter().zip(0..).collect();
        let mut edges = Vec::new();
        for (from, key) in keys.iter().enumerate() {
            let Some(record) = self.record(&key.0, &key.1) else {
                continue;
            };
            for (relation, target) in self.outgoing(record) {
                if let Some(to) = position.get(&target) {
                    edges.push(json!({ "from": from, "to": to, "relation": relation }));
                }
            }
        }
        json!({
            "nodes": keys.iter().map(|key| self.node(key)).collect::<Vec<_>>(),
            "edges": edges,
            "total": total,
        })
    }

    /// The records one link away, in either direction.
    fn linked<'a>(&'a self, key: &Key) -> impl Iterator<Item = Key> + 'a {
        self.record(&key.0, &key.1)
            .map(|record| self.outgoing(record))
            .unwrap_or_default()
            .into_iter()
            .chain(self.incoming(key))
            .map(|(_, other)| other)
    }

    /// A bounded part of the project. It takes one record of each class in turn, each with a few of
    /// its neighbours, so that the sample shows links and not only loose nodes.
    fn sample(&self, search: Option<&str>, hidden: &HashSet<&str>, limit: usize) -> Value {
        let needle = search.map(str::to_lowercase);
        let shown = |class: &str| !hidden.contains(class);
        let total = self.live().filter(|record| shown(&record.class)).count();
        let mut lists: Vec<_> = self
            .records
            .iter()
            .filter(|(class, _)| shown(class))
            .map(|(_, state)| {
                state.live_records().filter(|record| {
                    needle
                        .as_deref()
                        .is_none_or(|needle| matches(record, needle))
                })
            })
            .collect();
        let mut keys = Vec::new();
        let mut seen: HashSet<Key> = HashSet::new();
        let mut found = true;
        while found && keys.len() < limit {
            found = false;
            for list in &mut lists {
                let Some(record) = list.next() else { continue };
                found = true;
                let key = (record.class.clone(), record.id.clone());
                let neighbours = self.linked(&key).filter(|other| shown(&other.0)).take(5);
                for next in std::iter::once(key.clone()).chain(neighbours) {
                    if keys.len() < limit && seen.insert(next.clone()) {
                        keys.push(next.clone());
                    }
                }
            }
        }
        self.graph(&keys, total)
    }

    fn neighbors(&self, class: &str, id: &str, limit: usize) -> Option<Value> {
        self.record(class, id)?;
        let center = (class.to_string(), id.to_string());
        let mut seen = HashSet::from([center.clone()]);
        let mut keys = vec![center.clone()];
        for other in self.linked(&center) {
            if keys.len() < limit && seen.insert(other.clone()) {
                keys.push(other);
            }
        }
        let total = keys.len();
        Some(self.graph(&keys, total))
    }

    /// The questions, run as `lattice test` runs them, but without an index.
    fn questions(&self, project_dir: &Path) -> Result<Value, String> {
        let file = project_dir.join(QUESTION_FILE);
        let Some(schema) = self.project.schema().filter(|_| file.exists()) else {
            return Ok(json!({ "passed": true, "questions": [] }));
        };
        let classes: Vec<Value> = serde_json::from_str::<Value>(
            &fs::read_to_string(&file).map_err(|error| error.to_string())?,
        )
        .ok()
        .and_then(|suite| suite["questions"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .map(|item| item["query"]["class"].clone())
        .collect();
        let report = run_suite(project_dir, schema, &file, None)?;
        let mut value = serde_json::to_value(report).map_err(|error| error.to_string())?;
        for (index, class) in classes.into_iter().enumerate() {
            value["questions"][index]["class"] = class;
        }
        Ok(value)
    }

    /// Probable duplicates: of one attribute of a class, or else of every unique text attribute.
    fn duplicates(&self, class: Option<&str>, by: Option<&str>) -> Value {
        let mut groups = Vec::new();
        if let Some(schema) = self.project.schema() {
            let by: Vec<String> = by.iter().map(|name| (*name).to_string()).collect();
            let classes = match class {
                Some(class) => vec![class],
                None => schema
                    .classes
                    .iter()
                    .map(|c| c.name.value.as_str())
                    .collect(),
            };
            for asked in classes {
                // A class with no unique text attribute has nothing to compare.
                let found = find_duplicates(schema, &self.records, asked, &by).unwrap_or_default();
                // Without a class, each subclass is asked about on its own.
                groups.extend(
                    found
                        .into_iter()
                        .filter(|group| class.is_some() || group.class == asked),
                );
            }
        }
        let total = groups.len();
        let shown: Vec<Value> = groups
            .into_iter()
            .take(DUPLICATES_SHOWN)
            .map(|group| {
                let records: Vec<Value> = group
                    .ids
                    .into_iter()
                    .map(|id| self.node(&(group.class.clone(), id)))
                    .collect();
                json!({
                    "class": group.class,
                    "attribute": group.attribute,
                    "value": group.value,
                    "records": records,
                })
            })
            .collect();
        json!({ "total": total, "groups": shown })
    }

    fn checks(&self) -> Value {
        let report = self.project.report();
        let design: Vec<Value> = report
            .diagnostics
            .iter()
            .map(|item| {
                json!({
                    "severity": item.severity().label(),
                    "code": item.code,
                    "message": item.message,
                    "line": item.pos.line,
                    "help": item.help,
                })
            })
            .collect();
        let data = self
            .project
            .schema()
            .filter(|_| self.record_error.is_none())
            .map(|schema| check_data(schema, &self.records))
            .unwrap_or_default();
        json!({
            "summary": summary(report),
            "design": design,
            "errors": data.errors,
            "warnings": data.warnings,
            "record_error": self.record_error,
        })
    }
}
