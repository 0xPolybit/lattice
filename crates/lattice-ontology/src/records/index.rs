//! Rebuildable equality index for current-state queries.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    class_log_name, class_log_names, load_project_records, parse_timestamp, replay, Record,
    RecordError, Replay,
};
use crate::files::{link_problem, write_file_atomic_bytes};
use crate::query as schema_query;
use crate::schema::{self, Schema};

const INDEX_MAGIC: &[u8; 8] = b"LATQIDX1";
pub(super) const NO_OFFSET_NODE: u32 = u32::MAX;

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct IndexBody {
    pub(super) classes: Vec<String>,
    pub(super) attributes: Vec<String>,
    pub(super) records: Vec<IndexRecord>,
    pub(super) offsets: Vec<OffsetNode>,
    pub(super) indexed_attributes: Vec<(u32, u32)>,
    pub(super) values: Vec<ValuePosting>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct IndexRecord(pub(super) u32, pub(super) String, pub(super) u32);

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct OffsetNode(pub(super) u64, pub(super) u32);

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct ValuePosting(
    pub(super) u32,
    pub(super) u32,
    pub(super) String,
    pub(super) Vec<u32>,
);

/// A current-state lookup built from the JSONL logs and invalidated by their content hash.
pub(crate) struct RecordIndex {
    pub(super) fingerprint: [u8; 32],
    pub(super) body: IndexBody,
}

impl RecordIndex {
    /// Read the cached index when it already exists and matches the current project; never builds one.
    pub(super) fn load_if_current(
        project_dir: &Path,
        schema: &Schema,
    ) -> Result<Option<(RecordIndex, File)>, RecordError> {
        let cache_path = project_dir.join(".lattice").join("records-index.bin");
        let read_lock = super::store::project_lock(project_dir, false)?;
        let fingerprint = project_fingerprint(project_dir, schema)?;
        let loaded = read_cached_index(&cache_path, fingerprint)
            .ok()
            .flatten()
            .map(|index| (index, read_lock));
        Ok(loaded)
    }

    pub(super) fn load_or_build(
        project_dir: &Path,
        schema: &Schema,
    ) -> Result<(RecordIndex, File), RecordError> {
        let cache_path = project_dir.join(".lattice").join("records-index.bin");
        let read_lock = super::store::project_lock(project_dir, false)?;
        let fingerprint = project_fingerprint(project_dir, schema)?;
        if let Some(index) = read_cached_index(&cache_path, fingerprint)? {
            return Ok((index, read_lock));
        }
        drop(read_lock);

        let _write_lock = super::store::project_lock(project_dir, true)?;
        let fingerprint = project_fingerprint(project_dir, schema)?;
        if let Some(index) = read_cached_index(&cache_path, fingerprint)? {
            return Ok((index, _write_lock));
        }

        let snapshot = load_project_records(project_dir, schema, None)?;
        let index = build_index(project_dir, schema, snapshot, fingerprint)?;
        let bytes = serialize_index(&index)?;
        write_file_atomic_bytes(&cache_path, &bytes).map_err(|error| {
            RecordError::io(
                0,
                format!("cannot write query index {}: {error}", cache_path.display()),
            )
        })?;
        Ok((index, _write_lock))
    }

    pub(super) fn classes(&self) -> &[String] {
        &self.body.classes
    }

    pub(super) fn record_count(&self) -> usize {
        self.body.records.len()
    }

    pub(super) fn class_index(&self, class: &str) -> Option<u32> {
        self.body
            .classes
            .binary_search_by(|candidate| candidate.as_str().cmp(class))
            .ok()
            .and_then(|index| u32::try_from(index).ok())
    }

    pub(super) fn attribute_index(&self, attribute: &str) -> Option<u32> {
        self.body
            .attributes
            .binary_search_by(|candidate| candidate.as_str().cmp(attribute))
            .ok()
            .and_then(|index| u32::try_from(index).ok())
    }

    pub(super) fn has_attribute_index(&self, class: u32, attribute: u32) -> bool {
        self.body
            .indexed_attributes
            .binary_search(&(class, attribute))
            .is_ok()
    }

    pub(super) fn posting(&self, class: u32, attribute: u32, value: &str) -> Option<&[u32]> {
        self.body
            .values
            .binary_search_by(|entry| {
                (entry.0, entry.1, entry.2.as_str()).cmp(&(class, attribute, value))
            })
            .ok()
            .map(|index| self.body.values[index].3.as_slice())
    }

    pub(super) fn find_record(&self, class: u32, id: &str) -> Option<u32> {
        self.body
            .records
            .binary_search_by(|record| (record.0, record.1.as_str()).cmp(&(class, id)))
            .ok()
            .and_then(|index| u32::try_from(index).ok())
    }

    pub(super) fn record_class(&self, record: u32) -> Option<&str> {
        self.body
            .records
            .get(record as usize)
            .and_then(|entry| self.body.classes.get(entry.0 as usize))
            .map(String::as_str)
    }

    pub(super) fn record_id(&self, record: u32) -> Option<&str> {
        self.body
            .records
            .get(record as usize)
            .map(|entry| entry.1.as_str())
    }

    pub(super) fn load_record(
        &self,
        project_dir: &Path,
        schema: &Schema,
        record_index: u32,
        readers: &mut BTreeMap<u32, BufReader<File>>,
    ) -> Result<Record, RecordError> {
        let entry = self
            .body
            .records
            .get(record_index as usize)
            .ok_or_else(|| RecordError::at(0, "query index points to a missing record"))?;
        let class = self
            .body
            .classes
            .get(entry.0 as usize)
            .ok_or_else(|| RecordError::at(0, "query index has an unknown class"))?;
        let mut offsets = Vec::new();
        let mut node = entry.2;
        while node != NO_OFFSET_NODE {
            let item =
                self.body.offsets.get(node as usize).ok_or_else(|| {
                    RecordError::at(0, "query index points to a missing log offset")
                })?;
            offsets.push(item.0);
            node = item.1;
        }
        replay_record_at_offsets(
            project_dir,
            schema,
            entry.0,
            class,
            &entry.1,
            &offsets,
            readers,
        )
    }
}

pub(super) fn replay_record_at_offsets(
    project_dir: &Path,
    schema: &Schema,
    class_index: u32,
    class: &str,
    id: &str,
    offsets: &[u64],
    readers: &mut BTreeMap<u32, BufReader<File>>,
) -> Result<Record, RecordError> {
    let log_name = class_log_name(class)?;
    if let std::collections::btree_map::Entry::Vacant(reader) = readers.entry(class_index) {
        let path = project_dir.join("data").join(&log_name);
        let file = File::open(&path).map_err(|error| {
            RecordError::io(0, format!("cannot read {}: {error}", path.display()))
        })?;
        reader.insert(BufReader::new(file));
    }
    let reader = readers
        .get_mut(&class_index)
        .expect("a reader was inserted for this class");
    let mut events = Vec::new();
    for offset in offsets {
        reader
            .seek(SeekFrom::Start(*offset))
            .map_err(|error| RecordError::io(0, format!("cannot seek in {log_name}: {error}")))?;
        let mut line = Vec::new();
        if reader
            .read_until(b'\n', &mut line)
            .map_err(|error| RecordError::io(0, format!("cannot read {log_name}: {error}")))?
            == 0
        {
            return Err(RecordError::io(
                0,
                format!("query index points past the end of {log_name}"),
            ));
        }
        if line.ends_with(b"\n") {
            line.pop();
        }
        if line.ends_with(b"\r") {
            line.pop();
        }
        if *offset == 0 && line.starts_with(&[0xef, 0xbb, 0xbf]) {
            line.drain(..3);
        }
        events.extend_from_slice(&line);
        events.push(b'\n');
    }
    let state = replay(std::io::Cursor::new(events), class, schema, None)?;
    let record = state
        .records
        .get(id)
        .filter(|record| !record.deleted)
        .ok_or_else(|| {
            RecordError::at(
                0,
                format!("query index could not replay live record '{class}:{id}'"),
            )
        })?;
    Ok(record.clone())
}

pub(super) fn canonical_value(value: &Value, ty: &str) -> Option<String> {
    match ty {
        "integer" | "decimal" => value
            .as_number()
            .and_then(|number| schema::parse_number(&number.to_string()).ok())
            .map(|number| number.equality_key()),
        "datetime" => value
            .as_str()
            .and_then(|text| parse_timestamp(text).ok())
            .map(|timestamp| timestamp.unix_timestamp_nanos().to_string()),
        "boolean" => value.as_bool().map(|boolean| boolean.to_string()),
        _ => value.as_str().map(str::to_string),
    }
}

pub(super) fn build_index(
    project_dir: &Path,
    schema: &Schema,
    snapshot: BTreeMap<String, Replay>,
    fingerprint: [u8; 32],
) -> Result<RecordIndex, RecordError> {
    let mut classes = schema
        .classes
        .iter()
        .map(|class| class.name.value.clone())
        .collect::<Vec<_>>();
    classes.sort();
    let class_indices = classes
        .iter()
        .enumerate()
        .map(|(index, class)| (class.clone(), index as u32))
        .collect::<BTreeMap<_, _>>();
    let class_info = classes
        .iter()
        .map(|class| {
            schema_query::class(schema, class)
                .map(|info| (class.clone(), info))
                .map_err(|error| RecordError::at(0, error.to_string()))
        })
        .collect::<Result<BTreeMap<_, _>, _>>()?;
    let mut attributes = class_info
        .values()
        .flat_map(|info| {
            info.attributes
                .iter()
                .map(|attribute| attribute.name.clone())
        })
        .collect::<Vec<_>>();
    attributes.sort();
    attributes.dedup();
    let attribute_indices = attributes
        .iter()
        .enumerate()
        .map(|(index, attribute)| (attribute.clone(), index as u32))
        .collect::<BTreeMap<_, _>>();
    let record_count = snapshot
        .values()
        .map(|state| state.live_records().count())
        .sum::<usize>();
    let max_distinct_values = (record_count / 16).max(1024);

    let mut records = Vec::with_capacity(record_count);
    let mut tails = Vec::with_capacity(record_count);
    let mut offsets = Vec::with_capacity(record_count);
    let mut indexed_attributes = BTreeSet::new();
    let mut values_by_attribute = BTreeMap::<(u32, u32), BTreeMap<String, Vec<u32>>>::new();

    for class in &classes {
        let class_index = class_indices[class];
        let info = &class_info[class];
        for attribute in &info.attributes {
            let attribute_index = attribute_indices[&attribute.name];
            indexed_attributes.insert((class_index, attribute_index));
        }
        let Some(state) = snapshot.get(class) else {
            continue;
        };
        for record in state.live_records() {
            let record_index = u32::try_from(records.len()).map_err(|_| {
                RecordError::at(0, "query index supports at most 4 billion records")
            })?;
            records.push(IndexRecord(class_index, record.id.clone(), NO_OFFSET_NODE));
            tails.push(NO_OFFSET_NODE);

            for attribute in &info.attributes {
                let key = (class_index, attribute_indices[&attribute.name]);
                if !indexed_attributes.contains(&key) {
                    continue;
                }
                let Some(value) = record.attrs.get(&attribute.name) else {
                    continue;
                };
                let items = if attribute.many {
                    value.as_array().map(Vec::as_slice)
                } else {
                    None
                };
                let mut add_value = |item: &Value| {
                    let Some(value_key) = canonical_value(item, &attribute.ty) else {
                        indexed_attributes.remove(&key);
                        values_by_attribute.remove(&key);
                        return;
                    };
                    if !indexed_attributes.contains(&key) {
                        return;
                    }
                    let values = values_by_attribute.entry(key).or_default();
                    if !values.contains_key(&value_key) && values.len() >= max_distinct_values {
                        indexed_attributes.remove(&key);
                        values_by_attribute.remove(&key);
                        return;
                    }
                    values.entry(value_key).or_default().push(record_index);
                };
                if let Some(items) = items {
                    for item in items {
                        add_value(item);
                    }
                } else {
                    add_value(value);
                }
            }
        }
    }

    let mut values = Vec::new();
    for ((class, attribute), by_value) in values_by_attribute {
        if !indexed_attributes.contains(&(class, attribute)) {
            continue;
        }
        for (value, mut record_indices) in by_value {
            record_indices.dedup();
            values.push(ValuePosting(class, attribute, value, record_indices));
        }
    }

    let log_names = class_log_names(schema)?;
    let mut start = 0usize;
    for (class_name, class_index) in &class_indices {
        while start < records.len() && records[start].0 < *class_index {
            start += 1;
        }
        let end = records[start..].partition_point(|record| record.0 == *class_index) + start;
        if start == end {
            continue;
        }
        let Some(log_name) = log_names.get(class_name) else {
            return Err(RecordError::at(0, format!("unknown class '{class_name}'")));
        };
        let path = project_dir.join("data").join(log_name);
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                start = end;
                continue;
            }
            Err(error) => {
                return Err(RecordError::io(
                    0,
                    format!("cannot read {}: {error}", path.display()),
                ));
            }
        };
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        let mut line_number = 0usize;
        let mut byte_offset = 0u64;
        loop {
            line.clear();
            let read = reader.read_until(b'\n', &mut line).map_err(|error| {
                RecordError::io(0, format!("cannot read {}: {error}", path.display()))
            })?;
            if read == 0 {
                break;
            }
            line_number += 1;
            let event_offset = byte_offset;
            byte_offset += read as u64;
            if line.ends_with(b"\n") {
                line.pop();
            }
            if line.ends_with(b"\r") {
                line.pop();
            }
            if line_number == 1 && line.starts_with(&[0xef, 0xbb, 0xbf]) {
                line.drain(..3);
            }
            let event: EventId = serde_json::from_slice(&line).map_err(|error| {
                RecordError::at(
                    line_number,
                    format!(
                        "{}: invalid record while building query index: {error}",
                        path.display()
                    ),
                )
            })?;
            let Ok(relative) =
                records[start..end].binary_search_by(|record| record.1.as_str().cmp(&event.id))
            else {
                continue;
            };
            let record_index = start + relative;
            let node = u32::try_from(offsets.len()).map_err(|_| {
                RecordError::at(0, "query index supports at most 4 billion log events")
            })?;
            offsets.push(OffsetNode(event_offset, NO_OFFSET_NODE));
            let record = &mut records[record_index];
            if record.2 == NO_OFFSET_NODE {
                record.2 = node;
            } else {
                offsets[tails[record_index] as usize].1 = node;
            }
            tails[record_index] = node;
        }
        start = end;
    }

    if records.iter().any(|record| record.2 == NO_OFFSET_NODE) {
        return Err(RecordError::at(
            0,
            "a live record has no matching operation in its class log",
        ));
    }
    let indexed_attributes = indexed_attributes.into_iter().collect();
    let body = IndexBody {
        classes,
        attributes,
        records,
        offsets,
        indexed_attributes,
        values,
    };
    Ok(RecordIndex { fingerprint, body })
}

