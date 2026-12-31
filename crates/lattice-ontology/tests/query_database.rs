//! `lattice query --database`: the answers from a database are those of the same rows imported as
//! records. The PostgreSQL tests need a server, whose address is in `LATTICE_POSTGRES`:
//! `cargo test --features postgres --test query_database -- --include-ignored`.
#![cfg(feature = "sqlite")]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rusqlite::Connection;
use serde_json::Value;

const SCHEMA: &str = "name: shop
version: 0.1.0
enums:
  Status:
    values: [paid, open]
classes:
  Party:
    description: Someone the shop deals with.
    attributes:
      name: {type: string}
      active: {type: boolean}
    relations:
      orders: {to: Order, many: true, inverse: customer}
  Person:
    is_a: Party
    description: A human party.
    attributes:
      born: {type: date}
  Company:
    is_a: Party
    description: A business.
    attributes:
      staff: {type: integer}
  Product:
    description: Something sold.
    attributes:
      label: {type: string}
      price: {type: decimal}
    relations:
      sold_in: {to: Order, many: true, inverse: products}
  Order:
    description: A purchase.
    attributes:
      placed_at: {type: datetime}
      status: {type: Status}
      code: {type: string}
      total: {type: decimal}
      fee: {type: decimal}
    relations:
      customer: {to: Party}
      products: {to: Product, many: true}
      lines: {to: Line, many: true, inverse: order}
    metrics:
      revenue:
        description: What paid orders brought in.
        total: sum:lines.quantity * lines.price
        where: [status=paid]
      average_revenue:
        description: Revenue for each order.
        total: revenue / count
      paid_products:
        description: The different products in paid orders.
        total: distinct:products.id
        where: [status=paid]
  Line:
    description: One line of an order.
    attributes:
      quantity: {type: integer}
      price: {type: decimal}
    relations:
      order: {to: Order}
      product: {to: Product}
";

const TABLES: &str = "tables:
  Person:
    table: people
    id: person_id
    columns: {name: full_name}
  Company:
    table: main.companies
  Product:
    table: products
  Order:
    table: Order list
    columns: {customer: customer_id, total: Total}
    links:
      products: {table: order_products, from: order_id, to: product_id}
  Line:
    table: lines
    columns: {order: order_id, product: product_id}
";

const DATABASE: &str = r#"
CREATE TABLE people (person_id TEXT PRIMARY KEY, full_name TEXT, active INTEGER, born TEXT);
INSERT INTO people VALUES ('p1', 'Ada O''Hara', 1, '1990-02-03'), ('p2', 'ada', 0, NULL), ('p3', '', NULL, '1985-12-31');
CREATE TABLE companies (id TEXT, name TEXT, active TEXT, staff);
INSERT INTO companies VALUES ('c1', 'Acme', 'true', 12), ('c2', 'Bolt', 'false', '7');
CREATE TABLE products (id INTEGER PRIMARY KEY, label TEXT, price REAL);
INSERT INTO products VALUES (7, 'Pen', 1.1), (8, 'Ink', 20), (10, 'Pad', NULL);
CREATE TABLE "Order list" (id INTEGER PRIMARY KEY, customer_id TEXT, placed_at TEXT, status TEXT, code INTEGER, total REAL, fee TEXT);
INSERT INTO "Order list" VALUES
  (1, 'p1', '2026-11-30 23:59:59', 'paid', 5, 19.99, '0.1'),
  (2, 'c1', '2026-12-05T09:00:00.5Z', 'paid', 12, 29.99, '0.2'),
  (3, 'p1', '2026-12-01T01:00:00+05:30', 'open', NULL, 10.01, ''),
  (4, 'gone', '2026-12-31 10:00:00', 'paid', 5, 20, '10'),
  (10, NULL, NULL, '', 120, NULL, NULL),
  (11, 'c2', '2027-01-01T00:00:00Z', 'open', 7, 0.1, '9');
CREATE TABLE order_products (order_id INTEGER, product_id INTEGER);
INSERT INTO order_products VALUES (1, 7), (1, 8), (1, 7), (2, 8), (3, 10), (4, 99);
CREATE TABLE lines (id INTEGER PRIMARY KEY, order_id INTEGER, product_id INTEGER, quantity INTEGER, price TEXT);
INSERT INTO lines VALUES (101, 1, 7, 3, '19.99'), (102, 1, 8, 2, '0.1'), (103, 2, 8, 1, '0.2'), (104, 3, 10, 4, NULL), (105, 11, 7, 7, '1.15');

CREATE VIEW import_people AS SELECT p.*, (SELECT json_group_array(CAST(id AS TEXT)) FROM "Order list" WHERE customer_id = person_id) AS orders FROM people p;
CREATE VIEW import_companies AS SELECT c.*, (SELECT json_group_array(CAST(id AS TEXT)) FROM "Order list" WHERE customer_id = c.id) AS orders FROM companies c;
CREATE VIEW import_products AS SELECT p.*, (SELECT json_group_array(CAST(order_id AS TEXT)) FROM (SELECT DISTINCT * FROM order_products) WHERE product_id = p.id) AS sold_in FROM products p;
CREATE VIEW import_orders AS SELECT o.*,
  (SELECT json_group_array(CAST(product_id AS TEXT)) FROM (SELECT DISTINCT * FROM order_products) WHERE order_id = o.id) AS products,
  (SELECT json_group_array(CAST(id AS TEXT)) FROM lines WHERE order_id = o.id) AS lines
  FROM "Order list" o;
"#;

