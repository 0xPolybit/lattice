//! Explicit, opt-in source plugin ingestion (ADR-022).
//!
//! A plugin is a separate executable speaking versioned JSON Lines over
//! standard input and output. Lattice never searches `PATH` for a plugin,
//! never installs one, never runs through a shell, and never sandboxes it.
//! Confirmation happens in the command line before a normal run starts.

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::{error, invalid_data, publish_documents, Document, IngestError, IngestSummary};

pub(crate) const PROTOCOL_VERSION: u64 = 1;
pub(crate) const MAX_DESCRIBE_BYTES: usize = 64 * 1024;
pub(crate) const MAX_LINE_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_TOTAL_BYTES: usize = 4 * 1024 * 1024;
const MAX_STDERR_FORWARDED: usize = 64 * 1024;
const MAX_STDERR_READER: usize = MAX_STDERR_FORWARDED + 1024;
const MAX_STDERR_TAIL: usize = 2048;

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

#[derive(Debug)]
pub(crate) struct PluginDescription {
    pub(crate) name: String,
    pub(crate) description: String,
}

/// Resolves an explicit plugin path to an existing file without searching
/// `PATH` or following a directory. Relative paths resolve against the
/// current working directory.
pub(crate) fn resolve_plugin_path(path: &Path) -> Result<PathBuf, IngestError> {
    let absolute = std::path::absolute(path).map_err(|source| error(path, source))?;
    let metadata = std::fs::metadata(&absolute).map_err(|source| {
        if source.kind() == io::ErrorKind::NotFound {
            error(
                &absolute,
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!(
                        "plugin executable '{}' was not found; pass an explicit path to a plugin file (PATH is not searched)",
                        path.display()
                    ),
                ),
            )
        } else {
            error(&absolute, source)
        }
    })?;
    if !metadata.is_file() {
        return Err(error(
            &absolute,
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("plugin path '{}' is not a file", path.display()),
            ),
        ));
    }
    Ok(absolute)
}

/// Runs `--describe` on a plugin and validates its protocol v1 description.
pub(crate) fn describe(
    plugin_path: &Path,
    timeout: Duration,
    on_stderr: &mut dyn FnMut(&str),
) -> Result<PluginDescription, IngestError> {
    let plugin = resolve_plugin_path(plugin_path)?;
    let guard = install_interrupts();
    let mut child = command_for(&plugin, false)
        .arg("--describe")
        .spawn()
        .map_err(|source| spawn_error(&plugin, source))?;
    let stdout = child
        .stdout
        .take()
        .expect("plugin stdout is piped when spawned");
    let stderr = child
        .stderr
        .take()
        .expect("plugin stderr is piped when spawned");
    let (sender, receiver) = mpsc::channel();
    spawn_describe_reader(stdout, sender.clone());
    spawn_stderr_reader(stderr, sender.clone());
    drop(sender);

    let deadline = deadline_after(timeout);
    let mut output: Option<Vec<u8>> = None;
    let mut status: Option<ExitStatus> = None;
    let mut stderr_tail = String::new();
    let mut stderr_forwarded = 0;
    let mut stderr_truncated = false;

    loop {
        if Instant::now() >= deadline {
            kill_and_wait(&mut child);
            return Err(timeout_error(&plugin, timeout, "plugin description"));
        }
        if interrupted(&INTERRUPTED) {
            kill_and_wait(&mut child);
            return Err(invalid_data(
                &plugin,
                "plugin description was interrupted; no plugin data was ingested",
            ));
        }
        match receiver.recv_timeout(Duration::from_millis(10)) {
            Ok(Event::DescribeOutput(bytes)) => output = Some(bytes),
            Ok(Event::DescribeError(message)) => {
                kill_and_wait(&mut child);
                return Err(invalid_data(&plugin, message));
            }
            Ok(Event::StderrChunk(chunk)) => forward_stderr(
                &chunk,
                on_stderr,
                &mut stderr_forwarded,
                &mut stderr_truncated,
                &mut stderr_tail,
            ),
            Ok(Event::StderrTruncated) => mark_stderr_truncated(on_stderr, &mut stderr_truncated),
            Ok(Event::StdoutLine(_))
            | Ok(Event::StdoutFinished)
            | Ok(Event::StdoutError(_))
            | Ok(Event::StderrFinished) => {}
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {}
        }
        if status.is_none() {
            match child.try_wait() {
                Ok(Some(finished)) => status = Some(finished),
                Ok(None) => {}
                Err(source) => {
                    kill_and_wait(&mut child);
                    return Err(error(&plugin, source));
                }
            }
        }
        if status.is_some() && output.is_some() {
            break;
        }
    }
    drop(guard);
    drain_stderr_events(
        &receiver,
        on_stderr,
        &mut stderr_forwarded,
        &mut stderr_truncated,
        &mut stderr_tail,
    );

    let status = status.expect("description loop ends only after the child exits");
    let bytes = output.expect("description loop ends only after stdout closes");
    if !status.success() {
        return Err(exit_error(&plugin, status, &stderr_tail, "describe"));
    }
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| invalid_data(&plugin, "plugin description is not valid UTF-8"))?;
    if text.trim().is_empty() {
        return Err(invalid_data(
            &plugin,
            "plugin printed an empty --describe description",
        ));
    }
    let value: Value = serde_json::from_str(text).map_err(|source| {
        invalid_data(
            &plugin,
            format!("plugin --describe output is not valid JSON: {source}"),
        )
    })?;
    parse_description(&plugin, &value)
}

