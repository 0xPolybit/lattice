//! `lattice add`: adds a class, an attribute, or a relation to ontology.yaml.
//!
//! The change is made as text, on the lines where the new item belongs, so comments and the rest
//! of the file stay as they were. A class, or a section, written on one line is refused, with a
//! hint. Before anything is written, the new text is read back, and it must be the old design
//! with the new item added.

use std::fmt;
use std::path::Path;

use crate::canon::{fingerprint, text_value};
use crate::check::BUILT_IN_TYPES;
use crate::diagnostic::Pos;
use crate::files::{link_problem, write_file_atomic};
use crate::names::{closest, is_camel_case, is_reserved, is_snake_case};
use crate::report::{
    load_bytes, load_file_bytes, load_text, read_contents, too_large_report, Contents, Report,
};
use crate::schema::{Attribute, Class, Import, Relation, Schema, Spanned, Text};

/// What `add` is asked to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A new class, with no members yet.
    Class { name: String },
    /// A new attribute in an existing class.
    Attribute { class: String, spec: AttributeSpec },
    /// A new relation in an existing class.
    Relation { class: String, spec: RelationSpec },
}

/// An attribute, written as `name:type`, with the flags `required`, `unique`, and `many` after
/// it when wanted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeSpec {
    pub name: String,
    pub ty: String,
    pub required: bool,
    pub unique: bool,
    pub many: bool,
}

impl AttributeSpec {
    /// Reads a spec such as `total:decimal:required`.
    pub fn parse(text: &str) -> Result<Self, AddError> {
        let parts: Vec<&str> = text.split(':').collect();
        if parts.len() < 2 || parts[0].is_empty() || parts[1].is_empty() {
            return Err(bad_spec(
                text,
                "write it as name:type, such as total:decimal:required",
            ));
        }
        let mut spec = AttributeSpec {
            name: parts[0].to_string(),
            ty: parts[1].to_string(),
            required: false,
            unique: false,
            many: false,
        };
        for flag in &parts[2..] {
            let seen = match *flag {
                "required" => &mut spec.required,
                "unique" => &mut spec.unique,
                "many" => &mut spec.many,
                other => {
                    return Err(bad_spec(
                        text,
                        &format!(
                            "'{other}' is not a flag. The flags are required, unique, and many"
                        ),
                    ))
                }
            };
            if *seen {
                return Err(bad_spec(text, &format!("the flag '{flag}' is given twice")));
            }
            *seen = true;
        }
        Ok(spec)
    }
}

/// A relation, written as `name:Target:one` or `name:Target:many`, with `:required` after it when
/// wanted. A target that names a package keeps its colon, as in `name:schema-core:Party:one`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationSpec {
    pub name: String,
    pub target: String,
    pub many: bool,
    pub required: bool,
}

impl RelationSpec {
    /// Reads a spec such as `customer:Customer:one:required`.
    pub fn parse(text: &str) -> Result<Self, AddError> {
        let parts: Vec<&str> = text.split(':').collect();
        let (parts, required) = match parts.last() {
            Some(&"required") => (&parts[..parts.len() - 1], true),
            _ => (&parts[..], false),
        };
        if parts.len() < 3 || parts[0].is_empty() {
            return Err(bad_spec(
                text,
                "write it as name:Target:one, such as customer:Customer:one:required",
            ));
        }
        let many = match parts[parts.len() - 1] {
            "one" => false,
            "many" => true,
            _ => {
                return Err(bad_spec(
                    text,
                    "the part after the target must be one or many",
                ))
            }
        };
        let target = parts[1..parts.len() - 1].join(":");
        if target.is_empty() {
            return Err(bad_spec(text, "the target class is missing"));
        }
        Ok(RelationSpec {
            name: parts[0].to_string(),
            target,
            many,
            required,
        })
    }
}

fn bad_spec(spec: &str, reason: &str) -> AddError {
    AddError::BadSpec {
        spec: spec.to_string(),
        reason: reason.to_string(),
    }
}

