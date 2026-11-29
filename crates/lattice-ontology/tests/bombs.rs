//! The YAML-bomb fixtures. Each file in `tests/fixtures/bombs` is refused by the reader with the diagnostic that its
//! policy gives it, at the position where the trouble starts. The files over the one-megabyte limit are made by the
//! tests, because they are too large to keep in the repository.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use lattice_ontology::{check_bytes, yaml, Pos, Project, Severity};

/// The size limit of the reader, in bytes: one megabyte.
const LIMIT: usize = 1024 * 1024;

/// Each fixture, with the code and the position that the reader's policy gives it.
///
/// `billion-laughs.yaml` is a three-level miniature of the classic expansion bomb. Each level holds nine aliases of the
/// level below, so the top would expand to 729 leaves. The reader refuses its first anchor (`&lol0`) and never reads an
/// alias, so nothing expands. `deep-nesting.yaml` is 65 brackets on one line, so the 65th is refused at column 65.
const FIXTURES: [(&str, &str, Pos); 5] = [
    ("billion-laughs.yaml", "LAT-E012", Pos { line: 3, col: 14 }),
    ("deep-nesting.yaml", "LAT-E013", Pos { line: 1, col: 65 }),
    ("duplicate-key.yaml", "LAT-E014", Pos { line: 3, col: 1 }),
    ("explicit-tag.yaml", "LAT-E012", Pos { line: 2, col: 10 }),
    ("second-document.yaml", "LAT-E012", Pos { line: 3, col: 1 }),
];

fn bombs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bombs")
}

/// A folder in the temporary directory. It is removed when the guard is dropped, so a failed assertion still cleans up.
struct ScratchFolder(PathBuf);

/// Gives each folder of this process its own number. The process id keeps the folders of different processes apart.
static NEXT_FOLDER: AtomicUsize = AtomicUsize::new(0);

