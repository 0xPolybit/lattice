#![cfg(not(feature = "sqlite"))]

use std::path::{Path, PathBuf};
use std::process::Command;

const SCHEMA: &str = "name: sqlite-off
version: 0.1.0
classes:
  Item:
    description: An item.
    attributes:
      label: {type: string}
";

fn run_in(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("the lattice binary runs");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn project(label: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("lattice-sqlite-off-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the project folder is made");
    std::fs::write(dir.join("ontology.yaml"), SCHEMA).expect("schema is written");
    dir
}

#[test]
fn feature_off_build_rejects_the_accelerator_flag_and_omits_it_from_help() {
    let dir = project("flag");
    let (code, out, err) = run_in(&dir, &["query", "--help"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!out.contains("--accelerator"), "{out}");

    let (code, out, err) = run_in(
        &dir,
        &[
            "query",
            "Item",
            "--where",
            "label=alpha",
            "--accelerator",
            "sqlite",
        ],
    );
    assert_eq!(code, 2, "{out}{err}");
    assert!(err.contains("unexpected argument"), "{err}");
    assert!(!dir.join(".lattice/records-index.sqlite3").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn feature_off_forget_still_removes_a_derived_sqlite_cache() {
    let dir = project("forget");
    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Item",
            "i-1",
            "--attrs",
            r#"{"label":"alpha"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    std::fs::create_dir_all(dir.join(".lattice")).unwrap();
    let cache = dir.join(".lattice/records-index.sqlite3");
    std::fs::write(&cache, b"derived cache with i-1").unwrap();

    let (code, out, err) = run_in(&dir, &["forget", "Item", "i-1", "--yes"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!cache.exists());
    assert!(!std::fs::read_to_string(dir.join("data/item.jsonl"))
        .unwrap()
        .contains("i-1"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn feature_off_default_query_still_works_without_creating_sqlite_cache() {
    let dir = project("query");
    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Item",
            "i-1",
            "--attrs",
            r#"{"label":"alpha"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(
        &dir,
        &[
            "query",
            "Item",
            "--where",
            "label=alpha",
            "--format",
            "json",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(rows[0]["id"], "i-1");
    assert!(!dir.join(".lattice/records-index.sqlite3").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn feature_off_build_says_how_to_read_a_database() {
    let dir = project("import");
    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "shop.db",
            "--table",
            "items",
            "--as",
            "Item",
            "--id-column",
            "id",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("build it with --features sqlite"), "{err}");

    std::fs::write(dir.join("shop.db"), "SQLite format 3").unwrap();
    let (code, out, err) = run_in(&dir, &["ingest", "shop.db"]);
    assert_ne!(code, 0, "{out}{err}");
    assert!(err.contains("build it with --features sqlite"), "{err}");

    let (code, out, err) = run_in(&dir, &["query", "Item", "--database", "shop.db"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("build it with --features sqlite"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
