use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "lattice-review-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("lattice runs");
    output_result(output)
}

fn run_with_input(dir: &Path, args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("lattice starts");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    output_result(child.wait_with_output().expect("lattice finishes"))
}

fn output_result(output: std::process::Output) -> (i32, String, String) {
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn project_with_draft() -> (Scratch, PathBuf) {
    project_with_documents("Customer has an email. Customer places Order.")
}

fn project_with_documents(text: &str) -> (Scratch, PathBuf) {
    let scratch = Scratch::new();
    let (code, stdout, stderr) = run(&scratch.0, &["init", "bookshop", "--template", "blank"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let project = scratch.0.join("bookshop");
    let source = project.join("policies");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("shop.md"), text).unwrap();
    let (code, stdout, stderr) = run(&project, &["ingest", "policies"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let (code, stdout, stderr) = run(
        &project,
        &["draft", "--provider", "none", "--min-support", "1"],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    (scratch, project)
}

/// Adds a shared ontology beside the project and imports it.
fn import_shared_employee(scratch: &Scratch, project: &Path) {
    std::fs::create_dir_all(scratch.0.join("shared")).unwrap();
    std::fs::write(
        scratch.0.join("shared/ontology.yaml"),
        "name: shared\nversion: 1.0.0\nclasses:\n  Employee:\n    description: An employee.\n",
    )
    .unwrap();
    let ontology = project.join("ontology.yaml");
    let text = std::fs::read_to_string(&ontology).unwrap();
    let with_import = text.replace(
        "classes:",
        "imports:\n  - path: ../shared/ontology.yaml\n\nclasses:",
    );
    assert_ne!(
        text, with_import,
        "the blank template has a classes section"
    );
    std::fs::write(&ontology, with_import).unwrap();
    let (code, stdout, stderr) = run(project, &["lock"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
}

#[test]
fn review_applies_accepted_proposals_and_checks_before_writing() {
    let (_scratch, project) = project_with_draft();
    let (code, stdout, stderr) = run_with_input(&project, &["review", "draft/"], "a\na\na\nr\ny\n");
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("shop.md:1"), "{stdout}");
    assert!(
        stdout.contains(
            "attribute Customer.email (type string; optional; not unique; zero or one value)"
        ),
        "{stdout}"
    );
    assert!(
        stdout.contains("relation Customer.places → Order (zero or one)"),
        "{stdout}"
    );
    assert!(stdout.contains("Added 3 reviewed proposal(s)"), "{stdout}");

    let ontology = std::fs::read_to_string(project.join("ontology.yaml")).unwrap();
    assert!(ontology.contains("Customer:"), "{ontology}");
    assert!(ontology.contains("email: {type: string}"), "{ontology}");
    assert!(!ontology.contains("places: {to: Order}"), "{ontology}");
    let (code, stdout, stderr) = run(&project, &["check"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
}

#[test]
fn review_adds_proposals_to_a_project_with_a_local_import() {
    let (scratch, project) = project_with_draft();
    import_shared_employee(&scratch, &project);
    let (code, stdout, stderr) =
        run_with_input(&project, &["review", "draft/", "--accept-all"], "y\n");
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Added 4 reviewed proposal(s)"), "{stdout}");

    let ontology = std::fs::read_to_string(project.join("ontology.yaml")).unwrap();
    assert!(ontology.contains("imports:"), "{ontology}");
    assert!(ontology.contains("Customer:"), "{ontology}");
    assert!(!ontology.contains("Employee:"), "{ontology}");
    let (code, stdout, stderr) = run(&project, &["check"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
}

#[test]
fn review_skips_members_of_an_imported_class() {
    let (scratch, project) =
        project_with_documents("Employee has a badge. Employee works at Site.");
    import_shared_employee(&scratch, &project);
    let (code, stdout, stderr) =
        run_with_input(&project, &["review", "draft/", "--accept-all"], "y\n");
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains("Using imported class 'Employee' for this draft."),
        "{stdout}"
    );
    assert!(
        stdout.contains("class 'Employee' is defined in an imported ontology"),
        "{stdout}"
    );
    assert!(stdout.contains("Added 1 reviewed proposal(s)"), "{stdout}");

    let ontology = std::fs::read_to_string(project.join("ontology.yaml")).unwrap();
    assert!(ontology.contains("Site:"), "{ontology}");
    assert!(!ontology.contains("Employee:"), "{ontology}");
    assert!(!ontology.contains("badge"), "{ontology}");
    let (code, stdout, stderr) = run(&project, &["check"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
}

#[test]
fn accept_all_still_requires_confirmation_before_writing() {
    let (_scratch, project) = project_with_draft();
    let ontology_path = project.join("ontology.yaml");
    let original = std::fs::read(&ontology_path).unwrap();

    let (code, stdout, stderr) = run_with_input(
        &project,
        &["review", "--accept-all", "--min-support", "1"],
        "n\n",
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("No changes were written"), "{stdout}");
    assert_eq!(std::fs::read(ontology_path).unwrap(), original);

    let (code, stdout, stderr) = run_with_input(&project, &["review", "--accept-all"], "y\n");
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Added 4 reviewed proposal(s)"), "{stdout}");
}

#[test]
fn review_minimum_support_skips_weak_proposals() {
    let (_scratch, project) = project_with_draft();
    let ontology_path = project.join("ontology.yaml");
    let original = std::fs::read(&ontology_path).unwrap();

    let (code, stdout, stderr) = run_with_input(&project, &["review", "--min-support", "2"], "");
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("below --min-support 2"), "{stdout}");
    assert_eq!(std::fs::read(ontology_path).unwrap(), original);
}

#[test]
fn review_refuses_evidence_with_a_wrong_source_line() {
    let (_scratch, project) = project_with_draft();
    let evidence_path = project.join("draft/evidence.jsonl");
    let evidence = std::fs::read_to_string(&evidence_path).unwrap();
    let altered = evidence.replace("\"line\":1", "\"line\":9");
    assert_ne!(altered, evidence, "fixture has a line number to alter");
    std::fs::write(evidence_path, altered).unwrap();
    let ontology_path = project.join("ontology.yaml");
    let original = std::fs::read(&ontology_path).unwrap();

    let (code, stdout, stderr) = run_with_input(&project, &["review", "--accept-all"], "y\n");
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert!(stderr.contains("quote that does not match"), "{stderr}");
    assert_eq!(std::fs::read(ontology_path).unwrap(), original);
}

#[test]
fn review_rejects_empty_ingested_document_ids_and_sources() {
    for field in ["id", "source"] {
        let (_scratch, project) = project_with_draft();
        let documents_path = project.join(".lattice/ingest/documents.jsonl");
        let contents = std::fs::read_to_string(&documents_path).unwrap();
        let mut document: serde_json::Value =
            serde_json::from_str(contents.trim()).expect("ingested document is JSON");
        document[field] = serde_json::Value::String(" ".to_string());
        std::fs::write(
            &documents_path,
            format!("{}\n", serde_json::to_string(&document).unwrap()),
        )
        .unwrap();

        let (code, stdout, stderr) = run_with_input(&project, &["review", "--accept-all"], "y\n");
        assert_eq!(code, 2, "field={field} {stdout}{stderr}");
        assert!(
            stderr.contains("non-empty id and source fields"),
            "{stderr}"
        );
        assert!(!stdout.contains("Apply these changes?"), "{stdout}");
    }
}

#[test]
fn review_does_not_overwrite_ontology_changed_during_confirmation() {
    let (_scratch, project) = project_with_draft();
    let ontology_path = project.join("ontology.yaml");
    let mut child = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .args(["review", "--accept-all"])
        .current_dir(&project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("lattice starts");
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut prompt = Vec::new();
    let expected = b"Apply these changes? [y/N]: ";
    while !prompt.ends_with(expected) {
        let mut byte = [0];
        output
            .read_exact(&mut byte)
            .expect("review shows confirmation");
        prompt.push(byte[0]);
    }

    let concurrent_edit = format!(
        "{}# edit made while review was open\n",
        std::fs::read_to_string(&ontology_path).unwrap()
    );
    std::fs::write(&ontology_path, &concurrent_edit).unwrap();
    input.write_all(b"y\n").unwrap();
    drop(input);
    let status = child.wait().expect("lattice finishes");
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();

    assert_eq!(status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("changed during review"), "{stderr}");
    assert_eq!(
        std::fs::read_to_string(ontology_path).unwrap(),
        concurrent_edit
    );
}

#[test]
fn existing_classes_and_members_are_reused_without_duplicates() {
    let (_scratch, project) = project_with_draft();
    let (code, stdout, stderr) = run(&project, &["add", "class", "Customer"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let (code, stdout, stderr) = run(&project, &["add", "attr", "Customer", "email:string"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let (code, stdout, stderr) = run_with_input(&project, &["review"], "a\na\ny\n");
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains("Using existing class 'Customer'"),
        "{stdout}"
    );
    assert!(stdout.contains("already has a member"), "{stdout}");
    assert!(stdout.contains("Added 2 reviewed proposal(s)"), "{stdout}");

    let ontology = std::fs::read_to_string(project.join("ontology.yaml")).unwrap();
    assert_eq!(ontology.matches("  Customer:").count(), 1, "{ontology}");
    assert_eq!(ontology.matches("      email:").count(), 1, "{ontology}");
    let (code, stdout, stderr) = run(&project, &["check"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
}

#[test]
fn rejecting_a_class_skips_its_members() {
    let (_scratch, project) = project_with_draft();
    let (code, stdout, stderr) = run_with_input(&project, &["review"], "r\na\ny\n");
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains("class 'Customer' was not accepted"),
        "{stdout}"
    );
    assert!(stdout.contains("Added 1 reviewed proposal(s)"), "{stdout}");
    let ontology = std::fs::read_to_string(project.join("ontology.yaml")).unwrap();
    assert!(!ontology.contains("  Customer:"), "{ontology}");
    assert!(ontology.contains("  Order:"), "{ontology}");
    assert!(!ontology.contains("email:"), "{ontology}");
    assert!(!ontology.contains("places:"), "{ontology}");
}

#[test]
fn quitting_keeps_only_prior_selections_for_final_confirmation() {
    let (_scratch, project) = project_with_draft();
    let (code, stdout, stderr) = run_with_input(&project, &["review"], "a\nq\ny\n");
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Added 1 reviewed proposal(s)"), "{stdout}");
    let ontology = std::fs::read_to_string(project.join("ontology.yaml")).unwrap();
    assert!(ontology.contains("  Customer:"), "{ontology}");
    assert!(!ontology.contains("  Order:"), "{ontology}");
}

#[test]
fn review_rejects_draft_metadata_it_cannot_apply() {
    let (_scratch, project) = project_with_draft();
    let draft_path = project.join("draft/ontology.yaml");
    let original = std::fs::read(project.join("ontology.yaml")).unwrap();
    let draft = std::fs::read_to_string(&draft_path).unwrap();

    let with_description =
        draft.replace("  Customer:\n", "  Customer:\n    description: customer\n");
    assert_ne!(with_description, draft);
    std::fs::write(&draft_path, with_description).unwrap();
    let (code, stdout, stderr) = run_with_input(&project, &["review", "--accept-all"], "y\n");
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert!(
        stderr.contains("draft description of Customer") && stderr.contains("no verified evidence"),
        "{stderr}"
    );
    assert!(!stdout.contains("Apply these changes?"), "{stdout}");

    let with_enum = draft.replace(
        "classes:\n",
        "enums:\n  Status:\n    values: [open, closed]\nclasses:\n",
    );
    assert_ne!(with_enum, draft);
    std::fs::write(&draft_path, with_enum).unwrap();
    let (code, stdout, stderr) = run_with_input(&project, &["review", "--accept-all"], "y\n");
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert!(stderr.contains("draft enum 'Status'"), "{stderr}");
    assert_eq!(
        std::fs::read(project.join("ontology.yaml")).unwrap(),
        original
    );
}

#[test]
fn read_only_ontology_is_refused_before_review_prompts() {
    let (_scratch, project) = project_with_draft();
    let ontology_path = project.join("ontology.yaml");
    let original = std::fs::read(&ontology_path).unwrap();
    let original_permissions = std::fs::metadata(&ontology_path).unwrap().permissions();
    let mut readonly_permissions = original_permissions.clone();
    readonly_permissions.set_readonly(true);
    std::fs::set_permissions(&ontology_path, readonly_permissions).unwrap();

    let (code, stdout, stderr) = run_with_input(&project, &["review", "--accept-all"], "");
    std::fs::set_permissions(&ontology_path, original_permissions).unwrap();
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert!(stderr.contains("is read-only"), "{stderr}");
    assert!(!stdout.contains("Apply these changes?"), "{stdout}");
    assert_eq!(std::fs::read(ontology_path).unwrap(), original);
}

#[test]
fn no_ontology_message_uses_the_requested_draft_folder() {
    let (_scratch, project) = project_with_draft();
    let draft = project.join("draft");
    let custom = project.join("review-input");
    std::fs::rename(&draft, &custom).unwrap();
    std::fs::remove_file(custom.join("ontology.yaml")).unwrap();

    let (code, stdout, stderr) = run(&project, &["review", "review-input"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("review-input"), "{stdout}");
    assert!(stdout.contains("rejected.jsonl"), "{stdout}");
    assert!(stdout.contains("move or remove 'review-input'"), "{stdout}");
    assert!(stdout.contains("running draft again"), "{stdout}");
}

#[test]
fn no_ontology_message_omits_a_missing_rejected_file() {
    let (_scratch, project) = project_with_draft();
    let empty = project.join("empty-draft");
    std::fs::create_dir(&empty).unwrap();

    let (code, stdout, stderr) = run(&project, &["review", "empty-draft"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("empty-draft"), "{stdout}");
    assert!(!stdout.contains("rejected.jsonl"), "{stdout}");
    assert!(stdout.contains("move or remove 'empty-draft'"), "{stdout}");
}

#[test]
fn review_can_apply_from_a_custom_draft_folder() {
    let (_scratch, project) = project_with_draft();
    std::fs::rename(project.join("draft"), project.join("custom-draft")).unwrap();

    let (code, stdout, stderr) =
        run_with_input(&project, &["review", "custom-draft", "--accept-all"], "y\n");
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Added 4 reviewed proposal(s)"), "{stdout}");
    let (code, stdout, stderr) = run(&project, &["check"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
}

#[test]
fn review_allows_a_child_to_shadow_an_inherited_member() {
    let (_scratch, project) = project_with_draft();
    std::fs::write(
        project.join("ontology.yaml"),
        "name: bookshop\nversion: 0.1.0\nnamespace: https://example.org/bookshop#\nclasses:\n  Party:\n    attributes:\n      email: {type: string}\n  Customer:\n    is_a: Party\n  Order: {}\n",
    )
    .unwrap();

    let (code, stdout, stderr) = run_with_input(&project, &["review", "--accept-all"], "y\n");
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Added 2 reviewed proposal(s)"), "{stdout}");
    let ontology = std::fs::read_to_string(project.join("ontology.yaml")).unwrap();
    assert!(
        ontology.contains("  Customer:\n    is_a: Party\n    attributes:"),
        "{ontology}"
    );
    let (code, stdout, stderr) = run(&project, &["check"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
}

#[test]
fn existing_class_is_reused_even_when_its_proposal_is_below_min_support() {
    let (_scratch, project) = project_with_draft();
    let documents_path = project.join(".lattice/ingest/documents.jsonl");
    let contents = std::fs::read_to_string(&documents_path).unwrap();
    let mut second_document: serde_json::Value =
        serde_json::from_str(contents.trim()).expect("ingested document is JSON");
    second_document["id"] = serde_json::Value::String("doc:second.md".to_string());
    second_document["source"] = serde_json::Value::String("second.md".to_string());
    let mut documents = std::fs::OpenOptions::new()
        .append(true)
        .open(&documents_path)
        .unwrap();
    writeln!(
        documents,
        "{}",
        serde_json::to_string(&second_document).unwrap()
    )
    .unwrap();

    let evidence_path = project.join("draft/evidence.jsonl");
    let contents = std::fs::read_to_string(&evidence_path).unwrap();
    let mut second_attribute_evidence = None;
    for line in contents.lines() {
        let mut evidence: serde_json::Value = serde_json::from_str(line).unwrap();
        if evidence["proposal_id"] == "attribute:Customer:email" {
            evidence["document_id"] = serde_json::Value::String("doc:second.md".to_string());
            evidence["source"] = serde_json::Value::String("second.md".to_string());
            second_attribute_evidence = Some(serde_json::to_string(&evidence).unwrap());
        }
    }
    writeln!(
        std::fs::OpenOptions::new()
            .append(true)
            .open(&evidence_path)
            .unwrap(),
        "{}",
        second_attribute_evidence.expect("draft includes Customer.email evidence")
    )
    .unwrap();
    let (code, stdout, stderr) = run(&project, &["add", "class", "Customer"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let (code, stdout, stderr) =
        run_with_input(&project, &["review", "--min-support", "2"], "a\ny\n");
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains("Using existing class 'Customer'"),
        "{stdout}"
    );
    assert!(!stdout.contains("Skipping class Customer"), "{stdout}");
    assert!(stdout.contains("attribute Customer.email"), "{stdout}");
    assert!(stdout.contains("Added 1 reviewed proposal(s)"), "{stdout}");
}