/// Runs a confirmed plugin once, reads its JSON Lines documents, validates
/// every document, and atomically publishes the ingest file only on success.
pub(crate) fn ingest(
    project_dir: &Path,
    input: &Path,
    plugin_path: &Path,
    timeout: Duration,
    on_stderr: &mut dyn FnMut(&str),
) -> Result<IngestSummary, IngestError> {
    let cancel = AtomicBool::new(false);
    ingest_with_cancel(project_dir, input, plugin_path, timeout, on_stderr, &cancel)
}

fn ingest_with_cancel(
    project_dir: &Path,
    input: &Path,
    plugin_path: &Path,
    timeout: Duration,
    on_stderr: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> Result<IngestSummary, IngestError> {
    let plugin = resolve_plugin_path(plugin_path)?;
    let guard = install_interrupts();
    let mut child = command_for(&plugin, true)
        .spawn()
        .map_err(|source| spawn_error(&plugin, source))?;
    let stdout = child
        .stdout
        .take()
        .expect("plugin stdout is piped when spawned");
    let stderr = child
        .stderr
        .take()
        .expect("plugin stderr is piped when spawned");
    let (sender, receiver) = mpsc::channel();
    spawn_stdout_reader(stdout, sender.clone());
    spawn_stderr_reader(stderr, sender.clone());
    drop(sender);

    let request = serde_json::json!({
        "protocol": PROTOCOL_VERSION,
        "input": input.display().to_string(),
    });
    let request_line = format!("{request}\n");
    let request_error = child
        .stdin
        .take()
        .expect("plugin stdin is piped when spawned")
        .write_all(request_line.as_bytes());

    let deadline = deadline_after(timeout);
    let mut documents = Vec::new();
    let mut ids = HashSet::new();
    let mut line_number = 0usize;
    let mut total_bytes = 0usize;
    let mut stdout_done = false;
    let mut status: Option<ExitStatus> = None;
    let mut stderr_tail = String::new();
    let mut stderr_forwarded = 0;
    let mut stderr_truncated = false;

    loop {
        if Instant::now() >= deadline {
            kill_and_wait(&mut child);
            return Err(timeout_error(&plugin, timeout, "plugin"));
        }
        if interrupted(cancel) {
            kill_and_wait(&mut child);
            return Err(invalid_data(
                &plugin,
                "plugin was interrupted; the previous ingest file was not changed",
            ));
        }
        match receiver.recv_timeout(Duration::from_millis(10)) {
            Ok(Event::StdoutLine(line)) => {
                line_number += 1;
                total_bytes = total_bytes.saturating_add(line.len() + 1);
                if total_bytes > MAX_TOTAL_BYTES {
                    kill_and_wait(&mut child);
                    return Err(invalid_data(
                        &plugin,
                        format!(
                            "plugin output exceeds the {MAX_TOTAL_BYTES} byte total output limit"
                        ),
                    ));
                }
                let document = match parse_document_line(&plugin, &line, line_number) {
                    Ok(document) => document,
                    Err(problem) => {
                        kill_and_wait(&mut child);
                        return Err(problem);
                    }
                };
                if !ids.insert(document.id.clone()) {
                    let duplicate = document.id;
                    kill_and_wait(&mut child);
                    return Err(invalid_data(
                        &plugin,
                        format!(
                            "plugin output line {line_number} repeats document id '{duplicate}'"
                        ),
                    ));
                }
                documents.push(document);
            }
            Ok(Event::StdoutFinished) => stdout_done = true,
            Ok(Event::StdoutError(message)) => {
                kill_and_wait(&mut child);
                return Err(invalid_data(&plugin, message));
            }
            Ok(Event::StderrChunk(chunk)) => forward_stderr(
                &chunk,
                on_stderr,
                &mut stderr_forwarded,
                &mut stderr_truncated,
                &mut stderr_tail,
            ),
            Ok(Event::StderrTruncated) => mark_stderr_truncated(on_stderr, &mut stderr_truncated),
            Ok(Event::StderrFinished)
            | Ok(Event::DescribeOutput(_))
            | Ok(Event::DescribeError(_)) => {}
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => stdout_done = true,
        }
        if status.is_none() {
            match child.try_wait() {
                Ok(Some(finished)) => status = Some(finished),
                Ok(None) => {}
                Err(source) => {
                    kill_and_wait(&mut child);
                    return Err(error(&plugin, source));
                }
            }
        }
        if status.is_some() && stdout_done {
            break;
        }
    }
    drop(guard);
    drain_stderr_events(
        &receiver,
        on_stderr,
        &mut stderr_forwarded,
        &mut stderr_truncated,
        &mut stderr_tail,
    );

    let status = status.expect("plugin loop ends only after the child exits");
    if !status.success() {
        return Err(exit_error(&plugin, status, &stderr_tail, "ingest"));
    }
    if let Err(source) = request_error {
        return Err(invalid_data(
            &plugin,
            format!("plugin closed standard input before the request was written: {source}"),
        ));
    }
    if documents.is_empty() {
        return Err(invalid_data(
            &plugin,
            "no supported documents were produced by the plugin; check the input and plugin",
        ));
    }
    publish_documents(project_dir, &plugin, documents)
}

fn command_for(plugin: &Path, piped_stdin: bool) -> Command {
    let is_python = plugin
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("py"));
    let mut command = if is_python {
        #[cfg(windows)]
        let interpreter = "python";
        #[cfg(not(windows))]
        let interpreter = "python3";
        let mut command = Command::new(interpreter);
        command.arg(plugin);
        command
    } else {
        Command::new(plugin)
    };
    command
        .stdin(if piped_stdin {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    remove_lattice_environment(&mut command);
    command
}

fn remove_lattice_environment(command: &mut Command) {
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("LATTICE_")
        {
            command.env_remove(key);
        }
    }
}

fn spawn_error(plugin: &Path, source: io::Error) -> IngestError {
    error(
        plugin,
        io::Error::new(
            source.kind(),
            format!("cannot start plugin '{}': {source}", plugin.display()),
        ),
    )
}

fn parse_description(plugin: &Path, value: &Value) -> Result<PluginDescription, IngestError> {
    let Some(object) = value.as_object() else {
        return Err(invalid_data(
            plugin,
            "plugin --describe output must be one JSON object",
        ));
    };
    for key in object.keys() {
        if !matches!(
            key.as_str(),
            "protocol" | "name" | "description" | "capabilities"
        ) {
            return Err(invalid_data(
                plugin,
                format!("plugin --describe output has unknown field '{key}'"),
            ));
        }
    }
    let protocol = object.get("protocol").ok_or_else(|| {
        invalid_data(
            plugin,
            "plugin --describe output is missing required field 'protocol'",
        )
    })?;
    if protocol.as_u64() != Some(PROTOCOL_VERSION) {
        return Err(invalid_data(
            plugin,
            format!(
                "unsupported plugin protocol version {protocol}; this build supports protocol {PROTOCOL_VERSION}"
            ),
        ));
    }
    let name = required_description_text(plugin, object, "name")?;
    let description = required_description_text(plugin, object, "description")?;
    if let Some(capabilities) = object.get("capabilities") {
        let Some(capabilities) = capabilities.as_array() else {
            return Err(invalid_data(
                plugin,
                "plugin --describe field 'capabilities' must be an array of strings",
            ));
        };
        for capability in capabilities {
            let Some(capability) = capability.as_str() else {
                return Err(invalid_data(
                    plugin,
                    "plugin --describe field 'capabilities' must be an array of strings",
                ));
            };
            if capability != "documents" {
                return Err(invalid_data(
                    plugin,
                    format!(
                        "unsupported plugin capability '{capability}'; protocol {PROTOCOL_VERSION} supports only 'documents'"
                    ),
                ));
            }
        }
    }
    Ok(PluginDescription { name, description })
}

fn required_description_text(
    plugin: &Path,
    object: &serde_json::Map<String, Value>,
    field: &str,
) -> Result<String, IngestError> {
    let Some(value) = object.get(field) else {
        return Err(invalid_data(
            plugin,
            format!("plugin --describe output is missing required field '{field}'"),
        ));
    };
    let Some(text) = value.as_str() else {
        return Err(invalid_data(
            plugin,
            format!("plugin --describe field '{field}' must be a string"),
        ));
    };
    if text.trim().is_empty() {
        return Err(invalid_data(
            plugin,
            format!("plugin --describe field '{field}' must not be empty"),
        ));
    }
    Ok(text.to_owned())
}

fn parse_document_line(
    plugin: &Path,
    line: &[u8],
    line_number: usize,
) -> Result<Document, IngestError> {
    let text = std::str::from_utf8(line).map_err(|_| {
        invalid_data(
            plugin,
            format!("plugin output line {line_number} is not valid UTF-8"),
        )
    })?;
    let value: Value = serde_json::from_str(text).map_err(|source| {
        invalid_data(
            plugin,
            format!("plugin output line {line_number} is not valid JSON: {source}"),
        )
    })?;
    parse_document(plugin, value, line_number)
}

fn parse_document(
    plugin: &Path,
    value: Value,
    line_number: usize,
) -> Result<Document, IngestError> {
    let Value::Object(mut object) = value else {
        return Err(invalid_data(
            plugin,
            format!("plugin output line {line_number} must be a JSON object"),
        ));
    };
    for key in object.keys() {
        if !matches!(key.as_str(), "id" | "source" | "time" | "text" | "metadata") {
            return Err(invalid_data(
                plugin,
                format!("plugin output line {line_number} has unknown field '{key}'"),
            ));
        }
    }
    let id = take_string(plugin, &mut object, line_number, "id", true)?;
    let source = take_string(plugin, &mut object, line_number, "source", true)?;
    let time = match object.remove("time") {
        None => None,
        Some(Value::String(time)) if !time.is_empty() => Some(time),
        Some(Value::String(_)) => {
            return Err(invalid_data(
                plugin,
                format!("plugin output line {line_number} field 'time' must not be empty"),
            ));
        }
        Some(_) => {
            return Err(invalid_data(
                plugin,
                format!("plugin output line {line_number} field 'time' must be a string"),
            ));
        }
    };
    let text = take_string(plugin, &mut object, line_number, "text", false)?;
    let metadata = match object.remove("metadata") {
        None => BTreeMap::new(),
        Some(Value::Object(values)) => {
            let mut metadata = BTreeMap::new();
            for (key, value) in values {
                let Some(value) = value.as_str() else {
                    return Err(invalid_data(
                        plugin,
                        format!(
                            "plugin output line {line_number} metadata value for '{key}' must be a string"
                        ),
                    ));
                };
                metadata.insert(key, value.to_owned());
            }
            metadata
        }
        Some(_) => {
            return Err(invalid_data(
                plugin,
                format!("plugin output line {line_number} field 'metadata' must be an object of strings"),
            ));
        }
    };
    Ok(Document::with_details(id, source, time, text, metadata))
}

fn take_string(
    plugin: &Path,
    object: &mut serde_json::Map<String, Value>,
    line_number: usize,
    field: &str,
    non_empty: bool,
) -> Result<String, IngestError> {
    let Some(value) = object.remove(field) else {
        return Err(invalid_data(
            plugin,
            format!("plugin output line {line_number} is missing required field '{field}'"),
        ));
    };
    let Value::String(text) = value else {
        return Err(invalid_data(
            plugin,
            format!("plugin output line {line_number} field '{field}' must be a string"),
        ));
    };
    if non_empty && text.is_empty() {
        return Err(invalid_data(
            plugin,
            format!("plugin output line {line_number} field '{field}' must not be empty"),
        ));
    }
    Ok(text)
}

fn forward_stderr(
    chunk: &str,
    on_stderr: &mut dyn FnMut(&str),
    forwarded: &mut usize,
    truncated: &mut bool,
    tail: &mut String,
) {
    tail.push_str(chunk);
    if tail.len() > MAX_STDERR_TAIL {
        let mut start = tail.len() - MAX_STDERR_TAIL;
        while start < tail.len() && !tail.is_char_boundary(start) {
            start += 1;
        }
        tail.drain(..start);
    }
    if *forwarded < MAX_STDERR_FORWARDED {
        let remaining = MAX_STDERR_FORWARDED - *forwarded;
        let mut take = chunk.len().min(remaining);
        while take > 0 && !chunk.is_char_boundary(take) {
            take -= 1;
        }
        if take > 0 {
            on_stderr(&chunk[..take]);
            *forwarded += take;
        }
        if take < chunk.len() && !*truncated {
            *truncated = true;
            on_stderr("\n[lattice: plugin stderr truncated]\n");
        }
    } else if !*truncated {
        *truncated = true;
        on_stderr("\n[lattice: plugin stderr truncated]\n");
    }
}

fn mark_stderr_truncated(on_stderr: &mut dyn FnMut(&str), truncated: &mut bool) {
    if !*truncated {
        *truncated = true;
        on_stderr("\n[lattice: plugin stderr truncated]\n");
    }
}

fn drain_stderr_events(
    receiver: &mpsc::Receiver<Event>,
    on_stderr: &mut dyn FnMut(&str),
    forwarded: &mut usize,
    truncated: &mut bool,
    tail: &mut String,
) {
    while let Ok(event) = receiver.try_recv() {
        match event {
            Event::StderrChunk(chunk) => {
                forward_stderr(&chunk, on_stderr, forwarded, truncated, tail);
            }
            Event::StderrTruncated => mark_stderr_truncated(on_stderr, truncated),
            _ => {}
        }
    }
}

enum Event {
    StdoutLine(Vec<u8>),
    StdoutFinished,
    StdoutError(String),
    DescribeOutput(Vec<u8>),
    DescribeError(String),
    StderrChunk(String),
    StderrTruncated,
    StderrFinished,
}

fn spawn_stdout_reader(stream: impl Read + Send + 'static, sender: Sender<Event>) {
    thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut line = Vec::new();
        loop {
            let available = match reader.fill_buf() {
                Ok(buffer) => buffer,
                Err(source) if source.kind() == io::ErrorKind::Interrupted => continue,
                Err(source) => {
                    let _ = sender.send(Event::StdoutError(format!(
                        "cannot read plugin standard output: {source}"
                    )));
                    return;
                }
            };
            if available.is_empty() {
                if !line.is_empty() {
                    let _ = sender.send(Event::StdoutLine(std::mem::take(&mut line)));
                }
                let _ = sender.send(Event::StdoutFinished);
                return;
            }
            let newline = available.iter().position(|&byte| byte == b'\n');
            let take = newline.unwrap_or(available.len());
            if line.len() + take > MAX_LINE_BYTES {
                let _ = sender.send(Event::StdoutError(format!(
                    "plugin output line exceeds the {MAX_LINE_BYTES} byte limit"
                )));
                return;
            }
            line.extend_from_slice(&available[..take]);
            if let Some(position) = newline {
                reader.consume(position + 1);
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                if sender
                    .send(Event::StdoutLine(std::mem::take(&mut line)))
                    .is_err()
                {
                    return;
                }
            } else {
                reader.consume(take);
            }
        }
    });
}

