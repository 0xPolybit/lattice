//! Edits every class, enum, attribute, and relation of the example ontologies.

use std::path::Path;

use lattice_ontology::edit::{apply, Edit, EditError};
use lattice_ontology::{load_text, Report};
use serde_json::json;

fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

fn errors(text: &str) -> usize {
    let report: Report = load_text(text).1;
    usize::from(report.has_errors())
}

#[test]
fn every_term_of_the_examples_can_be_described() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut edits = 0;
    for folder in ["shop", "clinic"] {
        let file = examples.join(folder).join("ontology.yaml");
        let text = std::fs::read_to_string(&file).unwrap();
        let schema = load_text(&text).0.unwrap();
        let mut targets = Vec::new();
        for def in &schema.enums {
            targets.push(path(&["enums", &def.name.value]));
        }
        for class in &schema.classes {
            targets.push(path(&["classes", &class.name.value]));
            for a in &class.attributes {
                targets.push(path(&[
                    "classes",
                    &class.name.value,
                    "attributes",
                    &a.name.value,
                ]));
            }
            for r in &class.relations {
                targets.push(path(&[
                    "classes",
                    &class.name.value,
                    "relations",
                    &r.name.value,
                ]));
            }
        }
        for mut target in targets {
            target.push("description".to_string());
            let edit = Edit::Set {
                path: target.clone(),
                value: json!("Changed: with a colon, a comma, and {braces}."),
            };
            match apply(&text, &edit) {
                Ok(edited) => {
                    assert_eq!(errors(&edited), 0, "{folder} {target:?}\n{edited}");
                    edits += 1;
                }
                Err(EditError::Comment { .. }) => {}
                Err(error) => panic!("{folder} {target:?}: {error}"),
            }
        }
    }
    assert!(edits > 10, "only {edits} edits were made");
}