/// Why `add` does not add the item. In every case the file is left as it was.
#[derive(Debug)]
pub enum AddError {
    /// The file has errors, so nothing is added. The report and the file's text are kept for
    /// printing.
    Invalid { report: Report, text: String },
    /// The file is a link, or has more than one name. The message names the file.
    Link(String),
    /// The file could not be read or written.
    Io(std::io::Error),
    /// No class has this name.
    NoSuchClass {
        name: String,
        suggestion: Option<String>,
    },
    /// A class with this name already exists.
    ClassExists(String),
    /// The class is declared in an imported ontology, so this file cannot add to it.
    ImportedClass(String),
    /// The name does not follow the convention for its kind.
    BadName { kind: &'static str, name: String },
    /// The name is reserved by the record format.
    Reserved(String),
    /// The class already has an attribute or a relation with this name.
    Duplicate { class: String, name: String },
    /// The type is neither a built-in type nor an enum.
    UnknownType {
        ty: String,
        suggestion: Option<String>,
    },
    /// The type names a class. A class is reached through a relation, not as a type.
    TypeIsClass(String),
    /// The relation's target is not a class in this file.
    UnknownTarget {
        target: String,
        suggestion: Option<String>,
    },
    /// The target names a package, which this version cannot read.
    PackageTarget(String),
    /// An attribute cannot be both unique and many.
    UniqueAndMany,
    /// The text after `add` is not in the form the command expects.
    BadSpec { spec: String, reason: String },
    /// The file is written in a way that `add` does not edit. The reason says which part.
    Layout(String),
    /// The edited text did not read back as the expected design, so nothing was written.
    NotSafe,
}

/// The messages for `Invalid` and `Io` name ontology.yaml, the file that the command changes. The
/// library's `Project` names the file it was given instead.
impl fmt::Display for AddError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AddError::Invalid { .. } => {
                write!(f, "ontology.yaml has errors, so nothing was added")
            }
            AddError::Link(problem) => write!(f, "{problem}"),
            AddError::Io(error) => write!(f, "cannot read or write ontology.yaml: {error}"),
            AddError::NoSuchClass { name, .. } => write!(f, "there is no class named '{name}'"),
            AddError::ClassExists(name) => write!(f, "there is already a class named '{name}'"),
            AddError::ImportedClass(name) => {
                write!(f, "the class '{name}' is defined in an imported ontology")
            }
            AddError::BadName { kind, name } => write!(f, "'{name}' is not a valid {kind} name"),
            AddError::Reserved(name) => write!(f, "'{name}' is reserved by the record format"),
            AddError::Duplicate { class, name } => write!(
                f,
                "class '{class}' already has an attribute or a relation named '{name}'"
            ),
            AddError::UnknownType { ty, .. } => write!(f, "'{ty}' is not a type"),
            AddError::TypeIsClass(ty) => write!(f, "'{ty}' is a class, not a type"),
            AddError::UnknownTarget { target, .. } => {
                write!(
                    f,
                    "there is no class named '{target}' to point the relation at"
                )
            }
            AddError::PackageTarget(target) => write!(
                f,
                "'{target}' names a package, and packages are not supported yet"
            ),
            AddError::UniqueAndMany => write!(f, "an attribute cannot be both unique and many"),
            AddError::BadSpec { spec, reason } => {
                write!(f, "'{spec}' is not in the right form. {reason}")
            }
            AddError::Layout(reason) => write!(f, "{reason}"),
            AddError::NotSafe => write!(f, "add could not check its own result"),
        }
    }
}

impl std::error::Error for AddError {}

impl AddError {
    /// A hint that says what to do, when there is one.
    pub fn help(&self) -> Option<String> {
        match self {
            AddError::NoSuchClass {
                suggestion: Some(name),
                ..
            }
            | AddError::UnknownType {
                suggestion: Some(name),
                ..
            }
            | AddError::UnknownTarget {
                suggestion: Some(name),
                ..
            } => Some(format!("did you mean '{name}'?")),
            AddError::BadName { kind: "class", .. } => {
                Some("class names use CamelCase, such as CustomerOrder".to_string())
            }
            AddError::BadName { .. } => Some(
                "attribute and relation names use lowercase letters, digits, and underscores, such as placed_at"
                    .to_string(),
            ),
            AddError::Reserved(_) => Some(
                "choose another name. The reserved names are id, op, at, source, and class"
                    .to_string(),
            ),
            AddError::UnknownType { .. } => Some(
                "the types are string, integer, decimal, boolean, date, datetime, or the name of an enum"
                    .to_string(),
            ),
            AddError::TypeIsClass(ty) => Some(format!(
                "a relation points at a class. Add one with: add rel CLASS name:{ty}:one"
            )),
            AddError::PackageTarget(_) => Some(
                "remove the package prefix and use the class name; classes from local imports are \
                 available by name"
                    .to_string(),
            ),
            AddError::ImportedClass(_) => Some(
                "change the imported ontology instead; imported classes are not edited or \
                 redefined in this file"
                    .to_string(),
            ),
            AddError::UniqueAndMany => Some("remove either unique or many".to_string()),
            AddError::Layout(_) => Some(
                "write that part over several lines first, then run add again".to_string(),
            ),
            AddError::Invalid { .. } => Some("run lattice check to see the errors".to_string()),
            AddError::NotSafe => Some(
                "nothing was written. If a valid file fails here, please report the file"
                    .to_string(),
            ),
            _ => None,
        }
    }
}

/// Adds the item to the design file at `path`, and writes the result. It returns the text that was
/// written. A refusal writes nothing.
pub fn add_to_file(path: &Path, change: &Change) -> Result<String, AddError> {
    if let Some(problem) = link_problem(path) {
        return Err(AddError::Link(problem));
    }
    let bytes = match read_contents(path).map_err(AddError::Io)? {
        Contents::Bytes(bytes) => bytes,
        Contents::TooLarge(len) => {
            return Err(AddError::Invalid {
                report: too_large_report(len),
                text: String::new(),
            })
        }
    };
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text.to_string(),
        Err(_) => {
            return Err(AddError::Invalid {
                report: load_bytes(&bytes).1,
                text: String::from_utf8_lossy(&bytes).into_owned(),
            })
        }
    };
    let edited = add_to_checked_text(&text, file_design(path), change)?;
    write_file_atomic(path, &edited).map_err(AddError::Io)?;
    Ok(edited)
}

