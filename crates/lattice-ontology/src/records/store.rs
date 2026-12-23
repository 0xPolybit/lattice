//! Locked, append-only writes to a project's per-class JSONL logs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, Read, Seek, SeekFrom, Write};
use std::path::Path;

use time::OffsetDateTime;

use super::import::{AppendImportReport, ImportMode, ImportRow};
use super::validation::UniqueIndex;
use super::{
    apply_event, class_log_names, load_project_records, resolve_target, ClassMembers, RecordError,
    RecordErrorKind, RecordEvent, RecordOperation, Replay, TargetResolution, MAX_RECORD_LINE_BYTES,
};
use crate::files::link_problem;
use crate::query::ClassInfo;
use crate::schema::Schema;

#[derive(Debug)]
pub enum StoreError {
    /// The event or existing log violates the record contract.
    Invalid(RecordError),
    /// The project lock or filesystem operation failed.
    Io(RecordError),
}

/// Summary of a permanent removal from one class log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ForgetReport {
    pub log_name: String,
    pub removed_operations: usize,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Invalid(error) | StoreError::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for StoreError {}

/// Read a project snapshot while holding a shared lock so a reader cannot observe a partial append.
pub(crate) fn load_snapshot(
    project_dir: &Path,
    schema: &Schema,
    as_of: Option<OffsetDateTime>,
) -> Result<BTreeMap<String, Replay>, RecordError> {
    let lock = project_lock(project_dir, false)?;
    let loaded = load_project_records(project_dir, schema, as_of);
    drop(lock);
    loaded
}

/// Validate and append one complete JSONL event while holding the project's exclusive write lock.
pub(crate) fn append_event(
    project_dir: &Path,
    schema: &Schema,
    event: &RecordEvent,
) -> Result<(), StoreError> {
    let _lock = project_lock(project_dir, true).map_err(StoreError::Io)?;
    let class_logs = class_log_names(schema).map_err(StoreError::Invalid)?;
    let current = load_project_records(project_dir, schema, None).map_err(classify_log_error)?;
    super::validation::validate_event(schema, event, &current).map_err(StoreError::Invalid)?;
    let log_name = class_logs.get(&event.class).ok_or_else(|| {
        StoreError::Invalid(RecordError::at(
            0,
            format!("unknown class '{}'", event.class),
        ))
    })?;

    let line = event.to_json_line().map_err(StoreError::Invalid)?;
    if line.len() > MAX_RECORD_LINE_BYTES {
        return Err(StoreError::Invalid(RecordError::at(
            0,
            format!("record line exceeds the {MAX_RECORD_LINE_BYTES}-byte limit"),
        )));
    }

    let mut bytes = line.into_bytes();
    bytes.push(b'\n');
    append_log_bytes(project_dir, log_name, &bytes)
}

