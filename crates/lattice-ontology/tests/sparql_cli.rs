#![cfg(feature = "sparql")]

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const OWL_CLASS: &str = "http://www.w3.org/2002/07/owl#Class";
const RDFS_SUBCLASS: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";

const SIMPLE_SCHEMA: &str = "name: sparql-test
version: 0.1.0
description: A test design.
namespace: https://example.org/test#
classes:
  Thing:
    description: A thing.
  Agent:
    description: An agent.
    is_a: Thing
  Employee:
    description: An employee.
    is_a: Agent
";

const PARTY_ONTOLOGY: &str = "name: acme-party
version: 2.1.0
enums:
  Membership:
    values: [active, paused]
classes:
  Party:
    description: A party.
    attributes:
      name: {type: string, required: true}
      membership: {type: Membership}
";

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_lattice")
}

fn run_in(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(binary())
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

fn run_with_stdin(dir: &Path, args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(binary())
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the lattice binary starts");
    child
        .stdin
        .as_mut()
        .expect("stdin is piped")
        .write_all(input.as_bytes())
        .expect("the query is written to stdin");
    let output = child.wait_with_output().expect("the lattice binary exits");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn scratch(label: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("lattice-sparql-cli-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("the scratch folder is created");
    path
}

fn clean(path: &Path) {
    let _ = std::fs::remove_dir_all(path);
}

fn copy_dir(source: &Path, destination: &Path) {
    std::fs::create_dir_all(destination).expect("the destination folder is created");
    for entry in std::fs::read_dir(source).expect("the source folder is read") {
        let entry = entry.expect("a directory entry is read");
        let path = entry.path();
        let target = destination.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            std::fs::copy(&path, &target).expect("a file is copied");
        }
    }
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, folder: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let mut entries: Vec<_> = std::fs::read_dir(folder)
            .expect("the folder is read")
            .map(|entry| entry.expect("an entry is read"))
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let relative = path
                .strip_prefix(root)
                .expect("the path is inside the folder")
                .to_path_buf();
            if path.is_dir() {
                visit(root, &path, out);
            } else {
                out.insert(relative, std::fs::read(&path).expect("a file is read"));
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out);
    out
}

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn golden_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/sparql")
        .join(name)
}

fn write_npm_package(root: &Path, name: &str, version: &str, ontology: &str) {
    let package = root.join("node_modules").join(name);
    std::fs::create_dir_all(package.join("ontology")).expect("the package folder is created");
    let metadata = serde_json::json!({
        "name": name,
        "version": version,
        "lattice": "ontology/ontology.yaml",
    });
    std::fs::write(
        package.join("package.json"),
        serde_json::to_vec_pretty(&metadata).unwrap(),
    )
    .unwrap();
    std::fs::write(package.join("ontology/ontology.yaml"), ontology)
        .expect("the package ontology is written");
}

#[test]
fn feature_on_help_lists_the_sparql_command_and_query_option() {
    let dir = scratch("help");
    let (code, out, err) = run_in(&dir, &["--help"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("sparql"), "{out}");
    let (code, out, err) = run_in(&dir, &["sparql", "--help"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("--query"), "{out}");
    assert!(out.contains("SELECT"), "{out}");
    clean(&dir);
}

#[test]
fn golden_select_and_ask_queries_match_checked_in_json_results() {
    let shop = repo_path("examples/shop");
    for (query_name, expected_name) in [
        ("shop-classes.rq", "shop-classes.json"),
        ("shop-ask.rq", "shop-ask.json"),
    ] {
        let query = golden_path(query_name);
        let expected =
            std::fs::read_to_string(golden_path(expected_name)).expect("the golden result is read");
        let (code, out, err) = run_in(&shop, &["sparql", "--query", query.to_str().unwrap()]);
        assert_eq!(code, 0, "{out}{err}");
        assert_eq!(out, expected, "{query_name}");
        assert_eq!(err, "", "{query_name}");
        let parsed: serde_json::Value = serde_json::from_str(&out).expect("the output is JSON");
        assert!(parsed.get("head").is_some(), "{query_name}: {out}");
    }

    let ask_query = golden_path("shop-ask.rq");
    let text = std::fs::read_to_string(&ask_query).expect("the query is read");
    let (code, out, err) = run_with_stdin(&shop, &["sparql", "--query", "-"], &text);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out, r#"{"head":{},"boolean":true}"#.to_string() + "\n");
    assert_eq!(err, "");
}

#[test]
fn local_imports_are_flattened_and_lock_validation_matches_export() {
    let shop = repo_path("examples/shared-imports/shop");
    let (code, out, err) = run_with_stdin(
        &shop,
        &["sparql", "--query", "-"],
        &format!(
            "ASK {{ <https://example.org/imported-shop#Party> a <{OWL_CLASS}> . <https://example.org/imported-shop#Customer> a <{OWL_CLASS}> }}"
        ),
    );
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out.trim(), r#"{"head":{},"boolean":true}"#);

    let root = scratch("shared-imports-stale");
    let copy = root.join("shared-imports");
    copy_dir(&repo_path("examples/shared-imports"), &copy);
    let shop_copy = copy.join("shop");
    let query = "ASK { ?s ?p ?o }";
    let (code, out, err) = run_with_stdin(&shop_copy, &["sparql", "--query", "-"], query);
    assert_eq!(code, 0, "{out}{err}");

    let shared = copy.join("shared/ontology.yaml");
    let mut changed = std::fs::read_to_string(&shared).expect("the shared ontology is read");
    changed.push_str("# changed bytes\n");
    std::fs::write(&shared, changed).expect("the shared ontology is changed");

    let (export_code, export_out, export_err) = run_in(&shop_copy, &["export", "owl"]);
    assert_eq!(export_code, 1, "{export_out}{export_err}");
    let (query_code, query_out, query_err) =
        run_with_stdin(&shop_copy, &["sparql", "--query", "-"], query);
    assert_eq!(query_code, 1, "{query_out}{query_err}");
    assert_eq!(query_out, "");
    let export_line = export_err
        .lines()
        .find(|line| line.contains("does not match the current imports"))
        .expect("export reports the stale lock");
    assert!(
        query_err.contains(export_line),
        "{query_err}\n--- export ---\n{export_err}"
    );

    std::fs::remove_file(shop_copy.join("ontology.lock.json")).expect("the lock is removed");
    let (code, out, err) = run_with_stdin(&shop_copy, &["sparql", "--query", "-"], query);
    assert_eq!(code, 1, "{out}{err}");
    assert_eq!(out, "");
    assert!(err.contains("ontology.lock.json is missing"), "{err}");
    clean(&root);
}

#[test]
fn package_imports_are_flattened_and_stale_package_digests_are_refused() {
    let root = scratch("package-import");
    write_npm_package(&root, "acme-party", "2.1.0", PARTY_ONTOLOGY);
    std::fs::write(
        root.join("ontology.yaml"),
        "name: pkg-app\nversion: 0.1.0\nnamespace: https://example.org/pkg-app#\nimports:\n  - package: acme-party\n    ecosystem: npm\n    version: \"^2.1.0\"\nclasses:\n  App:\n    description: An app.\n    relations:\n      party: {to: Party}\n    attributes:\n      membership: {type: Membership}\n",
    )
    .expect("the app ontology is written");
    let (code, out, err) = run_in(&root, &["lock"]);
    assert_eq!(code, 0, "{out}{err}");

    let query = format!(
        "ASK {{ <https://example.org/pkg-app#App> a <{OWL_CLASS}> . <https://example.org/pkg-app#Party> a <{OWL_CLASS}> . <https://example.org/pkg-app#Membership> a <{OWL_CLASS}> }}"
    );
    let (code, out, err) = run_with_stdin(&root, &["sparql", "--query", "-"], &query);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out.trim(), r#"{"head":{},"boolean":true}"#);

    let package_ontology = root.join("node_modules/acme-party/ontology/ontology.yaml");
    let changed = std::fs::read_to_string(&package_ontology)
        .expect("the package is read")
        .replace("A party.", "A buying party.");
    std::fs::write(&package_ontology, changed).expect("the package ontology is changed");
    let (code, out, err) = run_with_stdin(&root, &["sparql", "--query", "-"], &query);
    assert_eq!(code, 1, "{out}{err}");
    assert_eq!(out, "");
    assert!(
        err.contains("does not match") || err.contains("digest") || err.contains("changed"),
        "{err}"
    );
    clean(&root);
}

#[test]
fn invalid_and_refused_queries_exit_1_with_no_stdout_or_project_writes() {
    let dir = scratch("refusals");
    std::fs::write(dir.join("ontology.yaml"), SIMPLE_SCHEMA).expect("the schema is written");
    let before = snapshot(&dir);
    let cases = [
        ("SELECT WHERE {", "invalid SPARQL query"),
        (
            "INSERT DATA { <http://example.org/s> <http://example.org/p> <http://example.org/o> }",
            "SPARQL Update",
        ),
        ("DELETE WHERE { ?s ?p ?o }", "SPARQL Update"),
        ("LOAD <http://example.org/data.ttl>", "SPARQL Update"),
        (
            "CONSTRUCT { ?s ?p ?o } WHERE { ?s ?p ?o }",
            "CONSTRUCT",
        ),
        ("DESCRIBE * WHERE { ?s ?p ?o }", "DESCRIBE"),
        (
            "SELECT * WHERE { SERVICE <http://127.0.0.1:9/sparql> { ?s ?p ?o } }",
            "SERVICE",
        ),
        (
            "SELECT * FROM <http://example.org/data.ttl> WHERE { ?s ?p ?o }",
            "FROM",
        ),
        (
            "SELECT * FROM NAMED <http://example.org/data.ttl> WHERE { ?s ?p ?o }",
            "FROM",
        ),
        ("SELECT * WHERE { GRAPH ?g { ?s ?p ?o } }", "GRAPH"),
        (
            "PREFIX ex: <http://example.org/functions#> SELECT * WHERE { BIND(ex:extension(\"x\") AS ?y) }",
            "custom extension function",
        ),
        (
            "SELECT * WHERE { ?s ?p ?o OPTIONAL { FILTER EXISTS { SERVICE SILENT <http://127.0.0.1:9/> { ?a ?b ?c } } } }",
            "SERVICE",
        ),
        ("SELECT * WHERE { ?s ?p ?o } # CONSTRUCT SERVICE LOAD", ""),
    ];
    for (query, expected) in cases {
        let (code, out, err) = run_with_stdin(&dir, &["sparql", "--query", "-"], query);
        if expected.is_empty() {
            assert_eq!(code, 0, "{query}: {out}{err}");
        } else {
            assert_eq!(code, 1, "{query}: {out}{err}");
            assert_eq!(out, "", "{query}: stdout must stay empty");
            assert!(err.contains(expected), "{query}: {err}");
        }
    }
    assert_eq!(
        snapshot(&dir),
        before,
        "SPARQL must not write project files"
    );
    clean(&dir);
}

#[test]
fn oversized_query_and_usage_errors_exit_nonzero_without_stdout() {
    let dir = scratch("oversized");
    std::fs::write(dir.join("ontology.yaml"), SIMPLE_SCHEMA).expect("the schema is written");
    let oversized = dir.join("oversized.rq");
    let mut text = String::from("SELECT * WHERE { } # ");
    text.push_str(&"x".repeat(64 * 1024 + 1));
    std::fs::write(&oversized, text).expect("the oversized query is written");

    let (code, out, err) = run_in(&dir, &["sparql", "--query", oversized.to_str().unwrap()]);
    assert_eq!(code, 1, "{out}{err}");
    assert_eq!(out, "");
    assert!(
        err.contains("64 KiB") || err.contains("byte limit"),
        "{err}"
    );

    let (code, out, err) = run_in(&dir, &["sparql", "--query", "no-such-query.rq"]);
    assert_eq!(code, 2, "{out}{err}");
    assert_eq!(out, "");
    assert!(err.contains("cannot read query file"), "{err}");

    let (code, out, err) = run_in(&dir, &["sparql"]);
    assert_eq!(code, 2, "{out}{err}");
    assert_eq!(out, "");

    let (code, out, err) = run_with_stdin(
        &dir,
        &["sparql", "--query", "-", "--as-of", "2026-11-28T09:00:00Z"],
        "SELECT * WHERE { }",
    );
    assert_eq!(code, 2, "{out}{err}");
    assert_eq!(out, "");
    clean(&dir);
}

#[test]
fn row_limit_and_output_limit_fail_without_partial_stdout() {
    let dir = scratch("limits");
    std::fs::write(dir.join("ontology.yaml"), SIMPLE_SCHEMA).expect("the schema is written");
    let mut values = String::from("SELECT ?x WHERE { VALUES ?x {");
    for value in 0..=1_000 {
        values.push_str(&format!(" {value}"));
    }
    values.push_str(" } }");
    let (code, out, err) = run_with_stdin(&dir, &["sparql", "--query", "-"], &values);
    assert_eq!(code, 1, "{out}{err}");
    assert_eq!(out, "");
    assert!(err.contains("maximum of 1000 rows"), "{err}");

    let mut bindings = String::from("SELECT ?v18 WHERE { BIND(\"0123456789abcdef\" AS ?v0)");
    for index in 1..=18 {
        bindings.push_str(&format!(
            " BIND(CONCAT(?v{}, ?v{}) AS ?v{index})",
            index - 1,
            index - 1
        ));
    }
    bindings.push_str(" }");
    let (code, out, err) = run_with_stdin(&dir, &["sparql", "--query", "-"], &bindings);
    assert_eq!(code, 1, "{out}{err}");
    assert_eq!(out, "");
    assert!(err.contains("1048576 bytes"), "{err}");
    clean(&dir);
}

#[test]
fn complex_query_hits_default_timeout_without_stdout() {
    let dir = scratch("timeout");
    std::fs::write(dir.join("ontology.yaml"), SIMPLE_SCHEMA).expect("the schema is written");
    let query = "SELECT (COUNT(*) AS ?n) WHERE { ?a ?b ?c . ?d ?e ?f . ?g ?h ?i . ?j ?k ?l . ?m ?n ?o . ?p ?q ?r . ?s ?t ?u . ?v ?w ?x . FILTER(?a != ?d) }";
    let (code, out, err) = run_with_stdin(&dir, &["sparql", "--query", "-"], query);
    assert_eq!(code, 1, "{out}{err}");
    assert_eq!(out, "");
    assert!(err.contains("time limit"), "{err}");
    clean(&dir);
}

#[test]
fn sparql_queries_only_the_asserted_schema_projection_not_records_or_entailments() {
    let dir = scratch("projection-only");
    std::fs::write(dir.join("ontology.yaml"), SIMPLE_SCHEMA).expect("the schema is written");
    std::fs::create_dir_all(dir.join("data")).expect("the data folder is created");
    std::fs::write(
        dir.join("data/employee.jsonl"),
        "not valid json secret-record-token\n",
    )
    .expect("a non-schema data file is written");

    let (code, out, err) = run_with_stdin(
        &dir,
        &["sparql", "--query", "-"],
        &format!("ASK {{ <https://example.org/test#Employee> <{RDFS_SUBCLASS}> <https://example.org/test#Thing> }}"),
    );
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out.trim(), r#"{"head":{},"boolean":false}"#);

    let (code, out, err) = run_with_stdin(
        &dir,
        &["sparql", "--query", "-"],
        "ASK { ?s ?p ?o . FILTER(CONTAINS(STR(?o), \"secret-record-token\")) }",
    );
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out.trim(), r#"{"head":{},"boolean":false}"#);

    let (code, out, err) = run_with_stdin(
        &dir,
        &["sparql", "--query", "-"],
        "PREFIX xsd: <http://www.w3.org/2001/XMLSchema#> SELECT (xsd:integer(\"41\") + 1 AS ?n) WHERE { }",
    );
    assert_eq!(code, 0, "{out}{err}");
    let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(parsed["results"]["bindings"][0]["n"]["value"], "42");
    clean(&dir);
}
