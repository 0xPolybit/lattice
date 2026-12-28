//! Read local documents and supported export formats into the project's ingest file.

pub(crate) mod plugin;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

const DOCUMENT_EXTENSIONS: [&str; 6] = ["md", "txt", "csv", "json", "jsonl", "sql"];
const PDF_EXTENSIONS: [&str; 1] = ["pdf"];
/// Local transcripts, converted to one line per turn. Git revisions do not read them.
const TRANSCRIPT_EXTENSIONS: [&str; 1] = ["vtt"];
const SKIP_DIRECTORIES: [&str; 5] = [".git", ".lattice", "draft", "node_modules", "target"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SourceFormat {
    Documents,
    Chatgpt,
    Slack,
    Pdf,
}

#[derive(Clone, Copy)]
pub(crate) struct IngestOptions<'a> {
    pub format: SourceFormat,
    pub git: bool,
    pub revision: &'a str,
}

#[derive(Debug, Serialize)]
struct Document {
    id: String,
    source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    time: Option<String>,
    text: String,
    metadata: BTreeMap<String, String>,
}

impl Document {
    fn new(id: String, source: String, text: String) -> Self {
        Self {
            id,
            source,
            time: None,
            text,
            metadata: BTreeMap::new(),
        }
    }

    fn with_details(
        id: String,
        source: String,
        time: Option<String>,
        text: String,
        metadata: BTreeMap<String, String>,
    ) -> Self {
        Self {
            id,
            source,
            time,
            text,
            metadata,
        }
    }
}

#[derive(Debug)]
pub(crate) struct IngestSummary {
    pub(crate) documents: usize,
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

fn invalid_data(path: &Path, message: impl Into<String>) -> IngestError {
    error(
        path,
        io::Error::new(io::ErrorKind::InvalidData, message.into()),
    )
}

fn executable_error(path: &Path, name: &str, purpose: &str, source: io::Error) -> IngestError {
    if source.kind() == io::ErrorKind::NotFound {
        error(
            path,
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("{name} is required {purpose}"),
            ),
        )
    } else {
        error(path, source)
    }
}

/// Reads a selected source and atomically replaces the ingest document file.
pub(crate) fn ingest(
    project_dir: &Path,
    input: &Path,
    options: IngestOptions<'_>,
) -> Result<IngestSummary, IngestError> {
    if crate::records::is_server(input) && !options.git && options.format == SourceFormat::Documents
    {
        return publish_documents(project_dir, input, read_database(input)?);
    }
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

    let documents = if options.git {
        if options.format != SourceFormat::Documents {
            return Err(error(
                input,
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "--git cannot be combined with --as",
                ),
            ));
        }
        read_git_documents(input, options.revision)?
    } else {
        match options.format {
            SourceFormat::Documents if metadata.is_file() && crate::records::is_database(input) => {
                read_database(input)?
            }
            SourceFormat::Documents => read_local_documents(input)?,
            SourceFormat::Chatgpt => read_export_file(input, &metadata, SourceFormat::Chatgpt)?,
            SourceFormat::Slack => read_export_file(input, &metadata, SourceFormat::Slack)?,
            SourceFormat::Pdf => read_pdf_documents(input)?,
        }
    };

    if documents.is_empty() {
        return Err(error(
            input,
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "no supported documents found; check the input and source format",
            ),
        ));
    }
    publish_documents(project_dir, input, documents)
}

fn publish_documents(
    project_dir: &Path,
    input: &Path,
    documents: Vec<Document>,
) -> Result<IngestSummary, IngestError> {
    let mut ids = HashSet::new();
    let mut output = Vec::new();
    for document in &documents {
        if !ids.insert(document.id.as_str()) {
            return Err(invalid_data(
                input,
                format!("duplicate document id '{}'", document.id),
            ));
        }
        serde_json::to_writer(&mut output, document)
            .map_err(|source| error(input, io::Error::new(io::ErrorKind::InvalidData, source)))?;
        output.push(b'\n');
    }

    let lattice_dir = project_dir.join(".lattice");
    crate::files::ensure_real_directory(&lattice_dir)
        .map_err(|source| error(&lattice_dir, source))?;
    let ingest_dir = lattice_dir.join("ingest");
    crate::files::ensure_real_directory(&ingest_dir)
        .map_err(|source| error(&ingest_dir, source))?;
    let output_path = ingest_dir.join("documents.jsonl");
    crate::files::write_file_atomic_bytes(&output_path, &output)
        .map_err(|source| error(&output_path, source))?;

    Ok(IngestSummary {
        documents: documents.len(),
    })
}

