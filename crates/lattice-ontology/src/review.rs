//! Human approval of draft proposals before they enter the project ontology.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{self, BufRead, Write};
use std::path::Path;

use serde::Deserialize;

use crate::add::{self, AttributeSpec, Change, RelationSpec};
use crate::draft::{detail_id, synonym_id};
use crate::edit::Edit;
use crate::schema::Schema;

const EVIDENCE_PREVIEW_COUNT: usize = 3;

#[derive(Debug)]
pub(crate) struct ReviewError(String);

impl fmt::Display for ReviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ReviewError {}

pub(crate) struct ReviewSummary {
    pub applied: usize,
}

#[derive(Deserialize)]
struct SourceDocument {
    id: String,
    source: String,
    text: String,
}

#[derive(Clone, Deserialize)]
struct Evidence {
    proposal_id: String,
    document_id: String,
    source: String,
    line: usize,
    quote: String,
}

struct Proposal {
    support: usize,
    evidence: Vec<Evidence>,
    change: Change,
    inverse: Option<String>,
}

/// More about a class or attribute of the draft, offered once that was accepted.
struct Detail {
    id: String,
    class: String,
    attribute: Option<String>,
    kind: DetailKind,
    evidence: Vec<Evidence>,
}

enum DetailKind {
    /// The only values the attribute may hold, and the name of the enum that lists them.
    Values(String, Vec<String>),
    Description(String),
    Synonym(String),
}

