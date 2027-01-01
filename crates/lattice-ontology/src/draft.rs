//! Grounded heuristic proposals from ingested documents.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde::{Deserialize, Serialize};

#[cfg(feature = "sqlite")]
mod database;
mod sql;
mod tables;

mod bundle;
mod model;

use bundle::*;
#[cfg(feature = "sqlite")]
pub(crate) use database::schema_text;
use model::*;

/// Proposals a person rejected in review. A later draft leaves them out.
pub(crate) const REVIEW_REJECTIONS: &str = ".lattice/review-rejections.jsonl";

const STOP_WORDS: &[&str] = &[
    "a", "all", "an", "and", "another", "any", "at", "both", "but", "each", "every", "for", "from",
    "he", "her", "his", "how", "i", "if", "in", "it", "its", "many", "me", "my", "no", "not", "of",
    "off", "on", "our", "own", "she", "some", "that", "the", "their", "they", "these", "this",
    "those", "then", "we", "when", "where", "what", "which", "who", "whom", "whose", "with", "why",
    "you", "your", "yours",
];
const MODEL_PROMPT_VERSION: &str = "extract-v3";
const HEURISTIC_PROMPT_VERSION: &str = "heuristic-v2";
const MODEL_CHUNK_BYTES: usize = 4_800;

pub(crate) struct DraftOptions {
    pub provider: crate::model::Provider,
    pub model: Option<String>,
    pub base_url: Option<String>,
    pub min_support: Option<usize>,
    pub consent_hosted: bool,
    pub max_tokens: usize,
}

#[derive(Deserialize)]
struct Document {
    id: String,
    source: String,
    text: String,
    #[serde(skip)]
    line_starts: Vec<usize>,
}

#[derive(Clone, Serialize)]
struct Evidence {
    proposal_id: String,
    document_id: String,
    source: String,
    line: usize,
    quote: String,
}

#[derive(Serialize)]
struct Proposal {
    id: String,
    kind: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ty: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    values: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    required: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    unique: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    many: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    inverse: Option<String>,
    support: usize,
}

#[derive(Serialize)]
pub(crate) struct AcceptedProposal {
    #[serde(flatten)]
    proposal: Proposal,
    evidence: Vec<Evidence>,
}

#[derive(Serialize)]
pub(crate) struct DraftCounts {
    classes: usize,
    attributes: usize,
    relations: usize,
    rejected: usize,
}

/// Deterministic in-memory result of the heuristic proposal pipeline, used by the read-only MCP
/// tool. It contains no elapsed time, timestamps, or file paths beyond evidence sources.
#[derive(Serialize)]
pub(crate) struct HeuristicOutcome {
    provider: &'static str,
    prompt_version: &'static str,
    documents: usize,
    min_support: usize,
    counts: DraftCounts,
    ontology_yaml: Option<String>,
    proposals: Vec<AcceptedProposal>,
    rejected: Vec<Rejected>,
}

struct Evaluation {
    class_candidate_count: usize,
    remembered: usize,
    accepted_proposals: Vec<AcceptedProposal>,
    rejected: Vec<Rejected>,
    questions: Vec<String>,
    ontology: Option<String>,
    classes: usize,
    attributes: usize,
    relations: usize,
}

struct Candidate {
    id: String,
    kind: String,
    name: String,
    class: Option<String>,
    target: Option<String>,
    ty: Option<String>,
    /// What a detail says: the allowed values, the description, or the synonym.
    values: Vec<String>,
    /// Set only when a database schema declares it.
    required: bool,
    unique: bool,
    /// Allows more than one target.
    many: bool,
    inverse: Option<String>,
    type_conflict: bool,
    /// Set for table structure, whose one document is enough support.
    structural: bool,
    /// A question for a person to confirm, with the drafter's recommended answer: accept.
    question: Option<String>,
    documents: BTreeSet<String>,
    evidence: Vec<Evidence>,
    evidence_keys: HashSet<(String, usize, String)>,
}