/// Remove every operation for one record from its class log while holding the exclusive project lock.
pub(crate) fn forget_record(
    project_dir: &Path,
    schema: &Schema,
    class_name: &str,
    id: &str,
) -> Result<ForgetReport, StoreError> {
    let _lock = project_lock(project_dir, true).map_err(StoreError::Io)?;
    let class_logs = class_log_names(schema).map_err(StoreError::Invalid)?;
    let log_name = class_logs.get(class_name).ok_or_else(|| {
        StoreError::Invalid(RecordError::at(0, format!("unknown class '{class_name}'")))
    })?;
    let current = load_project_records(project_dir, schema, None).map_err(classify_log_error)?;
    if !current
        .get(class_name)
        .is_some_and(|state| state.records.contains_key(id))
    {
        return Err(StoreError::Invalid(RecordError::at(
            0,
            format!("record '{class_name}:{id}' does not exist"),
        )));
    }

    // A waiting suggestion may hold the values that are being erased.
    crate::proposals::remove_mentioning(project_dir, id).map_err(|error| {
        StoreError::Io(RecordError::io(
            0,
            format!("cannot remove the suggestions that name '{id}': {error}"),
        ))
    })?;

    let log_path = project_dir.join("data").join(log_name);
    check_log_writable(&log_path)?;
    let original = std::fs::read(&log_path).map_err(|error| {
        StoreError::Io(RecordError::io(
            0,
            format!("cannot read {}: {error}", log_path.display()),
        ))
    })?;
    let text = std::str::from_utf8(&original).map_err(|error| {
        StoreError::Invalid(RecordError::at(
            0,
            format!("{} is not valid UTF-8: {error}", log_path.display()),
        ))
    })?;
    let mut remaining = Vec::with_capacity(original.len());
    let mut removed_operations = 0usize;
    for (index, bytes) in original.split_inclusive(|byte| *byte == b'\n').enumerate() {
        let mut operation = std::str::from_utf8(bytes).map_err(|error| {
            StoreError::Invalid(RecordError::at(
                index + 1,
                format!("{} is not valid UTF-8: {error}", log_path.display()),
            ))
        })?;
        operation = operation.strip_suffix('\n').unwrap_or(operation);
        operation = operation.strip_suffix('\r').unwrap_or(operation);
        if index == 0 {
            operation = operation.strip_prefix('\u{feff}').unwrap_or(operation);
        }
        let event =
            super::RecordEvent::parse(operation, class_name, index + 1).map_err(|error| {
                StoreError::Invalid(error.with_context(log_path.display().to_string()))
            })?;
        if event.id == id {
            removed_operations += 1;
        } else {
            remaining.extend_from_slice(bytes);
        }
    }
    if removed_operations == 0 || text.is_empty() {
        return Err(StoreError::Invalid(RecordError::at(
            0,
            format!("record '{class_name}:{id}' has no operations to forget"),
        )));
    }
    remove_derived_sqlite_cache(project_dir).map_err(classify_log_error)?;
    crate::files::write_file_atomic_bytes(&log_path, &remaining).map_err(|error| {
        StoreError::Io(RecordError::io(
            0,
            format!("cannot atomically update {}: {error}", log_path.display()),
        ))
    })?;
    Ok(ForgetReport {
        log_name: log_name.clone(),
        removed_operations,
    })
}

/// Validates imported rows one at a time against one locked snapshot, and publishes the accepted
/// operations with one atomic replacement. A rejected row contributes no operations. Nothing is
/// written unless `publish` is called.
pub(crate) struct ImportWriter<'a> {
    project_dir: &'a Path,
    schema: &'a Schema,
    class: &'a ClassInfo,
    mode: ImportMode,
    /// Loaded for the first row, so an unusable input file never takes the project lock.
    target: Option<ImportTarget<'a>>,
    error: Option<StoreError>,
    report: AppendImportReport,
}

struct ImportTarget<'a> {
    _lock: File,
    log_name: String,
    current: BTreeMap<String, Replay>,
    unique: UniqueIndex<'a>,
    members: ClassMembers,
    batch_at: OffsetDateTime,
    lines: usize,
    staged: Vec<u8>,
}

impl<'a> ImportTarget<'a> {
    fn load(
        project_dir: &Path,
        schema: &'a Schema,
        class: &'a ClassInfo,
    ) -> Result<Self, StoreError> {
        let lock = project_lock(project_dir, true).map_err(StoreError::Io)?;
        let log_name = class_log_names(schema)
            .map_err(StoreError::Invalid)?
            .remove(&class.name)
            .ok_or_else(|| {
                StoreError::Invalid(RecordError::at(
                    0,
                    format!("unknown class '{}'", class.name),
                ))
            })?;
        let current =
            load_project_records(project_dir, schema, None).map_err(classify_log_error)?;
        Ok(ImportTarget {
            _lock: lock,
            unique: UniqueIndex::new(schema, class, &current),
            members: ClassMembers::new(schema, &class.name).map_err(StoreError::Invalid)?,
            lines: count_log_lines(&project_dir.join("data").join(&log_name))?,
            batch_at: OffsetDateTime::now_utc(),
            staged: Vec::new(),
            log_name,
            current,
        })
    }

    /// The record that `id` of this class was merged into, when it was.
    fn merged_into<'b>(&'b self, class: &ClassInfo, id: &'b str) -> Option<&'b str> {
        self.current.get(&class.name)?.merged_into(id)
    }

