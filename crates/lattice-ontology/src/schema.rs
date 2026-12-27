//! The schema model, and the step that builds it from the YAML tree.
//!
//! This step checks the shape of the file. It reports unknown keys, missing required keys,
//! and values of the wrong kind, such as text where a true or false is expected. What the
//! values mean, such as whether a named class exists, is checked later, in `check.rs`.

use std::path::{Component, Path};
use std::sync::OnceLock;

use regex::Regex;

use crate::diagnostic::{Diagnostic, Pos};
use crate::names::closest;
use crate::yaml::{Entry, Node, Value};

/// A value, with the position and length of the text it was written as.
#[derive(Debug, Clone, PartialEq)]
pub struct Spanned<T> {
    pub value: T,
    pub pos: Pos,
    pub len: usize,
}

pub type Text = Spanned<String>;

/// A number as written. `integer` is true for a whole number. Numbers are compared exactly, from
/// their digits, so that bounds such as 9007199254740993 and 9007199254740992 are never taken for
/// equal values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Number {
    pub text: String,
    pub integer: bool,
    /// True for a number below zero. Zero is never negative.
    negative: bool,
    /// The significant digits, without leading or trailing zeros. Empty for zero.
    digits: String,
    /// The decimal point's place: the number is 0.<digits> times ten to the power `point`.
    point: i64,
}

impl Number {
    /// Whether the exact decimal value has no fractional part.
    pub(crate) fn is_integer_value(&self) -> bool {
        self.digits.is_empty() || self.point >= self.digits.len() as i64
    }

    /// A stable key for exact equality, independent of decimal spelling.
    pub(crate) fn equality_key(&self) -> String {
        if self.digits.is_empty() {
            return "0".to_string();
        }
        let sign = if self.negative { "-" } else { "" };
        let exponent = self.point - self.digits.len() as i64;
        format!("{sign}{}e{exponent}", self.digits)
    }

    /// Compares two numbers exactly.
    pub fn compare(&self, other: &Number) -> std::cmp::Ordering {
        use std::cmp::Ordering;

        let sign = |n: &Number| -> i8 {
            if n.digits.is_empty() {
                0
            } else if n.negative {
                -1
            } else {
                1
            }
        };
        let (a, b) = (sign(self), sign(other));
        if a != b {
            return a.cmp(&b);
        }
        if a == 0 {
            return Ordering::Equal;
        }
        let magnitude = self
            .point
            .cmp(&other.point)
            .then_with(|| self.digits.cmp(&other.digits));
        if a < 0 {
            magnitude.reverse()
        } else {
            magnitude
        }
    }
}

/// The schema, as far as the file describes it.
#[derive(Debug, Clone, Default)]
pub struct Schema {
    pub name: Option<Text>,
    pub version: Option<Text>,
    pub description: Option<Text>,
    pub namespace: Option<Text>,
    pub imports: Vec<Import>,
    /// Explicit correspondences recorded in the adjacent `mappings.yaml` file.
    pub mappings: Vec<Mapping>,
    pub enums: Vec<Enum>,
    pub classes: Vec<Class>,
}

/// An entry under `imports`: a local path, a pinned Git file, a package with an ecosystem and
/// version constraint, or the older package form with a version range.
#[derive(Debug, Clone)]
pub struct Import {
    /// The local path, the file path inside a Git repository, or the package name.
    pub name: Text,
    /// The version range of the older package form. A path, Git import, or package import has none.
    pub range: Option<Text>,
    /// The Git repository URL of a pinned import.
    pub git: Option<Text>,
    /// The full commit SHA of a pinned Git import.
    pub rev: Option<Text>,
    /// The ecosystem of a package import: `pypi` or `npm`.
    pub ecosystem: Option<Text>,
    /// The version constraint of a package import.
    pub version: Option<Text>,
}

impl Import {
    /// Whether this import names a file in a Git repository.
    pub fn is_git(&self) -> bool {
        self.git.is_some()
    }

    /// Whether this import names an installed package with an ecosystem and version constraint.
    pub fn is_package(&self) -> bool {
        self.ecosystem.is_some() && self.version.is_some()
    }

    /// Whether this import uses the older package-range form that receives a migration error.
    pub fn is_legacy_package(&self) -> bool {
        self.range.is_some()
    }
}

/// A correspondence between two terms, read from `mappings.yaml`.
#[derive(Debug, Clone)]
pub struct Mapping {
    pub from: Text,
    pub to: Text,
    pub match_type: Text,
    pub evidence: Text,
}

/// Where the records of a class are in a database, read from `tables.yaml`.
#[derive(Debug, Clone)]
pub struct Table {
    /// The table or view, with its schema and database when needed, such as `crm.customers`.
    pub name: Text,
    pub id: Option<Text>,
    /// The column of an attribute, or of a relation to one record, by its name.
    pub columns: Vec<(Text, Text)>,
    /// The table of links of a relation to many records, by its name.
    pub links: Vec<(Text, LinkTable)>,
}

/// A table with one row for each link between two records.
#[derive(Debug, Clone)]
pub struct LinkTable {
    pub name: Text,
    /// The column with the id of the record that has the relation.
    pub from: Text,
    /// The column with the id of the record that it links to.
    pub to: Text,
}