fn spawn_describe_reader(stream: impl Read + Send + 'static, sender: Sender<Event>) {
    thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut output = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    if output.len() + read > MAX_DESCRIBE_BYTES {
                        let _ = sender.send(Event::DescribeError(format!(
                            "plugin --describe output exceeds the {MAX_DESCRIBE_BYTES} byte limit"
                        )));
                        return;
                    }
                    output.extend_from_slice(&buffer[..read]);
                }
                Err(source) if source.kind() == io::ErrorKind::Interrupted => continue,
                Err(source) => {
                    let _ = sender.send(Event::DescribeError(format!(
                        "cannot read plugin description: {source}"
                    )));
                    return;
                }
            }
        }
        let _ = sender.send(Event::DescribeOutput(output));
    });
}

fn spawn_stderr_reader(mut stream: impl Read + Send + 'static, sender: Sender<Event>) {
    thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        let mut sent = 0usize;
        let mut truncated = false;
        loop {
            match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    if truncated {
                        continue;
                    }
                    if sent >= MAX_STDERR_READER {
                        if sender.send(Event::StderrTruncated).is_err() {
                            return;
                        }
                        truncated = true;
                        continue;
                    }
                    let text = String::from_utf8_lossy(&buffer[..read]);
                    let remaining = MAX_STDERR_READER - sent;
                    let mut take = text.len().min(remaining);
                    while take > 0 && !text.is_char_boundary(take) {
                        take -= 1;
                    }
                    if take > 0 {
                        if sender
                            .send(Event::StderrChunk(text[..take].to_owned()))
                            .is_err()
                        {
                            return;
                        }
                        sent += take;
                    }
                    if take < text.len() {
                        if sender.send(Event::StderrTruncated).is_err() {
                            return;
                        }
                        truncated = true;
                    }
                }
                Err(source) if source.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let _ = sender.send(Event::StderrFinished);
    });
}