    /// Points each link to a merged record at the record it was merged into.
    fn redirect_links(
        &self,
        schema: &Schema,
        class: &ClassInfo,
        events: &mut [RecordEvent],
        report: &mut AppendImportReport,
    ) {
        for event in events {
            let RecordOperation::Link { relation, to } = &mut event.op else {
                continue;
            };
            let Some(relation) = class.relations.iter().find(|r| r.name == *relation) else {
                continue;
            };
            // Only a link with no live record to mean can mean a merged one.
            let TargetResolution::Deleted { classes } =
                resolve_target(schema, &self.current, &relation.target, to)
            else {
                continue;
            };
            let Some(kept) = classes
                .iter()
                .find_map(|class| self.current.get(class)?.merged_into(to))
            else {
                continue;
            };
            report.redirected.insert(format!(
                "links to '{to}' now point to '{kept}', which it was merged into"
            ));
            *to = kept.to_string();
        }
    }

    /// Stage every operation of a row, or none and say why.
    fn stage(
        &mut self,
        schema: &Schema,
        class: &'a ClassInfo,
        events: Vec<RecordEvent>,
    ) -> Result<(), String> {
        let Some(row_id) = events.first().map(|event| event.id.clone()) else {
            return Err("row contains no record operations".to_string());
        };
        let row_has_put = events.iter().any(|event| {
            event.class == class.name && matches!(&event.op, RecordOperation::Put { .. })
        });
        let mut encoded = Vec::new();
        let mut accepted_events = Vec::with_capacity(events.len());
        for mut event in events {
            if event.class != class.name {
                return Err(format!(
                    "row contains class '{}' but import target is '{}'",
                    event.class, class.name
                ));
            }
            event.at = self.batch_at;
            super::validation::validate_import_event(
                schema,
                class,
                &event,
                &self.current,
                row_has_put && event.id == row_id,
                &self.unique,
            )
            .map_err(|error| error.message)?;
            let line = event.to_json_line().map_err(|error| error.message)?;
            encoded.extend_from_slice(line.as_bytes());
            encoded.push(b'\n');
            accepted_events.push(event);
        }

        self.staged.extend_from_slice(&encoded);
        for event in accepted_events {
            self.lines += 1;
            let id = event.id.clone();
            if let Some(state) = self.current.get_mut(&class.name) {
                if let Some(record) = state.records.get(&id) {
                    self.unique.remove(record);
                }
                apply_event(&mut state.records, event, &self.members, self.lines);
                if let Some(record) = state.records.get(&id) {
                    self.unique.insert(class, record);
                }
            }
        }
        Ok(())
    }
}

impl<'a> ImportWriter<'a> {
    pub(crate) fn new(
        project_dir: &'a Path,
        schema: &'a Schema,
        class: &'a ClassInfo,
        mode: ImportMode,
    ) -> Self {
        ImportWriter {
            project_dir,
            schema,
            class,
            mode,
            target: None,
            error: None,
            report: AppendImportReport {
                imported_rows: 0,
                row_errors: Vec::new(),
                stopped_on_error: false,
                merged_rows: 0,
                skipped: Vec::new(),
                redirected: BTreeSet::new(),
            },
        }
    }

    /// Check and stage one row. Rows after a stop or a failure are ignored; `publish` reports it.
    pub(crate) fn push(&mut self, row: ImportRow) {
        if self.error.is_some() || self.report.stopped_on_error {
            return;
        }
        if let Err(error) = self.load_target() {
            self.error = Some(error);
            return;
        }
        let target = self.target.as_mut().expect("the target was loaded above");
        let staged = row.result.and_then(|mut events| {
            if let Some((id, kept)) = events
                .first()
                .and_then(|event| Some((&event.id, target.merged_into(self.class, &event.id)?)))
            {
                self.report.skipped.push(format!(
                    "row {}: skipped '{id}', which was merged into '{kept}'",
                    row.number
                ));
                return Ok(false);
            }
            target.redirect_links(self.schema, self.class, &mut events, &mut self.report);
            target.stage(self.schema, self.class, events).map(|()| true)
        });
        match staged {
            Ok(true) => self.report.imported_rows += 1,
            Ok(false) => self.report.merged_rows += 1,
            Err(message) => {
                self.report.row_errors.push((row.number, message));
                self.report.stopped_on_error = self.mode == ImportMode::Fail;
            }
        }
    }

    pub(crate) fn publish(mut self) -> Result<AppendImportReport, StoreError> {
        self.load_target()?;
        if let Some(error) = self.error {
            return Err(error);
        }
        let ImportTarget {
            _lock,
            log_name,
            staged,
            current,
            unique,
            ..
        } = self.target.expect("the target was loaded above");
        // The rewrite holds the whole log in memory, so release the record state first.
        drop(current);
        drop(unique);
        if !staged.is_empty() {
            replace_log_bytes(self.project_dir, &log_name, &staged)?;
        }
        Ok(self.report)
    }

