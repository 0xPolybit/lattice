//! Optional derived SQLite query accelerator (feature `sqlite`, ADR-021).
//!
//! JSONL logs remain authoritative. The SQLite file under `.lattice/` is a deletable
//! current-state lookup cache keyed by the schema/log fingerprint, a format magic and version,
//! and a BLAKE3 body checksum over its derived rows.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::index::{
    build_index, project_fingerprint, replay_record_at_offsets, IndexBody, RecordIndex,
    NO_OFFSET_NODE,
};
use super::{load_project_records, Record, RecordError};
use crate::files::link_problem;
use crate::schema::Schema;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};

const SQLITE_MAGIC: &[u8; 8] = b"LATQSQL1";
const SQLITE_VERSION: u32 = 1;
const BODY_DOMAIN: &[u8] = b"lattice-sqlite-record-index-body-v1";
const CACHE_FILE: &str = super::SQLITE_INDEX_FILE;
const SIDECARS: [&str; 3] = ["-journal", "-wal", "-shm"];
static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

/// A validated SQLite-derived index. Its connection is opened read-only after validation.
pub(super) struct SqliteIndex {
    connection: Connection,
    classes: Vec<String>,
    indexed_attributes: BTreeSet<(u32, u32)>,
    class_indices: BTreeMap<String, u32>,
    attribute_indices: BTreeMap<String, u32>,
    record_count: usize,
}

struct TempCleanup {
    path: PathBuf,
    armed: bool,
}

impl Drop for TempCleanup {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let _ = fs::remove_file(&self.path);
        if let Some(path) = self.path.to_str() {
            for suffix in SIDECARS {
                let _ = fs::remove_file(format!("{path}{suffix}"));
            }
        }
    }
}

impl SqliteIndex {
    /// Load a matching cache or rebuild it from JSONL under the project lock.
    ///
    /// `Ok(None)` means the cache could not be read, verified, or written and the caller should
    /// use the existing JSONL/rebuildable-index path. Link refusal and project-lock/fingerprint
    /// errors remain errors.
    pub(super) fn load_or_build(
        project_dir: &Path,
        schema: &Schema,
    ) -> Result<Option<(SqliteIndex, File)>, RecordError> {
        let cache_path = project_dir.join(".lattice").join(CACHE_FILE);
        let read_lock = super::store::project_lock(project_dir, false)?;
        let fingerprint = project_fingerprint(project_dir, schema)?;
        if let Some(index) = read_cached_index(&cache_path, fingerprint)? {
            return Ok(Some((index, read_lock)));
        }
        drop(read_lock);

        let write_lock = super::store::project_lock(project_dir, true)?;
        let fingerprint = project_fingerprint(project_dir, schema)?;
        if let Some(index) = read_cached_index(&cache_path, fingerprint)? {
            return Ok(Some((index, write_lock)));
        }

        let snapshot = load_project_records(project_dir, schema, None)?;
        let built = build_index(project_dir, schema, snapshot, fingerprint)?;
        let body_hash = hash_index_body(&built.body)?;
        if !write_cache(project_dir, &cache_path, &built, fingerprint, body_hash)? {
            return Ok(None);
        }
        if let Some(index) = read_cached_index(&cache_path, fingerprint)? {
            return Ok(Some((index, write_lock)));
        }
        Ok(None)
    }

    pub(super) fn classes(&self) -> &[String] {
        &self.classes
    }

    pub(super) fn record_count(&self) -> usize {
        self.record_count
    }

    pub(super) fn class_index(&self, class: &str) -> Option<u32> {
        self.class_indices.get(class).copied()
    }

    pub(super) fn attribute_index(&self, attribute: &str) -> Option<u32> {
        self.attribute_indices.get(attribute).copied()
    }

    pub(super) fn has_attribute_index(&self, class: u32, attribute: u32) -> bool {
        self.indexed_attributes.contains(&(class, attribute))
    }

    pub(super) fn posting(
        &self,
        class: u32,
        attribute: u32,
        value: &str,
    ) -> Result<Option<Vec<u32>>, RecordError> {
        let mut statement = self
            .connection
            .prepare_cached(
                "SELECT postings FROM postings
                 WHERE class_idx = ?1 AND attr_idx = ?2 AND value = ?3",
            )
            .map_err(sqlite_query_error)?;
        let postings: Option<Vec<u8>> = statement
            .query_row(
                params![i64::from(class), i64::from(attribute), value],
                |row| row.get(0),
            )
            .optional()
            .map_err(sqlite_query_error)?;
        let Some(postings) = postings else {
            return Ok(None);
        };
        decode_postings(&postings).map(Some)
    }