fn deadline_after(timeout: Duration) -> Instant {
    Instant::now()
        .checked_add(timeout)
        .unwrap_or_else(|| Instant::now() + Duration::from_secs(365 * 24 * 60 * 60))
}

fn timeout_error(plugin: &Path, timeout: Duration, what: &str) -> IngestError {
    invalid_data(
        plugin,
        format!(
            "{what} timed out after {} second(s); the previous ingest file was not changed",
            timeout.as_secs()
        ),
    )
}

fn exit_error(plugin: &Path, status: ExitStatus, stderr_tail: &str, mode: &str) -> IngestError {
    let detail = stderr_tail.trim();
    let tail = if detail.is_empty() {
        String::new()
    } else {
        format!("; plugin stderr: {detail}")
    };
    invalid_data(
        plugin,
        format!(
            "plugin {mode} exited with {}{tail}",
            exit_status_text(status)
        ),
    )
}

fn exit_status_text(status: ExitStatus) -> String {
    match status.code() {
        Some(code) => format!("status {code}"),
        None => "a signal".to_owned(),
    }
}

fn kill_and_wait(child: &mut Child) {
    if let Ok(None) = child.try_wait() {
        let _ = child.kill();
    }
    let _ = child.wait();
}

fn interrupted(cancel: &AtomicBool) -> bool {
    cancel.load(Ordering::SeqCst) || INTERRUPTED.load(Ordering::SeqCst)
}

