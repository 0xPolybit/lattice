//! The YAML reader. It turns the text of `ontology.yaml` into a tree of text, lists, and
//! mappings, and every node carries its position. It enforces the reader's policy from
//! ADR-011, and it reports the first problem it finds as one diagnostic:
//!
//! - at most 1 MiB of text;
//! - a leading byte-order mark is removed, and a NUL byte is an error;
//! - no anchors (`&name`) and no aliases (`*name`), so nothing is ever expanded;
//! - at most 64 levels of nesting, for block and flow collections alike;
//! - no repeated key in one mapping;
//! - exactly one document, and keys that are text, not lists or mappings.
//!
//! The tree is built from saphyr's event parser. No library loader is used, because the
//! loaders overflow the stack on deeply nested block collections (see `spikes/yaml-parser`).

use std::collections::HashSet;

use saphyr_parser::{Event, Parser, ScalarStyle};

use crate::diagnostic::{Diagnostic, Pos};

/// The largest file the reader accepts, in bytes.
pub const MAX_BYTES: usize = 1024 * 1024;

/// The deepest allowed nesting of lists and mappings.
pub const MAX_DEPTH: usize = 64;

/// A value written as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scalar {
    pub text: String,
    /// True for text in quotes. Quoted text is never read as a number or a boolean.
    pub quoted: bool,
}

/// What a node holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Scalar(Scalar),
    Seq(Vec<Node>),
    Map(Vec<Entry>),
}

/// One node of the tree, with the position where it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub value: Value,
    pub pos: Pos,
    /// Length in characters of the node's first line, for underlining.
    pub len: usize,
}

/// One key and its value, in a mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub key_pos: Pos,
    pub key_len: usize,
    pub value: Node,
}

/// Removes a leading byte-order mark, which some Windows editors add.
pub fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// Splits text into lines. A line break is LF, CRLF, or a lone CR, as YAML allows.
pub fn lines(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                out.push(&text[start..i]);
                if bytes.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                start = i + 1;
            }
            b'\n' => {
                out.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&text[start..]);
    out
}