const IMPORTS: &str = r#"{"imports": [
  {"file": "shop.db", "table": "import_people", "as": "Person", "id_column": "person_id", "map": {"full_name": "name"}},
  {"file": "shop.db", "table": "import_companies", "as": "Company", "id_column": "id"},
  {"file": "shop.db", "table": "import_products", "as": "Product", "id_column": "id"},
  {"file": "shop.db", "table": "import_orders", "as": "Order", "id_column": "id", "map": {"customer_id": "customer"}},
  {"file": "shop.db", "table": "lines", "as": "Line", "id_column": "id", "map": {"order_id": "order", "product_id": "product"}}
]}"#;

const QUESTIONS: &[&str] = &[
    // Records, in the same order, with what they hold and link to.
    "Order",
    "Party",
    "Product",
    "Line",
    "Order|--follow|customer|--follow|products|--follow|lines",
    "Party|--where|name~d|--follow|orders",
    "Order|--where|lines.quantity>=3|--follow|products",
    // Filters on each type.
    "Party|--where|name=Ada O'Hara",
    "Party|--where|name~da",
    "Party|--where|name<B",
    "Party|--where|active=true",
    "Party|--where|active=false",
    "Party|--where|id=c1",
    "Party|--where|staff>7",
    "Party|--where|born<1990-01-01",
    "Order|--where|id=1",
    "Order|--where|id=01",
    "Order|--where|id>1",
    "Order|--where|id~1",
    "Order|--where|code=5",
    "Order|--where|code=5.0",
    "Order|--where|code<2",
    "Order|--where|total=19.99",
    "Order|--where|total>1e1",
    "Order|--where|total<=20",
    "Order|--where|fee=10",
    "Order|--where|fee<1",
    "Order|--where|status=open",
    "Order|--where|placed_at>=2026-12-01T00:00:00Z",
    "Order|--where|placed_at<2026-12-01T00:00:00+00:00",
    "Order|--where|placed_at=2026-12-05T14:30:00.5+05:30",
    "Order|--where|status=paid|--where|total>19.99",
    // Filters on linked records.
    "Order|--where|customer.name=Acme",
    "Order|--where|customer.active=true",
    "Order|--where|customer.staff=7",
    "Order|--where|customer.id=gone",
    "Order|--where|products.label=Ink",
    "Order|--where|lines.product.price>2",
    "Party|--where|orders.products.label=Pen",
    "Party|--where|orders.status=open|--where|active=false",
    "Product|--where|sold_in.customer.name~da",
    // What a filter leaves out, any of a list, and no value.
    "Party|--where|name!=Acme",
    "Party|--where|name=[Acme, ada, Nobody]",
    "Party|--where|name!=[Acme, ada]",
    "Party|--where|staff!=7",
    "Party|--where|staff is missing",
    "Party|--where|name is missing",
    "Party|--where|active is present",
    "Party|--where|orders is missing",
    "Party|--where|orders is present",
    "Order|--where|status!=paid",
    "Order|--where|status=[paid, open]",
    "Order|--where|status!=[paid, open]",
    "Order|--where|id!=[1, 10]",
    "Order|--where|code=[5, 7]",
    "Order|--where|code!=5",
    "Order|--where|fee!=0.1",
    "Order|--where|placed_at!=2026-12-05T14:30:00.5+05:30",
    "Order|--where|placed_at is missing",
    "Order|--where|fee is missing|--where|status is present",
    "Order|--where|customer is missing",
    "Order|--where|customer.name!=Acme",
    "Order|--where|customer.staff!=12",
    "Order|--where|customer.staff is missing",
    "Order|--where|products.label!=[Pen, Pad]",
    "Order|--where|products is missing|--total|count",
    "Order|--where|lines.product.price is present|--follow|lines",
    // Order, and no more than some.
    "Order|--sort|total",
    "Order|--sort|total:desc|--limit|3",
    "Order|--sort|placed_at:desc",
    "Order|--sort|status|--sort|id:desc|--limit|4",
    "Order|--sort|customer.name:desc",
    "Order|--sort|customer.name|--limit|2|--follow|customer|--follow|products",
    "Order|--sort|customer.staff|--limit|3|--where|status!=open",
    "Order|--sort|fee:desc|--limit|2|--follow|lines",
    "Order|--limit|2|--follow|products",
    "Order|--limit|0",
    "Party|--sort|name",
    "Party|--sort|name:desc|--limit|2|--follow|orders",
    "Party|--sort|active:desc|--limit|3",
    "Party|--sort|staff:desc|--limit|2",
    "Party|--sort|born:asc",
    "Party|--limit|4",
    "Order|--group-by|customer.name|--total|sum:total|--sort|sum:total:desc|--limit|2",
    "Order|--group-by|customer.name|--total|average_revenue|--sort|average_revenue:desc",
    "Order|--group-by|placed_at:month|--total|count|--sort|placed_at:month:desc|--limit|2",
    "Order|--group-by|status|--total|max:placed_at|--sort|max:placed_at:desc",
    "Order|--group-by|code|--sort|count:desc|--sort|code:desc",
    "Party|--group-by|orders.status|--sort|count:desc|--limit|1",
    // The latest for each value, and what is asked of it.
    "Order|--latest|placed_at|--for-each|customer.id",
    "Order|--latest|placed_at|--for-each|customer.id|--where|status=paid",
    "Order|--latest|placed_at|--for-each|customer.id|--then-where|status=paid",
    "Order|--latest|placed_at|--for-each|customer.id|--where|total>10|--then-where|customer.name~d|--then-where|fee<1",
    "Order|--latest|status|--for-each|status",
    "Order|--latest|total|--for-each|status|--sort|total:desc|--limit|1|--follow|customer|--follow|products",
    "Order|--latest|code|--for-each|customer.active|--follow|products|--follow|lines",
    "Order|--latest|fee|--for-each|status|--then-where|products is missing",
    "Order|--latest|customer.name|--for-each|status",
    "Order|--latest|customer.staff|--for-each|status",
    "Order|--latest|placed_at|--for-each|customer.id|--total|sum:total|--total|sum:lines.quantity|--total|distinct:products.id|--total|count",
    "Order|--latest|placed_at|--for-each|customer.id|--group-by|status|--having|count>1",
    "Order|--latest|placed_at|--for-each|status|--total|revenue|--group-by|customer.name",
    "Order|--where|id=99|--latest|placed_at|--for-each|status",
    "Line|--latest|order.placed_at|--for-each|product.id",
    "Line|--latest|price|--for-each|order.customer.id|--then-where|quantity>1",
    "Party|--latest|name|--for-each|active",
    "Party|--latest|name|--for-each|active|--then-where|staff>1",
    "Party|--latest|staff|--for-each|active|--follow|orders",
    "Party|--latest|id|--for-each|active|--where|staff is missing|--total|count",
    // Totals.
    "Order|--total|count|--total|sum:total|--total|average:total|--total|min:total|--total|max:total",
    "Order|--total|sum:fee|--total|min:fee|--total|max:placed_at",
    "Order|--where|status=paid|--where|id=3|--total|count|--total|sum:total|--total|min:total|--total|average:total",
    "Order|--total|sum:lines.quantity|--total|average:lines.price|--total|min:lines.price|--total|count",
    "Order|--total|sum:lines.quantity * lines.price|--total|max:lines.quantity * lines.price",
    "Order|--total|sum:lines.quantity * lines.product.price",
    "Order|--total|sum:total * fee|--total|average:total * fee",
    "Order|--total|sum:products.price|--total|average:products.price|--total|sum:total",
    "Order|--total|revenue|--total|average_revenue|--total|revenue / count|--total|sum:total / max:fee",
    "Order|--total|average:total / average:lines.quantity|--total|min:total / count",
    "Party|--total|count|--total|sum:orders.total|--total|average:orders.lines.quantity|--total|sum:staff",
    "Party|--total|average:staff|--total|min:born",
    // Different values.
    "Order|--total|distinct:customer.id|--total|distinct:customer.name|--total|distinct:code|--total|count",
    "Order|--total|distinct:total|--total|distinct:placed_at|--total|distinct:id|--total|distinct:status",
    "Order|--total|distinct:products.id|--total|count|--total|sum:total|--total|average:lines.quantity",
    "Order|--total|distinct:products.id|--total|distinct:lines.product.id|--total|distinct:products.label",
    "Order|--where|status=paid|--total|distinct:products.id",
    "Order|--where|id=99|--total|distinct:products.id|--total|distinct:code",
    "Order|--total|sum:total / distinct:customer.id|--total|distinct:products.id / count",
    "Order|--group-by|status|--total|distinct:products.id|--total|count|--total|max:placed_at",
    "Order|--group-by|products.label|--total|distinct:customer.id|--total|distinct:lines.id",
    "Order|--group-by|customer.name|--total|distinct:products.id|--sort|distinct:products.id:desc",
    "Party|--total|distinct:orders.products.id|--total|distinct:staff|--total|distinct:born|--total|count",
    "Party|--group-by|active|--total|distinct:orders.status",
    "Product|--total|distinct:sold_in.customer.id|--total|sum:price",
    "Order|--total|paid_products|--total|paid_products / count|--total|count",
    "Party|--where|name=Nobody|--group-by|name|--total|distinct:orders.id",
    // Groups with a total that matches.
    "Order|--group-by|customer.name|--total|sum:total|--having|sum:total>20",
    "Order|--group-by|customer.name|--total|sum:total|--total|count|--having|sum:total<30|--having|count=1|--sort|sum:total:desc|--limit|1",
    "Order|--group-by|status|--total|average:fee|--having|average:fee is missing",
    "Order|--group-by|status|--total|max:placed_at|--having|max:placed_at>=2026-12-31T10:00:00Z",
    "Order|--group-by|customer.id|--total|sum:lines.quantity * lines.price|--having|sum:lines.quantity * lines.price>=60.17",
    "Order|--group-by|customer.name|--total|average_revenue|--having|average_revenue!=0",
    "Order|--group-by|placed_at:month|--having|count>1|--having|placed_at:month>2026-11",
    "Order|--group-by|status|--total|distinct:products.id|--having|distinct:products.id=[1, 2]",
    "Order|--total|count|--having|count>100",
    // How many groups there are.
    "Order|--group-by|customer.id|--count-groups|customer.id",
    "Order|--group-by|customer.id|--total|sum:total|--having|sum:total>20|--count-groups|customer.id",
    "Order|--group-by|customer.id|--having|count>9|--count-groups|customer.id",
    "Order|--group-by|customer.id|--group-by|status|--count-groups|customer.id",
    "Order|--group-by|placed_at:month|--group-by|code|--count-groups|code|--sort|count:desc|--limit|2",
    "Order|--group-by|products.price|--group-by|customer.id|--count-groups|customer.id|--sort|products.price:desc",
    "Order|--group-by|status|--group-by|customer.id|--group-by|placed_at:year|--count-groups|customer.id",
    // Groups.
    "Order|--group-by|status",
    "Order|--group-by|code|--total|sum:total",
    "Order|--group-by|total",
    "Order|--group-by|fee",
    "Order|--group-by|placed_at:year|--total|count|--total|average:total",
    "Order|--group-by|placed_at:month|--group-by|status|--total|revenue|--total|count",
    "Order|--group-by|placed_at:day|--total|sum:total",
    "Order|--group-by|customer.name|--total|sum:total|--total|sum:lines.quantity",
    "Order|--group-by|customer.active|--total|average:total",
    "Order|--group-by|customer.born:year",
    "Order|--group-by|products.label|--total|count|--total|min:total",
    "Order|--group-by|products.price|--group-by|status",
    "Party|--group-by|active|--total|count|--total|sum:orders.total|--total|average:staff",
    "Party|--group-by|orders.status|--total|count",
    "Party|--group-by|name|--where|active=true",
    "Line|--group-by|order.customer.name|--total|sum:quantity * price",
    "Line|--group-by|product.label|--total|average:quantity * product.price",
];

