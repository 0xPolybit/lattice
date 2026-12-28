//! The guides in `skills/` for coding agents: every command and example in them must work on the shop.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The code blocks of one language, in order.
fn blocks<'a>(guide: &'a str, language: &str) -> Vec<&'a str> {
    guide
        .split(&format!("```{language}\n"))
        .skip(1)
        .map(|rest| rest.split("```").next().unwrap())
        .collect()
}

/// The words of a command, where single quotes keep spaces together.
fn words(command: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut quoted = false;
    for c in command.chars() {
        match c {
            '\'' => quoted = !quoted,
            ' ' if !quoted => words.push(String::new()),
            _ => words.last_mut().unwrap().push(c),
        }
    }
    words
}

#[test]
fn every_example_in_the_skills_works() {
    for (name, commands) in [("lattice-ontology", 13), ("lattice-query", 10)] {
        let guide = std::fs::read_to_string(repo().join("skills").join(name).join("SKILL.md"))
            .unwrap()
            .replace('\r', "");
        assert!(guide.starts_with(&format!("---\nname: {name}\ndescription: ")));

        let project = std::env::temp_dir().join(format!("lattice-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&project);
        std::fs::create_dir_all(project.join("data")).unwrap();
        let shop = repo().join("examples/shop");
        for file in ["ontology.yaml", "competency-questions.json"] {
            std::fs::copy(shop.join(file), project.join(file)).unwrap();
        }
        for file in ["customer", "order", "product"] {
            let file = format!("data/{file}.jsonl");
            std::fs::copy(shop.join(&file), project.join(&file)).unwrap();
        }
        std::fs::copy(shop.join("ontology.yaml"), project.join("old.yaml")).unwrap();
        let customers = "id,name,email\ncust-010,Linus,linus@example.org\n";
        std::fs::write(project.join("customers.csv"), customers).unwrap();

        for yaml in blocks(&guide, "yaml") {
            let (_, report) = lattice_ontology::load_text(yaml);
            assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
        }
        for json in blocks(&guide, "json") {
            std::fs::write(project.join("competency-questions.json"), json).unwrap();
        }
        let mut run = 0;
        for line in blocks(&guide, "sh").into_iter().flat_map(str::lines) {
            let Some(command) = line.strip_prefix("lattice ") else {
                continue;
            };
            let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
                .args(words(command))
                .current_dir(&project)
                .output()
                .unwrap();
            assert!(
                output.status.success() && !output.stdout.is_empty(),
                "{line}\n{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            run += 1;
        }
        assert_eq!(run, commands, "{name}");
        let _ = std::fs::remove_dir_all(&project);
    }
}