    pub(super) fn find_record(&self, class: u32, id: &str) -> Result<Option<u32>, RecordError> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT idx FROM records WHERE class_idx = ?1 AND id = ?2")
            .map_err(sqlite_query_error)?;
        let record: Option<i64> = statement
            .query_row(params![i64::from(class), id], |row| row.get(0))
            .optional()
            .map_err(sqlite_query_error)?;
        match record {
            Some(value) => u32::try_from(value)
                .map(Some)
                .map_err(|_| RecordError::at(0, "SQLite query index has an invalid record index")),
            None => Ok(None),
        }
    }

    pub(super) fn sort_candidates(
        &self,
        candidates: &mut [u32],
        class_order: &BTreeMap<&str, usize>,
    ) -> Result<(), RecordError> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT class_idx, id FROM records WHERE idx = ?1")
            .map_err(sqlite_query_error)?;
        let mut keyed = Vec::with_capacity(candidates.len());
        for candidate in candidates.iter().copied() {
            let row: Option<(i64, String)> = statement
                .query_row(params![i64::from(candidate)], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })
                .optional()
                .map_err(sqlite_query_error)?;
            let (class_idx, id) =
                row.ok_or_else(|| RecordError::at(0, "query index points to a missing record"))?;
            let position = usize::try_from(class_idx)
                .ok()
                .and_then(|index| self.classes.get(index))
                .and_then(|class| class_order.get(class.as_str()).copied());
            keyed.push((candidate, position, id));
        }
        keyed.sort_unstable_by(|left, right| {
            left.1.cmp(&right.1).then_with(|| left.2.cmp(&right.2))
        });
        for (slot, item) in candidates.iter_mut().zip(keyed) {
            *slot = item.0;
        }
        Ok(())
    }

    pub(super) fn load_record(
        &self,
        project_dir: &Path,
        schema: &Schema,
        record_index: u32,
        readers: &mut BTreeMap<u32, BufReader<File>>,
    ) -> Result<Record, RecordError> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT class_idx, id, offsets FROM records WHERE idx = ?1")
            .map_err(sqlite_query_error)?;
        let row: Option<(i64, String, Vec<u8>)> = statement
            .query_row(params![i64::from(record_index)], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .optional()
            .map_err(sqlite_query_error)?;
        let (class_idx, id, offsets) =
            row.ok_or_else(|| RecordError::at(0, "query index points to a missing record"))?;
        let class_idx = u32::try_from(class_idx)
            .map_err(|_| RecordError::at(0, "SQLite query index has an invalid class index"))?;
        let class = self
            .classes
            .get(class_idx as usize)
            .ok_or_else(|| RecordError::at(0, "query index has an unknown class"))?;
        let offsets = decode_offsets(&offsets).ok_or_else(|| {
            RecordError::at(0, "SQLite query index points to a missing log offset")
        })?;
        replay_record_at_offsets(
            project_dir,
            schema,
            class_idx,
            class,
            &id,
            &offsets,
            readers,
        )
    }
}

fn sqlite_query_error(error: rusqlite::Error) -> RecordError {
    RecordError::at(0, format!("cannot read SQLite query index: {error}"))
}