struct ModelChunk {
    document: usize,
    start: usize,
    end: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelResponse {
    classes: Vec<ModelClass>,
    attributes: Vec<ModelAttribute>,
    relations: Vec<ModelRelation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelClass {
    name: String,
    quote: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    synonyms: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelAttribute {
    class: String,
    name: String,
    #[serde(rename = "type")]
    ty: String,
    quote: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    synonyms: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelRelation {
    class: String,
    name: String,
    to: String,
    quote: String,
}

impl Candidate {
    fn new(
        id: &str,
        kind: &str,
        name: &str,
        class: Option<&str>,
        target: Option<&str>,
        ty: Option<&str>,
    ) -> Self {
        Self {
            id: id.to_string(),
            kind: kind.to_string(),
            name: name.to_string(),
            class: class.map(str::to_string),
            target: target.map(str::to_string),
            ty: ty.map(str::to_string),
            values: Vec::new(),
            required: false,
            unique: false,
            many: false,
            inverse: None,
            type_conflict: false,
            structural: false,
            question: None,
            documents: BTreeSet::new(),
            evidence: Vec::new(),
            evidence_keys: HashSet::new(),
        }
    }

    /// A detail says more about a class or attribute, and means nothing without it.
    fn is_detail(&self) -> bool {
        matches!(self.kind.as_str(), "values" | "description" | "synonym")
    }

    /// The proposal a detail belongs to.
    fn parent_id(&self) -> String {
        match &self.class {
            Some(class) => format!("attribute:{class}:{}", self.name),
            None => format!("class:{}", self.name),
        }
    }
}

/// The id of a detail of a class, or of one of its attributes.
pub(crate) fn detail_id(kind: &str, class: &str, attribute: Option<&str>) -> String {
    match attribute {
        Some(attribute) => format!("{kind}:{class}.{attribute}"),
        None => format!("{kind}:{class}"),
    }
}

/// The id of one synonym, which is a proposal of its own.
pub(crate) fn synonym_id(class: &str, attribute: Option<&str>, synonym: &str) -> String {
    format!("{}={synonym}", detail_id("synonym", class, attribute))
}

#[derive(Debug)]
pub(crate) struct DraftError {
    path: PathBuf,
    source: String,
    pub external: bool,
}

impl fmt::Display for DraftError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.source)
    }
}

impl std::error::Error for DraftError {}

fn error(path: &Path, source: impl Into<String>) -> DraftError {
    DraftError {
        path: path.to_path_buf(),
        source: source.into(),
        external: false,
    }
}

fn external_error(path: &Path, source: impl Into<String>) -> DraftError {
    DraftError {
        path: path.to_path_buf(),
        source: source.into(),
        external: true,
    }
}

pub(crate) struct DraftSummary {
    pub classes: usize,
    pub attributes: usize,
    pub relations: usize,
    pub rejected: usize,
    /// Rejected proposals hidden because an earlier review rejected them; included in `rejected`.
    pub remembered: usize,
    pub ontology_written: bool,
}

fn load_documents(project_dir: &Path) -> Result<(PathBuf, Vec<Document>), DraftError> {
    let ingest_path = project_dir.join(".lattice/ingest/documents.jsonl");
    let file = std::fs::File::open(&ingest_path)
        .map_err(|source| error(&ingest_path, format!("cannot read documents: {source}")))?;
    let mut documents = Vec::new();
    let mut document_ids = BTreeSet::new();
    for (index, line) in BufReader::new(file).lines().enumerate() {
        let line =
            line.map_err(|source| error(&ingest_path, format!("cannot read documents: {source}")))?;
        push_document(
            &ingest_path,
            &line,
            index,
            &mut documents,
            &mut document_ids,
        )?;
    }
    if documents.is_empty() {
        return Err(error(&ingest_path, "no ingested documents were found"));
    }
    Ok((ingest_path, documents))
}

fn resolve_threshold(
    documents: &[Document],
    min_support: Option<usize>,
) -> Result<usize, DraftError> {
    let threshold = min_support.unwrap_or(if documents.len() >= 5 { 2 } else { 1 });
    if threshold == 0 {
        return Err(error(Path::new("--min-support"), "must be at least 1"));
    }
    Ok(threshold)
}

fn no_class_candidates_error(ingest_path: &Path, skipped_chunks: &[String]) -> DraftError {
    let skipped = if skipped_chunks.is_empty() {
        String::new()
    } else {
        format!(" Skipped model chunks: {}.", skipped_chunks.join("; "))
    };
    error(
        ingest_path,
        format!("no class candidates were found in the source documents; add explicit class names and run draft again.{skipped}"),
    )
}

fn evaluate_candidates(
    documents: &[Document],
    candidates: BTreeMap<String, Candidate>,
    threshold: usize,
    provider: crate::model::Provider,
    output_dir: &Path,
    remembered: &BTreeSet<String>,
) -> Result<Evaluation, DraftError> {
    let document_text: HashMap<&str, &str> = documents
        .iter()
        .map(|document| (document.id.as_str(), document.text.as_str()))
        .collect();
    let all: Vec<Candidate> = candidates.into_values().collect();
    let (remembered_candidates, mut candidates): (Vec<Candidate>, Vec<Candidate>) = all
        .into_iter()
        .partition(|candidate| remembered.contains(&candidate.id));
    let mut remembered_rejections: Vec<Rejected> = remembered_candidates
        .iter()
        .map(|candidate| Rejected {
            proposal: proposal(candidate),
            reason: "rejected in an earlier review; see .lattice/review-rejections.jsonl"
                .to_string(),
            evidence: Vec::new(),
        })
        .collect();
    let class_candidate_count = candidates
        .iter()
        .filter(|candidate| candidate.kind == "class")
        .count();
    let mut grounded_by_id = BTreeMap::new();
    for candidate in &mut candidates {
        let grounded: Vec<Evidence> = candidate
            .evidence
            .iter()
            .filter(|item| {
                !item.quote.trim().is_empty()
                    && document_text
                        .get(item.document_id.as_str())
                        .is_some_and(|text| is_grounded(text, &item.quote))
            })
            .cloned()
            .collect();
        candidate.documents = grounded
            .iter()
            .map(|item| item.document_id.clone())
            .collect();
        grounded_by_id.insert(candidate.id.clone(), grounded);
    }
    let accepted_classes: BTreeSet<String> = candidates
        .iter()
        .filter(|candidate| {
            candidate.kind == "class"
                && (candidate.structural || candidate.documents.len() >= threshold)
                && grounded_by_id
                    .get(&candidate.id)
                    .is_some_and(|evidence| !evidence.is_empty())
        })
        .map(|candidate| candidate.name.clone())
        .collect();
    let conflicting_members =
        conflicting_members(&candidates, &grounded_by_id, threshold, &accepted_classes);
    let mut accepted = Vec::new();
    let mut accepted_proposals = Vec::new();
    let mut rejected = std::mem::take(&mut remembered_rejections);
    let mut questions = Vec::new();
    // Details come last, when it is known whether what they describe was accepted.
    candidates.sort_by_key(|candidate| (candidate.is_detail(), candidate.inverse.is_some()));
    let mut accepted_ids = BTreeSet::new();
    let mut type_names = accepted_classes.clone();
    for candidate in candidates {
        let grounded = grounded_by_id.remove(&candidate.id).unwrap_or_default();
        let reason = rejection_reason(
            &candidate,
            &grounded,
            threshold,
            &accepted_classes,
            &conflicting_members,
        )
        .or_else(|| {
            candidate.inverse.as_ref().and_then(|inverse| {
                let class = candidate.class.as_deref()?;
                let target = candidate.target.as_deref()?;
                (!accepted_ids.contains(&format!("relation:{target}:{inverse}:{class}")))
                    .then(|| "the forward link was not proposed".to_string())
            })
        })
        .or_else(|| {
            (candidate.is_detail() && !accepted_ids.contains(&candidate.parent_id()))
                .then(|| "what it describes was not proposed".to_string())
        })
        .or_else(|| {
            (candidate.kind == "values" && !type_names.insert(enum_name(&candidate)))
                .then(|| format!("the name {} is already taken", enum_name(&candidate)))
        });
        let proposal = proposal(&candidate);
        if let Some(reason) = reason {
            rejected.push(Rejected {
                proposal,
                reason,
                evidence: grounded,
            });
        } else {
            if let Some(question) = &candidate.question {
                questions.push(
                    serde_json::json!({
                        "proposal_id": candidate.id,
                        "question": question,
                        "recommended": "accept",
                    })
                    .to_string(),
                );
            }
            accepted_ids.insert(candidate.id.clone());
            accepted_proposals.push(AcceptedProposal {
                proposal,
                evidence: grounded,
            });
            accepted.push(candidate);
        }
    }
    let classes = accepted.iter().filter(|item| item.kind == "class").count();
    let attributes = accepted
        .iter()
        .filter(|item| item.kind == "attribute")
        .count();
    let relations = accepted
        .iter()
        .filter(|item| item.kind == "relation")
        .count();
    let ontology = (classes > 0).then(|| ontology_text(&accepted, provider));
    if let Some(ontology) = &ontology {
        let report = crate::report::check_text(ontology);
        if report.has_errors() {
            return Err(error(
                output_dir,
                format!(
                    "the generated draft did not pass lattice check:\n{}",
                    crate::report::render(&report, "draft/ontology.yaml", ontology)
                ),
            ));
        }
    }
    Ok(Evaluation {
        class_candidate_count,
        remembered: remembered_candidates.len(),
        accepted_proposals,
        rejected,
        questions,
        ontology,
        classes,
        attributes,
        relations,
    })
}

/// The pure, in-memory heuristic pipeline shared with `draft --provider none`. It reads the
/// ingest file and returns the deterministic proposals without writing a bundle, creating a
/// client, or touching the model cache.
pub(crate) fn heuristic_proposals(
    project_dir: &Path,
    min_support: Option<usize>,
) -> Result<HeuristicOutcome, DraftError> {
    let (ingest_path, documents) = load_documents(project_dir)?;
    let threshold = resolve_threshold(&documents, min_support)?;
    let output_dir = project_dir.join("draft");
    let mut candidates = BTreeMap::new();
    collect_candidates(&documents, &mut candidates)?;
    let remembered = remembered_rejections(project_dir)?;
    let evaluated = evaluate_candidates(
        &documents,
        candidates,
        threshold,
        crate::model::Provider::Heuristic,
        &output_dir,
        &remembered,
    )?;
    if evaluated.class_candidate_count == 0 {
        return Err(no_class_candidates_error(&ingest_path, &[]));
    }
    Ok(HeuristicOutcome {
        provider: crate::model::Provider::Heuristic.name(),
        prompt_version: HEURISTIC_PROMPT_VERSION,
        documents: documents.len(),
        min_support: threshold,
        counts: DraftCounts {
            classes: evaluated.classes,
            attributes: evaluated.attributes,
            relations: evaluated.relations,
            rejected: evaluated.rejected.len(),
        },
        ontology_yaml: evaluated.ontology,
        proposals: evaluated.accepted_proposals,
        rejected: evaluated.rejected,
    })
}

pub(crate) fn draft<R, F>(
    project_dir: &Path,
    options: DraftOptions,
    input: &mut R,
    mut say: F,
) -> Result<DraftSummary, DraftError>
where
    R: BufRead,
    F: FnMut(&str),
{
    let started = Instant::now();
    let output_dir = project_dir.join("draft");
    let (ingest_path, documents) = load_documents(project_dir)?;
    let threshold = resolve_threshold(&documents, options.min_support)?;
    check_output(&output_dir)?;
    let mut candidates = BTreeMap::new();
    let client = match options.provider {
        crate::model::Provider::Heuristic => None,
        provider => Some(
            crate::model::Client::new(
                provider,
                options.model.as_deref().unwrap_or(""),
                options.base_url.as_deref(),
                options.max_tokens,
            )
            .map_err(|message| error(&ingest_path, message))?,
        ),
    };
    let mut skipped_chunks = Vec::new();
    if let Some(client) = &client {
        if client.is_hosted() {
            request_hosted_consent(&documents, client, options.consent_hosted, input, &mut say)?;
        }
        // Rules read a table better than a model does, and its rows stay on this machine.
        tables::collect_table_candidates(&documents, &mut candidates);
        collect_model_candidates(
            project_dir,
            &documents,
            client,
            &mut candidates,
            &mut skipped_chunks,
        )?;
    } else {
        collect_candidates(&documents, &mut candidates)?;
    }

    let remembered = remembered_rejections(project_dir)?;
    let evaluated = evaluate_candidates(
        &documents,
        candidates,
        threshold,
        options.provider,
        &output_dir,
        &remembered,
    )?;
    if evaluated.class_candidate_count == 0 {
        return Err(no_class_candidates_error(&ingest_path, &skipped_chunks));
    }
    let class_count = evaluated.classes;
    let attribute_count = evaluated.attributes;
    let relation_count = evaluated.relations;
    let rejected_count = evaluated.rejected.len();
    let ontology = evaluated.ontology;
    let questions = evaluated.questions;
    let mut evidence = Vec::new();
    for accepted in &evaluated.accepted_proposals {
        for item in &accepted.evidence {
            evidence.push(
                serde_json::to_string(item)
                    .map_err(|source| error(&output_dir, source.to_string()))?,
            );
        }
    }
    let mut rejected = Vec::new();
    for item in &evaluated.rejected {
        rejected.push(
            serde_json::to_string(item).map_err(|source| error(&output_dir, source.to_string()))?,
        );
    }
    let provider_name = options.provider.name();
    let model_name = if client.is_some() {
        options.model.as_deref().unwrap_or("none")
    } else {
        "none"
    };
    let prompt_version = if client.is_some() {
        MODEL_PROMPT_VERSION
    } else {
        HEURISTIC_PROMPT_VERSION
    };
    let skipped_report = if skipped_chunks.is_empty() {
        "None".to_string()
    } else {
        skipped_chunks.join(", ")
    };
    let report = format!(
        "# Draft report\n\n- Provider: {provider_name}\n- Model: {model_name}\n- Prompt version: {prompt_version}\n- Documents: {}\n- Proposals: {} classes, {} attributes, {} relations\n- Rejected: {}\n- Chunks skipped after invalid model output: {}\n- Minimum support: {} document(s)\n- Elapsed: {} ms\n\nSkipped chunks: {skipped_report}\n\n{}\n",
        documents.len(),
        class_count,
        attribute_count,
        relation_count,
        rejected_count,
        skipped_chunks.len(),
        threshold,
        started.elapsed().as_millis(),
        if class_count == 0 {
            "No class proposals met the support threshold, so no ontology was generated. Review rejected.jsonl, then move or remove draft/ before rerunning with a lower --min-support."
        } else {
            "Review every proposal and its evidence before using the ontology. Proposed types and relationships need human confirmation."
        }
    );
    let accepted_ids = evaluated.accepted_proposals.iter();
    let accepted_ids = accepted_ids.map(|item| item.proposal.id.as_str()).collect();
    let (tables, without_key) = sql::tables_text(&documents, &accepted_ids);
    if !without_key.is_empty() {
        say(&format!(
            "tables.yaml leaves out {}: no single column tells the rows apart.\n",
            without_key.join(", ")
        ));
    }
    write_bundle(
        &output_dir,
        ontology.as_deref(),
        tables.as_deref(),
        &evidence,
        &rejected,
        &questions,
        &report,
    )?;
    Ok(DraftSummary {
        classes: class_count,
        attributes: attribute_count,
        relations: relation_count,
        rejected: rejected_count,
        remembered: evaluated.remembered,
        ontology_written: ontology.is_some(),
    })
}

fn rejection_reason(
    candidate: &Candidate,
    grounded: &[Evidence],
    threshold: usize,
    accepted_classes: &BTreeSet<String>,
    conflicting_members: &BTreeSet<(String, String)>,
) -> Option<String> {
    if grounded.is_empty() {
        return Some("no quote matched its source document".to_string());
    }
    if !candidate.structural && candidate.documents.len() < threshold {
        return Some(format!(
            "supported by {} document(s), below --min-support {threshold}",
            candidate.documents.len()
        ));
    }
    match candidate.kind.as_str() {
        "class" | "values" | "description" | "synonym" => None,
        "attribute" => {
            let key = (
                candidate.class.clone().unwrap_or_default(),
                candidate.name.clone(),
            );
            if candidate.type_conflict {
                Some("conflicting attribute types were proposed for this member".to_string())
            } else if !matches!(
                candidate.ty.as_deref(),
                Some("string" | "integer" | "decimal" | "boolean" | "date" | "datetime")
            ) {
                Some(format!(
                    "attribute type '{}' is not supported",
                    candidate.ty.as_deref().unwrap_or_default()
                ))
            } else if conflicting_members.contains(&key) {
                Some("this name conflicts with another proposed member of the class".to_string())
            } else if crate::names::is_reserved(&candidate.name) {
                Some(format!(
                    "'{}' is reserved and cannot be used as an attribute name",
                    candidate.name
                ))
            } else if !candidate
                .class
                .as_ref()
                .is_some_and(|class| accepted_classes.contains(class))
            {
                Some("its class did not meet --min-support".to_string())
            } else {
                None
            }
        }
        "relation" => {
            let class = candidate.class.as_deref().unwrap_or_default();
            let target = candidate.target.as_deref().unwrap_or_default();
            if conflicting_members.contains(&(class.to_string(), candidate.name.clone())) {
                Some("this name conflicts with another proposed member of the class".to_string())
            } else if crate::names::is_reserved(&candidate.name) {
                Some(format!(
                    "'{}' is reserved and cannot be used as a relation name",
                    candidate.name
                ))
            } else if !accepted_classes.contains(class) {
                Some("its class did not meet --min-support".to_string())
            } else if !accepted_classes.contains(target) {
                Some(format!(
                    "target class '{target}' did not meet --min-support"
                ))
            } else {
                None
            }
        }
        _ => Some("unknown proposal kind".to_string()),
    }
}

fn conflicting_members(
    candidates: &[Candidate],
    grounded_by_id: &BTreeMap<String, Vec<Evidence>>,
    threshold: usize,
    accepted_classes: &BTreeSet<String>,
) -> BTreeSet<(String, String)> {
    let mut targets_by_relation: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
    let mut attribute_names = BTreeSet::new();
    for candidate in candidates.iter().filter(|candidate| {
        (candidate.structural || candidate.documents.len() >= threshold)
            && grounded_by_id
                .get(&candidate.id)
                .is_some_and(|evidence| !evidence.is_empty())
            && candidate
                .class
                .as_ref()
                .is_some_and(|class| accepted_classes.contains(class))
    }) {
        let key = (
            candidate.class.clone().unwrap_or_default(),
            candidate.name.clone(),
        );
        match candidate.kind.as_str() {
            "attribute" => {
                attribute_names.insert(key);
            }
            "relation"
                if candidate
                    .target
                    .as_ref()
                    .is_some_and(|target| accepted_classes.contains(target)) =>
            {
                targets_by_relation
                    .entry(key)
                    .or_default()
                    .insert(candidate.target.clone().unwrap_or_default());
            }
            _ => {}
        }
    }
    let mut conflicts: BTreeSet<(String, String)> = targets_by_relation
        .iter()
        .filter_map(|(key, targets)| (targets.len() > 1).then_some(key))
        .cloned()
        .collect();
    conflicts.extend(
        attribute_names
            .into_iter()
            .filter(|key| targets_by_relation.contains_key(key)),
    );
    conflicts
}

#[derive(Serialize)]
pub(crate) struct Rejected {
    #[serde(flatten)]
    proposal: Proposal,
    reason: String,
    evidence: Vec<Evidence>,
}

#[cfg(test)]
fn parse_documents(path: &Path, input: &str) -> Result<Vec<Document>, DraftError> {
    let mut documents = Vec::new();
    let mut document_ids = BTreeSet::new();
    for (index, line) in input.lines().enumerate() {
        push_document(path, line, index, &mut documents, &mut document_ids)?;
    }
    if documents.is_empty() {
        return Err(error(path, "no ingested documents were found"));
    }
    Ok(documents)
}

fn push_document(
    path: &Path,
    line: &str,
    index: usize,
    documents: &mut Vec<Document>,
    document_ids: &mut BTreeSet<String>,
) -> Result<(), DraftError> {
    let mut document: Document = serde_json::from_str(line).map_err(|source| {
        error(
            path,
            format!("line {} is invalid JSON: {source}", index + 1),
        )
    })?;
    if document.id.is_empty() || document.source.is_empty() {
        return Err(error(
            path,
            format!(
                "line {} must have non-empty id and source fields",
                index + 1
            ),
        ));
    }
    if !document_ids.insert(document.id.clone()) {
        return Err(error(
            path,
            format!("line {} repeats document id '{}'", index + 1, document.id),
        ));
    }
    document.line_starts = line_starts(&document.text);
    documents.push(document);
    Ok(())
}

fn collect_candidates(
    documents: &[Document],
    candidates: &mut BTreeMap<String, Candidate>,
) -> Result<(), DraftError> {
    let class_pattern = Regex::new(r"\b[A-Z][A-Za-z0-9]*(?:[ \t]+[A-Z][A-Za-z0-9]*)*\b")
        .expect("static class pattern is valid");
    let attribute_pattern = Regex::new(
        r"\b((?:[A-Z][A-Za-z0-9]*)(?:[ \t]+[A-Z][A-Za-z0-9]*)*)[ \t]+(?:has|includes|contains|requires)[ \t]+([a-z][a-z0-9_]*(?:[ \t]+[a-z][a-z0-9_]*)*)\b",
    )
    .expect("static attribute pattern is valid");
    let leading_stop_words = STOP_WORDS.join("|");
    let relation_pattern = Regex::new(&format!(
        r"\b((?:[A-Z][A-Za-z0-9]*)(?:[ \t]+[A-Z][A-Za-z0-9]*)*)[ \t]+(belongs to|owns|places|contains|includes)[ \t]+(?:(?i:{leading_stop_words})[ \t]+)?((?:[A-Z][A-Za-z0-9]*)(?:[ \t]+[A-Z][A-Za-z0-9]*)*)\b"
    ))
    .expect("static relation pattern is valid");

    tables::collect_table_candidates(documents, candidates);
    for document in documents
        .iter()
        .filter(|document| !tables::is_table(document))
    {
        for matched in class_pattern.find_iter(&document.text) {
            let phrase = matched.as_str();
            let Some(name) = class_name(phrase) else {
                continue;
            };
            let id = format!("class:{name}");
            add_evidence(
                candidates,
                Candidate::new(&id, "class", &name, None, None, None),
                document,
                phrase,
                line_at(&document.line_starts, matched.start()),
            );
        }
    }

    let classes: BTreeSet<String> = candidates
        .values()
        .filter(|candidate| candidate.kind == "class")
        .map(|candidate| candidate.name.clone())
        .collect();
    for document in documents
        .iter()
        .filter(|document| !tables::is_table(document))
    {
        for matched in attribute_pattern.captures_iter(&document.text) {
            let phrase = matched.get(0).expect("full match exists").as_str();
            let Some(class) = class_name(&matched[1]) else {
                continue;
            };
            if !classes.contains(&class) {
                continue;
            }
            let Some(name) = matched[2]
                .split_whitespace()
                .find(|word| !is_leading_stop_word(word))
            else {
                continue;
            };
            let name = name.to_ascii_lowercase();
            let id = format!("attribute:{class}:{name}");
            add_evidence(
                candidates,
                Candidate::new(&id, "attribute", &name, Some(&class), None, Some("string")),
                document,
                phrase,
                line_at(
                    &document.line_starts,
                    matched.get(0).expect("full match exists").start(),
                ),
            );
        }
        for matched in relation_pattern.captures_iter(&document.text) {
            let phrase = matched.get(0).expect("full match exists").as_str();
            let Some(class) = class_name(&matched[1]) else {
                continue;
            };
            let Some(target) = class_name(&matched[3]) else {
                continue;
            };
            if !classes.contains(&class) || !classes.contains(&target) {
                continue;
            }
            let name = matched[2].replace(' ', "_");
            let id = format!("relation:{class}:{name}:{target}");
            add_evidence(
                candidates,
                Candidate::new(&id, "relation", &name, Some(&class), Some(&target), None),
                document,
                phrase,
                line_at(
                    &document.line_starts,
                    matched.get(0).expect("full match exists").start(),
                ),
            );
        }
    }
    Ok(())
}

fn add_evidence(
    candidates: &mut BTreeMap<String, Candidate>,
    candidate: Candidate,
    document: &Document,
    quote: &str,
    line: usize,
) {
    let id = candidate.id.clone();
    let conflicting_type = candidates.get(&id).is_some_and(|existing| {
        // A table's own values decide its types, whatever the prose suggests.
        existing.structural == candidate.structural
            && existing.ty.as_deref() != candidate.ty.as_deref()
    });
    let (required, unique) = (candidate.required, candidate.unique);
    let candidate = candidates.entry(id.clone()).or_insert(candidate);
    candidate.required |= required;
    candidate.unique |= unique;
    candidate.type_conflict |= conflicting_type;
    candidate.documents.insert(document.id.clone());
    let evidence_key = (document.id.clone(), line, quote.to_string());
    if candidate.evidence_keys.insert(evidence_key) {
        candidate.evidence.push(Evidence {
            proposal_id: id,
            document_id: document.id.clone(),
            source: document.source.clone(),
            line,
            quote: quote.to_string(),
        });
    }
}

fn line_starts(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut starts = vec![0];
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\r' if bytes.get(index + 1) == Some(&b'\n') => index += 2,
            b'\r' | b'\n' => index += 1,
            _ => {
                index += 1;
                continue;
            }
        }
        starts.push(index);
    }
    starts
}