/// Reviews a draft, checks each selected quote against its ingested source, and applies accepted
/// changes to `ontology.yaml` only after the user confirms the complete result.
pub(crate) fn review<R, F>(
    project_dir: &Path,
    draft_dir: &Path,
    min_support: usize,
    accept_all: bool,
    input: &mut R,
    mut say: F,
) -> Result<ReviewSummary, ReviewError>
where
    R: BufRead,
    F: FnMut(&str),
{
    if min_support == 0 {
        return Err(ReviewError("--min-support must be at least 1".to_string()));
    }
    let draft_ontology = draft_dir.join("ontology.yaml");
    if !draft_ontology.exists() {
        if draft_dir.is_dir() {
            let rejected_path = draft_dir.join("rejected.jsonl");
            if rejected_path.is_file() {
                say(&format!(
                    "This draft has no ontology proposal. See '{}'. Lower `lattice draft --min-support`, then move or remove '{}' before running draft again.\n",
                    rejected_path.display(),
                    draft_dir.display()
                ));
            } else {
                say(&format!(
                    "This draft has no ontology proposal. Lower `lattice draft --min-support`, then move or remove '{}' before running draft again.\n",
                    draft_dir.display()
                ));
            }
            return Ok(ReviewSummary { applied: 0 });
        }
        return Err(ReviewError(format!(
            "cannot find draft folder '{}'; run `lattice draft` first",
            draft_dir.display()
        )));
    }

    let draft_schema = load_valid_schema(&draft_ontology)?;
    let ontology_path = project_dir.join("ontology.yaml");
    if let Some(problem) = crate::files::link_problem(&ontology_path) {
        return Err(ReviewError(problem));
    }
    let permissions = std::fs::metadata(&ontology_path)
        .map_err(|error| {
            ReviewError(format!(
                "cannot read '{}': {error}",
                ontology_path.display()
            ))
        })?
        .permissions();
    if permissions.readonly() {
        return Err(ReviewError(format!(
            "'{}' is read-only; make it writable before reviewing",
            ontology_path.display()
        )));
    }
    let ontology = crate::report::load_file(&ontology_path).map_err(|error| {
        ReviewError(format!(
            "cannot read '{}': {error}",
            ontology_path.display()
        ))
    })?;
    let authored_classes = ontology.authored_classes;
    let existing_schema = match ontology.schema {
        Some(schema) if !ontology.report.has_errors() => schema,
        _ => {
            return Err(ReviewError(format!(
                "'{}' must pass `lattice check` before review can add proposals",
                ontology_path.display()
            )))
        }
    };

    let evidence_path = draft_dir.join("evidence.jsonl");
    let evidence = load_evidence(project_dir, &evidence_path)?;
    let mut proposals = make_proposals(&draft_schema, &evidence);
    // The proposals that support the most records come first.
    proposals.sort_by_key(|proposal| {
        (
            proposal.inverse.is_some(),
            std::cmp::Reverse(proposal.support),
        )
    });
    let details = make_details(&draft_schema, &evidence);
    if let Some(detail) = details.iter().find(|detail| detail.evidence.is_empty()) {
        return Err(ReviewError(format!(
            "draft {} has no verified evidence in '{}'",
            detail.title(),
            evidence_path.display()
        )));
    }
    let questions = load_questions(&draft_dir.join("questions.jsonl"))?;
    if let Some(proposal) = proposals
        .iter()
        .find(|proposal| proposal.evidence.is_empty())
    {
        return Err(ReviewError(format!(
            "draft proposal {} has no verified evidence in '{}'",
            change_description(&proposal.change),
            evidence_path.display()
        )));
    }
    let existing_classes: BTreeSet<String> = existing_schema
        .classes
        .iter()
        .map(|class| class.name.value.clone())
        .collect();
    // Imported classes are part of the checked design but cannot be changed in this file.
    let imported_classes: BTreeSet<String> = existing_schema.classes[authored_classes..]
        .iter()
        .map(|class| class.name.value.clone())
        .collect();
    let mut available_classes = existing_classes.clone();
    let mut accepted: Vec<String> = Vec::new();
    let mut accepted_ids = BTreeSet::new();
    let original_text = ontology.text;
    let mut updated = original_text.clone();
    let mut quit = false;

    for proposal in proposals
        .iter()
        .filter(|proposal| matches!(&proposal.change, Change::Class { .. }))
    {
        let Change::Class { name: class } = &proposal.change else {
            unreachable!("filtered class proposals have a class change")
        };
        let description = change_description(&proposal.change);
        if existing_classes.contains(class) {
            if imported_classes.contains(class) {
                say(&format!("Using imported class '{class}' for this draft.\n"));
            } else {
                say(&format!("Using existing class '{class}' for this draft.\n"));
            }
            continue;
        }
        if proposal.support < min_support {
            say(&format!(
                "Skipping {}: supported by {} document(s), below --min-support {min_support}.\n",
                description, proposal.support
            ));
            continue;
        }
        match choose(proposal, None, accept_all, input, &mut say)? {
            Choice::Accept => {
                updated = add::add_to_text_at(&ontology_path, &updated, &proposal.change)
                    .map_err(|error| ReviewError(format!("cannot apply {description}: {error}")))?;
                available_classes.insert(class.clone());
                accepted_ids.insert(proposal_id(&proposal.change));
                accepted.push(description);
            }
            Choice::Reject => remember_rejection(project_dir, &proposal_id(&proposal.change))?,
            Choice::Quit => {
                quit = true;
                break;
            }
        }
    }

    if !quit {
        for proposal in proposals
            .iter()
            .filter(|proposal| !matches!(&proposal.change, Change::Class { .. }))
        {
            let (class, member_name, target) = match &proposal.change {
                Change::Attribute { class, spec } => (class.as_str(), spec.name.as_str(), None),
                Change::Relation { class, spec } => (
                    class.as_str(),
                    spec.name.as_str(),
                    Some(spec.target.as_str()),
                ),
                Change::Class { .. } => unreachable!("class proposals were filtered out"),
            };
            let description = change_description(&proposal.change);
            if proposal.support < min_support {
                say(&format!(
                    "Skipping {}: supported by {} document(s), below --min-support {min_support}.\n",
                    description, proposal.support
                ));
                continue;
            }
            if !available_classes.contains(class) {
                say(&format!(
                    "Skipping {}: class '{class}' was not accepted and is not already in the ontology.\n",
                    description
                ));
                continue;
            }
            if imported_classes.contains(class) {
                say(&format!(
                    "Skipping {}: class '{class}' is defined in an imported ontology.\n",
                    description
                ));
                continue;
            }
            if let Some(target) = target {
                if !available_classes.contains(target) {
                    say(&format!(
                        "Skipping {}: target class '{target}' is not in the ontology.\n",
                        description
                    ));
                    continue;
                }
            }
            if member_exists(&existing_schema, class, member_name) {
                say(&format!(
                    "Skipping {}: this class already has a member with that name.\n",
                    description
                ));
                continue;
            }
            if let (Some(target), Some(inverse)) = (target, &proposal.inverse) {
                if !accepted_ids.contains(&format!("relation:{target}:{inverse}:{class}")) {
                    say(&format!(
                        "Skipping {description}: the forward link '{target}.{inverse}' was not accepted.\n"
                    ));
                    continue;
                }
            }
            let question = relation_question(&proposal.change, &questions);
            match choose(proposal, question, accept_all, input, &mut say)? {
                Choice::Accept => {
                    updated = add::add_to_text_at(&ontology_path, &updated, &proposal.change)
                        .map_err(|error| {
                            ReviewError(format!("cannot apply {description}: {error}"))
                        })?;
                    if let Some(inverse) = &proposal.inverse {
                        updated = crate::edit::apply(
                            &updated,
                            &Edit::Set {
                                path: ["classes", class, "relations", member_name, "inverse"]
                                    .map(str::to_string)
                                    .into(),
                                value: serde_json::json!(inverse),
                            },
                        )
                        .map_err(|error| {
                            ReviewError(format!("cannot apply {description}: {error}"))
                        })?;
                    }
                    accepted_ids.insert(proposal_id(&proposal.change));
                    accepted.push(description);
                }
                Choice::Reject => remember_rejection(project_dir, &proposal_id(&proposal.change))?,
                Choice::Quit => {
                    quit = true;
                    break;
                }
            }
        }
    }

    if !quit {
        // Only what was just accepted: a member that was there before keeps its own wording.
        for detail in details
            .iter()
            .filter(|detail| accepted_ids.contains(&detail.parent_id()))
        {
            let title = detail.title();
            let next = match detail.apply(&ontology_path, &updated) {
                Ok(next) => next,
                Err(reason) => {
                    say(&format!("Skipping {title}: {reason}.\n"));
                    continue;
                }
            };
            show_card(&title, &detail.evidence, None, &mut say);
            match ask(accept_all, input, &mut say)? {
                Choice::Accept => {
                    updated = next;
                    accepted.push(title);
                }
                Choice::Reject => remember_rejection(project_dir, &detail.id)?,
                Choice::Quit => break,
            }
        }
    }

    let tables = accepted_tables(&draft_schema, &existing_schema, &accepted_ids);
    if accepted.is_empty() && tables.is_empty() {
        say("No proposals were selected. ontology.yaml was left unchanged.\n");
        return Ok(ReviewSummary { applied: 0 });
    }

    if !accepted.is_empty() {
        say(&format!(
            "Ready to add {} proposal(s) to {}:\n",
            accepted.len(),
            ontology_path.display()
        ));
        for change in &accepted {
            say(&format!("  {change}\n"));
        }
    }
    if !tables.is_empty() {
        say("Ready to name the database tables in tables.yaml:\n");
        for (class, table) in &tables {
            say(&format!(
                "  {class}: {}\n",
                table["table"].as_str().unwrap_or_default()
            ));
        }
    }
    say("Apply these changes? [y/N]: ");
    if !confirm(input)? {
        say("No changes were written.\n");
        return Ok(ReviewSummary { applied: 0 });
    }

    let current_contents = crate::report::read_contents(&ontology_path).map_err(|error| {
        ReviewError(format!(
            "cannot recheck '{}': {error}",
            ontology_path.display()
        ))
    })?;
    let current_text = match current_contents {
        crate::report::Contents::Bytes(bytes) => bytes,
        crate::report::Contents::TooLarge(_) => {
            return Err(ReviewError(format!(
                "'{}' changed during review; no changes were written. Run `lattice review` again.",
                ontology_path.display()
            )))
        }
    };
    if current_text != original_text.as_bytes() {
        return Err(ReviewError(format!(
            "'{}' changed during review; no changes were written. Run `lattice review` again.",
            ontology_path.display()
        )));
    }
    let tables_path = project_dir.join("tables.yaml");
    let tables_text = if tables.is_empty() {
        None
    } else {
        if let Some(problem) = crate::files::link_problem(&tables_path) {
            return Err(ReviewError(problem));
        }
        let text = match std::fs::read_to_string(&tables_path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => "tables: {}\n".to_string(),
            Err(error) => return Err(io_review_error(error)),
        };
        let text = crate::edit::set_tables(&text, tables)
            .map_err(|error| ReviewError(format!("tables.yaml: {error}")))?;
        Some(text)
    };
    let mut files: Vec<(&Path, &[u8])> = Vec::new();
    if !accepted.is_empty() {
        files.push((&ontology_path, updated.as_bytes()));
    }
    if let Some(text) = &tables_text {
        files.push((&tables_path, text.as_bytes()));
    }
    crate::files::write_files_atomic(&files).map_err(|error| {
        let names: Vec<_> = files
            .iter()
            .map(|(path, _)| format!("'{}'", path.display()))
            .collect();
        ReviewError(format!("cannot write {}: {error}", names.join(" and ")))
    })?;
    if tables_text.is_some() {
        say("Named the database tables in tables.yaml.\n");
    }
    Ok(ReviewSummary {
        applied: accepted.len(),
    })
}