/// The text of a design with the item added. The result has been read back, and it is the old
/// design with the new item and nothing else changed.
pub fn add_to_text(text: &str, change: &Change) -> Result<String, AddError> {
    add_to_checked_text(text, text_design, change)
}

/// The text of the design file at `path` with the item added, checked against that file's local
/// imports. Nothing is written, so `text` must be the file's current text.
pub(crate) fn add_to_text_at(path: &Path, text: &str, change: &Change) -> Result<String, AddError> {
    add_to_checked_text(text, file_design(path), change)
}

/// Adds a package import to the design text. The result is read back and must be the old design
/// with the new import and nothing else changed. Nothing is written.
pub(crate) fn add_package_import_to_text(
    text: &str,
    name: &str,
    ecosystem: &str,
    constraint: &str,
) -> Result<String, AddError> {
    let (schema, report) = crate::report::parse_bytes(text.as_bytes());
    let schema = match schema {
        Some(schema) if !report.has_errors() => schema,
        _ => {
            return Err(AddError::Invalid {
                report,
                text: text.to_string(),
            })
        }
    };
    let mut expected = schema;
    expected.imports.push(Import {
        name: spanned_text(name),
        range: None,
        git: None,
        rev: None,
        ecosystem: Some(spanned_text(ecosystem)),
        version: Some(spanned_text(constraint)),
    });
    let edited = edit_import_text(text, name, ecosystem, constraint)?;
    let (after, after_report) = crate::report::parse_bytes(edited.as_bytes());
    match after {
        Some(after)
            if !after_report.has_errors() && fingerprint(&after) == fingerprint(&expected) =>
        {
            Ok(edited)
        }
        _ => Err(AddError::NotSafe),
    }
}

/// A design, its findings, and how many of its classes the checked text declares itself.
type Checked = (Option<Schema>, Report, usize);

/// Reads a text-only design, where every class is declared in the text.
fn text_design(text: &str) -> Checked {
    let (schema, report) = load_text(text);
    let authored = schema.as_ref().map_or(0, |schema| schema.classes.len());
    (schema, report, authored)
}

/// Reads a design file's text and resolves its direct local imports against `path`.
fn file_design(path: &Path) -> impl Fn(&str) -> Checked + '_ {
    move |text| {
        let loaded = load_file_bytes(path, text.as_bytes());
        (loaded.schema, loaded.report, loaded.authored_classes)
    }
}

/// Adds the item to `text`, whose design `load` reads and checks. The edited text is read back, and
/// it must be the old design with the new item and nothing else changed.
fn add_to_checked_text(
    text: &str,
    load: impl Fn(&str) -> Checked,
    change: &Change,
) -> Result<String, AddError> {
    let (schema, report, authored_classes) = load(text);
    let schema = match schema {
        Some(schema) if !report.has_errors() => schema,
        _ => {
            return Err(AddError::Invalid {
                report,
                text: text.to_string(),
            })
        }
    };
    let expected = expected_design(&schema, authored_classes, change)?;
    let edited = edit_text(text, change)?;
    let (after, after_report, _) = load(&edited);
    match after {
        Some(after)
            if !after_report.has_errors() && fingerprint(&after) == fingerprint(&expected) =>
        {
            Ok(edited)
        }
        _ => Err(AddError::NotSafe),
    }
}