fn line_at(starts: &[usize], byte: usize) -> usize {
    starts.partition_point(|start| *start <= byte)
}

fn proposal(candidate: &Candidate) -> Proposal {
    Proposal {
        id: candidate.id.clone(),
        kind: candidate.kind.clone(),
        name: candidate.name.clone(),
        class: candidate.class.clone(),
        target: candidate.target.clone(),
        ty: candidate.ty.clone(),
        values: candidate.values.clone(),
        required: candidate.required,
        unique: candidate.unique,
        many: candidate.many,
        inverse: candidate.inverse.clone(),
        support: candidate.documents.len(),
    }
}

fn is_grounded(source_text: &str, quote: &str) -> bool {
    source_text.contains(quote)
}

fn class_name(phrase: &str) -> Option<String> {
    let words: Vec<&str> = phrase.split_whitespace().collect();
    let first = words.iter().position(|word| !is_leading_stop_word(word))?;
    let last = words.iter().rposition(|word| !is_leading_stop_word(word))?;
    Some(
        words[first..=last]
            .iter()
            .map(|word| {
                let acronym = matches!(word.to_ascii_uppercase().as_str(), "HTTPS" | "OAUTH");
                let word = if word.len() > 4
                    && word.chars().all(|ch| !ch.is_ascii_lowercase())
                    && !acronym
                {
                    word.to_ascii_lowercase()
                } else {
                    (*word).to_string()
                };
                let mut chars = word.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().to_string() + chars.as_str())
                    .unwrap_or_default()
            })
            .collect(),
    )
}

