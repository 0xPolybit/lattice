use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

use rusqlite::Connection;
use serde_json::{Number as JsonNumber, Value};
use time::OffsetDateTime;

use super::*;
use crate::records::{
    append_event, forget_record, parse_timestamp, query_records_read_only,
    query_records_with_accelerator, Accelerator, QueryOptions, RecordEvent, RecordOperation,
};
use crate::schema::Schema;

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

const PARITY_SCHEMA: &str = "name: sqlite-parity
version: 0.1.0
enums:
  Role:
    values: [admin, member]
classes:
  Entity:
    description: A base entity.
    abstract: true
    attributes:
      name: {type: string}
  Person:
    is_a: Entity
    description: A person.
    attributes:
      age: {type: integer}
      balance: {type: decimal}
      joined: {type: datetime}
      active: {type: boolean}
      role: {type: Role}
      tags: {type: string, many: true}
  Asset:
    description: An asset.
    attributes:
      sku: {type: string}
  Widget:
    is_a: Asset
    description: A widget asset.
  Customer:
    is_a: Person
    description: A customer.
    attributes:
      tier: {type: integer}
    relations:
      owns: {to: Asset, many: true}
";

fn temp_project(label: &str) -> PathBuf {
    loop {
        let root = std::env::temp_dir().join(format!(
            "lattice-sqlite-{}-{label}-{}-{}",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp_nanos(),
            NEXT_TEMP_ID.fetch_add(1, AtomicOrdering::Relaxed)
        ));
        match fs::create_dir(&root) {
            Ok(()) => return root,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => panic!("cannot create temp project: {error}"),
        }
    }
}

fn schema_from_text(text: &str) -> Schema {
    let (schema, report) = crate::report::load_text(text);
    assert!(!report.has_errors(), "{}", crate::report::summary(&report));
    schema.unwrap()
}

fn event(class: &str, id: &str, at: &str, op: RecordOperation) -> RecordEvent {
    RecordEvent {
        op,
        class: class.to_string(),
        id: id.to_string(),
        at: parse_timestamp(at).unwrap(),
        source: None,
        valid_from: None,
        valid_to: None,
    }
}

fn put(root: &Path, schema: &Schema, class: &str, id: &str, at: &str, attrs: &[(&str, Value)]) {
    let attrs = attrs
        .iter()
        .map(|(name, value)| (name.to_string(), value.clone()))
        .collect::<BTreeMap<_, _>>();
    append_event(
        root,
        schema,
        &event(class, id, at, RecordOperation::Put { attrs }),
    )
    .unwrap();
}

fn delete(root: &Path, schema: &Schema, class: &str, id: &str, at: &str) {
    append_event(root, schema, &event(class, id, at, RecordOperation::Delete)).unwrap();
}

fn link(root: &Path, schema: &Schema, class: &str, id: &str, relation: &str, to: &str, at: &str) {
    append_event(
        root,
        schema,
        &event(
            class,
            id,
            at,
            RecordOperation::Link {
                relation: relation.to_string(),
                to: to.to_string(),
            },
        ),
    )
    .unwrap();
}

