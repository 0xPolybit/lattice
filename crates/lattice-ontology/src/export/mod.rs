//! `lattice export`: writes a design in a format that other tools read. Each format is written from
//! the schema model, following the mapping table in docs/04.
//!
//! Before a format is written, the design is checked for what that format cannot express. Each
//! problem is a diagnostic, LAT-E020, with its place in the file, and nothing is written.

pub mod jsonschema;
pub mod owl;

use crate::diagnostic::Diagnostic;
use crate::schema::{Schema, Spanned, Text};

/// The formats that `lattice export` knows. OWL and JSON Schema are written so far. The others are
/// named, and asking for one exits with a message that says it is not built yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Owl,
    Shacl,
    JsonSchema,
    Python,
    TypeScript,
    Markdown,
}

impl Format {
    /// Every format, in the order docs/07 lists them.
    pub const ALL: [Format; 6] = [
        Format::Owl,
        Format::Shacl,
        Format::JsonSchema,
        Format::Python,
        Format::TypeScript,
        Format::Markdown,
    ];

    /// The name used on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Format::Owl => "owl",
            Format::Shacl => "shacl",
            Format::JsonSchema => "jsonschema",
            Format::Python => "python",
            Format::TypeScript => "typescript",
            Format::Markdown => "markdown",
        }
    }

    /// The name of the format as people write it.
    pub fn label(self) -> &'static str {
        match self {
            Format::Owl => "OWL",
            Format::Shacl => "SHACL",
            Format::JsonSchema => "JSON Schema",
            Format::Python => "Python",
            Format::TypeScript => "TypeScript",
            Format::Markdown => "Markdown",
        }
    }

    /// The format with this name, if there is one.
    pub fn from_name(name: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|format| format.name() == name)
    }

    /// Whether the format is written yet.
    pub fn is_built(self) -> bool {
        matches!(self, Format::Owl | Format::JsonSchema)
    }
}

/// Why a design is not written in a format.
#[derive(Debug)]
pub enum ExportError {
    /// The design has problems that the format cannot express. Each is a diagnostic at its place in
    /// the file.
    Problems(Vec<Diagnostic>),
    /// The format is not written yet.
    NotBuilt(Format),
}

/// Writes the design in a format. A format that is not written yet is refused, and so is a design
/// with problems that the format cannot express; the problems are returned.
pub fn export(schema: &Schema, format: Format) -> Result<String, ExportError> {
    let write: fn(&Schema) -> String = match format {
        Format::Owl => owl::write,
        Format::JsonSchema => jsonschema::write,
        _ => return Err(ExportError::NotBuilt(format)),
    };
    let problems = problems(schema, format);
    if problems.is_empty() {
        Ok(write(schema))
    } else {
        Err(ExportError::Problems(problems))
    }
}

/// The problems that stop a design from being written in a format.
pub fn problems(schema: &Schema, format: Format) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    if matches!(format, Format::Owl | Format::Shacl) {
        namespace_problems(schema, format, &mut found);
    }
    if matches!(format, Format::JsonSchema | Format::Shacl) {
        pattern_problems(schema, format, &mut found);
    }
    if matches!(format, Format::Owl | Format::JsonSchema) {
        name_problems(schema, format, &mut found);
    }
    found
}

