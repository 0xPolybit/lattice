//! Tests for the file check that `fmt` and `add` share: a file with a second name, which
//! replacing would split. These run on Windows and on Unix.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs the binary in `dir`. Returns the exit code, stdout, and stderr.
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

/// An empty folder for one test. Any earlier run's folder is cleared first.
fn empty_folder(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lattice-links-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder is made");
    dir
}

const DESIGN: &str = "name: shop\nversion: 0.1.0\nclasses:\n  Customer: {}\n";

#[test]
fn fmt_and_add_refuse_a_file_that_has_a_second_name() {
    let dir = empty_folder("second-name");
    let path = dir.join("ontology.yaml");
    std::fs::write(&path, DESIGN).expect("the file is written");
    std::fs::hard_link(&path, dir.join("other.yaml")).expect("the second name is made");

    let (code, _, err) = run_in(&dir, &["fmt"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("more than one name"), "{err}");

    let (code, _, err) = run_in(&dir, &["add", "class", "Invoice"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("more than one name"), "{err}");

    assert_eq!(std::fs::read_to_string(&path).expect("read"), DESIGN);
    assert_eq!(
        std::fs::read_to_string(dir.join("other.yaml")).expect("read"),
        DESIGN
    );
    let _ = std::fs::remove_dir_all(&dir);
}
