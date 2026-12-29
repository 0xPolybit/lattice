//! Previewing and applying changes to a copy of the shop example.

use std::path::{Path, PathBuf};

use lattice_ontology::change::{apply, preview, Change};
use serde_json::{json, Value};

/// A copy of the shop example that is removed when it goes out of scope.
struct Shop(PathBuf);

impl Shop {
    fn new(label: &str) -> Shop {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/shop");
        let to =
            std::env::temp_dir().join(format!("lattice-change-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&to);
        std::fs::create_dir_all(to.join("data")).unwrap();
        for file in [
            "ontology.yaml",
            "competency-questions.json",
            "data/customer.jsonl",
            "data/order.jsonl",
            "data/product.jsonl",
        ] {
            std::fs::copy(from.join(file), to.join(file)).unwrap();
        }
        Shop(to)
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join(file)).unwrap()
    }

    fn files(&self) -> Vec<String> {
        [
            "ontology.yaml",
            "competency-questions.json",
            "data/customer.jsonl",
            "data/order.jsonl",
            "data/product.jsonl",
        ]
        .map(|file| self.read(file))
        .to_vec()
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn changes(value: Value) -> Vec<Change> {
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_change_to_the_design_and_records_is_previewed_and_then_applied() {
    let shop = Shop::new("apply");
    let before = shop.files();
    let list = changes(json!([
        {"op": "set", "path": ["classes", "Customer", "attributes", "phone"],
         "value": {"type": "string"}},
        {"op": "put_record", "class": "Customer", "id": "cust-ada",
         "attrs": {"phone": "+44 1", "name": "Ada King"}},
        {"op": "put_record", "class": "Order", "id": "ord-200",
         "attrs": {"status": "pending", "placed_at": "2026-12-02T00:00:00Z"}},
        {"op": "link", "class": "Order", "id": "ord-200", "relation": "customer", "to": "cust-ada"}
    ]));

    let seen = preview(&shop.0, &list).unwrap();
    assert_eq!(shop.files(), before, "a preview wrote a file");
    assert_eq!(
        seen.files
            .iter()
            .map(|f| f.file.as_str())
            .collect::<Vec<_>>(),
        ["ontology.yaml", "data/customer.jsonl", "data/order.jsonl"]
    );
    assert!(
        seen.files[0].diff.contains("+      phone: {type: string}"),
        "{}",
        seen.files[0].diff
    );
    assert!(seen.problems.is_empty(), "{:?}", seen.problems);
    assert!(
        seen.failing
            .iter()
            .any(|q| q.starts_with("Which orders are still waiting")),
        "{:?}",
        seen.failing
    );

    apply(&shop.0, &list, &seen.base).unwrap();
    assert!(shop.read("ontology.yaml").contains("phone: {type: string}"));
    assert!(shop
        .read("data/customer.jsonl")
        .contains(r#""phone":"+44 1""#));
    assert!(shop.read("data/order.jsonl").starts_with(&before[3]));

    // Clearing a value writes an `unset` line.
    let clear = changes(json!([
        {"op": "put_record", "class": "Customer", "id": "cust-ada", "attrs": {"phone": null}}
    ]));
    let seen = preview(&shop.0, &clear).unwrap();
    apply(&shop.0, &clear, &seen.base).unwrap();
    assert!(shop
        .read("data/customer.jsonl")
        .contains(r#""unset":["phone"]"#));
}

#[test]
fn nothing_is_written_after_the_files_change_or_when_a_change_is_refused() {
    let shop = Shop::new("refuse");
    let rename = changes(json!([{"op": "set", "path": ["description"], "value": "New."}]));
    let seen = preview(&shop.0, &rename).unwrap();
    let edited = shop
        .read("data/customer.jsonl")
        .replace("Ada Lovelace", "Ada King");
    std::fs::write(shop.0.join("data/customer.jsonl"), edited).unwrap();
    let error = apply(&shop.0, &rename, &seen.base).unwrap_err();
    assert!(error.0.contains("changed since the preview"), "{error}");

    let before = shop.files();
    for (list, reason) in [
        (
            json!([{"op": "remove", "path": ["classes", "Customer"]}]),
            "errors",
        ),
        (
            json!([{"op": "remove", "path": ["classes", "Customer", "attributes", "email"]}]),
            "used by 2 record(s)",
        ),
        (
            json!([{"op": "set", "path": ["enums", "OrderStatus", "values"],
                    "value": ["pending", "paid"]}]),
            "value 'shipped'",
        ),
        (
            json!([{"op": "put_record", "class": "Order", "id": "ord-100",
                    "attrs": {"status": "lost"}}]),
            "change 1",
        ),
        // The second change is bad, so the first is not written either.
        (
            json!([{"op": "set", "path": ["description"], "value": "New."},
                   {"op": "delete_record", "class": "Order", "id": "nobody"}]),
            "change 2",
        ),
    ] {
        let list = changes(list);
        let error = preview(&shop.0, &list).unwrap_err();
        assert!(error.0.contains(reason), "{list:?}: {error}");
        assert!(apply(&shop.0, &list, "anything").is_err());
    }
    assert_eq!(shop.files(), before);
}

#[test]
fn a_tighter_rule_is_allowed_and_says_which_records_would_fail() {
    let shop = Shop::new("tighten");
    let list = changes(json!([
        {"op": "set", "path": ["classes", "Product", "attributes", "title"],
         "value": {"type": "string", "required": true}}
    ]));
    let seen = preview(&shop.0, &list).unwrap();
    assert_eq!(seen.problems.len(), 3, "{:?}", seen.problems);
}

#[test]
fn questions_and_mappings_are_changed() {
    let shop = Shop::new("questions");
    let list = changes(json!([
        {"op": "remove_question", "number": 1},
        {"op": "set_question", "question": {
            "question": "Who is Ada?",
            "query": {"class": "Customer", "where": ["name~Ada"]},
            "expected": [{"id": "cust-ada"}]
        }}
    ]));
    let seen = preview(&shop.0, &list).unwrap();
    assert!(seen.failing.is_empty(), "{:?}", seen.failing);
    apply(&shop.0, &list, &seen.base).unwrap();
    let text = shop.read("competency-questions.json");
    assert!(
        text.contains("Who is Ada?") && !text.contains("still waiting"),
        "{text}"
    );
}

#[test]
fn a_mapping_is_added_to_a_new_file_and_checked() {
    let shop = Shop::new("mapping");
    let mapping = |to: &str| {
        changes(
            json!([{"op": "set", "file": "mappings", "path": ["mappings", "0"],
            "value": {"from": "Customer", "to": to, "match": "close",
                      "evidence": "Agreed by the owner."}}]),
        )
    };
    assert!(preview(&shop.0, &mapping("Nobody")).is_err());
    let list = mapping("Product");
    let seen = preview(&shop.0, &list).unwrap();
    apply(&shop.0, &list, &seen.base).unwrap();
    assert!(shop.read("mappings.yaml").contains("- from: Customer"));
}

fn rename(path: &[&str], to: &str) -> Vec<Change> {
    changes(json!([{"op": "rename", "path": path, "to": to}]))
}

/// Renames in turn. After each, the design is valid, and no record or question is worse off.
#[test]
fn a_rename_reaches_the_design_the_records_and_the_questions() {
    let shop = Shop::new("rename");
    std::fs::write(
        shop.0.join("imports.json"),
        r#"{"imports":[{"file":"o.csv","as":"Order","id_column":"id","map":{"state":"status","buyer":"customer"}}]}"#,
    )
    .unwrap();
    let design = shop.read("ontology.yaml");
    std::fs::write(
        shop.0.join("ontology.yaml"),
        design.trim_end().to_string()
            + "\n    metrics:\n      due: {total: sum:items.price, where: [status=pending, customer.name~Ada]}\n      open: {total: count, where: ['status!=[shipped, pending]', customer is missing]}\n      due_each: {total: due / count}\n      squares: {total: sum:items.price * items.price / sum:items.price}\n",
    )
    .unwrap();
    let mut suite: Value = serde_json::from_str(&shop.read("competency-questions.json")).unwrap();
    suite["questions"].as_array_mut().unwrap().push(json!({
        "question": "What is due?",
        "query": {"class": "Order", "totals": ["due"]},
        "expected": [{"totals": {"due": 28.45}}]
    }));
    suite["questions"].as_array_mut().unwrap().push(json!({
        "question": "What are pending orders worth, by customer?",
        "query": {
            "class": "Order", "where": ["customer.name~Ada"],
            "totals": ["sum:items.price"], "group_by": ["customer.name", "status", "placed_at:year"],
            "sort": ["sum:items.price:desc", "status", "customer.name:asc"], "limit": 5,
            "having": ["sum:items.price>=28", "status=[pending, paid]", "placed_at:year=2026"]
        },
        "expected": [{
            "group": {"status": "pending", "placed_at:year": "2026"},
            "totals": {"sum:items.price": 28.45}
        }]
    }));
    suite["questions"].as_array_mut().unwrap().push(json!({
        "question": "How many customers ordered?",
        "query": {"class": "Order", "group_by": ["customer.id"], "count_groups": "customer.id"},
        "expected": [{"totals": {"count": 2}}]
    }));
    suite["questions"].as_array_mut().unwrap().push(json!({
        "question": "Which customers have a pending latest order?",
        "query": {
            "class": "Order", "latest": "status", "for_each": "customer.id",
            "then_where": ["status=pending"]
        },
        "expected": [{"id": "ord-100"}]
    }));
    std::fs::write(shop.0.join("competency-questions.json"), suite.to_string()).unwrap();
    for (path, to) in [
        (&["classes", "Order"][..], "Purchase"),
        (&["classes", "Customer"], "Client"),
        (&["classes", "Purchase", "attributes", "status"], "state"),
        (&["classes", "Purchase", "relations", "customer"], "buyer"),
        (&["classes", "Product", "attributes", "price"], "cost"),
        (&["enums", "OrderStatus"], "State"),
        (&["enums", "State", "values", "pending"], "waiting"),
        (&["classes", "Purchase", "metrics", "due"], "unpaid"),
    ] {
        let list = rename(path, to);
        let seen = preview(&shop.0, &list).unwrap_or_else(|e| panic!("{path:?} to {to}: {e}"));
        apply(&shop.0, &list, &seen.base).unwrap();
    }

    let design = shop.read("ontology.yaml");
    for line in [
        "  Client:",
        "  Purchase:",
        "state:    {type: State, required: true}",
        "buyer: {to: Client, required: true}   # exactly one customer",
        "values: [waiting, paid, shipped, cancelled]",
        "unpaid: {total: \"sum:items.cost\", where: [\"state=waiting\", \"buyer.name~Ada\"]}",
        "due_each: {total: unpaid / count}",
        "open: {total: count, where: [\"state!=[shipped, waiting]\", buyer is missing]}",
        "squares: {total: \"sum:items.cost * items.cost / sum:items.cost\"}",
    ] {
        assert!(design.contains(line), "{line:?} is not in\n{design}");
    }
    assert!(!shop.0.join("data/order.jsonl").exists());
    let log = shop.read("data/purchase.jsonl");
    assert!(log.contains(r#""state":"waiting""#), "{log}");
    assert!(
        log.contains(r#""relation":"buyer""#) && !log.contains("Order"),
        "{log}"
    );
    let questions = shop.read("competency-questions.json");
    for part in [
        "state=waiting",
        "cost>10",
        "\"buyer\"",
        "\"Purchase\"",
        "\"buyer.name~Ada\"",
        "\"buyer.name\"",
        "\"sum:items.cost:desc\"",
        "\"buyer.name:asc\"",
        "\"sum:items.cost>=28\"",
        "\"count_groups\": \"buyer.id\"",
        "\"latest\": \"state\"",
        "\"for_each\": \"buyer.id\"",
        "\"then_where\": [\n          \"state=waiting\"",
        "\"placed_at:year=2026\"",
        "\"state=[waiting, paid]\"",
        "\"sum:items.cost\": 28.45",
        "\"state\": \"waiting\"",
        "\"unpaid\": 28.45",
    ] {
        assert!(questions.contains(part), "{part:?} is not in\n{questions}");
    }
    let imports = shop.read("imports.json");
    assert!(imports.contains(r#""as": "Purchase""#) && imports.contains(r#""buyer": "buyer""#));
}

#[test]
fn a_rename_onto_a_taken_name_or_with_other_changes_is_refused() {
    let shop = Shop::new("rename-refused");
    let before = shop.files();
    for list in [
        rename(&["classes", "Order"], "Product"),
        rename(&["classes", "Order"], "not a name"),
        rename(&["classes", "Order", "attributes", "status"], "customer"),
        rename(&["classes", "Nobody"], "Somebody"),
        rename(&["name"], "store"),
        changes(json!([
            {"op": "rename", "path": ["classes", "Order"], "to": "Purchase"},
            {"op": "delete_record", "class": "Order", "id": "ord-100"}
        ])),
    ] {
        assert!(preview(&shop.0, &list).is_err(), "{list:?}");
    }
    assert_eq!(shop.files(), before);
}

#[test]
fn apply_requires_the_reviewed_operations() {
    let shop = Shop::new("reviewed");
    let before = shop.files();
    let seen = preview(
        &shop.0,
        &changes(json!([{"op":"remove_question","number":1}])),
    )
    .unwrap();
    let other = changes(json!([{"op":"remove_question","number":2}]));
    assert!(apply(&shop.0, &other, &seen.base).is_err());
    assert_eq!(shop.files(), before);
}

#[test]
fn duplicate_question_text_does_not_hide_a_failure() {
    let shop = Shop::new("duplicate");
    let mut suite: Value = serde_json::from_str(&shop.read("competency-questions.json")).unwrap();
    let second = suite["questions"][0].clone();
    suite["questions"] = json!([second, second]);
    std::fs::write(shop.0.join("competency-questions.json"), suite.to_string()).unwrap();
    let mut first = second.clone();
    first["expected"] = json!([]);
    let edits = changes(json!([{"op":"set_question","number":1,"question":first}]));
    assert_eq!(preview(&shop.0, &edits).unwrap().failing.len(), 1);
    let remove =
        changes(json!([{"op":"remove_question","number":1},{"op":"remove_question","number":1}]));
    assert!(preview(&shop.0, &remove)
        .unwrap_err()
        .0
        .contains("at least one question"));
}