struct InterruptGuard {
    installed: bool,
}

impl Drop for InterruptGuard {
    fn drop(&mut self) {
        if self.installed {
            interrupts::uninstall();
        }
    }
}

fn install_interrupts() -> InterruptGuard {
    INTERRUPTED.store(false, Ordering::SeqCst);
    InterruptGuard {
        installed: interrupts::install(),
    }
}

#[cfg(windows)]
mod interrupts {
    use super::INTERRUPTED;
    use std::sync::atomic::Ordering;

    extern "system" {
        fn SetConsoleCtrlHandler(
            handler: Option<unsafe extern "system" fn(u32) -> i32>,
            add: i32,
        ) -> i32;
    }

    unsafe extern "system" fn handler(control: u32) -> i32 {
        if matches!(control, 0 | 1 | 2 | 5 | 6) {
            INTERRUPTED.store(true, Ordering::SeqCst);
            1
        } else {
            0
        }
    }

    pub(super) fn install() -> bool {
        unsafe { SetConsoleCtrlHandler(Some(handler), 1) != 0 }
    }

    pub(super) fn uninstall() {
        unsafe {
            SetConsoleCtrlHandler(Some(handler), 0);
        }
    }
}

#[cfg(unix)]
mod interrupts {
    use super::INTERRUPTED;
    use std::sync::atomic::Ordering;

