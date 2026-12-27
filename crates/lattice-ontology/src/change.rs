//! A list of changes to a project: previewed first, then applied only if nothing else has changed
//! the files in between. The explorer's forms and an agent's suggestions both use this.
//!
//! A preview builds the new files in memory and checks them. It writes none of them.

mod merge;
mod rename;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;

use crate::diagnostic::Severity;
use crate::diff::{self, Category};
use crate::edit::{self, Edit};
use crate::files::{link_problem, write_files_atomic};
use crate::query;
use crate::records::{
    apply_event, check_data, class_log_names, load_project_records, project_lock, replay,
    run_question_in_snapshot, validate_event, ClassMembers, Question, QuestionSuite, RecordEvent,
    RecordOperation, Replay, QUESTION_FILE,
};
use crate::report::{load_file_with, Beside, Loaded};
use crate::schema::Schema;

/// The file an edit of the design goes to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignFile {
    #[default]
    Ontology,
    Mappings,
    Tables,
}

impl DesignFile {
    fn name(self) -> &'static str {
        match self {
            DesignFile::Ontology => "ontology.yaml",
            DesignFile::Mappings => "mappings.yaml",
            DesignFile::Tables => "tables.yaml",
        }
    }
}

/// One change to a project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    /// Sets one value of the design, as [`crate::edit::Edit::Set`] does.
    Set {
        #[serde(default)]
        file: DesignFile,
        path: Vec<String>,
        value: Value,
    },
    /// Removes one key or list item of the design.
    Remove {
        #[serde(default)]
        file: DesignFile,
        path: Vec<String>,
    },
    /// Creates a record, or changes the named attributes. A `null` value clears an attribute.
    PutRecord {
        class: String,
        id: String,
        #[serde(default)]
        attrs: BTreeMap<String, Value>,
    },
    DeleteRecord {
        class: String,
        id: String,
    },
    /// Moves the values and links of `other` to `keep`, then deletes `other`.
    Merge {
        class: String,
        keep: String,
        other: String,
    },
    Link {
        class: String,
        id: String,
        relation: String,
        to: String,
    },
    Unlink {
        class: String,
        id: String,
        relation: String,
        to: String,
    },
    /// Replaces the competency question with this number, counted from 1, or adds one.
    SetQuestion {
        #[serde(default)]
        number: Option<usize>,
        question: Value,
    },
    RemoveQuestion {
        number: usize,
    },
    /// Gives a class, attribute, relation, enum, or enum value another name, and changes
    /// everything that uses it. It must be the only change in its list.
    Rename {
        path: Vec<String>,
        to: String,
    },
}

#[derive(Debug, Serialize)]
pub struct FileDiff {
    pub file: String,
    /// Lines that start with `-`, `+`, a space, or `@@` where lines are left out.
    pub diff: String,
}

/// What a list of changes would do.
#[derive(Debug, Serialize)]
pub struct Preview {
    /// The version of the files this was made from. [`apply`] takes it back.
    pub base: String,
    pub files: Vec<FileDiff>,
    /// Record findings that the files do not have now and would have afterwards.
    pub problems: Vec<String>,
    /// Competency questions that would newly fail.
    pub failing: Vec<String>,
    /// Changes that break users of the design.
    pub breaking: Vec<String>,
    pub notes: Vec<String>,
}

/// Why the changes cannot be made. Nothing was written.
#[derive(Debug)]
pub struct ChangeError(pub String);

impl std::fmt::Display for ChangeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ChangeError {}

fn fail<T>(message: impl Into<String>) -> Result<T, ChangeError> {
    Err(ChangeError(message.into()))
}

fn text_error(error: impl std::fmt::Display) -> ChangeError {
    ChangeError(error.to_string())
}

/// Checks the changes and says what they would do. It writes no project file.
pub fn preview(project_dir: &Path, changes: &[Change]) -> Result<Preview, ChangeError> {
    let _lock = project_lock(project_dir, false).map_err(text_error)?;
    Ok(plan(project_dir, changes)?.preview)
}