/// OWL and SHACL name things by full addresses, so a design needs a namespace for them, and the
/// namespace must be an address that a name can be joined to. A missing namespace is reported at the
/// name of the design, and a namespace that is not an address at the namespace itself.
fn namespace_problems(schema: &Schema, format: Format, found: &mut Vec<Diagnostic>) {
    match &schema.namespace {
        Some(namespace) => {
            if !is_namespace(&namespace.value) {
                found.push(
                    Diagnostic::new(
                        "LAT-E020",
                        namespace.pos,
                        namespace.len,
                        format!(
                            "the namespace '{}' cannot be used in {}: a namespace is an IRI with a scheme, such as https:, that ends in '#' or '/' and has no other '#'",
                            namespace.value,
                            format.label()
                        ),
                    )
                    .with_help("write an address such as 'https://example.org/shop#', so that each name can be joined to it"),
                );
            }
        }
        None => {
            let Some(name) = &schema.name else {
                return;
            };
            found.push(
                Diagnostic::new(
                    "LAT-E020",
                    name.pos,
                    name.len,
                    format!(
                        "a design needs a namespace to be written in {}",
                        format.label()
                    ),
                )
                .with_help("add a namespace line, such as 'namespace: https://example.org/shop#'"),
            );
        }
    }
}

/// Class and enum names become definitions, and a reference names one of them in a link. OWL also
/// names each property by its class and its name, so attribute and relation names are checked too.
/// This export takes only letters, digits, underscores, and hyphens in a name, which keeps every link
/// plain, and it needs each name once.
fn name_problems(schema: &Schema, format: Format, found: &mut Vec<Diagnostic>) {
    let mut names: Vec<&Text> = schema
        .enums
        .iter()
        .map(|enum_def| &enum_def.name)
        .chain(schema.classes.iter().map(|class| &class.name))
        .collect();
    if format == Format::Owl {
        for class in &schema.classes {
            names.extend(class.attributes.iter().map(|attribute| &attribute.name));
            names.extend(class.relations.iter().map(|relation| &relation.name));
        }
    }
    for name in names {
        if !is_plain_name(&name.value) {
            found.push(
                Diagnostic::new(
                    "LAT-E020",
                    name.pos,
                    name.len,
                    format!(
                        "the name '{}' cannot be used in {}: this export takes only letters, digits, underscores, and hyphens in names",
                        name.value,
                        format.label()
                    ),
                )
                .with_help("rename it, such as 'OrderItem' or 'order_item'"),
            );
        }
    }
    for class in &schema.classes {
        if schema
            .enums
            .iter()
            .any(|enum_def| enum_def.name.value == class.name.value)
        {
            found.push(
                Diagnostic::new(
                    "LAT-E020",
                    class.name.pos,
                    class.name.len,
                    format!(
                        "the name '{}' is used for both an enum and a class, and {} needs one definition for each name",
                        class.name.value,
                        format.label()
                    ),
                )
                .with_help("rename one of them, such as 'StatusClass' for the class"),
            );
        }
    }
}

/// The note that an abstract class carries, and the note that a unique attribute carries. Each is a
/// sentence that follows the description.
const ABSTRACT_NOTE: &str = "Abstract: create records of a child class instead.";
const UNIQUE_NOTE: &str = "Unique: no two records may share a value.";

/// A description with the notes after it, or `None` when there is neither.
fn with_notes(description: Option<&str>, notes: &[&str]) -> Option<String> {
    let mut parts: Vec<&str> = description.into_iter().collect();
    parts.extend_from_slice(notes);
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// Whether a namespace is an absolute IRI, as RFC 3987 defines one, that ends in '#' or '/', so that a
/// name can be joined to it. A '#' may appear only at the end, because a name joined after a second
/// '#' would not be an IRI.
fn is_namespace(text: &str) -> bool {
    let ends_well = text.ends_with('#') || text.ends_with('/');
    let hash_only_at_end = match text.matches('#').count() {
        0 => true,
        1 => text.ends_with('#'),
        _ => false,
    };
    ends_well && hash_only_at_end && oxiri::Iri::parse(text).is_ok()
}

/// Whether a name has only letters, digits, underscores, and hyphens.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn pattern_problems(schema: &Schema, format: Format, found: &mut Vec<Diagnostic>) {
    for class in &schema.classes {
        for attribute in &class.attributes {
            let Some(pattern) = &attribute.pattern else {
                continue;
            };
            if let Some(construct) = pattern_construct(&pattern.value) {
                found.push(
                    Diagnostic::new(
                        "LAT-E020",
                        pattern.pos,
                        pattern.len,
                        format!(
                            "the pattern of '{}.{}' uses {}, which {} does not read the same way as lattice does",
                            class.name.value,
                            attribute.name.value,
                            construct.name,
                            format.label()
                        ),
                    )
                    .with_help(construct.hint),
                );
            }
        }
    }
}