    const SIGINT: i32 = 2;
    const SIGTERM: i32 = 15;
    const SIG_DFL: usize = 0;

    extern "C" {
        fn signal(signal: i32, handler: usize) -> usize;
    }

    extern "C" fn handler(_: i32) {
        INTERRUPTED.store(true, Ordering::SeqCst);
    }

    pub(super) fn install() -> bool {
        unsafe {
            signal(SIGINT, handler as *const () as usize);
            signal(SIGTERM, handler as *const () as usize);
        }
        true
    }

    pub(super) fn uninstall() {
        unsafe {
            signal(SIGINT, SIG_DFL);
            signal(SIGTERM, SIG_DFL);
        }
    }
}

#[cfg(not(any(windows, unix)))]
mod interrupts {
    pub(super) fn install() -> bool {
        false
    }

    pub(super) fn uninstall() {}
}

#[cfg(test)]
mod tests {
    use super::{describe, ingest_with_cancel, parse_description, parse_document};
    use serde_json::json;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "lattice-plugin-unit-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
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
    fn describe_validation_rejects_bad_protocol_and_fields() {
        let plugin = Path::new("plugin.py");
        let valid = json!({
            "protocol": 1,
            "name": "fixture",
            "description": "A fixture plugin",
            "capabilities": ["documents"]
        });
        let parsed = parse_description(plugin, &valid).unwrap();
        assert_eq!(parsed.name, "fixture");
        assert_eq!(parsed.description, "A fixture plugin");
        assert!(parse_description(
            plugin,
            &json!({"protocol": 2, "name": "a", "description": "b"})
        )
        .unwrap_err()
        .to_string()
        .contains("unsupported plugin protocol"));
        assert!(
            parse_description(plugin, &json!({"protocol": 1, "name": "a"}))
                .unwrap_err()
                .to_string()
                .contains("missing required field 'description'")
        );
        assert!(parse_description(
            plugin,
            &json!({"protocol": 1, "name": "a", "description": "b", "extra": 1})
        )
        .unwrap_err()
        .to_string()
        .contains("unknown field 'extra'"));
        assert!(parse_description(
            plugin,
            &json!({"protocol": 1, "name": "a", "description": "b", "capabilities": ["records"]})
        )
        .unwrap_err()
        .to_string()
        .contains("unsupported plugin capability"));
    }