/// Makes the changes, all of them or none. `base` is the value of the preview that the user saw.
pub fn apply(project_dir: &Path, changes: &[Change], base: &str) -> Result<Preview, ChangeError> {
    let _lock = project_lock(project_dir, true).map_err(text_error)?;
    let plan = plan(project_dir, changes)?;
    if plan.preview.base != base {
        return fail(
            "the files or proposed edits changed since the preview, so review the change again",
        );
    }
    let writes: Vec<(&Path, &[u8])> = plan
        .writes
        .iter()
        .map(|(path, text)| (path.as_path(), text.as_bytes()))
        .collect();
    if plan
        .writes
        .iter()
        .any(|(path, _)| path.starts_with(project_dir.join("data")))
    {
        crate::files::ensure_real_directory(&project_dir.join("data")).map_err(text_error)?;
    }
    write_files_atomic(&writes).map_err(text_error)?;
    for path in &plan.removes {
        std::fs::remove_file(path).map_err(|error| {
            ChangeError(format!(
                "the new files were written, but {} could not be removed: {error}",
                path.display()
            ))
        })?;
    }
    Ok(plan.preview)
}

struct Plan {
    writes: Vec<(PathBuf, String)>,
    /// Logs that moved to another name.
    removes: Vec<PathBuf>,
    preview: Preview,
}

/// The text of a project file, or `None` when there is none.
fn read_optional(path: &Path) -> Result<Option<String>, ChangeError> {
    if let Some(problem) = link_problem(path) {
        return fail(problem);
    }
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => fail(format!("cannot read {}: {error}", path.display())),
    }
}

fn plan(project_dir: &Path, changes: &[Change]) -> Result<Plan, ChangeError> {
    if changes.is_empty() {
        return fail("there are no changes");
    }
    let base = version(project_dir, changes)?;
    if let [Change::Rename { path, to }] = changes {
        return rename::plan(project_dir, path, to, base);
    }
    if changes.iter().any(|c| matches!(c, Change::Rename { .. })) {
        return fail("a rename must be the only change in its list");
    }
    let ontology_path = project_dir.join("ontology.yaml");
    let Some(old_ontology) = read_optional(&ontology_path)? else {
        return fail("there is no ontology.yaml in this folder");
    };
    let old_mappings = read_optional(&project_dir.join("mappings.yaml"))?;
    let old_tables = read_optional(&project_dir.join("tables.yaml"))?;
    let old_questions = read_optional(&project_dir.join(QUESTION_FILE))?;

    // The design.
    let mut ontology = old_ontology.clone();
    let mut mappings = old_mappings.clone();
    let mut tables = old_tables.clone();
    let mut imports_changed = false;
    for (number, change) in changes.iter().enumerate() {
        let (file, change) = match change {
            Change::Set { file, path, value } => (
                *file,
                Edit::Set {
                    path: path.clone(),
                    value: value.clone(),
                },
            ),
            Change::Remove { file, path } => (*file, Edit::Remove { path: path.clone() }),
            _ => continue,
        };
        let target = match file {
            DesignFile::Ontology => {
                imports_changed |= matches!(
                    &change,
                    Edit::Set { path, .. } | Edit::Remove { path }
                        if path.first().is_some_and(|key| key == "imports")
                );
                &mut ontology
            }
            DesignFile::Mappings => mappings.get_or_insert_with(|| "mappings: []\n".to_string()),
            DesignFile::Tables => tables.get_or_insert_with(|| "tables: {}\n".to_string()),
        };
        *target = edit::apply(target, &change).map_err(|error| {
            ChangeError(format!("change {} ({}): {error}", number + 1, file.name()))
        })?;
    }

    let before = load_file_with(&ontology_path, old_ontology.as_bytes(), Beside::default());
    let after = load_file_with(
        &ontology_path,
        ontology.as_bytes(),
        Beside {
            mappings: mappings.as_deref(),
            tables: tables.as_deref(),
        },
    );
    let design_changed =
        ontology != old_ontology || mappings != old_mappings || tables != old_tables;
    let mut notes = Vec::new();
    if imports_changed {
        notes.push("Imports changed. Run `lattice lock` after applying.".to_string());
    }
    if design_changed {
        check_design(&after, imports_changed)?;
    }
    let Some(schema) = after.schema.as_ref() else {
        return fail("ontology.yaml has errors; fix them first");
    };
    let old_schema = before.schema.as_ref();

    // Records. A class that loses its place in the design must have no log left behind.
    let data = project_dir.join("data");
    if let Some(old) = old_schema {
        check_removed_classes(&data, old, schema)?;
    }
    let mut records = load_project_records(project_dir, schema, None).map_err(text_error)?;
    let old_records = match old_schema {
        Some(old) => load_project_records(project_dir, old, None).ok(),
        None => None,
    };
    let logs = append_events(project_dir, schema, &mut records, changes, &mut notes)?;
    if let (Some(old), true) = (old_schema, design_changed) {
        check_still_used(old, schema, &records)?;
    }

    // Questions.
    let questions = changed_questions(old_questions.as_deref(), changes)?;
    let mut failing = Vec::new();
    let new_suite = suite(questions.as_deref().or(old_questions.as_deref()))?;
    let old_results = match (old_schema, &old_records) {
        (Some(old), Some(records)) => answers(old, records, suite(old_questions.as_deref())?),
        _ => BTreeMap::new(),
    };
    for (key, result) in answers(schema, &records, new_suite) {
        let before = old_results.get(&key);
        let (text, _) = key;
        match result {
            Ok(true) => {}
            Ok(false) if before != Some(&Ok(false)) => failing.push(text),
            Ok(false) => {}
            Err(error) if matches!(before, Some(Err(old)) if old == &error) => {}
            Err(error) => {
                if matches!(before, Some(Ok(_))) && design_changed {
                    return fail(format!(
                        "the question \"{text}\" uses something this removes: {error}"
                    ));
                }
                failing.push(format!("{text} ({error})"));
            }
        }
    }

    let old_findings: BTreeSet<String> = match (old_schema, &old_records) {
        (Some(old), Some(records)) => check_data(old, records).errors.into_iter().collect(),
        _ => BTreeSet::new(),
    };
    let problems = check_data(schema, &records)
        .errors
        .into_iter()
        .filter(|finding| !old_findings.contains(finding))
        .collect();
    let breaking = breaking(old_schema, schema);

    let mut writes = Writes::default();
    writes.add(
        ontology_path,
        "ontology.yaml".to_string(),
        &old_ontology,
        ontology,
    );
    for (file, old, new) in [
        (DesignFile::Mappings, old_mappings, mappings),
        (DesignFile::Tables, old_tables, tables),
    ] {
        if let Some(new) = new {
            let old = old.as_deref().unwrap_or_default();
            writes.add(
                project_dir.join(file.name()),
                file.name().to_string(),
                old,
                new,
            );
        }
    }
    if let Some(questions) = questions {
        writes.add(
            project_dir.join(QUESTION_FILE),
            QUESTION_FILE.to_string(),
            old_questions.as_deref().unwrap_or_default(),
            questions,
        );
    }
    for (name, (old, new)) in logs {
        writes.add(data.join(&name), format!("data/{name}"), &old, new);
    }
    writes.plan(base, Vec::new(), problems, failing, breaking, notes)
}

