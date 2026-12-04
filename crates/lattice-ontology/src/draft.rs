//! Grounded heuristic proposals from ingested documents.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde::{Deserialize, Serialize};

const STOP_WORDS: &[&str] = &[
    "a", "all", "an", "and", "another", "any", "at", "both", "but", "each", "every", "for", "from",
    "he", "her", "his", "how", "i", "if", "in", "it", "its", "many", "me", "my", "no", "not", "of",
    "off", "on", "our", "own", "she", "some", "that", "the", "their", "they", "these", "this",
    "those", "then", "we", "when", "where", "what", "which", "who", "whom", "whose", "with", "why",
    "you", "your", "yours",
];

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
    support: usize,
}

struct Candidate {
    id: String,
    kind: String,
    name: String,
    class: Option<String>,
    target: Option<String>,
    ty: Option<String>,
    documents: BTreeSet<String>,
    evidence: Vec<Evidence>,
    evidence_keys: HashSet<(String, usize, String)>,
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
            documents: BTreeSet::new(),
            evidence: Vec::new(),
            evidence_keys: HashSet::new(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct DraftError {
    path: PathBuf,
    source: String,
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
    }
}

pub(crate) struct DraftSummary {
    pub classes: usize,
    pub attributes: usize,
    pub relations: usize,
    pub rejected: usize,
    pub ontology_written: bool,
}

pub(crate) fn draft(
    project_dir: &Path,
    min_support: Option<usize>,
) -> Result<DraftSummary, DraftError> {
    let started = Instant::now();
    let output_dir = project_dir.join("draft");
    let ingest_path = project_dir.join(".lattice/ingest/documents.jsonl");
    let input = std::fs::read_to_string(&ingest_path)
        .map_err(|source| error(&ingest_path, format!("cannot read documents: {source}")))?;
    let documents = parse_documents(&ingest_path, &input)?;
    let threshold = min_support.unwrap_or(if documents.len() >= 5 { 2 } else { 1 });
    if threshold == 0 {
        return Err(error(Path::new("--min-support"), "must be at least 1"));
    }
    let mut candidates = BTreeMap::new();
    collect_candidates(&documents, &mut candidates)?;

    let document_text: HashMap<&str, &str> = documents
        .iter()
        .map(|document| (document.id.as_str(), document.text.as_str()))
        .collect();
    let candidates: Vec<Candidate> = candidates.into_values().collect();
    let class_candidate_count = candidates
        .iter()
        .filter(|candidate| candidate.kind == "class")
        .count();
    let mut grounded_by_id: BTreeMap<String, Vec<Evidence>> = candidates
        .iter()
        .map(|candidate| {
            let grounded = candidate
                .evidence
                .iter()
                .filter(|item| {
                    document_text
                        .get(item.document_id.as_str())
                        .is_some_and(|text| is_grounded(text, &item.quote))
                })
                .cloned()
                .collect();
            (candidate.id.clone(), grounded)
        })
        .collect();
    let accepted_classes: BTreeSet<String> = candidates
        .iter()
        .filter(|candidate| {
            candidate.kind == "class"
                && candidate.documents.len() >= threshold
                && grounded_by_id
                    .get(&candidate.id)
                    .is_some_and(|evidence| !evidence.is_empty())
        })
        .map(|candidate| candidate.name.clone())
        .collect();
    let conflicting_members =
        conflicting_members(&candidates, &grounded_by_id, threshold, &accepted_classes);
    let mut accepted = Vec::new();
    let mut evidence = Vec::new();
    let mut rejected = Vec::new();
    for candidate in candidates {
        let grounded = grounded_by_id.remove(&candidate.id).unwrap_or_default();
        let reason = rejection_reason(
            &candidate,
            &grounded,
            threshold,
            &accepted_classes,
            &conflicting_members,
        );
        let proposal = proposal(&candidate);
        if let Some(reason) = reason {
            rejected.push(
                serde_json::to_string(&Rejected {
                    proposal,
                    reason,
                    evidence: grounded,
                })
                .map_err(|source| error(&output_dir, source.to_string()))?,
            );
        } else {
            for item in grounded {
                evidence.push(
                    serde_json::to_string(&item)
                        .map_err(|source| error(&output_dir, source.to_string()))?,
                );
            }
            accepted.push(candidate);
        }
    }

    if class_candidate_count == 0 {
        return Err(error(
            &ingest_path,
            "no class candidates were found. Add capitalized domain terms to the source documents, then run draft again",
        ));
    }
    let class_count = accepted.iter().filter(|item| item.kind == "class").count();
    let attribute_count = accepted
        .iter()
        .filter(|item| item.kind == "attribute")
        .count();
    let relation_count = accepted
        .iter()
        .filter(|item| item.kind == "relation")
        .count();
    let rejected_count = rejected.len();
    let ontology = (class_count > 0).then(|| ontology_text(&accepted));
    if let Some(ontology) = &ontology {
        let report = crate::report::check_text(ontology);
        if report.has_errors() {
            return Err(error(
                &output_dir,
                format!(
                    "the generated draft did not pass lattice check:\n{}",
                    crate::report::render(&report, "draft/ontology.yaml", ontology)
                ),
            ));
        }
    }
    let report = format!(
        "# Draft report\n\n- Provider: heuristic\n- Model: none\n- Prompt version: heuristic-v1\n- Documents: {}\n- Proposals: {} classes, {} attributes, {} relations\n- Rejected: {}\n- Minimum support: {} document(s)\n- Elapsed: {} ms\n\n{}\n",
        documents.len(),
        class_count,
        attribute_count,
        relation_count,
        rejected_count,
        threshold,
        started.elapsed().as_millis(),
        if class_count == 0 {
            "No class proposals met the support threshold, so no ontology was generated. Review rejected.jsonl, then move or remove draft/ before rerunning with a lower --min-support."
        } else {
            "Review every proposal and its evidence before using the ontology. Attribute types default to `string` in heuristic mode."
        }
    );
    write_bundle(
        &output_dir,
        ontology.as_deref(),
        &evidence,
        &rejected,
        &report,
    )?;
    Ok(DraftSummary {
        classes: class_count,
        attributes: attribute_count,
        relations: relation_count,
        rejected: rejected_count,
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
    if candidate.documents.len() < threshold {
        return Some(format!(
            "supported by {} document(s), below --min-support {threshold}",
            candidate.documents.len()
        ));
    }
    match candidate.kind.as_str() {
        "class" => None,
        "attribute" => {
            let key = (
                candidate.class.clone().unwrap_or_default(),
                candidate.name.clone(),
            );
            if conflicting_members.contains(&key) {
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
        candidate.documents.len() >= threshold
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
struct Rejected {
    #[serde(flatten)]
    proposal: Proposal,
    reason: String,
    evidence: Vec<Evidence>,
}

fn parse_documents(path: &Path, input: &str) -> Result<Vec<Document>, DraftError> {
    let mut documents = Vec::new();
    let mut document_ids = BTreeSet::new();
    for (index, line) in input.lines().enumerate() {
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
    }
    if documents.is_empty() {
        return Err(error(path, "no ingested documents were found"));
    }
    Ok(documents)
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

    for document in documents {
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
    for document in documents {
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
    let candidate = candidates.entry(id.clone()).or_insert(candidate);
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

fn is_leading_stop_word(word: &str) -> bool {
    word == "I"
        || (word != "IT"
            && STOP_WORDS
                .iter()
                .any(|stop| word.eq_ignore_ascii_case(stop)))
}

fn ontology_text(candidates: &[Candidate]) -> String {
    let classes: BTreeSet<&str> = candidates
        .iter()
        .filter(|candidate| candidate.kind == "class")
        .map(|candidate| candidate.name.as_str())
        .collect();
    let mut text = String::from(
        "name: draft\nversion: 0.1.0\ndescription: Heuristic proposals from ingested documents.\nclasses:\n",
    );
    for class in classes {
        let support = candidates
            .iter()
            .find(|candidate| candidate.kind == "class" && candidate.name == class)
            .map_or(0, |candidate| candidate.documents.len());
        text.push_str(&format!(
            "  # Supported by {support} document(s); see evidence.jsonl.\n  {class}:\n"
        ));
        let attributes: Vec<&Candidate> = candidates
            .iter()
            .filter(|candidate| {
                candidate.kind == "attribute" && candidate.class.as_deref() == Some(class)
            })
            .collect();
        let relations: Vec<&Candidate> = candidates
            .iter()
            .filter(|candidate| {
                candidate.kind == "relation" && candidate.class.as_deref() == Some(class)
            })
            .collect();
        if attributes.is_empty() && relations.is_empty() {
            text.push_str("    {}\n");
            continue;
        }
        if !attributes.is_empty() {
            text.push_str("    attributes:\n");
            for attribute in attributes {
                text.push_str(&format!(
                    "      # Supported by {} document(s); see evidence.jsonl. Heuristic type is string.\n      {}: {{type: {}}}\n",
                    attribute.documents.len(),
                    attribute.name,
                    attribute.ty.as_deref().unwrap_or("string")
                ));
            }
        }
        if !relations.is_empty() {
            text.push_str("    relations:\n");
            for relation in relations {
                text.push_str(&format!(
                    "      # Supported by {} document(s); see evidence.jsonl.\n      {}: {{to: {}}}\n",
                    relation.documents.len(),
                    relation.name,
                    relation.target.as_deref().unwrap_or_default()
                ));
            }
        }
    }
    text
}

fn check_output(path: &Path) -> Result<(), DraftError> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
            if std::fs::read_dir(path)
                .map_err(|source| error(path, source.to_string()))?
                .next()
                .is_some()
            {
                return Err(error(
                    path,
                    "draft folder already contains files; move or remove draft/ before drafting again",
                ));
            }
            Ok(())
        }
        Ok(_) => Err(error(path, "draft output must be a real directory")),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(error(path, source.to_string())),
    }
}

fn write_bundle(
    output_path: &Path,
    ontology: Option<&str>,
    evidence: &[String],
    rejected: &[String],
    report: &str,
) -> Result<(), DraftError> {
    check_output(output_path)?;
    let parent = output_path.parent().unwrap_or_else(|| Path::new("."));
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|source| error(output_path, source.to_string()))?
        .as_nanos();
    let temp_path = parent.join(format!(".lattice-draft-tmp-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&temp_path).map_err(|source| error(&temp_path, source.to_string()))?;
    let mut temp = TemporaryBundle {
        path: temp_path,
        published: false,
    };
    if let Some(ontology) = ontology {
        write_file(&temp.path.join("ontology.yaml"), ontology.as_bytes())?;
    }
    write_jsonl(&temp.path.join("evidence.jsonl"), evidence)?;
    write_jsonl(&temp.path.join("rejected.jsonl"), rejected)?;
    write_file(&temp.path.join("report.md"), report.as_bytes())?;

    check_output(output_path)?;
    match std::fs::symlink_metadata(output_path) {
        Ok(_) => std::fs::remove_dir(output_path)
            .map_err(|source| error(output_path, source.to_string()))?,
        Err(source) if source.kind() == io::ErrorKind::NotFound => {}
        Err(source) => return Err(error(output_path, source.to_string())),
    }
    std::fs::rename(&temp.path, output_path)
        .map_err(|source| error(output_path, source.to_string()))?;
    temp.published = true;
    Ok(())
}

struct TemporaryBundle {
    path: PathBuf,
    published: bool,
}

impl Drop for TemporaryBundle {
    fn drop(&mut self) {
        if !self.published {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), DraftError> {
    crate::files::write_file_atomic_bytes(path, bytes)
        .map_err(|source| error(path, source.to_string()))
}

fn write_jsonl(path: &Path, lines: &[String]) -> Result<(), DraftError> {
    let mut output = lines.join("\n").into_bytes();
    if !output.is_empty() {
        output.push(b'\n');
    }
    write_file(path, &output)
}

#[cfg(test)]
mod tests {
    use super::{
        class_name, conflicting_members, is_grounded, line_at, line_starts, ontology_text,
        parse_documents, rejection_reason, Candidate, Evidence,
    };
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn heuristic_schema_is_valid_and_uses_support_comments() {
        let candidates = vec![Candidate {
            documents: BTreeSet::from(["doc:one".to_string()]),
            ..Candidate::new("class:Customer", "class", "Customer", None, None, None)
        }];
        let text = ontology_text(&candidates);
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