fn write_parity_project(label: &str) -> (PathBuf, Schema) {
    let root = temp_project(label);
    fs::write(root.join("ontology.yaml"), PARITY_SCHEMA).unwrap();
    let schema = schema_from_text(PARITY_SCHEMA);
    let number = |text: &str| Value::Number(JsonNumber::from_str(text).unwrap());
    put(
        &root,
        &schema,
        "Person",
        "p-1",
        "2026-11-28T09:00:00Z",
        &[
            ("name", Value::String("Ada".to_string())),
            ("age", Value::Number(36.into())),
            ("balance", number("10.50")),
            ("joined", Value::String("2026-11-28T09:00:00Z".to_string())),
            ("active", Value::Bool(true)),
            ("role", Value::String("admin".to_string())),
            (
                "tags",
                Value::Array(vec![
                    Value::String("vip".to_string()),
                    Value::String("beta".to_string()),
                ]),
            ),
        ],
    );
    put(
        &root,
        &schema,
        "Person",
        "p-2",
        "2026-11-28T09:01:00Z",
        &[
            ("name", Value::String("Grace".to_string())),
            ("age", Value::Number(45.into())),
            ("balance", number("10.500000000000000001")),
            (
                "joined",
                Value::String("2026-11-28T10:00:00+01:00".to_string()),
            ),
            ("active", Value::Bool(false)),
            ("role", Value::String("member".to_string())),
            (
                "tags",
                Value::Array(vec![Value::String("beta".to_string())]),
            ),
        ],
    );
    put(
        &root,
        &schema,
        "Customer",
        "c-1",
        "2026-11-28T09:02:00Z",
        &[
            ("name", Value::String("Lin".to_string())),
            ("age", Value::Number(30.into())),
            ("balance", number("10.50")),
            ("joined", Value::String("2026-11-28T09:00:00Z".to_string())),
            ("active", Value::Bool(true)),
            ("role", Value::String("admin".to_string())),
            ("tags", Value::Array(vec![Value::String("vip".to_string())])),
            ("tier", Value::Number(2.into())),
        ],
    );
    put(
        &root,
        &schema,
        "Customer",
        "c-2",
        "2026-11-28T09:03:00Z",
        &[
            ("name", Value::String("Deleted".to_string())),
            ("tier", Value::Number(3.into())),
        ],
    );
    delete(&root, &schema, "Customer", "c-2", "2026-11-28T09:04:00Z");
    put(
        &root,
        &schema,
        "Asset",
        "a-1",
        "2026-11-28T09:05:00Z",
        &[("sku", Value::String("S-1".to_string()))],
    );
    put(
        &root,
        &schema,
        "Asset",
        "a-2",
        "2026-11-28T09:06:00Z",
        &[("sku", Value::String("S-2".to_string()))],
    );
    put(
        &root,
        &schema,
        "Widget",
        "w-1",
        "2026-11-28T09:07:00Z",
        &[("sku", Value::String("W-1".to_string()))],
    );
    link(
        &root,
        &schema,
        "Customer",
        "c-1",
        "owns",
        "a-1",
        "2026-11-28T09:08:00Z",
    );
    link(
        &root,
        &schema,
        "Customer",
        "c-1",
        "owns",
        "a-2",
        "2026-11-28T09:09:00Z",
    );
    link(
        &root,
        &schema,
        "Customer",
        "c-1",
        "owns",
        "w-1",
        "2026-11-28T09:10:00Z",
    );
    delete(&root, &schema, "Asset", "a-2", "2026-11-28T09:11:00Z");
    (root, schema)
}

fn rendered(records: &[crate::records::QueryRecord]) -> String {
    serde_json::to_string_pretty(records).unwrap()
}

fn assert_parity(
    root: &Path,
    schema: &Schema,
    class: &str,
    options: &QueryOptions,
) -> Vec<crate::records::QueryRecord> {
    let replay = query_records_read_only(root, schema, class, options).unwrap();
    let indexed = crate::records::query_records(root, schema, class, options).unwrap();
    let sqlite =
        query_records_with_accelerator(root, schema, class, options, Accelerator::Sqlite).unwrap();
    assert_eq!(
        rendered(&replay),
        rendered(&indexed),
        "replay vs binary: {class} {options:?}"
    );
    assert_eq!(
        rendered(&replay),
        rendered(&sqlite),
        "replay vs sqlite: {class} {options:?}"
    );
    sqlite
}

fn query_options(filters: &[&str], follow: &[&str]) -> QueryOptions {
    QueryOptions {
        filters: filters.iter().map(|value| value.to_string()).collect(),
        follow: follow.iter().map(|value| value.to_string()).collect(),
        as_of: None,
        ..QueryOptions::default()
    }
}

