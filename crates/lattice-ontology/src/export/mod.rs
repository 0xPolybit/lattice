//! `lattice export`: writes a design in a format that other tools read. Each format is written from
//! the schema model, following the mapping table in docs/export.md.
//!
//! Before a format is written, the design is checked for what that format cannot express. Each
//! problem is a diagnostic, LAT-E020, with its place in the file, and nothing is written.

pub mod jsonschema;
pub mod linkml;
pub mod markdown;
pub mod ossie;
pub mod owl;
pub mod python;
pub mod shacl;
mod turtle;
pub mod typescript;

use crate::diagnostic::Diagnostic;
use crate::schema::{Schema, Spanned, Text};

/// The formats that `lattice export` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Owl,
    Shacl,
    JsonSchema,
    Python,
    TypeScript,
    Markdown,
    LinkML,
    Ossie,
}

impl Format {
    /// Every format, in the order docs/cli.md lists them.
    pub const ALL: [Format; 8] = [
        Format::Owl,
        Format::Shacl,
        Format::JsonSchema,
        Format::Python,
        Format::TypeScript,
        Format::Markdown,
        Format::LinkML,
        Format::Ossie,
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
            Format::LinkML => "linkml",
            Format::Ossie => "ossie",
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
            Format::LinkML => "LinkML",
            Format::Ossie => "Apache Ossie",
        }
    }

    /// The format with this name, if there is one.
    pub fn from_name(name: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|format| format.name() == name)
    }
}

/// Why a design is not written in a format.
#[derive(Debug)]
pub enum ExportError {
    /// The design has problems that the format cannot express. Each is a diagnostic at its place in
    /// the file.
    Problems(Vec<Diagnostic>),
}

/// Writes the design in a format. A design with problems that the format cannot express is refused, and
/// the problems are returned.
pub fn export(schema: &Schema, format: Format) -> Result<String, ExportError> {
    let write: fn(&Schema) -> String = match format {
        Format::Owl => owl::write,
        Format::Shacl => shacl::write,
        Format::JsonSchema => jsonschema::write,
        Format::Python => python::write,
        Format::TypeScript => typescript::write,
        Format::Markdown => markdown::write,
        Format::LinkML => linkml::write,
        Format::Ossie => ossie::write,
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
    if matches!(format, Format::Owl | Format::JsonSchema | Format::Shacl) {
        name_problems(schema, format, &mut found);
    }
    if format == Format::Shacl {
        shape_problems(schema, format, &mut found);
    }
    if format == Format::Python {
        python_name_problems(schema, &mut found);
    }
    if format == Format::TypeScript {
        typescript_name_problems(schema, &mut found);
    }
    if format == Format::Ossie {
        ossie::name_problems(schema, &mut found);
    }
    found
}

/// TypeScript declares a class as an interface and an enum as a type, so each needs an identifier that is
/// not a reserved word or a type that TypeScript predeclares, and a class and an enum may not share a name.
/// A property name is quoted when it is not an identifier, so the names of attributes and relations are not
/// checked here.
fn typescript_name_problems(schema: &Schema, found: &mut Vec<Diagnostic>) {
    let names = schema
        .enums
        .iter()
        .map(|enum_def| &enum_def.name)
        .chain(schema.classes.iter().map(|class| &class.name));
    for name in names {
        if !is_identifier(&name.value) || typescript::RESERVED.contains(&name.value.as_str()) {
            found.push(
                Diagnostic::new(
                    "LAT-E020",
                    name.pos,
                    name.len,
                    format!(
                        "the name '{}' cannot be used in TypeScript: a class or an enum needs letters, digits, and underscores, and a name that is not a reserved word or a type that TypeScript predeclares",
                        name.value
                    ),
                )
                .with_help("rename it, such as 'OrderItem'"),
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
                        "the name '{}' is used for both an enum and a class, and TypeScript needs one type for each name",
                        class.name.value
                    ),
                )
                .with_help("rename one of them, such as 'StatusClass' for the class"),
            );
        }
    }
}

