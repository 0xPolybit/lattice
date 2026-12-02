//! A diagnostic is one finding about a file: a code, a message, a position, and, where
//! possible, a hint that says how to fix it.

use std::collections::BTreeSet;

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
}

impl Diagnostic {
    pub fn new(code: &'static str, pos: Pos, len: usize, message: impl Into<String>) -> Self {
        Diagnostic {
            code,
            message: message.into(),
            pos,
            len,
            help: None,
        }
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn severity(&self) -> Severity {
        severity_of(self.code)
    }
}

/// Whether a hint says something a reader can act on: at least three different words, at least two of which the message
/// does not use, no placeholder, no filler phrase, and no word written twice in a row. The gate and the unit tests both
/// apply this rule, so there is one definition of a hint with substance. It checks those faults and nothing more about
/// the wording.
#[doc(hidden)]
pub fn says_something(help: &str, message: &str) -> bool {
    const PLACEHOLDERS: [&str; 4] = ["todo", "tbd", "fixme", "placeholder"];
    const FILLER: [&str; 4] = [
        "an error occurred",
        "something went wrong",
        "try again",
        "invalid input",
    ];
    let text = help.trim().to_ascii_lowercase();
    if PLACEHOLDERS.iter().any(|word| text.contains(word))
        || FILLER.iter().any(|phrase| text.contains(phrase))
    {
        return false;
    }
    // A word written twice in a row is padding, such as "the the", whatever the message says.
    let in_order = words_of(help);
    if in_order.windows(2).any(|pair| pair[0] == pair[1]) {
        return false;
    }
    // Distinct words, so that a repeated word does not count twice as substance.
    let words: BTreeSet<String> = in_order.into_iter().collect();
    let message_words: BTreeSet<String> = words_of(message).into_iter().collect();
    let new_words = words
        .iter()
        .filter(|word| !message_words.contains(*word))
        .count();
    words.len() >= 3 && new_words >= 2
}

/// The words of a text in lower case, without the punctuation around each one.
fn words_of(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|word| {
            word.trim_matches(|c: char| !c.is_alphanumeric())
                .to_ascii_lowercase()
        })
        .filter(|word| !word.is_empty())
        .collect()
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

    #[test]
    fn a_hint_must_add_substance_to_its_message() {
        // A hint that says what to do, in words that the message does not use.
        assert!(says_something(
            "add a namespace line such as namespace: https://example.org/shop#",
            "a design needs a namespace"
        ));
        // A restatement of the message, with a full stop, other capitals, or a word repeated.
        assert!(!says_something("the file is empty.", "the file is empty"));
        assert!(!says_something(
            "Enum 'Status' has no values, the",
            "enum 'Status' has no values"
        ));
        assert!(!says_something(
            "enum 'Status' has no values the the",
            "enum 'Status' has no values"
        ));
        // A word repeated in a row is padding, even when the names differ.
        assert!(!says_something(
            "enum 'Colour' has no values the the",
            "enum 'Status' has no values"
        ));
        // One new word is not enough.
        assert!(!says_something(
            "the file is empty, please",
            "the file is empty"
        ));
        // Too few words.
        assert!(!says_something("write it", "a ] outside a class"));
        // Two distinct words, one of them new, and one word written twice: a count of occurrences would accept this, so
        // the test holds the rule to distinct words.
        assert!(!says_something(
            "add enum add",
            "enum 'Status' has no values"
        ));
        // Filler and placeholders, whatever the message.
        assert!(!says_something(
            "an error occurred while reading the file",
            "a message"
        ));
        assert!(!says_something(
            "something went wrong with the file",
            "a message"
        ));
        assert!(!says_something(
            "TODO write a real hint for this error",
            "a message"
        ));
        assert!(!says_something("", "a message"));
    }
}