    #[test]
    fn document_validation_accepts_optional_time_and_metadata() {
        let plugin = Path::new("plugin.py");
        let document = parse_document(
            plugin,
            json!({
                "id": "doc:one",
                "source": "one.md",
                "time": "2026-12-17T10:00:00Z",
                "text": "Hello",
                "metadata": {"path": "one.md"}
            }),
            1,
        )
        .unwrap();
        assert_eq!(document.id, "doc:one");
        assert_eq!(document.time.as_deref(), Some("2026-12-17T10:00:00Z"));
        assert_eq!(
            document.metadata.get("path").map(String::as_str),
            Some("one.md")
        );
        let plain = parse_document(
            plugin,
            json!({"id": "doc:two", "source": "two.md", "text": "Text"}),
            2,
        )
        .unwrap();
        assert_eq!(plain.time, None);
        assert!(plain.metadata.is_empty());
        assert!(parse_document(
            plugin,
            json!({"id": "doc", "text": "x", "source": "s", "nope": true}),
            3
        )
        .unwrap_err()
        .to_string()
        .contains("unknown field 'nope'"));
        for invalid in [
            json!({"source": "s", "text": "x"}),
            json!({"id": "i", "text": "x"}),
            json!({"id": "i", "source": "s"}),
            json!({"id": 4, "source": "s", "text": "x"}),
            json!({"id": "i", "source": "s", "text": 4}),
            json!({"id": "i", "source": "s", "text": "x", "metadata": {"k": 4}}),
        ] {
            assert!(parse_document(plugin, invalid, 1).is_err());
        }
    }

