//! Bounded search and excerpts for documents a project has already ingested.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};

const MAX_CORPUS: u64 = 16 * 1024 * 1024;
const EXCERPT_CHARS: usize = 4000;

#[derive(Deserialize)]
struct Document {
    id: String,
    source: String,
    text: String,
}

fn documents(project: &Path) -> Result<impl Iterator<Item = Result<Document, String>>, String> {
    let cache = project.join(".lattice");
    let ingest = cache.join("ingest");
    let path = ingest.join("documents.jsonl");
    for entry in [&cache, &ingest, &path] {
        if let Some(problem) = crate::files::link_problem(entry) {
            return Err(problem);
        }
    }
    let file = match std::fs::File::open(&path) {
        Ok(file) => Some(file),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("cannot open ingested documents: {error}")),
    };
    if let Some(file) = &file {
        let metadata = file.metadata().map_err(|error| error.to_string())?;
        if !metadata.is_file() || metadata.len() > MAX_CORPUS {
            return Err(
                "document references require a regular ingest index of at most 16 MiB".into(),
            );
        }
    }
    Ok(file.into_iter().flat_map(|file| {
        BufReader::new(file.take(MAX_CORPUS + 1))
            .lines()
            .enumerate()
            .map(|(index, line)| {
                let line = line.map_err(|error| error.to_string())?;
                serde_json::from_str(&line)
                    .map_err(|error| format!("ingested document at line {}: {error}", index + 1))
            })
    }))
}

pub(super) fn search(project: &Path, term: &str) -> Result<Value, String> {
    let term = term.to_lowercase();
    let mut results = Vec::new();
    for document in documents(project)? {
        let document = document?;
        if document.source.to_lowercase().contains(&term)
            || document.id.to_lowercase().contains(&term)
        {
            results.push(json!({"id": document.id, "source": document.source}));
            if results.len() == 8 {
                break;
            }
        }
    }
    Ok(json!({"documents": results}))
}

pub(super) fn excerpt(project: &Path, id: &str, source: &str) -> Result<Option<Value>, String> {
    for document in documents(project)? {
        let document = document?;
        if document.id == id && document.source == source {
            let mut chars = document.text.chars();
            let excerpt: String = chars.by_ref().take(EXCERPT_CHARS).collect();
            return Ok(Some(json!({
                "source": document.source,
                "excerpt": excerpt,
                "truncated": chars.next().is_some()
            })));
        }
    }
    Ok(None)
}
