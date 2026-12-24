//! Integration tests for explicit source plugin ingestion (ADR-022).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

static NEXT: AtomicUsize = AtomicUsize::new(0);

const VALID_DESCRIBE: &str =
    r#"{"protocol":1,"name":"Fixture","description":"A fixture source plugin"}"#;

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "lattice-plugin-cli-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn reference_plugin() -> PathBuf {
    repo_root().join("plugins/local-wiki/local_wiki.py")
}

fn reference_wiki() -> PathBuf {
    repo_root().join("plugins/local-wiki/fixtures/wiki")
}

fn python_executable() -> &'static str {
    if cfg!(windows) {
        "python"
    } else {
        "python3"
    }
}

fn run_lattice(
    dir: &Path,
    args: &[&str],
    stdin: Option<&str>,
    envs: &[(&str, &str)],
) -> (i32, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lattice"));
    command.args(args).current_dir(dir);
    for (key, value) in envs {
        command.env(key, value);
    }
    let output = if let Some(input) = stdin {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().expect("lattice runs");
        let mut pipe = child.stdin.take().expect("stdin is piped");
        pipe.write_all(input.as_bytes()).unwrap();
        drop(pipe);
        child.wait_with_output().expect("lattice exits")
    } else {
        command.stdin(Stdio::null()).output().expect("lattice runs")
    };
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn python_string(value: &Path) -> String {
    format!("{:?}", value.to_string_lossy())
}

fn write_plugin(dir: &Path, name: &str, describe: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    let describe_literal = format!("{describe:?}");
    let script = format!(
        "import json, os, sys, time\nif '--describe' in sys.argv:\n    sys.stdout.write({describe_literal} + '\\n')\n    sys.stdout.flush()\n    sys.exit(0)\nrequest = json.loads(sys.stdin.readline())\n{body}\n"
    );
    std::fs::write(&path, script).unwrap();
    path
}

fn write_marker_plugin(scratch: &Path, name: &str, marker: &Path) -> PathBuf {
    let body = format!(
        "with open({}, 'a', encoding='utf-8') as handle:\n    handle.write('normal-run\\n')\n\
         print(json.dumps({{'id':'doc:fixture','source':'fixture.md','text':'Fixture document.','metadata':{{}}}}), flush=True)",
        python_string(marker)
    );
    write_plugin(scratch, name, VALID_DESCRIBE, &body)
}

fn prepare_previous_ingest(scratch: &Path) -> Vec<u8> {
    std::fs::write(scratch.join("policy.md"), "Customer has an email.").unwrap();
    let (code, stdout, stderr) = run_lattice(scratch, &["ingest", "policy.md"], None, &[]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    std::fs::read(scratch.join(".lattice/ingest/documents.jsonl")).unwrap()
}

fn ingest_path(scratch: &Path) -> PathBuf {
    scratch.join(".lattice/ingest/documents.jsonl")
}

fn process_running(pid: u32) -> bool {
    #[cfg(windows)]
    {
        let output = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .expect("tasklist runs");
        let text = String::from_utf8_lossy(&output.stdout);
        text.split_whitespace()
            .any(|token| token == pid.to_string())
    }
    #[cfg(not(windows))]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }
}

#[test]
fn reference_plugin_describe_and_ingest_work_unchanged_with_core() {
    let plugin = reference_plugin();
    let direct = Command::new(python_executable())
        .arg(&plugin)
        .arg("--describe")
        .output()
        .expect("python runs the reference plugin");
    assert!(direct.status.success());
    assert!(direct.stderr.is_empty());
    let description: Value = serde_json::from_slice(&direct.stdout).unwrap();
    assert_eq!(description["protocol"], 1);
    assert_eq!(description["name"], "local-wiki");
    assert_eq!(description["capabilities"], json!(["documents"]));
    assert!(description["description"]
        .as_str()
        .is_some_and(|text| !text.is_empty()));

    let source = std::fs::read_to_string(&plugin).unwrap();
    for forbidden in [
        "import lattice",
        "from lattice",
        "lattice_ontology",
        "lattice-ontology",
    ] {
        assert!(
            !source.contains(forbidden),
            "reference plugin must not import Lattice: {forbidden}"
        );
    }

    let scratch = Scratch::new("reference");
    let wiki = reference_wiki();
    let plugin_arg = plugin.to_string_lossy().into_owned();
    let wiki_arg = wiki.to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_lattice(
        scratch.path(),
        &[
            "ingest",
            &wiki_arg,
            "--plugin",
            &plugin_arg,
            "--consent-plugin",
        ],
        None,
        &[],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Plugin name: local-wiki"), "{stdout}");
    assert!(stdout.contains("not sandboxed"), "{stdout}");
    assert!(stdout.contains("Ingested 2 document(s)"), "{stdout}");
    let output = std::fs::read_to_string(ingest_path(scratch.path())).unwrap();
    let documents: Vec<Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(documents.len(), 2);
    assert_eq!(documents[0]["id"], "doc:wiki:handbook/customer.md");
    assert_eq!(documents[0]["source"], "handbook/customer.md");
    assert_eq!(
        documents[0]["metadata"],
        json!({"plugin": "local-wiki", "path": "handbook/customer.md"})
    );
    assert_eq!(
        documents[1]["text"],
        "Order has a status. Customer has an email address. Order has a placed_at date."
    );

    let (code, stdout, stderr) = run_lattice(
        scratch.path(),
        &["draft", "--provider", "none", "--min-support", "1"],
        None,
        &[],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(scratch.path().join("draft/ontology.yaml").exists());
}

#[test]
fn confirmation_shows_path_name_description_and_warning_and_does_not_persist_consent() {
    let scratch = Scratch::new("consent");
    let original = prepare_previous_ingest(scratch.path());
    let marker = scratch.path().join("marker.txt");
    let plugin = write_marker_plugin(scratch.path(), "fixture_plugin.py", &marker);
    let plugin_arg = plugin.to_string_lossy().into_owned();

    let (code, stdout, stderr) = run_lattice(
        scratch.path(),
        &["ingest", "input", "--plugin", &plugin_arg],
        Some("yes\n"),
        &[],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Plugin executable:"), "{stdout}");
    assert!(stdout.contains(&plugin_arg), "{stdout}");
    assert!(stdout.contains("Plugin name: Fixture"), "{stdout}");
    assert!(
        stdout.contains("Description: A fixture source plugin"),
        "{stdout}"
    );
    assert!(stdout.contains("not sandboxed"), "{stdout}");
    assert!(stdout.contains("[y/N]"), "{stdout}");
    assert!(marker.exists(), "confirmed plugin did not run");
    assert_eq!(
        std::fs::read_to_string(ingest_path(scratch.path()))
            .unwrap()
            .lines()
            .count(),
        1
    );
    let after_consent_run = std::fs::read(ingest_path(scratch.path())).unwrap();
    assert_ne!(after_consent_run, original);
    std::fs::remove_file(&marker).unwrap();

    let (code, stdout, stderr) = run_lattice(
        scratch.path(),
        &["ingest", "input", "--plugin", &plugin_arg],
        Some("no\n"),
        &[],
    );
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert!(stderr.contains("consent was not given"), "{stderr}");
    assert!(!marker.exists(), "refused plugin was run");
    assert_eq!(
        std::fs::read(ingest_path(scratch.path())).unwrap(),
        after_consent_run
    );

    let (code, _, stderr) = run_lattice(
        scratch.path(),
        &["ingest", "input", "--plugin", &plugin_arg],
        None,
        &[],
    );
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("consent was not given"), "{stderr}");
    assert!(!marker.exists());
    assert_eq!(
        std::fs::read(ingest_path(scratch.path())).unwrap(),
        after_consent_run
    );

    let (code, stdout, stderr) = run_lattice(
        scratch.path(),
        &[
            "ingest",
            "input",
            "--plugin",
            &plugin_arg,
            "--consent-plugin",
        ],
        None,
        &[],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("--consent-plugin"), "{stdout}");
    assert!(marker.exists());
    std::fs::remove_file(&marker).unwrap();
    let after_flag_run = std::fs::read(ingest_path(scratch.path())).unwrap();

    let (code, _, stderr) = run_lattice(
        scratch.path(),
        &["ingest", "input", "--plugin", &plugin_arg],
        None,
        &[],
    );
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("consent was not given"), "{stderr}");
    assert!(!marker.exists(), "consent was persisted across runs");
    assert_eq!(
        std::fs::read(ingest_path(scratch.path())).unwrap(),
        after_flag_run
    );
    assert!(!scratch.path().join("lattice.toml").exists());
    let mut entries: Vec<String> = std::fs::read_dir(scratch.path().join(".lattice"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    entries.sort();
    assert_eq!(entries, ["ingest"]);
}

#[test]
fn malformed_outputs_fail_clearly_and_leave_previous_ingest_byte_identical() {
    let scratch = Scratch::new("malformed");
    let original = prepare_previous_ingest(scratch.path());
    let valid_doc = r#"{"id":"doc:ok","source":"ok.md","text":"Okay.","metadata":{}}"#;
    let partial_body = format!("print({valid_doc:?}, flush=True)\nprint('not json', flush=True)");

    let cases: Vec<(&str, &str, &str, Vec<&str>)> = vec![
        (
            "invalid_json",
            VALID_DESCRIBE,
            "print('not json', flush=True)",
            vec!["not valid JSON", "line 1"],
        ),
        (
            "non_utf8",
            VALID_DESCRIBE,
            r#"sys.stdout.buffer.write(b"\xff\xfe\n"); sys.stdout.buffer.flush()"#,
            vec!["not valid UTF-8", "line 1"],
        ),
        (
            "wrong_type",
            VALID_DESCRIBE,
            r#"print(json.dumps({"id": 1, "source": "s", "text": "t"}), flush=True)"#,
            vec!["field 'id' must be a string"],
        ),
        (
            "missing_id",
            VALID_DESCRIBE,
            r#"print(json.dumps({"source": "s", "text": "t"}), flush=True)"#,
            vec!["missing required field 'id'"],
        ),
        (
            "missing_text",
            VALID_DESCRIBE,
            r#"print(json.dumps({"id": "doc:no-text", "source": "s"}), flush=True)"#,
            vec!["missing required field 'text'"],
        ),
        (
            "duplicate_ids",
            VALID_DESCRIBE,
            r#"print(json.dumps({"id": "doc:dup", "source": "s", "text": "one"}), flush=True); print(json.dumps({"id": "doc:dup", "source": "s", "text": "two"}), flush=True)"#,
            vec!["repeats document id 'doc:dup'"],
        ),
        (
            "unknown_field",
            VALID_DESCRIBE,
            r#"print(json.dumps({"id": "doc:extra", "source": "s", "text": "t", "extra": True}), flush=True)"#,
            vec!["unknown field 'extra'"],
        ),
        (
            "wrong_metadata_type",
            VALID_DESCRIBE,
            r#"print(json.dumps({"id": "doc:meta", "source": "s", "text": "t", "metadata": {"key": 4}}), flush=True)"#,
            vec!["metadata value for 'key' must be a string"],
        ),
        (
            "empty_output",
            VALID_DESCRIBE,
            "pass",
            vec!["no supported documents were produced"],
        ),
        (
            "protocol_mismatch",
            r#"{"protocol":2,"name":"Fixture","description":"A fixture source plugin"}"#,
            "print('unused', flush=True)",
            vec!["unsupported plugin protocol version"],
        ),
        (
            "oversized_line",
            VALID_DESCRIBE,
            r#"print(json.dumps({"id": "doc:big", "source": "s", "text": "x" * (1024 * 1024)}), flush=True)"#,
            vec!["exceeds the 1048576 byte limit"],
        ),
        (
            "oversized_total",
            VALID_DESCRIBE,
            "for index in range(5):\n    print(json.dumps({\"id\": f\"doc:{index}\", \"source\": \"s\", \"text\": \"x\" * 900000}), flush=True)",
            vec!["exceeds the 4194304 byte total output limit"],
        ),
        (
            "partial_then_invalid",
            VALID_DESCRIBE,
            partial_body.as_str(),
            vec!["not valid JSON", "line 2"],
        ),
    ];

    for (name, describe, body, expected) in cases {
        let plugin = write_plugin(scratch.path(), &format!("{name}.py"), describe, body);
        let plugin_arg = plugin.to_string_lossy().into_owned();
        let (code, stdout, stderr) = run_lattice(
            scratch.path(),
            &[
                "ingest",
                "input",
                "--plugin",
                &plugin_arg,
                "--consent-plugin",
            ],
            None,
            &[],
        );
        assert_eq!(code, 2, "{name}: stdout={stdout} stderr={stderr}");
        for expected_text in expected {
            assert!(
                stderr.contains(expected_text),
                "{name}: expected '{expected_text}' in stderr: {stderr}"
            );
        }
        assert_eq!(
            std::fs::read(ingest_path(scratch.path())).unwrap(),
            original,
            "{name}: previous ingest file changed"
        );
    }
}

#[test]
fn process_failures_are_deterministic_and_stderr_is_bounded_without_env_leaks() {
    let scratch = Scratch::new("failures");
    let original = prepare_previous_ingest(scratch.path());

    let nonzero = write_plugin(
        scratch.path(),
        "nonzero.py",
        VALID_DESCRIBE,
        concat!(
            "print(json.dumps({'id':'doc:partial','source':'s','text':'t'}), flush=True)\n",
            "sys.stderr.write('fixture failed cleanly\\n')\n",
            "sys.stderr.flush()\n",
            "sys.exit(1)"
        ),
    );
    let nonzero_arg = nonzero.to_string_lossy().into_owned();
    let (code, _, stderr) = run_lattice(
        scratch.path(),
        &[
            "ingest",
            "input",
            "--plugin",
            &nonzero_arg,
            "--consent-plugin",
        ],
        None,
        &[],
    );
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("exited with status 1"), "{stderr}");
    assert!(stderr.contains("fixture failed cleanly"), "{stderr}");
    assert_eq!(
        std::fs::read(ingest_path(scratch.path())).unwrap(),
        original
    );

    let missing = scratch.path().join("missing-plugin.py");
    let missing_arg = missing.to_string_lossy().into_owned();
    let (code, _, stderr) = run_lattice(
        scratch.path(),
        &[
            "ingest",
            "input",
            "--plugin",
            &missing_arg,
            "--consent-plugin",
        ],
        None,
        &[],
    );
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("was not found"), "{stderr}");
    assert!(stderr.contains("PATH is not searched"), "{stderr}");
    assert_eq!(
        std::fs::read(ingest_path(scratch.path())).unwrap(),
        original
    );

    let early_exit = write_plugin(scratch.path(), "early.py", VALID_DESCRIBE, "sys.exit(0)");
    let early_arg = early_exit.to_string_lossy().into_owned();
    let (code, _, stderr) = run_lattice(
        scratch.path(),
        &[
            "ingest",
            "input",
            "--plugin",
            &early_arg,
            "--consent-plugin",
        ],
        None,
        &[],
    );
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("no supported documents"), "{stderr}");
    assert_eq!(
        std::fs::read(ingest_path(scratch.path())).unwrap(),
        original
    );

    let truncated = write_plugin(
        scratch.path(),
        "truncated.py",
        VALID_DESCRIBE,
        concat!(
            "sys.stdout.write('{\"id\":\"doc:cut\",\"source\":\"s\",\"text\":\"cut')\n",
            "sys.stdout.flush()\n",
            "sys.exit(0)"
        ),
    );
    let truncated_arg = truncated.to_string_lossy().into_owned();
    let (code, _, stderr) = run_lattice(
        scratch.path(),
        &[
            "ingest",
            "input",
            "--plugin",
            &truncated_arg,
            "--consent-plugin",
        ],
        None,
        &[],
    );
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("not valid JSON"), "{stderr}");
    assert_eq!(
        std::fs::read(ingest_path(scratch.path())).unwrap(),
        original
    );

    let noisy = write_plugin(
        scratch.path(),
        "noisy.py",
        VALID_DESCRIBE,
        concat!(
            "for index in range(2000):\n",
            "    sys.stderr.write(f'noise line {index} ' + 'x' * 60 + '\\n')\n",
            "sys.stderr.flush()\n",
            "print(json.dumps({'id':'doc:noisy','source':'noisy.md','text':'Still parsed.'}), flush=True)"
        ),
    );
    let noisy_arg = noisy.to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_lattice(
        scratch.path(),
        &[
            "ingest",
            "input",
            "--plugin",
            &noisy_arg,
            "--consent-plugin",
        ],
        None,
        &[],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("Ingested 1 document(s)"), "{stdout}");
    assert!(stderr.contains("noise line"), "{stderr}");
    assert!(
        stderr.len() <= 70_000,
        "stderr was not bounded: {}",
        stderr.len()
    );
    assert!(!stdout.contains("noise line"), "{stdout}");
    let noisy_doc = std::fs::read_to_string(ingest_path(scratch.path())).unwrap();
    assert!(noisy_doc.contains("\"id\":\"doc:noisy\""), "{noisy_doc}");

    let env_check = write_plugin(
        scratch.path(),
        "env_check.py",
        VALID_DESCRIBE,
        concat!(
            "leaked = sorted(key for key in os.environ if key.upper().startswith('LATTICE_'))\n",
            "if leaked:\n",
            "    sys.stderr.write('LEAK:' + ','.join(leaked) + '\\n')\n",
            "    sys.exit(1)\n",
            "if request.get('protocol') != 1 or set(request) != {'protocol', 'input'}:\n",
            "    sys.stderr.write('BAD_REQUEST\\n')\n",
            "    sys.exit(1)\n",
            "print(json.dumps({'id':'doc:env','source':'env.md','text':'Environment checked.','metadata':{'visible': os.environ.get('PLUGIN_FIXTURE_VISIBLE', 'missing')}}), flush=True)"
        ),
    );
    let env_arg = env_check.to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_lattice(
        scratch.path(),
        &["ingest", "input", "--plugin", &env_arg, "--consent-plugin"],
        None,
        &[
            ("LATTICE_API_KEY", "secret-sentinel-value"),
            ("LATTICE_PLUGIN_SENTINEL", "secret-sentinel-two"),
            ("PLUGIN_FIXTURE_VISIBLE", "visible-value"),
        ],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let env_doc = std::fs::read_to_string(ingest_path(scratch.path())).unwrap();
    assert!(env_doc.contains("visible-value"), "{env_doc}");
    for secret in ["secret-sentinel-value", "secret-sentinel-two"] {
        assert!(!stdout.contains(secret), "secret leaked to stdout");
        assert!(!stderr.contains(secret), "secret leaked to stderr");
        assert!(!env_doc.contains(secret), "secret leaked to ingest file");
    }
}

#[test]
fn timeout_kills_child_without_orphan_and_preserves_previous_ingest() {
    let scratch = Scratch::new("timeout");
    let original = prepare_previous_ingest(scratch.path());
    let pid_file = scratch.path().join("sleep.pid");
    let body = format!(
        "with open({}, 'w', encoding='utf-8') as handle:\n    handle.write(str(os.getpid()))\ntime.sleep(30)",
        python_string(&pid_file)
    );
    let plugin = write_plugin(scratch.path(), "sleep.py", VALID_DESCRIBE, &body);
    let plugin_arg = plugin.to_string_lossy().into_owned();
    let started = Instant::now();
    let (code, stdout, stderr) = run_lattice(
        scratch.path(),
        &[
            "ingest",
            "input",
            "--plugin",
            &plugin_arg,
            "--plugin-timeout",
            "1",
            "--consent-plugin",
        ],
        None,
        &[],
    );
    let elapsed = started.elapsed();
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert!(stderr.contains("timed out after 1 second"), "{stderr}");
    assert!(
        elapsed < Duration::from_secs(15),
        "timeout took too long: {elapsed:?}"
    );
    assert_eq!(
        std::fs::read(ingest_path(scratch.path())).unwrap(),
        original
    );
    let pid: u32 = std::fs::read_to_string(&pid_file)
        .expect("sleeping plugin wrote its PID")
        .trim()
        .parse()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while process_running(pid) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        !process_running(pid),
        "child process {pid} is still running"
    );
}

#[test]
fn explicit_paths_with_spaces_and_metacharacters_run_directly_without_path_search() {
    let scratch = Scratch::new("paths");
    let plugin_dir = scratch.path().join("plugin dir & echo pwned &");
    std::fs::create_dir_all(&plugin_dir).unwrap();
    let plugin = write_plugin(
        &plugin_dir,
        "fixture plugin.py",
        VALID_DESCRIBE,
        "print(json.dumps({'id':'doc:space','source':'space.md','text':'Spaces and metacharacters work.'}), flush=True)",
    );
    let plugin_arg = plugin.to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_lattice(
        scratch.path(),
        &[
            "ingest",
            "input",
            "--plugin",
            &plugin_arg,
            "--consent-plugin",
        ],
        None,
        &[],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(
        stdout.lines().filter(|line| line.trim() == "pwned").count(),
        0,
        "a shell interpreted the plugin path: {stdout}{stderr}"
    );
    assert!(std::fs::read_to_string(ingest_path(scratch.path()))
        .unwrap()
        .contains("doc:space"));

    let original = std::fs::read(ingest_path(scratch.path())).unwrap();
    let path_bin = scratch.path().join("pathbin");
    std::fs::create_dir_all(&path_bin).unwrap();
    let path_plugin = write_plugin(
        &path_bin,
        "fixture_plugin.py",
        VALID_DESCRIBE,
        "print(json.dumps({'id':'doc:path','source':'path.md','text':'Should not run.'}), flush=True)",
    );
    assert!(path_plugin.exists());
    let current_path = std::env::var_os("PATH").unwrap_or_default();
    let joined =
        std::env::join_paths(std::iter::once(path_bin).chain(std::env::split_paths(&current_path)))
            .unwrap();
    let joined = joined.to_string_lossy().into_owned();
    let (code, _, stderr) = run_lattice(
        scratch.path(),
        &[
            "ingest",
            "input",
            "--plugin",
            "fixture_plugin.py",
            "--consent-plugin",
        ],
        None,
        &[("PATH", &joined)],
    );
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("was not found"), "{stderr}");
    assert!(stderr.contains("PATH is not searched"), "{stderr}");
    assert_eq!(
        std::fs::read(ingest_path(scratch.path())).unwrap(),
        original
    );
}

#[test]
fn mcp_exposes_only_its_own_tools_and_no_plugin_path() {
    let scratch = Scratch::new("mcp");
    let input = format!(
        "{}\n{}\n{}\n",
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": lattice_ontology::mcp::PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": {"name": "plugin-test", "version": "1"}
            }
        }),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}})
    );
    let (code, stdout, stderr) = run_lattice(scratch.path(), &["mcp"], Some(&input), &[]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let responses: Vec<Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let tools = responses
        .iter()
        .find(|response| response["id"] == 2)
        .expect("tools/list response")["result"]["tools"]
        .as_array()
        .unwrap();
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "list_schema",
            "find_terms",
            "show_schema",
            "check_schema",
            "query_records",
            "find_duplicates",
            "export_schema",
            "draft_proposals",
            "run_questions",
            "read_questions",
            "propose_changes"
        ]
    );
    for tool in tools {
        let text = serde_json::to_string(tool).unwrap().to_ascii_lowercase();
        assert!(
            !text.contains("plugin"),
            "MCP exposed plugin surface: {text}"
        );
    }
}
