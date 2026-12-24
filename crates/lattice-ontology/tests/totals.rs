use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{json, Value};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A copy of the shop example. Pending `ord-100` holds two books, and shipped `ord-101` a notebook.
struct Shop(PathBuf);

impl Shop {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "lattice-totals-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("data")).unwrap();
        let shop = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/shop");
        for file in [
            "ontology.yaml",
            "data/customer.jsonl",
            "data/order.jsonl",
            "data/product.jsonl",
        ] {
            std::fs::copy(shop.join(file), path.join(file)).unwrap();
        }
        Self(path)
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("lattice runs");
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).into_owned()
                + &String::from_utf8_lossy(&output.stderr),
        )
    }

    fn query(&self, args: &[&str]) -> Value {
        let mut all = vec!["query", "Order", "--format", "json"];
        all.extend(args);
        let (code, text) = self.run(&all);
        assert_eq!(code, 0, "{text}");
        serde_json::from_str(&text).unwrap()
    }

    /// Runs one saved question, and says whether it passed.
    fn test(&self, query: Value, expected: Value) -> bool {
        let suite = json!({"questions": [{"question": "Q", "query": query, "expected": expected}]});
        std::fs::write(
            self.0.join("competency-questions.json"),
            serde_json::to_string(&suite).unwrap(),
        )
        .unwrap();
        self.run(&["test"]).0 == 0
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn totals_read_linked_records_and_group_them() {
    let shop = Shop::new();
    assert_eq!(
        shop.query(&[
            "--total",
            "count",
            "--total",
            "sum:items.price",
            "--group-by",
            "status"
        ]),
        json!([
            {"group": {"status": "pending"}, "totals": {"count": 1, "sum:items.price": 28.45}},
            {"group": {"status": "shipped"}, "totals": {"count": 1, "sum:items.price": 4}}
        ])
    );
    assert_eq!(
        shop.query(&["--total", "min:placed_at", "--group-by", "placed_at:month"]),
        json!([{"group": {"placed_at:month": "2026-12"}, "totals": {"min:placed_at": "2026-12-01T10:05:00Z"}}])
    );
    let (code, text) = shop.run(&["query", "Order", "--group-by", "customer.name"]);
    assert_eq!(
        (code, text.as_str()),
        (
            0,
            "customer.name\tcount\nAda Lovelace\t1\nGrace Hopper\t1\n"
        )
    );
}

#[test]
fn records_without_a_value_are_a_group_and_nothing_matching_is_zero() {
    let shop = Shop::new();
    let added = [
        "add",
        "record",
        "Order",
        "ord-102",
        "--attrs",
        r#"{"status":"paid"}"#,
    ];
    assert_eq!(shop.run(&added).0, 0);
    let rows = shop.query(&["--group-by", "customer.name"]);
    assert_eq!(rows[0]["group"], json!({"customer.name": null}));
    assert_eq!(
        shop.query(&[
            "--where",
            "status=cancelled",
            "--total",
            "count",
            "--total",
            "sum:items.price",
            "--total",
            "average:items.price",
        ]),
        json!([{"group": {}, "totals": {"count": 0, "sum:items.price": 0, "average:items.price": null}}])
    );
}

#[test]
fn filters_can_go_through_relations() {
    let shop = Shop::new();
    let ids = |rows: Value| -> Vec<String> {
        let rows = rows.as_array().unwrap().iter();
        rows.map(|row| row["id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        ids(shop.query(&["--where", "customer.name~Ada"])),
        ["ord-100"]
    );
    // One matching product is enough, and an ordinary filter still applies with it.
    assert_eq!(ids(shop.query(&["--where", "items.price>10"])), ["ord-100"]);
    assert_eq!(
        ids(shop.query(&["--where", "items.price>1", "--where", "status=shipped"])),
        ["ord-101"]
    );
}

#[test]
fn a_record_id_works_like_an_attribute() {
    let shop = Shop::new();
    let ids = |filters: &[&str]| -> Vec<Value> {
        let mut args = Vec::new();
        for filter in filters {
            args.extend(["--where", filter]);
        }
        let rows = shop.query(&args);
        let rows = rows.as_array().unwrap().iter();
        rows.map(|row| row["id"].clone()).collect()
    };
    // An equal filter is answered from the index, and the others by reading the records.
    assert_eq!(ids(&["id=ord-101"]), ["ord-101"]);
    assert_eq!(ids(&["id=ord-101", "status=pending"]), [""; 0]);
    assert_eq!(ids(&["id=ord-999"]), [""; 0]);
    assert_eq!(ids(&["id~100"]), ["ord-100"]);
    assert_eq!(ids(&["customer.id=cust-grace"]), ["ord-101"]);
    assert_eq!(
        shop.query(&["--group-by", "customer.id"]),
        json!([
            {"group": {"customer.id": "cust-ada"}, "totals": {"count": 1}},
            {"group": {"customer.id": "cust-grace"}, "totals": {"count": 1}}
        ])
    );
}

#[test]
fn totals_that_would_mislead_or_mean_nothing_are_refused() {
    let shop = Shop::new();
    for (args, message) in [
        (
            vec!["--total", "sum:items.price", "--group-by", "items.sku"],
            "counted more than once",
        ),
        (vec!["--total", "sum:status"], "needs a number"),
        (vec!["--total", "total"], "unknown total 'total'"),
        (vec!["--total", "sum:items.prce"], "did you mean 'price'?"),
        (vec!["--total", "sum:itms.price"], "did you mean 'items'?"),
        (vec!["--group-by", "customer"], "it is a relation"),
        (vec!["--group-by", "status:month"], "needs a date"),
        (
            vec!["--group-by", "placed_at:week"],
            ":year, :month, or :day",
        ),
    ] {
        let mut all = vec!["query", "Order"];
        all.extend(args);
        let (code, text) = shop.run(&all);
        assert_eq!(code, 1, "{text}");
        assert!(text.contains(message), "{text}");
    }
}

#[test]
fn a_saved_question_can_test_an_amount() {
    let shop = Shop::new();
    let query = json!({"class": "Order", "totals": ["sum:items.price"], "group_by": ["status"]});
    let right = json!([
        {"group": {"status": "pending"}, "totals": {"sum:items.price": 28.450}},
        {"totals": {"sum:items.price": 4.00}}
    ]);
    assert!(shop.test(query.clone(), right.clone()));

    // A cheaper book is still valid data, and the answer is now wrong.
    let cheaper = [
        "add",
        "record",
        "Product",
        "book-001",
        "--attrs",
        r#"{"price":9.95}"#,
    ];
    assert_eq!(shop.run(&cheaper).0, 0);
    assert_eq!(shop.run(&["check-data"]).0, 0);
    assert!(!shop.test(query, right));
}
