//! Runs the Python export under a real Python, which the other Python tests do not do. These tests are
//! ignored by default, because they need Python 3.10 or later: set LATTICE_PYTHON to the path of the
//! interpreter, or put `python` on the PATH, and run `cargo test -p lattice-ontology -- --ignored`.
//!
//! A module that does not import, or a check that fails, fails the test with Python's own error output.

use std::path::Path;
use std::process::Command;

use lattice_ontology::export::{export, Format};
use lattice_ontology::load_text;

fn python() -> String {
    std::env::var("LATTICE_PYTHON").unwrap_or_else(|_| "python".to_string())
}

fn repo_file(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// A design with a name and a version, followed by the given body.
fn design(body: &str) -> String {
    format!("name: shop\nversion: 0.1.0\ndescription: A test design.\n{body}")
}

/// The design written as Python, which must be written.
fn module_of(text: &str) -> String {
    let (schema, report) = load_text(text);
    assert!(!report.has_errors(), "{:#?}", report.diagnostics);
    match export(&schema.expect("the design loads"), Format::Python) {
        Ok(written) => written,
        Err(error) => panic!("the design should be written, but got {error:?}"),
    }
}

/// Imports the module, which is written to a folder of its own, and runs the check script on it. The script
/// gets the module's path as its argument. Python runs in isolated mode, so no user setting changes it.
fn run_check(name: &str, module: &str, check: &str) {
    let dir = std::env::temp_dir().join(format!("lattice-python-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder is created");
    let module_path = dir.join("models.py");
    std::fs::write(&module_path, module).expect("the module is written");
    let script_path = dir.join("check.py");
    std::fs::write(&script_path, check).expect("the check is written");
    let output = Command::new(python())
        .arg("-I")
        .arg(&script_path)
        .arg(&module_path)
        .output()
        .unwrap_or_else(|e| panic!("cannot run Python ({}): {e}", python()));
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        output.status.success(),
        "the module did not import, or a check failed:\n{stderr}\n--- module ---\n{module}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The loader that every check script starts with: it imports the module from the path it is given.
const LOAD: &str = r#"import importlib.util
import sys

spec = importlib.util.spec_from_file_location("models", sys.argv[1])
models = importlib.util.module_from_spec(spec)
# A dataclass looks its module up in sys.modules while the class is being made, as an import would register it.
sys.modules["models"] = models
spec.loader.exec_module(models)
"#;

#[test]
#[ignore = "needs Python 3.10 or later; run with cargo test -- --ignored"]
fn the_shop_module_imports_and_builds_its_classes() {
    let module = repo_file("tests/golden/export/shop.python.py");
    let check = format!(
        r#"{LOAD}
from datetime import datetime
from decimal import Decimal

order = models.Order(
    placed_at=datetime(2026, 1, 2, 3, 4),
    status=models.OrderStatus.pending,
    customer="c-1",
)
assert order.items == []
assert order.status.value == "pending" and isinstance(order.status, str)
product = models.Product(sku="s-1", price=Decimal("9.50"))
assert product.price == Decimal("9.50")
customer = models.Customer(name="Ada", email="ada@example.org")
assert customer.email == "ada@example.org"
try:
    models.Customer(name="Ada")
except TypeError:
    pass
else:
    raise AssertionError("a required field was not required")
print("ok")
"#
    );
    run_check("shop", &module, &check);
}

#[test]
#[ignore = "needs Python 3.10 or later; run with cargo test -- --ignored"]
fn names_that_python_accepts_are_usable() {
    let module = module_of(&design(
        r#"enums:
  Mood:
    values: [calm, in_progress, keys]
classes:
  Node:
    description: A node, with field names that look special.
    attributes:
      self: {type: string, required: true}
      cls: {type: string}
      kw_only: {type: string}
      _private: {type: string}
      mood: {type: Mood}
"#,
    ));
    let check = format!(
        r#"{LOAD}
node = models.Node(self="a", cls="b", kw_only="c", _private="d")
assert (node.self, node.cls, node.kw_only, node._private) == ("a", "b", "c", "d")
assert node.mood is None
assert models.Mood.calm.value == "calm"
assert models.Mood["in_progress"].value == "in_progress"
assert models.Mood("keys") is models.Mood.keys
print("ok")
"#
    );
    run_check("names", &module, &check);
}

#[test]
#[ignore = "needs Python 3.10 or later; run with cargo test -- --ignored"]
fn a_child_class_has_the_fields_of_its_parent() {
    let module = module_of(&design(
        r#"classes:
  Vip:
    description: A VIP.
    is_a: Party
    attributes:
      tier: {type: string, required: true}
  Party:
    description: A party.
    attributes:
      name: {type: string, required: true}
"#,
    ));
    let check = format!(
        r#"{LOAD}
vip = models.Vip(name="Ada", tier="gold")
assert isinstance(vip, models.Party)
assert (vip.name, vip.tier) == ("Ada", "gold")
try:
    models.Vip(tier="gold")
except TypeError:
    pass
else:
    raise AssertionError("the inherited required field was not required")
print("ok")
"#
    );
    run_check("inherit", &module, &check);
}