/// The design the file should describe after the change, or the reason the change is refused.
///
/// Classes from local imports follow the file's own classes, so `authored_classes` marks where the
/// file's own classes end. A new class is inserted there, and a class beyond it is imported and
/// therefore cannot be changed here.
fn expected_design(
    schema: &Schema,
    authored_classes: usize,
    change: &Change,
) -> Result<Schema, AddError> {
    let mut next = schema.clone();
    match change {
        Change::Class { name } => {
            if !is_camel_case(name) {
                return Err(AddError::BadName {
                    kind: "class",
                    name: name.clone(),
                });
            }
            if let Some(index) = schema.classes.iter().position(|c| c.name.value == *name) {
                if index < authored_classes {
                    return Err(AddError::ClassExists(name.clone()));
                }
                return Err(AddError::ImportedClass(name.clone()));
            }
            next.classes.insert(
                authored_classes,
                Class {
                    name: spanned_text(name),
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
                },
            );
        }
        Change::Attribute { class, spec } => {
            let index = class_index(schema, class)?;
            if index >= authored_classes {
                return Err(AddError::ImportedClass(class.clone()));
            }
            check_member_name(&schema.classes[index], &spec.name, "attribute")?;
            check_type(schema, &spec.ty)?;
            if spec.unique && spec.many {
                return Err(AddError::UniqueAndMany);
            }
            next.classes[index].attributes.push(Attribute {
                name: spanned_text(&spec.name),
                iri: None,
                deprecated: None,
                ty: Some(spanned_text(&spec.ty)),
                required: flag(spec.required),
                unique: flag(spec.unique),
                many: flag(spec.many),
                pattern: None,
                min: None,
                max: None,
                unit: None,
                description: None,
                synonyms: Vec::new(),
                examples: Vec::new(),
            });
        }
        Change::Relation { class, spec } => {
            let index = class_index(schema, class)?;
            if index >= authored_classes {
                return Err(AddError::ImportedClass(class.clone()));
            }
            check_member_name(&schema.classes[index], &spec.name, "relation")?;
            if spec.target.contains(':') {
                return Err(AddError::PackageTarget(spec.target.clone()));
            }
            if !schema.classes.iter().any(|c| c.name.value == spec.target) {
                let suggestion = closest(
                    &spec.target,
                    schema.classes.iter().map(|c| c.name.value.as_str()),
                )
                .map(str::to_string);
                return Err(AddError::UnknownTarget {
                    target: spec.target.clone(),
                    suggestion,
                });
            }
            next.classes[index].relations.push(Relation {
                name: spanned_text(&spec.name),
                iri: None,
                deprecated: None,
                to: Some(spanned_text(&spec.target)),
                many: flag(spec.many),
                required: flag(spec.required),
                inverse: None,
                description: None,
            });
        }
    }
    Ok(next)
}

fn class_index(schema: &Schema, name: &str) -> Result<usize, AddError> {
    schema
        .classes
        .iter()
        .position(|c| c.name.value == name)
        .ok_or_else(|| AddError::NoSuchClass {
            name: name.to_string(),
            suggestion: closest(name, schema.classes.iter().map(|c| c.name.value.as_str()))
                .map(str::to_string),
        })
}

fn check_member_name(class: &Class, name: &str, kind: &'static str) -> Result<(), AddError> {
    if is_reserved(name) {
        return Err(AddError::Reserved(name.to_string()));
    }
    if !is_snake_case(name) {
        return Err(AddError::BadName {
            kind,
            name: name.to_string(),
        });
    }
    let taken = class.attributes.iter().any(|a| a.name.value == name)
        || class.relations.iter().any(|r| r.name.value == name)
        || class.metrics.iter().any(|m| m.name.value == name);
    if taken {
        return Err(AddError::Duplicate {
            class: class.name.value.clone(),
            name: name.to_string(),
        });
    }
    Ok(())
}

fn check_type(schema: &Schema, ty: &str) -> Result<(), AddError> {
    // Built-in types and enums come first, as they do in the checker. Only a name that is just a
    // class is explained, because a class is reached through a relation.
    let known = BUILT_IN_TYPES.contains(&ty) || schema.enums.iter().any(|e| e.name.value == ty);
    if known {
        return Ok(());
    }
    if schema.classes.iter().any(|c| c.name.value == ty) {
        return Err(AddError::TypeIsClass(ty.to_string()));
    }
    let names = BUILT_IN_TYPES
        .iter()
        .copied()
        .chain(schema.enums.iter().map(|e| e.name.value.as_str()));
    Err(AddError::UnknownType {
        ty: ty.to_string(),
        suggestion: closest(ty, names).map(str::to_string),
    })
}

fn spanned_text(value: &str) -> Text {
    Spanned {
        value: value.to_string(),
        pos: Pos::START,
        len: 0,
    }
}

/// A flag that is set. A flag that is not written has no value at all, as in the file.
fn flag(value: bool) -> Option<Spanned<bool>> {
    value.then_some(Spanned {
        value: true,
        pos: Pos::START,
        len: 0,
    })
}

/// The lines of a file, each with the line break it ended with. A line that is the text of a block
/// scalar is marked, so that a `#` in it is read as text, not as a comment.
struct Lines {
    text: Vec<String>,
    eol: Vec<&'static str>,
    literal: Vec<bool>,
    default_eol: &'static str,
}

/// The lines for a package import, indented relative to the list entry.
fn package_import_lines(name: &str, ecosystem: &str, constraint: &str) -> [String; 3] {
    [
        format!("- package: {}", text_value(name)),
        format!("  ecosystem: {}", text_value(ecosystem)),
        format!("  version: {}", text_value(constraint)),
    ]
}