/// The files that change, and how each looks in the preview.
#[derive(Default)]
struct Writes {
    files: Vec<FileDiff>,
    texts: Vec<(PathBuf, String)>,
}

impl Writes {
    /// Leaves out a file whose text stays as it is.
    fn add(&mut self, path: PathBuf, name: String, old: &str, new: String) {
        if old != new {
            self.files.push(FileDiff {
                diff: line_diff(old, &new),
                file: name,
            });
            self.texts.push((path, new));
        }
    }

    /// As [`Writes::add`], listed first.
    fn add_front(&mut self, path: PathBuf, name: &str, old: &str, new: String) {
        let at = self.files.len();
        self.add(path, name.to_string(), old, new);
        let added = self.files.len() - at;
        self.files.rotate_right(added);
    }

    fn plan(
        self,
        base: String,
        removes: Vec<PathBuf>,
        problems: Vec<String>,
        failing: Vec<String>,
        breaking: Vec<String>,
        notes: Vec<String>,
    ) -> Result<Plan, ChangeError> {
        if self.texts.is_empty() {
            return fail("these changes leave every file as it is");
        }
        Ok(Plan {
            writes: self.texts,
            removes,
            preview: Preview {
                base,
                files: self.files,
                problems,
                failing,
                breaking,
                notes,
            },
        })
    }
}

/// The changes to the design that break its users.
fn breaking(old: Option<&Schema>, new: &Schema) -> Vec<String> {
    old.map_or_else(Vec::new, |old| {
        diff::compare(old, new)
            .into_iter()
            .filter(|change| change.category == Category::Breaking)
            .map(|change| format!("{}: {}", change.location, change.message))
            .collect()
    })
}