/// The tables of the draft for classes that have none yet, with the columns and links of the members
/// that were accepted or were there before.
fn accepted_tables(
    draft: &Schema,
    existing: &Schema,
    accepted: &BTreeSet<String>,
) -> BTreeMap<String, serde_json::Value> {
    let mut tables = BTreeMap::new();
    for class in &draft.classes {
        let name = class.name.value.as_str();
        let known = existing.classes.iter().find(|item| item.name.value == name);
        let Some(table) = &class.table else {
            continue;
        };
        if known.map_or(!accepted.contains(&format!("class:{name}")), |known| {
            known.table.is_some()
        }) {
            continue;
        }
        let was_accepted = |member: &str| {
            let relation = class
                .relations
                .iter()
                .find(|item| item.name.value == member);
            let id = match relation.and_then(|relation| relation.to.as_ref()) {
                Some(target) => format!("relation:{name}:{member}:{}", target.value),
                None => format!("attribute:{name}:{member}"),
            };
            accepted.contains(&id)
        };
        let had = |member: &str, many: bool| {
            let mut relations = known.iter().flat_map(|known| &known.relations);
            relations.any(|item| {
                item.name.value == member
                    && item.many.as_ref().is_some_and(|flag| flag.value) == many
            })
        };
        let had_attribute = |member: &str| {
            let mut attributes = known.iter().flat_map(|known| &known.attributes);
            attributes.any(|item| item.name.value == member)
        };
        let columns: serde_json::Map<_, _> = table
            .columns
            .iter()
            .filter(|(member, _)| {
                was_accepted(&member.value)
                    || had_attribute(&member.value)
                    || had(&member.value, false)
            })
            .map(|(member, column)| (member.value.clone(), column.value.as_str().into()))
            .collect();
        let links: serde_json::Map<_, _> = table
            .links
            .iter()
            .filter(|(member, _)| was_accepted(&member.value) || had(&member.value, true))
            .map(|(member, links)| {
                let links = serde_json::json!({
                    "table": links.name.value, "from": links.from.value, "to": links.to.value
                });
                (member.value.clone(), links)
            })
            .collect();
        let mut entry = serde_json::json!({"table": table.name.value});
        if let Some(id) = &table.id {
            entry["id"] = id.value.as_str().into();
        }
        if !columns.is_empty() {
            entry["columns"] = columns.into();
        }
        if !links.is_empty() {
            entry["links"] = links.into();
        }
        tables.insert(name.to_string(), entry);
    }
    tables
}

