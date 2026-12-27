//! Running the checks on a file, and printing the findings for people.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};

use serde::{Deserialize, Serialize};

use crate::canon;
use crate::check;
use crate::diagnostic::{Diagnostic, Severity};
use crate::files::{ensure_real_directory, write_file_atomic_bytes};
use crate::pkg::{self, Ecosystem, LockedPackage, Version, VersionReq};
use crate::schema;
use crate::schema::Import;
use crate::yaml;

mod git;
mod lock;
mod resolve;

use lock::*;
use resolve::*;

use git::*;
pub(crate) use lock::{
    import_lock_path, resolve_project_bytes, resolved_lock_bytes, update_package_lock,
};
pub use lock::{write_import_lock, LockError};

/// Every finding about one file, in the order they appear in the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub diagnostics: Vec<Diagnostic>,
}

impl Report {
    pub fn count(&self, severity: Severity) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity() == severity)
            .count()
    }

    pub fn has_errors(&self) -> bool {
        self.count(Severity::Error) > 0
    }
}

/// The contents of a design file as it was read, or the size of a file that is over the limit. A file over the
/// limit is not read into memory at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contents {
    Bytes(Vec<u8>),
    TooLarge(u64),
}

/// Reads a design file, unless it is over the size limit. Only a regular file is read, so that a pipe or a device
/// cannot block the reader. The size is checked before anything is read.
pub fn read_contents(path: &Path) -> std::io::Result<Contents> {
    let file = std::fs::File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    if metadata.len() > yaml::MAX_BYTES as u64 {
        return Ok(Contents::TooLarge(metadata.len()));
    }
    read_bounded(file)
}

/// Reads a reader's contents to the limit and no further: one byte past the limit is read, so a reader that yields
/// more than the limit is refused whatever it claimed about its length. That covers a file that grows while it is read.
fn read_bounded(reader: impl Read) -> std::io::Result<Contents> {
    let limit = yaml::MAX_BYTES as u64;
    let mut bytes = Vec::new();
    reader.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Ok(Contents::TooLarge(bytes.len() as u64));
    }
    Ok(Contents::Bytes(bytes))
}

/// The report for a file over the size limit: its one finding, and no text to point into.
pub fn too_large_report(len: u64) -> Report {
    Report {
        diagnostics: vec![yaml::too_large(len)],
    }
}

/// A design file as the commands use it: its schema, if the reader could read it, its findings, and the text that
/// the findings point into. A file over the size limit is not read, so it has no text.
///
/// The schema of a file-based design also holds the classes and enums of its direct local imports, which follow the
/// file's own terms. `authored_classes` says how many of the schema's classes the file itself declares, so a caller
/// can tell its own terms from imported ones.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub schema: Option<schema::Schema>,
    pub report: Report,
    pub text: String,
    pub authored_classes: usize,
}

/// Reads a design file and checks it. The size limit applies before the file is read.
pub fn load_file(path: &Path) -> std::io::Result<Loaded> {
    Ok(match read_contents(path)? {
        Contents::TooLarge(len) => Loaded {
            schema: None,
            report: too_large_report(len),
            text: String::new(),
            authored_classes: 0,
        },
        Contents::Bytes(bytes) => load_file_bytes(path, &bytes),
    })
}

/// Checks file contents with the path needed to resolve local imports.
pub(crate) fn load_file_bytes(path: &Path, bytes: &[u8]) -> Loaded {
    load_file_with(path, bytes, Beside::default())
}

/// Text to use in place of the files beside `ontology.yaml`. `None` reads the file.
#[derive(Clone, Copy, Default)]
pub(crate) struct Beside<'a> {
    pub mappings: Option<&'a str>,
    pub tables: Option<&'a str>,
}

/// As [`load_file_bytes`], with other text for the files beside it.
pub(crate) fn load_file_with(path: &Path, bytes: &[u8], beside: Beside<'_>) -> Loaded {
    if bytes.len() > yaml::MAX_BYTES {
        return Loaded {
            schema: None,
            report: too_large_report(bytes.len() as u64),
            text: String::new(),
            authored_classes: 0,
        };
    }
    load_project_bytes(path, bytes, beside)
}

/// Checks the raw bytes of a file. A file over the size limit is refused whatever its encoding, and text that is
/// not UTF-8 is reported with its position.
pub fn check_bytes(bytes: &[u8]) -> Report {
    load_bytes(bytes).1
}

/// Reads and checks the raw bytes of a file, and returns the schema with the findings. A file over the size limit
/// is refused first, so that its encoding is never examined. Text that is not UTF-8 is reported with its position,
/// and no schema is returned for it.
pub fn load_bytes(bytes: &[u8]) -> (Option<schema::Schema>, Report) {
    let (schema, mut report) = parse_bytes(bytes);
    if let Some(schema) = &schema {
        check::check(schema, &mut report.diagnostics);
    }
    sort_diagnostics(&mut report);
    (schema, report)
}

