//! Golden tests: the printed output for a known file must match the saved output exactly.

use std::path::Path;

use lattice_ontology::show::overview;
use lattice_ontology::{check_text, load_text, render};

#[test]
fn the_typo_report_matches_the_golden_file() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text =
        std::fs::read_to_string(root.join("tests/fixtures/shop-typo.yaml")).expect("fixture");
    let golden =
        std::fs::read_to_string(root.join("tests/golden/shop-typo.txt")).expect("golden file");
    assert_eq!(render(&check_text(&text), "shop-typo.yaml", &text), golden);
}

#[test]
fn the_shop_design_matches_the_golden_file() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(root.join("../../examples/shop/ontology.yaml"))
        .expect("the shop example");
    let golden =
        std::fs::read_to_string(root.join("tests/golden/shop-show.txt")).expect("golden file");
    let (schema, report) = load_text(&text);
    assert!(!report.has_errors(), "{:#?}", report.diagnostics);
    let schema = schema.expect("the file is read");
    assert_eq!(overview(&schema), golden);
}