#[derive(Deserialize)]
struct EventId {
    id: String,
}

fn read_cached_index(
    path: &Path,
    fingerprint: [u8; 32],
) -> Result<Option<RecordIndex>, RecordError> {
    if let Some(problem) = link_problem(path) {
        return Err(RecordError::io(0, format!("{}: {problem}", path.display())));
    }
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(RecordError::io(
                0,
                format!("cannot read query index {}: {error}", path.display()),
            ));
        }
    };
    if bytes.len() < 72 || &bytes[..8] != INDEX_MAGIC || bytes[8..40] != fingerprint {
        return Ok(None);
    }
    let body_end = bytes.len() - 32;
    if blake3::hash(&bytes[40..body_end]).as_bytes() != &bytes[body_end..] {
        return Ok(None);
    }
    let Ok(body) = serde_json::from_slice::<IndexBody>(&bytes[40..body_end]) else {
        return Ok(None);
    };
    if !valid_body(&body) {
        return Ok(None);
    }
    Ok(Some(RecordIndex { fingerprint, body }))
}

fn valid_body(body: &IndexBody) -> bool {
    if !body.classes.windows(2).all(|pair| pair[0] < pair[1])
        || !body.attributes.windows(2).all(|pair| pair[0] < pair[1])
        || !body
            .records
            .windows(2)
            .all(|pair| (pair[0].0, pair[0].1.as_str()) < (pair[1].0, pair[1].1.as_str()))
        || !body
            .indexed_attributes
            .windows(2)
            .all(|pair| pair[0] < pair[1])
        || !body.values.windows(2).all(|pair| {
            (pair[0].0, pair[0].1, pair[0].2.as_str()) < (pair[1].0, pair[1].1, pair[1].2.as_str())
        })
    {
        return false;
    }
    if body.records.iter().any(|record| {
        record.0 as usize >= body.classes.len()
            || (record.2 != NO_OFFSET_NODE && record.2 as usize >= body.offsets.len())
    }) || body
        .offsets
        .iter()
        .enumerate()
        .any(|(index, node)| node.1 != NO_OFFSET_NODE && node.1 as usize <= index)
        || body.indexed_attributes.iter().any(|(class, attr)| {
            *class as usize >= body.classes.len() || *attr as usize >= body.attributes.len()
        })
        || body.values.iter().any(|entry| {
            entry.0 as usize >= body.classes.len()
                || entry.1 as usize >= body.attributes.len()
                || entry
                    .3
                    .iter()
                    .any(|record| *record as usize >= body.records.len())
                || !entry.3.windows(2).all(|pair| pair[0] < pair[1])
        })
    {
        return false;
    }
    true
}

