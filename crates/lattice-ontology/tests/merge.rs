//! Finding duplicate records and merging them, through the command line.

use std::path::PathBuf;
use std::process::Command;

const ONTOLOGY: &str = "\
name: people
version: 0.1.0
classes:
  Person:
    description: Someone.
    attributes:
      name:  {type: string}
      email: {type: string, unique: true}
      phone: {type: string, unique: true}
      tags:  {type: string, many: true}
    relations:
      referrer: {to: Person}
      knows:    {to: Person, many: true}
  Staff:
    description: Someone who works here.
    is_a: Person
  Order:
    description: A purchase.
    relations:
      buyer:    {to: Person, required: true}
      watchers: {to: Person, many: true}
";

/// A project that is removed when it goes out of scope.
struct Project(PathBuf);

impl Project {
    fn new(label: &str) -> Project {
        let dir =
            std::env::temp_dir().join(format!("lattice-merge-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ontology.yaml"), ONTOLOGY).unwrap();
        Project(dir)
    }

    /// Runs the command line in the project and returns its exit code and all of its output.
    fn run(&self, args: &[&str]) -> (i32, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_lattice"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.code().unwrap(), String::from_utf8(text).unwrap())
    }

    fn ok(&self, args: &[&str]) -> String {
        let (code, text) = self.run(args);
        assert_eq!(code, 0, "{args:?}: {text}");
        text
    }