    fn load_target(&mut self) -> Result<(), StoreError> {
        if self.target.is_none() && self.error.is_none() {
            self.target = Some(ImportTarget::load(
                self.project_dir,
                self.schema,
                self.class,
            )?);
        }
        Ok(())
    }
}

/// Remove the optional derived SQLite cache so forgotten operations do not survive in it.
/// Runs for every build, including feature-off binaries operating on a project that has one.
fn remove_derived_sqlite_cache(project_dir: &Path) -> Result<(), RecordError> {
    let cache_path = project_dir.join(".lattice").join(super::SQLITE_INDEX_FILE);
    if let Some(problem) = link_problem(&cache_path) {
        return Err(RecordError::io(
            0,
            format!("{}: {problem}", cache_path.display()),
        ));
    }
    match std::fs::remove_file(&cache_path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(RecordError::io(
                0,
                format!("cannot remove {}: {error}", cache_path.display()),
            ));
        }
    }
    for suffix in ["-journal", "-wal", "-shm"] {
        let sidecar = project_dir
            .join(".lattice")
            .join(format!("{}{suffix}", super::SQLITE_INDEX_FILE));
        match std::fs::remove_file(&sidecar) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(RecordError::io(
                    0,
                    format!("cannot remove {}: {error}", sidecar.display()),
                ));
            }
        }
    }
    Ok(())
}

fn replace_log_bytes(project_dir: &Path, log_name: &str, bytes: &[u8]) -> Result<(), StoreError> {
    let data_dir = ensure_data_directory(project_dir)?;
    let log_path = data_dir.join(log_name);
    check_log_writable(&log_path)?;
    let mut contents = match File::open(&log_path) {
        Ok(mut file) => {
            let mut contents = Vec::new();
            file.read_to_end(&mut contents).map_err(|error| {
                StoreError::Io(RecordError::io(
                    0,
                    format!("cannot read {}: {error}", log_path.display()),
                ))
            })?;
            contents
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            return Err(StoreError::Io(RecordError::io(
                0,
                format!("cannot read {}: {error}", log_path.display()),
            )))
        }
    };
    if contents.last().is_some_and(|byte| *byte != b'\n') {
        contents.push(b'\n');
    }
    contents.extend_from_slice(bytes);
    crate::files::write_file_atomic_bytes(&log_path, &contents).map_err(|error| {
        StoreError::Io(RecordError::io(
            0,
            format!("cannot atomically write {}: {error}", log_path.display()),
        ))
    })
}

fn count_log_lines(path: &Path) -> Result<usize, StoreError> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => {
            return Err(StoreError::Io(RecordError::io(
                0,
                format!("cannot read {}: {error}", path.display()),
            )))
        }
    };
    let mut reader = std::io::BufReader::new(file);
    let mut buffer = Vec::new();
    let mut lines = 0usize;
    loop {
        buffer.clear();
        let read = reader.read_until(b'\n', &mut buffer).map_err(|error| {
            StoreError::Io(RecordError::io(
                0,
                format!("cannot count lines in {}: {error}", path.display()),
            ))
        })?;
        if read == 0 {
            break;
        }
        lines += 1;
    }
    Ok(lines)
}

