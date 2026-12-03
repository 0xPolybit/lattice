//! Locked, append-only writes to a project's per-class JSONL logs.

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use time::OffsetDateTime;

use super::{
    class_log_names, load_project_records, RecordError, RecordErrorKind, RecordEvent, Replay,
    MAX_RECORD_LINE_BYTES,
};
use crate::files::link_problem;
use crate::schema::Schema;

#[derive(Debug)]
pub enum StoreError {
    /// The event or existing log violates the record contract.
    Invalid(RecordError),
    /// The project lock or filesystem operation failed.
    Io(RecordError),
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
) -> Result<std::collections::BTreeMap<String, Replay>, RecordError> {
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

    let data_dir = project_dir.join("data");
    std::fs::create_dir_all(&data_dir).map_err(|error| {
        StoreError::Io(RecordError::io(
            0,
            format!("cannot create {}: {error}", data_dir.display()),
        ))
    })?;
    let log_path = data_dir.join(log_name);
    if let Some(problem) = link_problem(&log_path) {
        return Err(StoreError::Io(RecordError::io(0, problem)));
    }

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
    let mut bytes = Vec::with_capacity(line.len() + usize::from(needs_separator) + 1);
    if needs_separator {
        bytes.push(b'\n');
    }
    bytes.extend_from_slice(line.as_bytes());
    bytes.push(b'\n');
    file.seek(SeekFrom::End(0)).map_err(|error| {
        StoreError::Io(RecordError::io(
            0,
            format!("cannot seek to the end of {}: {error}", log_path.display()),
        ))
    })?;
    if let Err(failure) = append_with_rollback(&mut file, original_len, &bytes, |file, bytes| {
        file.write_all(bytes)
    }) {
        let message = match failure.rollback {
            None => format!("cannot append to {}: {}; the partial write was rolled back", log_path.display(), failure.write),
            Some(rollback_error) => format!(
                "cannot append to {}: {}; rollback to {original_len} bytes also failed: {rollback_error}",
                log_path.display(), failure.write
            ),
        };
        return Err(StoreError::Io(RecordError::io(0, message)));
    }
    Ok(())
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

fn project_lock(project_dir: &Path, exclusive: bool) -> Result<File, RecordError> {
    let lock_dir = project_dir.join(".lattice");
    std::fs::create_dir_all(&lock_dir).map_err(|error| {
        RecordError::io(0, format!("cannot create {}: {error}", lock_dir.display()))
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
            .is_ok()
        });
        let right = std::thread::spawn(move || {
            append_event(
                &right_root,
                &right_schema,
                &customer("c-right", "same@example.org"),
            )
            .is_ok()
        });

        assert_ne!(left.join().unwrap(), right.join().unwrap());
        let log = std::fs::read_to_string(root.join("data/customer.jsonl")).unwrap();
        assert_eq!(log.lines().count(), 1);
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