#[test]
fn parity_covers_value_types_subclasses_many_values_filters_follow_order_and_deleted() {
    let (root, schema) = write_parity_project("parity");
    let cache = root.join(".lattice").join(CACHE_FILE);
    let _ = fs::remove_file(&cache);

    let string = assert_parity(&root, &schema, "Person", &query_options(&["name=Ada"], &[]));
    assert_eq!(string.len(), 1);
    assert_eq!(string[0].id, "p-1");
    assert!(
        cache.is_file(),
        "SQLite cache should be built for an eligible equality query"
    );

    assert_eq!(
        assert_parity(&root, &schema, "Person", &query_options(&["age=36"], &[])).len(),
        1
    );
    assert_eq!(
        assert_parity(
            &root,
            &schema,
            "Person",
            &query_options(&["balance=10.50"], &[])
        )
        .len(),
        2
    );
    let exact = assert_parity(
        &root,
        &schema,
        "Person",
        &query_options(&["balance=10.500000000000000001"], &[]),
    );
    assert_eq!(exact.len(), 1);
    assert_eq!(exact[0].id, "p-2");
    assert_eq!(
        assert_parity(
            &root,
            &schema,
            "Person",
            &query_options(&["joined=2026-11-28T09:00:00Z"], &[])
        )
        .len(),
        3
    );
    assert_eq!(
        assert_parity(
            &root,
            &schema,
            "Person",
            &query_options(&["active=true"], &[])
        )
        .len(),
        2
    );
    assert_eq!(
        assert_parity(
            &root,
            &schema,
            "Person",
            &query_options(&["role=admin"], &[])
        )
        .len(),
        2
    );
    assert_eq!(
        assert_parity(
            &root,
            &schema,
            "Person",
            &query_options(&["tags=beta"], &[])
        )
        .len(),
        2
    );
    let multiple = assert_parity(
        &root,
        &schema,
        "Person",
        &query_options(&["active=true", "tags=beta"], &[]),
    );
    assert_eq!(multiple.len(), 1);
    assert_eq!(multiple[0].id, "p-1");

    let subclass = assert_parity(&root, &schema, "Entity", &query_options(&["name=Lin"], &[]));
    assert_eq!(subclass.len(), 1);
    assert_eq!(subclass[0].class, "Customer");
    let subclass_attribute =
        assert_parity(&root, &schema, "Person", &query_options(&["tier=2"], &[]));
    assert_eq!(subclass_attribute.len(), 1);
    assert_eq!(subclass_attribute[0].id, "c-1");

    let followed = assert_parity(
        &root,
        &schema,
        "Customer",
        &query_options(&["tier=2"], &["owns"]),
    );
    assert_eq!(followed.len(), 1);
    let targets = followed[0].followed["owns"]
        .iter()
        .map(|record| record.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(targets, vec!["a-1", "w-1"]);

    let ordered = assert_parity(
        &root,
        &schema,
        "Entity",
        &query_options(&["active=true"], &[]),
    );
    assert_eq!(
        ordered
            .iter()
            .map(|record| (record.class.as_str(), record.id.as_str()))
            .collect::<Vec<_>>(),
        vec![("Person", "p-1"), ("Customer", "c-1")]
    );

    assert!(assert_parity(
        &root,
        &schema,
        "Customer",
        &query_options(&["name=Deleted"], &[])
    )
    .is_empty());
    assert!(assert_parity(&root, &schema, "Customer", &query_options(&["tier=3"], &[])).is_empty());
    assert_eq!(
        assert_parity(
            &root,
            &schema,
            "Customer",
            &QueryOptions {
                as_of: Some("2026-11-28T09:03:30Z".to_string()),
                ..query_options(&["tier=3"], &[])
            },
        )
        .len(),
        1
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn as_of_and_non_equality_shapes_stay_full_replay_without_sqlite_cache() {
    let (root, schema) = write_parity_project("replay-shapes");
    let cache = root.join(".lattice").join(CACHE_FILE);
    let _ = fs::remove_file(&cache);

    let range = query_options(&["age>=40"], &[]);
    let replay = query_records_read_only(&root, &schema, "Person", &range).unwrap();
    let sqlite =
        query_records_with_accelerator(&root, &schema, "Person", &range, Accelerator::Sqlite)
            .unwrap();
    assert_eq!(rendered(&replay), rendered(&sqlite));
    assert!(
        !cache.exists(),
        "range filter should not build the SQLite cache"
    );

    let substring = query_options(&["name~Ad"], &[]);
    let replay = query_records_read_only(&root, &schema, "Person", &substring).unwrap();
    let sqlite =
        query_records_with_accelerator(&root, &schema, "Person", &substring, Accelerator::Sqlite)
            .unwrap();
    assert_eq!(rendered(&replay), rendered(&sqlite));
    assert!(
        !cache.exists(),
        "substring filter should not build the SQLite cache"
    );

    let unfiltered = query_options(&[], &[]);
    let replay = query_records_read_only(&root, &schema, "Customer", &unfiltered).unwrap();
    let sqlite = query_records_with_accelerator(
        &root,
        &schema,
        "Customer",
        &unfiltered,
        Accelerator::Sqlite,
    )
    .unwrap();
    assert_eq!(rendered(&replay), rendered(&sqlite));
    assert!(
        !cache.exists(),
        "unfiltered query should not build the SQLite cache"
    );

    let historical = QueryOptions {
        filters: vec!["tier=3".to_string()],
        follow: Vec::new(),
        as_of: Some("2026-11-28T09:03:30Z".to_string()),
        ..QueryOptions::default()
    };
    let replay = query_records_read_only(&root, &schema, "Customer", &historical).unwrap();
    let sqlite = query_records_with_accelerator(
        &root,
        &schema,
        "Customer",
        &historical,
        Accelerator::Sqlite,
    )
    .unwrap();
    assert_eq!(rendered(&replay), rendered(&sqlite));
    assert!(
        !cache.exists(),
        "--as-of query should not build the SQLite cache"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn broad_match_uses_cutoff_and_falls_back_to_replay() {
    let root = temp_project("broad");
    let schema_text = "name: broad\nversion: 0.1.0\nclasses:\n  Item:\n    description: An item.\n    attributes:\n      label: {type: string}\n";
    let (schema, report) = crate::report::load_text(schema_text);
    assert!(!report.has_errors());
    let schema = schema.unwrap();
    let mut log = String::new();
    for index in 0..1025 {
        let event = event(
            "Item",
            &format!("i-{index:04}"),
            "2026-11-28T09:00:00Z",
            RecordOperation::Put {
                attrs: BTreeMap::from([(
                    "label".to_string(),
                    Value::String(format!("item-{index}")),
                )]),
            },
        );
        log.push_str(&event.to_json_line().unwrap());
        log.push('\n');
    }
    fs::create_dir_all(root.join("data")).unwrap();
    fs::write(root.join("data/item.jsonl"), log).unwrap();
    fs::write(root.join("ontology.yaml"), schema_text).unwrap();
    let records = assert_parity(
        &root,
        &schema,
        "Item",
        &query_options(&["label=item-1024"], &[]),
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].id, "i-1024");
    let _ = fs::remove_dir_all(&root);
}

fn read_meta(path: &Path, key: &str) -> Vec<u8> {
    let connection = Connection::open(path).unwrap();
    connection
        .query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .unwrap()
}

fn tamper(path: &Path, sql: &str) {
    let connection = Connection::open(path).unwrap();
    connection.execute_batch(sql).unwrap();
}

#[test]
fn cache_lifecycle_reuses_rebuilds_after_changes_and_detects_corruption_and_tampering() {
    let root = temp_project("lifecycle");
    let schema_text = "name: lifecycle\nversion: 0.1.0\nclasses:\n  Item:\n    description: An item.\n    attributes:\n      label: {type: string}\n";
    fs::write(root.join("ontology.yaml"), schema_text).unwrap();
    let schema = schema_from_text(schema_text);
    put(
        &root,
        &schema,
        "Item",
        "i-1",
        "2026-11-28T09:00:00Z",
        &[("label", Value::String("alpha".to_string()))],
    );
    let options = query_options(&["label=alpha"], &[]);
    let cache = root.join(".lattice").join(CACHE_FILE);
    let _ = fs::remove_file(&cache);

    let first =
        query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
            .unwrap();
    assert_eq!(first.len(), 1);
    assert!(cache.is_file());
    assert!(fs::read(&cache).unwrap().starts_with(b"SQLite format 3"));
    let built = fs::read(&cache).unwrap();

    let original_permissions = fs::metadata(&cache).unwrap().permissions();
    let mut readonly_permissions = original_permissions.clone();
    readonly_permissions.set_readonly(true);
    fs::set_permissions(&cache, readonly_permissions).unwrap();
    let reused =
        query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
            .unwrap();
    assert_eq!(rendered(&first), rendered(&reused));
    assert_eq!(fs::read(&cache).unwrap(), built);
    fs::set_permissions(&cache, original_permissions).unwrap();

    put(
        &root,
        &schema,
        "Item",
        "i-2",
        "2026-11-28T09:01:00Z",
        &[("label", Value::String("beta".to_string()))],
    );
    let beta = query_records_with_accelerator(
        &root,
        &schema,
        "Item",
        &query_options(&["label=beta"], &[]),
        Accelerator::Sqlite,
    )
    .unwrap();
    assert_eq!(beta.len(), 1);
    assert_eq!(beta[0].id, "i-2");
    let after_append = fs::read(&cache).unwrap();
    assert_ne!(after_append, built);
    assert!(after_append.windows(3).any(|window| window == b"i-2"));

    let edited_schema_text = format!("{schema_text}# edited\n");
    fs::write(root.join("ontology.yaml"), edited_schema_text).unwrap();
    let after_schema =
        query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
            .unwrap();
    assert_eq!(after_schema.len(), 1);
    assert_ne!(fs::read(&cache).unwrap(), after_append);

    fs::remove_file(&cache).unwrap();
    let missing =
        query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
            .unwrap();
    assert_eq!(missing.len(), 1);
    assert!(cache.is_file());

    fs::write(&cache, b"not a sqlite database").unwrap();
    let corrupt =
        query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
            .unwrap();
    assert_eq!(corrupt.len(), 1);
    assert!(fs::read(&cache).unwrap().starts_with(b"SQLite format 3"));

    let valid = fs::read(&cache).unwrap();
    fs::write(&cache, &valid[..100]).unwrap();
    let truncated =
        query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
            .unwrap();
    assert_eq!(truncated.len(), 1);
    assert!(fs::read(&cache).unwrap().len() >= valid.len());

    tamper(
        &cache,
        "UPDATE meta SET value = X'4241444D41474943' WHERE key = 'magic'",
    );
    assert_ne!(read_meta(&cache, "magic"), b"LATQSQL1");
    let repaired =
        query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
            .unwrap();
    assert_eq!(repaired.len(), 1);
    assert_eq!(read_meta(&cache, "magic"), b"LATQSQL1");

    tamper(
        &cache,
        "UPDATE meta SET value = X'02000000' WHERE key = 'version'",
    );
    let _ = query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
        .unwrap();
    assert!(read_meta(&cache, "version") == 1u32.to_le_bytes());

    tamper(
        &cache,
        "UPDATE meta SET value = zeroblob(32) WHERE key = 'fingerprint'",
    );
    let _ = query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
        .unwrap();
    assert_ne!(read_meta(&cache, "fingerprint"), vec![0u8; 32]);

    tamper(
        &cache,
        "UPDATE meta SET value = X'0000000000000000000000000000000000000000000000000000000000000000' WHERE key = 'body_checksum'",
    );
    let _ = query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
        .unwrap();
    assert_ne!(read_meta(&cache, "body_checksum"), vec![0u8; 32]);

    tamper(
        &cache,
        "UPDATE postings SET value = 'wrong' WHERE value = 'alpha'",
    );
    let repaired =
        query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
            .unwrap();
    assert_eq!(repaired.len(), 1);
    assert_eq!(repaired[0].id, "i-1");
    assert_eq!(read_meta(&cache, "magic"), b"LATQSQL1");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn unwritable_or_non_file_cache_falls_back_without_corrupting_logs_or_wrong_results() {
    let root = temp_project("fallback");
    let schema_text = "name: fallback\nversion: 0.1.0\nclasses:\n  Item:\n    description: An item.\n    attributes:\n      label: {type: string}\n";
    fs::write(root.join("ontology.yaml"), schema_text).unwrap();
    let schema = schema_from_text(schema_text);
    put(
        &root,
        &schema,
        "Item",
        "i-1",
        "2026-11-28T09:00:00Z",
        &[("label", Value::String("alpha".to_string()))],
    );
    let cache = root.join(".lattice").join(CACHE_FILE);
    let options = query_options(&["label=alpha"], &[]);
    let _ = query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
        .unwrap();
    let log_before = fs::read(root.join("data/item.jsonl")).unwrap();

    put(
        &root,
        &schema,
        "Item",
        "i-2",
        "2026-11-28T09:01:00Z",
        &[("label", Value::String("alpha".to_string()))],
    );
    let log_after = fs::read(root.join("data/item.jsonl")).unwrap();
    let stale_cache = fs::read(&cache).unwrap();
    let original_permissions = fs::metadata(&cache).unwrap().permissions();
    let mut readonly_permissions = original_permissions.clone();
    readonly_permissions.set_readonly(true);
    fs::set_permissions(&cache, readonly_permissions).unwrap();

    let fallback =
        query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
            .unwrap();
    assert_eq!(fallback.len(), 2);
    assert_eq!(fs::read(&cache).unwrap(), stale_cache);
    assert_eq!(fs::read(root.join("data/item.jsonl")).unwrap(), log_after);
    assert_ne!(log_before, log_after);

    fs::set_permissions(&cache, original_permissions).unwrap();
    fs::remove_file(&cache).unwrap();
    fs::create_dir(&cache).unwrap();
    let fallback_directory =
        query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
            .unwrap();
    assert_eq!(fallback_directory.len(), 2);
    assert!(cache.is_dir());
    assert_eq!(fs::read(root.join("data/item.jsonl")).unwrap(), log_after);

    let original_log_permissions = fs::metadata(root.join("data/item.jsonl"))
        .unwrap()
        .permissions();
    let mut readonly_log_permissions = original_log_permissions.clone();
    readonly_log_permissions.set_readonly(true);
    fs::set_permissions(root.join("data/item.jsonl"), readonly_log_permissions).unwrap();
    let read_only_log =
        query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
            .unwrap();
    assert_eq!(read_only_log.len(), 2);
    assert_eq!(fs::read(root.join("data/item.jsonl")).unwrap(), log_after);
    fs::set_permissions(root.join("data/item.jsonl"), original_log_permissions).unwrap();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn hard_linked_cache_is_refused_without_overwriting_target() {
    let root = temp_project("hardlink");
    let schema_text = "name: hardlink\nversion: 0.1.0\nclasses:\n  Item:\n    description: An item.\n    attributes:\n      label: {type: string}\n";
    fs::write(root.join("ontology.yaml"), schema_text).unwrap();
    let schema = schema_from_text(schema_text);
    put(
        &root,
        &schema,
        "Item",
        "i-1",
        "2026-11-28T09:00:00Z",
        &[("label", Value::String("alpha".to_string()))],
    );
    let options = query_options(&["label=alpha"], &[]);
    let cache = root.join(".lattice").join(CACHE_FILE);
    let _ = query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
        .unwrap();
    let original = fs::read(&cache).unwrap();
    let second_name = root.join(".lattice/records-index-copy.sqlite3");
    fs::hard_link(&cache, &second_name).unwrap();

    let error =
        query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
            .unwrap_err();
    assert!(error.to_string().contains("hard link"), "{error}");
    assert_eq!(fs::read(&cache).unwrap(), original);
    assert_eq!(fs::read(&second_name).unwrap(), original);
    fs::remove_file(&second_name).unwrap();

    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn symlinked_cache_is_refused_without_following_or_replacing_target() {
    let root = temp_project("symlink");
    let schema_text = "name: symlink\nversion: 0.1.0\nclasses:\n  Item:\n    description: An item.\n    attributes:\n      label: {type: string}\n";
    fs::write(root.join("ontology.yaml"), schema_text).unwrap();
    let schema = schema_from_text(schema_text);
    put(
        &root,
        &schema,
        "Item",
        "i-1",
        "2026-11-28T09:00:00Z",
        &[("label", Value::String("alpha".to_string()))],
    );
    let options = query_options(&["label=alpha"], &[]);
    let outside = root.join("outside.sqlite3");
    fs::write(&outside, b"outside data").unwrap();
    fs::create_dir_all(root.join(".lattice")).unwrap();
    let cache = root.join(".lattice").join(CACHE_FILE);
    std::os::unix::fs::symlink(&outside, &cache).unwrap();

    let error =
        query_records_with_accelerator(&root, &schema, "Item", &options, Accelerator::Sqlite)
            .unwrap_err();
    assert!(error.to_string().contains("link"), "{error}");
    assert_eq!(fs::read(&outside).unwrap(), b"outside data");
    assert!(fs::symlink_metadata(&cache)
        .unwrap()
        .file_type()
        .is_symlink());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn forget_removes_cache_and_all_write_operations_change_fingerprint() {
    let root = temp_project("forget");
    let schema_text = "name: forget\nversion: 0.1.0\nclasses:\n  Item:\n    description: An item.\n    attributes:\n      label: {type: string}\n    relations:\n      boxes: {to: Box, many: true}\n  Box:\n    description: A box.\n    attributes:\n      code: {type: string}\n";
    fs::write(root.join("ontology.yaml"), schema_text).unwrap();
    let schema = schema_from_text(schema_text);
    put(
        &root,
        &schema,
        "Item",
        "i-1",
        "2026-11-28T09:00:00Z",
        &[("label", Value::String("alpha".to_string()))],
    );
    put(
        &root,
        &schema,
        "Box",
        "b-1",
        "2026-11-28T09:01:00Z",
        &[("code", Value::String("B-1".to_string()))],
    );
    let cache = root.join(".lattice").join(CACHE_FILE);
    let alpha = query_options(&["label=alpha"], &[]);
    let _ = query_records_with_accelerator(&root, &schema, "Item", &alpha, Accelerator::Sqlite)
        .unwrap();
    assert!(cache.is_file());

    link(
        &root,
        &schema,
        "Item",
        "i-1",
        "boxes",
        "b-1",
        "2026-11-28T09:02:00Z",
    );
    let with_link = query_records_with_accelerator(
        &root,
        &schema,
        "Item",
        &query_options(&["label=alpha"], &["boxes"]),
        Accelerator::Sqlite,
    )
    .unwrap();
    assert_eq!(with_link[0].followed["boxes"][0].id, "b-1");
    let after_link = fs::read(&cache).unwrap();

    append_event(
        &root,
        &schema,
        &event(
            "Item",
            "i-1",
            "2026-11-28T09:03:00Z",
            RecordOperation::Unlink {
                relation: "boxes".to_string(),
                to: "b-1".to_string(),
            },
        ),
    )
    .unwrap();
    let after_unlink = query_records_with_accelerator(
        &root,
        &schema,
        "Item",
        &query_options(&["label=alpha"], &["boxes"]),
        Accelerator::Sqlite,
    )
    .unwrap();
    assert!(after_unlink[0].followed["boxes"].is_empty());
    assert_ne!(fs::read(&cache).unwrap(), after_link);

    put(
        &root,
        &schema,
        "Item",
        "i-2",
        "2026-11-28T09:04:00Z",
        &[("label", Value::String("beta".to_string()))],
    );
    let _ = query_records_with_accelerator(
        &root,
        &schema,
        "Item",
        &query_options(&["label=beta"], &[]),
        Accelerator::Sqlite,
    )
    .unwrap();
    delete(&root, &schema, "Item", "i-2", "2026-11-28T09:05:00Z");
    let deleted = query_records_with_accelerator(
        &root,
        &schema,
        "Item",
        &query_options(&["label=beta"], &[]),
        Accelerator::Sqlite,
    )
    .unwrap();
    assert!(deleted.is_empty());
    assert!(!fs::read(&cache)
        .unwrap()
        .windows(3)
        .any(|window| window == b"i-2"));

    assert!(cache.is_file());
    forget_record(&root, &schema, "Item", "i-1").unwrap();
    assert!(!cache.exists());
    assert!(!fs::read_to_string(root.join("data/item.jsonl"))
        .unwrap()
        .contains("i-1"));
    let after_forget = query_records_with_accelerator(
        &root,
        &schema,
        "Item",
        &query_options(&["label=alpha"], &[]),
        Accelerator::Sqlite,
    )
    .unwrap();
    assert!(after_forget.is_empty());
    assert!(!fs::read(&cache)
        .unwrap()
        .windows(3)
        .any(|window| window == b"i-1"));
    let _ = fs::remove_dir_all(&root);
}
