//! `lattice ingest shop.db`, then `draft` and `review`: from a SQLite database to an ontology that can
//! query it.
#![cfg(feature = "sqlite")]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rusqlite::Connection;

/// Customers and lines declare nothing, as in a database that a script made.
const DATABASE: &str = r#"
CREATE TABLE customers (customer_id TEXT, fullName TEXT, joined TEXT, tier TEXT, zip TEXT, score);
CREATE TABLE products (id INTEGER PRIMARY KEY, label TEXT NOT NULL, price DECIMAL(10,2));
CREATE TABLE orders (
  id INTEGER PRIMARY KEY,
  customer_id TEXT, -- who bought it
  agent_id TEXT,
  placed_at TEXT,
  status TEXT CHECK (status IN ('paid', 'open', 'lost')),
  FOREIGN KEY (customer_id)
    REFERENCES customers (customer_id)
);
CREATE TABLE agents (id TEXT PRIMARY KEY, name TEXT);
CREATE TABLE order_products (order_id INTEGER REFERENCES orders(id), product_id INTEGER REFERENCES products(id), PRIMARY KEY (order_id, product_id));
CREATE TABLE order_lines (order_id INTEGER, product_id INTEGER, quantity INTEGER, PRIMARY KEY (order_id, product_id));
CREATE TABLE rates (currency TEXT, day TEXT, rate REAL, PRIMARY KEY (currency, day)) WITHOUT ROWID;
CREATE VIEW recent AS SELECT * FROM orders;
CREATE VIRTUAL TABLE notes USING fts5(body);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 12)
  INSERT INTO customers SELECT 'c' || i, 'Name ' || i, date('2026-01-01', '+' || i || ' days'),
    CASE i % 3 WHEN 0 THEN 'gold' ELSE 'basic' END, '0' || (1000 + i), i FROM n;
INSERT INTO products VALUES (1, 'Pen', 1.5), (2, 'Book', 12);
INSERT INTO agents VALUES ('a1', 'Kim');
INSERT INTO orders VALUES (1, 'c1', 'a1', '2026-12-01 09:00:00', 'paid'), (2, 'c2', 'a9', '2026-12-02T10:00:00Z', 'open'), (3, 'c1', '', '', 'paid');
INSERT INTO order_products VALUES (1, 1), (1, 2), (2, 1);
INSERT INTO order_lines VALUES (1, 1, 3), (1, 2, 1), (2, 1, 5);
INSERT INTO notes VALUES ('secret note');
"#;

struct Project(PathBuf);

impl Project {
    fn new(label: &str, ontology: &str, database: &str) -> Self {
        let name = format!("lattice-draft-database-{}-{label}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ontology.yaml"), ontology).unwrap();
        Connection::open(dir.join("shop.db"))
            .unwrap()
            .execute_batch(&format!("PRAGMA foreign_keys = OFF; {database}"))
            .unwrap();
        Self(dir)
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join(file)).unwrap()
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        self.answer(args, "")
    }

    fn answer(&self, args: &[&str], input: &str) -> (i32, String, String) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_lattice"))
            .args(args)
            .current_dir(&self.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // A command that asks nothing may be gone before it is answered.
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        let output = child.wait_with_output().unwrap();
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    }

    fn ok(&self, args: &[&str], input: &str) -> String {
        let (code, out, err) = self.answer(args, input);
        assert_eq!(code, 0, "{args:?}: {out}{err}");
        out
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(Path::new(&self.0));
    }
}

const EMPTY: &str = "name: shop\nversion: 0.1.0\nclasses:\n  Store:\n    description: A shop.\n";