/// A construct in a pattern that another dialect reads differently, and what to write instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Construct {
    /// The construct as the message names it, such as `\d`.
    pub name: String,
    /// What to write instead.
    pub hint: &'static str,
}

/// The advice for a construct that stands for a set of characters.
const SAME_CHARACTERS: &str =
    "write the same characters out, such as [0-9] for digits or [A-Za-z] for letters";

/// The characters that the syntax of a regular expression gives a meaning. An escape of one of them
/// reads the same way in every dialect.
const SYNTAX_CHARACTERS: &str = "^$\\.*+?()[]{}|/";

/// The first construct in a pattern that another dialect reads differently from Rust's regular
/// expressions, or `None` when the pattern can be written as it is.
///
/// A pattern is written only from what reads the same way in JSON Schema's dialect (ECMA-262) and in
/// Rust: literal characters, escapes of syntax characters, the control escapes, two-digit and
/// four-digit hexadecimal escapes, anchors, groups written `(?:...)`, quantifiers after a character,
/// an escape, a class, or a group, and classes of
/// plain characters and ranges. Anything else is refused and named. Among the refused constructs
/// are `\d` (Rust matches more than ASCII digits), `\u{...}` (ECMA-262 has no such escape), the dot
/// (ECMA-262 excludes more line breaks), a class inside a class, the set operations `&&`, `--`, and
/// `~~`, a `]` that would start an empty class, characters beyond U+FFFF, and the quantifiers that
/// ECMA-262 rejects: after `^` or `$`, after another quantifier, or with nothing before them.
pub fn pattern_construct(pattern: &str) -> Option<Construct> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut index = 0;
    let mut in_class = false;
    let mut before = Before::Nothing;
    while index < chars.len() {
        let c = chars[index];
        if c as u32 > 0xFFFF {
            return Some(Construct {
                name: format!("the character U+{:X}", c as u32),
                hint: "this export cannot write a character beyond U+FFFF in a pattern; match it another way",
            });
        }
        if c == '\\' {
            if let Some(construct) = escape_construct(&chars, index, in_class) {
                return Some(construct);
            }
            index += 2;
            before = Before::Atom;
            continue;
        }
        if in_class {
            match c {
                ']' => {
                    in_class = false;
                    before = Before::Atom;
                }
                '[' => {
                    return Some(match posix_class_at(&chars, index) {
                        Some(class) => Construct {
                            name: format!("the POSIX class {class}"),
                            hint: SAME_CHARACTERS,
                        },
                        None => Construct {
                            name: "a class inside a class".to_string(),
                            hint: "write the characters in one class, such as [0-9a-f]",
                        },
                    });
                }
                '&' | '-' | '~' if chars.get(index + 1) == Some(&c) => {
                    return Some(Construct {
                        name: format!("the set operation {c}{c}"),
                        hint: "write the characters out in one class, such as [a-z]",
                    });
                }
                _ => {}
            }
        } else {
            match c {
                '[' => {
                    in_class = true;
                    index += 1;
                    if chars.get(index) == Some(&'^') {
                        index += 1;
                    }
                    if chars.get(index) == Some(&']') {
                        return Some(Construct {
                            name: "a ] at the start of a class".to_string(),
                            hint: "write the ] as \\] inside the class",
                        });
                    }
                    continue;
                }
                ']' => {
                    return Some(Construct {
                        name: "a ] outside a class".to_string(),
                        hint: "write it as \\]",
                    });
                }
                '}' => {
                    return Some(Construct {
                        name: "a } that is not part of a quantifier".to_string(),
                        hint: "write it as \\}",
                    });
                }
                '{' => {
                    if let Some(end) = quantifier_end(&chars, index) {
                        let text: String = chars[index..=end].iter().collect();
                        before = match after_quantifier(before, &text) {
                            Ok(next) => next,
                            Err(construct) => return Some(construct),
                        };
                        index = end + 1;
                        continue;
                    }
                    return Some(Construct {
                        name: "a brace that is not a quantifier".to_string(),
                        hint: "write it as \\{, or write a quantifier such as {2,3}",
                    });
                }
                '.' => {
                    return Some(Construct {
                        name: "the dot (.)".to_string(),
                        hint: "write [^\\n] for any character except a line break",
                    });
                }
                '(' if chars.get(index + 1) == Some(&'?') && chars.get(index + 2) != Some(&':') => {
                    return Some(Construct {
                        name: "(?...)".to_string(),
                        hint: "write the group without flags or a name, such as (?:ab|cd); for a letter in either case, write both, such as [aA]",
                    });
                }
                '*' | '+' | '?' => {
                    let text = c.to_string();
                    before = match after_quantifier(before, &text) {
                        Ok(next) => next,
                        Err(construct) => return Some(construct),
                    };
                }
                '^' | '$' => before = Before::Anchor,
                '|' => before = Before::Nothing,
                ')' => before = Before::Atom,
                '(' => {
                    // The guard above refuses every `(?` that is not `(?:`, so here `?` can only open `(?:`,
                    // whose `?:` is passed over, not read as a quantifier.
                    index += if chars.get(index + 1) == Some(&'?') {
                        3
                    } else {
                        1
                    };
                    before = Before::Nothing;
                    continue;
                }
                _ => before = Before::Atom,
            }
        }
        index += 1;
    }
    None
}

