//! Tests for JSONL record writes and whole-project validation on the command line.

use std::path::{Path, PathBuf};
use std::process::Command;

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

fn shop_copy(label: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("lattice-record-cli-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the project folder is made");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shop-no-comments.yaml"),
        dir.join("ontology.yaml"),
    )
    .expect("the shop design is copied");
    dir
}

#[test]
fn record_commands_validate_append_and_check_data() {
    let dir = shop_copy("commands");

    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Customer",
            "c-1",
            "--attrs",
            r#"{"name":"Ada","email":"ada@example.org"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let customer_log = dir.join("data/customer.jsonl");
    let original = std::fs::read(&customer_log).expect("the customer event is written");

    let (code, _, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Customer",
            "c-2",
            "--attrs",
            r#"{"name":"Another Ada","email":"ada@example.org"}"#,
        ],
    );
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("unique attribute 'email'"), "{err}");
    assert_eq!(std::fs::read(&customer_log).unwrap(), original);

    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Order",
            "o-1",
            "--attrs",
            r#"{"placed_at":"2026-11-28T09:00:00Z","status":"pending"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir, &["link", "Order", "o-1", "customer", "c-1"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 0, "{out}{err}");

    let (code, out, err) = run_in(&dir, &["unlink", "Order", "o-1", "customer", "c-1"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, _, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 1, "{err}");
    assert!(
        err.contains("missing required relation 'customer'"),
        "{err}"
    );
    let (code, out, err) = run_in(&dir, &["link", "Order", "o-1", "customer", "c-1"]);
    assert_eq!(code, 0, "{out}{err}");

    let (code, out, err) = run_in(&dir, &["delete", "Customer", "c-1"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, _, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 1, "{err}");
    assert!(
        err.contains("points to deleted target 'c-1' in class(es) Customer"),
        "{err}"
    );

    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Customer",
            "c-1",
            "--attrs",
            r#"{"name":"Ada","email":"ada@example.org"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 0, "{out}{err}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_data_reports_a_non_directory_data_path_as_an_io_error() {
    let dir = shop_copy("invalid-data-path");
    std::fs::write(dir.join("data"), "not a directory").expect("the invalid path is made");

    let (code, _, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("data"), "{err}");
    assert!(err.contains("not a directory"), "{err}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn record_cli_reports_argument_errors_and_suggests_the_class_name() {
    let dir = shop_copy("usage-errors");

    let (code, _, err) = run_in(
        &dir,
        &["add", "record", "Customer", "c-1", "--attrs", "{bad json"],
    );
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("invalid JSON attributes object"), "{err}");
    assert!(err.contains("valid JSON object"), "{err}");

    let (code, _, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Custmer",
            "c-1",
            "--attrs",
            r#"{"name":"Ada","email":"ada@example.org"}"#,
        ],
    );
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("did you mean 'Customer'?"), "{err}");

    let (code, _, err) = run_in(&dir, &["add", "record", "Customer", "", "--attrs", "{}"]);
    assert_eq!(code, 2, "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn writes_refuse_missing_deletes_and_relation_changes_on_deleted_sources() {
    let dir = shop_copy("deleted-source");

    let (code, _, err) = run_in(&dir, &["delete", "Customer", "missing"]);
    assert_eq!(code, 1, "{err}");
    assert!(
        err.contains("cannot delete missing record 'Customer:missing'"),
        "{err}"
    );

    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Customer",
            "c-1",
            "--attrs",
            r#"{"name":"Ada","email":"ada@example.org"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Order",
            "o-1",
            "--attrs",
            r#"{"placed_at":"2026-11-28T09:00:00Z","status":"pending"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir, &["delete", "Order", "o-1"]);
    assert_eq!(code, 0, "{out}{err}");

    for operation in ["link", "unlink"] {
        let (code, _, err) = run_in(&dir, &[operation, "Order", "o-1", "customer", "c-1"]);
        assert_eq!(code, 1, "{operation}: {err}");
        assert!(
            err.contains("cannot change relations on deleted record 'Order:o-1'"),
            "{operation}: {err}"
        );
    }

    let (code, _, err) = run_in(&dir, &["delete", "Order", "o-1"]);
    assert_eq!(code, 1, "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_data_errors_include_record_log_path_and_line_and_reject_orphans() {
    let dir = shop_copy("record-diagnostics");
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("customer.jsonl"),
        r#"{"op":"put","class":"Customer","id":"c-1","attrs":{"name":"Ada","email":"ada@example.org","mystery":"x"},"at":"2026-11-28T09:00:00Z"}"#,
    )
    .unwrap();
    let (code, _, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 1, "{err}");
    assert!(
        err.contains(
            "data/customer.jsonl: line 1: record 'Customer:c-1' has unknown attribute 'mystery'"
        ),
        "{err}"
    );

    std::fs::write(data.join("removed_class.jsonl"), "").unwrap();
    let (code, _, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("removed_class.jsonl"), "{err}");
    assert!(err.contains("orphan record log"), "{err}");
    let (code, _, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Product",
            "p-1",
            "--attrs",
            r#"{"sku":"SKU-1","price":1.00}"#,
        ],
    );
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("orphan record log"), "{err}");
    assert!(!data.join("product.jsonl").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn malformed_jsonl_and_hard_linked_lock_return_expected_exit_codes() {
    let dir = shop_copy("io-and-log-codes");
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(dir.join("data/customer.jsonl"), "{not json}\n").unwrap();
    let (code, _, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("line 1"), "{err}");
    assert!(err.contains("customer.jsonl"), "{err}");
    std::fs::remove_file(dir.join("data/customer.jsonl")).unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Product",
            "p-1",
            "--attrs",
            r#"{"sku":"SKU-1","price":1.00}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    std::fs::hard_link(
        dir.join(".lattice/records.lock"),
        dir.join(".lattice/records-copy.lock"),
    )
    .unwrap();
    let (code, _, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("hard link"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_case_only_class_log_name_works_on_case_insensitive_filesystems() {
    let dir = shop_copy("case-only-log-name");
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("Customer.jsonl"),
        r#"{"op":"put","class":"Customer","id":"c-1","attrs":{"name":"Ada","email":"ada@example.org"},"at":"2026-11-28T09:00:00Z"}"#,
    )
    .unwrap();

    let case_insensitive = data.join("customer.jsonl").exists();
    let (code, _, err) = run_in(&dir, &["check-data"]);
    if case_insensitive {
        assert_eq!(code, 0, "{err}");
        let (code, out, err) = run_in(
            &dir,
            &[
                "add",
                "record",
                "Product",
                "p-1",
                "--attrs",
                r#"{"sku":"SKU-1","price":1.00}"#,
            ],
        );
        assert_eq!(code, 0, "{out}{err}");
    } else {
        assert_eq!(code, 1, "{err}");
        assert!(err.contains("differs only by case"), "{err}");
        assert!(err.contains("customer.jsonl"), "{err}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_data_refuses_a_hard_linked_record_log_as_an_io_error() {
    let dir = shop_copy("hard-linked-record-log");
    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Customer",
            "c-1",
            "--attrs",
            r#"{"name":"Ada","email":"ada@example.org"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    std::fs::hard_link(
        dir.join("data/customer.jsonl"),
        dir.join("data/customer-copy.bak"),
    )
    .unwrap();

    let (code, _, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("hard link"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_data_without_records_succeeds_and_timestamp_warnings_do_not_fail_it() {
    let dir = shop_copy("warnings-only");
    let (code, out, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 0, "{out}{err}");

    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("customer.jsonl"),
        concat!(
            r#"{"op":"put","class":"Customer","id":"c-1","attrs":{"name":"Ada","email":"ada@example.org"},"at":"2026-11-28T10:00:00Z"}"#,
            "\n",
            r#"{"op":"put","class":"Customer","id":"c-2","attrs":{"name":"Grace","email":"grace@example.org"},"at":"2026-11-28T09:00:00Z"}"#,
            "\n",
            r#"{"op":"put","class":"Customer","id":"c-3","attrs":{"name":"Katherine","email":"katherine@example.org"},"at":"2026-11-28T09:30:00Z"}"#,
        ),
    )
    .unwrap();
    let (code, out, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(err.contains("line 2"), "{err}");
    assert!(err.contains("line 3"), "{err}");
    assert!(out.contains("Record data is valid"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