#[test]
fn a_database_becomes_an_ontology_that_queries_it() {
    let project = Project::new("whole", EMPTY, DATABASE);
    let before = std::fs::read(project.0.join("shop.db")).unwrap();
    project.ok(&["ingest", "shop.db"], "");
    let documents = project.read(".lattice/ingest/documents.jsonl");
    for row in ["Name 1", "secret", "Pen", "01001"] {
        assert!(!documents.contains(row), "a row was copied: {documents}");
    }

    let out = project.ok(&["draft"], "");
    assert!(out.contains("tables.yaml leaves out rates"), "{out}");
    let draft = project.read("draft/ontology.yaml");
    for line in [
        "CustomerTier: {values: [\"basic\",\"gold\"]}",
        // Declared values win over the ones that rows hold.
        "OrderStatus: {values: [\"paid\",\"open\",\"lost\"]}",
        "full_name: {type: string}",
        "joined: {type: date}",
        "tier: {type: CustomerTier}",
        "zip: {type: string}",
        "score: {type: integer}",
        "placed_at: {type: datetime}",
        "customer: {to: Customer}",
        "agent: {to: Agent}",
        "products: {to: Product, many: true}",
        "order: {to: Order, required: true}",
        "quantity: {type: integer}",
    ] {
        assert!(draft.contains(line), "{line}: {draft}");
    }
    for name in ["OrderProduct:", "Recent", "Note"] {
        assert!(!draft.contains(name), "{name}: {draft}");
    }
    assert_eq!(project.run(&["check", "draft/ontology.yaml"]).0, 0);

    let out = project.ok(&["review", "draft", "--accept-all"], "y\n");
    assert!(
        out.contains("not declared: 1 of its 2 different values are there"),
        "{out}"
    );
    assert!(
        out.contains("not declared: the only values in 12 rows"),
        "{out}"
    );
    assert!(
        out.contains("Named the database tables in tables.yaml."),
        "{out}"
    );
    project.ok(&["check"], "");

    let total = |args: &[&str]| {
        let args = [&["query"], args, &["--database", "shop.db"]].concat();
        project
            .ok(&args, "")
            .lines()
            .skip(1)
            .collect::<Vec<_>>()
            .join("|")
    };
    assert_eq!(
        total(&[
            "Order",
            "--where",
            "customer.full_name=Name 1",
            "--total",
            "count"
        ]),
        "2"
    );
    assert_eq!(
        total(&[
            "Order",
            "--total",
            "sum:products.price",
            "--group-by",
            "status"
        ]),
        "open\t1.5|paid\t13.5"
    );
    assert_eq!(
        total(&["OrderLine", "--total", "sum:quantity * product.price"]),
        "24"
    );
    assert_eq!(
        total(&["Order", "--group-by", "placed_at:month"]),
        "\t1|2026-12\t2"
            .replace("\t1", "\"\"\t1")
            .replace("\"\"", "")
    );
    assert_eq!(std::fs::read(project.0.join("shop.db")).unwrap(), before);
}

#[test]
fn review_names_only_what_was_accepted() {
    let database =
        "CREATE TABLE people (PersonId INTEGER PRIMARY KEY, FullName TEXT, NickName TEXT);
        CREATE TABLE pets (id INTEGER PRIMARY KEY, name TEXT);";
    let project = Project::new("some", EMPTY, database);
    project.ok(&["ingest", "shop.db"], "");
    project.ok(&["draft"], "");
    // Person, not Pet, and one of its two attributes.
    let out = project.ok(&["review", "draft"], "a\nr\na\nr\ny\n");
    let tables = project.read("tables.yaml");
    assert!(
        !tables.contains("Pet") && !tables.contains("NickName"),
        "{out}{tables}"
    );
    assert!(
        tables.contains("PersonId") && tables.contains("FullName"),
        "{out}{tables}"
    );
    project.ok(&["check"], "");
}

#[test]
fn a_design_that_exists_gets_the_tables_it_lacks() {
    let ontology = "name: shop
version: 0.1.0
classes:
  Customer:
    description: A buyer.
    attributes:
      full_name: {type: string}
  Product:
    description: Something sold.
";
    let project = Project::new("existing", ontology, DATABASE);
    let own = "# Ours.\ntables:\n  Product:\n    table: my_products\n";
    std::fs::write(project.0.join("tables.yaml"), own).unwrap();
    project.ok(&["ingest", "shop.db"], "");
    project.ok(&["draft"], "");
    // Every proposal is rejected, and the table is still named.
    let out = project.ok(&["review", "draft"], &format!("{}y\n", "r\n".repeat(200)));
    // The answers that were not needed reach the last question, which they do not confirm.
    assert!(out.contains("Customer: customers"), "{out}");
    assert_eq!(project.read("tables.yaml"), own);

    let cards = out.matches("Choose [a]ccept").count();
    std::fs::remove_file(project.0.join(".lattice/review-rejections.jsonl")).unwrap();
    project.ok(&["review", "draft"], &format!("{}y\n", "r\n".repeat(cards)));
    let tables = project.read("tables.yaml");
    assert!(tables.starts_with(own), "{tables}");
    assert!(
        tables.contains("customers") && tables.contains("fullName"),
        "{tables}"
    );
    assert!(!tables.contains("tier"), "{tables}");
    assert_eq!(project.read("ontology.yaml"), ontology);
    project.ok(&["check"], "");
}

#[test]
fn a_file_that_is_no_database_is_refused() {
    let project = Project::new("refused", EMPTY, "");
    let (code, _, err) = project.run(&["ingest", "shop.db"]);
    assert_eq!(code, 2);
    assert!(err.contains("the database has no tables"), "{err}");
    std::fs::write(project.0.join("bad.db"), "x".repeat(4096)).unwrap();
    let (code, _, err) = project.run(&["ingest", "bad.db"]);
    assert_eq!(code, 2);
    assert!(err.contains("not a database"), "{err}");
}