/// Opens the cache unless the file is a link. SQLite would also refuse a path that goes through a linked
/// folder, as every temporary folder on macOS does, so the folder is resolved first.
fn open_unlinked(path: &Path, flags: OpenFlags) -> Result<Connection, rusqlite::Error> {
    let resolved = match (path.parent(), path.file_name()) {
        (Some(folder), Some(name)) if cfg!(unix) => fs::canonicalize(folder)
            .map(|folder| folder.join(name))
            .ok(),
        _ => None,
    };
    Connection::open_with_flags(
        resolved.as_deref().unwrap_or(path),
        flags | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
}

fn configure_pragmas(connection: &Connection) -> Result<(), rusqlite::Error> {
    connection.execute_batch(
        "PRAGMA trusted_schema = OFF;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -4000;
         PRAGMA mmap_size = 0;",
    )
}

fn read_cached_index(
    path: &Path,
    fingerprint: [u8; 32],
) -> Result<Option<SqliteIndex>, RecordError> {
    if let Some(problem) = link_problem(path) {
        return Err(RecordError::io(0, format!("{}: {problem}", path.display())));
    }
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Ok(None),
    };
    if !metadata.is_file() {
        return Ok(None);
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_PRIVATE_CACHE;
    let connection = match open_unlinked(path, flags) {
        Ok(connection) => connection,
        Err(_) => return Ok(None),
    };
    let _ = connection.busy_timeout(Duration::ZERO);
    if configure_pragmas(&connection).is_err()
        || connection.execute_batch("PRAGMA query_only = ON").is_err()
    {
        return Ok(None);
    }
    Ok(validate_and_load(connection, fingerprint).unwrap_or(None))
}

fn validate_and_load(
    connection: Connection,
    fingerprint: [u8; 32],
) -> Result<Option<SqliteIndex>, rusqlite::Error> {
    let mut meta = BTreeMap::<String, Vec<u8>>::new();
    {
        let mut statement = connection.prepare("SELECT key, value FROM meta")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })?;
        for row in rows {
            let (key, value) = row?;
            meta.insert(key, value);
        }
    }
    if meta.get("magic").map(Vec::as_slice) != Some(SQLITE_MAGIC.as_slice())
        || meta.get("version").map(Vec::as_slice) != Some(SQLITE_VERSION.to_le_bytes().as_slice())
        || meta.get("fingerprint").map(Vec::as_slice) != Some(fingerprint.as_slice())
    {
        return Ok(None);
    }
    let Some(expected_checksum) = meta.get("body_checksum").filter(|bytes| bytes.len() == 32)
    else {
        return Ok(None);
    };
    let Some(expected_record_count) = meta
        .get("record_count")
        .and_then(|bytes| <[u8; 8]>::try_from(bytes.as_slice()).ok())
        .map(u64::from_le_bytes)
    else {
        return Ok(None);
    };

    let mut hasher = blake3::Hasher::new();
    hash_piece(&mut hasher, BODY_DOMAIN);

    let mut classes = Vec::new();
    {
        let mut statement = connection.prepare("SELECT idx, name FROM classes ORDER BY idx")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (idx, name) = row?;
            if idx != classes.len() as i64
                || classes.last().is_some_and(|previous| previous >= &name)
            {
                return Ok(None);
            }
            hash_u64(&mut hasher, idx as u64);
            hash_piece(&mut hasher, name.as_bytes());
            classes.push(name);
        }
    }
    let class_count = classes.len();
    let class_indices = classes
        .iter()
        .enumerate()
        .map(|(index, class)| (class.clone(), index as u32))
        .collect::<BTreeMap<_, _>>();

    let mut attributes = Vec::new();
    {
        let mut statement = connection.prepare("SELECT idx, name FROM attributes ORDER BY idx")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (idx, name) = row?;
            if idx != attributes.len() as i64
                || attributes.last().is_some_and(|previous| previous >= &name)
            {
                return Ok(None);
            }
            hash_u64(&mut hasher, idx as u64);
            hash_piece(&mut hasher, name.as_bytes());
            attributes.push(name);
        }
    }
    let attribute_count = attributes.len();
    let attribute_indices = attributes
        .iter()
        .enumerate()
        .map(|(index, attribute)| (attribute.clone(), index as u32))
        .collect::<BTreeMap<_, _>>();

    let mut indexed_attributes = BTreeSet::new();
    {
        let mut statement = connection.prepare(
            "SELECT class_idx, attr_idx FROM indexed_attributes
             ORDER BY class_idx, attr_idx",
        )?;
        let rows =
            statement.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?;
        for row in rows {
            let (class_idx, attr_idx) = row?;
            let class_idx = u32::try_from(class_idx).ok();
            let attr_idx = u32::try_from(attr_idx).ok();
            let (Some(class_idx), Some(attr_idx)) = (class_idx, attr_idx) else {
                return Ok(None);
            };
            if class_idx as usize >= class_count
                || attr_idx as usize >= attribute_count
                || !indexed_attributes.insert((class_idx, attr_idx))
            {
                return Ok(None);
            }
            hash_u64(&mut hasher, u64::from(class_idx));
            hash_u64(&mut hasher, u64::from(attr_idx));
        }
    }

    let mut record_count = 0usize;
    {
        let mut statement =
            connection.prepare("SELECT idx, class_idx, id, offsets FROM records ORDER BY idx")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Vec<u8>>(3)?,
            ))
        })?;
        for row in rows {
            let (idx, class_idx, id, offsets) = row?;
            if idx != record_count as i64
                || class_idx < 0
                || class_idx as usize >= class_count
                || offsets.is_empty()
                || !offsets.len().is_multiple_of(8)
            {
                return Ok(None);
            }
            let offsets = decode_offsets(&offsets).unwrap_or_default();
            hash_u64(&mut hasher, idx as u64);
            hash_u64(&mut hasher, class_idx as u64);
            hash_piece(&mut hasher, id.as_bytes());
            hash_u64(&mut hasher, offsets.len() as u64);
            for offset in offsets {
                hash_u64(&mut hasher, offset);
            }
            record_count += 1;
        }
    }
    if record_count as u64 != expected_record_count {
        return Ok(None);
    }

    {
        let mut statement = connection.prepare(
            "SELECT class_idx, attr_idx, value, postings FROM postings
             ORDER BY class_idx, attr_idx, value",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Vec<u8>>(3)?,
            ))
        })?;
        for row in rows {
            let (class_idx, attr_idx, value, postings) = row?;
            if class_idx < 0
                || class_idx as usize >= class_count
                || attr_idx < 0
                || attr_idx as usize >= attribute_count
                || postings.is_empty()
                || !postings.len().is_multiple_of(4)
            {
                return Ok(None);
            }
            let postings = postings
                .chunks_exact(4)
                .map(|chunk| u32::from_le_bytes(chunk.try_into().expect("chunk is four bytes")))
                .collect::<Vec<_>>();
            if postings
                .iter()
                .any(|record| *record as usize >= record_count)
                || !postings.windows(2).all(|pair| pair[0] < pair[1])
            {
                return Ok(None);
            }
            hash_u64(&mut hasher, class_idx as u64);
            hash_u64(&mut hasher, attr_idx as u64);
            hash_piece(&mut hasher, value.as_bytes());
            hash_u64(&mut hasher, postings.len() as u64);
            for posting in postings {
                hasher.update(&posting.to_le_bytes());
            }
        }
    }

    if hasher.finalize().as_bytes() != expected_checksum.as_slice() {
        return Ok(None);
    }
    Ok(Some(SqliteIndex {
        connection,
        classes,
        indexed_attributes,
        class_indices,
        attribute_indices,
        record_count,
    }))
}

