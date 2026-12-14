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