/// Python needs every name to be an identifier, which is stricter than the plain names of the other
/// formats: a hyphen is not allowed in one, and neither is a keyword or a name that the generated module
/// uses. A class and an enum may not share a name, and an enum value becomes a member name, so it must be
/// an identifier too, not starting with an underscore, and not `name` or `value`, which `Enum` uses.
fn python_name_problems(schema: &Schema, found: &mut Vec<Diagnostic>) {
    let mut names: Vec<&Text> = schema
        .enums
        .iter()
        .map(|enum_def| &enum_def.name)
        .chain(schema.classes.iter().map(|class| &class.name))
        .collect();
    for class in &schema.classes {
        names.extend(class.attributes.iter().map(|attribute| &attribute.name));
        names.extend(class.relations.iter().map(|relation| &relation.name));
    }
    for name in names {
        // A name with two leading underscores is mangled inside a class body, and a dunder name belongs to
        // Python, so neither can be a field, a class, or an enum.
        let usable = is_identifier(&name.value)
            && !name.value.starts_with("__")
            && !python::KEYWORDS.contains(&name.value.as_str())
            && !python::RESERVED.contains(&name.value.as_str());
        if !usable {
            found.push(
                Diagnostic::new(
                    "LAT-E020",
                    name.pos,
                    name.len,
                    format!(
                        "the name '{}' cannot be used in Python: a name must be letters, digits, and underscores, must not start with two underscores, and must not be a keyword or a name that the module uses",
                        name.value
                    ),
                )
                .with_help("rename it, such as 'order_item'"),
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
                        "the name '{}' is used for both an enum and a class, and Python needs one definition for each name",
                        class.name.value
                    ),
                )
                .with_help("rename one of them, such as 'StatusClass' for the class"),
            );
        }
    }
    for enum_def in &schema.enums {
        for value in &enum_def.values {
            let text = value.name.value.as_str();
            let usable = is_identifier(text)
                && !python::KEYWORDS.contains(&text)
                && !text.starts_with('_')
                && text != "name"
                && text != "value"
                && text != "mro";
            if !usable {
                found.push(
                    Diagnostic::new(
                        "LAT-E020",
                        value.name.pos,
                        value.name.len,
                        format!(
                            "the value '{text}' of '{}' cannot be a member name in Python",
                            enum_def.name.value
                        ),
                    )
                    .with_help("write the value with letters, digits, and underscores, such as in_progress; it must not start with an underscore, and it must not be name, value, or mro, which Enum uses"),
                );
            }
        }
    }
}

