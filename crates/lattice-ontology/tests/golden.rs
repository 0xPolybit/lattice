//! Golden test: the printed report for a known file must match the saved output exactly.

use std::path::Path;

use lattice_ontology::{check_text, render};

#[test]
fn the_typo_report_matches_the_golden_file() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text =
        std::fs::read_to_string(root.join("tests/fixtures/shop-typo.yaml")).expect("fixture");
    let golden =
        std::fs::read_to_string(root.join("tests/golden/shop-typo.txt")).expect("golden file");
    assert_eq!(render(&check_text(&text), "shop-typo.yaml", &text), golden);
}