impl Table {
    pub fn id_column(&self) -> &str {
        self.id.as_ref().map_or("id", |id| id.value.as_str())
    }

    /// The column of an attribute or relation, which has the same name unless the file says otherwise.
    pub fn column<'a>(&'a self, member: &'a str) -> &'a str {
        let found = self.columns.iter().find(|(name, _)| name.value == member);
        found.map_or(member, |(_, column)| column.value.as_str())
    }

    pub fn link_table(&self, relation: &str) -> Option<&LinkTable> {
        let found = self.links.iter().find(|(name, _)| name.value == relation);
        found.map(|(_, table)| table)
    }
}

/// Whether an import path has no platform-specific root or drive prefix.
pub(crate) fn is_relative_import_path(value: &str) -> bool {
    let path = Path::new(value);
    !path.has_root() && !matches!(path.components().next(), Some(Component::Prefix(_)))
}

/// Whether a path names a file inside a repository: relative, with no parent-directory step.
pub(crate) fn is_repository_path(value: &str) -> bool {
    !value.trim().is_empty()
        && is_relative_import_path(value)
        && Path::new(value)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

/// Whether a revision is a full Git commit SHA: 40 lowercase hexadecimal characters.
pub(crate) fn is_full_commit_sha(rev: &str) -> bool {
    rev.len() == 40
        && rev
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Whether a Git URL uses a transport that Lattice supports and carries no embedded credentials.
/// Git runs transport helpers for schemes such as `ext::`, and an SSH login name is not a credential,
/// so a user name is accepted only on `ssh`.
pub(crate) fn is_allowed_git_url(value: &str) -> bool {
    let Ok(url) = url::Url::parse(value) else {
        return false;
    };
    match url.scheme() {
        "https" | "http" | "git" | "file" => url.username().is_empty() && url.password().is_none(),
        "ssh" => url.password().is_none(),
        _ => false,
    }
}

/// Whether a Git URL carries a user name or password.
pub(crate) fn git_url_has_userinfo(value: &str) -> bool {
    url::Url::parse(value).is_ok_and(|url| !url.username().is_empty() || url.password().is_some())
}

#[derive(Debug, Clone)]
pub struct Enum {
    pub name: Text,
    pub iri: Option<Text>,
    pub deprecated: Option<Text>,
    pub values: Vec<EnumValue>,
    pub description: Option<Text>,
    pub owner: Option<Text>,
    pub reviewed: Option<Reviewed>,
}

/// Who last agreed with a definition, and what it said then.
#[derive(Debug, Clone)]
pub struct Reviewed {
    pub by: Text,
    pub date: Text,
    /// `canon::class_digest` and its siblings, at the time of the review.
    pub digest: Text,
}

#[derive(Debug, Clone)]
pub struct EnumValue {
    pub name: Text,
    pub iri: Option<Text>,
    pub deprecated: Option<Text>,
}

#[derive(Debug, Clone)]
pub struct Class {
    pub name: Text,
    pub iri: Option<Text>,
    pub deprecated: Option<Text>,
    pub description: Option<Text>,
    pub synonyms: Vec<Text>,
    pub examples: Vec<Text>,
    pub is_a: Option<Text>,
    pub is_abstract: Option<Spanned<bool>>,
    pub attributes: Vec<Attribute>,
    pub relations: Vec<Relation>,
    pub metrics: Vec<Metric>,
    pub owner: Option<Text>,
    pub reviewed: Option<Reviewed>,
    /// Where its records are, from the adjacent `tables.yaml` file.
    pub table: Option<Table>,
}

#[derive(Debug, Clone)]
pub struct Attribute {
    pub name: Text,
    pub iri: Option<Text>,
    pub deprecated: Option<Text>,
    pub ty: Option<Text>,
    pub required: Option<Spanned<bool>>,
    pub unique: Option<Spanned<bool>>,
    pub many: Option<Spanned<bool>>,
    pub pattern: Option<Text>,
    pub min: Option<Spanned<Number>>,
    pub max: Option<Spanned<Number>>,
    pub unit: Option<Text>,
    pub description: Option<Text>,
    pub synonyms: Vec<Text>,
    pub examples: Vec<Text>,
}

#[derive(Debug, Clone)]
pub struct Relation {
    pub name: Text,
    pub iri: Option<Text>,
    pub deprecated: Option<Text>,
    pub to: Option<Text>,
    pub many: Option<Spanned<bool>>,
    pub required: Option<Spanned<bool>>,
    pub inverse: Option<Text>,
    pub description: Option<Text>,
}

/// A total with a name, such as `revenue`, that a query of the class can ask for.
#[derive(Debug, Clone)]
pub struct Metric {
    pub name: Text,
    pub deprecated: Option<Text>,
    /// `count`, or a total such as `sum:items.price` or `revenue / count`.
    pub total: Option<Text>,
    /// The records that count, as query filters.
    pub filters: Vec<Text>,
    pub description: Option<Text>,
    pub synonyms: Vec<Text>,
    pub owner: Option<Text>,
    pub reviewed: Option<Reviewed>,
}

const TOP_KEYS: [&str; 7] = [
    "name",
    "version",
    "description",
    "namespace",
    "imports",
    "enums",
    "classes",
];
const CLASS_KEYS: [&str; 12] = [
    "description",
    "synonyms",
    "examples",
    "is_a",
    "abstract",
    "attributes",
    "relations",
    "metrics",
    "iri",
    "deprecated",
    "owner",
    "reviewed",
];
const ATTRIBUTE_KEYS: [&str; 13] = [
    "type",
    "required",
    "unique",
    "many",
    "pattern",
    "min",
    "max",
    "unit",
    "description",
    "synonyms",
    "examples",
    "iri",
    "deprecated",
];
const RELATION_KEYS: [&str; 7] = [
    "to",
    "many",
    "required",
    "inverse",
    "description",
    "iri",
    "deprecated",
];
const METRIC_KEYS: [&str; 7] = [
    "total",
    "where",
    "description",
    "synonyms",
    "deprecated",
    "owner",
    "reviewed",
];
const ENUM_KEYS: [&str; 6] = [
    "values",
    "description",
    "iri",
    "deprecated",
    "owner",
    "reviewed",
];
const ENUM_VALUE_KEYS: [&str; 3] = ["name", "iri", "deprecated"];

/// Builds the schema from the root of the tree. Problems are added to `diags`, and the build
/// goes on past them, so one run reports as many problems as it can.
pub fn build(root: Option<&Node>, diags: &mut Vec<Diagnostic>) -> Schema {
    let mut schema = Schema::default();
    let Some(root) = root else {
        diags.push(
            Diagnostic::new("LAT-E015", Pos::START, 0, "the file is empty")
                .with_help("start the file with a name, a version, and at least one class"),
        );
        return schema;
    };
    let Some(entries) = mapping(root, "the top level of the file", diags) else {
        return schema;
    };
    check_keys(entries, &TOP_KEYS, "the schema", diags);
    for entry in entries {
        match entry.key.as_str() {
            "name" => schema.name = text(entry, diags),
            "version" => schema.version = text(entry, diags),
            "description" => schema.description = text(entry, diags),
            "namespace" => schema.namespace = text(entry, diags),
            "imports" => schema.imports = imports(entry, diags),
            "enums" => schema.enums = enums(entry, diags),
            "classes" => schema.classes = classes(entry, diags),
            _ => {}
        }
    }
    for (key, hint) in [
        ("name", "add a line such as: name: shop"),
        ("version", "add a line such as: version: 0.1.0"),
        ("classes", "add at least one class under 'classes'"),
    ] {
        if !has(entries, key) {
            diags.push(
                Diagnostic::new(
                    "LAT-E015",
                    root.pos,
                    1,
                    format!("missing required key '{key}'"),
                )
                .with_help(hint),
            );
        }
    }
    schema
}

/// Builds mappings from the adjacent `mappings.yaml` file.
pub fn build_mappings(root: Option<&Node>, diags: &mut Vec<Diagnostic>) -> Vec<Mapping> {
    let Some(root) = root else {
        return Vec::new();
    };
    let Some(entries) = mapping(root, "the top level of mappings.yaml", diags) else {
        return Vec::new();
    };
    check_keys(entries, &["mappings"], "mappings.yaml", diags);
    let Some(entry) = entries.iter().find(|entry| entry.key == "mappings") else {
        diags.push(
            Diagnostic::new(
                "LAT-E015",
                root.pos,
                root.len,
                "mappings.yaml is missing the required key 'mappings'",
            )
            .with_help("add a mappings list, or remove the empty mappings.yaml file"),
        );
        return Vec::new();
    };
    let Value::Seq(items) = &entry.value.value else {
        diags.push(
            Diagnostic::new(
                "LAT-E016",
                entry.value.pos,
                entry.value.len,
                "'mappings' should be a list",
            )
            .with_help("write each mapping as a list item with from, to, match, and evidence"),
        );
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let fields = mapping(item, "a mapping", diags)?;
            check_keys(
                fields,
                &["from", "to", "match", "evidence"],
                "a mapping",
                diags,
            );
            let mut values = Vec::new();
            for key in ["from", "to", "match", "evidence"] {
                let Some(field) = fields.iter().find(|field| field.key == key) else {
                    diags.push(
                        Diagnostic::new(
                            "LAT-E015",
                            item.pos,
                            item.len,
                            format!("a mapping is missing the required key '{key}'"),
                        )
                        .with_help("provide both terms, a match type, and evidence"),
                    );
                    return None;
                };
                values.push(text(field, diags)?);
            }
            Some(Mapping {
                from: values.remove(0),
                to: values.remove(0),
                match_type: values.remove(0),
                evidence: values.remove(0),
            })
        })
        .collect()
}

/// Reads the table of each class from the adjacent `tables.yaml` file.
pub fn build_tables(root: Option<&Node>, diags: &mut Vec<Diagnostic>) -> Vec<(Text, Table)> {
    let entries = root.and_then(|root| mapping(root, "the top level of tables.yaml", diags));
    let entries = entries.unwrap_or_default();
    check_keys(entries, &["tables"], "tables.yaml", diags);
    let Some(entry) = entries.iter().find(|entry| entry.key == "tables") else {
        return Vec::new();
    };
    mapping(&entry.value, "'tables'", diags)
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| Some((key_text(entry), table(entry, diags)?)))
        .collect()
}