    #[test]
    fn cancellation_kills_a_sleeping_plugin_and_preserves_ingest() {
        let scratch = Scratch::new();
        let project = scratch.path().join("project");
        std::fs::create_dir_all(project.join(".lattice/ingest")).unwrap();
        let previous =
            b"{\"id\":\"doc:old\",\"source\":\"old.md\",\"text\":\"Old\",\"metadata\":{}}\n";
        std::fs::write(project.join(".lattice/ingest/documents.jsonl"), previous).unwrap();
        let pid_file = scratch.path().join("child.pid");
        let plugin = scratch.path().join("sleep.py");
        std::fs::write(
            &plugin,
            format!(
                concat!(
                    "import json, os, sys, time\n",
                    "if '--describe' in sys.argv:\n",
                    "    print(json.dumps({{'protocol':1,'name':'sleep','description':'sleeps'}}))\n",
                    "    sys.exit(0)\n",
                    "sys.stdin.readline()\n",
                    "open({:?}, 'w').write(str(os.getpid()))\n",
                    "time.sleep(30)\n"
                ),
                pid_file.to_string_lossy()
            ),
        )
        .unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let worker_plugin = plugin.clone();
        let worker_project = project.clone();
        let worker = std::thread::spawn(move || {
            let mut ignore = |_: &str| {};
            ingest_with_cancel(
                &worker_project,
                Path::new("input"),
                &worker_plugin,
                Duration::from_secs(30),
                &mut ignore,
                &worker_cancel,
            )
        });
        let started = Instant::now();
        let pid = loop {
            if let Some(pid) = std::fs::read_to_string(&pid_file)
                .ok()
                .and_then(|text| text.trim().parse::<u32>().ok())
            {
                break pid;
            }
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "sleeping plugin did not start"
            );
            std::thread::sleep(Duration::from_millis(20));
        };
        cancel.store(true, Ordering::SeqCst);
        let result = worker.join().unwrap();
        let message = result.unwrap_err().to_string();
        assert!(message.contains("interrupted"), "{message}");
        assert_eq!(
            std::fs::read(project.join(".lattice/ingest/documents.jsonl")).unwrap(),
            previous
        );
        assert!(!process_is_running(pid), "child {pid} is still running");
    }

    fn process_is_running(pid: u32) -> bool {
        #[cfg(windows)]
        {
            let output = std::process::Command::new("tasklist")
                .args(["/FI", &format!("PID eq {pid}"), "/NH"])
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout);
            let pid = pid.to_string();
            text.split_whitespace().any(|token| token == pid)
        }
        #[cfg(not(windows))]
        {
            std::path::Path::new(&format!("/proc/{pid}")).exists()
        }
    }

    #[test]
    fn describe_rejects_missing_plugin_without_path_search() {
        let result = describe(
            Path::new("missing-plugin-file"),
            Duration::from_secs(5),
            &mut |_| {},
        );
        let message = result.unwrap_err().to_string();
        assert!(message.contains("was not found"), "{message}");
        assert!(message.contains("PATH is not searched"), "{message}");
    }
}