/// Proposal ids a person rejected in an earlier review of this project.
fn remembered_rejections(project_dir: &Path) -> Result<BTreeSet<String>, DraftError> {
    let path = project_dir.join(REVIEW_REJECTIONS);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(source) => return Err(error(&path, source.to_string())),
    };
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let value: serde_json::Value =
                serde_json::from_str(line).map_err(|source| error(&path, source.to_string()))?;
            value
                .get("proposal_id")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| error(&path, "a line has no proposal_id".to_string()))
        })
        .collect()
}

fn is_leading_stop_word(word: &str) -> bool {
    word == "I"
        || (word != "IT"
            && STOP_WORDS
                .iter()
                .any(|stop| word.eq_ignore_ascii_case(stop)))
}

#[cfg(test)]
mod tests {
    use super::{
        chunk_ranges, class_name, conflicting_members, is_grounded, line_at, line_starts,
        model_evidence_line, ontology_text, parse_documents, rejection_reason,
        request_hosted_consent, Candidate, Document, Evidence, ModelChunk, MODEL_CHUNK_BYTES,
    };
    use std::collections::{BTreeMap, BTreeSet};
    use std::io::Cursor;

    #[test]
    fn heuristic_schema_is_valid_and_uses_support_comments() {
        let candidates = vec![Candidate {
            documents: BTreeSet::from(["doc:one".to_string()]),
            ..Candidate::new("class:Customer", "class", "Customer", None, None, None)
        }];
        let text = ontology_text(&candidates, crate::model::Provider::Heuristic);
        assert!(text.contains("Supported by 1 document(s)"));
        assert!(!crate::report::check_text(&text).has_errors());
    }