/// What comes before the next character of a pattern. It decides whether a quantifier may follow.
#[derive(Clone, Copy)]
enum Before {
    /// The start of the pattern, an opening parenthesis, or a bar: there is nothing to repeat yet.
    Nothing,
    /// A character, an escape, a class, or a closing parenthesis: a quantifier may follow.
    Atom,
    /// `^` or `$`: ECMA-262 does not allow a quantifier after them.
    Anchor,
    /// A quantifier: only a `?` may follow it, which makes it lazy.
    Quantifier,
    /// A lazy quantifier: nothing may follow it.
    Lazy,
}

/// The state after the quantifier `text`, which follows `before`, or the construct to refuse. ECMA-262
/// takes a quantifier only after a character, an escape, a class, or a group. Rust also takes one after
/// `^` or `$`, after another quantifier, and with nothing before it, so those are refused here. A `?`
/// right after a quantifier makes it lazy, which both dialects read the same way.
fn after_quantifier(before: Before, text: &str) -> Result<Before, Construct> {
    match before {
        Before::Atom => Ok(Before::Quantifier),
        Before::Quantifier if text == "?" => Ok(Before::Lazy),
        Before::Quantifier | Before::Lazy => Err(Construct {
            name: format!("the quantifier {text} after another quantifier"),
            hint: "write one quantifier, such as a* or a{2,3}; for a lazy match, add ? once, such as a*?",
        }),
        Before::Anchor => Err(Construct {
            name: format!("the quantifier {text} after ^ or $"),
            hint: "remove the quantifier, because ^ and $ cannot be repeated",
        }),
        Before::Nothing => Err(Construct {
            name: format!("the quantifier {text} with nothing before it"),
            hint: "write the character or group that it repeats before the quantifier",
        }),
    }
}