/// Reads and builds a file without running whole-schema checks.
pub(crate) fn parse_bytes(bytes: &[u8]) -> (Option<schema::Schema>, Report) {
    if bytes.len() > yaml::MAX_BYTES {
        return (None, too_large_report(bytes.len() as u64));
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => parse_text(text),
        Err(error) => {
            // The position is counted in the text as render shows it, which has no byte-order mark.
            let valid = yaml::strip_bom(
                std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default(),
            );
            let pos = yaml::pos_of_byte(valid, valid.len());
            let diagnostic =
                Diagnostic::new("LAT-E010", pos, 1, "the file is not valid UTF-8 text")
                    .with_help("save the file as UTF-8");
            let report = Report {
                diagnostics: vec![diagnostic],
            };
            (None, report)
        }
    }
}

/// Checks the text of a file.
pub fn check_text(text: &str) -> Report {
    load_text(text).1
}

/// Reads the text of a file, builds the schema, and runs the checks. The schema is returned
/// whenever the reader could read the text, even when the checks found errors. It is `None` only
/// when the reader refused the text.
pub fn load_text(text: &str) -> (Option<schema::Schema>, Report) {
    let (schema, mut report) = parse_text(text);
    if let Some(schema) = &schema {
        check::check(schema, &mut report.diagnostics);
    }
    sort_diagnostics(&mut report);
    (schema, report)
}

fn sort_diagnostics(report: &mut Report) {
    report.diagnostics.sort_by_key(|diagnostic| {
        (
            diagnostic.file.clone(),
            diagnostic.pos.line,
            diagnostic.pos.col,
        )
    });
}

fn error_details(report: &Report) -> String {
    report
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity() == Severity::Error)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>()
        .join("; ")
}

/// The message of the first error, or the count line when the report has none.
fn first_error(report: &Report) -> String {
    report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.severity() == Severity::Error)
        .map_or_else(|| summary(report), |diagnostic| diagnostic.message.clone())
}

/// Reads and builds a design without running whole-schema checks.
pub(crate) fn parse_text(text: &str) -> (Option<schema::Schema>, Report) {
    let mut diagnostics = Vec::new();
    let schema = match yaml::read(text) {
        Err(diagnostic) => {
            diagnostics.push(diagnostic);
            None
        }
        Ok(root) => {
            let schema = schema::build(root.as_ref(), &mut diagnostics);
            Some(schema)
        }
    };
    diagnostics.sort_by_key(|d| (d.pos.line, d.pos.col));
    (schema, Report { diagnostics })
}

/// The count line at the end of a check, such as `0 errors, 1 warning, 0 hints`.
pub fn summary(report: &Report) -> String {
    format!(
        "{}, {}, {}",
        plural(report.count(Severity::Error), "error"),
        plural(report.count(Severity::Warning), "warning"),
        plural(report.count(Severity::Hint), "hint"),
    )
}

fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("{n} {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// Prints each finding with its code, its place in the file, the part of its line around the finding, and the hint.
/// That part and the underline are each at most a few dozen characters, so a long line does not flood the output. A
/// message can quote the file's own text, so a message is as long as the text it quotes, and the size limit bounds it.
pub fn render(report: &Report, file: &str, text: &str) -> String {
    // A text with nothing after its byte-order mark has no lines to point into. `yaml::lines` would count one empty
    // line, so it is not used then.
    let body = yaml::strip_bom(text);
    let lines = if body.is_empty() {
        Vec::new()
    } else {
        yaml::lines(body)
    };
    let mut out = String::new();
    // The characters of the line that was split last. Findings are in file order, so a line with many findings is
    // split once, not once per finding.
    let mut split_line = 0;
    let mut chars: Vec<char> = Vec::new();
    for d in &report.diagnostics {
        let width = d.pos.line.to_string().len();
        let source_file = d
            .file
            .as_ref()
            .map_or_else(|| file.to_string(), |path| path.display().to_string());
        out.push_str(&format!(
            "{}[{}]: {}\n",
            d.severity().label(),
            d.code,
            d.message
        ));
        out.push_str(&format!(
            "{:width$}--> {source_file}:{}:{}\n",
            "", d.pos.line, d.pos.col
        ));
        out.push_str(&format!("{:width$} |\n", ""));
        // A finding from another file has no source text here; its path and position still name it.
        if d.file.is_none() {
            if let Some(source) = d.pos.line.checked_sub(1).and_then(|i| lines.get(i)) {
                if split_line != d.pos.line {
                    chars = source.chars().collect();
                    split_line = d.pos.line;
                }
                let (shown, offset, carets) = snippet(&chars, d.pos.col, d.len);
                out.push_str(&format!("{:>width$} | {shown}\n", d.pos.line));
                if carets > 0 {
                    let spaces = " ".repeat(offset);
                    out.push_str(&format!("{:width$} | {spaces}{}\n", "", "^".repeat(carets)));
                }
            }
        }
        if let Some(help) = &d.help {
            out.push_str(&format!("help: {help}\n"));
        }
        out.push('\n');
    }
    out
}

/// The part of a source line that a finding shows, where the underline starts within that part, and how many
/// characters it underlines. A finding shows at most `CONTEXT` characters on each side of its place, and an
/// ellipsis marks each side where the line was cut. The underline is at most `CONTEXT` characters long, so a
/// finding that spans a long value does not print the value.
fn snippet(chars: &[char], col: usize, len: usize) -> (String, usize, usize) {
    const CONTEXT: usize = 60;
    let total = chars.len();
    let focus = col.saturating_sub(1).min(total);
    let carets = len.min(CONTEXT);
    let start = focus.saturating_sub(CONTEXT);
    let end = (focus + carets.max(1) + CONTEXT).min(total);
    let mut shown = String::new();
    if start > 0 {
        shown.push('…');
    }
    shown.extend(&chars[start..end]);
    if end < total {
        shown.push('…');
    }
    let offset = focus - start + usize::from(start > 0);
    (shown, offset, carets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pos;

    #[test]
    fn the_summary_uses_singular_and_plural_forms() {
        assert_eq!(summary(&Report::default()), "0 errors, 0 warnings, 0 hints");
        let one = Report {
            diagnostics: vec![Diagnostic::new("LAT-H001", crate::Pos::START, 1, "x")],
        };
        assert_eq!(summary(&one), "0 errors, 0 warnings, 1 hint");
    }

    #[test]
    fn a_file_with_only_carriage_returns_shows_the_right_line() {
        let text = "name: shop\rversion: 0.1.0\rclasses: {}\r";
        let out = render(&check_text(text), "f.yaml", text);
        assert!(out.contains("--> f.yaml:3:1"), "{out}");
        assert!(out.contains("3 | classes: {}"), "{out}");
    }

    #[test]
    fn a_long_line_shows_only_the_part_around_the_finding() {
        let line = format!("name: {}", "x".repeat(100_000));
        let finding = Diagnostic::new(
            "LAT-E002",
            Pos {
                line: 1,
                col: 50_000,
            },
            3,
            "x",
        );
        let report = Report {
            diagnostics: vec![finding],
        };
        let out = render(&report, "f.yaml", &line);
        let source = out
            .lines()
            .find(|l| l.starts_with("1 | "))
            .expect("the source line is shown");
        assert!(
            source.chars().count() < 200,
            "{} characters",
            source.chars().count()
        );
        assert!(source.contains('…'), "{source}");
        assert!(out.contains("^^^"), "{out}");
    }

    #[test]
    fn a_finding_with_no_text_shows_no_source_line() {
        let out = render(&too_large_report(2_000_000), "f.yaml", "");
        assert!(out.contains("error[LAT-E011]"), "{out}");
        assert!(!out.contains("1 |"), "{out}");
    }

    #[test]
    fn a_text_with_only_a_byte_order_mark_shows_no_source_line() {
        let report = Report {
            diagnostics: vec![Diagnostic::new(
                "LAT-E015",
                Pos::START,
                0,
                "the file is empty",
            )],
        };
        for text in ["", "\u{feff}"] {
            let out = render(&report, "f.yaml", text);
            assert!(!out.contains("1 |"), "{text:?}: {out}");
        }
    }

    #[test]
    fn a_span_that_covers_a_long_value_is_underlined_for_a_bounded_length() {
        let line = format!("name: {}", "x".repeat(100_000));
        let finding = Diagnostic::new("LAT-E002", Pos { line: 1, col: 7 }, 100_000, "x");
        let report = Report {
            diagnostics: vec![finding],
        };
        let out = render(&report, "f.yaml", &line);
        let source = out
            .lines()
            .find(|l| l.starts_with("1 | "))
            .expect("the source line is shown");
        assert!(
            source.chars().count() < 200,
            "{} characters",
            source.chars().count()
        );
        let underline = out
            .lines()
            .find(|l| l.contains('^'))
            .expect("the underline is shown");
        assert!(
            underline.matches('^').count() <= 60,
            "{} carets",
            underline.matches('^').count()
        );
    }

    #[test]
    fn a_reader_is_read_to_one_byte_past_the_limit_and_no_further() {
        let limit = yaml::MAX_BYTES;
        let exact = vec![b'#'; limit];
        assert_eq!(
            read_bounded(&exact[..]).expect("the bytes are read"),
            Contents::Bytes(exact.clone())
        );
        let over = vec![b'#'; limit + 1];
        assert_eq!(
            read_bounded(&over[..]).expect("the bytes are read"),
            Contents::TooLarge(limit as u64 + 1)
        );
        // A reader that keeps yielding bytes, as a file does while it grows, is refused at one byte past the limit.
        assert_eq!(
            read_bounded(std::io::repeat(b'#')).expect("the bytes are read"),
            Contents::TooLarge(limit as u64 + 1)
        );
    }

    #[test]
    fn a_byte_order_mark_is_not_counted_in_the_position_of_invalid_text() {
        let (_, report) = load_bytes(b"\xEF\xBB\xBFname: \xFF\n");
        assert_eq!(report.diagnostics[0].code, "LAT-E010");
        assert_eq!(report.diagnostics[0].pos, Pos { line: 1, col: 7 });
    }
}