struct Project(PathBuf);

impl Project {
    fn new(label: &str) -> Self {
        let name = format!("lattice-query-database-{}-{label}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ontology.yaml"), SCHEMA).unwrap();
        std::fs::write(dir.join("tables.yaml"), TABLES).unwrap();
        let project = Self(dir);
        project.sql(DATABASE);
        project
    }

    fn sql(&self, sql: &str) {
        let database = Connection::open(self.0.join("shop.db")).unwrap();
        database.execute_batch(sql).unwrap();
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        run_in(&self.0, args)
    }

    /// The answer from the database, and the SQL and notes that came with it.
    fn ask(&self, args: &str) -> (Value, String) {
        let args = [
            &words(args)[..],
            &["--database", "shop.db", "--format", "json"],
        ]
        .concat();
        let (code, out, err) = self.run(&args);
        assert_eq!(code, 0, "{args:?}: {out}{err}");
        (serde_json::from_str(&out).unwrap(), err)
    }

    fn refuse(&self, args: &str) -> String {
        let args = [&words(args)[..], &["--database", "shop.db"]].concat();
        let (code, out, err) = self.run(&args);
        assert_eq!(code, 1, "{args:?}: {out}{err}");
        assert_eq!(out, "", "{args:?}");
        err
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

/// Arguments split at `|`, as filters and totals have spaces.
fn words(args: &str) -> Vec<&str> {
    ["query"].into_iter().chain(args.split('|')).collect()
}

/// Leaves out where a record came from, which a database row does not have.
fn plain(mut answer: Value) -> Value {
    let strip = |record: &mut Value| {
        for key in ["source", "updated_at", "valid_from", "valid_to"] {
            record.as_object_mut().unwrap().remove(key);
        }
        // An import keeps an empty list of links.
        if let Some(relations) = record.get_mut("relations").and_then(Value::as_object_mut) {
            relations.retain(|_, ids| !ids.as_array().unwrap().is_empty());
        }
    };
    for record in answer.as_array_mut().unwrap() {
        strip(record);
        if let Some(followed) = record.get_mut("followed").and_then(Value::as_object_mut) {
            for target in followed
                .values_mut()
                .flat_map(|all| all.as_array_mut().unwrap())
            {
                strip(target);
            }
        }
    }
    answer
}

#[test]
fn a_database_gives_the_answers_that_its_records_give() {
    let project = Project::new("same");
    std::fs::write(project.0.join("imports.json"), IMPORTS).unwrap();
    let (code, out, err) = project.run(&["import", "--all"]);
    assert_eq!(code, 0, "{out}{err}");

    same_answers(&project, |question| project.ask(question), plain);
}

/// Asks each question of the records, and of a database with the same rows.
fn same_answers(
    project: &Project,
    ask: impl Fn(&str) -> (Value, String),
    plain: fn(Value) -> Value,
) {
    let mut different = Vec::new();
    for question in QUESTIONS {
        let args = [&words(question)[..], &["--format", "json"]].concat();
        let (code, out, err) = project.run(&args);
        assert_eq!(code, 0, "{question}: {err}");
        let expected = plain(serde_json::from_str(&out).unwrap());
        let (found, sql) = ask(question);
        let found = plain(found);
        if found != expected {
            different.push(format!(
                "{question}\n{sql}\n   found {found}\nexpected {expected}"
            ));
        }
    }
    assert!(different.is_empty(), "{}", different.join("\n\n"));
}

#[test]
fn the_sql_is_shown_and_gives_the_answer_by_itself() {
    let project = Project::new("sql");
    let before = std::fs::read(project.0.join("shop.db")).unwrap();
    let (code, out, err) = project.run(&[
        "query",
        "Order",
        "--where",
        "status=paid",
        "--group-by",
        "customer.name",
        "--total",
        "sum:total",
        "--database",
        "shop.db",
    ]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        "customer.name\tsum:total\n\"\"\t20\nAcme\t29.99\nAda O'Hara\t19.99\n".replace("\"\"", "")
    );
    let sql = err.trim_start_matches(|item| item != 'S');
    let database = Connection::open(project.0.join("shop.db")).unwrap();
    let mut statement = database.prepare(sql).unwrap();
    let rows = statement.query_map([], |row| row.get::<_, f64>(1)).unwrap();
    assert_eq!(
        rows.map(Result::unwrap).collect::<Vec<_>>(),
        [20.0, 29.99, 19.99]
    );
    assert_eq!(std::fs::read(project.0.join("shop.db")).unwrap(), before);
    assert!(!project.0.join("data").exists());
}

#[test]
fn groups_by_time_are_in_utc() {
    let project = Project::new("utc");
    let (rows, _) = project.ask("Order|--where|id=3|--group-by|placed_at|--total|min:placed_at");
    assert_eq!(rows[0]["group"]["placed_at"], "2026-11-30T19:30:00Z");
    assert_eq!(rows[0]["totals"]["min:placed_at"], "2026-11-30T19:30:00Z");
    let (rows, _) = project.ask("Order|--where|id=2|--total|max:placed_at");
    assert_eq!(rows[0]["totals"]["max:placed_at"], "2026-12-05T09:00:00.5Z");
}

#[test]
fn names_that_the_database_does_not_have_are_reported() {
    let project = Project::new("names");
    let tables = |text: &str| std::fs::write(project.0.join("tables.yaml"), text).unwrap();

    tables("tables:\n  Product:\n    table: goods\n");
    let err = project.refuse("Product");
    assert!(err.contains("has no table 'goods'"), "{err}");
    assert!(err.contains("order_products"), "{err}");

    tables("tables:\n  Product:\n    table: products\n    columns: {label: title}\n");
    let err = project.refuse("Product");
    assert!(
        err.contains(
            "table 'products' has no column 'title' for Product.label; it has: id, label, price"
        ),
        "{err}"
    );

    // A column that nobody named is only needed by a query that uses it.
    project.sql("ALTER TABLE products DROP COLUMN price");
    tables("tables:\n  Product:\n    table: products\n");
    let (rows, err) = project.ask("Product|--where|label=Pen");
    assert_eq!(rows[0]["attrs"], serde_json::json!({"label": "Pen"}));
    assert!(err.contains("no place for Product.price"), "{err}");
    let err = project.refuse("Product|--total|sum:price");
    assert!(err.contains("has no column 'price'"), "{err}");

    let err = project.refuse("Order");
    assert!(
        err.contains("'Order' has no table; name it in tables.yaml"),
        "{err}"
    );
    let err = project.refuse("Product|--where|sold_in.code=5");
    assert!(err.contains("'Order' has no table"), "{err}");

    tables("tables:\n  Product:\n    table: products\n  Order:\n    table: Order list\n    links:\n      products: {table: order_products, from: order_id, to: item}\n");
    let err = project.refuse("Order");
    assert!(
        err.contains("'order_products' has no column 'item'"),
        "{err}"
    );

    tables("tables:\n  Product:\n    table: products\n  Order:\n    table: Order list\n");
    let err = project.refuse("Order|--where|products.label=Pen");
    assert!(
        err.contains("does not say where the links of Order.products are"),
        "{err}"
    );

    tables("tables:\n  Party:\n    table: people\n    id: person_id\n  Person:\n    table: people\n    id: person_id\n");
    let err = project.refuse("Party|--total|count");
    assert!(err.contains("both name the table 'people'"), "{err}");
}

/// The shop has an order for the customer 'gone' and the product 99, which are in no table.
const BROKEN_LINKS: &[(&str, &[&str])] = &[
    (
        "Order|--total|distinct:customer.id",
        &["1 of 5 links of Order.customer lead to a record that is not in the database"],
    ),
    (
        "Order|--where|customer.name~a",
        &["1 of 5 links of Order.customer"],
    ),
    (
        "Order|--follow|customer",
        &["1 of 5 links of Order.customer"],
    ),
    (
        "Order|--latest|placed_at|--for-each|customer.id",
        &["1 of 5 links of Order.customer"],
    ),
    (
        "Order|--group-by|products.label",
        &["1 of 6 links of Order.products"],
    ),
    // The same links from the other side.
    (
        "Party|--total|sum:orders.total",
        &["1 of 5 links of Order.customer"],
    ),
    ("Order|--total|count", &[]),
    ("Order|--total|sum:lines.quantity", &[]),
    (
        "Line|--group-by|order.customer.name",
        &["1 of 5 links of Order.customer"],
    ),
];

fn check_notes(ask: impl Fn(&str) -> (Value, String)) {
    for (question, notes) in BROKEN_LINKS {
        let (_, err) = ask(question);
        assert_eq!(
            err.matches(" links of ").count(),
            notes.len(),
            "{question}: {err}"
        );
        for note in *notes {
            assert!(err.contains(note), "{question}: {err}");
        }
    }
}

#[test]
fn links_to_records_that_are_not_there_are_noted() {
    check_notes(|question| Project::new("links").ask(question));
}

#[test]
fn a_value_that_sql_would_misread_is_refused() {
    let project = Project::new("values");
    project.sql("UPDATE lines SET price = '1,200.00' WHERE id = 101");
    let err = project.refuse("Line|--total|sum:price");
    assert!(
        err.contains("holds '1,200.00', which cannot be read as the decimal of Line.price"),
        "{err}"
    );
    project.sql("UPDATE \"Order list\" SET placed_at = '12/05/2026' WHERE id = 1");
    let err = project.refuse("Order|--group-by|placed_at:month");
    assert!(err.contains("holds '12/05/2026'"), "{err}");
    project.sql("UPDATE people SET active = 'Y' WHERE person_id = 'p1'");
    let err = project.refuse("Person|--where|active=true");
    assert!(err.contains("holds 'Y'"), "{err}");
}

#[test]
fn a_filter_value_stays_a_value() {
    let project = Project::new("quotes");
    let (rows, _) = project.ask("Party|--where|name=x' OR 1=1 --");
    assert_eq!(rows, serde_json::json!([]));
}

#[test]
fn history_and_missing_files_are_refused() {
    let project = Project::new("refused");
    let err = project.refuse("Order|--as-of|2026-12-01T00:00:00Z");
    assert!(err.contains("a database has no history"), "{err}");
    let (code, _, err) = project.run(&["query", "Order", "--database", "none.db"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("cannot read none.db"), "{err}");
    assert!(!project.0.join("none.db").exists());
}

#[test]
fn saved_questions_run_on_a_database() {
    let project = Project::new("questions");
    let ask = |expected: &str| {
        let suite = format!(
            r#"{{"questions": [
              {{"question": "Who is Acme?", "query": {{"class": "Company", "where": ["name=Acme"]}}, "expected": [{{"id": "c1"}}]}},
              {{"question": "What is revenue?", "query": {{"class": "Order", "totals": ["revenue"]}}, "expected": [{{"totals": {{"revenue": {expected}}}}}]}}
            ]}}"#
        );
        std::fs::write(project.0.join("competency-questions.json"), suite).unwrap();
        project.run(&["test", "--database", "shop.db"])
    };
    let (code, out, err) = ask("60.37");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(out, "PASS Who is Acme?\nPASS What is revenue?\n");
    let (code, out, _) = ask("1");
    assert_eq!(code, 1);
    assert!(
        out.contains("Actual: ") && out.contains("SELECT SUM("),
        "{out}"
    );
    // The SQL holds filter values, so this output leaves it out too.
    let (code, out, _) = project.run(&["test", "--question-numbers", "--database", "shop.db"]);
    assert_eq!(
        (code, out.as_str()),
        (1, "PASS question 1\nFAIL question 2\n")
    );
}

