//! A diagnostic is one finding about a file: a code, a message, a position, and, where
//! possible, a hint that says how to fix it.

use std::path::PathBuf;

/// A position in a file: a 1-based line and a 1-based column, counted in characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

impl Pos {
    /// The first character of a file.
    pub const START: Pos = Pos { line: 1, col: 1 };
}

/// How serious a finding is. Errors fail a check. Warnings and hints do not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Hint,
}

impl Severity {
    /// The word printed before the code, such as `error` in `error[LAT-E002]`.
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Hint => "hint",
        }
    }
}

/// One finding. The letter in the code sets the severity: `LAT-E...` is an error,
/// `LAT-W...` a warning, and `LAT-H...` a hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub pos: Pos,
    /// How many characters to underline, starting at `pos`. Zero means no underline.
    pub len: usize,
    pub help: Option<String>,
    /// The file that `pos` points into, when it is not the file being checked.
    pub file: Option<PathBuf>,
}

impl Diagnostic {
    pub fn new(code: &'static str, pos: Pos, len: usize, message: impl Into<String>) -> Self {
        Diagnostic {
            code,
            message: message.into(),
            pos,
            len,
            help: None,
            file: None,
        }
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// Names the file that the finding points into, when it is not the checked file.
    pub fn with_file(mut self, file: impl Into<PathBuf>) -> Self {
        self.file = Some(file.into());
        self
    }

    pub fn severity(&self) -> Severity {
        severity_of(self.code)
    }
}

/// The severity of a code, read from its letter.
pub fn severity_of(code: &str) -> Severity {
    match code.as_bytes().get(4) {
        Some(b'W') => Severity::Warning,
        Some(b'H') => Severity::Hint,
        _ => Severity::Error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_letter_of_the_code_sets_the_severity() {
        assert_eq!(severity_of("LAT-E002"), Severity::Error);
        assert_eq!(severity_of("LAT-W001"), Severity::Warning);
        assert_eq!(severity_of("LAT-H001"), Severity::Hint);
    }
}
