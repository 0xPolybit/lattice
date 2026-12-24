//! Owners, and the warning when a definition changes after a person agreed with it.

use std::path::PathBuf;
use std::process::Command;

const DESIGN: &str = "name: shop
version: 0.1.0
enums:
  Status:
    values: [open, paid]
classes:
  Order:
    description: A purchase.   # agreed in the spring
    owner: sales
    attributes:
      amount: {type: decimal}
      status: {type: Status}
    metrics:
      revenue: {total: sum:amount, where: [status=paid], synonyms: [turnover]}
";

struct Project(PathBuf);

impl Project {
    fn new(label: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("lattice-reviews-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        let project = Self(path);
        project.write(DESIGN);
        project
    }

    fn read(&self) -> String {
        std::fs::read_to_string(self.0.join("ontology.yaml")).unwrap()
    }

    fn write(&self, text: &str) {
        std::fs::write(self.0.join("ontology.yaml"), text).unwrap();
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

    /// The terms that `check` says changed after their review.
    fn changed(&self) -> Vec<String> {
        let (code, text) = self.run(&["check"]);
        assert_eq!(code, 0, "{text}");
        text.lines()
            .filter_map(|line| {
                line.strip_prefix("warning[LAT-W004]: '")?
                    .split('\'')
                    .next()
            })
            .map(str::to_string)
            .collect()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn mark(project: &Project) {
    let terms = [
        "mark-reviewed",
        "Order",
        "Order.revenue",
        "Status",
        "--by",
        "Ada",
    ];
    let (code, text) = project.run(&terms);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_change_after_a_review_is_a_warning_until_it_is_reviewed_again() {
    let project = Project::new("change");
    assert!(project.changed().is_empty());
    mark(&project);
    let reviewed = project.read();
    assert!(reviewed.contains("# agreed in the spring"), "{reviewed}");
    assert!(project.changed().is_empty());

    for (from, to, changed) in [
        ("[open, paid]", "[open, paid, void]", "Status"),
        ("A purchase.", "A purchase or a return.", "Order"),
        (
            "status: {type: Status}",
            "status: {type: Status, required: true}",
            "Order",
        ),
        ("status=paid", "status=open", "Order.revenue"),
        ("turnover", "sales", "Order.revenue"),
    ] {
        let edited = reviewed.replace(from, to);
        assert_ne!(edited, reviewed, "{from}");
        project.write(&edited);
        assert_eq!(project.changed(), [changed], "{from} to {to}");
    }
    for args in [
        &["show", "Order"][..],
        &["find", "revenue"],
        &["export", "markdown"],
    ] {
        let (_, text) = project.run(args);
        assert!(text.to_lowercase().contains("changed since"), "{text}");
    }
    mark(&project);
    assert!(project.changed().is_empty());

    // Neither the owner nor the layout is part of what was agreed.
    project.write(
        &project
            .read()
            .replace("owner: sales", "owner: finance")
            .replace("   # agreed in the spring", ""),
    );
    let (code, text) = project.run(&["fmt"]);
    assert_eq!(code, 0, "{text}");
    assert!(project.changed().is_empty());
    let (_, text) = project.run(&["show", "Order"]);
    assert!(
        text.contains("owner finance, reviewed by Ada on 20"),
        "{text}"
    );
}

#[test]
fn an_unknown_term_marks_nothing() {
    let project = Project::new("unknown");
    for term in ["Nobody", "Order.amount", "Order.profit"] {
        let (code, text) = project.run(&["mark-reviewed", "Order", term, "--by", "Ada"]);
        assert!(code == 2 && text.contains(term), "{text}");
        assert_eq!(project.read(), DESIGN);
    }
}

/// Another digest for the same definition would tell everyone that all they reviewed has changed.
#[test]
fn the_digest_of_a_definition_never_changes() {
    let (schema, _) = lattice_ontology::report::load_text(DESIGN);
    let schema = schema.unwrap();
    let order = &schema.classes[0];
    assert_eq!(
        [
            lattice_ontology::canon::class_digest(order),
            lattice_ontology::canon::metric_digest(&order.metrics[0]),
            lattice_ontology::canon::enum_digest(&schema.enums[0]),
        ],
        ["4a5e86cd7878", "c3c7152b31a7", "a7a5e579bd43"]
    );
}