/// The position of byte `index` in `text`: a 1-based line and a 1-based character column.
/// Line breaks are counted as in [`lines`].
pub fn pos_of_byte(text: &str, index: usize) -> Pos {
    let before = &text.as_bytes()[..index];
    let mut line = 1;
    let mut line_start = 0;
    let mut i = 0;
    while i < before.len() {
        match before[i] {
            b'\r' => {
                if before.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                line += 1;
                line_start = i + 1;
            }
            b'\n' => {
                line += 1;
                line_start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    Pos {
        line,
        col: text[line_start..index].chars().count() + 1,
    }
}

/// The finding for a file over the size limit. Its position is the start of the file, because no part of the file is
/// read, so it has no line to point into.
pub fn too_large(len: u64) -> Diagnostic {
    Diagnostic::new(
        "LAT-E011",
        Pos::START,
        0,
        format!("the file is {len} bytes, over the limit of {MAX_BYTES} bytes"),
    )
    .with_help("look for pasted data or generated content that does not belong in the schema")
}

/// Reads one document. Returns `Ok(None)` when the file has no content.
pub fn read(text: &str) -> Result<Option<Node>, Diagnostic> {
    if text.len() > MAX_BYTES {
        return Err(too_large(text.len() as u64));
    }
    let text = strip_bom(text);
    if let Some(index) = text.find('\0') {
        return Err(Diagnostic::new(
            "LAT-E010",
            pos_of_byte(text, index),
            1,
            "the file contains a NUL byte, which YAML does not allow",
        )
        .with_help(
            "remove the stray character; the file may be damaged or saved in the wrong encoding",
        ));
    }
    let mut builder = Builder::default();
    let mut parser = Parser::new_from_str(text);
    while let Some(item) = parser.next_event() {
        let (event, span) = match item {
            Ok(pair) => pair,
            Err(error) => {
                return Err(parser_error(
                    error.marker().line(),
                    error.marker().col(),
                    error.info(),
                ));
            }
        };
        // saphyr counts columns from 0, so one is added. Lengths come from the end marker.
        let at = Pos {
            line: span.start.line(),
            col: span.start.col() + 1,
        };
        let len = if span.end.line() == span.start.line() {
            span.end.col().saturating_sub(span.start.col()).max(1)
        } else {
            1
        };
        builder.feed(event, at, len)?;
        if builder.finished {
            break;
        }
    }
    builder.finish()
}

/// A key waiting for its value.
struct Key {
    text: String,
    pos: Pos,
    len: usize,
}

/// A list or mapping that is still open.
enum Frame {
    Seq {
        items: Vec<Node>,
        pos: Pos,
    },
    Map {
        entries: Vec<Entry>,
        names: HashSet<String>,
        key: Option<Key>,
        pos: Pos,
    },
}

/// Builds the tree from the parser's events, and enforces the policy as each event arrives.
#[derive(Default)]
struct Builder {
    stack: Vec<Frame>,
    root: Option<Node>,
    documents: usize,
    finished: bool,
}

impl Builder {
    fn feed(&mut self, event: Event<'_>, at: Pos, len: usize) -> Result<(), Diagnostic> {
        match event {
            Event::DocumentStart(_) => {
                self.documents += 1;
                if self.documents > 1 {
                    return Err(Diagnostic::new(
                        "LAT-E012",
                        at,
                        len,
                        "the file contains more than one YAML document",
                    )
                    .with_help("keep one schema per file, and remove the second '---' line and what follows it"));
                }
            }
            Event::Scalar(value, style, anchor, tag) => {
                if anchor != 0 {
                    return Err(anchor_error(at, len));
                }
                if tag.is_some() {
                    return Err(tag_error(at, len));
                }
                let quoted = !matches!(style, ScalarStyle::Plain);
                self.scalar(value.into_owned(), quoted, at, len)?;
            }
            Event::SequenceStart(anchor, tag) => {
                if anchor != 0 {
                    return Err(anchor_error(at, len));
                }
                if tag.is_some() {
                    return Err(tag_error(at, len));
                }
                self.open(
                    Frame::Seq {
                        items: Vec::new(),
                        pos: at,
                    },
                    at,
                )?;
            }
            Event::MappingStart(anchor, tag) => {
                if anchor != 0 {
                    return Err(anchor_error(at, len));
                }
                if tag.is_some() {
                    return Err(tag_error(at, len));
                }
                let frame = Frame::Map {
                    entries: Vec::new(),
                    names: HashSet::new(),
                    key: None,
                    pos: at,
                };
                self.open(frame, at)?;
            }
            Event::SequenceEnd => match self.stack.pop() {
                Some(Frame::Seq { items, pos }) => {
                    self.attach(Node {
                        value: Value::Seq(items),
                        pos,
                        len: 1,
                    })?;
                }
                _ => return Err(internal("a list ends where no list was open")),
            },
            Event::MappingEnd => match self.stack.pop() {
                Some(Frame::Map {
                    entries, key, pos, ..
                }) => {
                    if let Some(key) = key {
                        return Err(Diagnostic::new(
                            "LAT-E016",
                            key.pos,
                            key.len,
                            format!("'{}' has no value", key.text),
                        )
                        .with_help("give it a value, or remove the line"));
                    }
                    self.attach(Node {
                        value: Value::Map(entries),
                        pos,
                        len: 1,
                    })?;
                }
                _ => return Err(internal("a mapping ends where no mapping was open")),
            },
            // An alias names an anchor the parser has already sent, and every anchor is refused as it arrives, so
            // `read` never reaches this arm. It stays so that an alias cannot fall through to `_` below and be
            // dropped without a word.
            Event::Alias(_) => return Err(alias_error(at, len)),
            Event::StreamEnd => self.finished = true,
            _ => {}
        }
        Ok(())
    }

    /// A scalar is either the next key of the open mapping, or a value.
    fn scalar(
        &mut self,
        text: String,
        quoted: bool,
        at: Pos,
        len: usize,
    ) -> Result<(), Diagnostic> {
        if let Some(Frame::Map { key, .. }) = self.stack.last_mut() {
            if key.is_none() {
                *key = Some(Key { text, pos: at, len });
                return Ok(());
            }
        }
        self.attach(Node {
            value: Value::Scalar(Scalar { text, quoted }),
            pos: at,
            len,
        })
    }

    fn open(&mut self, frame: Frame, at: Pos) -> Result<(), Diagnostic> {
        if let Some(Frame::Map { key: None, .. }) = self.stack.last() {
            return Err(Diagnostic::new(
                "LAT-E012",
                at,
                1,
                "keys must be plain text, not lists or mappings",
            )
            .with_help("write the key as a single word, or as a quoted string"));
        }
        if self.stack.len() >= MAX_DEPTH {
            return Err(Diagnostic::new(
                "LAT-E013",
                at,
                1,
                format!("nesting is deeper than {MAX_DEPTH} levels"),
            )
            .with_help(format!(
                "flatten the structure; a schema rarely needs more than {MAX_DEPTH} levels"
            )));
        }
        self.stack.push(frame);
        Ok(())
    }

    /// Places a finished node: as the root, as the next list item, or as the value of the
    /// open mapping's pending key.
    fn attach(&mut self, node: Node) -> Result<(), Diagnostic> {
        match self.stack.last_mut() {
            None => {
                if self.root.is_some() {
                    return Err(Diagnostic::new(
                        "LAT-E012",
                        node.pos,
                        node.len,
                        "the file contains more than one top-level value",
                    )
                    .with_help("a schema is one mapping of keys, such as 'name' and 'classes'"));
                }
                self.root = Some(node);
                Ok(())
            }
            Some(Frame::Seq { items, .. }) => {
                items.push(node);
                Ok(())
            }
            Some(Frame::Map {
                entries,
                names,
                key,
                ..
            }) => {
                let Some(key) = key.take() else {
                    return Err(internal("a value arrived without a key"));
                };
                if !names.insert(key.text.clone()) {
                    return Err(Diagnostic::new(
                        "LAT-E014",
                        key.pos,
                        key.len,
                        format!("duplicate key '{}' in this mapping", key.text),
                    )
                    .with_help(
                        "remove one of the two entries; a key may appear only once in a mapping",
                    ));
                }
                entries.push(Entry {
                    key: key.text,
                    key_pos: key.pos,
                    key_len: key.len,
                    value: node,
                });
                Ok(())
            }
        }
    }

    fn finish(self) -> Result<Option<Node>, Diagnostic> {
        if !self.stack.is_empty() {
            return Err(internal("the file ends inside a list or mapping"));
        }
        Ok(self.root)
    }
}

/// The finding for an alias. The parser reports an alias whose anchor it has not seen, and the builder refuses an alias
/// that it is sent, so both name this one finding and its hint.
fn alias_error(at: Pos, len: usize) -> Diagnostic {
    Diagnostic::new(
        "LAT-E012",
        at,
        len,
        "aliases (*name) are not allowed in ontology files",
    )
    .with_help("write the value out in full where it is needed")
}

/// A fault in the reader itself. No file reaches it, but it still carries a hint, so that a fault is never printed bare.
fn internal(message: &str) -> Diagnostic {
    Diagnostic::new(
        "LAT-E010",
        Pos::START,
        0,
        format!("internal reader error: {message}"),
    )
    .with_help(
        "this is a fault in lattice, not in the file; report it with the file that triggers it",
    )
}

fn tag_error(at: Pos, len: usize) -> Diagnostic {
    Diagnostic::new(
        "LAT-E012",
        at,
        len,
        "tags (such as !!str) are not allowed in ontology files",
    )
    .with_help("remove the tag; the schema decides what each value means")
}

fn anchor_error(at: Pos, len: usize) -> Diagnostic {
    Diagnostic::new(
        "LAT-E012",
        at,
        len,
        "anchors (&name) are not allowed in ontology files",
    )
    .with_help("write the value out in full; a schema does not need anchors")
}

/// Turns a parser error into a diagnostic. `col` is the parser's own, counted from 0.
fn parser_error(line: usize, col: usize, info: &str) -> Diagnostic {
    let pos = Pos { line, col: col + 1 };
    if info.contains("unknown anchor") {
        // The parser reports an alias whose anchor it has not seen. It is an alias all the same, so it gets the
        // alias finding, not the generic one for text that is not YAML.
        return alias_error(pos, 1);
    }
    if info.contains("recursion limit") {
        // The parser has its own limit on nesting, which it can reach before the reader's check does. Its message is
        // worded apart from the reader's, so that a case can tell the two apart.
        return Diagnostic::new(
            "LAT-E013",
            pos,
            1,
            "the parser stopped at a nesting depth beyond its own limit",
        )
        .with_help(format!(
            "flatten the structure; a schema rarely needs more than {MAX_DEPTH} levels"
        ));
    }
    let help = if info.to_ascii_lowercase().contains("tab") {
        "indent with spaces, not tabs"
    } else {
        "check the line shown; YAML is strict about indentation, colons, and quotes"
    };
    Diagnostic::new(
        "LAT-E010",
        pos,
        1,
        format!("the file is not valid YAML: {info}"),
    )
    .with_help(help)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_are_counted_in_characters() {
        assert_eq!(pos_of_byte("é\nab", 3), Pos { line: 2, col: 1 });
        assert_eq!(pos_of_byte("éa", 2), Pos { line: 1, col: 2 });
    }

    #[test]
    fn an_alias_event_is_refused_as_a_backstop() {
        // `read` never sends an alias here, because the anchor it names is refused first. This feeds the event
        // directly, so the arm is tested and cannot quietly stop working.
        let error = Builder::default()
            .feed(Event::Alias(1), Pos::START, 1)
            .unwrap_err();
        assert_eq!(error.code, "LAT-E012");
        assert!(error.message.contains("aliases"), "{}", error.message);
    }

    #[test]
    fn the_refusals_the_parser_never_causes_still_carry_hints() {
        // The parser never sends these event sequences, so the reader's checks for them are driven here.
        let scalar = |text: &'static str| {
            Event::Scalar(
                std::borrow::Cow::Borrowed(text),
                ScalarStyle::Plain,
                0,
                None,
            )
        };
        let feed = |events: Vec<Event<'static>>| -> Diagnostic {
            let mut builder = Builder::default();
            let mut outcome = Ok(());
            for event in events {
                outcome = builder.feed(event, Pos::START, 1);
                if outcome.is_err() {
                    break;
                }
            }
            outcome.unwrap_err()
        };
        let refusals = [
            feed(vec![Event::Alias(1)]),
            feed(vec![scalar("a"), scalar("b")]),
            feed(vec![
                Event::MappingStart(0, None),
                scalar("key"),
                Event::MappingEnd,
            ]),
            internal("a test message"),
        ];
        for error in refusals {
            assert!(
                error
                    .help
                    .as_deref()
                    .is_some_and(|help| crate::diagnostic::says_something(help, &error.message)),
                "{} has no hint: {:?}",
                error.message,
                error.help
            );
        }
    }

    #[test]
    fn a_byte_order_mark_is_removed() {
        assert_eq!(strip_bom("\u{feff}name: shop"), "name: shop");
        assert_eq!(strip_bom("name: shop"), "name: shop");
    }

    #[test]
    fn carriage_returns_and_crlf_are_line_breaks() {
        assert_eq!(lines("a\rb\r\nc\nd"), vec!["a", "b", "c", "d"]);
        assert_eq!(lines("x\n"), vec!["x", ""]);
        assert_eq!(pos_of_byte("a\rb", 2), Pos { line: 2, col: 1 });
        assert_eq!(pos_of_byte("a\r\nb", 3), Pos { line: 2, col: 1 });
        assert_eq!(pos_of_byte("a\rbc", 3), Pos { line: 2, col: 2 });
    }
}