#[derive(Clone, Copy)]
enum Choice {
    Accept,
    Reject,
    Quit,
}

fn choose<R, F>(
    proposal: &Proposal,
    question: Option<&str>,
    accept_all: bool,
    input: &mut R,
    say: &mut F,
) -> Result<Choice, ReviewError>
where
    R: BufRead,
    F: FnMut(&str),
{
    show_card(
        &format!(
            "{} — supported by {} document(s)",
            change_description(&proposal.change),
            proposal.support
        ),
        &proposal.evidence,
        question,
        say,
    );
    ask(accept_all, input, say)
}

fn ask<R, F>(accept_all: bool, input: &mut R, say: &mut F) -> Result<Choice, ReviewError>
where
    R: BufRead,
    F: FnMut(&str),
{
    if accept_all {
        return Ok(Choice::Accept);
    }
    loop {
        say("Choose [a]ccept, [r]eject, or [q]uit: ");
        let mut answer = String::new();
        if input.read_line(&mut answer).map_err(io_review_error)? == 0 {
            return Ok(Choice::Quit);
        }
        match answer.trim().to_ascii_lowercase().as_str() {
            "a" | "accept" => return Ok(Choice::Accept),
            "r" | "reject" => return Ok(Choice::Reject),
            "q" | "quit" => return Ok(Choice::Quit),
            _ => say("Enter a, r, or q.\n"),
        }
    }
}