/// Inserts a package import into the imports list, making the section or opening an empty flow
/// list or mapping when needed. Every other line stays as it was.
fn edit_import_text(
    text: &str,
    name: &str,
    ecosystem: &str,
    constraint: &str,
) -> Result<String, AddError> {
    let mut lines = Lines::parse(text);
    let items = package_import_lines(name, ecosystem, constraint);
    if let Some(at) = find_top_level(&lines, "imports") {
        let section_end = next_top_level(&lines, at + 1);
        let value = value_of(&lines.text[at]);
        if !value.is_empty() {
            if is_empty_flow(&value, '}') {
                lines.text[at] = opened_line(&lines.text[at], '}', 0)?;
            } else if is_empty_flow(&value, ']') {
                lines.text[at] = opened_line(&lines.text[at], ']', 0)?;
            } else {
                return Err(AddError::Layout(
                    "'imports' is written on one line, so add cannot add to it. Write the imports over several lines first"
                        .to_string(),
                ));
            }
        }
        let entry_indent = (at + 1..section_end)
            .find(|&i| lines.holds_content(i))
            .map_or(2, |i| indent_of(content(&lines.text[i])));
        let last = last_content(&lines, at + 1, section_end).unwrap_or(at);
        let after = past_trailing_comments(&lines, last, section_end, entry_indent);
        let base = after + 1;
        for (offset, item) in items.iter().enumerate() {
            lines.insert(base + offset, format!("{}{item}", " ".repeat(entry_indent)));
        }
        return Ok(lines.join());
    }
    let before = (0..lines.len()).find(|&i| {
        let line = content(&lines.text[i]);
        lines.holds_content(i)
            && indent_of(line) == 0
            && (is_key(line, "enums") || is_key(line, "classes"))
    });
    let at = before.unwrap_or(lines.len());
    let mut added = vec!["imports:".to_string()];
    for item in &items {
        added.push(format!("  {item}"));
    }
    for (offset, line) in added.iter().enumerate() {
        lines.insert(at + offset, line.clone());
    }
    Ok(lines.join())
}

/// Whether a value is an empty flow sequence or mapping: `[]`, `[ ]`, `{}`, or `{ }`.
fn is_empty_flow(value: &str, close: char) -> bool {
    let open = if close == ']' { '[' } else { '{' };
    let value = value.trim();
    value.len() >= 2
        && value.starts_with(open)
        && value.ends_with(close)
        && value[1..value.len() - 1].trim().is_empty()
}

/// The line after `key: {}` or `key: []` written as `key:` at `indent`. Only the empty flow value
/// is removed. The key, spacing before its colon, whitespace around the flow value, and any comment
/// are kept as they were.
fn opened_line(line: &str, close: char, indent: usize) -> Result<String, AddError> {
    let text = content(line).trim_start();
    let (_, rest) =
        split_raw(text).ok_or_else(|| AddError::Layout("a line could not be read".to_string()))?;
    let head = &text[..text.len() - rest.len()];
    let value = rest.trim_start();
    let close = value
        .find(close)
        .ok_or_else(|| AddError::Layout("a line could not be read".to_string()))?;
    let after = &value[close + 1..];
    Ok(format!("{}{head}{after}", " ".repeat(indent)))
}

impl Lines {
    /// Splits the text into lines. Each line keeps the line break it ended with, so the file is
    /// written back with the same breaks.
    fn parse(text: &str) -> Lines {
        let mut lines = Lines {
            text: Vec::new(),
            eol: Vec::new(),
            literal: Vec::new(),
            default_eol: "\n",
        };
        for (body, eol) in split_lines(text) {
            lines.text.push(body.to_string());
            lines.eol.push(eol);
        }
        lines.default_eol = lines
            .eol
            .iter()
            .copied()
            .find(|eol| !eol.is_empty())
            .unwrap_or("\n");
        lines.literal = literal_lines(&lines.text);
        lines
    }

    fn len(&self) -> usize {
        self.text.len()
    }

    /// Whether a line holds something that an entry can follow: content, or the text of a block
    /// scalar.
    fn holds_content(&self, index: usize) -> bool {
        self.literal[index] || !is_skipped(content(&self.text[index]))
    }

    /// Inserts a line at `at`. The new line takes the line break of the line before it, so the file
    /// keeps the breaks it had. A file that ended without a break gets one before the new line, and
    /// the new line ends the file without one.
    fn insert(&mut self, at: usize, line: String) {
        let previous = if at == 0 {
            self.default_eol
        } else {
            self.eol[at - 1]
        };
        let eol = if previous.is_empty() {
            // The line before the new one had no break. It takes the last break that the file
            // used before it.
            let last_break = self.eol[..at]
                .iter()
                .rev()
                .copied()
                .find(|eol| !eol.is_empty())
                .unwrap_or(self.default_eol);
            self.eol[at - 1] = last_break;
            ""
        } else {
            previous
        };
        self.text.insert(at, line);
        self.eol.insert(at, eol);
        self.literal.insert(at, false);
    }

    fn join(&self) -> String {
        self.text
            .iter()
            .zip(&self.eol)
            .map(|(text, eol)| format!("{text}{eol}"))
            .collect()
    }
}

