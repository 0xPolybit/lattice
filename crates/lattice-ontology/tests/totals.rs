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
fn different_values_are_counted_once() {
    let shop = Shop::new();
    // Ada's second order, with a book that is also in the first.
    let path = shop.0.join("data/order.jsonl");
    let mut orders = std::fs::read_to_string(&path).unwrap();
    let at = "2026-12-01T10:05:00Z";
    for line in [
        json!({"op": "put", "class": "Order", "id": "ord-102", "attrs": {"status": "pending"}, "at": at}),
        json!({"op": "link", "class": "Order", "id": "ord-102", "relation": "customer", "to": "cust-ada", "at": at}),
        json!({"op": "link", "class": "Order", "id": "ord-102", "relation": "items", "to": "book-001", "at": at}),
    ] {
        orders.push_str(&format!("{line}\n"));
    }
    std::fs::write(&path, orders).unwrap();
    let totals = [
        "--total",
        "count",
        "--total",
        "distinct:customer.id",
        "--total",
        "distinct:items.id",
        "--total",
        "count / distinct:customer.id",
    ];
    assert_eq!(
        shop.query(&totals)[0]["totals"],
        json!({"count": 3, "distinct:customer.id": 2, "distinct:items.id": 3, "count / distinct:customer.id": 1.5})
    );
    let grouped = [&totals[..], &["--group-by", "status"]].concat();
    assert_eq!(
        shop.query(&grouped)[0]["totals"],
        json!({"count": 2, "distinct:customer.id": 1, "distinct:items.id": 2, "count / distinct:customer.id": 2})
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

/// Four orders: `ord-103` is cancelled and of no known customer, and `ord-102` has no status.
fn shop_with_gaps() -> Shop {
    let shop = Shop::new();
    for (id, attrs) in [
        ("ord-102", r#"{"placed_at":"2026-11-01T00:00:00Z"}"#),
        ("ord-103", r#"{"status":"cancelled"}"#),
    ] {
        let added = ["add", "record", "Order", id, "--attrs", attrs];
        assert_eq!(shop.run(&added).0, 0);
    }
    let linked = ["link", "Order", "ord-102", "customer", "cust-ada"];
    assert_eq!(shop.run(&linked).0, 0);
    shop
}

fn ids(rows: &Value) -> Vec<&str> {
    let rows = rows.as_array().unwrap().iter();
    rows.map(|row| row["id"].as_str().unwrap()).collect()
}

#[test]
fn filters_can_leave_out_list_and_ask_for_no_value() {
    let shop = shop_with_gaps();
    for (filter, expected) in [
        // An order with no status is not cancelled either.
        ("status!=cancelled", &["ord-100", "ord-101", "ord-102"][..]),
        ("status=[pending, shipped]", &["ord-100", "ord-101"]),
        ("status!=[pending, shipped]", &["ord-102", "ord-103"]),
        ("status is missing", &["ord-102"]),
        ("status is present", &["ord-100", "ord-101", "ord-103"]),
        ("customer is missing", &["ord-103"]),
        ("items is missing", &["ord-102", "ord-103"]),
        ("customer.name!=Ada Lovelace", &["ord-101", "ord-103"]),
        (
            "customer.name is present",
            &["ord-100", "ord-101", "ord-102"],
        ),
        // None of its products may be the one that is named.
        ("items.id!=book-001", &["ord-101", "ord-102", "ord-103"]),
        ("id!=ord-100", &["ord-101", "ord-102", "ord-103"]),
        ("id=[ord-101, ord-103]", &["ord-101", "ord-103"]),
    ] {
        let rows = shop.query(&["--where", filter]);
        assert_eq!(ids(&rows), expected, "{filter}");
    }
    let rows = shop.query(&["--where", "status!=cancelled", "--where", "id=ord-103"]);
    assert_eq!(ids(&rows), [""; 0]);
    for (filter, problem) in [
        ("status!=canceled", "invalid operator or value"),
        ("status=[pending, nothing]", "invalid operator or value"),
        ("status=[pending, ]", "must not be empty"),
        ("status=", "write 'status is missing'"),
        ("colour is missing", "unknown attribute 'colour'"),
        ("status is unknown", "invalid filter"),
    ] {
        let (code, text) = shop.run(&["query", "Order", "--where", filter]);
        assert_eq!(code, 1, "{filter}");
        assert!(text.contains(problem), "{filter}: {text}");
    }
}

#[test]
fn records_and_totals_can_be_sorted_and_cut() {
    let shop = shop_with_gaps();
    for (args, expected) in [
        // What has no value is last both ways.
        (
            &["--sort", "placed_at"][..],
            &["ord-102", "ord-100", "ord-101", "ord-103"][..],
        ),
        (
            &["--sort", "placed_at:desc"],
            &["ord-101", "ord-100", "ord-102", "ord-103"],
        ),
        (
            &["--sort", "customer.name:desc", "--sort", "id:desc"],
            &["ord-101", "ord-102", "ord-100", "ord-103"],
        ),
        (&["--sort", "placed_at:desc", "--limit", "1"], &["ord-101"]),
        (&["--where", "id=ord-100", "--limit", "0"], &[]),
        (&["--limit", "3"], &["ord-100", "ord-101", "ord-102"]),
    ] {
        assert_eq!(ids(&shop.query(args)), expected, "{args:?}");
    }
    let top = shop.query(&[
        "--group-by",
        "customer.name",
        "--total",
        "sum:items.price",
        "--sort",
        "sum:items.price:desc",
        "--limit",
        "1",
    ]);
    assert_eq!(
        top,
        json!([{"group": {"customer.name": "Ada Lovelace"}, "totals": {"sum:items.price": 28.45}}])
    );
    let months = shop.query(&[
        "--group-by",
        "placed_at:month",
        "--sort",
        "placed_at:month:desc",
    ]);
    let months = months.as_array().unwrap().iter();
    assert_eq!(
        months
            .map(|row| row["group"]["placed_at:month"].clone())
            .collect::<Vec<_>>(),
        [json!("2026-12"), json!("2026-11"), Value::Null]
    );
    assert!(shop.test(
        json!({"class": "Order", "sort": ["placed_at"], "limit": 1}),
        json!([{"id": "ord-102"}]),
    ));
    for (args, problem) in [
        (&["--sort", "items.price"][..], "can have several"),
        (&["--sort", "plcaed_at"], "did you mean 'placed_at'?"),
        (
            &["--total", "count", "--sort", "status"],
            "use a column of the answer: count",
        ),
    ] {
        let (code, text) = shop.run(&[&["query", "Order"], args].concat());
        assert_eq!(code, 1, "{args:?}");
        assert!(text.contains(problem), "{args:?}: {text}");
    }
}

#[test]
fn groups_can_be_kept_by_their_total() {
    let shop = Shop::new();
    let names = |args: &[&str]| -> Vec<Value> {
        let base = ["--group-by", "customer.name", "--total", "sum:items.price"];
        let rows = shop.query(&[&base[..], args].concat());
        let rows = rows.as_array().unwrap().iter();
        rows.map(|row| row["group"]["customer.name"].clone())
            .collect()
    };
    // Ada's order is worth 28.45, and Grace's 4.
    assert_eq!(names(&["--having", "sum:items.price>4"]), ["Ada Lovelace"]);
    assert_eq!(
        names(&["--having", "sum:items.price<=4.00"]),
        ["Grace Hopper"]
    );
    assert_eq!(names(&["--having", "customer.name~Gr"]), ["Grace Hopper"]);
    assert_eq!(
        names(&[
            "--having",
            "sum:items.price>1",
            "--having",
            "sum:items.price<2"
        ]),
        [""; 0]
    );
    // The groups are left out before the limit.
    assert_eq!(
        names(&["--having", "sum:items.price<20", "--limit", "1"]),
        ["Grace Hopper"]
    );
    assert!(shop.test(
        json!({"class": "Order", "group_by": ["status"], "totals": ["sum:items.price"], "having": ["sum:items.price>4"]}),
        json!([{"group": {"status": "pending"}}]),
    ));
    for (args, problem) in [
        (
            &["--group-by", "status", "--having", "sum:items.price>4"][..],
            "cannot filter totals by 'sum:items.price'; use a column of the answer: status, count",
        ),
        (&["--group-by", "status", "--having", "count>few"], "'few'"),
        (
            &["--group-by", "status", "--having", "count~1"],
            "is not text",
        ),
        (
            &["--group-by", "status", "--having", "status=lost"],
            "'lost'",
        ),
        (
            &["--group-by", "status", "--having", "count"],
            "invalid filter",
        ),
    ] {
        let (code, text) = shop.run(&[&["query", "Order"], args].concat());
        assert_eq!(code, 1, "{args:?}");
        assert!(text.contains(problem), "{args:?}: {text}");
    }
}

#[test]
fn the_groups_that_are_left_can_be_counted() {
    let shop = Shop::new();
    for (id, attrs) in [
        ("ord-102", r#"{"status":"pending"}"#),
        ("ord-103", r#"{"status":"paid"}"#),
    ] {
        let (code, text) = shop.run(&["add", "record", "Order", id, "--attrs", attrs]);
        assert_eq!(code, 0, "{text}");
    }
    let by_status = ["--group-by", "customer.id", "--group-by", "status"];
    let count = ["--count-groups", "customer.id"];
    // The new orders have no customer, and nobody is not one of the customers.
    assert_eq!(
        shop.query(&[&by_status[..], &count].concat()),
        json!([
            {"group": {"status": "paid"}, "totals": {"count": 0}},
            {"group": {"status": "pending"}, "totals": {"count": 1}},
            {"group": {"status": "shipped"}, "totals": {"count": 1}}
        ])
    );
    let worth = |filter: &str| {
        let args = ["--group-by", "customer.id", "--total", "sum:items.price"];
        shop.query(&[&args[..], &["--having", filter], &count].concat())
    };
    assert_eq!(
        worth("sum:items.price<100"),
        json!([{"group": {}, "totals": {"count": 2}}])
    );
    assert_eq!(
        worth("sum:items.price>4"),
        json!([{"group": {}, "totals": {"count": 1}}])
    );
    assert_eq!(
        worth("sum:items.price>100"),
        json!([{"group": {}, "totals": {"count": 0}}])
    );
    // The table has the columns of the answer.
    let table = [
        &["query", "Order", "--sort", "count:desc", "--limit", "1"],
        &by_status[..],
        &count,
    ]
    .concat();
    assert_eq!(shop.run(&table), (0, "status\tcount\npending\t1\n".into()));
    assert!(shop.test(
        json!({"class": "Order", "group_by": ["customer.id"], "count_groups": "customer.id"}),
        json!([{"totals": {"count": 2}}]),
    ));
    for (args, problem) in [
        (&["--count-groups", "customer.id"][..], "group by it too"),
        (
            &[
                "--group-by",
                "status",
                "--count-groups",
                "status",
                "--sort",
                "status",
            ],
            "use a column of the answer: count",
        ),
    ] {
        let (code, text) = shop.run(&[&["query", "Order"], args].concat());
        assert_eq!(code, 1, "{args:?}");
        assert!(text.contains(problem), "{args:?}: {text}");
    }
}

#[test]
fn the_latest_record_of_each_can_be_picked_and_then_filtered() {
    let shop = Shop::new();
    // Ada's pending ord-100 is followed by a paid order, and then by two at the same time.
    for (id, attrs) in [
        (
            "ord-8",
            r#"{"status":"paid","placed_at":"2027-01-01T00:00:00Z"}"#,
        ),
        (
            "ord-9",
            r#"{"status":"paid","placed_at":"2027-01-02T00:00:00Z"}"#,
        ),
        (
            "ord-10",
            r#"{"status":"shipped","placed_at":"2027-01-02T01:00:00+01:00"}"#,
        ),
        ("ord-11", r#"{"status":"shipped"}"#),
        (
            "ord-12",
            r#"{"status":"shipped","placed_at":"2028-01-01T00:00:00Z"}"#,
        ),
    ] {
        let (code, text) = shop.run(&["add", "record", "Order", id, "--attrs", attrs]);
        assert_eq!(code, 0, "{text}");
    }
    let log = shop.0.join("data/order.jsonl");
    let mut lines = std::fs::read_to_string(&log).unwrap();
    for id in ["ord-8", "ord-9", "ord-10", "ord-11"] {
        let link = json!({"at": "2027-02-01T00:00:00Z", "op": "link", "class": "Order", "id": id, "relation": "customer", "to": "cust-ada"});
        lines.push_str(&format!("{link}\n"));
    }
    std::fs::write(&log, lines).unwrap();

    let latest = ["--latest", "placed_at", "--for-each", "customer.id"];
    let ids = |more: &[&str]| -> Vec<Value> {
        let rows = shop.query(&[&latest[..], more].concat());
        let rows = rows.as_array().unwrap().iter();
        rows.map(|row| row["id"].clone()).collect()
    };
    // Of two at the same time, 10 is after 9. What has no date or no customer is left out.
    assert_eq!(ids(&[]), ["ord-10", "ord-101"]);
    // Before the pick, a filter chooses what it is picked from, and after it, what is kept.
    assert_eq!(ids(&["--where", "status=paid"]), ["ord-9"]);
    assert_eq!(ids(&["--then-where", "status=paid"]), [""; 0]);
    assert_eq!(ids(&["--then-where", "customer.name~Ada"]), ["ord-10"]);
    assert_eq!(
        shop.query(&[&latest[..], &["--group-by", "status"]].concat()),
        json!([{"group": {"status": "shipped"}, "totals": {"count": 2}}])
    );
    assert!(shop.test(
        json!({"class": "Order", "latest": "placed_at", "for_each": "customer.id", "then_where": ["customer.name~Ada"]}),
        json!([{"id": "ord-10"}]),
    ));

    for (args, code, problem) in [
        (&["--latest", "placed_at"][..], 2, "--for-each"),
        (&["--then-where", "status=paid"], 2, "--latest"),
        (
            &["--latest", "items.price", "--for-each", "customer.id"],
            1,
            "cannot pick the latest by 'items.price'",
        ),
        (
            &["--latest", "placed_at", "--for-each", "items.id"],
            1,
            "cannot pick a record for each 'items.id'",
        ),
        (
            &["--latest", "placed_at", "--for-each", "customer"],
            1,
            "name an attribute of its records",
        ),
    ] {
        let (found, text) = shop.run(&[&["query", "Order"], args].concat());
        assert_eq!(found, code, "{args:?}: {text}");
        assert!(text.contains(problem), "{args:?}: {text}");
    }
    assert!(!shop.test(json!({"class": "Order", "latest": "placed_at"}), json!([])));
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
        (vec!["--total", "distinct:customer"], "it is a relation"),
        (vec!["--total", "distinct:id * status"], "cannot multiply"),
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

/// The shop with a `revenue` metric, and any other lines given for the class `Order`.
fn shop_with_metrics(metrics: &str) -> Shop {
    let shop = Shop::new();
    let path = shop.0.join("ontology.yaml");
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    std::fs::write(
        &path,
        format!("{}\n    metrics:\n{metrics}", text.trim_end()),
    )
    .unwrap();
    shop
}

const REVENUE: &str = "      revenue: {total: sum:items.price, where: [status=shipped], description: What shipped orders are worth., synonyms: [turnover]}\n";

#[test]
fn a_metric_gives_its_own_total_wherever_it_is_named() {
    let shop = shop_with_metrics(&format!(
        "{REVENUE}      from_ada: {{total: count, where: [customer.name~Ada]}}\n"
    ));
    let (code, text) = shop.run(&["check"]);
    assert_eq!(code, 0, "{text}");

    // Each metric keeps to its own records, beside totals of them all.
    assert_eq!(
        shop.query(&[
            "--total",
            "revenue",
            "--total",
            "count",
            "--total",
            "from_ada",
            "--group-by",
            "status"
        ]),
        json!([
            {"group": {"status": "pending"}, "totals": {"revenue": 0, "count": 1, "from_ada": 1}},
            {"group": {"status": "shipped"}, "totals": {"revenue": 4, "count": 1, "from_ada": 0}}
        ])
    );
    // A filter of the query narrows it further.
    assert_eq!(
        shop.query(&["--total", "revenue", "--where", "status=pending"]),
        json!([{"group": {}, "totals": {"revenue": 0}}])
    );
    let query = json!({"class": "Order", "totals": ["revenue"]});
    assert!(shop.test(query.clone(), json!([{"totals": {"revenue": 4}}])));
    assert!(!shop.test(query, json!([{"totals": {"revenue": 5}}])));

    let (_, text) = shop.run(&["query", "Order", "--total", "revenu"]);
    assert!(text.contains("did you mean 'revenue'?"), "{text}");
    let (_, text) = shop.run(&[
        "query",
        "Order",
        "--total",
        "revenue",
        "--group-by",
        "items.sku",
    ]);
    assert!(text.contains("counted more than once"), "{text}");

    let definition = "sum:items.price where status=shipped";
    for args in [
        &["show", "Order"][..],
        &["find", "turnover"],
        &["export", "markdown"],
    ] {
        let (code, text) = shop.run(args);
        assert!(code == 0 && text.contains(definition), "{text}");
    }
    let (code, text) = shop.run(&["find", "turnover"]);
    assert!(
        code == 0 && text.starts_with("metric Order.revenue"),
        "{text}"
    );
}

/// The shop where an order has lines, each with a quantity and the price that was paid, and
/// `ord-100` has 2 at 12.50 and 3 at 1.15, `ord-101` 1 at 4, and a line whose price is not known.
fn shop_with_lines(metrics: &str) -> Shop {
    let shop = shop_with_metrics(metrics);
    let path = shop.0.join("ontology.yaml");
    let text = std::fs::read_to_string(&path).unwrap().replace(
        "    metrics:\n",
        "      lines: {to: OrderLine, many: true}\n    metrics:\n",
    );
    std::fs::write(
        &path,
        text + "  OrderLine:
    attributes:
      quantity: {type: integer, required: true}
      paid: {type: decimal}
      day: {type: date}
      codes: {type: integer, many: true}
    relations:
      product: {to: Product}
",
    )
    .unwrap();
    let line = |id: &str, attrs: &str, product: &str| {
        format!(
            r#"{{"op":"put","class":"OrderLine","id":"{id}","attrs":{attrs},"at":"2026-12-02T09:00:00Z"}}
{{"op":"link","class":"OrderLine","id":"{id}","relation":"product","to":"{product}","at":"2026-12-02T09:00:01Z"}}
"#
        )
    };
    std::fs::write(
        shop.0.join("data/order_line.jsonl"),
        [
            line("l-1", r#"{"quantity":2,"paid":12.50}"#, "book-001"),
            line("l-2", r#"{"quantity":3,"paid":1.15}"#, "book-001"),
            line("l-3", r#"{"quantity":1,"paid":4}"#, "book-001"),
            line("l-4", r#"{"quantity":9}"#, "book-001"),
        ]
        .concat(),
    )
    .unwrap();
    let path = shop.0.join("data/order.jsonl");
    let mut log = std::fs::read_to_string(&path).unwrap();
    for (order, line) in [
        ("ord-100", "l-1"),
        ("ord-100", "l-2"),
        ("ord-101", "l-3"),
        ("ord-101", "l-4"),
    ] {
        log.push_str(&format!(
            r#"{{"op":"link","class":"Order","id":"{order}","relation":"lines","to":"{line}","at":"2026-12-02T09:00:02Z"}}"#
        ));
        log.push('\n');
    }
    std::fs::write(&path, log).unwrap();
    let (code, text) = shop.run(&["check-data"]);
    assert_eq!(code, 0, "{text}");
    shop
}

const LINE_REVENUE: &str = "      revenue: {total: sum:lines.quantity * lines.paid}
      shipped: {total: count, where: [status=shipped]}
      order_value: {total: revenue / count}
      shipped_share: {total: shipped / count}
      shipped_value: {total: revenue / count, where: [status=shipped]}
";

#[test]
fn a_total_can_multiply_two_values_of_the_same_record() {
    let shop = shop_with_lines(LINE_REVENUE);
    let (code, text) = shop.run(&["check"]);
    assert_eq!(code, 0, "{text}");
    // Each quantity goes with the price of its own line, and a line with no price adds nothing.
    assert_eq!(
        shop.query(&["--total", "revenue", "--group-by", "status"]),
        json!([
            {"group": {"status": "pending"}, "totals": {"revenue": 28.45}},
            {"group": {"status": "shipped"}, "totals": {"revenue": 4}}
        ])
    );
    let (code, text) = shop.run(&[
        "query",
        "OrderLine",
        "--total",
        "average:quantity*paid",
        "--total",
        "max:quantity * paid",
        // One side can go on through a relation to one record.
        "--total",
        "sum:quantity * product.price",
        "--where",
        "quantity<4",
    ]);
    let price = shop.run(&[
        "query",
        "Product",
        "--where",
        "id=book-001",
        "--total",
        "sum:price",
    ]);
    let price: f64 = price.1.lines().last().unwrap().parse().unwrap();
    let last: Vec<&str> = text.lines().last().unwrap().split('\t').collect();
    assert_eq!((code, &last[..2]), (0, &["10.816667", "25"][..]), "{text}");
    assert!(
        (last[2].parse::<f64>().unwrap() - 6.0 * price).abs() < 1e-9,
        "{text}"
    );
}

#[test]
fn a_total_can_divide_two_totals() {
    let shop = shop_with_lines(LINE_REVENUE);
    assert_eq!(
        shop.query(&[
            "--total",
            "order_value",
            "--total",
            "shipped_share",
            "--total",
            "shipped_value",
            "--total",
            "sum:lines.quantity * lines.paid / sum:lines.quantity",
        ]),
        json!([{"group": {}, "totals": {
            "order_value": 16.225,
            "shipped_share": 0.5,
            "shipped_value": 4,
            "sum:lines.quantity * lines.paid / sum:lines.quantity": 2.163333
        }}])
    );
    // An average is not rounded before it is used.
    let (_, text) = shop.run(&["query", "OrderLine", "--total", "sum:paid / average:paid"]);
    assert_eq!(text.lines().last(), Some("3"));
    // Nothing to divide by gives no result, not an error.
    assert_eq!(
        shop.query(&["--total", "order_value", "--where", "status=cancelled"]),
        json!([{"group": {}, "totals": {"order_value": null}}])
    );
    let query = json!({"class": "Order", "totals": ["order_value"]});
    assert!(shop.test(query.clone(), json!([{"totals": {"order_value": 16.2250}}])));
    assert!(!shop.test(query, json!([{"totals": {"order_value": 16}}])));
}

#[test]
fn a_calculation_that_would_mislead_or_mean_nothing_is_refused() {
    let shop = shop_with_lines(LINE_REVENUE);
    for (class, total, message) in [
        (
            "Order",
            "sum:lines.quantity * items.price",
            "can have several of 'lines.quantity'",
        ),
        (
            "OrderLine",
            "sum:quantity * codes",
            "can have several of 'codes'",
        ),
        ("OrderLine", "sum:quantity * day", "'day' has type 'date'"),
        ("OrderLine", "sum:quantity * payd", "did you mean 'paid'?"),
        (
            "OrderLine",
            "sum:quantity * paid * paid",
            "more than two attributes",
        ),
        ("OrderLine", "min:day / count", "needs two numbers"),
        ("Order", "order_value / count", "divides more than once"),
        ("Order", "revenue / count / count", "divides more than once"),
        ("Order", "revenu / count", "did you mean 'revenue'?"),
        ("Order", "revenue /", "unknown total ''"),
    ] {
        let (code, text) = shop.run(&["query", class, "--total", total]);
        assert!(code == 1 && text.contains(message), "{total}: {text}");
    }
    let (_, text) = shop.run(&[
        "query",
        "Order",
        "--total",
        "order_value",
        "--group-by",
        "items.sku",
    ]);
    assert!(text.contains("counted more than once"), "{text}");
}

#[test]
fn a_subclass_has_the_metrics_of_its_parent() {
    let shop = shop_with_metrics(&format!(
        "{REVENUE}  WebOrder:\n    description: An order from the site.\n    is_a: Order\n"
    ));
    let (code, text) = shop.run(&["query", "WebOrder", "--total", "revenue"]);
    assert_eq!((code, text.as_str()), (0, "revenue\n0\n"));
}

#[test]
fn a_metric_that_cannot_be_worked_out_is_an_error() {
    for (metric, problem) in [
        (
            "revenue: {total: sum:items.cost}",
            "unknown attribute 'cost'",
        ),
        ("revenue: {total: sum:status}", "needs a number"),
        (
            "revenue: {total: count, where: [state=paid]}",
            "unknown attribute 'state'",
        ),
        (
            "revenue: {total: count, where: [status=payed]}",
            "invalid operator or value",
        ),
        (
            "a: {total: count}\n      b: {total: a}",
            "unknown total 'a'",
        ),
        ("count: {total: count}", "cannot be named 'count'"),
        ("a/b: {total: count}", "cannot be named 'a/b'"),
        ("a: {total: a / count}", "divides more than once"),
        ("status: {total: count}", "used twice in class 'Order'"),
        (
            "revenue: {description: Money.}",
            "missing required key 'total'",
        ),
    ] {
        let shop = shop_with_metrics(&format!("      {metric}\n"));
        let (code, text) = shop.run(&["check"]);
        assert!(code == 1 && text.contains(problem), "{metric}: {text}");
    }
}

#[test]
fn a_changed_metric_is_a_breaking_change_and_survives_formatting() {
    let shop = shop_with_metrics(REVENUE);
    let path = shop.0.join("ontology.yaml");
    let text = std::fs::read_to_string(&path).unwrap();
    let plain: Vec<&str> = text
        .lines()
        .map(|line| line.split("   #").next().unwrap())
        .collect();
    std::fs::write(&path, plain.join("\n") + "\n").unwrap();
    std::fs::copy(&path, shop.0.join("old.yaml")).unwrap();

    let (code, text) = shop.run(&["fmt"]);
    assert_eq!(code, 0, "{text}");
    let (_, text) = shop.run(&["diff", "old.yaml", "ontology.yaml"]);
    assert!(text.contains("No changes."), "{text}");

    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("status=shipped", "status=paid")).unwrap();
    let (code, text) = shop.run(&["diff", "--fail-on", "breaking", "old.yaml", "ontology.yaml"]);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("changed from sum:items.price where status=shipped to sum:items.price where status=paid"),
        "{text}"
    );
}
