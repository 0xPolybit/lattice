//! Tests for JSONL record writes and whole-project validation on the command line.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::process::Stdio;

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

fn run_in_with_input(dir: &Path, args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the lattice binary runs");
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(input.as_bytes())
        .expect("confirmation is written");
    let output = child.wait_with_output().expect("the command exits");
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

#[cfg(unix)]
fn symlink_directory(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn symlink_directory(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(target, link)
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

#[test]
fn import_csv_maps_columns_keeps_the_id_attribute_and_records_source() {
    let dir = shop_copy("import-csv-map");
    std::fs::write(
        dir.join("customers.csv"),
        "email,display_name,unused\nada@example.org,Ada,ignored\n",
    )
    .unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "customers.csv",
            "--as",
            "Customer",
            "--id-column",
            "email",
            "--map",
            "display_name=name",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Imported 1 row(s) into Customer"), "{out}");
    assert!(
        err.contains("ignored unknown input column 'unused'"),
        "{err}"
    );

    let log = std::fs::read_to_string(dir.join("data/customer.jsonl")).unwrap();
    assert!(log.contains(r#""id":"ada@example.org""#), "{log}");
    assert!(log.contains(r#""name":"Ada""#), "{log}");
    assert!(log.contains("import:customers.csv#row=1"), "{log}");
    let (code, out, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 0, "{out}{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_fail_keeps_the_valid_prefix_and_skip_continues_after_rejected_rows() {
    let csv = "sku,price\nSKU-1,12.50\nSKU-2,not-a-number\nSKU-3,2.00\n";

    let fail_dir = shop_copy("import-fail-prefix");
    std::fs::write(fail_dir.join("products.csv"), csv).unwrap();
    let (code, out, err) = run_in(
        &fail_dir,
        &[
            "import",
            "products.csv",
            "--as",
            "Product",
            "--id-column",
            "sku",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("Imported 1 row(s) into Product"), "{out}");
    assert!(err.contains("row 2"), "{err}");
    let log = std::fs::read_to_string(fail_dir.join("data/product.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    let (code, out, err) = run_in(&fail_dir, &["check-data"]);
    assert_eq!(code, 0, "{out}{err}");
    let _ = std::fs::remove_dir_all(&fail_dir);

    let skip_dir = shop_copy("import-skip-rows");
    std::fs::write(skip_dir.join("products.csv"), csv).unwrap();
    let (code, out, err) = run_in(
        &skip_dir,
        &[
            "import",
            "products.csv",
            "--as",
            "Product",
            "--id-column",
            "sku",
            "--on-error",
            "skip",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("Imported 2 row(s) into Product"), "{out}");
    assert!(out.contains("rejected 1 row(s)"), "{out}");
    assert!(err.contains("row 2"), "{err}");
    let log = std::fs::read_to_string(skip_dir.join("data/product.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 2, "{log}");
    assert!(log.contains("SKU-1") && log.contains("SKU-3"), "{log}");
    let (code, out, err) = run_in(&skip_dir, &["check-data"]);
    assert_eq!(code, 0, "{out}{err}");
    let _ = std::fs::remove_dir_all(&skip_dir);
}

#[test]
fn import_json_keeps_complete_rows_before_a_structural_parse_error() {
    let dir = shop_copy("import-json-prefix");
    std::fs::write(
        dir.join("products.json"),
        r#"[{"id":"SKU-1","sku":"SKU-1","price":12.50},{"id":,"sku":"SKU-2"}]"#,
    )
    .unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "products.json",
            "--as",
            "Product",
            "--id-column",
            "id",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("Imported 1 row(s) into Product"), "{out}");
    assert!(err.contains("invalid JSON array"), "{err}");
    let log = std::fs::read_to_string(dir.join("data/product.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_json_parse_error_keeps_prefix_when_a_mapped_source_is_also_missing() {
    let dir = shop_copy("import-json-prefix-missing-map");
    std::fs::write(
        dir.join("products.json"),
        r#"[{"id":"SKU-1","sku":"SKU-1","price":12.50},{"id":,"sku":"SKU-2"}]"#,
    )
    .unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "products.json",
            "--as",
            "Product",
            "--id-column",
            "id",
            "--map",
            "external_sku=sku",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("Imported 1 row(s) into Product"), "{out}");
    assert!(err.contains("invalid JSON array"), "{err}");
    assert!(!err.contains("no input field for mapped column"), "{err}");
    let log = std::fs::read_to_string(dir.join("data/product.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.contains("SKU-1"), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_rejects_an_arbitrary_precision_json_number_as_a_row() {
    let dir = shop_copy("import-json-large-number-row");
    std::fs::write(
        dir.join("products.json"),
        "[123456789012345678901234567890123456789012345678901234567890]",
    )
    .unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "products.json",
            "--as",
            "Product",
            "--id-column",
            "id",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        err.contains("each JSON array item must be an object"),
        "{err}"
    );
    assert!(!dir.join("data/product.jsonl").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_distinguishes_reserved_looking_json_objects_from_numbers() {
    let object_dir = shop_copy("import-json-private-number-object");
    std::fs::write(
        object_dir.join("rows.json"),
        r#"[{"$serde_json::private::Number":"p-1"}]"#,
    )
    .unwrap();
    let (code, out, err) = run_in(
        &object_dir,
        &[
            "import",
            "rows.json",
            "--as",
            "Product",
            "--id-column",
            "$serde_json::private::Number",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let log = std::fs::read_to_string(object_dir.join("data/product.jsonl")).unwrap();
    assert!(log.contains(r#""id":"p-1""#), "{log}");
    let _ = std::fs::remove_dir_all(&object_dir);

    let nested_dir = shop_copy("import-json-nested-private-number-object");
    std::fs::write(
        nested_dir.join("rows.json"),
        r#"[{"id":"p-1","sku":"SKU-1","price":{"$serde_json::private::Number":"12.50"}}]"#,
    )
    .unwrap();
    let (code, out, err) = run_in(
        &nested_dir,
        &[
            "import",
            "rows.json",
            "--as",
            "Product",
            "--id-column",
            "id",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        err.contains("attribute 'price' must be a JSON number"),
        "{err}"
    );
    assert!(!nested_dir.join("data/product.jsonl").exists());
    let _ = std::fs::remove_dir_all(&nested_dir);
}

#[test]
fn import_unterminated_csv_quote_preserves_only_complete_rows() {
    let dir = shop_copy("import-unclosed-csv-quote");
    std::fs::write(
        dir.join("customers.csv"),
        "email,name\nc1@example.org,Ada\nc2@example.org,\"Unclosed\nc3@example.org,Carroll\n",
    )
    .unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "customers.csv",
            "--as",
            "Customer",
            "--id-column",
            "email",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("Imported 1 row(s)"), "{out}");
    assert!(err.contains("unterminated quoted field"), "{err}");
    let log = std::fs::read_to_string(dir.join("data/customer.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.contains("c1@example.org"), "{log}");
    assert!(!log.contains("c2@example.org"), "{log}");
    assert!(!log.contains("c3@example.org"), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_unterminated_csv_quote_with_lone_cr_preserves_complete_rows() {
    let dir = shop_copy("import-unclosed-csv-lone-cr");
    std::fs::write(
        dir.join("customers.csv"),
        "email,name\rc1@example.org,Ada\rc2@example.org,\"Unclosed\rc3@example.org,Carroll\r",
    )
    .unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "customers.csv",
            "--as",
            "Customer",
            "--id-column",
            "email",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("Imported 1 row(s)"), "{out}");
    assert!(
        err.contains("unterminated quoted field in CSV record"),
        "{err}"
    );
    assert!(err.contains("row 2"), "{err}");
    let log = std::fs::read_to_string(dir.join("data/customer.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.contains("c1@example.org"), "{log}");
    assert!(!log.contains("c2@example.org"), "{log}");
    assert!(!log.contains("c3@example.org"), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_csv_quote_scan_handles_bom_and_quoted_multiline_headers() {
    let bom_dir = shop_copy("import-csv-bom-quoted-header");
    std::fs::write(
        bom_dir.join("customers.csv"),
        "\u{feff}\"unused,\",email,name\r\n\"ignored, value\",ada@example.org,Ada\r\n",
    )
    .unwrap();
    let (code, out, err) = run_in(
        &bom_dir,
        &[
            "import",
            "customers.csv",
            "--as",
            "Customer",
            "--id-column",
            "email",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Imported 1 row(s)"), "{out}");
    let _ = std::fs::remove_dir_all(&bom_dir);

    let multiline_dir = shop_copy("import-csv-multiline-header-lone-cr");
    std::fs::write(
        multiline_dir.join("customers.csv"),
        "\"unused\rheader\",email,name\runused,c1@example.org,Ada\runused,c2@example.org,\"Unclosed\runused,c3@example.org,Carroll\r",
    )
    .unwrap();
    let (code, out, err) = run_in(
        &multiline_dir,
        &[
            "import",
            "customers.csv",
            "--as",
            "Customer",
            "--id-column",
            "email",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("Imported 1 row(s)"), "{out}");
    assert!(err.contains("row 2"), "{err}");
    assert!(err.contains("unterminated quoted field"), "{err}");
    let _ = std::fs::remove_dir_all(&multiline_dir);
}

#[test]
fn import_csv_rejects_text_after_a_closing_quote_and_keeps_the_prefix() {
    let dir = shop_copy("import-csv-text-after-quote");
    std::fs::write(
        dir.join("customers.csv"),
        "email,name\nc1@example.org,Ada\nc2@example.org,\"Grace\"unexpected\nc3@example.org,Carroll\n",
    )
    .unwrap();
    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "customers.csv",
            "--as",
            "Customer",
            "--id-column",
            "email",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("Imported 1 row(s)"), "{out}");
    assert!(
        err.contains("unexpected text after a closing quote"),
        "{err}"
    );
    assert!(err.contains("row 2"), "{err}");
    let log = std::fs::read_to_string(dir.join("data/customer.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.contains("c1@example.org"), "{log}");
    assert!(!log.contains("c2@example.org"), "{log}");
    assert!(!log.contains("c3@example.org"), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_rejects_duplicate_json_keys_but_keeps_complete_prefix() {
    let dir = shop_copy("import-duplicate-json-key");
    std::fs::write(
        dir.join("products.json"),
        r#"[{"id":"p-1","sku":"SKU-1","price":12.50},{"id":"p-2","sku":"FIRST","sku":"SECOND","price":8.00}]"#,
    )
    .unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "products.json",
            "--as",
            "Product",
            "--id-column",
            "id",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("Imported 1 row(s)"), "{out}");
    assert!(err.contains("duplicate JSON key 'sku'"), "{err}");
    let log = std::fs::read_to_string(dir.join("data/product.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.contains("p-1"), "{log}");
    assert!(!log.contains("p-2"), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_csv_structural_error_keeps_complete_rows_before_it() {
    let dir = shop_copy("import-ragged-csv-prefix");
    std::fs::write(
        dir.join("customers.csv"),
        "email,name\nc1@example.org,Ada\nc2@example.org,Grace,unexpected\n",
    )
    .unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "customers.csv",
            "--as",
            "Customer",
            "--id-column",
            "email",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("Imported 1 row(s)"), "{out}");
    assert!(err.contains("invalid CSV input"), "{err}");
    let log = std::fs::read_to_string(dir.join("data/customer.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.contains("c1@example.org"), "{log}");
    assert!(!log.contains("c2@example.org"), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_rejects_mapping_collisions_and_requires_json_mapping_sources() {
    let csv_dir = shop_copy("import-map-collision-csv");
    std::fs::write(
        csv_dir.join("customers.csv"),
        "email,name,display_name\nada@example.org,DIRECT,MAPPED\n",
    )
    .unwrap();
    let (code, _, err) = run_in(
        &csv_dir,
        &[
            "import",
            "customers.csv",
            "--as",
            "Customer",
            "--id-column",
            "email",
            "--map",
            "display_name=name",
        ],
    );
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("both provide attribute 'name'"), "{err}");
    assert!(!csv_dir.join("data/customer.jsonl").exists());
    let _ = std::fs::remove_dir_all(&csv_dir);

    let json_collision_dir = shop_copy("import-map-collision-json");
    std::fs::write(
        json_collision_dir.join("customers.json"),
        r#"[{"email":"ada@example.org","name":"DIRECT","display_name":"MAPPED"}]"#,
    )
    .unwrap();
    let (code, _, err) = run_in(
        &json_collision_dir,
        &[
            "import",
            "customers.json",
            "--as",
            "Customer",
            "--id-column",
            "email",
            "--map",
            "display_name=name",
        ],
    );
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("both provide attribute 'name'"), "{err}");
    assert!(!json_collision_dir.join("data/customer.jsonl").exists());
    let _ = std::fs::remove_dir_all(&json_collision_dir);

    let json_dir = shop_copy("import-map-source-json");
    std::fs::write(
        json_dir.join("customers.json"),
        r#"[{"email":"ada@example.org","name":"Ada"}]"#,
    )
    .unwrap();
    let (code, out, err) = run_in(
        &json_dir,
        &[
            "import",
            "customers.json",
            "--as",
            "Customer",
            "--id-column",
            "email",
            "--map",
            "display_name=name",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        err.contains("no input field for mapped column 'display_name'"),
        "{err}"
    );
    assert!(!json_dir.join("data/customer.jsonl").exists());
    let _ = std::fs::remove_dir_all(&json_dir);
}

#[test]
fn import_retains_an_id_attribute_when_mapping_that_column_elsewhere() {
    let dir = shop_copy("import-map-id-retention");
    std::fs::write(
        dir.join("customers.json"),
        r#"[{"email":"ada@example.org"}]"#,
    )
    .unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "customers.json",
            "--as",
            "Customer",
            "--id-column",
            "email",
            "--map",
            "email=name",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let log = std::fs::read_to_string(dir.join("data/customer.jsonl")).unwrap();
    assert!(log.contains(r#""email":"ada@example.org""#), "{log}");
    assert!(log.contains(r#""name":"ada@example.org""#), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_can_revive_a_record_and_link_its_self_relation_atomically() {
    let dir = shop_copy("import-revive-self-link");
    std::fs::write(
        dir.join("ontology.yaml"),
        "name: nodes\nversion: 0.1.0\nclasses:\n  Node:\n    attributes:\n      name: {type: string, required: true}\n    relations:\n      parent: {to: Node}\n",
    )
    .unwrap();
    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Node",
            "n-1",
            "--attrs",
            r#"{"name":"Root"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir, &["delete", "Node", "n-1"]);
    assert_eq!(code, 0, "{out}{err}");
    std::fs::write(dir.join("nodes.csv"), "id,name,parent\nn-1,Root,n-1\n").unwrap();

    let (code, out, err) = run_in(
        &dir,
        &["import", "nodes.csv", "--as", "Node", "--id-column", "id"],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 0, "{out}{err}");
    let _ = std::fs::remove_dir_all(&dir);

    let ambiguous_dir = shop_copy("import-revive-ambiguous-self-link");
    std::fs::write(
        ambiguous_dir.join("ontology.yaml"),
        "name: nodes\nversion: 0.1.0\nclasses:\n  Node:\n    attributes:\n      name: {type: string, required: true}\n    relations:\n      parent: {to: Node}\n  Child:\n    is_a: Node\n",
    )
    .unwrap();
    let (code, out, err) = run_in(
        &ambiguous_dir,
        &[
            "add",
            "record",
            "Child",
            "x",
            "--attrs",
            r#"{"name":"Existing child"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    std::fs::write(
        ambiguous_dir.join("nodes.csv"),
        "id,name,parent\nx,Node,x\n",
    )
    .unwrap();
    let (code, _, err) = run_in(
        &ambiguous_dir,
        &["import", "nodes.csv", "--as", "Node", "--id-column", "id"],
    );
    assert_eq!(code, 1, "{err}");
    assert!(
        err.contains("ambiguous across classes Child, Node"),
        "{err}"
    );
    assert!(!ambiguous_dir.join("data/node.jsonl").exists());
    let (code, out, err) = run_in(&ambiguous_dir, &["check-data"]);
    assert_eq!(code, 0, "{out}{err}");
    let _ = std::fs::remove_dir_all(&ambiguous_dir);
}

#[test]
fn import_self_link_reports_the_pending_source_as_the_wrong_target_class() {
    let dir = shop_copy("import-self-link-wrong-class");
    std::fs::write(
        dir.join("ontology.yaml"),
        "name: nodes\nversion: 0.1.0\nclasses:\n  Person:\n    attributes:\n      name: {type: string}\n  Node:\n    attributes:\n      name: {type: string}\n    relations:\n      parent: {to: Person}\n",
    )
    .unwrap();
    std::fs::write(dir.join("nodes.csv"), "id,name,parent\nx,Node,x\n").unwrap();

    let (code, out, err) = run_in(
        &dir,
        &["import", "nodes.csv", "--as", "Node", "--id-column", "id"],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("expects 'Person:x'"), "{err}");
    assert!(err.contains("exists as 'Node'"), "{err}");
    assert!(!dir.join("data/node.jsonl").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_read_error_does_not_create_a_record_log() {
    let dir = shop_copy("import-input-read-error");
    let (code, _, err) = run_in(
        &dir,
        &[
            "import",
            "missing.csv",
            "--as",
            "Product",
            "--id-column",
            "sku",
        ],
    );
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("cannot read missing.csv"), "{err}");
    assert!(!dir.join("data/product.jsonl").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_refuses_read_only_logs_on_all_platforms() {
    let dir = shop_copy("import-read-only-log");
    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Product",
            "p-1",
            "--attrs",
            r#"{"sku":"SKU-1","price":12.50}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let log_path = dir.join("data/product.jsonl");
    let original = std::fs::read(&log_path).unwrap();
    let original_permissions = std::fs::metadata(&log_path).unwrap().permissions();
    let mut readonly_permissions = original_permissions.clone();
    readonly_permissions.set_readonly(true);
    std::fs::set_permissions(&log_path, readonly_permissions).unwrap();
    std::fs::write(dir.join("products.csv"), "sku,price\nSKU-2,8.00\n").unwrap();

    let (code, _, err) = run_in(
        &dir,
        &[
            "import",
            "products.csv",
            "--as",
            "Product",
            "--id-column",
            "sku",
        ],
    );
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("read-only"), "{err}");
    assert_eq!(std::fs::read(&log_path).unwrap(), original);
    std::fs::set_permissions(&log_path, original_permissions).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(unix, windows))]
#[test]
fn import_refuses_a_symlinked_data_directory() {
    let dir = shop_copy("import-symlinked-data");
    let outside = std::env::temp_dir().join(format!(
        "lattice-record-cli-{}-import-outside",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&outside);
    std::fs::create_dir_all(&outside).unwrap();
    if let Err(error) = symlink_directory(&outside, &dir.join("data")) {
        eprintln!("skipping directory symlink check; symlink unavailable: {error}");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
        return;
    }
    std::fs::write(dir.join("products.csv"), "sku,price\nSKU-1,12.50\n").unwrap();

    let (code, _, err) = run_in(
        &dir,
        &[
            "import",
            "products.csv",
            "--as",
            "Product",
            "--id-column",
            "sku",
        ],
    );
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("symbolic link"), "{err}");
    assert!(!outside.join("product.jsonl").exists());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

#[cfg(any(unix, windows))]
#[test]
fn import_refuses_a_symlinked_lattice_directory() {
    let dir = shop_copy("import-symlinked-control");
    let outside = std::env::temp_dir().join(format!(
        "lattice-record-cli-{}-import-control-outside",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&outside);
    std::fs::create_dir_all(&outside).unwrap();
    if let Err(error) = symlink_directory(&outside, &dir.join(".lattice")) {
        eprintln!("skipping directory symlink check; symlink unavailable: {error}");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
        return;
    }
    std::fs::write(dir.join("products.csv"), "sku,price\nSKU-1,12.50\n").unwrap();

    let (code, _, err) = run_in(
        &dir,
        &[
            "import",
            "products.csv",
            "--as",
            "Product",
            "--id-column",
            "sku",
        ],
    );
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("real directory inside the project"), "{err}");
    assert!(!outside.join("records.lock").exists());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn import_accepts_a_json_utf8_bom() {
    let dir = shop_copy("import-json-bom");
    let mut input = vec![0xef, 0xbb, 0xbf];
    input.extend_from_slice(br#"[{"id":"SKU-1","sku":"SKU-1","price":12.50}]"#);
    std::fs::write(dir.join("products.json"), input).unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "products.json",
            "--as",
            "Product",
            "--id-column",
            "id",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_builds_single_and_many_relation_links_and_appends_to_existing_log() {
    let dir = shop_copy("import-relations");
    for (class, id, attrs) in [
        (
            "Customer",
            "c-1",
            r#"{"name":"Ada","email":"ada@example.org"}"#,
        ),
        ("Product", "SKU-1", r#"{"sku":"SKU-1","price":12.50}"#),
        ("Product", "SKU-2", r#"{"sku":"SKU-2","price":8.00}"#),
    ] {
        let (code, out, err) = run_in(&dir, &["add", "record", class, id, "--attrs", attrs]);
        assert_eq!(code, 0, "{out}{err}");
    }

    let csv = dir.join("orders.csv");
    std::fs::write(
        &csv,
        "id,placed_at,status,customer,items\nO-1,2026-12-03T10:00:00Z,pending,c-1,\"[\"\"SKU-1\"\",\"\"SKU-2\"\"]\"\n",
    )
    .unwrap();
    let args = ["import", "orders.csv", "--as", "Order", "--id-column", "id"];
    let (code, out, err) = run_in(&dir, &args);
    assert_eq!(code, 0, "{out}{err}");
    let log = std::fs::read_to_string(dir.join("data/order.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 4, "{log}");
    let original_prefix = std::fs::read(dir.join("data/order.jsonl")).unwrap();
    assert!(log.contains(r#""relation":"customer""#), "{log}");
    assert!(log.contains(r#""relation":"items""#), "{log}");
    assert!(log.contains(r#""to":"c-1""#), "{log}");
    assert!(log.contains(r#""to":"SKU-1""#), "{log}");
    assert!(log.contains(r#""to":"SKU-2""#), "{log}");

    std::fs::write(
        &csv,
        "id,placed_at,status,customer,items\nO-2,2026-12-03T11:00:00Z,pending,c-1,\"[\"\"SKU-1\"\"]\"\n",
    )
    .unwrap();
    let (code, out, err) = run_in(&dir, &args);
    assert_eq!(code, 0, "{out}{err}");
    let final_bytes = std::fs::read(dir.join("data/order.jsonl")).unwrap();
    assert!(final_bytes.starts_with(&original_prefix));
    let log = String::from_utf8(final_bytes).unwrap();
    assert_eq!(log.lines().count(), 7, "{log}");
    let (code, out, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 0, "{out}{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn first_use_import_and_record_append_serialize_without_losing_either_write() {
    let dir = shop_copy("import-and-append-first-use-race");
    assert!(!dir.join(".lattice").exists());
    assert!(!dir.join("data").exists());
    std::fs::write(
        dir.join("customers.csv"),
        "email,name\nimport@example.org,Imported\n",
    )
    .unwrap();

    let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
    let import_dir = dir.clone();
    let import_barrier = barrier.clone();
    let import = std::thread::spawn(move || {
        import_barrier.wait();
        run_in(
            &import_dir,
            &[
                "import",
                "customers.csv",
                "--as",
                "Customer",
                "--id-column",
                "email",
            ],
        )
    });
    let append_dir = dir.clone();
    let append_barrier = barrier.clone();
    let append = std::thread::spawn(move || {
        append_barrier.wait();
        run_in(
            &append_dir,
            &[
                "add",
                "record",
                "Customer",
                "c-cli",
                "--attrs",
                r#"{"name":"CLI","email":"cli@example.org"}"#,
            ],
        )
    });
    barrier.wait();
    let (import_code, import_out, import_err) = import.join().unwrap();
    let (append_code, append_out, append_err) = append.join().unwrap();
    assert_eq!(import_code, 0, "{import_out}{import_err}");
    assert_eq!(append_code, 0, "{append_out}{append_err}");

    let log = std::fs::read_to_string(dir.join("data/customer.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 2, "{log}");
    assert!(log.contains("import@example.org"), "{log}");
    assert!(log.contains("cli@example.org"), "{log}");
    let (code, out, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 0, "{out}{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_uses_a_bounded_temporary_name_for_a_long_class_log() {
    let dir = shop_copy("import-long-class-log-name");
    let class_name = format!("A{}", "a".repeat(235));
    let schema = format!(
        "name: long\nversion: 0.1.0\nclasses:\n  {class_name}:\n    attributes:\n      name: {{type: string}}\n"
    );
    std::fs::write(dir.join("ontology.yaml"), schema).unwrap();
    std::fs::write(dir.join("records.csv"), "id,name\nr-1,Long\n").unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "records.csv",
            "--as",
            &class_name,
            "--id-column",
            "id",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Imported 1 row(s)"), "{out}");
    let logs = std::fs::read_dir(dir.join("data"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    assert_eq!(logs.len(), 1, "{logs:?}");
    assert!(std::fs::read_to_string(&logs[0]).unwrap().contains("r-1"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rejected_import_row_does_not_publish_its_put_before_a_bad_relation() {
    let dir = shop_copy("import-row-atomicity");
    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Customer",
            "c-deleted",
            "--attrs",
            r#"{"name":"Ada","email":"ada@example.org"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir, &["delete", "Customer", "c-deleted"]);
    assert_eq!(code, 0, "{out}{err}");

    std::fs::write(
        dir.join("orders.csv"),
        "id,placed_at,status,customer\nO-1,2026-12-03T10:00:00Z,pending,c-deleted\n",
    )
    .unwrap();
    let (code, out, err) = run_in(
        &dir,
        &["import", "orders.csv", "--as", "Order", "--id-column", "id"],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("deleted target"), "{err}");
    assert!(!dir.join("data/order.jsonl").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_unique_validation_includes_prior_rows_in_the_same_batch() {
    let dir = shop_copy("import-in-batch-unique");
    std::fs::write(
        dir.join("products.csv"),
        "id,sku,price\np-1,SKU-1,12.50\np-2,SKU-1,8.00\n",
    )
    .unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "products.csv",
            "--as",
            "Product",
            "--id-column",
            "id",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("unique attribute 'sku'"), "{err}");
    let log = std::fs::read_to_string(dir.join("data/product.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.contains("p-1"), "{log}");
    assert!(!log.contains("p-2"), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn query_filters_follows_targets_and_renders_json_and_csv() {
    let dir = shop_copy("query-formats");
    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Customer",
            "c-1",
            "--attrs",
            r#"{"name":"Ada Lovelace","email":"ada@example.org"}"#,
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
    let (code, out, err) = run_in(&dir, &["link", "Order", "o-1", "customer", "c-1"]);
    assert_eq!(code, 0, "{out}{err}");

    let (code, out, err) = run_in(
        &dir,
        &[
            "query",
            "Order",
            "--where",
            "status=pending",
            "--follow",
            "customer",
            "--format",
            "json",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["id"], "o-1");
    assert_eq!(rows[0]["followed"]["customer"][0]["id"], "c-1");
    assert_eq!(
        rows[0]["followed"]["customer"][0]["attrs"]["name"],
        "Ada Lovelace"
    );

    let (code, out, err) = run_in(
        &dir,
        &[
            "query",
            "Order",
            "--where",
            "placed_at>=2026-11-01T00:00:00Z",
            "--as-of",
            "2000-01-01T00:00:00Z",
            "--format",
            "csv",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let mut csv = csv::Reader::from_reader(out.as_bytes());
    assert!(csv
        .headers()
        .unwrap()
        .iter()
        .any(|header| header == "followed"));
    assert_eq!(csv.records().count(), 0);

    let (code, _, err) = run_in(&dir, &["query", "Order", "--where", "missing=x"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("unknown attribute 'missing'"), "{err}");

    let (code, _, err) = run_in(&dir, &["query", "Order", "--as-of", "2026-01-15"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("expected RFC 3339"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn query_and_forget_help_explain_their_positional_arguments() {
    let dir = shop_copy("record-command-help");
    let (code, out, err) = run_in(&dir, &["query", "--help"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Class to search, such as Order"), "{out}");
    assert!(out.contains("RFC 3339 time"), "{out}");

    let (code, out, err) = run_in(&dir, &["forget", "--help"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Class that contains the record"), "{out}");
    assert!(out.contains("Record ID within that class"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn imported_records_round_trip_through_query_json_and_csv_exports() {
    let dir = shop_copy("import-query-export-round-trip");
    std::fs::write(
        dir.join("customers.json"),
        r#"[{"email":"ada@example.org","name":"Ada Lovelace"}]"#,
    )
    .unwrap();

    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "customers.json",
            "--as",
            "Customer",
            "--id-column",
            "email",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 0, "{out}{err}");

    let (code, json, err) = run_in(
        &dir,
        &[
            "query", "Customer", "--where", "name~Ada", "--format", "json",
        ],
    );
    assert_eq!(code, 0, "{json}{err}");
    let records: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(records[0]["id"], "ada@example.org");
    assert_eq!(records[0]["attrs"]["name"], "Ada Lovelace");
    assert_eq!(records[0]["attrs"]["email"], "ada@example.org");
    assert_eq!(records[0]["source"], "import:customers.json#row=1");

    let (code, csv_text, err) = run_in(&dir, &["query", "Customer", "--format", "csv"]);
    assert_eq!(code, 0, "{csv_text}{err}");
    let mut csv = csv::Reader::from_reader(csv_text.as_bytes());
    let headers = csv.headers().unwrap().clone();
    let row = csv.records().next().unwrap().unwrap();
    let attrs_index = headers.iter().position(|header| header == "attrs").unwrap();
    let source_index = headers
        .iter()
        .position(|header| header == "source")
        .unwrap();
    let attrs: serde_json::Value = serde_json::from_str(&row[attrs_index]).unwrap();
    assert_eq!(attrs["name"], "Ada Lovelace");
    assert_eq!(&row[source_index], "import:customers.json#row=1");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn query_table_escapes_control_characters_in_record_ids() {
    let dir = shop_copy("query-table-control-id");
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(
        dir.join("data/customer.jsonl"),
        r#"{"op":"put","class":"Customer","id":"line\tbreak\nnext","attrs":{"name":"Ada","email":"ada@example.org"},"at":"2026-11-28T09:00:00Z"}"#,
    )
    .unwrap();

    let (code, out, err) = run_in(&dir, &["query", "Customer"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains(r"line\tbreak\nnext"), "{out:?}");
    assert_eq!(out.lines().count(), 2, "{out:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn forget_confirms_lists_the_file_and_removes_only_the_selected_record_history() {
    let dir = shop_copy("forget");
    for (id, name, email) in [
        ("c-1", "Ada", "ada@example.org"),
        ("c-2", "Grace", "grace@example.org"),
    ] {
        let (code, out, err) = run_in(
            &dir,
            &[
                "add",
                "record",
                "Customer",
                id,
                "--attrs",
                &format!(r#"{{"name":"{name}","email":"{email}"}}"#),
            ],
        );
        assert_eq!(code, 0, "{out}{err}");
    }
    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Customer",
            "c-1",
            "--attrs",
            r#"{"name":"Ada Byron"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let log = dir.join("data/customer.jsonl");
    let original = std::fs::read(&log).unwrap();

    let (code, out, err) = run_in_with_input(&dir, &["forget", "Customer", "c-1"], "n\n");
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("Files to change: data/customer.jsonl"),
        "{out}"
    );
    assert!(out.contains("Canceled."), "{out}");
    assert_eq!(std::fs::read(&log).unwrap(), original);

    // A waiting suggestion that names the record goes too.
    let proposals = dir.join(".lattice/proposals");
    std::fs::create_dir_all(&proposals).unwrap();
    for (file, id) in [("1-1.json", "c-1"), ("1-2.json", "c-2")] {
        let text = format!(
            r#"{{"id":"{}","summary":"x","changes":[{{"op":"delete_record","class":"Customer","id":"{id}"}}]}}"#,
            file.trim_end_matches(".json")
        );
        std::fs::write(proposals.join(file), text).unwrap();
    }

    // A malformed suggestion must not cause a different suggestion to be removed.
    let mismatched = std::fs::read_to_string(proposals.join("1-1.json"))
        .unwrap()
        .replace("1-1", "1-2");
    std::fs::write(proposals.join("1-3.json"), mismatched).unwrap();
    let (code, out, err) = run_in(&dir, &["forget", "Customer", "c-1", "--yes"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("removed 2 operation(s)"), "{out}");
    assert!(!proposals.join("1-1.json").exists());
    assert!(proposals.join("1-2.json").exists());
    assert!(!proposals.join("1-3.json").exists());
    let remaining = std::fs::read_to_string(&log).unwrap();
    assert!(!remaining.contains("c-1"), "{remaining}");
    assert!(remaining.contains("c-2"), "{remaining}");
    let (code, out, err) = run_in(&dir, &["check-data"]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run_in(&dir, &["query", "Customer", "--format", "json"]);
    assert_eq!(code, 0, "{out}{err}");
    let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["id"], "c-2");

    let before_missing = std::fs::read(&log).unwrap();
    let (code, _, err) = run_in(&dir, &["forget", "Customer", "missing", "--yes"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("does not exist"), "{err}");
    assert_eq!(std::fs::read(&log).unwrap(), before_missing);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_unique_checks_follow_records_that_change_or_already_exist() {
    let dir = shop_copy("import-unique-index");
    let (code, out, err) = run_in(
        &dir,
        &[
            "add",
            "record",
            "Customer",
            "c-1",
            "--attrs",
            r#"{"name":"Ada Lovelace","email":"ada@example.org"}"#,
        ],
    );
    assert_eq!(code, 0, "{out}{err}");

    // c-1 gives up ada@example.org, so c-2 may take it in the same batch.
    std::fs::write(
        dir.join("customers.csv"),
        "id,name,email\nc-1,Ada,grace@example.org\nc-2,Grace,ada@example.org\n",
    )
    .unwrap();
    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "customers.csv",
            "--as",
            "Customer",
            "--id-column",
            "id",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");

    // grace@example.org is now held by c-1, so a new record cannot take it.
    std::fs::write(
        dir.join("more.csv"),
        "id,name,email\nc-3,Hopper,grace@example.org\n",
    )
    .unwrap();
    let (code, out, err) = run_in(
        &dir,
        &[
            "import",
            "more.csv",
            "--as",
            "Customer",
            "--id-column",
            "id",
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("unique attribute 'email'"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_misspelled_name_is_answered_with_the_likely_one() {
    let dir = shop_copy("typos");
    for (args, hint) in [
        (&["query", "Ordr"][..], "did you mean 'Order'?"),
        (
            &["query", "Order", "--where", "stats=paid"][..],
            "did you mean 'status'?",
        ),
        (
            &["query", "Order", "--follow", "custmer"][..],
            "did you mean 'customer'?",
        ),
        (
            &["show-record", "Ordr", "ord-100"][..],
            "did you mean 'Order'?",
        ),
        (
            &["import", "x.csv", "--as", "Ordr", "--id-column", "id"][..],
            "did you mean 'Order'?",
        ),
    ] {
        let (code, _, err) = run_in(&dir, args);
        assert_ne!(code, 0, "{args:?}");
        assert!(err.contains(hint), "{args:?}: {err}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