fn append_log_bytes(project_dir: &Path, log_name: &str, bytes: &[u8]) -> Result<(), StoreError> {
    let data_dir = ensure_data_directory(project_dir)?;
    let log_path = data_dir.join(log_name);
    check_log_writable(&log_path)?;
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&log_path)
        .map_err(|error| {
            StoreError::Io(RecordError::io(
                0,
                format!("cannot open {}: {error}", log_path.display()),
            ))
        })?;
    let original_len = file
        .metadata()
        .map_err(|error| {
            StoreError::Io(RecordError::io(
                0,
                format!("cannot inspect {}: {error}", log_path.display()),
            ))
        })?
        .len();
    let needs_separator = if original_len == 0 {
        false
    } else {
        let mut last_byte = [0u8; 1];
        file.seek(SeekFrom::Start(original_len - 1))
            .and_then(|_| file.read_exact(&mut last_byte))
            .map_err(|error| {
                StoreError::Io(RecordError::io(
                    0,
                    format!("cannot inspect the end of {}: {error}", log_path.display()),
                ))
            })?;
        last_byte[0] != b'\n'
    };
    let mut appended = Vec::with_capacity(bytes.len() + usize::from(needs_separator));
    if needs_separator {
        appended.push(b'\n');
    }
    appended.extend_from_slice(bytes);
    file.seek(SeekFrom::End(0)).map_err(|error| {
        StoreError::Io(RecordError::io(
            0,
            format!("cannot seek to the end of {}: {error}", log_path.display()),
        ))
    })?;
    if let Err(failure) = append_with_rollback(&mut file, original_len, &appended, |file, bytes| {
        file.write_all(bytes)
    }) {
        let message = match failure.rollback {
            None => format!(
                "cannot append to {}: {}; the partial write was rolled back",
                log_path.display(),
                failure.write
            ),
            Some(rollback_error) => format!(
                "cannot append to {}: {}; rollback to {original_len} bytes also failed: {rollback_error}",
                log_path.display(),
                failure.write
            ),
        };
        return Err(StoreError::Io(RecordError::io(0, message)));
    }
    Ok(())
}

fn ensure_data_directory(project_dir: &Path) -> Result<std::path::PathBuf, StoreError> {
    let data_dir = project_dir.join("data");
    ensure_real_directory(&data_dir, true).map_err(|error| {
        StoreError::Io(RecordError::io(
            0,
            format!("cannot prepare {}: {error}", data_dir.display()),
        ))
    })?;
    Ok(data_dir)
}

fn ensure_real_directory(path: &Path, create_if_missing: bool) -> std::io::Result<()> {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if create_if_missing && error.kind() == std::io::ErrorKind::NotFound => {
            match std::fs::create_dir(path) {
                Ok(()) => std::fs::symlink_metadata(path)?,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    std::fs::symlink_metadata(path)?
                }
                Err(error) => return Err(error),
            }
        }
        Err(error) => return Err(error),
    };
    if metadata.file_type().is_symlink() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "directory is a symbolic link",
        ));
    }
    if !metadata.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "path is not a directory",
        ));
    }
    Ok(())
}

fn check_log_writable(path: &Path) -> Result<(), StoreError> {
    if let Some(problem) = link_problem(path) {
        return Err(StoreError::Io(RecordError::io(0, problem)));
    }
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.is_file() => Err(StoreError::Io(RecordError::io(
            0,
            format!("{} is not a regular file", path.display()),
        ))),
        Ok(metadata) if metadata.permissions().readonly() => Err(StoreError::Io(RecordError::io(
            0,
            format!("{} is read-only", path.display()),
        ))),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(StoreError::Io(RecordError::io(
            0,
            format!("cannot inspect {}: {error}", path.display()),
        ))),
    }
}

struct AppendFailure {
    write: std::io::Error,
    rollback: Option<std::io::Error>,
}

fn append_with_rollback(
    file: &mut File,
    original_len: u64,
    bytes: &[u8],
    write: impl FnOnce(&mut File, &[u8]) -> std::io::Result<()>,
) -> Result<(), AppendFailure> {
    if let Err(error) = write(file, bytes).and_then(|()| file.sync_data()) {
        let rollback = file.set_len(original_len).and_then(|()| file.sync_all());
        return Err(AppendFailure {
            write: error,
            rollback: rollback.err(),
        });
    }
    Ok(())
}

fn classify_log_error(mut error: RecordError) -> StoreError {
    if error.kind == RecordErrorKind::Invalid && error.line > 0 {
        error
            .message
            .push_str("; repair the indicated log line before writing");
    }
    match error.kind {
        RecordErrorKind::Invalid => StoreError::Invalid(error),
        RecordErrorKind::Io => StoreError::Io(error),
    }
}

