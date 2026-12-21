//! `Project::run_questions` gives the same answers as `lattice test`, for bindings and library callers.

use std::path::Path;

use lattice_ontology::{Project, ProjectError};

#[test]
fn the_shop_questions_all_pass_through_the_project_api() {
    let project = Project::open(Path::new("../../examples/shop")).expect("the shop opens");
    let report = project.run_questions().expect("the questions run");
    assert!(report.passed);
    assert_eq!(report.questions.len(), 5);
    assert_eq!(report.questions[0].number, 1);
    assert!(report.questions.iter().all(|question| question.passed));
}

#[test]
fn a_folder_without_a_question_file_names_the_file() {
    let dir = std::env::temp_dir().join(format!("lattice-no-questions-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder is created");
    std::fs::write(
        dir.join("ontology.yaml"),
        "name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    attributes:\n      name: {type: string}\n",
    )
    .expect("the design is written");
    let project = Project::open(&dir).expect("the design opens");
    let result = project.run_questions();
    let _ = std::fs::remove_dir_all(&dir);
    match result {
        Err(ProjectError::Questions(message)) => {
            assert!(message.contains("competency-questions.json"), "{message}")
        }
        other => panic!("expected a question-file error, got {:?}", other.err()),
    }
}
