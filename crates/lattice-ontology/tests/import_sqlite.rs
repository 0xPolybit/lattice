//! `lattice import` from a SQLite database.
#![cfg(feature = "sqlite")]

use std::path::{Path, PathBuf};
use std::process::Command;

use rusqlite::Connection;

const SCHEMA: &str = "name: sqlite-import
version: 0.1.0
classes:
  Customer:
    description: A buyer.
    attributes:
      name: {type: string, required: true}
      active: {type: boolean}
      zip: {type: string}
  Order:
    description: A purchase.
    attributes:
      placed_at: {type: datetime}
      total: {type: decimal}
    relations:
      customer: {to: Customer}
      items: {to: Product, many: true}
  Product:
    description: Something sold.
    attributes:
      label: {type: string}
";

const DATABASE: &str = r#"
CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT, active INTEGER, zip INTEGER, photo BLOB);
INSERT INTO customers VALUES (1, 'Ada', 1, 12345, x'ff00'), (2, 'Grace', 0, NULL, NULL);
CREATE TABLE "Order ""list""" (id INTEGER PRIMARY KEY, customer_id INTEGER, placed_at TEXT, total DECIMAL(10,2));
INSERT INTO "Order ""list""" VALUES
  (10, 1, '2026-12-05 09:00:00', 19.99),
  (11, 2, '2026-12-05T09:00:00.5+05:30', 20);
CREATE TABLE lines (order_id INTEGER, product_id INTEGER);
INSERT INTO lines VALUES (10, 7), (10, 8);
CREATE TABLE products (id INTEGER PRIMARY KEY, label TEXT);
INSERT INTO products VALUES (7, 'Pen'), (8, 'Ink');
CREATE VIEW orders AS SELECT o.*,
  (SELECT json_group_array(CAST(product_id AS TEXT)) FROM lines WHERE order_id = o.id) AS items
  FROM "Order ""list""" o;
"#;

struct Project(PathBuf);

impl Project {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "lattice-import-sqlite-{}-{label}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ontology.yaml"), SCHEMA).unwrap();
        Connection::open(dir.join("shop.db"))
            .unwrap()
            .execute_batch(DATABASE)
            .unwrap();
        Self(dir)
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        run_in(&self.0, args)
    }

    fn log(&self, class: &str) -> String {
        std::fs::read_to_string(self.0.join(format!("data/{class}.jsonl"))).unwrap_or_default()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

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

#[test]
fn a_list_loads_a_whole_database_with_its_links() {
    let project = Project::new("list");
    let before = std::fs::read(project.0.join("shop.db")).unwrap();
    std::fs::write(
        project.0.join("imports.json"),
        r#"{"imports": [
          {"file": "shop.db", "table": "Customers", "as": "Customer", "id_column": "id"},
          {"file": "shop.db", "table": "products", "as": "Product", "id_column": "id"},
          {"file": "shop.db", "table": "orders", "as": "Order", "id_column": "id",
           "map": {"customer_id": "customer"}}
        ]}"#,
    )
    .unwrap();

    let (code, out, err) = project.run(&["import", "--all"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        err.contains("warning: shop.db: Customers: ignored unknown input column 'photo'"),
        "{err}"
    );
    let customers = project.log("customer");
    assert!(
        customers.contains(
            r#""attrs":{"active":true,"name":"Ada","zip":"12345"},"class":"Customer","id":"1""#
        ),
        "{customers}"
    );
    // A NULL is left out.
    assert!(
        customers
            .contains(r#""attrs":{"active":false,"name":"Grace"},"class":"Customer","id":"2""#),
        "{customers}"
    );
    assert!(
        customers.contains("import:shop.db#table=customers&row=2"),
        "{customers}"
    );
    let orders = project.log("order");
    assert!(
        orders.contains(r#"{"placed_at":"2026-12-05T09:00:00Z","total":19.99}"#),
        "{orders}"
    );
    assert!(orders.contains("2026-12-05T09:00:00.5+05:30"), "{orders}");
    assert!(
        orders.contains(
            r#""relation":"customer","source":"import:shop.db#table=orders&row=1","to":"1""#
        ),
        "{orders}"
    );
    assert!(
        orders.contains(
            r#""relation":"items","source":"import:shop.db#table=orders&row=1","to":"8""#
        ),
        "{orders}"
    );

    let (code, out, err) = project.run(&["check-data"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(std::fs::read(project.0.join("shop.db")).unwrap(), before);
}

#[test]
fn a_quoted_table_name_and_a_bad_row_are_handled() {
    let project = Project::new("rows");
    Connection::open(project.0.join("shop.db"))
        .unwrap()
        .execute_batch("INSERT INTO customers VALUES (3, x'00ff', 1, 1, NULL), (4, 'Linus', 7, 1, NULL), (5, 'Joan', 1, 1, NULL)")
        .unwrap();
    let import = |table, class| {
        project.run(&[
            "import",
            "shop.db",
            "--table",
            table,
            "--as",
            class,
            "--id-column",
            "id",
            "--on-error",
            "skip",
        ])
    };

    let (code, out, err) = import("customers", "Customer");
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.contains("Imported 3 row(s) into Customer; rejected 2 row(s)."),
        "{out}"
    );
    assert!(
        err.contains("error: shop.db: customers: row 3: column 'name' holds binary data"),
        "{err}"
    );
    assert!(err.contains("row 4: ") && err.contains("active"), "{err}");

    let (code, out, err) = import("Order \"list\"", "Order");
    assert_eq!(code, 0, "{out}{err}");
}

#[test]
fn mistakes_name_the_tables_and_write_nothing() {
    let project = Project::new("mistakes");
    std::fs::write(project.0.join("fake.db"), "this is not a database at all").unwrap();
    std::fs::write(project.0.join("a.csv"), "id,name\n1,Ada\n").unwrap();
    let cases: [(&[&str], i32, &str); 6] = [
        (
            &["shop.db"],
            1,
            "choose a table with --table; the database has: Order \"list\", customers, lines, orders, products",
        ),
        (&["shop.db", "--table", "nope"], 1, "no table 'nope'; the database has: "),
        (
            &["shop.db", "--table", "lines"],
            1,
            "table 'lines' is missing id column 'id'",
        ),
        (&["fake.db", "--table", "customers"], 2, "file is not a database"),
        (&["absent.db", "--table", "customers"], 2, "cannot read absent.db"),
        (&["a.csv", "--table", "customers"], 1, "a table can only be chosen in"),
    ];
    for (start, expected, message) in cases {
        let args = [
            &["import"],
            start,
            &["--as", "Customer", "--id-column", "id"],
        ]
        .concat();
        let (code, out, err) = project.run(&args);
        assert_eq!(code, expected, "{args:?}: {out}{err}");
        assert!(err.contains(message), "{args:?}: {err}");
    }
    assert!(!project.0.join("absent.db").exists());
    assert_eq!(project.log("customer"), "");
}