/// Marks the lines that are the text of a block scalar, or of a quoted scalar that runs over several
/// lines. Such a line is text, so a `#` in it is not a comment. The lines of a block scalar are
/// indented more than their key.
fn literal_lines(text: &[String]) -> Vec<bool> {
    let mut literal = vec![false; text.len()];
    let mut index = 0;
    while index < text.len() {
        let line = content(&text[index]);
        let key_indent = indent_of(line);
        let value = if is_skipped(line) {
            None
        } else {
            entry_value(line)
        };
        let is_block = value.is_some_and(|value| is_block_indicator(value_without_comment(value)));
        let open_quote = value.and_then(open_quote_at_end);
        index += 1;
        if is_block {
            while index < text.len() {
                let next = content(&text[index]);
                if next.trim().is_empty() {
                    index += 1;
                    continue;
                }
                if indent_of(next) <= key_indent {
                    break;
                }
                literal[index] = true;
                index += 1;
            }
        } else if let Some(quote) = open_quote {
            while index < text.len() {
                literal[index] = true;
                let closes = closes_quote(content(&text[index]), quote);
                index += 1;
                if closes {
                    break;
                }
            }
        }
    }
    literal
}

/// Whether a value is a block scalar header: `|` or `>`, with optional indentation and chomping
/// marks such as `|-` or `>2`.
fn is_block_indicator(value: &str) -> bool {
    let mut chars = value.chars();
    matches!(chars.next(), Some('|' | '>'))
        && chars.all(|c| c.is_ascii_digit() || c == '+' || c == '-')
}

/// Splits text into lines. Each line comes with the line break it ended with, which is "\r\n",
/// "\n", or "\r", as the reader takes them. The last line has no break when the text does not end
/// with one.
fn split_lines(text: &str) -> Vec<(&str, &'static str)> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        let eol = match ch {
            '\r' if matches!(chars.peek(), Some((_, '\n'))) => {
                chars.next();
                "\r\n"
            }
            '\r' => "\r",
            '\n' => "\n",
            _ => continue,
        };
        lines.push((&text[start..index], eol));
        start = index + eol.len();
    }
    if start < text.len() {
        lines.push((&text[start..], ""));
    }
    lines
}

/// The value that a line holds: what follows the colon of a `key: value` line, or what follows
/// the dash of a `- item` line.
fn entry_value(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    if let Some(item) = trimmed.strip_prefix("- ") {
        return Some(item.trim_start());
    }
    split_key(trimmed).map(|(_, rest)| rest)
}

/// The text of a double-quoted key with its escapes read. `None` for an escape that this reader
/// does not know.
fn unescape_double(inner: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let read = match chars.next()? {
            '"' => '"',
            '\\' => '\\',
            '/' => '/',
            ' ' => ' ',
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '0' => '\0',
            'x' => hex_char(&mut chars, 2)?,
            'u' => hex_char(&mut chars, 4)?,
            'U' => hex_char(&mut chars, 8)?,
            _ => return None,
        };
        out.push(read);
    }
    Some(out)
}

/// The character with the given hexadecimal code, read from the next `digits` characters.
fn hex_char(chars: &mut std::str::Chars<'_>, digits: usize) -> Option<char> {
    let hex: String = chars.by_ref().take(digits).collect();
    if hex.chars().count() != digits {
        return None;
    }
    char::from_u32(u32::from_str_radix(&hex, 16).ok()?)
}

/// The text with the lines for the change inserted, and every other line kept as it was.
fn edit_text(text: &str, change: &Change) -> Result<String, AddError> {
    let mut lines = Lines::parse(text);
    let classes = find_top_level(&lines, "classes")
        .ok_or_else(|| AddError::Layout("there is no classes section to add to".to_string()))?;
    if !value_of(&lines.text[classes]).is_empty() {
        return Err(AddError::Layout(
            "'classes' is written on one line, so add cannot add to it. Write the classes over several lines first"
                .to_string(),
        ));
    }
    let section_end = next_top_level(&lines, classes + 1);
    let class_indent = child_indent(&lines, classes, section_end, 0)
        .ok_or_else(|| AddError::Layout("the classes section has no entries".to_string()))?;
    match change {
        Change::Class { name } => {
            insert_class(&mut lines, classes, section_end, class_indent, name);
        }
        Change::Attribute { class, spec } => {
            let (start, end) = find_class(&lines, classes + 1, section_end, class_indent, class)?;
            insert_member(
                &mut lines,
                start,
                end,
                class_indent,
                "attributes",
                &attribute_item(spec),
            )?;
        }
        Change::Relation { class, spec } => {
            let (start, end) = find_class(&lines, classes + 1, section_end, class_indent, class)?;
            insert_member(
                &mut lines,
                start,
                end,
                class_indent,
                "relations",
                &relation_item(spec),
            )?;
        }
    }
    Ok(lines.join())
}

/// The line for an attribute, in flow style, as the shop example writes its attributes.
fn attribute_item(spec: &AttributeSpec) -> String {
    let mut parts = vec![format!("type: {}", text_value(&spec.ty))];
    if spec.required {
        parts.push("required: true".to_string());
    }
    if spec.unique {
        parts.push("unique: true".to_string());
    }
    if spec.many {
        parts.push("many: true".to_string());
    }
    format!("{}: {{{}}}", text_value(&spec.name), parts.join(", "))
}

/// The line for a relation, in flow style.
fn relation_item(spec: &RelationSpec) -> String {
    let mut parts = vec![format!("to: {}", text_value(&spec.target))];
    if spec.many {
        parts.push("many: true".to_string());
    }
    if spec.required {
        parts.push("required: true".to_string());
    }
    format!("{}: {{{}}}", text_value(&spec.name), parts.join(", "))
}