fn hash_piece(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn hash_u64(hasher: &mut blake3::Hasher, value: u64) {
    hasher.update(&value.to_le_bytes());
}

fn collect_offsets(body: &IndexBody, head: u32) -> Result<Vec<u64>, RecordError> {
    let mut offsets = Vec::new();
    let mut node = head;
    while node != NO_OFFSET_NODE {
        if offsets.len() > body.offsets.len() {
            return Err(RecordError::at(
                0,
                "query index has a cyclic log offset chain",
            ));
        }
        let item = body
            .offsets
            .get(node as usize)
            .ok_or_else(|| RecordError::at(0, "query index points to a missing log offset"))?;
        offsets.push(item.0);
        node = item.1;
    }
    Ok(offsets)
}

fn hash_index_body(body: &IndexBody) -> Result<[u8; 32], RecordError> {
    let mut hasher = blake3::Hasher::new();
    hash_piece(&mut hasher, BODY_DOMAIN);
    for (index, class) in body.classes.iter().enumerate() {
        hash_u64(&mut hasher, index as u64);
        hash_piece(&mut hasher, class.as_bytes());
    }
    for (index, attribute) in body.attributes.iter().enumerate() {
        hash_u64(&mut hasher, index as u64);
        hash_piece(&mut hasher, attribute.as_bytes());
    }
    for (class, attribute) in &body.indexed_attributes {
        hash_u64(&mut hasher, u64::from(*class));
        hash_u64(&mut hasher, u64::from(*attribute));
    }
    for (index, record) in body.records.iter().enumerate() {
        hash_u64(&mut hasher, index as u64);
        hash_u64(&mut hasher, u64::from(record.0));
        hash_piece(&mut hasher, record.1.as_bytes());
        let offsets = collect_offsets(body, record.2)?;
        hash_u64(&mut hasher, offsets.len() as u64);
        for offset in offsets {
            hash_u64(&mut hasher, offset);
        }
    }
    for entry in &body.values {
        hash_u64(&mut hasher, u64::from(entry.0));
        hash_u64(&mut hasher, u64::from(entry.1));
        hash_piece(&mut hasher, entry.2.as_bytes());
        hash_u64(&mut hasher, entry.3.len() as u64);
        for posting in &entry.3 {
            hasher.update(&posting.to_le_bytes());
        }
    }
    Ok(*hasher.finalize().as_bytes())
}

fn encode_offsets(offsets: &[u64]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(offsets.len() * 8);
    for offset in offsets {
        bytes.extend_from_slice(&offset.to_le_bytes());
    }
    bytes
}

fn decode_offsets(bytes: &[u8]) -> Option<Vec<u64>> {
    if !bytes.len().is_multiple_of(8) {
        return None;
    }
    Some(
        bytes
            .chunks_exact(8)
            .map(|chunk| u64::from_le_bytes(chunk.try_into().expect("chunk is eight bytes")))
            .collect(),
    )
}

fn encode_postings(postings: &[u32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(postings.len() * 4);
    for posting in postings {
        bytes.extend_from_slice(&posting.to_le_bytes());
    }
    bytes
}

fn decode_postings(bytes: &[u8]) -> Result<Vec<u32>, RecordError> {
    if !bytes.len().is_multiple_of(4) {
        return Err(RecordError::at(
            0,
            "SQLite query index has an invalid posting list",
        ));
    }
    Ok(bytes
        .chunks_exact(4)
        .map(|chunk| u32::from_le_bytes(chunk.try_into().expect("chunk is four bytes")))
        .collect())
}

fn write_cache(
    project_dir: &Path,
    cache_path: &Path,
    built: &RecordIndex,
    fingerprint: [u8; 32],
    body_hash: [u8; 32],
) -> Result<bool, RecordError> {
    if let Some(problem) = link_problem(cache_path) {
        return Err(RecordError::io(
            0,
            format!("{}: {problem}", cache_path.display()),
        ));
    }
    match fs::symlink_metadata(cache_path) {
        Ok(metadata) if !metadata.is_file() || metadata.permissions().readonly() => {
            return Ok(false);
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Ok(false),
    }

    let lattice_dir = project_dir.join(".lattice");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let sequence = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
    let temp_path = lattice_dir.join(format!(
        ".records-index-{}-{nanos}-{sequence}.tmp.sqlite3",
        std::process::id()
    ));
    let file = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp_path)
    {
        Ok(file) => file,
        Err(_) => return Ok(false),
    };
    drop(file);
    let mut cleanup = TempCleanup {
        path: temp_path.clone(),
        armed: true,
    };

    let built_ok = build_database(&temp_path, &built.body, fingerprint, body_hash);
    let synced = built_ok
        && OpenOptions::new()
            .read(true)
            .write(true)
            .open(&temp_path)
            .and_then(|file| file.sync_all())
            .is_ok();
    if !synced {
        return Ok(false);
    }

    if let Some(problem) = link_problem(cache_path) {
        return Err(RecordError::io(
            0,
            format!("{}: {problem}", cache_path.display()),
        ));
    }
    match fs::symlink_metadata(cache_path) {
        Ok(metadata) if !metadata.is_file() || metadata.permissions().readonly() => {
            return Ok(false);
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Ok(false),
    }
    if fs::rename(&temp_path, cache_path).is_err() {
        return Ok(false);
    }
    cleanup.armed = false;
    if let Some(path) = cache_path.to_str() {
        for suffix in SIDECARS {
            let _ = fs::remove_file(format!("{path}{suffix}"));
        }
    }
    #[cfg(unix)]
    if let Ok(directory) = File::open(&lattice_dir) {
        let _ = directory.sync_all();
    }
    Ok(true)
}

fn build_database(
    path: &Path,
    body: &IndexBody,
    fingerprint: [u8; 32],
    body_hash: [u8; 32],
) -> bool {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_PRIVATE_CACHE;
    let mut connection = match open_unlinked(path, flags) {
        Ok(connection) => connection,
        Err(_) => return false,
    };
    let _ = connection.busy_timeout(Duration::from_millis(0));
    if configure_pragmas(&connection).is_err() {
        return false;
    }
    let journal_mode: Result<String, _> =
        connection.query_row("PRAGMA journal_mode = DELETE", [], |row| row.get(0));
    if !journal_mode.is_ok_and(|mode| mode.eq_ignore_ascii_case("delete")) {
        return false;
    }
    if connection
        .execute_batch("PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = OFF;")
        .is_err()
    {
        return false;
    }
    if connection
        .execute_batch(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value BLOB NOT NULL);
             CREATE TABLE classes (idx INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);
             CREATE TABLE attributes (idx INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);
             CREATE TABLE indexed_attributes (
                 class_idx INTEGER NOT NULL,
                 attr_idx INTEGER NOT NULL,
                 PRIMARY KEY (class_idx, attr_idx)
             ) WITHOUT ROWID;
             CREATE TABLE records (
                 idx INTEGER PRIMARY KEY,
                 class_idx INTEGER NOT NULL,
                 id TEXT NOT NULL,
                 offsets BLOB NOT NULL,
                 UNIQUE (class_idx, id)
             );
             CREATE TABLE postings (
                 class_idx INTEGER NOT NULL,
                 attr_idx INTEGER NOT NULL,
                 value TEXT NOT NULL,
                 postings BLOB NOT NULL,
                 PRIMARY KEY (class_idx, attr_idx, value)
             ) WITHOUT ROWID;",
        )
        .is_err()
    {
        return false;
    }
    let result = (|| -> Result<(), rusqlite::Error> {
        let transaction = connection.transaction()?;
        {
            let mut statement =
                transaction.prepare("INSERT INTO meta (key, value) VALUES (?1, ?2)")?;
            statement.execute(params!["magic", SQLITE_MAGIC.as_slice()])?;
            statement.execute(params!["version", SQLITE_VERSION.to_le_bytes().as_slice()])?;
            statement.execute(params!["fingerprint", fingerprint.as_slice()])?;
            statement.execute(params!["body_checksum", body_hash.as_slice()])?;
            statement.execute(params![
                "record_count",
                (body.records.len() as u64).to_le_bytes().as_slice()
            ])?;
        }
        {
            let mut statement =
                transaction.prepare("INSERT INTO classes (idx, name) VALUES (?1, ?2)")?;
            for (index, class) in body.classes.iter().enumerate() {
                statement.execute(params![index as i64, class])?;
            }
        }
        {
            let mut statement =
                transaction.prepare("INSERT INTO attributes (idx, name) VALUES (?1, ?2)")?;
            for (index, attribute) in body.attributes.iter().enumerate() {
                statement.execute(params![index as i64, attribute])?;
            }
        }
        {
            let mut statement = transaction
                .prepare("INSERT INTO indexed_attributes (class_idx, attr_idx) VALUES (?1, ?2)")?;
            for (class, attribute) in &body.indexed_attributes {
                statement.execute(params![i64::from(*class), i64::from(*attribute)])?;
            }
        }
        {
            let mut statement = transaction.prepare(
                "INSERT INTO records (idx, class_idx, id, offsets) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (index, record) in body.records.iter().enumerate() {
                let Some(offsets) = collect_offsets(body, record.2).ok() else {
                    return Err(rusqlite::Error::InvalidQuery);
                };
                let offsets = encode_offsets(&offsets);
                statement.execute(params![
                    index as i64,
                    i64::from(record.0),
                    record.1,
                    offsets
                ])?;
            }
        }
        {
            let mut statement = transaction.prepare(
                "INSERT INTO postings (class_idx, attr_idx, value, postings)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for entry in &body.values {
                let postings = encode_postings(&entry.3);
                statement.execute(params![
                    i64::from(entry.0),
                    i64::from(entry.1),
                    entry.2,
                    postings
                ])?;
            }
        }
        transaction.commit()
    })();
    if let Err(error) = &result {
        eprintln!("DEBUG transaction error: {error}");
    }
    result.is_ok()
}

#[cfg(test)]
#[path = "sqlite_index_tests.rs"]
mod tests;
