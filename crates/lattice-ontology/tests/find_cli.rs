//! `lattice find` on the shop example.

use std::process::Command;

fn find(words: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .arg("find")
        .args(words)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/shop"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn the_best_match_comes_first_and_no_match_says_so() {
    let found = find(&["order", "status"]);
    assert!(found.starts_with("attribute Order.status"), "{found}");
    assert!(find(&["zzz"]).contains("add it as a synonym"));
}