fn insert_class(
    lines: &mut Lines,
    classes: usize,
    section_end: usize,
    class_indent: usize,
    name: &str,
) {
    let last = last_content(lines, classes + 1, section_end).unwrap_or(classes);
    let after = past_trailing_comments(lines, last, section_end, class_indent);
    lines.insert(
        after + 1,
        format!("{}{}: {{}}", " ".repeat(class_indent), text_value(name)),
    );
}

/// The lines of one class, from its header to the line before the next entry at its level, or
/// the end of the section.
fn find_class(
    lines: &Lines,
    from: usize,
    end: usize,
    class_indent: usize,
    name: &str,
) -> Result<(usize, usize), AddError> {
    let mut start = None;
    for (index, raw) in lines.text.iter().enumerate().take(end).skip(from) {
        if !lines.holds_content(index) {
            continue;
        }
        let line = content(raw);
        let indent = indent_of(line);
        match start {
            None if indent == class_indent && is_key(line, name) => start = Some(index),
            Some(first) if indent <= class_indent => return Ok((first, index)),
            _ => {}
        }
    }
    match start {
        Some(first) => Ok((first, end)),
        None => Err(AddError::Layout(format!(
            "could not find the class '{name}' in the file"
        ))),
    }
}

/// Adds one entry to a class, under its `attributes` or `relations` section. The section is
/// made when the class does not have one yet. A class or a section written as `{}` is opened
/// first, so that its entries can go under it.
fn insert_member(
    lines: &mut Lines,
    class: usize,
    class_end: usize,
    class_indent: usize,
    section: &str,
    item: &str,
) -> Result<(), AddError> {
    let class_value = value_of(&lines.text[class]);
    if is_empty_map(&class_value) {
        let opened = opened_line(&lines.text[class], '}', class_indent)?;
        lines.text[class] = opened;
    } else if !class_value.is_empty() {
        return Err(AddError::Layout(
            "the class is written on one line, so add cannot add to it. Write it over several lines first"
                .to_string(),
        ));
    }
    let child = child_indent(lines, class, class_end, class_indent).unwrap_or(class_indent + 2);
    let step = child - class_indent;
    let section_line = (class + 1..class_end).find(|&i| {
        lines.holds_content(i)
            && indent_of(content(&lines.text[i])) == child
            && is_key(content(&lines.text[i]), section)
    });
    match section_line {
        Some(at) => {
            let section_value = value_of(&lines.text[at]);
            if is_empty_map(&section_value) {
                let opened = opened_line(&lines.text[at], '}', child)?;
                lines.text[at] = opened;
            } else if !section_value.is_empty() {
                return Err(AddError::Layout(format!(
                    "'{section}' is written on one line, so add cannot add to it. Write it over several lines first"
                )));
            }
            let block_end = (at + 1..class_end)
                .find(|&i| lines.holds_content(i) && indent_of(content(&lines.text[i])) <= child)
                .unwrap_or(class_end);
            let entry_indent = (at + 1..block_end)
                .find(|&i| lines.holds_content(i))
                .map_or(child + step, |i| indent_of(content(&lines.text[i])));
            let last = last_content(lines, at + 1, block_end).unwrap_or(at);
            let after = past_trailing_comments(lines, last, block_end, child);
            lines.insert(after + 1, format!("{}{item}", " ".repeat(entry_indent)));
        }
        None => {
            let last = last_content(lines, class + 1, class_end).unwrap_or(class);
            let after = past_trailing_comments(lines, last, class_end, child);
            lines.insert(after + 1, format!("{}{section}:", " ".repeat(child)));
            lines.insert(after + 2, format!("{}{item}", " ".repeat(child + step)));
        }
    }
    Ok(())
}

/// The last line in `from..end` that holds content, if there is one.
fn last_content(lines: &Lines, from: usize, end: usize) -> Option<usize> {
    (from..end).rev().find(|&i| lines.holds_content(i))
}

/// The first line from `from` that is a key at column 0, or the end of the file.
fn next_top_level(lines: &Lines, from: usize) -> usize {
    (from..lines.len())
        .find(|&i| lines.holds_content(i) && indent_of(content(&lines.text[i])) == 0)
        .unwrap_or(lines.len())
}

fn find_top_level(lines: &Lines, key: &str) -> Option<usize> {
    (0..lines.len()).find(|&i| {
        let line = content(&lines.text[i]);
        lines.holds_content(i) && indent_of(line) == 0 && is_key(line, key)
    })
}

/// The indentation of the first entry under a header, when that entry is indented more than
/// `parent`.
fn child_indent(lines: &Lines, header: usize, end: usize, parent: usize) -> Option<usize> {
    (header + 1..end)
        .find(|&i| lines.holds_content(i) && indent_of(content(&lines.text[i])) > parent)
        .map(|i| indent_of(content(&lines.text[i])))
}