    #[test]
    fn a_proposal_quote_must_appear_verbatim_in_its_source() {
        assert!(is_grounded(
            "Customer has an email address.",
            "has an email"
        ));
        assert!(!is_grounded(
            "Customer has an email address.",
            "Customer has a name"
        ));
    }

    #[test]
    fn hosted_drafting_stops_when_the_run_is_not_approved() {
        let client = crate::model::Client::new(
            crate::model::Provider::OpenAiCompatible,
            "test-model",
            Some("https://models.example/v1"),
            128,
        )
        .unwrap();
        let documents = [Document {
            id: "doc:private".to_string(),
            source: "private.md".to_string(),
            text: "private document text".to_string(),
            line_starts: vec![0],
        }];
        let mut input = Cursor::new("no\n");
        let mut message = String::new();

        let error = request_hosted_consent(&documents, &client, false, &mut input, &mut |text| {
            message.push_str(text)
        })
        .unwrap_err();

        assert!(error.to_string().contains("no document text was sent"));
        assert!(message.contains("private.md"));
        assert!(message.contains("https://models.example/v1/chat/completions"));
        assert!(message.contains("About "));
    }

    #[test]
    fn cached_hosted_responses_still_require_consent() {
        use super::{draft, model_prompt, DraftOptions, MODEL_PROMPT_VERSION};
        use std::fs;

        let project =
            std::env::temp_dir().join(format!("lattice-draft-consent-{}", std::process::id()));
        let _ = fs::remove_dir_all(&project);
        let ingest = project.join(".lattice/ingest/documents.jsonl");
        let cache_dir = project.join(".lattice/cache/model-responses");
        fs::create_dir_all(ingest.parent().unwrap()).unwrap();
        fs::create_dir_all(&cache_dir).unwrap();
        fs::write(
            &ingest,
            "{\"id\":\"doc:private\",\"source\":\"private.md\",\"text\":\"Private note exists.\"}\n",
        )
        .unwrap();
        let client = crate::model::Client::new(
            crate::model::Provider::OpenAiCompatible,
            "test-model",
            Some("https://models.example/v1"),
            128,
        )
        .unwrap();
        let prompt = model_prompt("Private note exists.");
        let cache_file = cache_dir.join(format!(
            "{}.json",
            client.cache_key(MODEL_PROMPT_VERSION, &prompt)
        ));
        fs::write(
            cache_file,
            r#"{"classes":[{"name":"Private","quote":"Private note"}],"attributes":[],"relations":[]}"#,
        )
        .unwrap();

        let options = DraftOptions {
            provider: crate::model::Provider::OpenAiCompatible,
            model: Some("test-model".to_string()),
            base_url: Some("https://models.example/v1".to_string()),
            min_support: Some(1),
            consent_hosted: false,
            max_tokens: 128,
        };
        let mut input = Cursor::new("no\n");
        let mut message = String::new();
        let error = draft(&project, options, &mut input, |text| message.push_str(text))
            .err()
            .unwrap();

        assert!(error.to_string().contains("no document text was sent"));
        assert!(message.contains("https://models.example/v1/chat/completions"));
        assert!(!project.join("draft").exists());
        fs::remove_dir_all(project).unwrap();
    }

