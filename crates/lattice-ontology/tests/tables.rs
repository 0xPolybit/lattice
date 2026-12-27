//! `tables.yaml`: which database table and columns hold each class.

use std::path::PathBuf;
use std::process::Command;

use lattice_ontology::change::{apply, preview, Change};
use serde_json::json;

const DESIGN: &str = "name: sales
version: 0.1.0
classes:
  Party:
    abstract: true
    attributes:
      name: {type: string}
  Customer:
    is_a: Party
    attributes:
      email: {type: string}
    relations:
      orders: {to: Order, many: true, inverse: customer}
  Order:
    attributes:
      total: {type: decimal}
    relations:
      customer: {to: Customer, inverse: orders}
      items: {to: Product, many: true, inverse: sold_in}
    metrics:
      revenue: {total: sum:total}
  Product:
    attributes:
      sku: {type: string}
    relations:
      sold_in: {to: Order, many: true, inverse: items}
";

const TABLES: &str = "tables:
  # The CRM.
  Customer:
    table: crm.customers
    id: customer_id
    columns:
      name: full name
  Order:
    table: orders
    columns: {customer: customer_id}
  Product:
    table: products
    links:
      sold_in: {table: order_lines, from: product_id, to: order_id}
";

struct Project(PathBuf);

impl Project {
    fn new(label: &str, tables: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("lattice-tables-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ontology.yaml"), DESIGN).unwrap();
        std::fs::write(dir.join("tables.yaml"), tables).unwrap();
        Self(dir)
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("the lattice binary runs");
        let text = [output.stdout, output.stderr].concat();
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&text).into_owned(),
        )
    }

    fn change(&self, change: serde_json::Value) -> Result<String, String> {
        let list: Vec<Change> = serde_json::from_value(json!([change])).unwrap();
        let seen = preview(&self.0, &list).map_err(|error| error.to_string())?;
        apply(&self.0, &list, &seen.base).map_err(|error| error.to_string())?;
        Ok(std::fs::read_to_string(self.0.join("tables.yaml")).unwrap())
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn show_says_where_a_class_is_stored() {
    let project = Project::new("show", TABLES);
    for (class, line) in [
        (
            "Customer",
            "  stored in crm.customers: id is customer_id, name is full name\n",
        ),
        ("Order", "  stored in orders: customer is customer_id\n"),
        (
            "Product",
            "  stored in products: sold_in is order_lines from product_id to order_id\n",
        ),
    ] {
        let (code, text) = project.run(&["show", class]);
        assert!(code == 0 && text.contains(line), "{text}");
    }
}

#[test]
fn the_ossie_export_names_the_real_tables_and_columns() {
    let project = Project::new("ossie", TABLES);
    let (code, text) = project.run(&["export", "ossie"]);
    assert_eq!(code, 0, "{text}");
    for part in [
        "source: crm.customers\n    primary_key: [id]",
        "- name: id\n        expression:\n          sql: customer_id\n",
        "- name: name\n        expression:\n          sql: \"\\\"full name\\\"\"\n",
        "- name: email\n        expression:\n          sql: email\n",
        "- name: customer\n        expression:\n          sql: customer_id\n",
        // The links are mapped on Product, from the other side.
        "- name: Order_items\n    source: order_lines\n",
        "- name: from_id\n        expression:\n          sql: order_id\n",
        "- name: to_id\n        expression:\n          sql: product_id\n",
        "sql: SUM(Orders.total)",
    ] {
        assert!(text.contains(part), "{part:?} is not in\n{text}");
    }
    // Party has no table, so the file says that something is still a guess.
    assert!(
        text.starts_with("# Lattice does not know where all"),
        "{text}"
    );
    std::fs::write(
        project.0.join("tables.yaml"),
        TABLES.to_string() + "  Party: {table: parties}\n",
    )
    .unwrap();
    let (_, text) = project.run(&["export", "ossie"]);
    assert!(
        text.starts_with("version:") && !text.contains(".public."),
        "{text}"
    );
}

#[test]
fn a_table_that_does_not_fit_the_ontology_is_an_error_in_its_own_file() {
    for (entry, message, help) in [
        (
            "Custmer: {table: a}",
            "no class named 'Custmer'",
            "did you mean 'Customer'?",
        ),
        ("Order: {id: a}", "missing the required key 'table'", ""),
        (
            "Order: {table: a.b.c.d}",
            "'a.b.c.d' is not the name of a table",
            "",
        ),
        (
            "Order: {table: a, id: ' '}",
            "is not the name of a column",
            "",
        ),
        (
            "Order: {table: a, colums: {}}",
            "unknown key 'colums'",
            "did you mean 'columns'?",
        ),
        (
            "Order: {table: a, columns: {totl: b}}",
            "no attribute or relation named 'totl'",
            "did you mean 'total'?",
        ),
        (
            "Order: {table: a, columns: {items: b}}",
            "one column cannot hold it",
            "under 'links'",
        ),
        (
            "Order: {table: a, links: {customer: {table: b, from: c, to: d}}}",
            "has at most one link",
            "under 'columns'",
        ),
        (
            "Order: {table: a, links: {total: {table: b, from: c, to: d}}}",
            "no relation named 'total'",
            "",
        ),
        (
            "Order: {table: a, links: {items: {table: b, from: c}}}",
            "missing the required key 'to'",
            "",
        ),
    ] {
        let project = Project::new("errors", &format!("tables:\n  {entry}\n"));
        let (code, text) = project.run(&["check"]);
        assert_eq!(code, 1, "{entry}: {text}");
        for part in [message, help, "tables.yaml:2:"] {
            assert!(text.contains(part), "{entry}: {part:?} is not in\n{text}");
        }
    }
    let project = Project::new("empty", "");
    assert_eq!(project.run(&["check"]).0, 0);
}

#[test]
fn a_rename_keeps_the_tables_and_columns() {
    let project = Project::new("rename", TABLES);
    let rename = |path: &[&str], to: &str| {
        project
            .change(json!({"op": "rename", "path": path, "to": to}))
            .unwrap_or_else(|error| panic!("{path:?}: {error}"))
    };
    // An inherited attribute, one whose column was not written down, and both kinds of relation.
    rename(&["classes", "Party", "attributes", "name"], "called");
    rename(&["classes", "Customer", "attributes", "email"], "mail");
    rename(&["classes", "Order", "attributes", "total"], "amount");
    rename(&["classes", "Order", "relations", "customer"], "buyer");
    rename(&["classes", "Product", "relations", "sold_in"], "bought_in");
    rename(&["classes", "Order", "relations", "items"], "lines");
    let text = rename(&["classes", "Customer"], "Client");
    for part in [
        "  # The CRM.\n  Client:\n    table: crm.customers\n",
        "called: full name",
        "mail: email",
        "amount: total",
        "buyer: customer_id",
        "bought_in: {table: order_lines, from: product_id, to: order_id}",
    ] {
        assert!(text.contains(part), "{part:?} is not in\n{text}");
    }
    assert!(!text.contains("lines:"), "{text}");
    assert_eq!(project.run(&["check"]).0, 0);
}

#[test]
fn a_suggestion_can_add_a_table_and_is_checked() {
    let project = Project::new("suggest", TABLES);
    let set = |value: serde_json::Value| {
        project.change(
            json!({"op": "set", "file": "tables", "path": ["tables", "Party"], "value": value}),
        )
    };
    assert!(set(json!({"table": "parties", "columns": {"nme": "n"}})).is_err());
    assert!(set(json!({"table": "parties"}))
        .unwrap()
        .contains("table: parties"));
    std::fs::remove_file(project.0.join("tables.yaml")).unwrap();
    assert!(set(json!({"table": "parties"})).unwrap().contains("Party"));
    // A class cannot leave its table behind.
    let refused = project.change(json!({"op": "remove", "path": ["classes", "Party"]}));
    assert!(refused.is_err());
}