fn table(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Option<Table> {
    let context = format!("the table of '{}'", entry.key);
    let entries = mapping(&entry.value, &context, diags)?;
    check_keys(
        entries,
        &["table", "id", "columns", "links"],
        &context,
        diags,
    );
    let name = required_text(entry, entries, "table", &context, diags);
    let find = |key: &str| entries.iter().find(|entry| entry.key == key);
    let id = find("id").and_then(|entry| text(entry, diags));
    let columns = find("columns").and_then(|entry| mapping(&entry.value, "'columns'", diags));
    let columns = columns
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| Some((key_text(entry), text(entry, diags)?)))
        .collect();
    let links = find("links").and_then(|entry| mapping(&entry.value, "'links'", diags));
    let links = links
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| {
            let context = format!("the links of '{}'", entry.key);
            let fields = mapping(&entry.value, &context, diags)?;
            check_keys(fields, &["table", "from", "to"], &context, diags);
            let mut field = |key: &str| required_text(entry, fields, key, &context, diags);
            let (name, from, to) = (field("table"), field("from"), field("to"));
            Some((
                key_text(entry),
                LinkTable {
                    name: name?,
                    from: from?,
                    to: to?,
                },
            ))
        })
        .collect();
    Some(Table {
        name: name?,
        id,
        columns,
        links,
    })
}

