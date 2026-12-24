use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "lattice-draft-tables-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("lattice runs");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn write_tables(root: &Path) {
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("customers.csv"),
        "id,name,email,signup_date,active\n\
         c1,Ada Lovelace,ada@example.org,2026-01-02,true\n\
         c2,Grace Hopper,grace@example.org,2026-02-03,false\n",
    )
    .unwrap();
    std::fs::write(
        data.join("orders.csv"),
        "id,customer_id,total,placed_at,status\n\
         o1,c1,19.99,2026-03-04T10:00:00Z,paid\n\
         o2,c2,5,2026-03-05T11:30:00Z,pending\n",
    )
    .unwrap();
    std::fs::write(
        data.join("shipments.json"),
        r#"[{"order_id": "o1", "carrier": "UPS", "delivered": true}, {"order_id": "o2", "carrier": "DHL", "delivered": false}]"#,
    )
    .unwrap();
}

#[test]
fn tables_become_classes_attributes_and_relations_without_a_support_threshold() {
    let scratch = Scratch::new();
    write_tables(scratch.path());

    let (code, _, stderr) = run(scratch.path(), &["ingest", "data"]);
    assert_eq!(code, 0, "{stderr}");
    // Three tables are three documents, so this threshold would reject any prose class.
    let (code, stdout, stderr) = run(scratch.path(), &["draft", "--min-support", "3"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let ontology = std::fs::read_to_string(scratch.path().join("draft/ontology.yaml")).unwrap();
    assert!(ontology.contains("  Customer:"), "{ontology}");
    assert!(ontology.contains("  Order:"), "{ontology}");
    assert!(ontology.contains("  Shipment:"), "{ontology}");
    assert!(ontology.contains("name: {type: string}"), "{ontology}");
    assert!(ontology.contains("signup_date: {type: date}"), "{ontology}");
    assert!(ontology.contains("active: {type: boolean}"), "{ontology}");
    assert!(ontology.contains("total: {type: decimal}"), "{ontology}");
    assert!(
        ontology.contains("placed_at: {type: datetime}"),
        "{ontology}"
    );
    assert!(
        ontology.contains("delivered: {type: boolean}"),
        "{ontology}"
    );
    assert!(ontology.contains("customer: {to: Customer}"), "{ontology}");
    assert!(ontology.contains("order: {to: Order}"), "{ontology}");
    assert!(!ontology.contains("customer_id:"), "{ontology}");
    assert!(!ontology.contains("order_id:"), "{ontology}");
    assert!(!ontology.contains("      id:"), "{ontology}");

    // Every table attribute is grounded in its header line or the JSON key.
    let evidence = std::fs::read_to_string(scratch.path().join("draft/evidence.jsonl")).unwrap();
    assert!(
        evidence.contains("id,customer_id,total,placed_at,status"),
        "{evidence}"
    );
    assert!(evidence.contains("\\\"order_id\\\""), "{evidence}");
}

#[test]
fn table_cells_are_not_read_as_prose_classes() {
    let scratch = Scratch::new();
    let data = scratch.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("notes.csv"),
        "id,body\nn1,Maria Garcia asked about Refunds\n",
    )
    .unwrap();

    let (code, _, stderr) = run(scratch.path(), &["ingest", "data"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(scratch.path(), &["draft", "--min-support", "1"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let ontology = std::fs::read_to_string(scratch.path().join("draft/ontology.yaml")).unwrap();
    assert!(ontology.contains("  Note:"), "{ontology}");
    assert!(!ontology.contains("MariaGarcia"), "{ontology}");
    assert!(!ontology.contains("Refunds"), "{ontology}");
}

#[test]
fn a_database_schema_is_drafted_from_what_it_declares() {
    let scratch = Scratch::new();
    std::fs::write(
        scratch.path().join("shop.sql"),
        "CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT NOT NULL);\n\
         CREATE TABLE orders (\n  id INTEGER PRIMARY KEY,\n  \
         buyer INTEGER NOT NULL REFERENCES customers(id),\n  \
         status TEXT CHECK (status IN ('pending', 'paid'))\n);\n\
         INSERT INTO customers VALUES (1, 'Maria Garcia has a Refund');\n",
    )
    .unwrap();

    let (code, _, stderr) = run(scratch.path(), &["ingest", "shop.sql"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(scratch.path(), &["draft"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let ontology = std::fs::read_to_string(scratch.path().join("draft/ontology.yaml")).unwrap();
    assert!(
        ontology.contains("buyer: {to: Customer, required: true}"),
        "{ontology}"
    );
    assert!(
        ontology.contains("status: {type: OrderStatus}"),
        "{ontology}"
    );
    assert!(
        ontology.contains(r#"OrderStatus: {values: ["pending","paid"]}"#),
        "{ontology}"
    );
    assert!(
        ontology.contains("name: {type: string, required: true}"),
        "{ontology}"
    );
    assert!(!ontology.contains("Refund"), "{ontology}");
    let evidence = std::fs::read_to_string(scratch.path().join("draft/evidence.jsonl")).unwrap();
    assert!(
        evidence.contains(r#""line":4,"quote":"buyer INTEGER NOT NULL REFERENCES customers(id)""#),
        "{evidence}"
    );
}

fn run_with_input(dir: &Path, args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("lattice runs");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().expect("lattice finishes");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// `custumer_id` is a typo for `customer_id`, so the draft keeps the relation and asks about it.
fn near_miss_project(scratch: &Scratch) -> PathBuf {
    let (code, stdout, stderr) = run(scratch.path(), &["init", "bookshop", "--template", "blank"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let project = scratch.path().join("bookshop");
    let data = project.join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("customers.csv"), "id,name\nc1,Ada Lovelace\n").unwrap();
    std::fs::write(
        data.join("orders.csv"),
        "id,custumer_id,total\no1,c1,19.99\n",
    )
    .unwrap();
    let (code, _, stderr) = run(&project, &["ingest", "data"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(&project, &["draft", "--min-support", "3"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    project
}

#[test]
fn near_miss_references_are_asked_about_and_review_shows_the_recommendation() {
    let scratch = Scratch::new();
    let project = near_miss_project(&scratch);

    let questions = std::fs::read_to_string(project.join("draft/questions.jsonl")).unwrap();
    assert!(
        questions.contains("Is custumer_id on Order a reference to Customer?"),
        "{questions}"
    );
    assert!(
        questions.contains("relation:Order:custumer:Customer"),
        "{questions}"
    );
    assert!(
        questions.contains("\"recommended\":\"accept\""),
        "{questions}"
    );
    let draft = std::fs::read_to_string(project.join("draft/ontology.yaml")).unwrap();
    assert!(draft.contains("custumer: {to: Customer}"), "{draft}");

    // Accept both classes, then reject every member card, so the relation is left out.
    let input = format!("a\na\n{}", "r\n".repeat(12));
    let (code, stdout, stderr) = run_with_input(&project, &["review", "draft/"], &input);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains(
            "Question: Is custumer_id on Order a reference to Customer? Recommended: accept."
        ),
        "{stdout}"
    );
    let ontology = std::fs::read_to_string(project.join("ontology.yaml")).unwrap();
    assert!(!ontology.contains("custumer"), "{ontology}");
}

#[test]
fn accepting_a_near_miss_question_adds_the_relation() {
    let scratch = Scratch::new();
    let project = near_miss_project(&scratch);

    let (code, stdout, stderr) =
        run_with_input(&project, &["review", "draft/", "--accept-all"], "y\n");
    assert_eq!(code, 0, "{stdout}{stderr}");
    let ontology = std::fs::read_to_string(project.join("ontology.yaml")).unwrap();
    assert!(ontology.contains("custumer"), "{ontology}");
    let (code, stdout, stderr) = run(&project, &["check"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
}

#[test]
fn json_lines_become_a_class_like_a_json_array() {
    let scratch = Scratch::new();
    let data = scratch.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("signups.jsonl"),
        "{\"id\": \"s1\", \"channel\": \"web\", \"seats\": 2}\n{\"id\": \"s2\", \"channel\": \"email\", \"seats\": 5}\n",
    )
    .unwrap();

    let (code, _, stderr) = run(scratch.path(), &["ingest", "data"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(scratch.path(), &["draft", "--min-support", "3"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let ontology = std::fs::read_to_string(scratch.path().join("draft/ontology.yaml")).unwrap();
    assert!(ontology.contains("  Signup:"), "{ontology}");
    assert!(ontology.contains("channel: {type: string}"), "{ontology}");
    assert!(ontology.contains("seats: {type: integer}"), "{ontology}");
    assert!(!ontology.contains("      id:"), "{ontology}");
}

fn project_with(scratch: &Scratch, files: &[(&str, String)]) -> PathBuf {
    let (code, stdout, stderr) = run(scratch.path(), &["init", "shop", "--template", "blank"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let project = scratch.path().join("shop");
    let inbox = project.join("inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    for (name, text) in files {
        std::fs::write(inbox.join(name), text).unwrap();
    }
    let (code, _, stderr) = run(&project, &["ingest", "inbox"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, stdout, stderr) = run(&project, &["draft"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    project
}

#[test]
fn values_decide_which_columns_are_references() {
    let scratch = Scratch::new();
    let project = project_with(
        &scratch,
        &[
            (
                "customers.csv",
                "id,name\nc1,Ada\nc2,Grace\nc3,Linus\n".into(),
            ),
            (
                "staff.csv",
                "staff_id,manager\ns1,s2\ns2,s3\ns3,s2\n".into(),
            ),
            (
                "orders.csv",
                // `placed_by` holds customer ids under another name, `customer_id` holds one that
                // is unknown, and `staff_id` holds none that are known.
                "id,placed_by,customer_id,staff_id,quantity\n\
                 1,c1,c1,x1,1\n2,c2,c9,x2,2\n3,c1,c2,x3,1\n"
                    .into(),
            ),
        ],
    );
    let draft = std::fs::read_to_string(project.join("draft/ontology.yaml")).unwrap();
    assert!(draft.contains("placed_by: {to: Customer}"), "{draft}");
    assert!(draft.contains("customer: {to: Customer}"), "{draft}");
    assert!(draft.contains("manager: {to: Staff}"), "{draft}");
    assert!(draft.contains("staff_id: {type: string}"), "{draft}");
    // 1 and 2 are also order ids, but whole numbers alone are not a reference.
    assert!(draft.contains("quantity: {type: integer}"), "{draft}");

    let questions = std::fs::read_to_string(project.join("draft/questions.jsonl")).unwrap();
    assert!(
        questions.contains("Is placed_by on Order a reference to Customer? All 2 of its different values are Customer ids."),
        "{questions}"
    );
    assert!(
        questions.contains("Only 2 of its 3 different values are Customer ids."),
        "{questions}"
    );
}

fn orders_with_status() -> String {
    let mut text = "id,status,city\n".to_string();
    for number in 0..12 {
        let status = ["paid", "pending", "shipped"][number % 3];
        text.push_str(&format!("o{number},{status},City {number}\n"));
    }
    text
}

#[test]
fn a_few_repeated_values_become_an_enum_after_review() {
    let scratch = Scratch::new();
    let project = project_with(&scratch, &[("orders.csv", orders_with_status())]);
    let draft = std::fs::read_to_string(project.join("draft/ontology.yaml")).unwrap();
    assert!(
        draft.contains(r#"OrderStatus: {values: ["paid","pending","shipped"]}"#),
        "{draft}"
    );
    assert!(draft.contains("status: {type: OrderStatus}"), "{draft}");
    assert!(draft.contains("city: {type: string}"), "{draft}");

    let (code, stdout, stderr) =
        run_with_input(&project, &["review", "draft/", "--accept-all"], "y\n");
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains("allowed values of Order.status: only paid, pending, shipped"),
        "{stdout}"
    );
    assert!(stdout.contains(r#"orders.csv:2  "paid""#), "{stdout}");
    let ontology = std::fs::read_to_string(project.join("ontology.yaml")).unwrap();
    assert!(ontology.contains("type: OrderStatus"), "{ontology}");
    let (code, stdout, stderr) = run(&project, &["check"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
}

#[test]
fn a_rejected_value_list_leaves_text_and_is_remembered() {
    let scratch = Scratch::new();
    let project = project_with(&scratch, &[("orders.csv", orders_with_status())]);
    // Accept the class and both attributes, then reject the list.
    let (code, stdout, stderr) = run_with_input(&project, &["review", "draft/"], "a\na\na\nr\ny\n");
    assert_eq!(code, 0, "{stdout}{stderr}");
    let ontology = std::fs::read_to_string(project.join("ontology.yaml")).unwrap();
    assert!(ontology.contains("status"), "{ontology}");
    assert!(!ontology.contains("OrderStatus"), "{ontology}");

    std::fs::remove_dir_all(project.join("draft")).unwrap();
    let (code, stdout, stderr) = run(&project, &["draft"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let draft = std::fs::read_to_string(project.join("draft/ontology.yaml")).unwrap();
    assert!(!draft.contains("OrderStatus"), "{draft}");
}