/// Bind the preview to both the requested operations and the files they can write.
fn version(project_dir: &Path, changes: &[Change]) -> Result<String, ChangeError> {
    let mut paths: Vec<PathBuf> = [
        "ontology.yaml",
        "mappings.yaml",
        "tables.yaml",
        QUESTION_FILE,
        "imports.json",
    ]
    .iter()
    .map(|file| project_dir.join(file))
    .collect();
    match std::fs::read_dir(project_dir.join("data")) {
        Ok(entries) => paths.extend(entries.flatten().map(|entry| entry.path())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return fail(format!("cannot list data/: {error}")),
    }
    paths.sort();
    let mut hasher = blake3::Hasher::new();
    let mut add = |bytes: &[u8]| {
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    };
    add(&serde_json::to_vec(changes).map_err(text_error)?);
    for path in paths.iter().filter(|path| path.is_file()) {
        add(path.as_os_str().as_encoded_bytes());
        add(&std::fs::read(path).map_err(text_error)?);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// Refuses a design with errors. A stale lock is expected right after the imports change.
fn check_design(after: &Loaded, imports_changed: bool) -> Result<(), ChangeError> {
    let errors: Vec<String> = after
        .report
        .diagnostics
        .iter()
        .filter(|item| item.severity() == Severity::Error)
        .filter(|item| {
            !(imports_changed
                && (item.message.contains("ontology.lock.json")
                    || item.message.contains("lattice lock")))
        })
        .map(|item| item.message.clone())
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        fail(format!(
            "the design would have errors: {}",
            errors.join("; ")
        ))
    }
}

fn check_removed_classes(data: &Path, old: &Schema, new: &Schema) -> Result<(), ChangeError> {
    let names = class_log_names(old).map_err(text_error)?;
    for (class, file) in names {
        let kept = new.classes.iter().any(|c| c.name.value == class);
        let used = std::fs::metadata(data.join(&file)).is_ok_and(|m| m.len() > 0);
        if !kept && used {
            return fail(format!(
                "the class '{class}' has records in data/{file}, so it cannot be removed"
            ));
        }
    }
    Ok(())
}

/// Refuses a change that takes away a name or an enum value that live records use.
fn check_still_used(
    old: &Schema,
    new: &Schema,
    records: &BTreeMap<String, Replay>,
) -> Result<(), ChangeError> {
    let mut used: BTreeMap<String, usize> = BTreeMap::new();
    for (class, state) in records {
        let (Ok(before), Ok(after)) = (query::class(old, class), query::class(new, class)) else {
            continue;
        };
        for record in state.live_records() {
            for (name, value) in record.attrs.iter() {
                let Some(was) = before.attributes.iter().find(|a| a.name == name) else {
                    continue;
                };
                let Some(is) = after.attributes.iter().find(|a| a.name == name) else {
                    *used
                        .entry(format!("the attribute '{class}.{name}'"))
                        .or_default() += 1;
                    continue;
                };
                let values = |schema: &Schema, ty: &str| {
                    schema.enums.iter().find(|e| e.name.value == ty).map(|e| {
                        e.values
                            .iter()
                            .map(|v| v.name.value.clone())
                            .collect::<Vec<_>>()
                    })
                };
                let (Some(old_values), Some(new_values)) =
                    (values(old, &was.ty), values(new, &is.ty))
                else {
                    continue;
                };
                let items = value
                    .as_array()
                    .map_or_else(|| vec![value], |v| v.iter().collect());
                for item in items.iter().filter_map(|item| item.as_str()) {
                    if old_values.iter().any(|v| v == item) && !new_values.iter().any(|v| v == item)
                    {
                        *used
                            .entry(format!("the value '{item}' of '{}'", was.ty))
                            .or_default() += 1;
                    }
                }
            }
            for (name, _) in record.relations.iter() {
                if before.relations.iter().any(|r| r.name == name)
                    && !after.relations.iter().any(|r| r.name == name)
                {
                    *used
                        .entry(format!("the relation '{class}.{name}'"))
                        .or_default() += 1;
                }
            }
        }
    }
    match used.into_iter().next() {
        Some((what, count)) => fail(format!(
            "{what} is used by {count} record(s), so it cannot be removed"
        )),
        None => Ok(()),
    }
}

/// Checks each record change in turn, applies it to `records`, and returns the old and new text of
/// every log that changes.
fn append_events(
    project_dir: &Path,
    schema: &Schema,
    records: &mut BTreeMap<String, Replay>,
    changes: &[Change],
    notes: &mut Vec<String>,
) -> Result<BTreeMap<String, (String, String)>, ChangeError> {
    let names = class_log_names(schema).map_err(text_error)?;
    let at = OffsetDateTime::now_utc();
    let mut logs: BTreeMap<String, (String, String)> = BTreeMap::new();
    for (number, change) in changes.iter().enumerate() {
        let error = |message: &str| ChangeError(format!("change {}: {message}", number + 1));
        let steps: Vec<merge::Step> = match change {
            Change::PutRecord { class, id, attrs } => {
                let cleared: Vec<String> = attrs
                    .iter()
                    .filter(|(_, value)| value.is_null())
                    .map(|(name, _)| name.clone())
                    .collect();
                let set: BTreeMap<String, Value> = attrs
                    .iter()
                    .filter(|(_, value)| !value.is_null())
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect();
                let exists = records
                    .get(class)
                    .and_then(|state| state.records.get(id))
                    .is_some_and(|record| !record.deleted);
                let mut operations = Vec::new();
                if !set.is_empty() || !exists {
                    operations.push(RecordOperation::Put { attrs: set });
                }
                if !cleared.is_empty() {
                    operations.push(RecordOperation::Unset {
                        attributes: cleared,
                    });
                }
                plain(class, id, operations)
            }
            Change::DeleteRecord { class, id } => plain(class, id, vec![RecordOperation::Delete]),
            Change::Merge { class, keep, other } => {
                merge::steps(schema, records, class, keep, other, notes).map_err(|e| error(&e.0))?
            }
            Change::Link {
                class,
                id,
                relation,
                to,
            }
            | Change::Unlink {
                class,
                id,
                relation,
                to,
            } => {
                let (relation, to) = (relation.clone(), to.clone());
                let operation = if matches!(change, Change::Link { .. }) {
                    RecordOperation::Link { relation, to }
                } else {
                    RecordOperation::Unlink { relation, to }
                };
                plain(class, id, vec![operation])
            }
            _ => continue,
        };
        for merge::Step {
            class,
            id,
            op,
            source,
        } in steps
        {
            let Some(file) = names.get(&class) else {
                return Err(error(&format!("there is no class named '{class}'")));
            };
            if !logs.contains_key(file) {
                let old = read_optional(&project_dir.join("data").join(file))?.unwrap_or_default();
                logs.insert(file.clone(), (old.clone(), old));
            }
            let (_, new) = logs.get_mut(file).expect("the log was just added");
            let event = RecordEvent {
                op,
                class: class.clone(),
                id,
                at,
                source: match change {
                    Change::Merge { .. } => source,
                    _ => Some("explore".to_string()),
                },
                valid_from: None,
                valid_to: None,
            };
            validate_event(schema, &event, records).map_err(|e| error(&e.message))?;
            let line = event.to_json_line().map_err(|e| error(&e.message))?;
            if !new.is_empty() && !new.ends_with('\n') {
                new.push('\n');
            }
            new.push_str(&line);
            new.push('\n');
            let members = ClassMembers::new(schema, &class).map_err(text_error)?;
            let state = records
                .get_mut(&class)
                .ok_or_else(|| error("the class has no records loaded"))?;
            apply_event(&mut state.records, event, &members, new.lines().count());
        }
    }
    // A log is replayed once more as a whole, so that what is written is what was checked.
    for (file, (_, new)) in &logs {
        let class = names
            .iter()
            .find(|(_, name)| *name == file)
            .map_or("", |(class, _)| class.as_str());
        replay(Cursor::new(new.as_bytes()), class, schema, None).map_err(text_error)?;
    }
    Ok(logs)
}

/// The operations of a change to one record.
fn plain(class: &str, id: &str, operations: Vec<RecordOperation>) -> Vec<merge::Step> {
    operations
        .into_iter()
        .map(|op| merge::Step {
            class: class.to_string(),
            id: id.to_string(),
            op,
            source: None,
        })
        .collect()
}

fn suite(text: Option<&str>) -> Result<Vec<Question>, ChangeError> {
    match text {
        None => Ok(Vec::new()),
        Some(text) => serde_json::from_str::<QuestionSuite>(text)
            .map(|suite| suite.questions)
            .map_err(|error| ChangeError(format!("{QUESTION_FILE}: {error}"))),
    }
}

/// The new text of the question file, when a change is about questions.
fn changed_questions(old: Option<&str>, changes: &[Change]) -> Result<Option<String>, ChangeError> {
    let touches = changes.iter().any(|change| {
        matches!(
            change,
            Change::SetQuestion { .. } | Change::RemoveQuestion { .. }
        )
    });
    if !touches {
        return Ok(None);
    }
    let mut questions = suite(old)?;
    for change in changes {
        match change {
            Change::SetQuestion { number, question } => {
                let question: Question = serde_json::from_value(question.clone())
                    .map_err(|error| ChangeError(format!("not a question: {error}")))?;
                match number {
                    None => questions.push(question),
                    Some(n) if (1..=questions.len()).contains(n) => questions[n - 1] = question,
                    Some(n) => return fail(format!("there is no question {n}")),
                }
            }
            Change::RemoveQuestion { number } => {
                if !(1..=questions.len()).contains(number) {
                    return fail(format!("there is no question {number}"));
                }
                questions.remove(number - 1);
            }
            _ => {}
        }
    }
    if questions.is_empty() {
        return fail("lattice test needs at least one question. Add a replacement before removing the last question");
    }
    let mut text =
        serde_json::to_string_pretty(&QuestionSuite { questions }).map_err(text_error)?;
    text.push('\n');
    Ok(Some(text))
}

/// Occurrence distinguishes questions with the same wording but different queries.
fn answers(
    schema: &Schema,
    records: &BTreeMap<String, Replay>,
    questions: Vec<Question>,
) -> BTreeMap<(String, usize), Result<bool, String>> {
    let mut counts = BTreeMap::new();
    questions
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let text = item.question.clone();
            let result = run_question_in_snapshot(schema, records, index + 1, item)
                .map(|result| result.passed)
                .map_err(|error| error.message);
            let count = counts.entry(text.clone()).or_insert(0);
            *count += 1;
            ((text, *count), result)
        })
        .collect()
}