fn required_text(
    owner: &Entry,
    fields: &[Entry],
    key: &str,
    context: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<Text> {
    let Some(field) = fields.iter().find(|field| field.key == key) else {
        diags.push(Diagnostic::new(
            "LAT-E015",
            owner.key_pos,
            owner.key_len,
            format!("{context} is missing the required key '{key}'"),
        ));
        return None;
    };
    text(field, diags)
}

fn imports(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Vec<Import> {
    match &entry.value.value {
        // Keep reading the old package-range form so it can receive a useful migration error.
        Value::Map(entries) => entries
            .iter()
            .map(|e| Import {
                name: key_text(e),
                range: text(e, diags),
                git: None,
                rev: None,
                ecosystem: None,
                version: None,
            })
            .collect(),
        Value::Seq(items) => items
            .iter()
            .filter_map(|item| import_entry(item, diags))
            .collect(),
        Value::Scalar(value) if value.text.is_empty() && !value.quoted => Vec::new(),
        other => {
            diags.push(
                Diagnostic::new(
                    "LAT-E016",
                    entry.value.pos,
                    entry.value.len,
                    format!(
                        "'imports' should be a list of local paths, not {}",
                        kind_name(other)
                    ),
                )
                .with_help("write imports as a list, such as: - path: ../shared/ontology.yaml"),
            );
            Vec::new()
        }
    }
}

/// One entry of the imports list: a local path, a pinned Git file with `git`, `rev`, and `path`,
/// or a package with `package`, `ecosystem`, and `version`.
fn import_entry(item: &Node, diags: &mut Vec<Diagnostic>) -> Option<Import> {
    let fields = mapping(item, "an import", diags)?;
    let is_git = fields
        .iter()
        .any(|field| field.key == "git" || field.key == "rev");
    let is_package = fields
        .iter()
        .any(|field| matches!(field.key.as_str(), "package" | "ecosystem" | "version"));
    if is_git {
        check_keys(fields, &["git", "rev", "path"], "an import", diags);
        let git = import_field(fields, item, "git", diags)?;
        let rev = import_field(fields, item, "rev", diags)?;
        let path = import_field(fields, item, "path", diags)?;
        Some(Import {
            name: path,
            range: None,
            git: Some(git),
            rev: Some(rev),
            ecosystem: None,
            version: None,
        })
    } else if is_package {
        check_keys(
            fields,
            &["package", "ecosystem", "version"],
            "an import",
            diags,
        );
        let package = import_field(fields, item, "package", diags)?;
        let ecosystem = import_field(fields, item, "ecosystem", diags)?;
        let version = import_field(fields, item, "version", diags)?;
        Some(Import {
            name: package,
            range: None,
            git: None,
            rev: None,
            ecosystem: Some(ecosystem),
            version: Some(version),
        })
    } else {
        check_keys(fields, &["path"], "an import", diags);
        let path = import_field(fields, item, "path", diags)?;
        Some(Import {
            name: path,
            range: None,
            git: None,
            rev: None,
            ecosystem: None,
            version: None,
        })
    }
}

fn import_field(
    fields: &[Entry],
    item: &Node,
    key: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<Text> {
    match fields.iter().find(|field| field.key == key) {
        Some(field) => text(field, diags),
        None => {
            diags.push(
                Diagnostic::new(
                    "LAT-E015",
                    item.pos,
                    item.len,
                    format!("an import is missing the required key '{key}'"),
                )
                .with_help(
                    "write a local import as `- path: ../shared/ontology.yaml`, a pinned import \
                     with `git`, `rev`, and `path`, or a package import with `package`, \
                     `ecosystem`, and `version`",
                ),
            );
            None
        }
    }
}

fn enums(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Vec<Enum> {
    let Some(entries) = mapping(&entry.value, "'enums'", diags) else {
        return Vec::new();
    };
    entries.iter().filter_map(|e| enum_def(e, diags)).collect()
}

fn enum_def(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Option<Enum> {
    let context = format!("enum '{}'", entry.key);
    let entries = mapping(&entry.value, &context, diags)?;
    check_keys(entries, &ENUM_KEYS, &context, diags);
    if !has(entries, "values") {
        diags.push(
            Diagnostic::new(
                "LAT-E015",
                entry.key_pos,
                entry.key_len,
                format!("missing required key 'values' in {context}"),
            )
            .with_help("add a list, such as: values: [one, two]"),
        );
    }
    let mut values = Vec::new();
    let mut description = None;
    let mut iri = None;
    let mut deprecated = None;
    let mut owner = None;
    let mut review = None;
    for e in entries {
        match e.key.as_str() {
            "values" => values = enum_values(e, diags),
            "description" => description = text(e, diags),
            "iri" => iri = text(e, diags),
            "deprecated" => deprecated = text(e, diags),
            "owner" => owner = text(e, diags),
            "reviewed" => review = reviewed(e, diags),
            _ => {}
        }
    }
    Some(Enum {
        name: key_text(entry),
        iri,
        deprecated,
        values,
        description,
        owner,
        reviewed: review,
    })
}

fn reviewed(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Option<Reviewed> {
    let fields = mapping(&entry.value, "'reviewed'", diags)?;
    check_keys(fields, &["by", "date", "digest"], "'reviewed'", diags);
    let mut field = |key: &str| match fields.iter().find(|field| field.key == key) {
        Some(field) => text(field, diags),
        None => {
            diags.push(
                Diagnostic::new(
                    "LAT-E015",
                    entry.key_pos,
                    entry.key_len,
                    format!("'reviewed' is missing the required key '{key}'"),
                )
                .with_help("remove it, and let `lattice mark-reviewed` write it"),
            );
            None
        }
    };
    let (by, date, digest) = (field("by"), field("date"), field("digest"));
    Some(Reviewed {
        by: by?,
        date: date?,
        digest: digest?,
    })
}

fn enum_values(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Vec<EnumValue> {
    let Value::Seq(items) = &entry.value.value else {
        let _ = text_list(entry, diags);
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| match &item.value {
            Value::Scalar(value) if value.text.is_empty() && !value.quoted => {
                diags.push(
                    Diagnostic::new(
                        "LAT-E015",
                        item.pos,
                        item.len,
                        "an item in 'values' has no value",
                    )
                    .with_help("give the item a value, or remove the dash"),
                );
                None
            }
            Value::Scalar(value) => Some(EnumValue {
                name: Text {
                    value: value.text.clone(),
                    pos: item.pos,
                    len: item.len,
                },
                iri: None,
                deprecated: None,
            }),
            Value::Map(fields) => {
                check_keys(fields, &ENUM_VALUE_KEYS, "an enum value", diags);
                let name = fields.iter().find(|field| field.key == "name");
                let Some(name) = name.and_then(|field| text(field, diags)) else {
                    diags.push(
                        Diagnostic::new(
                            "LAT-E015",
                            item.pos,
                            item.len,
                            "an enum value with metadata is missing the required key 'name'",
                        )
                        .with_help("write the value's name alongside its iri or deprecation note"),
                    );
                    return None;
                };
                let iri = fields
                    .iter()
                    .find(|field| field.key == "iri")
                    .and_then(|field| text(field, diags));
                let deprecated = fields
                    .iter()
                    .find(|field| field.key == "deprecated")
                    .and_then(|field| text(field, diags));
                Some(EnumValue {
                    name,
                    iri,
                    deprecated,
                })
            }
            other => {
                let message = format!(
                    "the items in 'values' should be text, not {}",
                    kind_name(other)
                );
                diags.push(
                    Diagnostic::new("LAT-E016", item.pos, item.len, message)
                        .with_help(hint_for("text")),
                );
                None
            }
        })
        .collect()
}

fn classes(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Vec<Class> {
    let Some(entries) = mapping(&entry.value, "'classes'", diags) else {
        return Vec::new();
    };
    if entries.is_empty() {
        diags.push(
            Diagnostic::new(
                "LAT-E015",
                entry.key_pos,
                entry.key_len,
                "'classes' lists no classes",
            )
            .with_help("add at least one class, such as: Customer, with a description"),
        );
        return Vec::new();
    }
    entries.iter().filter_map(|e| class_def(e, diags)).collect()
}

fn class_def(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Option<Class> {
    let context = format!("class '{}'", entry.key);
    let entries = mapping(&entry.value, &context, diags)?;
    check_keys(entries, &CLASS_KEYS, &context, diags);
    let mut class = Class {
        name: key_text(entry),
        iri: None,
        deprecated: None,
        description: None,
        synonyms: Vec::new(),
        examples: Vec::new(),
        is_a: None,
        is_abstract: None,
        attributes: Vec::new(),
        relations: Vec::new(),
        metrics: Vec::new(),
        owner: None,
        reviewed: None,
        table: None,
    };
    for e in entries {
        match e.key.as_str() {
            "description" => class.description = text(e, diags),
            "synonyms" => class.synonyms = text_list(e, diags),
            "examples" => class.examples = text_list(e, diags),
            "is_a" => class.is_a = text(e, diags),
            "abstract" => class.is_abstract = flag(e, diags),
            "attributes" => class.attributes = attributes(e, diags),
            "relations" => class.relations = relations(e, diags),
            "metrics" => class.metrics = metrics(e, diags),
            "iri" => class.iri = text(e, diags),
            "deprecated" => class.deprecated = text(e, diags),
            "owner" => class.owner = text(e, diags),
            "reviewed" => class.reviewed = reviewed(e, diags),
            _ => {}
        }
    }
    Some(class)
}

fn attributes(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Vec<Attribute> {
    let Some(entries) = mapping(&entry.value, "'attributes'", diags) else {
        return Vec::new();
    };
    entries.iter().filter_map(|e| attribute(e, diags)).collect()
}

fn attribute(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Option<Attribute> {
    let context = format!("attribute '{}'", entry.key);
    let entries = mapping(&entry.value, &context, diags)?;
    check_keys(entries, &ATTRIBUTE_KEYS, &context, diags);
    if !has(entries, "type") {
        diags.push(
            Diagnostic::new(
                "LAT-E015",
                entry.key_pos,
                entry.key_len,
                format!("missing required key 'type' in {context}"),
            )
            .with_help("add a line such as: type: string"),
        );
    }
    let mut attribute = Attribute {
        name: key_text(entry),
        iri: None,
        deprecated: None,
        ty: None,
        required: None,
        unique: None,
        many: None,
        pattern: None,
        min: None,
        max: None,
        unit: None,
        description: None,
        synonyms: Vec::new(),
        examples: Vec::new(),
    };
    for e in entries {
        match e.key.as_str() {
            "type" => attribute.ty = text(e, diags),
            "required" => attribute.required = flag(e, diags),
            "unique" => attribute.unique = flag(e, diags),
            "many" => attribute.many = flag(e, diags),
            "pattern" => attribute.pattern = text(e, diags),
            "min" => attribute.min = number(e, diags),
            "max" => attribute.max = number(e, diags),
            "unit" => attribute.unit = text(e, diags),
            "description" => attribute.description = text(e, diags),
            "synonyms" => attribute.synonyms = text_list(e, diags),
            "examples" => attribute.examples = text_list(e, diags),
            "iri" => attribute.iri = text(e, diags),
            "deprecated" => attribute.deprecated = text(e, diags),
            _ => {}
        }
    }
    Some(attribute)
}

fn relations(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Vec<Relation> {
    let Some(entries) = mapping(&entry.value, "'relations'", diags) else {
        return Vec::new();
    };
    entries.iter().filter_map(|e| relation(e, diags)).collect()
}

fn relation(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Option<Relation> {
    let context = format!("relation '{}'", entry.key);
    let entries = mapping(&entry.value, &context, diags)?;
    check_keys(entries, &RELATION_KEYS, &context, diags);
    if !has(entries, "to") {
        diags.push(
            Diagnostic::new(
                "LAT-E015",
                entry.key_pos,
                entry.key_len,
                format!("missing required key 'to' in {context}"),
            )
            .with_help("add a line such as: to: Customer"),
        );
    }
    let mut relation = Relation {
        name: key_text(entry),
        iri: None,
        deprecated: None,
        to: None,
        many: None,
        required: None,
        inverse: None,
        description: None,
    };
    for e in entries {
        match e.key.as_str() {
            "to" => relation.to = text(e, diags),
            "many" => relation.many = flag(e, diags),
            "required" => relation.required = flag(e, diags),
            "inverse" => relation.inverse = text(e, diags),
            "description" => relation.description = text(e, diags),
            "iri" => relation.iri = text(e, diags),
            "deprecated" => relation.deprecated = text(e, diags),
            _ => {}
        }
    }
    Some(relation)
}

fn metrics(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Vec<Metric> {
    let Some(entries) = mapping(&entry.value, "'metrics'", diags) else {
        return Vec::new();
    };
    entries.iter().filter_map(|e| metric(e, diags)).collect()
}

fn metric(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Option<Metric> {
    let context = format!("metric '{}'", entry.key);
    let entries = mapping(&entry.value, &context, diags)?;
    check_keys(entries, &METRIC_KEYS, &context, diags);
    if !has(entries, "total") {
        diags.push(
            Diagnostic::new(
                "LAT-E015",
                entry.key_pos,
                entry.key_len,
                format!("missing required key 'total' in {context}"),
            )
            .with_help("add a line such as: total: sum:price"),
        );
    }
    let mut metric = Metric {
        name: key_text(entry),
        deprecated: None,
        total: None,
        filters: Vec::new(),
        description: None,
        synonyms: Vec::new(),
        owner: None,
        reviewed: None,
    };
    for e in entries {
        match e.key.as_str() {
            "total" => metric.total = text(e, diags),
            "where" => metric.filters = text_list(e, diags),
            "description" => metric.description = text(e, diags),
            "synonyms" => metric.synonyms = text_list(e, diags),
            "deprecated" => metric.deprecated = text(e, diags),
            "owner" => metric.owner = text(e, diags),
            "reviewed" => metric.reviewed = reviewed(e, diags),
            _ => {}
        }
    }
    Some(metric)
}

/// A node that must be a mapping. An empty value counts as an empty mapping.
fn mapping<'a>(node: &'a Node, what: &str, diags: &mut Vec<Diagnostic>) -> Option<&'a [Entry]> {
    match &node.value {
        Value::Map(entries) => Some(entries.as_slice()),
        Value::Scalar(s) if s.text.is_empty() && !s.quoted => Some(&[] as &[Entry]),
        other => {
            diags.push(
                Diagnostic::new(
                    "LAT-E016",
                    node.pos,
                    node.len,
                    format!(
                        "{what} should be a mapping of keys, not {}",
                        kind_name(other)
                    ),
                )
                .with_help(hint_for("a mapping")),
            );
            None
        }
    }
}

/// Text. A quoted or plain scalar is accepted; a list or mapping is not.
fn text(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Option<Text> {
    match &entry.value.value {
        Value::Scalar(s) if s.text.is_empty() && !s.quoted => {
            missing_value(entry, diags);
            None
        }
        Value::Scalar(s) => Some(spanned(&entry.value, s.text.clone())),
        other => {
            wrong_kind(entry, "text", kind_name(other), diags);
            None
        }
    }
}

/// A list of text. An empty value counts as an empty list.
fn text_list(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Vec<Text> {
    match &entry.value.value {
        Value::Seq(items) => items
            .iter()
            .filter_map(|item| match &item.value {
                Value::Scalar(s) if s.text.is_empty() && !s.quoted => {
                    diags.push(
                        Diagnostic::new(
                            "LAT-E015",
                            item.pos,
                            item.len,
                            format!("an item in '{}' has no value", entry.key),
                        )
                        .with_help("give the item a value, or remove the dash"),
                    );
                    None
                }
                Value::Scalar(s) => Some(spanned(item, s.text.clone())),
                other => {
                    diags.push(
                        Diagnostic::new(
                            "LAT-E016",
                            item.pos,
                            item.len,
                            format!(
                                "the items in '{}' should be text, not {}",
                                entry.key,
                                kind_name(other)
                            ),
                        )
                        .with_help(hint_for("text")),
                    );
                    None
                }
            })
            .collect(),
        Value::Scalar(s) if s.text.is_empty() && !s.quoted => Vec::new(),
        other => {
            wrong_kind(entry, "a list", kind_name(other), diags);
            Vec::new()
        }
    }
}

/// `true` or `false`, written without quotes.
fn flag(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Option<Spanned<bool>> {
    match &entry.value.value {
        Value::Scalar(s) if s.text.is_empty() && !s.quoted => {
            missing_value(entry, diags);
            None
        }
        Value::Scalar(s) if !s.quoted && (s.text == "true" || s.text == "false") => {
            Some(spanned(&entry.value, s.text == "true"))
        }
        Value::Scalar(s) => {
            diags.push(
                Diagnostic::new(
                    "LAT-E016",
                    entry.value.pos,
                    entry.value.len,
                    format!(
                        "'{}' should be true or false, but it is '{}'",
                        entry.key, s.text
                    ),
                )
                .with_help(hint_for("true or false")),
            );
            None
        }
        other => {
            wrong_kind(entry, "true or false", kind_name(other), diags);
            None
        }
    }
}

/// A whole number or a decimal, written without quotes.
fn number(entry: &Entry, diags: &mut Vec<Diagnostic>) -> Option<Spanned<Number>> {
    match &entry.value.value {
        Value::Scalar(s) if s.text.is_empty() && !s.quoted => {
            missing_value(entry, diags);
            None
        }
        Value::Scalar(s) => match parse_number(&s.text) {
            Ok(number) if !s.quoted => Some(spanned(&entry.value, number)),
            Err(NumberError::ExponentTooLarge) => {
                diags.push(
                    Diagnostic::new(
                        "LAT-E016",
                        entry.value.pos,
                        entry.value.len,
                        format!(
                            "'{}' is '{}', whose exponent is too large to compare",
                            entry.key, s.text
                        ),
                    )
                    .with_help("write the number in ordinary digits, such as 1000000"),
                );
                None
            }
            _ => {
                diags.push(
                    Diagnostic::new(
                        "LAT-E016",
                        entry.value.pos,
                        entry.value.len,
                        format!("'{}' should be a number, but it is '{}'", entry.key, s.text),
                    )
                    .with_help(hint_for("a number")),
                );
                None
            }
        },
        other => {
            wrong_kind(entry, "a number", kind_name(other), diags);
            None
        }
    }
}

/// Why a written number cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NumberError {
    NotANumber,
    ExponentTooLarge,
}

/// Reads a number exactly: an optional sign, digits, an optional fraction, and an optional
/// exponent. Words such as `inf` and `NaN` are not numbers. Only ASCII digits are accepted.
pub(crate) fn parse_number(text: &str) -> Result<Number, NumberError> {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern = PATTERN.get_or_init(|| {
        Regex::new(r"^[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?$")
            .expect("the number pattern is valid")
    });
    if !pattern.is_match(text) {
        return Err(NumberError::NotANumber);
    }
    let integer = !text.contains(['.', 'e', 'E']);
    let (negative, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
        Some(i) => {
            let exponent: i64 = unsigned[i + 1..]
                .parse()
                .map_err(|_| NumberError::ExponentTooLarge)?;
            (&unsigned[..i], exponent)
        }
        None => (unsigned, 0),
    };
    let (int_part, frac_part) = match mantissa.find('.') {
        Some(i) => (&mantissa[..i], &mantissa[i + 1..]),
        None => (mantissa, ""),
    };
    let all_digits = format!("{int_part}{frac_part}");
    let significant = all_digits.trim_start_matches('0');
    let digits = significant.trim_end_matches('0').to_string();
    if digits.is_empty() {
        return Ok(Number {
            text: text.to_string(),
            integer,
            negative: false,
            digits,
            point: 0,
        });
    }
    let leading_zeros = (all_digits.len() - significant.len()) as i64;
    let point = (int_part.len() as i64)
        .checked_add(exponent)
        .and_then(|p| p.checked_sub(leading_zeros))
        .ok_or(NumberError::ExponentTooLarge)?;
    Ok(Number {
        text: text.to_string(),
        integer,
        negative,
        digits,
        point,
    })
}

/// Checks that every key in a mapping is one the schema allows, and suggests the closest one.
fn check_keys(entries: &[Entry], allowed: &[&str], context: &str, diags: &mut Vec<Diagnostic>) {
    for entry in entries {
        if allowed.contains(&entry.key.as_str()) {
            continue;
        }
        let diagnostic = Diagnostic::new(
            "LAT-E017",
            entry.key_pos,
            entry.key_len,
            format!("unknown key '{}' in {context}", entry.key),
        );
        let diagnostic = match closest(&entry.key, allowed.iter().copied()) {
            Some(suggestion) => diagnostic.with_help(format!("did you mean '{suggestion}'?")),
            None => {
                diagnostic.with_help(format!("the keys allowed here are: {}", allowed.join(", ")))
            }
        };
        diags.push(diagnostic);
    }
}

fn has(entries: &[Entry], key: &str) -> bool {
    entries.iter().any(|e| e.key == key)
}

fn spanned<T>(node: &Node, value: T) -> Spanned<T> {
    Spanned {
        value,
        pos: node.pos,
        len: node.len,
    }
}

fn key_text(entry: &Entry) -> Text {
    Spanned {
        value: entry.key.clone(),
        pos: entry.key_pos,
        len: entry.key_len,
    }
}

fn kind_name(value: &Value) -> &'static str {
    match value {
        Value::Scalar(_) => "text",
        Value::Seq(_) => "a list",
        Value::Map(_) => "a mapping",
    }
}

fn hint_for(expected: &str) -> &'static str {
    match expected {
        "true or false" => "write true or false, without quotes",
        "a number" => "write a number such as 0 or 2.5, without quotes",
        "a list" => "write a list such as [one, two], or one item per line starting with '-'",
        "a mapping" => "write the keys indented under it, as 'key: value'",
        _ => "write it as text",
    }
}

fn wrong_kind(entry: &Entry, expected: &str, found: &str, diags: &mut Vec<Diagnostic>) {
    diags.push(
        Diagnostic::new(
            "LAT-E016",
            entry.value.pos,
            entry.value.len,
            format!("'{}' should be {expected}, not {found}", entry.key),
        )
        .with_help(hint_for(expected)),
    );
}

fn missing_value(entry: &Entry, diags: &mut Vec<Diagnostic>) {
    diags.push(
        Diagnostic::new(
            "LAT-E015",
            entry.key_pos,
            entry.key_len,
            format!("'{}' has no value", entry.key),
        )
        .with_help("give it a value, or remove the line"),
    );
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use super::{parse_number, Number, NumberError};

    fn number(text: &str) -> Number {
        parse_number(text).unwrap_or_else(|e| panic!("{text} should be a number: {e:?}"))
    }

    #[test]
    fn numbers_are_whole_or_decimal() {
        assert!(number("0").integer);
        assert!(!number("2.5").integer);
        assert!(!number("1e3").integer);
        assert!(number("1.0").is_integer_value());
        assert!(number("1e3").is_integer_value());
        assert!(!number("1.5").is_integer_value());
        assert_eq!(parse_number("abc"), Err(NumberError::NotANumber));
        assert_eq!(parse_number("inf"), Err(NumberError::NotANumber));
        assert_eq!(parse_number(""), Err(NumberError::NotANumber));
        assert_eq!(parse_number("٣"), Err(NumberError::NotANumber));
    }

    #[test]
    fn comparisons_are_exact_beyond_float_precision() {
        assert_eq!(
            number("9007199254740993").compare(&number("9007199254740992")),
            Ordering::Greater
        );
        assert_eq!(
            number("0.10000000000000000002").compare(&number("0.1")),
            Ordering::Greater
        );
    }

    #[test]
    fn comparisons_respect_sign_size_and_exponent() {
        assert_eq!(number("-1").compare(&number("0")), Ordering::Less);
        assert_eq!(number("-5").compare(&number("-10")), Ordering::Greater);
        assert_eq!(number("1e3").compare(&number("999")), Ordering::Greater);
        assert_eq!(number("100").compare(&number("1e2")), Ordering::Equal);
        assert_eq!(number("0.001").compare(&number("1e-3")), Ordering::Equal);
        assert_eq!(number("-0").compare(&number("0.000")), Ordering::Equal);
        assert_eq!(number("+3").compare(&number("3")), Ordering::Equal);
    }

    #[test]
    fn an_exponent_too_large_to_hold_is_reported() {
        assert_eq!(
            parse_number("1e99999999999999999999"),
            Err(NumberError::ExponentTooLarge)
        );
    }
}