    fn add(&self, class: &str, id: &str, attrs: &str) {
        self.ok(&["add", "record", class, id, "--attrs", attrs]);
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn duplicates_ignore_case_spacing_and_punctuation_within_one_class() {
    let p = Project::new("find");
    p.add(
        "Person",
        "a",
        r#"{"name":"Ada Lovelace","email":"ada@x.org"}"#,
    );
    p.add(
        "Person",
        "b",
        r#"{"name":"ada  love-lace","email":"ADA@x.org "}"#,
    );
    p.add("Person", "c", r#"{"name":"Grace","email":"g@x.org"}"#);
    p.add("Staff", "s", r#"{"name":"Ada Lovelace"}"#);

    let text = p.ok(&["duplicates", "Person"]);
    assert!(text.contains("Person email \"ada@x.org\": a, b"), "{text}");
    assert!(!text.contains("name"), "{text}");
    let text = p.ok(&["duplicates", "Person", "--by", "name"]);
    assert!(
        text.contains("Person name \"Ada Lovelace\": a, b"),
        "{text}"
    );
    assert!(!text.contains("Staff"), "{text}");

    assert!(p
        .ok(&["duplicates", "Staff", "--by", "name"])
        .contains("No duplicates"));
    assert_eq!(p.run(&["duplicates", "Order"]).0, 1);
    assert_eq!(p.run(&["duplicates", "Person", "--by", "nme"]).0, 1);
}

#[test]
fn a_merge_fills_gaps_combines_lists_and_moves_every_link() {
    let p = Project::new("merge");
    p.add("Person", "keep", r#"{"name":"Ada","tags":["a"]}"#);
    p.add(
        "Person",
        "dup",
        r#"{"name":"ada","phone":"1","tags":["a","b"]}"#,
    );
    p.add("Person", "friend", "{}");
    p.ok(&["add", "record", "Order", "o1"]);
    p.ok(&["link", "Order", "o1", "buyer", "dup"]);
    p.ok(&["link", "Order", "o1", "watchers", "dup"]);
    p.ok(&["link", "Order", "o1", "watchers", "keep"]);
    // The two link to each other, and each to someone else.
    p.ok(&["link", "Person", "keep", "knows", "dup"]);
    p.ok(&["link", "Person", "dup", "referrer", "keep"]);
    p.ok(&["link", "Person", "dup", "knows", "friend"]);
    p.ok(&["link", "Person", "friend", "referrer", "dup"]);

    // Without --yes and with no answer, nothing is written.
    let before = std::fs::read(p.0.join("data/person.jsonl")).unwrap();
    assert!(p
        .ok(&["merge", "Person", "keep", "dup"])
        .contains("Canceled"));
    assert_eq!(
        std::fs::read(p.0.join("data/person.jsonl")).unwrap(),
        before
    );

    let text = p.ok(&["merge", "Person", "keep", "dup", "--yes"]);
    assert!(text.contains(r#"name "ada" of 'dup' is dropped"#), "{text}");
    assert!(!text.contains("New problem"), "{text}");
    p.ok(&["check-data"]);

    let kept = p.ok(&["show-record", "Person", "keep", "--format", "json"]);
    let kept: serde_json::Value = serde_json::from_str(&kept).unwrap();
    let kept = kept.to_string();
    for part in [
        r#""phone":"1""#,
        r#""tags":["a","b"]"#,
        r#""knows":["friend"]"#,
    ] {
        assert!(kept.contains(part), "{part} in {kept}");
    }
    assert!(!kept.contains("referrer\":["), "{kept}");

    let order = p.ok(&["show-record", "Order", "o1", "--format", "json"]);
    assert!(!order.contains("\"dup\""), "{order}");
    let friend = p.ok(&["show-record", "Person", "friend", "--format", "json"]);
    assert!(friend.contains("\"keep\""), "{friend}");
    assert_eq!(p.run(&["show-record", "Person", "dup"]).0, 1);
    let log = std::fs::read_to_string(p.0.join("data/person.jsonl")).unwrap();
    assert!(log.contains(r#""source":"merge:keep""#), "{log}");

    p.ok(&["forget", "Person", "dup", "--yes"]);
    p.ok(&["check-data"]);
}

#[test]
fn a_merge_refuses_what_it_cannot_do() {
    let p = Project::new("refuse");
    p.add("Person", "a", "{}");
    p.add("Staff", "s", "{}");
    for (keep, other) in [("a", "a"), ("a", "nobody"), ("a", "s")] {
        assert_eq!(p.run(&["merge", "Person", keep, other, "--yes"]).0, 1);
    }
}

#[test]
fn an_import_skips_merged_rows_and_moves_their_links() {
    let p = Project::new("import");
    let people = "id,name\na,Ada\ndup,ada\nold,A\n";
    let orders = "id,buyer\no1,dup\no2,old\n";
    std::fs::write(p.0.join("people.csv"), people).unwrap();
    std::fs::write(p.0.join("orders.csv"), orders).unwrap();
    let import =
        |file: &str, class: &str| p.ok(&["import", file, "--as", class, "--id-column", "id"]);
    import("people.csv", "Person");
    // `old` goes into `dup`, which then goes into `a`.
    p.ok(&["merge", "Person", "dup", "old", "--yes"]);
    p.ok(&["merge", "Person", "a", "dup", "--yes"]);

    let text = import("people.csv", "Person");
    assert!(
        text.contains("skipped 'old', which was merged into 'a'"),
        "{text}"
    );
    assert!(
        text.contains("Imported 1 row(s) into Person; rejected 0 row(s); skipped 2 merged row(s)."),
        "{text}"
    );
    assert_eq!(p.run(&["show-record", "Person", "dup"]).0, 1);

    let text = import("orders.csv", "Order");
    assert!(text.contains("links to 'old' now point to 'a'"), "{text}");
    let order = p.ok(&["show-record", "Order", "o2", "--format", "json"]);
    assert!(!order.contains("\"old\""), "{order}");
    p.ok(&["check-data"]);

    // Adding the record again on purpose ends the redirect.
    p.add("Person", "dup", r#"{"name":"Someone else"}"#);
    let shown = p.ok(&["show-record", "Person", "dup"]);
    assert!(!shown.contains("merge:"), "{shown}");
    let text = import("people.csv", "Person");
    assert!(text.contains("skipped 1 merged row(s)"), "{text}");
    p.ok(&["delete", "Person", "dup"]);
    assert!(!import("people.csv", "Person").contains("skipped 'dup'"));
}