/// The schema of a database, as the `.sql` file it could be saved to.
fn read_database(input: &Path) -> Result<Vec<Document>, IngestError> {
    #[cfg(feature = "sqlite")]
    let text = crate::draft::schema_text(input);
    #[cfg(not(feature = "sqlite"))]
    let text = crate::records::Database::open(input).map(|_| String::new());
    let text = text.map_err(|source| invalid_data(input, source.to_string()))?;
    if text.is_empty() {
        return Err(invalid_data(input, "the database has no tables"));
    }
    let variable = input
        .to_str()
        .and_then(|input| input.strip_prefix(crate::records::VARIABLE));
    let source = variable.map_or_else(|| file_name(input), |variable| format!("{variable}.sql"));
    Ok(vec![Document::new(format!("doc:{source}"), source, text)])
}

fn read_local_documents(input: &Path) -> Result<Vec<Document>, IngestError> {
    let metadata = std::fs::metadata(input).map_err(|source| error(input, source))?;
    let extensions: Vec<&str> = DOCUMENT_EXTENSIONS
        .iter()
        .chain(&TRANSCRIPT_EXTENSIONS)
        .copied()
        .collect();
    let files = collect_local_files(input, &metadata, &extensions)?;
    files
        .into_iter()
        .map(|(path, source)| {
            let text = std::fs::read_to_string(&path).map_err(|source| error(&path, source))?;
            let text = if has_extension(&path, &TRANSCRIPT_EXTENSIONS) {
                webvtt_turns(&text).map_err(|message| invalid_data(&path, message))?
            } else {
                text
            };
            Ok(Document::new(format!("doc:{source}"), source, text))
        })
        .collect()
}

/// Turns WebVTT cues into one line per turn, such as `[00:01:02] Ada: Customer has an email.`,
/// so the speaker and time stay with the words that are quoted.
fn webvtt_turns(text: &str) -> Result<String, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if !text.starts_with("WEBVTT") {
        return Err("a WebVTT transcript must start with WEBVTT".to_string());
    }
    let mut lines = Vec::new();
    for block in text.replace("\r\n", "\n").split("\n\n") {
        let block_lines: Vec<&str> = block.lines().collect();
        if block_lines
            .first()
            .is_some_and(|line| line.starts_with("NOTE"))
        {
            continue;
        }
        let Some(timing) = block_lines.iter().position(|line| line.contains("-->")) else {
            continue;
        };
        let start = block_lines[timing]
            .split("-->")
            .next()
            .unwrap_or_default()
            .trim();
        let stamp = start.split(['.', ',']).next().unwrap_or(start);
        let (speaker, words) = voice_and_words(&block_lines[timing + 1..].join(" "));
        if words.is_empty() {
            continue;
        }
        lines.push(match speaker {
            Some(speaker) => format!("[{stamp}] {speaker}: {words}"),
            None => format!("[{stamp}] {words}"),
        });
    }
    if lines.is_empty() {
        return Err("the WebVTT transcript has no cues".to_string());
    }
    Ok(lines.join("\n") + "\n")
}

/// The first `<v Name>` voice tag, and the cue's words with every tag removed.
fn voice_and_words(cue: &str) -> (Option<String>, String) {
    let speaker = cue.find("<v ").and_then(|start| {
        let rest = &cue[start + 3..];
        rest.find('>').map(|end| rest[..end].trim().to_string())
    });
    let mut words = String::new();
    let mut inside_tag = false;
    for character in cue.chars() {
        match character {
            '<' => inside_tag = true,
            '>' => inside_tag = false,
            _ if !inside_tag => words.push(character),
            _ => {}
        }
    }
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    (speaker.filter(|speaker| !speaker.is_empty()), words)
}