fn show_card<F>(title: &str, evidence: &[Evidence], question: Option<&str>, say: &mut F)
where
    F: FnMut(&str),
{
    say(&format!("\n{title}\n"));
    if let Some(question) = question {
        say(&format!("Question: {question} Recommended: accept.\n"));
    }
    for item in evidence.iter().take(EVIDENCE_PREVIEW_COUNT) {
        say(&format!(
            "  {}:{}  \"{}\"\n",
            item.source, item.line, item.quote
        ));
    }
    if evidence.len() > EVIDENCE_PREVIEW_COUNT {
        say(&format!(
            "  … and {} more evidence quote(s)\n",
            evidence.len() - EVIDENCE_PREVIEW_COUNT
        ));
    }
}

/// The question a relation card asks, if the draft asked one.
fn relation_question<'a>(
    change: &Change,
    questions: &'a BTreeMap<String, String>,
) -> Option<&'a str> {
    questions.get(&proposal_id(change)).map(String::as_str)
}

/// The id the draft gave this proposal, as in `evidence.jsonl` and `questions.jsonl`.
pub(crate) fn proposal_id(change: &Change) -> String {
    match change {
        Change::Class { name } => format!("class:{name}"),
        Change::Attribute { class, spec } => format!("attribute:{class}:{}", spec.name),
        Change::Relation { class, spec } => {
            format!("relation:{class}:{}:{}", spec.name, spec.target)
        }
    }
}

/// Records a rejection so a later draft of this project leaves the proposal out.
fn remember_rejection(project_dir: &Path, proposal_id: &str) -> Result<(), ReviewError> {
    let path = project_dir.join(crate::draft::REVIEW_REJECTIONS);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_review_error)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(io_review_error)?;
    writeln!(file, "{}", serde_json::json!({"proposal_id": proposal_id})).map_err(io_review_error)
}

#[derive(Deserialize)]
struct QuestionLine {
    proposal_id: String,
    question: String,
}

/// The questions the draft asked, by proposal id. A draft without `questions.jsonl` asks none.
fn load_questions(path: &Path) -> Result<BTreeMap<String, String>, ReviewError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => return Err(io_review_error(error)),
    };
    let mut questions = BTreeMap::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let item: QuestionLine = serde_json::from_str(line)
            .map_err(|error| ReviewError(format!("cannot read '{}': {error}", path.display())))?;
        questions.insert(item.proposal_id, item.question);
    }
    Ok(questions)
}