impl ScratchFolder {
    fn new(label: &str) -> Self {
        let number = NEXT_FOLDER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("lattice-{label}-{}-{number}", std::process::id()));
        // A folder that an earlier run left behind under the same name is cleared first.
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path).expect("the scratch folder is created");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchFolder {
    fn drop(&mut self) {
        // A folder that cannot be removed stays in the temporary directory. That does not fail the test.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn every_file_in_the_folder_is_a_fixture() {
    let listed: Vec<&str> = FIXTURES.iter().map(|(name, _, _)| *name).collect();
    for entry in std::fs::read_dir(bombs()).expect("the folder is read") {
        let name = entry
            .expect("the entry is read")
            .file_name()
            .to_string_lossy()
            .into_owned();
        assert!(
            listed.contains(&name.as_str()),
            "{name} is in the folder but not in FIXTURES"
        );
    }
}

#[test]
fn each_bomb_fixture_is_refused_at_its_position_with_its_code_quickly() {
    for (name, code, pos) in FIXTURES {
        let bytes = std::fs::read(bombs().join(name)).expect("the fixture is read");
        let started = Instant::now();
        let report = check_bytes(&bytes);
        let elapsed = started.elapsed();
        // The reader stops at its first refusal, so a fixture has exactly one finding.
        assert_eq!(
            report.diagnostics.len(),
            1,
            "{name}: {:#?}",
            report.diagnostics
        );
        let finding = &report.diagnostics[0];
        assert_eq!(finding.severity(), Severity::Error, "{name}");
        assert_eq!(finding.code, code, "{name}");
        assert_eq!(finding.pos, pos, "{name}");
        // A wall-clock bound cannot show that nothing expanded, since 729 leaves is fast anyway. The position is the
        // check; the bound only catches a reader that has stopped working.
        assert!(elapsed < Duration::from_secs(5), "{name} took {elapsed:?}");
    }
}

#[test]
fn the_command_refuses_a_billion_laughs_file_with_exit_code_one() {
    let folder = ScratchFolder::new("billion-laughs");
    std::fs::copy(
        bombs().join("billion-laughs.yaml"),
        folder.path().join("ontology.yaml"),
    )
    .expect("the fixture is copied");
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .arg("check")
        .current_dir(folder.path())
        .output()
        .expect("lattice runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("LAT-E012"), "{stdout}");
    // The location line ends with the file name and the position, so this matches the location and nothing else.
    let located = stdout
        .lines()
        .any(|line| line.trim_end().ends_with("ontology.yaml:3:14"));
    assert!(located, "{stdout}");
}

#[test]
fn the_command_refuses_a_file_over_the_limit_without_printing_it() {
    let folder = ScratchFolder::new("over-limit");
    // One line of text, one byte over the limit. The command reports its size and does not print the text.
    let bytes = vec![b'#'; LIMIT + 1];
    std::fs::write(folder.path().join("ontology.yaml"), &bytes).expect("the file is written");
    let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
        .arg("check")
        .current_dir(folder.path())
        .output()
        .expect("lattice runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout.contains("LAT-E011"), "{stdout}");
    assert!(stdout.len() < 1024, "the output is {} bytes", stdout.len());
    assert!(!stdout.contains("####"), "the text of the file is printed");
}

#[test]
fn a_file_of_exactly_one_megabyte_is_not_refused_for_its_size() {
    // The limit is inclusive. A file of exactly the limit is read; the next tests refuse one byte more.
    let mut text = String::from("name: shop\nversion: 0.1.0\n# ");
    let padding = LIMIT - text.len() - 1;
    text.push_str(&"x".repeat(padding));
    text.push('\n');
    assert_eq!(text.len(), LIMIT);
    assert!(
        yaml::read(&text).is_ok(),
        "a file of exactly the limit is valid YAML"
    );
    let report = check_bytes(text.as_bytes());
    assert!(
        report.diagnostics.iter().all(|d| d.code != "LAT-E011"),
        "{:#?}",
        report.diagnostics
    );
}

#[test]
fn a_file_over_one_megabyte_is_refused_before_it_is_read_as_yaml() {
    // One byte over the limit. The file is made here, because it is too large to keep in the repository.
    let bytes = vec![b'#'; LIMIT + 1];
    let report = check_bytes(&bytes);
    assert_eq!(report.diagnostics.len(), 1, "{:#?}", report.diagnostics);
    assert_eq!(report.diagnostics[0].code, "LAT-E011");
}

#[test]
fn a_file_over_the_limit_is_refused_for_its_size_even_if_it_is_not_utf8() {
    // The size is checked before the encoding, so this is LAT-E011 and not the LAT-E010 for text that is not UTF-8.
    let bytes = vec![0xFF_u8; LIMIT + 1];
    let report = check_bytes(&bytes);
    assert_eq!(report.diagnostics.len(), 1, "{:#?}", report.diagnostics);
    assert_eq!(report.diagnostics[0].code, "LAT-E011");
}

#[test]
fn every_command_refuses_a_file_over_the_limit_without_printing_it_or_changing_it() {
    let folder = ScratchFolder::new("every-command");
    let design = folder.path().join("ontology.yaml");
    std::fs::write(&design, vec![b'#'; LIMIT + 1]).expect("the file is written");
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/shop/ontology.yaml");
    std::fs::copy(&example, folder.path().join("valid.yaml")).expect("the example is copied");
    let commands: [&[&str]; 9] = [
        &["check"],
        &["show"],
        &["show", "Order"],
        &["fmt"],
        &["fmt", "--check"],
        &["export", "owl"],
        &["add", "class", "Refund"],
        &["diff", "ontology.yaml", "valid.yaml"],
        &["diff", "valid.yaml", "ontology.yaml"],
    ];
    for args in commands {
        let output = Command::new(env!("CARGO_BIN_EXE_lattice"))
            .args(args)
            .current_dir(folder.path())
            .output()
            .expect("lattice runs");
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(output.status.code(), Some(1), "{args:?}: {stdout}{stderr}");
        assert!(
            stdout.contains("LAT-E011") || stderr.contains("LAT-E011"),
            "{args:?}: {stdout}{stderr}"
        );
        let printed = stdout.len() + stderr.len();
        assert!(printed < 1024, "{args:?} printed {printed} bytes");
        assert!(
            !format!("{stdout}{stderr}").contains("####"),
            "{args:?} printed the file's text"
        );
        let size = std::fs::metadata(&design)
            .expect("the file is still there")
            .len();
        assert_eq!(size, (LIMIT + 1) as u64, "{args:?} changed the file");
    }
}

#[test]
fn project_open_refuses_a_file_over_the_limit_without_keeping_its_text() {
    let folder = ScratchFolder::new("project-open");
    std::fs::write(folder.path().join("ontology.yaml"), vec![b'#'; LIMIT + 1])
        .expect("the file is written");
    let project = Project::open(folder.path()).expect("the file is read");
    assert!(project.text().is_empty());
    assert!(project.schema().is_none());
    let codes: Vec<&str> = project
        .report()
        .diagnostics
        .iter()
        .map(|d| d.code)
        .collect();
    assert_eq!(codes, ["LAT-E011"]);
}

#[test]
fn project_open_reads_a_file_of_exactly_the_limit() {
    let folder = ScratchFolder::new("project-exact");
    let mut text = String::from("name: shop\nversion: 0.1.0\n# ");
    let padding = LIMIT - text.len() - 1;
    text.push_str(&"x".repeat(padding));
    text.push('\n');
    std::fs::write(folder.path().join("ontology.yaml"), text.as_bytes())
        .expect("the file is written");
    let project = Project::open(folder.path()).expect("the file is read");
    assert_eq!(project.text().len(), LIMIT);
    assert!(project
        .report()
        .diagnostics
        .iter()
        .all(|d| d.code != "LAT-E011"));
}