/// The value written after the key on a line, without a trailing comment. Empty when the line
/// has no value.
fn value_of(line: &str) -> String {
    split_key(content(line).trim_start())
        .map(|(_, rest)| value_without_comment(rest).to_string())
        .unwrap_or_default()
}

/// The value with any trailing comment taken off. A comment starts with `#` at the start of the
/// value, or after a space or a tab.
fn value_without_comment(rest: &str) -> &str {
    let rest = rest.trim();
    if rest.starts_with('#') {
        return "";
    }
    match rest
        .char_indices()
        .find(|&(i, ch)| ch == '#' && rest[..i].ends_with([' ', '\t']))
    {
        Some((at, _)) => rest[..at].trim_end(),
        None => rest,
    }
}

/// Splits `key: value` into the key as written (with its quotes, if any) and the text after the
/// colon. Double quotes and single quotes are both understood. Inside single quotes, a doubled
/// quote stands for one quote.
fn split_raw(text: &str) -> Option<(&str, &str)> {
    if let Some(inner) = text.strip_prefix('"') {
        // A backslash escapes the character after it, so an escaped quote does not end the key.
        let mut close = None;
        let mut escaped = false;
        for (index, ch) in inner.char_indices() {
            match (escaped, ch) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => {
                    close = Some(index);
                    break;
                }
                _ => {}
            }
        }
        let close = close? + 1;
        let after = text[close + 1..].trim_start().strip_prefix(':')?;
        return Some((&text[..close + 1], after));
    }
    if let Some(inner) = text.strip_prefix('\'') {
        let mut close = None;
        let mut chars = inner.char_indices().peekable();
        while let Some((index, ch)) = chars.next() {
            if ch == '\'' {
                if matches!(chars.peek(), Some((_, '\''))) {
                    chars.next();
                    continue;
                }
                close = Some(index);
                break;
            }
        }
        let close = close? + 1;
        let after = text[close + 1..].trim_start().strip_prefix(':')?;
        return Some((&text[..close + 1], after));
    }
    let colon = find_colon(text)?;
    Some((text[..colon].trim_end(), &text[colon + 1..]))
}

/// The key without its quotes, and the text after the colon, trimmed at the front.
fn split_key(text: &str) -> Option<(String, &str)> {
    let (raw, rest) = split_raw(text)?;
    let key = if let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        unescape_double(inner)?
    } else if let Some(inner) = raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        inner.replace("''", "'")
    } else {
        raw.to_string()
    };
    Some((key, rest.trim_start()))
}

/// Whether a line is an entry with this key.
fn is_key(line: &str, key: &str) -> bool {
    split_key(line.trim_start()).is_some_and(|(found, _)| found == key)
}

/// The position of the colon that ends a plain key: a colon followed by a space, a tab, or the end.
fn find_colon(text: &str) -> Option<usize> {
    text.char_indices()
        .find(|&(i, c)| {
            c == ':'
                && text[i + 1..]
                    .chars()
                    .next()
                    .is_none_or(|next| next == ' ' || next == '\t')
        })
        .map(|(i, _)| i)
}

/// The line without a leading byte-order mark.
fn content(line: &str) -> &str {
    line.trim_start_matches('\u{feff}')
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// Whether a value is an empty flow mapping, written `{}` or with spaces inside its braces.
fn is_empty_map(value: &str) -> bool {
    let value = value.trim();
    value.len() >= 2
        && value.starts_with('{')
        && value.ends_with('}')
        && value[1..value.len() - 1].trim().is_empty()
}

/// The line after which a new entry goes: the last content line, or a comment that follows it and
/// is indented more than `indent`. Such a comment belongs to the entry above it, so it stays with
/// that entry.
fn past_trailing_comments(lines: &Lines, last: usize, end: usize, indent: usize) -> usize {
    let mut after = last;
    for (index, raw) in lines.text.iter().enumerate().take(end).skip(last + 1) {
        let line = content(raw);
        if line.trim().is_empty() {
            continue;
        }
        if !lines.literal[index] && line.trim_start().starts_with('#') && indent_of(line) > indent {
            after = index;
        } else {
            break;
        }
    }
    after
}

/// The quote that opens a quoted scalar in this value, when the scalar does not close on the same
/// line.
fn open_quote_at_end(value: &str) -> Option<char> {
    let quote = value
        .chars()
        .next()
        .filter(|ch| *ch == '"' || *ch == '\'')?;
    if closes_quote(&value[1..], quote) {
        None
    } else {
        Some(quote)
    }
}

/// Whether a line holds the closing quote of a quoted scalar. In double quotes a backslash escapes
/// the next character. In single quotes a doubled quote stands for one quote.
fn closes_quote(line: &str, quote: char) -> bool {
    let mut escaped = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if quote == '"' {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                return true;
            }
        } else if ch == '\'' {
            if chars.peek() == Some(&'\'') {
                chars.next();
            } else {
                return true;
            }
        }
    }
    false
}

/// A blank line or a comment line, which never holds an entry.
fn is_skipped(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty() || trimmed.starts_with('#')
}