fn read_pdf_documents(input: &Path) -> Result<Vec<Document>, IngestError> {
    let metadata = std::fs::metadata(input).map_err(|source| error(input, source))?;
    let files = collect_local_files(input, &metadata, &PDF_EXTENSIONS)?;
    files
        .into_iter()
        .map(|(path, source)| {
            let absolute_path = path.canonicalize().map_err(|source| error(&path, source))?;
            let output = Command::new("pdftotext")
                .args(["-enc", "UTF-8", "-layout"])
                .arg(absolute_path)
                .arg("-")
                .output()
                .map_err(|source| {
                    executable_error(
                        &path,
                        "pdftotext",
                        "for PDF ingestion; install Poppler",
                        source,
                    )
                })?;
            if !output.status.success() {
                return Err(error(
                    &path,
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!(
                            "pdftotext failed: {}",
                            String::from_utf8_lossy(&output.stderr).trim()
                        ),
                    ),
                ));
            }
            let text = String::from_utf8(output.stdout).map_err(|source| {
                error(&path, io::Error::new(io::ErrorKind::InvalidData, source))
            })?;
            Ok(Document::new(format!("doc:{source}"), source, text))
        })
        .collect()
}

fn read_export_file(
    input: &Path,
    metadata: &std::fs::Metadata,
    format: SourceFormat,
) -> Result<Vec<Document>, IngestError> {
    if !metadata.is_file() {
        return Err(error(
            input,
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "ChatGPT and Slack sources must be ZIP export files",
            ),
        ));
    }
    let bytes = std::fs::read(input).map_err(|source| error(input, source))?;
    match format {
        SourceFormat::Chatgpt => read_chatgpt_export(input, &bytes),
        SourceFormat::Slack => read_slack_export(input, &bytes),
        _ => Err(error(
            input,
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected a ChatGPT or Slack export",
            ),
        )),
    }
}

fn collect_local_files(
    input: &Path,
    metadata: &std::fs::Metadata,
    extensions: &[&str],
) -> Result<Vec<(PathBuf, String)>, IngestError> {
    let mut files = Vec::new();
    if metadata.is_file() {
        if has_extension(input, extensions) {
            files.push((input.to_path_buf(), file_name(input)));
        }
    } else if metadata.is_dir() {
        collect_files(input, input, extensions, &mut files)?;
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
    Ok(files)
}

fn collect_files(
    root: &Path,
    directory: &Path,
    extensions: &[&str],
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
            collect_files(root, &path, extensions, files)?;
        } else if metadata.is_file() && has_extension(&path, extensions) {
            let relative = path.strip_prefix(root).unwrap_or(&path);
            let source = normalized_path(relative);
            files.push((path, source));
        }
    }
    Ok(())
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extensions.contains(&extension.to_ascii_lowercase().as_str()))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn normalized_path(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn read_git_documents(repository: &Path, revision: &str) -> Result<Vec<Document>, IngestError> {
    if !std::fs::metadata(repository)
        .map_err(|source| error(repository, source))?
        .is_dir()
    {
        return Err(error(
            repository,
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "--git input must be a repository folder",
            ),
        ));
    }
    let revision_arg = format!("{revision}^{{commit}}");
    let resolved = Command::new("git")
        .env("GIT_TERMINAL_PROMPT", "0")
        .arg("-C")
        .arg(repository)
        .args(["rev-parse", "--verify", "--end-of-options"])
        .arg(&revision_arg)
        .output()
        .map_err(|source| {
            executable_error(
                repository,
                "git",
                "for Git revision ingestion; install Git",
                source,
            )
        })?;
    if !resolved.status.success() {
        return Err(error(
            repository,
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("git could not resolve '{revision}' to a commit in this repository"),
            ),
        ));
    }
    let commit = String::from_utf8_lossy(&resolved.stdout).trim().to_owned();
    let archive = Command::new("git")
        .env("GIT_TERMINAL_PROMPT", "0")
        .arg("-C")
        .arg(repository)
        .args(["archive", "--format=zip"])
        .arg(commit)
        .output()
        .map_err(|source| {
            executable_error(
                repository,
                "git",
                "for Git revision ingestion; install Git",
                source,
            )
        })?;
    if !archive.status.success() {
        return Err(error(
            repository,
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "git archive failed: {}",
                    String::from_utf8_lossy(&archive.stderr).trim()
                ),
            ),
        ));
    }
    let entries = zip_entries(repository, &archive.stdout, &|name| {
        has_extension(Path::new(name), &DOCUMENT_EXTENSIONS)
    })?;
    Ok(entries
        .into_iter()
        .map(|(source, text)| Document::new(format!("doc:{source}"), source, text))
        .collect())
}