fn confirm<R: BufRead>(input: &mut R) -> Result<bool, ReviewError> {
    let mut answer = String::new();
    if input.read_line(&mut answer).map_err(io_review_error)? == 0 {
        return Ok(false);
    }
    Ok(matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

fn load_valid_schema(path: &Path) -> Result<Schema, ReviewError> {
    let loaded = crate::report::load_file(path)
        .map_err(|error| ReviewError(format!("cannot read '{}': {error}", path.display())))?;
    match loaded.schema {
        Some(schema) if !loaded.report.has_errors() => {
            check_reviewable_schema(&schema)?;
            Ok(schema)
        }
        _ => Err(ReviewError(format!(
            "'{}' is not a valid ontology proposal; run `lattice check {}`",
            path.display(),
            path.display()
        ))),
    }
}

fn check_reviewable_schema(schema: &Schema) -> Result<(), ReviewError> {
    if let Some(import) = schema.imports.first() {
        return Err(ReviewError(format!(
            "draft import '{}' cannot be applied by `lattice review` yet",
            import.name.value
        )));
    }
    for enum_def in &schema.enums {
        let name = &enum_def.name.value;
        let used = schema
            .classes
            .iter()
            .flat_map(|class| &class.attributes)
            .any(|attribute| attribute.ty.as_ref().is_some_and(|ty| ty.value == *name));
        if !used {
            return Err(ReviewError(format!(
                "draft enum '{name}' is not the type of any draft attribute, so `lattice review` cannot apply it"
            )));
        }
        if enum_def.description.is_some() {
            return Err(unsupported_field(&format!("enum '{name}'"), "description"));
        }
    }
    for class in &schema.classes {
        let class_name = &class.name.value;
        if !class.examples.is_empty() {
            return Err(unsupported_field(
                &format!("class '{class_name}'"),
                "examples",
            ));
        }
        if class.is_a.is_some() {
            return Err(unsupported_field(&format!("class '{class_name}'"), "is_a"));
        }
        if class.is_abstract.is_some() {
            return Err(unsupported_field(
                &format!("class '{class_name}'"),
                "abstract",
            ));
        }
        for attribute in &class.attributes {
            let member = format!("attribute '{}.{}'", class_name, attribute.name.value);
            if attribute.pattern.is_some() {
                return Err(unsupported_field(&member, "pattern"));
            }
            if attribute.min.is_some() {
                return Err(unsupported_field(&member, "min"));
            }
            if attribute.max.is_some() {
                return Err(unsupported_field(&member, "max"));
            }
            if attribute.unit.is_some() {
                return Err(unsupported_field(&member, "unit"));
            }
            if !attribute.examples.is_empty() {
                return Err(unsupported_field(&member, "examples"));
            }
        }
        for relation in &class.relations {
            let member = format!("relation '{}.{}'", class_name, relation.name.value);
            if relation.description.is_some() {
                return Err(unsupported_field(&member, "description"));
            }
        }
    }
    Ok(())
}

fn unsupported_field(proposal: &str, field: &str) -> ReviewError {
    ReviewError(format!(
        "draft {proposal} uses unsupported '{field}' metadata; `lattice review` will not discard it"
    ))
}

fn load_evidence(
    project_dir: &Path,
    path: &Path,
) -> Result<BTreeMap<String, Vec<Evidence>>, ReviewError> {
    let documents_path = project_dir.join(".lattice/ingest/documents.jsonl");
    let documents_text = std::fs::read_to_string(&documents_path).map_err(|error| {
        ReviewError(format!(
            "cannot read '{}': {error}",
            documents_path.display()
        ))
    })?;
    let mut documents = BTreeMap::new();
    for (index, line) in documents_text.lines().enumerate() {
        let document: SourceDocument = serde_json::from_str(line).map_err(|error| {
            ReviewError(format!(
                "'{}' line {} is invalid JSON: {error}",
                documents_path.display(),
                index + 1
            ))
        })?;
        if document.id.trim().is_empty() || document.source.trim().is_empty() {
            return Err(ReviewError(format!(
                "'{}' line {} must have non-empty id and source fields",
                documents_path.display(),
                index + 1
            )));
        }
        let id = document.id.clone();
        if documents.insert(id.clone(), document).is_some() {
            return Err(ReviewError(format!(
                "'{}' line {} repeats source document id '{}'",
                documents_path.display(),
                index + 1,
                id
            )));
        }
    }

    let text = std::fs::read_to_string(path)
        .map_err(|error| ReviewError(format!("cannot read '{}': {error}", path.display())))?;
    let mut evidence_by_proposal: BTreeMap<String, Vec<Evidence>> = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        let evidence: Evidence = serde_json::from_str(line).map_err(|error| {
            ReviewError(format!(
                "'{}' line {} is invalid JSON: {error}",
                path.display(),
                index + 1
            ))
        })?;
        let document = documents.get(&evidence.document_id).ok_or_else(|| {
            ReviewError(format!(
                "'{}' line {} refers to missing source document '{}'",
                path.display(),
                index + 1,
                evidence.document_id
            ))
        })?;
        if evidence.quote.trim().is_empty()
            || evidence.source != document.source
            || !source_line(&document.text, evidence.line)
                .is_some_and(|line| line.contains(&evidence.quote))
        {
            return Err(ReviewError(format!(
                "'{}' line {} has a quote that does not match its source document",
                path.display(),
                index + 1
            )));
        }
        evidence_by_proposal
            .entry(evidence.proposal_id.clone())
            .or_default()
            .push(evidence);
    }
    Ok(evidence_by_proposal)
}

fn source_line(text: &str, wanted: usize) -> Option<&str> {
    if wanted == 0 {
        return None;
    }
    let bytes = text.as_bytes();
    let mut line = 1;
    let mut start = 0;
    let mut index = 0;
    while index < bytes.len() {
        if matches!(bytes[index], b'\r' | b'\n') {
            if line == wanted {
                return text.get(start..index);
            }
            if bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n') {
                index += 1;
            }
            start = index + 1;
            line += 1;
        }
        index += 1;
    }
    (line == wanted).then(|| &text[start..])
}

