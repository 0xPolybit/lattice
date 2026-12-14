//! Both shared-import example projects must produce the same output in Rust, Python, and Node. The
//! golden files here are read by the tests of all three bindings.

use std::path::Path;

use lattice_ontology::export::{export, Format};
use lattice_ontology::Project;

const PROJECTS: [&str; 2] = ["shop", "clinic"];

fn example(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/shared-imports")
        .join(name)
}

fn golden(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/shared-imports/expected")
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read golden file {}: {error}", path.display()))
}

#[test]
fn both_examples_resolve_the_shared_import_and_match_the_golden_output() {
    for name in PROJECTS {
        let project = Project::open(&example(name)).expect("the example project opens");
        assert!(
            !project.report().has_errors(),
            "{name}: {:#?}",
            project.report().diagnostics
        );
        assert_eq!(
            project.show().unwrap(),
            golden(&format!("{name}.show.txt")),
            "{name} show output"
        );
        let linkml = export(
            project.schema().expect("the example is valid"),
            Format::LinkML,
        )
        .expect("the example is written as LinkML");
        assert_eq!(
            linkml,
            golden(&format!("{name}.linkml.yaml")),
            "{name} LinkML"
        );
    }
}

#[test]
fn the_shared_classes_follow_each_projects_own_classes() {
    let shop = Project::open(&example("shop")).expect("the shop opens");
    assert_eq!(shop.classes().unwrap(), ["Customer", "Party"]);
    assert_eq!(shop.enums().unwrap()[0].name, "PartyKind");
}

/// The shop export must load in LinkML's own linter. The linter is named by `LATTICE_LINKML_LINT`, as
/// the `linkml-lint` executable in an installed LinkML environment. The test is ignored by default.
#[test]
#[ignore = "needs LinkML; set LATTICE_LINKML_LINT to linkml-lint"]
fn the_shop_export_passes_the_linkml_linter() {
    let Ok(linter) = std::env::var("LATTICE_LINKML_LINT") else {
        eprintln!("skipping LinkML lint check: LATTICE_LINKML_LINT is not set");
        return;
    };
    let shop = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/shop/ontology.yaml");
    let loaded = lattice_ontology::report::load_file(&shop).expect("the shop is read");
    let schema = loaded.schema.expect("the shop is valid");
    let text = export(&schema, Format::LinkML).expect("the shop is written as LinkML");
    let dir = std::env::temp_dir().join(format!("lattice-linkml-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder is created");
    let file = dir.join("shop.linkml.yaml");
    std::fs::write(&file, text).expect("the schema is written");
    let output = std::process::Command::new(&linter)
        .arg("--ignore-warnings")
        .arg(&file)
        .output()
        .expect("the LinkML linter runs");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(output.status.success(), "{stdout}{stderr}");
}