fn zip_entries(
    archive_path: &Path,
    bytes: &[u8],
    include: &dyn Fn(&str) -> bool,
) -> Result<Vec<(String, String)>, IngestError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|source| invalid_data(archive_path, format!("invalid ZIP archive: {source}")))?;
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|source| {
            invalid_data(archive_path, format!("cannot read ZIP entry: {source}"))
        })?;
        let name = entry
            .name()
            .map_err(|source| {
                invalid_data(archive_path, format!("invalid ZIP entry name: {source}"))
            })?
            .into_owned();
        if entry.is_dir() || !include(&name) {
            continue;
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            continue;
        }
        let mut contents = Vec::new();
        entry
            .read_to_end(&mut contents)
            .map_err(|source| error(archive_path, source))?;
        let text = String::from_utf8(contents).map_err(|source| {
            error(
                archive_path,
                io::Error::new(io::ErrorKind::InvalidData, source),
            )
        })?;
        entries.push((name, text));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(entries)
}

fn read_chatgpt_export(archive_path: &Path, bytes: &[u8]) -> Result<Vec<Document>, IngestError> {
    let entries = zip_entries(archive_path, bytes, &is_chatgpt_conversation_file)?;
    let mut documents = Vec::new();
    for (name, contents) in entries {
        let conversations: serde_json::Value =
            serde_json::from_str(&contents).map_err(|source| {
                error(
                    archive_path,
                    io::Error::new(io::ErrorKind::InvalidData, source),
                )
            })?;
        let conversations = conversations.as_array().ok_or_else(|| {
            invalid_data(archive_path, format!("'{name}' must contain a JSON array"))
        })?;
        for conversation in conversations {
            let id = conversation
                .get("conversation_id")
                .or_else(|| conversation.get("id"))
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| invalid_data(archive_path, "ChatGPT conversation has no id"))?;
            let title = conversation
                .get("title")
                .and_then(serde_json::Value::as_str)
                .filter(|title| !title.is_empty())
                .unwrap_or(id);
            let text = chatgpt_transcript(conversation, archive_path)?;
            if !text.is_empty() {
                let mut document = Document::new(
                    format!("chatgpt:{id}"),
                    format!("ChatGPT conversation {id}"),
                    text,
                );
                document.metadata.insert("title".into(), title.into());
                documents.push(document);
            }
        }
    }
    Ok(documents)
}

fn is_chatgpt_conversation_file(name: &str) -> bool {
    let file_name = name.rsplit('/').next().unwrap_or(name);
    file_name == "conversations.json"
        || ((file_name.starts_with("conversations_") || file_name.starts_with("conversations-"))
            && file_name.ends_with(".json"))
}

fn chatgpt_transcript(
    conversation: &serde_json::Value,
    archive_path: &Path,
) -> Result<String, IngestError> {
    let mapping = conversation
        .get("mapping")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| invalid_data(archive_path, "ChatGPT conversation has no message mapping"))?;
    let current = conversation
        .get("current_node")
        .and_then(serde_json::Value::as_str);
    let mut chain = Vec::new();
    let mut seen = HashSet::new();
    let mut cursor = current;
    while let Some(node_id) = cursor {
        if !seen.insert(node_id) {
            return Err(invalid_data(
                archive_path,
                "ChatGPT conversation has a cycle in its message mapping",
            ));
        }
        let node = mapping.get(node_id).ok_or_else(|| {
            invalid_data(
                archive_path,
                "ChatGPT conversation references a missing message",
            )
        })?;
        chain.push(node);
        cursor = node.get("parent").and_then(serde_json::Value::as_str);
    }
    let mut lines = Vec::new();
    for node in chain.into_iter().rev() {
        let Some(message) = node.get("message").filter(|message| !message.is_null()) else {
            continue;
        };
        let Some(role) = message
            .get("author")
            .and_then(|author| author.get("role"))
            .and_then(serde_json::Value::as_str)
        else {
            continue;
        };
        let parts = message
            .get("content")
            .and_then(|content| content.get("parts"))
            .and_then(serde_json::Value::as_array);
        let Some(parts) = parts else { continue };
        let content = parts
            .iter()
            .filter_map(serde_json::Value::as_str)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if !content.is_empty() {
            lines.push(format!("{role}: {content}"));
        }
    }
    Ok(lines.join("\n"))
}

