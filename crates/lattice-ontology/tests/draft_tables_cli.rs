use std::path::{Path, PathBuf};
use std::process::Command;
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