#[test]
fn assistants_get_the_sql_with_the_answer() {
    let project = Project::new("mcp");
    let mut child = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(["mcp", ".", "--database", "shop.db"])
        .current_dir(&project.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    std::fs::write(
        project.0.join("competency-questions.json"),
        r#"{"questions": [{"question": "Orders?", "query": {"class": "Order", "totals": ["count"]}, "expected": [{"totals": {"count": 6}}]}]}"#,
    )
    .unwrap();
    let calls = [
        (
            "query_records",
            r#"{"class": "Order", "totals": ["revenue"]}"#,
        ),
        (
            "query_records",
            r#"{"class": "Order", "filters": ["id=1"]}"#,
        ),
        ("run_questions", "{}"),
        (
            "query_records",
            r#"{"class": "Order", "totals": ["distinct:customer.id"]}"#,
        ),
    ];
    let mut input = child.stdin.take().unwrap();
    for (name, arguments) in calls {
        writeln!(
            input,
            r#"{{"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {{"name": "{name}", "arguments": {arguments}}}}}"#
        )
        .unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    let answers: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| {
            let line: Value = serde_json::from_str(line).unwrap();
            serde_json::from_str(line["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
        })
        .collect();
    assert_eq!(answers[0]["rows"][0]["totals"]["revenue"], 60.37);
    assert!(answers[0]["sql"][0]
        .as_str()
        .unwrap()
        .starts_with("SELECT SUM("));
    assert_eq!(answers[1]["rows"][0]["id"], "1");
    assert!(answers[1]["rows"][0].get("updated_at").is_none());
    assert_eq!(answers[2]["passed"], true);
    let notes = answers[3]["notes"].to_string();
    assert!(notes.contains("1 of 5 links of Order.customer"), "{notes}");
}

#[cfg(feature = "postgres")]
mod postgres_server {
    use super::*;
    use postgres::{Client, NoTls};

    const NATIVE: &str = r#"
CREATE TYPE order_status AS ENUM ('paid', 'open');
CREATE DOMAIN money_amount AS numeric(12, 2);
CREATE TABLE people (person_id varchar(10) PRIMARY KEY, full_name text, active boolean, born date);
INSERT INTO people VALUES ('p1', 'Ada O''Hara', true, '1990-02-03'), ('p2', 'ada', false, NULL), ('p3', '', NULL, '1985-12-31');
CREATE TABLE companies (id char(2) PRIMARY KEY, name varchar(50), active boolean, staff smallint);
INSERT INTO companies VALUES ('c1', 'Acme', true, 12), ('c2', 'Bolt', false, 7);
CREATE TABLE products (id serial PRIMARY KEY, label text, price money_amount);
INSERT INTO products VALUES (7, 'Pen', 1.1), (8, 'Ink', 20), (10, 'Pad', NULL);
CREATE TABLE "Order list" (id bigserial PRIMARY KEY, customer_id text, placed_at timestamptz, status order_status, code integer, "Total" numeric, fee numeric(8, 3));
INSERT INTO "Order list" VALUES
  (1, 'p1', '2026-11-30 23:59:59Z', 'paid', 5, 19.99, 0.1),
  (2, 'c1', '2026-12-05T09:00:00.5Z', 'paid', 12, 29.99, 0.2),
  (3, 'p1', '2026-12-01T01:00:00+05:30', 'open', NULL, 10.01, NULL),
  (4, 'gone', '2026-12-31 10:00:00Z', 'paid', 5, 20, 10),
  (10, NULL, NULL, NULL, 120, NULL, NULL),
  (11, 'c2', '2027-01-01T00:00:00Z', 'open', 7, 0.1, 9);
CREATE TABLE order_products (order_id bigint, product_id integer);
INSERT INTO order_products VALUES (1, 7), (1, 8), (1, 7), (2, 8), (3, 10), (4, 99);
CREATE TABLE lines (id integer PRIMARY KEY, order_id bigint, product_id integer, quantity integer, price numeric(10, 2));
INSERT INTO lines VALUES (101, 1, 7, 3, 19.99), (102, 1, 8, 2, 0.1), (103, 2, 8, 1, 0.2), (104, 3, 10, 4, NULL), (105, 11, 7, 7, 1.15);
"#;

    /// Types that hold the same values in another way, and links whose types differ from the ids.
    const LOOSE: &str = r#"
CREATE TABLE people (person_id text, full_name text, active integer, born text);
INSERT INTO people VALUES ('p1', 'Ada O''Hara', 1, '1990-02-03'), ('p2', 'ada', 0, ''), ('p3', '', NULL, '1985-12-31');
CREATE TABLE companies (id text, name text, active text, staff text);
INSERT INTO companies VALUES ('c1', 'Acme', 'true', '12'), ('c2', 'Bolt', 'false', '7');
CREATE VIEW products AS SELECT * FROM (VALUES ('7', 'Pen', 1.1::float8), ('8', 'Ink', 20), ('10', 'Pad', NULL)) AS item (id, label, price);
CREATE TABLE "Order list" (id integer, customer_id varchar(9), placed_at text, status text, code text, total real, fee text);
INSERT INTO "Order list" VALUES
  (1, 'p1', '2026-11-30 23:59:59', 'paid', '5', 19.99, '0.1'),
  (2, 'c1', '2026-12-05T09:00:00.5Z', 'paid', '12', 29.99, '0.2'),
  (3, 'p1', '2026-12-01T01:00:00+05:30', 'open', NULL, 10.01, ''),
  (4, 'gone', '2026-12-31 10:00:00', 'paid', '5', 20, '10'),
  (10, NULL, NULL, '', '120', NULL, NULL),
  (11, 'c2', '2027-01-01T00:00:00Z', 'open', '7', 0.1, '9');
CREATE TABLE order_products (order_id text, product_id integer);
INSERT INTO order_products VALUES ('1', 7), ('1', 8), ('1', 7), ('2', 8), ('3', 10), ('4', 99);
CREATE TABLE lines (id text, order_id text, product_id numeric, quantity float8, price text);
INSERT INTO lines VALUES ('101', '1', 7, 3, '19.99'), ('102', '1', 8, 2, '0.1'), ('103', '2', 8, 1, '0.2'), ('104', '3', 10, 4, NULL), ('105', '11', 7, 7, '1.15');
"#;

    /// A schema of the server for one test.
    struct Server {
        project: Project,
        client: Client,
        address: String,
        schema: String,
    }

    impl Server {
        fn new(label: &str, tables: &str) -> Self {
            let server = std::env::var("LATTICE_POSTGRES").expect("LATTICE_POSTGRES is set");
            let schema = format!("lattice_{}_{label}", std::process::id());
            let mut client = Client::connect(&server, NoTls).unwrap();
            client
                .batch_execute(&format!(
                    "CREATE SCHEMA {schema}; SET search_path = {schema}; {tables}"
                ))
                .unwrap();
            let project = Project::new(&format!("postgres-{label}"));
            let names = TABLES.replace("main.companies", &format!("{schema}.companies"));
            std::fs::write(project.0.join("tables.yaml"), names).unwrap();
            let mark = if server.contains('?') { '&' } else { '?' };
            Self {
                project,
                client,
                address: format!("{server}{mark}options=-csearch_path%3D{schema}"),
                schema,
            }
        }

        fn run(&self, args: &[&str]) -> (i32, String, String) {
            let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
                .args(args)
                .current_dir(&self.project.0)
                .env("SHOP_DB", &self.address)
                .output()
                .unwrap();
            (
                output.status.code().unwrap_or(-1),
                String::from_utf8(output.stdout).unwrap(),
                String::from_utf8(output.stderr).unwrap(),
            )
        }

        fn ask(&self, args: &str) -> (Value, String) {
            let args = [
                &words(args)[..],
                &["--database", "env:SHOP_DB", "--format", "json"],
            ]
            .concat();
            let (code, out, err) = self.run(&args);
            assert_eq!(code, 0, "{args:?}: {out}{err}");
            (serde_json::from_str(&out).unwrap(), err)
        }

        fn refuse(&self, args: &str) -> String {
            let args = [&words(args)[..], &["--database", "env:SHOP_DB"]].concat();
            let (code, out, err) = self.run(&args);
            assert_eq!((code, out.as_str()), (1, ""), "{args:?}: {err}");
            err
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            let drop = format!("DROP SCHEMA IF EXISTS {0}_other, {0} CASCADE", self.schema);
            let _ = self.client.batch_execute(&drop);
        }
    }

    /// PostgreSQL gives times in UTC, and a whole number in place of `20.0`.
    fn by_value(answer: Value) -> Value {
        fn numbers(value: &mut Value) {
            match value {
                Value::Number(number) => *value = number.as_f64().into(),
                Value::Array(items) => items.iter_mut().for_each(numbers),
                Value::Object(items) => items.values_mut().for_each(numbers),
                _ => {}
            }
        }
        let text = plain(answer).to_string();
        let text = text.replace("2026-12-01T01:00:00+05:30", "2026-11-30T19:30:00Z");
        let mut answer = serde_json::from_str(&text).unwrap();
        numbers(&mut answer);
        answer
    }

    fn check_answers(server: &Server) {
        std::fs::write(server.project.0.join("imports.json"), IMPORTS).unwrap();
        let (code, out, err) = server.project.run(&["import", "--all"]);
        assert_eq!(code, 0, "{out}{err}");
        same_answers(&server.project, |question| server.ask(question), by_value);
        check_notes(|question| server.ask(question));
    }

    #[test]
    #[ignore = "needs a PostgreSQL server"]
    fn native_types_give_the_answers_that_records_give() {
        check_answers(&Server::new("native", NATIVE));
    }

    #[test]
    #[ignore = "needs a PostgreSQL server"]
    fn loose_types_give_the_answers_that_records_give() {
        check_answers(&Server::new("loose", LOOSE));
    }

    #[test]
    #[ignore = "needs a PostgreSQL server"]
    fn the_address_is_never_shown() {
        let server = Server::new("address", NATIVE);
        let run = |address: &str, database: &str| {
            let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
                .args(["query", "Order", "--database", database])
                .current_dir(&server.project.0)
                .env("SHOP_DB", address)
                .output()
                .unwrap();
            assert!(!output.status.success());
            let shown = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
            assert!(!shown.contains("s3cret"), "{shown}");
            shown
        };
        let shown = run("postgres://reader:s3cret@127.0.0.1:1/shop", "env:SHOP_DB");
        assert!(
            shown.contains("cannot open the database in 'SHOP_DB'"),
            "{shown}"
        );
        let shown = run("postgres://reader:s3cret@[bad", "env:SHOP_DB");
        assert!(
            shown.contains("does not hold a PostgreSQL address"),
            "{shown}"
        );
        let shown = run("", "env:NO_SUCH_DB");
        assert!(shown.contains("NO_SUCH_DB"), "{shown}");
        let shown = run("", "postgres://reader:s3cret@127.0.0.1/shop");
        assert!(shown.contains("as in env:SHOP_DB"), "{shown}");
    }

    #[test]
    #[ignore = "needs a PostgreSQL server"]
    fn wrong_values_names_and_types_are_refused() {
        let mut server = Server::new("refused", LOOSE);
        let schema = server.schema.clone();
        let mut sql = |sql: &str| server.client.batch_execute(sql).unwrap();
        sql("UPDATE lines SET price = '1,200.00' WHERE id = '101'");
        sql("UPDATE \"Order list\" SET placed_at = '12/05/2026' WHERE id = 1");
        sql("ALTER TABLE companies DROP COLUMN staff; ALTER TABLE companies ADD staff bytea");
        let err = server.refuse("Line|--total|sum:price");
        assert!(
            err.contains("holds '1,200.00', which cannot be read"),
            "{err}"
        );
        let err = server.refuse("Order|--group-by|placed_at:month");
        assert!(err.contains("holds '12/05/2026'"), "{err}");
        let err = server.refuse("Company|--total|sum:staff");
        assert!(
            err.contains("has a type that cannot be read as the integer"),
            "{err}"
        );
        let tables = "tables:\n  Product:\n    table: goods\n";
        std::fs::write(server.project.0.join("tables.yaml"), tables).unwrap();
        let err = server.refuse("Product");
        assert!(err.contains("has no table 'goods'"), "{err}");
        assert!(err.contains("order_products"), "{err}");
        assert!(!err.contains(&format!("{schema}.order_products")), "{err}");
    }

    #[test]
    #[ignore = "needs a PostgreSQL server"]
    fn uuids_arrays_and_other_schemas_can_be_read() {
        let mut server = Server::new("types", NATIVE);
        let other = format!("{}_other", server.schema);
        server
            .client
            .batch_execute(&format!(
                r#"CREATE SCHEMA {other};
CREATE TABLE {other}."Makers" (id uuid PRIMARY KEY, "Name" text, tags text[], extra jsonb);
INSERT INTO {other}."Makers" VALUES
  ('5d1c1c0e-0f6e-4b0c-9a52-0a0f3f0a5b11', 'Zed', ARRAY['a, b', 'c'], '{{"x": 1}}'),
  ('00000000-0000-0000-0000-000000000002', 'émile', '{{}}', NULL);
CREATE TABLE {other}.items (id integer, maker text);
INSERT INTO {other}.items VALUES (1, '5d1c1c0e-0f6e-4b0c-9a52-0a0f3f0a5b11'), (2, NULL);"#
            ))
            .unwrap();
        let write = |name, text: &str| std::fs::write(server.project.0.join(name), text).unwrap();
        write(
            "ontology.yaml",
            "name: makers
version: 0.1.0
classes:
  Maker:
    description: Someone who makes things.
    attributes:
      name: {type: string}
      tags: {type: string, many: true}
      extra: {type: string}
    relations:
      items: {to: Item, many: true, inverse: maker}
  Item:
    description: Something made.
    relations:
      maker: {to: Maker}
",
        );
        write(
            "tables.yaml",
            &format!("tables:\n  Maker:\n    table: postgres.{other}.Makers\n  Item:\n    table: {other}.items\n"),
        );
        let (rows, _) = server.ask("Maker|--sort|name");
        assert_eq!(rows[0]["attrs"]["tags"], serde_json::json!(["a, b", "c"]));
        assert_eq!(rows[0]["attrs"]["extra"], r#"{"x": 1}"#);
        assert_eq!(rows[0]["relations"]["items"], serde_json::json!(["1"]));
        assert_eq!(
            rows[1]["attrs"],
            serde_json::json!({"name": "émile", "tags": []})
        );
        for question in [
            "Maker|--where|id=5d1c1c0e-0f6e-4b0c-9a52-0a0f3f0a5b11",
            "Maker|--where|items.id=1",
            "Maker|--where|items is present",
            "Item|--where|maker.name~e",
        ] {
            assert_eq!(
                server.ask(question).0.as_array().unwrap().len(),
                1,
                "{question}"
            );
        }
        assert_eq!(server.ask("Maker|--where|id=5D1C").0, serde_json::json!([]));
        let (rows, _) = server.ask("Item|--group-by|maker.name|--total|count");
        assert_eq!(rows[1]["group"]["maker.name"], "Zed");
    }

    #[test]
    #[ignore = "needs a PostgreSQL server"]
    fn saved_questions_and_assistants_ask_the_server() {
        let server = Server::new("mcp", NATIVE);
        std::fs::write(
            server.project.0.join("competency-questions.json"),
            r#"{"questions": [{"question": "What is revenue?", "query": {"class": "Order", "totals": ["revenue"]}, "expected": [{"totals": {"revenue": 60.37}}]}]}"#,
        )
        .unwrap();
        let (code, out, err) = server.run(&["test", "--database", "env:SHOP_DB"]);
        assert_eq!(
            (code, out.as_str()),
            (0, "PASS What is revenue?\n"),
            "{err}"
        );

        let mut child = Command::new(env!("CARGO_BIN_EXE_lattice"))
            .args(["mcp", ".", "--database", "env:SHOP_DB"])
            .current_dir(&server.project.0)
            .env("SHOP_DB", &server.address)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), r#"{{"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {{"name": "query_records", "arguments": {{"class": "Order", "totals": ["revenue"]}}}}}}"#).unwrap();
        let output = child.wait_with_output().unwrap();
        let answer = String::from_utf8(output.stdout).unwrap();
        assert!(answer.contains("60.37"), "{answer}");
    }
}