    #[test]
    fn model_evidence_quotes_must_be_single_line_and_name_anchored() {
        use super::parse_model_response;

        let response = |quote: &str| {
            serde_json::json!({
                "classes": [{"name": "Admin", "quote": quote}],
                "attributes": [],
                "relations": []
            })
            .to_string()
        };
        assert!(parse_model_response(&response("Admin account")).is_ok());
        assert!(parse_model_response(&response("the")).is_err());
        assert!(parse_model_response(&response("Admin\naccount")).is_err());
    }

    #[test]
    fn model_chunks_respect_the_byte_limit_and_utf8_boundaries() {
        let text = "é".repeat(MODEL_CHUNK_BYTES);
        let ranges = chunk_ranges(&text);
        let rebuilt = ranges
            .iter()
            .map(|(start, end)| {
                assert!(*end - *start <= MODEL_CHUNK_BYTES);
                &text[*start..*end]
            })
            .collect::<String>();

        assert_eq!(rebuilt, text);
        assert!(ranges.len() > 1);
    }

    #[test]
    fn class_names_strip_leading_words_and_keep_multiword_and_acronym_names() {
        assert_eq!(class_name("The Credit Card").as_deref(), Some("CreditCard"));
        assert_eq!(class_name("THE CUSTOMER").as_deref(), Some("Customer"));
        assert_eq!(class_name("Order The").as_deref(), Some("Order"));
        assert_eq!(class_name("SKU").as_deref(), Some("SKU"));
        assert_eq!(class_name("IT").as_deref(), Some("IT"));
        assert_eq!(class_name("HTTPS").as_deref(), Some("HTTPS"));
        assert_eq!(class_name("OAUTH").as_deref(), Some("OAUTH"));
        assert_eq!(class_name("Their Account").as_deref(), Some("Account"));
        assert_eq!(class_name("All Customers").as_deref(), Some("Customers"));
        assert_eq!(class_name("His Order").as_deref(), Some("Order"));
        assert_eq!(class_name("Its Order").as_deref(), Some("Order"));
        assert_eq!(class_name("I").as_deref(), None);
        assert_eq!(class_name("Every").as_deref(), None);
        assert_eq!(class_name("That Customer").as_deref(), Some("Customer"));
        assert_eq!(class_name("Which Account").as_deref(), Some("Account"));
        assert_eq!(class_name("Whose Order").as_deref(), Some("Order"));
        for word in ["Your", "Who", "Whom", "Another", "Both", "Many"] {
            assert_eq!(class_name(word), None, "{word}");
        }
    }