pub(crate) fn project_lock(project_dir: &Path, exclusive: bool) -> Result<File, RecordError> {
    let lock_dir = project_dir.join(".lattice");
    std::fs::create_dir_all(project_dir).map_err(|error| {
        RecordError::io(
            0,
            format!("cannot create {}: {error}", project_dir.display()),
        )
    })?;
    ensure_real_directory(&lock_dir, true).map_err(|error| {
        RecordError::io(
            0,
            format!(
                "{} must be a real directory inside the project: {error}",
                lock_dir.display()
            ),
        )
    })?;
    let lock_path = lock_dir.join("records.lock");
    if let Some(problem) = link_problem(&lock_path) {
        return Err(RecordError::io(0, problem));
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|error| {
            RecordError::io(0, format!("cannot open {}: {error}", lock_path.display()))
        })?;
    if exclusive {
        lock.lock()
    } else {
        lock.lock_shared()
    }
    .map_err(|error| RecordError::io(0, format!("cannot lock {}: {error}", lock_path.display())))?;
    Ok(lock)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use super::*;
    use crate::records::{RecordEvent, RecordOperation};
    use serde_json::Value;

    fn project_dir() -> PathBuf {
        static NEXT_TEMP_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        loop {
            let root = std::env::temp_dir().join(format!(
                "lattice-record-store-{}-{}-{}",
                std::process::id(),
                OffsetDateTime::now_utc().unix_timestamp_nanos(),
                NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            match std::fs::create_dir(&root) {
                Ok(()) => return root,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("cannot create test project directory: {error}"),
            }
        }
    }

    fn shop_schema() -> Schema {
        let text = include_str!("../../../../examples/shop/ontology.yaml");
        let (schema, report) = crate::report::load_text(text);
        assert!(!report.has_errors(), "{}", crate::report::summary(&report));
        schema.unwrap()
    }

    fn customer(id: &str, email: &str) -> RecordEvent {
        RecordEvent {
            op: RecordOperation::Put {
                attrs: BTreeMap::from([
                    ("name".to_string(), Value::String("Ada".to_string())),
                    ("email".to_string(), Value::String(email.to_string())),
                ]),
            },
            class: "Customer".to_string(),
            id: id.to_string(),
            at: super::super::parse_timestamp("2026-11-28T09:00:00Z").unwrap(),
            source: None,
            valid_from: None,
            valid_to: None,
        }
    }

    #[test]
    fn append_validates_unique_values_and_appends_one_complete_line() {
        let root = project_dir();
        std::fs::create_dir_all(&root).unwrap();
        let schema = shop_schema();

        append_event(&root, &schema, &customer("c-1", "ada@example.org")).unwrap();
        let log = root.join("data/customer.jsonl");
        let first = std::fs::read_to_string(&log).unwrap();
        assert_eq!(first.lines().count(), 1);
        assert!(first.ends_with('\n'));

        let duplicate =
            append_event(&root, &schema, &customer("c-2", "ada@example.org")).unwrap_err();
        assert!(duplicate.to_string().contains("unique attribute 'email'"));
        assert_eq!(std::fs::read_to_string(&log).unwrap(), first);

        let no_final_newline = project_dir();
        std::fs::create_dir_all(no_final_newline.join("data")).unwrap();
        let first_customer = customer("c-1", "first@example.org").to_json_line().unwrap();
        std::fs::write(no_final_newline.join("data/customer.jsonl"), first_customer).unwrap();
        append_event(
            &no_final_newline,
            &schema,
            &customer("c-2", "second@example.org"),
        )
        .unwrap();
        let appended =
            std::fs::read_to_string(no_final_newline.join("data/customer.jsonl")).unwrap();
        assert_eq!(appended.lines().count(), 2);
        assert!(appended.ends_with('\n'));

        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(no_final_newline).unwrap();
    }

    #[test]
    fn competing_unique_writes_are_serialized_by_the_project_lock() {
        let root = project_dir();
        std::fs::create_dir_all(&root).unwrap();
        let schema = shop_schema();
        let left_root = root.clone();
        let right_root = root.clone();
        let left_schema = schema.clone();
        let right_schema = schema.clone();
        let left = std::thread::spawn(move || {
            append_event(
                &left_root,
                &left_schema,
                &customer("c-left", "same@example.org"),
            )
        });
        let right = std::thread::spawn(move || {
            append_event(
                &right_root,
                &right_schema,
                &customer("c-right", "same@example.org"),
            )
        });

        let left = left.join().unwrap();
        let right = right.join().unwrap();
        assert_ne!(left.is_ok(), right.is_ok());
        let loser = if let Err(error) = left {
            error
        } else {
            right.unwrap_err()
        };
        match loser {
            StoreError::Invalid(error) => {
                assert!(
                    error.message.contains("unique attribute 'email'"),
                    "{error}"
                );
            }
            StoreError::Io(error) => panic!("concurrent write hit an IO error: {error}"),
        }
        let log = std::fs::read_to_string(root.join("data/customer.jsonl")).unwrap();
        assert_eq!(log.lines().count(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn import_assigns_one_timestamp_after_acquiring_the_project_lock() {
        let root = project_dir();
        let held_lock = project_lock(&root, true).unwrap();
        let schema = shop_schema();
        let mut first = customer("c-import-1", "import-1@example.org");
        first.at = OffsetDateTime::UNIX_EPOCH;
        let mut second = customer("c-import-2", "import-2@example.org");
        second.at = OffsetDateTime::UNIX_EPOCH + time::Duration::seconds(1);
        let rows = vec![
            ImportRow {
                number: 1,
                result: Ok(vec![first]),
            },
            ImportRow {
                number: 2,
                result: Ok(vec![second]),
            },
        ];
        let worker_root = root.clone();
        let worker_schema = schema.clone();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            let class = crate::query::class(&worker_schema, "Customer").unwrap();
            let mut writer =
                ImportWriter::new(&worker_root, &worker_schema, &class, ImportMode::Fail);
            rows.into_iter().for_each(|row| writer.push(row));
            writer.publish()
        });
        started_rx.recv().unwrap();
        let unlocked_at = OffsetDateTime::now_utc();
        drop(held_lock);
        let report = worker.join().unwrap().unwrap();
        assert_eq!(report.imported_rows, 2);

        let log = std::fs::read_to_string(root.join("data/customer.jsonl")).unwrap();
        let events = log
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>();
        let timestamps = events
            .iter()
            .map(|event| event["at"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(timestamps.len(), 2);
        assert_eq!(timestamps[0], timestamps[1]);
        let written_at = super::super::parse_timestamp(timestamps[0]).unwrap();
        assert!(written_at >= unlocked_at, "{written_at} < {unlocked_at}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_malformed_tail_is_reported_with_repair_guidance_without_appending() {
        let root = project_dir();
        std::fs::create_dir_all(root.join("data")).unwrap();
        let log_path = root.join("data/customer.jsonl");
        let original = b"{not json}\n";
        std::fs::write(&log_path, original).unwrap();

        let error =
            append_event(&root, &shop_schema(), &customer("c-1", "ada@example.org")).unwrap_err();
        assert!(error.to_string().contains("line 1"));
        assert!(error.to_string().contains("repair the indicated log line"));
        assert_eq!(std::fs::read(&log_path).unwrap(), original);

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn partial_write_failure_restores_the_original_log_bytes() {
        let root = project_dir();
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("records.jsonl");
        let original = b"existing line\n";
        std::fs::write(&path, original).unwrap();
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        let original_len = file.metadata().unwrap().len();
        file.seek(SeekFrom::End(0)).unwrap();

        let failure = append_with_rollback(
            &mut file,
            original_len,
            b"partial new line",
            |file, bytes| {
                file.write_all(&bytes[..7])?;
                Err(std::io::Error::other("injected write failure"))
            },
        )
        .unwrap_err();

        assert_eq!(failure.write.to_string(), "injected write failure");
        assert!(failure.rollback.is_none());
        assert_eq!(std::fs::read(&path).unwrap(), original);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn structured_io_log_errors_stay_io_and_do_not_get_repair_guidance() {
        let error = RecordError::io(4, "cannot read log: injected error");
        match classify_log_error(error) {
            StoreError::Io(error) => {
                assert_eq!(error.kind, RecordErrorKind::Io);
                assert!(!error.message.contains("repair the indicated log line"));
            }
            StoreError::Invalid(error) => panic!("I/O error was misclassified: {error}"),
        }
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn project_lock_refuses_hard_links_as_io_failures() {
        let root = project_dir();
        std::fs::create_dir_all(root.join(".lattice")).unwrap();
        let lock_path = root.join(".lattice/records.lock");
        std::fs::write(&lock_path, "").unwrap();
        std::fs::hard_link(&lock_path, root.join(".lattice/records-copy.lock")).unwrap();

        let error = project_lock(&root, false).unwrap_err();
        assert_eq!(error.kind, RecordErrorKind::Io);
        assert!(error.message.contains("hard link"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
