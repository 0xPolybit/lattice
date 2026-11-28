//! Running the checks on a file, and printing the findings for people.

use crate::check;
use crate::diagnostic::{Diagnostic, Severity};
use crate::schema;
use crate::yaml;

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

/// Checks the raw bytes of a file. Text that is not UTF-8 is reported with its position.
pub fn check_bytes(bytes: &[u8]) -> Report {
    load_bytes(bytes).1
}

/// Reads and checks the raw bytes of a file, and returns the schema with the findings. Text that
/// is not UTF-8 is reported with its position, and no schema is returned for it.
pub fn load_bytes(bytes: &[u8]) -> (Option<schema::Schema>, Report) {
    match std::str::from_utf8(bytes) {
        Ok(text) => load_text(text),
        Err(error) => {
            let valid = std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default();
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
    let mut diagnostics = Vec::new();
    let schema = match yaml::read(text) {
        Err(diagnostic) => {
            diagnostics.push(diagnostic);
            None
        }
        Ok(root) => {
            let schema = schema::build(root.as_ref(), &mut diagnostics);
            check::check(&schema, &mut diagnostics);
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

/// Prints each finding with its code, its place in the file, the line itself, and the hint.
pub fn render(report: &Report, file: &str, text: &str) -> String {
    let lines = yaml::lines(yaml::strip_bom(text));
    let mut out = String::new();
    for d in &report.diagnostics {
        let width = d.pos.line.to_string().len();
        out.push_str(&format!(
            "{}[{}]: {}\n",
            d.severity().label(),
            d.code,
            d.message
        ));
        out.push_str(&format!(
            "{:width$}--> {file}:{}:{}\n",
            "", d.pos.line, d.pos.col
        ));
        out.push_str(&format!("{:width$} |\n", ""));
        if let Some(source) = d.pos.line.checked_sub(1).and_then(|i| lines.get(i)) {
            out.push_str(&format!("{:>width$} | {source}\n", d.pos.line));
            if d.len > 0 {
                let spaces = " ".repeat(d.pos.col.saturating_sub(1));
                out.push_str(&format!("{:width$} | {spaces}{}\n", "", "^".repeat(d.len)));
            }
        }
        if let Some(help) = &d.help {
            out.push_str(&format!("help: {help}\n"));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
