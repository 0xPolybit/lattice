#![cfg(not(feature = "sparql"))]

use std::process::Command;

fn run(args: &[&str]) -> (i32, String, String) {
    let dir = std::env::temp_dir().join(format!(
        "lattice-sparql-off-{}-{}",
        std::process::id(),
        args.join("-")
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the project folder is made");
    std::fs::write(
        dir.join("ontology.yaml"),
        "name: sparql-off\nversion: 0.1.0\nclasses:\n  Item:\n    attributes:\n      label: {type: string}\n",
    )
    .expect("schema is written");
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(args)
        .current_dir(&dir)
        .output()
        .expect("the lattice binary runs");
    let _ = std::fs::remove_dir_all(&dir);
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn feature_off_build_omits_and_rejects_the_sparql_command() {
    let (code, out, err) = run(&["--help"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!out.contains("sparql"), "{out}");

    let (code, out, err) = run(&["sparql", "--query", "query.rq"]);
    assert_eq!(code, 2, "{out}{err}");
    assert_eq!(out, "");
    assert!(
        err.to_ascii_lowercase().contains("unrecognized subcommand")
            || err.to_ascii_lowercase().contains("unexpected argument"),
        "{err}"
    );
}