fn make_proposals(
    schema: &Schema,
    evidence_by_proposal: &BTreeMap<String, Vec<Evidence>>,
) -> Vec<Proposal> {
    let mut proposals = Vec::new();
    for class in &schema.classes {
        let class_name = class.name.value.clone();
        let class_id = format!("class:{class_name}");
        proposals.push(make_proposal(
            &class_id,
            Change::Class {
                name: class_name.clone(),
            },
            evidence_by_proposal,
        ));
        for attribute in &class.attributes {
            let name = attribute.name.value.clone();
            let id = format!("attribute:{class_name}:{name}");
            let ty = attribute
                .ty
                .as_ref()
                .map(|ty| ty.value.clone())
                // The list of allowed values is a card of its own, after this one.
                .filter(|ty| !schema.enums.iter().any(|item| item.name.value == *ty))
                .unwrap_or_else(|| "string".to_string());
            proposals.push(make_proposal(
                &id,
                Change::Attribute {
                    class: class_name.clone(),
                    spec: AttributeSpec {
                        name,
                        ty,
                        required: attribute.required.as_ref().is_some_and(|flag| flag.value),
                        unique: attribute.unique.as_ref().is_some_and(|flag| flag.value),
                        many: attribute.many.as_ref().is_some_and(|flag| flag.value),
                    },
                },
                evidence_by_proposal,
            ));
        }
        for relation in &class.relations {
            let name = relation.name.value.clone();
            let target = relation
                .to
                .as_ref()
                .map_or_else(String::new, |target| target.value.clone());
            let id = format!("relation:{class_name}:{name}:{target}");
            let mut proposal = make_proposal(
                &id,
                Change::Relation {
                    class: class_name.clone(),
                    spec: RelationSpec {
                        name,
                        target,
                        many: relation.many.as_ref().is_some_and(|flag| flag.value),
                        required: relation.required.as_ref().is_some_and(|flag| flag.value),
                    },
                },
                evidence_by_proposal,
            );
            proposal.inverse = relation.inverse.as_ref().map(|name| name.value.clone());
            proposals.push(proposal);
        }
    }
    proposals
}

fn make_details(
    schema: &Schema,
    evidence_by_proposal: &BTreeMap<String, Vec<Evidence>>,
) -> Vec<Detail> {
    let mut details = Vec::new();
    let mut add = |class: &str, attribute: Option<&str>, id: String, kind: DetailKind| {
        details.push(Detail {
            evidence: evidence_by_proposal.get(&id).cloned().unwrap_or_default(),
            id,
            class: class.to_string(),
            attribute: attribute.map(str::to_string),
            kind,
        });
    };
    for class in &schema.classes {
        let name = class.name.value.as_str();
        let members = class.attributes.iter().map(|attribute| {
            (
                Some(attribute.name.value.as_str()),
                &attribute.description,
                &attribute.synonyms,
            )
        });
        for (attribute, description, synonyms) in
            std::iter::once((None, &class.description, &class.synonyms)).chain(members)
        {
            if let Some(text) = description {
                add(
                    name,
                    attribute,
                    detail_id("description", name, attribute),
                    DetailKind::Description(text.value.clone()),
                );
            }
            for synonym in synonyms {
                add(
                    name,
                    attribute,
                    synonym_id(name, attribute, &synonym.value),
                    DetailKind::Synonym(synonym.value.clone()),
                );
            }
        }
        for attribute in &class.attributes {
            let allowed = attribute
                .ty
                .as_ref()
                .and_then(|ty| schema.enums.iter().find(|item| item.name.value == ty.value));
            if let Some(allowed) = allowed {
                let attribute = attribute.name.value.as_str();
                add(
                    name,
                    Some(attribute),
                    detail_id("values", name, Some(attribute)),
                    DetailKind::Values(
                        allowed.name.value.clone(),
                        allowed
                            .values
                            .iter()
                            .map(|value| value.name.value.clone())
                            .collect(),
                    ),
                );
            }
        }
    }
    details
}

impl Detail {
    fn parent_id(&self) -> String {
        match &self.attribute {
            Some(attribute) => format!("attribute:{}:{attribute}", self.class),
            None => format!("class:{}", self.class),
        }
    }