    #[test]
    fn document_ids_must_be_unique() {
        let input = concat!(
            "{\"id\":\"doc:a\",\"source\":\"a.md\",\"text\":\"Customer\"}\n",
            "{\"id\":\"doc:a\",\"source\":\"b.md\",\"text\":\"Customer\"}\n"
        );
        let error = parse_documents(std::path::Path::new("documents.jsonl"), input)
            .err()
            .unwrap();
        assert!(error
            .to_string()
            .contains("line 2 repeats document id 'doc:a'"));
    }

    #[test]
    fn evidence_line_numbers_support_cr_lf_and_crlf() {
        let text = "first\rsecond\r\nthird\nfourth";
        let starts = line_starts(text);
        assert_eq!(line_at(&starts, text.find("second").unwrap()), 2);
        assert_eq!(line_at(&starts, text.find("third").unwrap()), 3);
        assert_eq!(line_at(&starts, text.find("fourth").unwrap()), 4);
    }

    #[test]
    fn model_evidence_line_uses_the_quote_location_in_the_source_document() {
        let text = "first chunk\nquote from another chunk";
        let document = Document {
            id: "doc:test".to_string(),
            source: "test.md".to_string(),
            text: text.to_string(),
            line_starts: line_starts(text),
        };
        let chunk = ModelChunk {
            document: 0,
            start: 0,
            end: "first chunk".len(),
        };

        assert_eq!(
            model_evidence_line(&document, &chunk, "quote from another chunk"),
            2
        );
    }