fn read_slack_export(archive_path: &Path, bytes: &[u8]) -> Result<Vec<Document>, IngestError> {
    let entries = zip_entries(archive_path, bytes, &|name| {
        name.ends_with("users.json") || is_slack_message_file(name)
    })?;
    let mut users = HashMap::new();
    for (name, contents) in &entries {
        if name.rsplit('/').next() == Some("users.json") {
            let values: serde_json::Value = serde_json::from_str(contents).map_err(|source| {
                error(
                    archive_path,
                    io::Error::new(io::ErrorKind::InvalidData, source),
                )
            })?;
            if let Some(values) = values.as_array() {
                for user in values {
                    let Some(id) = user.get("id").and_then(serde_json::Value::as_str) else {
                        continue;
                    };
                    let name = user
                        .get("name")
                        .or_else(|| user.get("real_name"))
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or(id);
                    users.insert(id.to_owned(), name.to_owned());
                }
            }
        }
    }
    let mut documents = Vec::new();
    for (path, contents) in entries {
        if !is_slack_message_file(&path) {
            continue;
        }
        let messages: serde_json::Value = serde_json::from_str(&contents).map_err(|source| {
            error(
                archive_path,
                io::Error::new(io::ErrorKind::InvalidData, source),
            )
        })?;
        let Some(messages) = messages.as_array() else {
            continue;
        };
        let mut lines = Vec::new();
        for message in messages {
            let (Some(timestamp), Some(text)) = (
                message.get("ts").and_then(serde_json::Value::as_str),
                message.get("text").and_then(serde_json::Value::as_str),
            ) else {
                continue;
            };
            if text.is_empty() {
                continue;
            }
            let user = message
                .get("user")
                .and_then(serde_json::Value::as_str)
                .map(|id| users.get(id).map_or(id, String::as_str))
                .unwrap_or("unknown user");
            let thread = message
                .get("thread_ts")
                .and_then(serde_json::Value::as_str)
                .filter(|thread_ts| *thread_ts != timestamp)
                .map_or_else(String::new, |thread_ts| format!(" [thread {thread_ts}]"));
            lines.push(format!("[{timestamp}] {user}{thread}: {text}"));
        }
        if !lines.is_empty() {
            let source = format!("Slack/{path}");
            let mut document = Document::new(format!("slack:{path}"), source, lines.join("\n"));
            document.metadata.insert("export_path".into(), path.clone());
            documents.push(document);
        }
    }
    Ok(documents)
}

fn is_slack_message_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let Some(date) = name.strip_suffix(".json") else {
        return false;
    };
    date.len() == 10
        && date.as_bytes()[4] == b'-'
        && date.as_bytes()[7] == b'-'
        && date
            .bytes()
            .enumerate()
            .all(|(index, byte)| matches!(index, 4 | 7) || byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::{ingest, IngestOptions, SourceFormat};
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

        let options = IngestOptions {
            format: SourceFormat::Documents,
            git: false,
            revision: "HEAD",
        };
        assert_eq!(ingest(scratch.path(), &root, options).unwrap().documents, 1);
        let path = scratch.path().join(".lattice/ingest/documents.jsonl");
        let original = std::fs::read_to_string(&path).unwrap();
        let document: serde_json::Value = serde_json::from_str(original.trim()).unwrap();
        assert_eq!(document["id"], "doc:handbook/leave.md");
        assert_eq!(document["source"], "handbook/leave.md");
        assert_eq!(document["text"], "Employees accrue leave.");
        assert_eq!(document["metadata"], serde_json::json!({}));

        ingest(scratch.path(), &root, options).unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), original);

        let empty = scratch.path().join("empty");
        std::fs::create_dir(&empty).unwrap();
        assert!(ingest(scratch.path(), &empty, options).is_err());
        assert_eq!(
            std::fs::read_to_string(scratch.path().join(".lattice/ingest/documents.jsonl"))
                .unwrap(),
            original
        );
    }
}
