//! Tests for the Apache Ossie export: the golden file for the shop example, the SQL of metrics, the
//! metrics that are left out, and the names that a file of tables cannot take, which are refused.

use lattice_ontology::export::{export, ExportError, Format};
use lattice_ontology::load_text;

fn written(body: &str) -> Result<String, Vec<String>> {
    let (schema, report) = load_text(&format!("name: my-shop\nversion: 0.1.0\n{body}"));
    assert!(!report.has_errors(), "{:#?}", report.diagnostics);
    export(&schema.unwrap(), Format::Ossie).map_err(|ExportError::Problems(found)| {
        found.into_iter().map(|problem| problem.message).collect()
    })
}

const ORDERS: &str = "enums:
  Status:
    values: [open, paid]
classes:
  Party:
    abstract: true
    attributes:
      credit: {type: decimal, unit: EUR}
    metrics:
      total_credit: {total: average:credit}
  Company:
    is_a: Party
    synonyms: [firm]
    relations:
      orders: {to: Order, many: true, inverse: buyer}
      partners: {to: Company, many: true}
  Order:
    attributes:
      group: {type: integer, unique: true, deprecated: use the status}
      note: {type: string}
      day: {type: date}
      no: {type: string, unique: true}
      seen: {type: datetime}
      status: {type: Status}
      gift: {type: boolean}
      tags: {type: string, many: true}
    relations:
      buyer: {to: Company, required: true, inverse: orders}
    metrics:
METRICS";

fn with_metrics(metrics: &str) -> String {
    written(&ORDERS.replace("METRICS", metrics)).unwrap()
}

#[test]
fn the_shop_matches_its_golden_file() {
    let read = |path: &str| {
        std::fs::read_to_string(format!("{}/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    };
    let (schema, _) = load_text(&read("../../examples/shop/ontology.yaml"));
    let text = export(&schema.unwrap(), Format::Ossie).unwrap();
    assert_eq!(text, read("tests/golden/export/shop.ossie.yaml"));
}

#[test]
fn a_metric_becomes_the_sql_that_gives_the_same_number() {
    for (metric, sql) in [
        ("total: count", "COUNT(Orders.id)"),
        ("total: sum:group", "SUM(Orders.group_)"),
        ("total: max:seen", "MAX(Orders.seen)"),
        ("total: distinct:note", "COUNT(DISTINCT Orders.note)"),
        ("total: sum:group * group", "SUM(Orders.group_ * Orders.group_)"),
        (
            "total: sum:group / count, where: [status=paid]",
            "SUM(Orders.group_) FILTER (WHERE Orders.status = 'paid') / NULLIF(COUNT(Orders.id) FILTER (WHERE Orders.status = 'paid'), 0)",
        ),
        (
            "total: gifts / count}\n      gifts: {total: count, where: [gift=true]",
            "COUNT(Orders.id) FILTER (WHERE Orders.gift = TRUE) / NULLIF(COUNT(Orders.id), 0)",
        ),
        (
            "total: count, where: [status=paid, gift=true]",
            "COUNT(Orders.id) FILTER (WHERE Orders.status = 'paid' AND Orders.gift = TRUE)",
        ),
        (
            "total: count, where: [\"note~it's\", 'day>=2026-01-02', 'group<5']",
            "COUNT(Orders.id) FILTER (WHERE CONTAINS(Orders.note, 'it''s') AND Orders.day >= DATE '2026-01-02' AND Orders.group_ < 5)",
        ),
        (
            "total: count, where: ['status!=paid', note is present]",
            "COUNT(Orders.id) FILTER (WHERE (Orders.status <> 'paid' OR Orders.status IS NULL) AND Orders.note IS NOT NULL)",
        ),
        (
            "total: count, where: ['group=[1, 2]', 'note!=[a, b]', day is missing]",
            "COUNT(Orders.id) FILTER (WHERE Orders.group_ IN (1, 2) AND (Orders.note NOT IN ('a', 'b') OR Orders.note IS NULL) AND Orders.day IS NULL)",
        ),
    ] {
        let text = with_metrics(&format!("      m: {{{metric}}}"));
        assert!(text.contains(&format!("sql: \"{sql}\"")) || text.contains(&format!("sql: {sql}\n")), "{text}");
        assert!(!text.contains("Left out"), "{text}");
    }
}

#[test]
fn a_metric_that_sql_would_count_differently_is_left_out_and_named() {
    for (metric, definition) in [
        ("total: sum:buyer.credit", "sum:buyer.credit"),
        (
            "total: sum:buyer.credit / count",
            "sum:buyer.credit / count",
        ),
        (
            "total: count, where: [buyer.credit>5]",
            "count where buyer.credit>5",
        ),
        ("total: count, where: [tags=new]", "count where tags=new"),
        ("total: count, where: ['note>b']", "count where note>b"),
        (
            "total: count, where: ['seen>2026-01-01T00:00:00Z']",
            "count where seen>2026-01-01T00:00:00Z",
        ),
    ] {
        let text = with_metrics(&format!("      m: {{{metric}}}"));
        let last = text.lines().last().unwrap();
        assert!(
            last.starts_with("# Left out")
                && last.contains("Order.m is")
                && last.contains(definition),
            "{text}"
        );
        assert!(!text.contains("name: m\n"), "{text}");
    }
}

#[test]
fn classes_become_tables_with_their_inherited_fields_and_links() {
    let text = with_metrics("      m: {total: count}");
    for part in [
        "name: Orders\n    source: \"\\\"my-shop\\\".public.\\\"Order\\\"\"\n    primary_key: [id]\n    unique_keys:\n      - [group_]\n      - [\"no\"]\n",
        "name: group_\n        expression:\n          sql: \"\\\"group\\\"\"\n        datatype: Integer\n        ai_context:\n          instructions: \"Deprecated: use the status\"\n",
        "name: tags\n        expression:\n          sql: tags\n        datatype: Opaque\n",
        "instructions: \"One of: open, paid.\"",
        "synonyms: [firm]",
        "name: Order_buyer\n    from: Orders\n    to: Company\n    from_columns: [buyer]\n    to_columns: [id]\n",
        "name: Company_partners\n    source: \"\\\"my-shop\\\".public.Company_partners\"\n    primary_key: [from_id, to_id]\n",
        "sql: AVG(Party.credit)",
    ] {
        assert!(text.contains(part), "{part}\n---\n{text}");
    }
    assert_eq!(text.matches("name: credit\n").count(), 2, "{text}");
    // The buyer of an order already says which orders a company has.
    assert!(!text.contains("Company_orders"), "{text}");
}

#[test]
fn names_that_would_be_mixed_up_are_refused() {
    for (body, message) in [
        ("classes:\n  Big-Order: {}\n", "cannot be used in Apache Ossie"),
        ("classes:\n  Order: {}\n  Orders: {}\n", "both need a dataset named 'Orders'"),
        (
            "classes:\n  A:\n    attributes:\n      x: {type: string}\n      X: {type: string}\n",
            "two fields named 'X'",
        ),
        (
            "classes:\n  A:\n    metrics:\n      n: {total: count}\n  B:\n    metrics:\n      n: {total: count}\n",
            "the metric 'n' is also on 'A'",
        ),
    ] {
        let found = written(body).unwrap_err();
        assert!(found.len() == 1 && found[0].contains(message), "{found:?}");
    }
}