    #[test]
    fn child_proposals_require_a_supported_class() {
        let mut attribute = Candidate::new(
            "attribute:Customer:email",
            "attribute",
            "email",
            Some("Customer"),
            None,
            Some("string"),
        );
        attribute.documents.insert("doc:one".to_string());
        let evidence = [Evidence {
            proposal_id: attribute.id.clone(),
            document_id: "doc:one".to_string(),
            source: "policy.md".to_string(),
            line: 1,
            quote: "Customer has email".to_string(),
        }];
        assert_eq!(
            rejection_reason(&attribute, &evidence, 1, &BTreeSet::new(), &BTreeSet::new())
                .as_deref(),
            Some("its class did not meet --min-support")
        );
    }

    #[test]
    fn one_member_name_cannot_point_to_multiple_classes() {
        let relation = |target: &str| {
            let id = format!("relation:Customer:owns:{target}");
            let mut candidate = Candidate::new(
                &id,
                "relation",
                "owns",
                Some("Customer"),
                Some(target),
                None,
            );
            candidate.documents.insert("doc:one".to_string());
            candidate
        };
        let candidates = vec![relation("Order"), relation("Invoice")];
        let grounded = candidates
            .iter()
            .map(|candidate| {
                (
                    candidate.id.clone(),
                    vec![Evidence {
                        proposal_id: candidate.id.clone(),
                        document_id: "doc:one".to_string(),
                        source: "policy.md".to_string(),
                        line: 1,
                        quote: "Customer owns a thing".to_string(),
                    }],
                )
            })
            .collect::<BTreeMap<_, _>>();
        let accepted = BTreeSet::from([
            "Customer".to_string(),
            "Order".to_string(),
            "Invoice".to_string(),
        ]);
        assert!(conflicting_members(&candidates, &grounded, 1, &accepted)
            .contains(&("Customer".to_string(), "owns".to_string())));
    }
}