    fn title(&self) -> String {
        let of = match &self.attribute {
            Some(attribute) => format!("{}.{attribute}", self.class),
            None => self.class.clone(),
        };
        match &self.kind {
            DetailKind::Values(_, values) => {
                format!("allowed values of {of}: only {}", values.join(", "))
            }
            DetailKind::Description(text) => format!("description of {of}: \"{text}\""),
            DetailKind::Synonym(text) => format!("synonym of {of}: \"{text}\""),
        }
    }

    /// The ontology text with this detail added, or why it cannot be.
    fn apply(&self, ontology_path: &Path, text: &str) -> Result<String, String> {
        let mut path = vec!["classes".to_string(), self.class.clone()];
        if let Some(attribute) = &self.attribute {
            path.extend(["attributes".to_string(), attribute.clone()]);
        }
        let set = |text: &str, path: Vec<String>, value: serde_json::Value| {
            crate::edit::apply(text, &Edit::Set { path, value }).map_err(|error| error.to_string())
        };
        let schema = crate::report::load_file_bytes(ontology_path, text.as_bytes())
            .schema
            .ok_or("the ontology cannot be read")?;
        let edited = match &self.kind {
            DetailKind::Values(name, values) => {
                let taken = schema.enums.iter().any(|item| item.name.value == *name)
                    || schema.classes.iter().any(|item| item.name.value == *name);
                if taken {
                    return Err(format!("the name {name} is already taken"));
                }
                let list = vec!["enums".to_string(), name.clone(), "values".to_string()];
                let text = set(text, list, serde_json::json!(values))?;
                path.push("type".to_string());
                set(&text, path, serde_json::json!(name))?
            }
            DetailKind::Description(description) => {
                path.push("description".to_string());
                set(text, path, serde_json::json!(description))?
            }
            DetailKind::Synonym(synonym) => {
                let class = schema
                    .classes
                    .iter()
                    .find(|item| item.name.value == self.class)
                    .ok_or("its class is missing")?;
                let current = match &self.attribute {
                    None => &class.synonyms,
                    Some(name) => class
                        .attributes
                        .iter()
                        .find(|item| item.name.value == *name)
                        .map(|item| &item.synonyms)
                        .ok_or("its attribute is missing")?,
                };
                let mut all: Vec<&str> = current.iter().map(|item| item.value.as_str()).collect();
                all.push(synonym);
                path.push("synonyms".to_string());
                set(text, path, serde_json::json!(all))?
            }
        };
        let checked = crate::report::load_file_bytes(ontology_path, edited.as_bytes());
        if checked.report.has_errors() {
            return Err("the ontology would no longer pass `lattice check`".to_string());
        }
        Ok(edited)
    }
}

fn make_proposal(
    id: &str,
    change: Change,
    evidence_by_proposal: &BTreeMap<String, Vec<Evidence>>,
) -> Proposal {
    let evidence = evidence_by_proposal.get(id).cloned().unwrap_or_default();
    let support = evidence
        .iter()
        .map(|item| item.document_id.as_str())
        .collect::<BTreeSet<_>>()
        .len();
    Proposal {
        support,
        evidence,
        change,
        inverse: None,
    }
}

fn member_exists(schema: &Schema, class: &str, name: &str) -> bool {
    schema
        .classes
        .iter()
        .find(|item| item.name.value == class)
        .is_some_and(|class| {
            class.attributes.iter().any(|item| item.name.value == name)
                || class.relations.iter().any(|item| item.name.value == name)
                || class.metrics.iter().any(|item| item.name.value == name)
        })
}

fn change_description(change: &Change) -> String {
    match change {
        Change::Class { name } => format!("class {name}"),
        Change::Attribute { class, spec } => format!(
            "attribute {class}.{} (type {}; {}; {}; {})",
            spec.name,
            spec.ty,
            if spec.required {
                "required"
            } else {
                "optional"
            },
            if spec.unique { "unique" } else { "not unique" },
            if spec.many {
                if spec.required {
                    "one or more values"
                } else {
                    "zero or more values"
                }
            } else if spec.required {
                "exactly one value"
            } else {
                "zero or one value"
            }
        ),
        Change::Relation { class, spec } => format!(
            "relation {class}.{} → {} ({})",
            spec.name,
            spec.target,
            match (spec.many, spec.required) {
                (false, false) => "zero or one",
                (false, true) => "exactly one",
                (true, false) => "zero or more",
                (true, true) => "one or more",
            }
        ),
    }
}

fn io_review_error(error: io::Error) -> ReviewError {
    ReviewError(format!("cannot read review input: {error}"))
}
