#![cfg(feature = "sqlite")]

use std::path::{Path, PathBuf};
use std::process::Command;

const SCHEMA: &str = "name: sqlite-cli
version: 0.1.0
classes:
  Item:
    description: An item.
    attributes:
      label: {type: string}
      count: {type: integer}
    relations:
      boxes: {to: Box, many: true}
  Box:
    description: A box.
    attributes:
      code: {type: string}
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
        std::env::temp_dir().join(format!("lattice-sqlite-cli-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the project folder is made");
    std::fs::write(dir.join("ontology.yaml"), SCHEMA).expect("schema is written");
    dir
}

#[cfg(unix)]
fn symlink_directory(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn symlink_directory(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(target, link)
}

#[test]
fn cli_flag_matches_existing_query_and_import_writes_forget_invalidate_cache() {
    let dir = project("cli-lifecycle");
    let cache = dir.join(".lattice/records-index.sqlite3");

    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Item",
            "i-1",
            "--attrs",
            r#"{"label":"alpha","count":1}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");

    let (code, baseline, err) = run_in(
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
    assert_eq!(code, 0, "{baseline}{err}");
    assert!(dir.join(".lattice/records-index.bin").is_file());
    assert!(
        !cache.exists(),
        "default query must not create SQLite cache"
    );

    let (code, out, err) = run_in(
        &dir,
        &[
            "query",
            "Item",
            "--where",
            "label=alpha",
            "--format",
            "json",
            "--accelerator",
            "sqlite",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out, baseline);
    assert!(cache.is_file(), "opt-in query must create SQLite cache");

    let (code, out, err) = run_in(&dir, &["query", "--help"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("--accelerator"), "{out}");
    assert!(out.contains("sqlite"), "{out}");

    let before_import = std::fs::read(&cache).unwrap();
    std::fs::write(
        dir.join("items.json"),
        r#"[{"id":"i-2","label":"beta","count":2}]"#,
    )
    .unwrap();
    let (code, out, err) = run_in(
        &dir,
        &["import", "items.json", "--as", "Item", "--id-column", "id"],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(
        &dir,
        &[
            "query",
            "Item",
            "--where",
            "label=beta",
            "--format",
            "json",
            "--accelerator",
            "sqlite",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(rows[0]["id"], "i-2");
    assert_ne!(std::fs::read(&cache).unwrap(), before_import);

    let (code, out, err) = run_in(
        &dir,
        &[
            "query",
            "Item",
            "--where",
            "label=alpha",
            "--follow",
            "boxes",
            "--format",
            "json",
            "--accelerator",
            "sqlite",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(rows[0]["followed"]["boxes"].as_array().unwrap().is_empty());

    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Box",
            "b-1",
            "--attrs",
            r#"{"code":"B-1"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir, &["link", "Item", "i-1", "boxes", "b-1"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(
        &dir,
        &[
            "query",
            "Item",
            "--where",
            "label=alpha",
            "--follow",
            "boxes",
            "--format",
            "json",
            "--accelerator",
            "sqlite",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(rows[0]["followed"]["boxes"][0]["id"], "b-1");

    let (code, out, err) = run_in(&dir, &["unlink", "Item", "i-1", "boxes", "b-1"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(
        &dir,
        &[
            "query",
            "Item",
            "--where",
            "label=alpha",
            "--follow",
            "boxes",
            "--format",
            "json",
            "--accelerator",
            "sqlite",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(rows[0]["followed"]["boxes"].as_array().unwrap().is_empty());

    let (code, out, err) = run_in(&dir, &["delete", "Item", "i-2"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(
        &dir,
        &[
            "query",
            "Item",
            "--where",
            "label=beta",
            "--format",
            "json",
            "--accelerator",
            "sqlite",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out.trim(), "[]");

    assert!(cache.is_file());
    let (code, out, err) = run_in(&dir, &["forget", "Item", "i-1", "--yes"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        !cache.exists(),
        "forget must remove the derived SQLite cache"
    );
    let log = std::fs::read_to_string(dir.join("data/item.jsonl")).unwrap();
    assert!(!log.contains("i-1"), "{log}");
    let (code, out, err) = run_in(
        &dir,
        &[
            "query",
            "Item",
            "--where",
            "label=alpha",
            "--format",
            "json",
            "--accelerator",
            "sqlite",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out.trim(), "[]");
    assert!(!std::fs::read(&cache)
        .unwrap()
        .windows(3)
        .any(|window| window == b"i-1"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(unix, windows))]
#[test]
fn symlinked_lattice_directory_is_refused_for_sqlite_accelerator() {
    let dir = project("symlink-lattice");
    let outside =
        std::env::temp_dir().join(format!("lattice-sqlite-cli-{}-outside", std::process::id()));
    let _ = std::fs::remove_dir_all(&outside);
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(
        dir.join("data/item.jsonl"),
        r#"{"op":"put","class":"Item","id":"i-1","attrs":{"label":"alpha","count":1},"at":"2026-11-28T09:00:00Z"}"#,
    )
    .unwrap();
    if let Err(error) = symlink_directory(&outside, &dir.join(".lattice")) {
        eprintln!("skipping directory symlink check; symlink unavailable: {error}");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
        return;
    }
    let (code, _, err) = run_in(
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
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("real directory inside the project"), "{err}");
    assert!(!outside.join("records-index.sqlite3").exists());
    assert!(!outside.join("records.lock").exists());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn hard_linked_sqlite_cache_is_refused_by_the_cli() {
    let dir = project("hardlink-cli");
    let cache = dir.join(".lattice/records-index.sqlite3");
    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Item",
            "i-1",
            "--attrs",
            r#"{"label":"alpha","count":1}"#,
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
            "--accelerator",
            "sqlite",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let original = std::fs::read(&cache).unwrap();
    let copy = dir.join(".lattice/records-index-copy.sqlite3");
    std::fs::hard_link(&cache, &copy).unwrap();
    let (code, _, err) = run_in(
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
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("hard link"), "{err}");
    assert_eq!(std::fs::read(&cache).unwrap(), original);
    assert_eq!(std::fs::read(&copy).unwrap(), original);
    let _ = std::fs::remove_file(&copy);
    let _ = std::fs::remove_dir_all(&dir);
}