/// Whether a name is an identifier made of ASCII letters, digits, and underscores, and not starting with a
/// digit. Python and TypeScript both need one for a class.
pub(super) fn is_identifier(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// SHACL names the shape of a class by adding `Shape` to the class name, so the shape of `Customer` is
/// `CustomerShape`. A class or enum with that name would share it, so the design is refused.
fn shape_problems(schema: &Schema, format: Format, found: &mut Vec<Diagnostic>) {
    for class in &schema.classes {
        let shape = shacl::shape_name(&class.name.value);
        let taken = schema.classes.iter().any(|other| other.name.value == shape)
            || schema
                .enums
                .iter()
                .any(|enum_def| enum_def.name.value == shape);
        if taken {
            found.push(
                Diagnostic::new(
                    "LAT-E020",
                    class.name.pos,
                    class.name.len,
                    format!(
                        "the shape of '{}' would be named '{shape}', which is the name of another class or enum in {}",
                        class.name.value,
                        format.label()
                    ),
                )
                .with_help("rename the other class or enum, because each class gets a shape named after it"),
            );
        }
    }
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
    if matches!(format, Format::Owl | Format::Shacl) {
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

/// A term's identity and deprecation note, as one comment sentence.
pub(super) fn term_note(iri: Option<&Text>, deprecated: Option<&Text>) -> Option<String> {
    let mut notes = Vec::new();
    if let Some(iri) = iri {
        notes.push(format!("identity IRI: {}", iri.value));
    }
    if let Some(note) = deprecated {
        notes.push(format!("deprecated: {}", note.value));
    }
    (!notes.is_empty()).then(|| notes.join("; "))
}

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
    // SHACL reads a pattern as XPath does. JSON Schema reads it as ECMA-262 does.
    let dialect = if format == Format::Shacl {
        Dialect::Xpath
    } else {
        Dialect::Ecma
    };
    for class in &schema.classes {
        for attribute in &class.attributes {
            let Some(pattern) = &attribute.pattern else {
                continue;
            };
            if let Some(construct) = pattern_construct(&pattern.value, dialect) {
                found.push(pattern_diagnostic(
                    &class.name.value,
                    &attribute.name.value,
                    pattern.pos,
                    pattern.len,
                    &construct,
                    format,
                ));
            }
        }
    }
}

/// The error for a pattern that uses a construct another dialect reads differently. The export builds it here, and so do
/// the unit tests, so the hint that a design sees is the one that the tests check.
fn pattern_diagnostic(
    class: &str,
    attribute: &str,
    pos: crate::Pos,
    len: usize,
    construct: &Construct,
    format: Format,
) -> Diagnostic {
    Diagnostic::new(
        "LAT-E020",
        pos,
        len,
        format!(
            "the pattern of '{class}.{attribute}' uses {}, which {} does not read the same way as lattice does",
            construct.name,
            format.label()
        ),
    )
    .with_help(construct.hint)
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
/// expressions, or `None` when the pattern can be written as it is. The dialect is the other syntax that
/// the pattern must read the same way in: ECMA-262 for JSON Schema, or XPath for SHACL.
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
pub fn pattern_construct(pattern: &str, dialect: Dialect) -> Option<Construct> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut index = 0;
    let mut in_class = false;
    let mut before = Before::Nothing;
    let mut class_item = ClassItem::Start;
    while index < chars.len() {
        let c = chars[index];
        if c as u32 > 0xFFFF {
            return Some(Construct {
                name: format!("the character U+{:X}", c as u32),
                hint: "this export cannot write a character beyond U+FFFF in a pattern; match it another way",
            });
        }
        if c == '\\' {
            if let Some(construct) = escape_construct(&chars, index, in_class, dialect) {
                return Some(construct);
            }
            class_item = match chars.get(index + 1) {
                Some('d' | 'D') => ClassItem::Other,
                _ => ClassItem::Single,
            };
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
                '^' if dialect == Dialect::Xpath => {
                    return Some(Construct {
                        name: "an unescaped ^ inside a class".to_string(),
                        hint: "write \\^ for a caret inside a class; an unescaped ^ is a negation only at the start of a class",
                    });
                }
                '-' if dialect == Dialect::Xpath => {
                    // A dash is itself only first or last in a class, and otherwise it is a range between two
                    // characters, so the character after a range cannot start another one.
                    let next = chars.get(index + 1);
                    if class_item == ClassItem::Start || next == Some(&']') {
                        class_item = ClassItem::Single;
                    } else if class_item == ClassItem::Single
                        && matches!(next, Some(end) if !matches!(end, '\\' | '[' | ']' | '-' | '^'))
                    {
                        index += 1;
                        class_item = ClassItem::Range;
                    } else {
                        return Some(Construct {
                            name: "a dash that is not a range".to_string(),
                            hint: "XPath 2.0 reads a dash as itself only first or last in a class, and as a range only between two characters; write it there, such as [-a] or [a-], or escape it as \\-",
                        });
                    }
                }
                _ => class_item = ClassItem::Single,
            }
        } else {
            match c {
                '[' => {
                    in_class = true;
                    class_item = ClassItem::Start;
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
                        before = match after_quantifier(before, &text, dialect) {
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
                '.' if dialect == Dialect::Ecma => {
                    return Some(Construct {
                        name: "the dot (.)".to_string(),
                        hint: "write [^\\n] for any character except a line break",
                    });
                }
                '(' if chars.get(index + 1) == Some(&'?')
                    && (dialect == Dialect::Xpath || chars.get(index + 2) != Some(&':')) =>
                {
                    return Some(Construct {
                        name: "(?...)".to_string(),
                        hint: if dialect == Dialect::Xpath {
                            "write a plain group, such as (ab|cd); XPath has no flags, names, or non-capturing groups"
                        } else {
                            "write the group without flags or a name, such as (?:ab|cd); for a letter in either case, write both, such as [aA]"
                        },
                    });
                }
                '*' | '+' | '?' => {
                    let text = c.to_string();
                    before = match after_quantifier(before, &text, dialect) {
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
    // A class that is still open at the end of the pattern is not a pattern that either dialect reads.
    if in_class {
        return Some(Construct {
            name: "a class that is not closed".to_string(),
            hint: "close the class with ], such as [a-z]",
        });
    }
    None
}

/// The regular-expression syntax that a pattern must read the same way in, besides Rust's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// ECMA-262, the syntax of JSON Schema's `pattern`.
    Ecma,
    /// XPath 2.0 regular expressions, which SPARQL's REGEX uses and so SHACL's `sh:pattern` uses.
    Xpath,
}

/// The escapes that XPath 2.0 reads, which SHACL's patterns use: the control escapes `\n`, `\r`, and `\t`,
/// `\d` and `\D` (the Unicode decimal digits, as in Rust), and a backslash before a syntax character that
/// XPath names. Every other escape is refused, because XPath 2.0 reads it differently or not at all.
fn xpath_escape_construct(next: char) -> Option<Construct> {
    match next {
        'n' | 'r' | 't' | 'd' | 'D' | '\\' | '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{'
        | '}' | '|' | '-' | '$' | '^' => None,
        'x' | 'u' => Some(Construct {
            name: format!("\\{next}"),
            hint: "XPath 2.0 has no hexadecimal escapes; write the character itself",
        }),
        'f' | 'v' => Some(Construct {
            name: format!("\\{next}"),
            hint: "XPath 2.0 reads only \\n, \\r, and \\t as control escapes; write the character itself",
        }),
        's' | 'S' | 'w' | 'W' => Some(Construct {
            name: format!("\\{next}"),
            hint: "XPath 2.0 defines \\s and \\w differently from Rust; write the characters out, such as [0-9] or [A-Za-z_]",
        }),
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

/// What the last item of a character class was, which decides where an XPath dash may stand.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ClassItem {
    /// Just after the `[` or the `[^`.
    Start,
    /// A character, or an escape of one.
    Single,
    /// The end of a range, such as the `z` of `a-z`.
    Range,
    /// A class escape, such as `\d`.
    Other,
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
/// takes a quantifier only after a character, an escape, a class, or a group, so a quantifier after `^`,
/// after `$`, or after another quantifier is refused here. A quantifier with nothing before it, as in `*a`,
/// is refused by the regular-expression check before a design reaches this function. A `?` right after a
/// quantifier makes it lazy, which both dialects read the same way.
fn after_quantifier(before: Before, text: &str, dialect: Dialect) -> Result<Before, Construct> {
    match before {
        Before::Atom => Ok(Before::Quantifier),
        Before::Quantifier if text == "?" => Ok(Before::Lazy),
        Before::Quantifier | Before::Lazy => Err(Construct {
            name: format!("the quantifier {text} after another quantifier"),
            hint: "write one quantifier, such as a* or a{2,3}; for a lazy match, add ? once, such as a*?",
        }),
        Before::Anchor => Err(Construct {
            name: format!("the quantifier {text} after ^ or $"),
            hint: if dialect == Dialect::Xpath {
                "repeating ^ or $ changes nothing, so remove the quantifier"
            } else {
                "remove the quantifier, because ECMA-262 does not repeat ^ or $"
            },
        }),
        Before::Nothing => Err(Construct {
            name: format!("the quantifier {text} with nothing before it"),
            hint: "write the character or group that it repeats before the quantifier",
        }),
    }
}

/// The construct that the escape at `index` starts, when the escape reads differently in another
/// dialect. `in_class` says whether the escape is inside a class.
fn escape_construct(
    chars: &[char],
    index: usize,
    in_class: bool,
    dialect: Dialect,
) -> Option<Construct> {
    let next = *chars.get(index + 1)?;
    if dialect == Dialect::Xpath {
        return xpath_escape_construct(next);
    }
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
    use super::{
        is_namespace, is_plain_name, pattern_construct, pattern_diagnostic, problems, Dialect,
        Format,
    };

    fn name_of(pattern: &str) -> Option<String> {
        pattern_construct(pattern, Dialect::Ecma).map(|construct| construct.name)
    }

    fn xpath_name_of(pattern: &str) -> Option<String> {
        pattern_construct(pattern, Dialect::Xpath).map(|construct| construct.name)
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
    fn patterns_that_xpath_reads_the_same_way_are_written_as_they_are() {
        for pattern in [
            "^[a-z]{2}-[0-9]{3}$",
            "^(ab|cd)+$",
            "^[^@]+@[^@]+$",
            "^\\.\\*\\+\\?\\(\\)\\[\\]\\{\\}\\|\\\\\\-$",
            "^[$]$",
            "^[^a]$",
            "^[\\^a]$",
            "^[-a]$",
            "^[a-]$",
            "^[a-z0-9_-]$",
            "^[a-z-]$",
            "^[\\-a]$",
            "^\\n\\r\\t$",
            "^é+$",
            "^\\$\\^$",
            "^\\d+\\D$",
            "^[\\d-]$",
            "^a.b$",
            "^a+?$",
            "^a{2,3}?$",
            "^(ab|cd)+?$",
        ] {
            assert_eq!(xpath_name_of(pattern), None, "{pattern}");
        }
    }

    #[test]
    fn constructs_that_xpath_reads_differently_are_named() {
        let cases = [
            ("^\\x41$", "\\x"),
            ("^\\u0042$", "\\u"),
            ("^\\f$", "\\f"),
            ("^\\s$", "\\s"),
            ("^\\w+$", "\\w"),
            ("^a\\/$", "\\/"),
            ("^(?:ab)$", "(?...)"),
            ("^*a$", "the quantifier * after ^ or $"),
            ("^a+?+$", "the quantifier + after another quantifier"),
            ("^[a^]$", "an unescaped ^ inside a class"),
            ("^[a-b-c]$", "a dash that is not a range"),
            ("^[\\D-z]$", "a dash that is not a range"),
            ("^[a-z$", "a class that is not closed"),
            ("^[a-\\d]$", "a dash that is not a range"),
            ("^[\\d-z]$", "a dash that is not a range"),
        ];
        for (pattern, name) in cases {
            let found = xpath_name_of(pattern);
            assert!(
                found
                    .as_deref()
                    .is_some_and(|found| found.starts_with(name)),
                "{pattern}: {found:?}"
            );
        }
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

    #[test]
    fn the_constructs_the_regex_check_refuses_first_still_carry_hints() {
        // The regular-expression check refuses these patterns before a design reaches the export, so no file reaches
        // their hints. The error the export builds for each one comes from the same function, and its hint is checked.
        for pattern in ["a{x", "[a-z", "*a"] {
            let construct = pattern_construct(pattern, Dialect::Ecma)
                .unwrap_or_else(|| panic!("{pattern} is not refused"));
            let found = pattern_diagnostic(
                "Thing",
                "label",
                crate::Pos::START,
                1,
                &construct,
                Format::JsonSchema,
            );
            let help = found
                .help
                .as_deref()
                .unwrap_or_else(|| panic!("{pattern}: the export's error has no hint"));
            assert!(!help.trim().is_empty(), "{pattern}: empty hint");
        }
    }
}