/// The construct that the escape at `index` starts, when the escape reads differently in another
/// dialect. `in_class` says whether the escape is inside a class.
fn escape_construct(chars: &[char], index: usize, in_class: bool) -> Option<Construct> {
    let next = *chars.get(index + 1)?;
    match next {
        'f' | 'n' | 'r' | 't' | 'v' => None,
        'x' | 'u' if chars.get(index + 2) == Some(&'{') => Some(Construct {
            name: format!("\\{next}{{...}}"),
            hint: "write the character itself, or an escape with two or four hex digits, such as \\x41 or \\u0041",
        }),
        'x' | 'u' => None,
        _ if SYNTAX_CHARACTERS.contains(next) || (in_class && next == '-') => None,
        _ if next.is_ascii_alphanumeric() => Some(Construct {
            name: format!("\\{next}"),
            hint: SAME_CHARACTERS,
        }),
        _ => Some(Construct {
            name: format!("\\{next}"),
            hint: "write the character without the backslash",
        }),
    }
}

/// The index of the `}` that closes a quantifier such as `{2}`, `{2,}`, or `{2,3}`, when the brace
/// at `start` opens one.
fn quantifier_end(chars: &[char], start: usize) -> Option<usize> {
    let digits = |from: usize| {
        chars[from..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count()
    };
    let first = digits(start + 1);
    if first == 0 {
        return None;
    }
    let mut end = start + 1 + first;
    if chars.get(end) == Some(&',') {
        end += 1 + digits(end + 1);
    }
    (chars.get(end) == Some(&'}')).then_some(end)
}

/// The POSIX class, such as `[:alpha:]` or `[:^digit:]`, that starts at `start`. It is read only
/// inside a class: outside one, `[:alpha:]` is a plain class of the characters `:`, `a`, `l`, `p`,
/// and `h`, which every dialect reads the same way.
fn posix_class_at(chars: &[char], start: usize) -> Option<String> {
    if chars.get(start) != Some(&'[') || chars.get(start + 1) != Some(&':') {
        return None;
    }
    let mut end = start + 2;
    if chars.get(end) == Some(&'^') {
        end += 1;
    }
    let letters = end;
    while end < chars.len() && chars[end].is_ascii_alphabetic() {
        end += 1;
    }
    if end > letters && chars.get(end) == Some(&':') && chars.get(end + 1) == Some(&']') {
        Some(chars[start..end + 2].iter().collect())
    } else {
        None
    }
}

/// Whether a flag is written as true. A flag that is not written is false.
fn flag(value: Option<&Spanned<bool>>) -> bool {
    value.is_some_and(|flag| flag.value)
}

#[cfg(test)]
mod tests {
    use super::{is_namespace, is_plain_name, pattern_construct, problems, Format};

    fn name_of(pattern: &str) -> Option<String> {
        pattern_construct(pattern).map(|construct| construct.name)
    }

    #[test]
    fn patterns_that_read_the_same_way_are_written_as_they_are() {
        for pattern in [
            "^[^@]+@[^@]+$",
            "^[:alpha:]+$",
            "^[a-z]+$",
            "^[a-z-]$",
            "^[a-z]{2}-[0-9]{3}$",
            "^a{2}b{1,}c{0,3}$",
            "^(?:ab|cd)+$",
            "^\\x41\\u0042$",
            "^\\n\\r\\t\\f\\v$",
            "^\\.\\*\\+\\?\\(\\)\\[\\]\\{\\}\\|\\/\\^\\$\\\\$",
            "^[\\]x]$",
            "^[\\-a]$",
            "^[^\\n]$",
            "^é+$",
            "^a*?$",
            "^a+?$",
            "^a??$",
            "^a{2,3}?$",
            "^(?:ab)*$",
            "^(ab)+$",
        ] {
            assert_eq!(name_of(pattern), None, "{pattern}");
        }
    }

    #[test]
    fn constructs_that_read_differently_are_named() {
        let cases = [
            ("^\\d+$", "\\d"),
            ("^\\W$", "\\W"),
            ("^\\b$", "\\b"),
            ("^\\a$", "\\a"),
            ("^\\U0000007F$", "\\U"),
            ("^\\Qa\\E$", "\\Q"),
            ("^\\u{41}$", "\\u{...}"),
            ("^\\x{41}$", "\\x{...}"),
            ("^\\<word\\>$", "\\<"),
            ("^\\-$", "\\-"),
            ("^\\#$", "\\#"),
            ("^\\_$", "\\_"),
            ("^.$", "the dot (.)"),
            ("^a]$", "a ] outside a class"),
            ("^a}$", "a } that is not part of a quantifier"),
            ("^a{$", "a brace that is not a quantifier"),
            ("^a{,3}$", "a brace that is not a quantifier"),
            ("^[[:alpha:]]+$", "the POSIX class [:alpha:]"),
            ("^[0-9&&[^4]]+$", "the set operation &&"),
            ("^[a-z[0-9]]+$", "a class inside a class"),
            ("^[a-z--[aeiou]]+$", "the set operation --"),
            ("^[a~~b]$", "the set operation ~~"),
            ("^[]a]$", "a ] at the start of a class"),
            ("^[^]a]$", "a ] at the start of a class"),
            ("^(?i)a$", "(?...)"),
            ("^(?P<n>a)$", "(?...)"),
            ("^😀$", "the character U+1F600"),
            ("^a*+$", "the quantifier + after another quantifier"),
            ("^a**$", "the quantifier * after another quantifier"),
            ("^a*??$", "the quantifier ? after another quantifier"),
            ("^a{2}{3}$", "the quantifier {3} after another quantifier"),
            ("^?$", "the quantifier ? after ^ or $"),
            ("^*a$", "the quantifier * after ^ or $"),
            ("^a$*$", "the quantifier * after ^ or $"),
            ("^(?:+a)$", "the quantifier + with nothing before it"),
            ("^a|?$", "the quantifier ? with nothing before it"),
        ];
        for (pattern, name) in cases {
            assert_eq!(name_of(pattern).as_deref(), Some(name), "{pattern}");
        }
    }

    #[test]
    fn names_are_letters_digits_underscores_and_hyphens() {
        assert!(is_plain_name("OrderItem"));
        assert!(is_plain_name("order_item-2"));
        assert!(!is_plain_name("Order Item"));
        assert!(!is_plain_name("Caf\u{e9}"));
        assert!(!is_plain_name(""));
    }

    #[test]
    fn a_namespace_is_an_address_that_ends_in_hash_or_slash() {
        for good in [
            "https://example.org/shop#",
            "https://example.org/shop/",
            "urn:shop#",
            "https://example.org/shop/#",
            "https://example.org/caf%C3%A9/",
            "https://example.org/café/",
        ] {
            assert!(is_namespace(good), "{good}");
        }
        for bad in [
            "example.org/shop#",
            "https://example.org/shop",
            "https://example.org/a b#",
            "urn:shop:",
            "https:",
            "",
            "https://example.org/a#b#",
            "https://example.org/a#b/",
            "https://example.org/%#",
            "https://example.org/x[1]/",
            "https://example.org/a\"b/",
        ] {
            assert!(!is_namespace(bad), "{bad}");
        }
    }

    #[test]
    fn owl_and_shacl_need_a_namespace() {
        let (schema, report) = crate::load_text(
            "name: shop\nversion: 0.1.0\ndescription: A test design.\nclasses:\n  Thing:\n    description: A thing.\n    attributes:\n      label: {type: string}\n",
        );
        assert!(!report.has_errors(), "{:#?}", report.diagnostics);
        let schema = schema.expect("the design loads");
        for format in [Format::Owl, Format::Shacl] {
            let found = problems(&schema, format);
            assert_eq!(found.len(), 1, "{format:?}");
            assert_eq!(found[0].code, "LAT-E020");
        }
        assert!(problems(&schema, Format::JsonSchema).is_empty());
    }
}