fn serialize_index(index: &RecordIndex) -> Result<Vec<u8>, RecordError> {
    let body = serde_json::to_vec(&index.body)
        .map_err(|error| RecordError::at(0, format!("cannot encode query index: {error}")))?;
    let mut bytes = Vec::with_capacity(8 + 32 + body.len() + 32);
    bytes.extend_from_slice(INDEX_MAGIC);
    bytes.extend_from_slice(&index.fingerprint);
    bytes.extend_from_slice(&body);
    let checksum = blake3::hash(&body);
    bytes.extend_from_slice(checksum.as_bytes());
    Ok(bytes)
}

pub(super) fn project_fingerprint(
    project_dir: &Path,
    schema: &Schema,
) -> Result<[u8; 32], RecordError> {
    let mut hasher = blake3::Hasher::new();
    hash_piece(&mut hasher, b"lattice-record-index-v1");
    let schema_path = project_dir.join("ontology.yaml");
    match fs::read(&schema_path) {
        Ok(bytes) => hash_piece(&mut hasher, &bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            hash_piece(&mut hasher, format!("{schema:?}").as_bytes());
        }
        Err(error) => {
            return Err(RecordError::io(
                0,
                format!("cannot read {}: {error}", schema_path.display()),
            ));
        }
    }

    let data_dir = project_dir.join("data");
    match fs::symlink_metadata(&data_dir) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(RecordError::io(
                0,
                format!(
                    "cannot read records from {}: directory is a symbolic link",
                    data_dir.display()
                ),
            ));
        }
        Ok(metadata) if metadata.is_dir() => {
            hash_piece(&mut hasher, b"data-present");
            let mut logs = Vec::new();
            for entry in fs::read_dir(&data_dir).map_err(|error| {
                RecordError::io(0, format!("cannot list {}: {error}", data_dir.display()))
            })? {
                let entry = entry.map_err(|error| {
                    RecordError::io(
                        0,
                        format!("cannot read an entry in {}: {error}", data_dir.display()),
                    )
                })?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.to_ascii_lowercase().ends_with(".jsonl") {
                    logs.push((name, entry.path()));
                }
            }
            logs.sort_by(|left, right| left.0.cmp(&right.0));
            for (name, path) in logs {
                hash_piece(&mut hasher, name.as_bytes());
                if let Some(problem) = link_problem(&path) {
                    return Err(RecordError::io(0, format!("{}: {problem}", path.display())));
                }
                let metadata = fs::symlink_metadata(&path).map_err(|error| {
                    RecordError::io(0, format!("cannot access {}: {error}", path.display()))
                })?;
                if !metadata.is_file() {
                    return Err(RecordError::io(
                        0,
                        format!("cannot read {}: path is not a regular file", path.display()),
                    ));
                }
                hash_piece(&mut hasher, &metadata.len().to_le_bytes());
                let mut file = File::open(&path).map_err(|error| {
                    RecordError::io(0, format!("cannot read {}: {error}", path.display()))
                })?;
                let mut buffer = [0u8; 64 * 1024];
                loop {
                    let read = file.read(&mut buffer).map_err(|error| {
                        RecordError::io(0, format!("cannot read {}: {error}", path.display()))
                    })?;
                    if read == 0 {
                        break;
                    }
                    hasher.update(&buffer[..read]);
                }
            }
        }
        Ok(_) => {
            return Err(RecordError::io(
                0,
                format!(
                    "cannot read records from {}: path is not a directory",
                    data_dir.display()
                ),
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            hash_piece(&mut hasher, b"data-missing");
        }
        Err(error) => {
            return Err(RecordError::io(
                0,
                format!("cannot access {}: {error}", data_dir.display()),
            ));
        }
    }
    Ok(*hasher.finalize().as_bytes())
}

fn hash_piece(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}
