//! Read local text documents into the project's JSON Lines ingest file.

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

const DOCUMENT_EXTENSIONS: [&str; 5] = ["md", "txt", "csv", "json", "jsonl"];
const SKIP_DIRECTORIES: [&str; 5] = [".git", ".lattice", "draft", "node_modules", "target"];

#[derive(Serialize)]
struct Document {
    id: String,
    source: String,
    text: String,
    metadata: BTreeMap<String, String>,
}

pub(crate) struct IngestSummary {
    pub documents: usize,
}

#[derive(Debug)]
pub(crate) struct IngestError {
    path: PathBuf,
    source: io::Error,
}

impl fmt::Display for IngestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot read or write '{}': {}",
            self.path.display(),
            self.source
        )
    }
}

impl std::error::Error for IngestError {}

fn error(path: &Path, source: io::Error) -> IngestError {
    IngestError {
        path: path.to_path_buf(),
        source,
    }
}

/// Reads supported text files recursively and atomically replaces the ingest document file.
pub(crate) fn ingest(project_dir: &Path, input: &Path) -> Result<IngestSummary, IngestError> {
    let metadata = std::fs::symlink_metadata(input).map_err(|source| error(input, source))?;
    if metadata.file_type().is_symlink() {
        return Err(error(
            input,
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "symbolic links are not ingested",
            ),
        ));
    }

    let mut files = Vec::new();
    if metadata.is_file() {
        if supported(input) {
            files.push((
                input.to_path_buf(),
                input
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
    } else if metadata.is_dir() {
        collect_files(input, input, &mut files)?;
    } else {
        return Err(error(
            input,
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "input must be a file or folder",
            ),
        ));
    }

    files.sort_by(|left, right| left.1.cmp(&right.1));
    if files.is_empty() {
        return Err(error(
            input,
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "no supported documents found; use Markdown, text, CSV, JSON, or JSONL files",
            ),
        ));
    }
    let count = files.len();
    let mut output = Vec::new();
    for (path, source) in files {
        let text = std::fs::read_to_string(&path).map_err(|source| error(&path, source))?;
        let document = Document {
            id: format!("doc:{source}"),
            source,
            text,
            metadata: BTreeMap::new(),
        };
        serde_json::to_writer(&mut output, &document)
            .map_err(|source| error(&path, io::Error::new(io::ErrorKind::InvalidData, source)))?;
        output.push(b'\n');
    }

    let lattice_dir = project_dir.join(".lattice");
    ensure_directory(&lattice_dir)?;
    let ingest_dir = lattice_dir.join("ingest");
    ensure_directory(&ingest_dir)?;
    let output_path = ingest_dir.join("documents.jsonl");
    crate::files::write_file_atomic_bytes(&output_path, &output)
        .map_err(|source| error(&output_path, source))?;

    Ok(IngestSummary { documents: count })
}

fn collect_files(
    root: &Path,
    directory: &Path,
    files: &mut Vec<(PathBuf, String)>,
) -> Result<(), IngestError> {
    let mut entries = std::fs::read_dir(directory)
        .map_err(|source| error(directory, source))?
        .map(|entry| entry.map_err(|source| error(directory, source)))
        .collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(std::fs::DirEntry::file_name);

    for entry in entries {
        let path = entry.path();
        let metadata = entry.file_type().map_err(|source| error(&path, source))?;
        if metadata.is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if SKIP_DIRECTORIES.contains(&name.as_ref()) || name.starts_with(".lattice-draft-tmp-")
            {
                continue;
            }
            collect_files(root, &path, files)?;
        } else if metadata.is_file() && supported(&path) {
            let relative = path.strip_prefix(root).unwrap_or(&path);
            let source = relative
                .components()
                .map(|component| component.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            files.push((path, source));
        }
    }
    Ok(())
}

fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            DOCUMENT_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}

fn ensure_directory(path: &Path) -> Result<(), IngestError> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => Ok(()),
        Ok(_) => Err(error(
            path,
            io::Error::new(io::ErrorKind::InvalidInput, "expected a real directory"),
        )),
        Err(source) if source.kind() == io::ErrorKind::NotFound => {
            match std::fs::create_dir(path) {
                Ok(()) => Ok(()),
                Err(source) if source.kind() == io::ErrorKind::AlreadyExists => {
                    ensure_directory(path)
                }
                Err(source) => Err(error(path, source)),
            }
        }
        Err(source) => Err(error(path, source)),
    }
}

#[cfg(test)]
mod tests {
    use super::ingest;
    use std::path::{Path, PathBuf};

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("lattice-ingest-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn ingests_supported_files_recursively_with_stable_source_ids() {
        let scratch = Scratch::new();
        let root = scratch.path().join("policies");
        std::fs::create_dir_all(root.join("handbook")).unwrap();
        std::fs::write(root.join("handbook/leave.md"), "Employees accrue leave.").unwrap();
        std::fs::write(root.join("ignore.yaml"), "not ingested").unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join(".git/README.md"), "not ingested").unwrap();

        assert_eq!(ingest(scratch.path(), &root).unwrap().documents, 1);
        let path = scratch.path().join(".lattice/ingest/documents.jsonl");
        let original = std::fs::read_to_string(&path).unwrap();
        let document: serde_json::Value = serde_json::from_str(original.trim()).unwrap();
        assert_eq!(document["id"], "doc:handbook/leave.md");
        assert_eq!(document["source"], "handbook/leave.md");
        assert_eq!(document["text"], "Employees accrue leave.");
        assert_eq!(document["metadata"], serde_json::json!({}));

        ingest(scratch.path(), &root).unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), original);

        let empty = scratch.path().join("empty");
        std::fs::create_dir(&empty).unwrap();
        assert!(ingest(scratch.path(), &empty).is_err());
        assert_eq!(
            std::fs::read_to_string(scratch.path().join(".lattice/ingest/documents.jsonl"))
                .unwrap(),
            original
        );
    }
}
