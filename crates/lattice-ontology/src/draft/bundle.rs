//! Writing the proposals out as a draft folder.

use super::*;

pub(super) fn ontology_text(candidates: &[Candidate], provider: crate::model::Provider) -> String {
    let classes: BTreeSet<&str> = candidates
        .iter()
        .filter(|candidate| candidate.kind == "class")
        .map(|candidate| candidate.name.as_str())
        .collect();
    let description = match provider {
        crate::model::Provider::Heuristic => "Heuristic proposals from ingested documents.",
        crate::model::Provider::Ollama | crate::model::Provider::OpenAiCompatible => {
            "Model-assisted proposals from ingested documents."
        }
    };
    let mut text = format!("name: draft\nversion: 0.1.0\ndescription: {description}\n");
    let allowed: Vec<&Candidate> = candidates
        .iter()
        .filter(|candidate| candidate.kind == "values")
        .collect();
    if !allowed.is_empty() {
        text.push_str("enums:\n");
        for candidate in &allowed {
            text.push_str(&format!(
                "  {}: {{values: {}}}\n",
                enum_name(candidate),
                serde_json::json!(candidate.values)
            ));
        }
    }
    text.push_str("classes:\n");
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
        let about = details(candidates, None, class);
        for detail in &about {
            text.push_str(&format!("    {detail}\n"));
        }
        if attributes.is_empty() && relations.is_empty() {
            if !about.is_empty() {
                continue;
            }
            text.push_str("    {}\n");
            continue;
        }
        if !attributes.is_empty() {
            text.push_str("    attributes:\n");
            for attribute in attributes {
                let ty = allowed
                    .iter()
                    .find(|item| item.class == attribute.class && item.name == attribute.name)
                    .map(|item| enum_name(item))
                    .or_else(|| attribute.ty.clone())
                    .unwrap_or_else(|| "string".to_string());
                let mut fields = vec![format!("type: {ty}")];
                fields.extend(attribute.required.then(|| "required: true".to_string()));
                fields.extend(attribute.unique.then(|| "unique: true".to_string()));
                fields.extend(details(candidates, Some(class), &attribute.name));
                text.push_str(&format!(
                    "      # Supported by {} document(s); see evidence.jsonl.\n      {}: {{{}}}\n",
                    attribute.documents.len(),
                    attribute.name,
                    fields.join(", ")
                ));
            }
        }
        if !relations.is_empty() {
            text.push_str("    relations:\n");
            for relation in relations {
                text.push_str(&format!(
                    "      # Supported by {} document(s); see evidence.jsonl.\n      {}: {{to: {}{}{}{}}}\n",
                    relation.documents.len(),
                    relation.name,
                    relation.target.as_deref().unwrap_or_default(),
                    if relation.many { ", many: true" } else { "" },
                    if relation.required { ", required: true" } else { "" },
                    relation.inverse.as_ref().map(|name| format!(", inverse: {name}")).unwrap_or_default()
                ));
            }
        }
    }
    text
}

/// `status` on `Order` gets the enum `OrderStatus`.
pub(super) fn enum_name(candidate: &Candidate) -> String {
    format!(
        "{}{}",
        candidate.class.as_deref().unwrap_or_default(),
        crate::names::to_camel_case(&candidate.name)
    )
}

/// The description and synonyms of a class, or of an attribute of `class`, as YAML fields. JSON
/// strings and lists are valid YAML, so any text is quoted safely.
fn details(candidates: &[Candidate], class: Option<&str>, name: &str) -> Vec<String> {
    let found = |kind: &str| -> Vec<&str> {
        candidates
            .iter()
            .filter(|item| item.kind == kind && item.class.as_deref() == class && item.name == name)
            .flat_map(|item| item.values.iter().map(String::as_str))
            .collect()
    };
    let mut fields = Vec::new();
    if let Some(description) = found("description").first() {
        fields.push(format!("description: {}", serde_json::json!(description)));
    }
    let synonyms = found("synonym");
    if !synonyms.is_empty() {
        fields.push(format!("synonyms: {}", serde_json::json!(synonyms)));
    }
    fields
}

pub(super) fn check_output(path: &Path) -> Result<(), DraftError> {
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

pub(super) fn write_bundle(
    output_path: &Path,
    ontology: Option<&str>,
    tables: Option<&str>,
    evidence: &[String],
    rejected: &[String],
    questions: &[String],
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
    if let Some(tables) = tables {
        write_file(&temp.path.join("tables.yaml"), tables.as_bytes())?;
    }
    write_jsonl(&temp.path.join("evidence.jsonl"), evidence)?;
    write_jsonl(&temp.path.join("rejected.jsonl"), rejected)?;
    write_jsonl(&temp.path.join("questions.jsonl"), questions)?;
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

pub(super) struct TemporaryBundle {
    pub(super) path: PathBuf,
    pub(super) published: bool,
}

impl Drop for TemporaryBundle {
    fn drop(&mut self) {
        if !self.published {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

pub(super) fn write_file(path: &Path, bytes: &[u8]) -> Result<(), DraftError> {
    crate::files::write_file_atomic_bytes(path, bytes)
        .map_err(|source| error(path, source.to_string()))
}

pub(super) fn write_jsonl(path: &Path, lines: &[String]) -> Result<(), DraftError> {
    let mut output = lines.join("\n").into_bytes();
    if !output.is_empty() {
        output.push(b'\n');
    }
    write_file(path, &output)
}