/// The lines that differ, with three lines around them. Lines kept at the start and the end are
/// left out, and the rest are matched by their longest common run.
fn line_diff(old: &str, new: &str) -> String {
    let old: Vec<&str> = old.lines().collect();
    let new: Vec<&str> = new.lines().collect();
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let end = old[start..]
        .iter()
        .rev()
        .zip(new[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (a, b) = (&old[start..old.len() - end], &new[start..new.len() - end]);

    let mut marked: Vec<(char, &str)> = old[..start].iter().map(|l| (' ', *l)).collect();
    // shortcut: a quadratic table, so a very large middle is shown as removed and added. Use a
    // real diff if designs that large are edited in the page.
    if a.len().saturating_mul(b.len()) <= 4_000_000 {
        let width = b.len() + 1;
        let mut common = vec![0_u32; (a.len() + 1) * width];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                common[i * width + j] = if a[i] == b[j] {
                    common[(i + 1) * width + j + 1] + 1
                } else {
                    common[(i + 1) * width + j].max(common[i * width + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                marked.push((' ', a[i]));
                i += 1;
                j += 1;
            } else if j == b.len()
                || (i < a.len() && common[(i + 1) * width + j] >= common[i * width + j + 1])
            {
                marked.push(('-', a[i]));
                i += 1;
            } else {
                marked.push(('+', b[j]));
                j += 1;
            }
        }
    } else {
        marked.extend(a.iter().map(|l| ('-', *l)));
        marked.extend(b.iter().map(|l| ('+', *l)));
    }
    marked.extend(old[old.len() - end..].iter().map(|l| (' ', *l)));
    const SHOWN: usize = 200;

    let changed: Vec<usize> = (0..marked.len()).filter(|&i| marked[i].0 != ' ').collect();
    let mut out = String::new();
    let mut shown = 0;
    for &at in &changed {
        let from = at.saturating_sub(3).max(shown);
        if from > shown {
            out.push_str("@@\n");
        }
        let to = (at + 1).max(from);
        for (mark, line) in &marked[from..to] {
            out.push(*mark);
            out.push_str(line);
            out.push('\n');
        }
        shown = to;
        // Up to three lines after, stopping at the next change.
        while shown < marked.len().min(at + 4) && marked[shown].0 == ' ' {
            out.push(' ');
            out.push_str(marked[shown].1);
            out.push('\n');
            shown += 1;
        }
    }
    // A rewritten log can be very long; the page only needs to show what kind of change it is.
    let lines = out.lines().count();
    if lines > SHOWN {
        out = out
            .lines()
            .take(SHOWN)
            .map(|line| format!("{line}\n"))
            .collect();
        out.push_str(&format!("@@ {} more lines\n", lines - SHOWN));
    }
    out
}
