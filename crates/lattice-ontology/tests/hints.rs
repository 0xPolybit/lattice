//! The error-hint gate. The roadmap asks that at least 90% of the error cases in the test set carry a hint (docs/13).
//! This gate asks for all of them. The checker gives every error a hint, so a single error without one is the
//! regression that the gate exists to catch, and a floor of 90% would let a tenth of them through.
//!
//! The test set is every file under `tests/fixtures/bombs` and `tests/fixtures/errors`, and every file anywhere under
//! `tests/fixtures` whose name or resolved target ends in `.yaml` or `.yml`, in any letter case, that has an error in
//! the check or an export. Every file in the two corpus folders must be listed regardless of extension. Each case is
//! listed in `CASES` with three
//! things: the code that its errors must include, a fragment of the message or hint of the diagnostic that the case
//! exists to exercise, and the export format that runs after the check, if any. The fragment pins the branch: a case
//! that reaches the same code by another route fails. Three cases are built here rather than stored: text that is not
//! UTF-8, a NUL byte, and a file one byte over the size limit, which is too large to keep in the repository. Each file
//! is listed once in `CASES`. The total counts error diagnostics, so a file with several errors counts each of them. Warnings and hints are not error cases. A
//! hint must be a sentence of substance: it may not restate the message, and it may not be filler. The gate checks that,
//! and nothing more about the wording.
//!
//! As the command does, a design is exported only when its check has no errors, so a case with a format must have a
//! clean check. The cases must together produce every code from LAT-E001 to LAT-E020, and no case may produce any other
//! code.
//!
//! What the gate does not read. It reads the fixtures, not the source. An error site in the source that no case reaches
//! is not checked for a hint, and a code that no case produces is not seen. A new code therefore needs a case before the
//! gate sees it, and an unreached error site is left to review, apart from the branches that the unit tests in `src/` drive.
//! Reading the source for codes and hints, token by token, could not be made complete, so the gate does not do it.
//!
//! Some branches cannot be reached from a file. The parser never sends the event sequences that a few reader checks need,
//! and the regular-expression check refuses three kinds of pattern before the export sees them. Unit tests in
//! `src/yaml.rs` and `src/export/mod.rs` drive those branches directly and check that their diagnostics carry a hint.
//! This gate does not count those diagnostics.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use lattice_ontology::export::{self, Format};
use lattice_ontology::{load_bytes, yaml, Diagnostic, Severity};

/// Every file under these folders, at any depth, must be a case.
const CORPUS_FOLDERS: [&str; 2] = ["bombs", "errors"];

/// Each file, the code that its errors must include, a fragment of the message or hint of the diagnostic that the case
/// exists to exercise, and the export format that runs after the check, if any. The paths are relative to
/// `tests/fixtures`.
const CASES: &[(&str, &str, &str, Option<&str>)] = &[
    (
        "bombs/billion-laughs.yaml",
        "LAT-E012",
        "anchors (&name) are not allowed",
        None,
    ),
    (
        "bombs/deep-nesting.yaml",
        "LAT-E013",
        "nesting is deeper than 64 levels",
        None,
    ),
    (
        "bombs/duplicate-key.yaml",
        "LAT-E014",
        "duplicate key 'name'",
        None,
    ),
    (
        "bombs/explicit-tag.yaml",
        "LAT-E012",
        "tags (such as !!str) are not allowed",
        None,
    ),
    (
        "bombs/second-document.yaml",
        "LAT-E012",
        "more than one YAML document",
        None,
    ),
    (
        "shop-typo.yaml",
        "LAT-E002",
        "did you mean 'Customer'",
        None,
    ),
    ("bad-indent.yaml", "LAT-E010", "is not valid YAML", None),
    (
        "errors/E001-enum-named-builtin.yaml",
        "LAT-E001",
        "also the name of a built-in type",
        None,
    ),
    (
        "errors/E001-type-is-a-class.yaml",
        "LAT-E001",
        "is a class; link to a class",
        None,
    ),
    (
        "errors/E001-unknown-type.yaml",
        "LAT-E001",
        "use one of",
        None,
    ),
    (
        "errors/E001-unknown-type-suggestion.yaml",
        "LAT-E001",
        "did you mean 'string'",
        None,
    ),
    (
        "errors/E002-unknown-class.yaml",
        "LAT-E002",
        "did you mean 'Customer'",
        None,
    ),
    (
        "errors/E002-unknown-class-no-suggestion.yaml",
        "LAT-E002",
        "add a class with this name",
        None,
    ),
    (
        "errors/E003-duplicate-name.yaml",
        "LAT-E003",
        "is used twice",
        None,
    ),
    (
        "errors/E004-inheritance-cycle.yaml",
        "LAT-E004",
        "inheritance cycle",
        None,
    ),
    (
        "errors/E005-duplicate-enum-value.yaml",
        "LAT-E005",
        "is listed twice in enum",
        None,
    ),
    (
        "errors/E005-empty-enum.yaml",
        "LAT-E005",
        "has no values",
        None,
    ),
    (
        "errors/E006-bad-pattern.yaml",
        "LAT-E006",
        "is not a valid regular expression",
        None,
    ),
    (
        "errors/E007-min-above-max.yaml",
        "LAT-E007",
        "is greater than max",
        None,
    ),
    (
        "errors/E008-unique-and-many.yaml",
        "LAT-E008",
        "cannot be both unique and many",
        None,
    ),
    (
        "errors/E009-package-reference.yaml",
        "LAT-E009",
        "packages are not supported",
        None,
    ),
    (
        "errors/E009-unknown-import.yaml",
        "LAT-E009",
        "the import 'schema-core' cannot be checked",
        None,
    ),
    (
        "errors/E010-invalid-yaml.yaml",
        "LAT-E010",
        "is not valid YAML",
        None,
    ),
    (
        "errors/E010-tab-indent.yaml",
        "LAT-E010",
        "indent with spaces, not tabs",
        None,
    ),
    (
        "errors/E012-alias-no-anchor.yaml",
        "LAT-E012",
        "aliases (*name) are not allowed",
        None,
    ),
    (
        "errors/E012-list-key.yaml",
        "LAT-E012",
        "keys must be plain text",
        None,
    ),
    (
        "errors/E013-parser-nesting.yaml",
        "LAT-E013",
        "the parser stopped at a nesting depth beyond",
        None,
    ),
    (
        "errors/E015-attribute-without-type.yaml",
        "LAT-E015",
        "missing required key 'type'",
        None,
    ),
    (
        "errors/E015-empty-enum-item.yaml",
        "LAT-E015",
        "an item in 'values' has no value",
        None,
    ),
    (
        "errors/E015-empty-file.yaml",
        "LAT-E015",
        "the file is empty",
        None,
    ),
    (
        "errors/E015-enum-without-values.yaml",
        "LAT-E015",
        "missing required key 'values'",
        None,
    ),
    (
        "errors/E015-key-without-value.yaml",
        "LAT-E015",
        "'description' has no value",
        None,
    ),
    (
        "errors/E015-missing-classes.yaml",
        "LAT-E015",
        "missing required key 'classes'",
        None,
    ),
    (
        "errors/E015-missing-name.yaml",
        "LAT-E015",
        "missing required key 'name'",
        None,
    ),
    (
        "errors/E015-missing-version.yaml",
        "LAT-E015",
        "missing required key 'version'",
        None,
    ),
    (
        "errors/E015-no-classes.yaml",
        "LAT-E015",
        "lists no classes",
        None,
    ),
    (
        "errors/E015-relation-without-target.yaml",
        "LAT-E015",
        "missing required key 'to'",
        None,
    ),
    (
        "errors/E016-bound-not-a-number.yaml",
        "LAT-E016",
        "should be a number, but it is",
        None,
    ),
    (
        "errors/E016-exponent-too-large.yaml",
        "LAT-E016",
        "exponent is too large",
        None,
    ),
    (
        "errors/E016-list-for-text.yaml",
        "LAT-E016",
        "should be text, not a list",
        None,
    ),
    (
        "errors/E016-min-on-string.yaml",
        "LAT-E016",
        "min and max apply only to integer and decimal",
        None,
    ),
    (
        "errors/E016-nested-list-item.yaml",
        "LAT-E016",
        "the items in 'values' should be text",
        None,
    ),
    (
        "errors/E016-pattern-on-integer.yaml",
        "LAT-E016",
        "pattern applies only to string attributes",
        None,
    ),
    (
        "errors/E016-quoted-boolean.yaml",
        "LAT-E016",
        "should be true or false",
        None,
    ),
    (
        "errors/E016-section-not-a-mapping.yaml",
        "LAT-E016",
        "should be a mapping of keys",
        None,
    ),
    (
        "errors/E016-synonyms-mapping.yaml",
        "LAT-E016",
        "should be a list, not a mapping",
        None,
    ),
    (
        "errors/E017-unknown-key.yaml",
        "LAT-E017",
        "did you mean 'description'",
        None,
    ),
    (
        "errors/E017-unknown-key-no-suggestion.yaml",
        "LAT-E017",
        "the keys allowed here are",
        None,
    ),
    (
        "errors/E018-name-not-lowercase.yaml",
        "LAT-E018",
        "is not valid",
        None,
    ),
    (
        "errors/E018-version-not-semver.yaml",
        "LAT-E018",
        "is not a semantic version",
        None,
    ),
    (
        "errors/E019-reserved-attribute.yaml",
        "LAT-E019",
        "is reserved for the record format",
        None,
    ),
    (
        "errors/E019-reserved-inverse.yaml",
        "LAT-E019",
        "'op' is reserved",
        None,
    ),
    (
        "errors/E019-reserved-relation.yaml",
        "LAT-E019",
        "'source' is reserved",
        None,
    ),
    (
        "errors/E020-jsonschema-beyond-bmp.yaml",
        "LAT-E020",
        "beyond U+FFFF",
        Some("jsonschema"),
    ),
    (
        "errors/E020-jsonschema-bracket-first-in-class.yaml",
        "LAT-E020",
        "a ] at the start of a class",
        Some("jsonschema"),
    ),
    (
        "errors/E020-jsonschema-bracket-outside.yaml",
        "LAT-E020",
        "a ] outside a class",
        Some("jsonschema"),
    ),
    (
        "errors/E020-jsonschema-brace-outside.yaml",
        "LAT-E020",
        "that is not part of a quantifier",
        Some("jsonschema"),
    ),
    (
        "errors/E020-jsonschema-class-in-class.yaml",
        "LAT-E020",
        "a class inside a class",
        Some("jsonschema"),
    ),
    (
        "errors/E020-jsonschema-dot.yaml",
        "LAT-E020",
        "the dot (.)",
        Some("jsonschema"),
    ),
    (
        "errors/E020-jsonschema-group-flags.yaml",
        "LAT-E020",
        "without flags or a name",
        Some("jsonschema"),
    ),
    (
        "errors/E020-jsonschema-hex-braces.yaml",
        "LAT-E020",
        "\\x{...}",
        Some("jsonschema"),
    ),
    (
        "errors/E020-jsonschema-set-operation.yaml",
        "LAT-E020",
        "the set operation",
        Some("jsonschema"),
    ),
    (
        "errors/E020-jsonschema-posix-class.yaml",
        "LAT-E020",
        "the POSIX class",
        Some("jsonschema"),
    ),
    (
        "errors/E020-jsonschema-punctuation-escape.yaml",
        "LAT-E020",
        "uses \\%",
        Some("jsonschema"),
    ),
    (
        "errors/E020-jsonschema-pattern.yaml",
        "LAT-E020",
        "JSON Schema does not read the same way",
        Some("jsonschema"),
    ),
    (
        "errors/E020-jsonschema-quantifier-after-anchor.yaml",
        "LAT-E020",
        "after ^ or $",
        Some("jsonschema"),
    ),
    (
        "errors/E020-jsonschema-quantifier-after-quantifier.yaml",
        "LAT-E020",
        "after another quantifier",
        Some("jsonschema"),
    ),
    (
        "errors/E020-owl-enum-and-class.yaml",
        "LAT-E020",
        "and OWL needs one definition",
        Some("owl"),
    ),
    (
        "errors/E020-owl-namespace.yaml",
        "LAT-E020",
        "a namespace is an IRI",
        Some("owl"),
    ),
    (
        "errors/E020-owl-no-namespace.yaml",
        "LAT-E020",
        "a design needs a namespace",
        Some("owl"),
    ),
    (
        "errors/E020-owl-plain-name.yaml",
        "LAT-E020",
        "this export takes only letters",
        Some("owl"),
    ),
    (
        "errors/E020-python-attribute-keyword.yaml",
        "LAT-E020",
        "cannot be used in Python",
        Some("python"),
    ),
    (
        "errors/E020-python-dunder-class.yaml",
        "LAT-E020",
        "must not start with two underscores",
        Some("python"),
    ),
    (
        "errors/E020-python-enum-and-class.yaml",
        "LAT-E020",
        "Python needs one definition",
        Some("python"),
    ),
    (
        "errors/E020-python-enum-value.yaml",
        "LAT-E020",
        "cannot be a member name in Python",
        Some("python"),
    ),
    (
        "errors/E020-python-keyword.yaml",
        "LAT-E020",
        "must not be a keyword",
        Some("python"),
    ),
    (
        "errors/E020-shacl-caret-in-class.yaml",
        "LAT-E020",
        "an unescaped ^ inside a class",
        Some("shacl"),
    ),
    (
        "errors/E020-shacl-dash.yaml",
        "LAT-E020",
        "a dash that is not a range",
        Some("shacl"),
    ),
    (
        "errors/E020-shacl-form-feed.yaml",
        "LAT-E020",
        "as control escapes",
        Some("shacl"),
    ),
    (
        "errors/E020-shacl-hex-escape.yaml",
        "LAT-E020",
        "no hexadecimal escapes",
        Some("shacl"),
    ),
    (
        "errors/E020-shacl-letter-escape.yaml",
        "LAT-E020",
        "uses \\b",
        Some("shacl"),
    ),
    (
        "errors/E020-shacl-pattern.yaml",
        "LAT-E020",
        "SHACL does not read the same way",
        Some("shacl"),
    ),
    (
        "errors/E020-shacl-plain-group.yaml",
        "LAT-E020",
        "XPath has no flags",
        Some("shacl"),
    ),
    (
        "errors/E020-shacl-punctuation-escape.yaml",
        "LAT-E020",
        "uses \\/",
        Some("shacl"),
    ),
    (
        "errors/E020-shacl-quantifier-after-anchor.yaml",
        "LAT-E020",
        "repeating ^ or $ changes nothing",
        Some("shacl"),
    ),
    (
        "errors/E020-shacl-shape-clash.yaml",
        "LAT-E020",
        "the shape of 'Customer' would be named",
        Some("shacl"),
    ),
    (
        "errors/E020-typescript-enum-and-class.yaml",
        "LAT-E020",
        "TypeScript needs one type for each name",
        Some("typescript"),
    ),
    (
        "errors/E020-typescript-name.yaml",
        "LAT-E020",
        "cannot be used in TypeScript",
        Some("typescript"),
    ),
    (
        "errors/E020-typescript-reserved-class.yaml",
        "LAT-E020",
        "cannot be used in TypeScript",
        Some("typescript"),
    ),
];

/// The byte-level cases, each with the label that names it and the code that it must produce.
fn byte_cases() -> Vec<(&'static str, Vec<u8>, &'static str)> {
    vec![
        (
            "text that is not UTF-8",
            b"name: sh\xffop\nversion: 0.1.0\n".to_vec(),
            "LAT-E010",
        ),
        (
            "a NUL byte",
            b"name: shop\0\nversion: 0.1.0\n".to_vec(),
            "LAT-E010",
        ),
        (
            "one byte over the size limit",
            vec![b'#'; yaml::MAX_BYTES + 1],
            "LAT-E011",
        ),
    ]
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// The real location of a file, with aliases such as `./`, the case of the file name, and symbolic links resolved, so
/// that two names for one file compare equal. A hard link is a second name for one file that has its own location, so
/// it is caught by the identity check instead.
fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path)
        .unwrap_or_else(|error| panic!("cannot resolve {}: {error}", path.display()))
}

/// Every file under `root`, at any depth, with the name it has in the tree (relative to `root`, with `/` between the names)
/// and its real location. A folder is walked once, however many links lead to it, so a link back up the tree cannot make
/// the walk endless. The name in the tree is the one that `CASES` lists, so a link in a corpus folder needs a case of its own.
fn walk(root: &Path) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut walked = BTreeSet::new();
    let mut pending = vec![(String::new(), canonical(root))];
    while let Some((in_tree, folder)) = pending.pop() {
        if !walked.insert(folder.clone()) {
            continue;
        }
        for entry in std::fs::read_dir(&folder).expect("the folder is read") {
            let entry = entry.expect("the entry is read");
            let name = entry.file_name().to_string_lossy().into_owned();
            let name_in_tree = if in_tree.is_empty() {
                name
            } else {
                format!("{in_tree}/{name}")
            };
            let real = canonical(&entry.path());
            if real.is_dir() {
                pending.push((name_in_tree, real));
            } else {
                found.push((name_in_tree, real));
            }
        }
    }
    found
}

/// Whether a file name has a YAML extension, in any letter case.
fn is_yaml_name(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("yaml") || extension.eq_ignore_ascii_case("yml")
    })
}

/// The error diagnostics for one design, as the command reports them. The check's errors come first. The export is
/// tried only when the check has no errors, because the command refuses to export a design that has any.
fn errors_of(bytes: &[u8], format: Option<&str>) -> Vec<Diagnostic> {
    let (schema, report) = load_bytes(bytes);
    let found: Vec<Diagnostic> = report
        .diagnostics
        .into_iter()
        .filter(|d| d.severity() == Severity::Error)
        .collect();
    if !found.is_empty() {
        return found;
    }
    let (Some(name), Some(schema)) = (format, schema.as_ref()) else {
        return found;
    };
    let format =
        Format::from_name(name).unwrap_or_else(|| panic!("{name} is not an export format"));
    export::problems(schema, format)
        .into_iter()
        .filter(|d| d.severity() == Severity::Error)
        .collect()
}

/// The errors of a design, however it is read: the check's, and, when the check has none, those of every export format. A
/// design that passes the check can still fail an export, so each format is tried.
fn errors_in_every_format(bytes: &[u8]) -> Vec<Diagnostic> {
    let checked = errors_of(bytes, None);
    if !checked.is_empty() {
        return checked;
    }
    Format::ALL
        .into_iter()
        .flat_map(|format| errors_of(bytes, Some(format.name())))
        .collect()
}

/// Whether the diagnostic's message or hint contains the fragment. An empty fragment pins nothing, so it matches nothing.
fn mentions(found: &Diagnostic, fragment: &str) -> bool {
    !fragment.is_empty()
        && (found.message.contains(fragment)
            || found
                .help
                .as_deref()
                .is_some_and(|help| help.contains(fragment)))
}

fn describe(found: &[Diagnostic]) -> Vec<String> {
    found
        .iter()
        .map(|d| format!("{}: {} (help: {:?})", d.code, d.message, d.help))
        .collect()
}

/// Identifies a file on disk, so that two names for one file, such as a hard link, compare equal. A hard link has its own
/// location, so the canonical path cannot tell it apart from another file. `None` means the platform does not say.
#[cfg(unix)]
fn identity(path: &Path) -> Option<(u64, u128)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.dev(), u128::from(meta.ino())))
}

/// On Windows, the volume and the 128-bit file identifier, read from an open handle. The 64-bit file index is not unique
/// on every file system, so the identifier comes from `FileIdInfo` instead.
#[cfg(windows)]
fn identity(path: &Path) -> Option<(u64, u128)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileIdInfo, GetFileInformationByHandleEx, FILE_ID_INFO,
    };
    let handle = std::fs::File::open(path).ok()?;
    // SAFETY: the structure holds only plain integers, so all-zero is a valid value for it.
    let mut info: FILE_ID_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: the handle belongs to an open file. `info` is a valid FILE_ID_INFO, and the size passed is its size.
    let found = unsafe {
        GetFileInformationByHandleEx(
            handle.as_raw_handle() as _,
            FileIdInfo,
            (&mut info as *mut FILE_ID_INFO).cast(),
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        )
    };
    (found != 0).then(|| {
        (
            info.VolumeSerialNumber,
            u128::from_le_bytes(info.FileId.Identifier),
        )
    })
}

#[cfg(not(any(unix, windows)))]
fn identity(_path: &Path) -> Option<(u64, u128)> {
    None
}

#[test]
fn every_case_is_listed_once_and_produces_the_error_it_is_listed_for() {
    let mut seen = BTreeSet::new();
    let mut listed_names: BTreeSet<String> = BTreeSet::new();
    let mut by_identity: BTreeMap<(u64, u128), String> = BTreeMap::new();
    for (path, _, fragment, _) in CASES {
        assert!(
            !fragment.trim().is_empty(),
            "{path} has an empty fragment, which pins nothing"
        );
        assert!(
            listed_names.insert(path.to_string()),
            "{path} is listed twice in CASES"
        );
        assert!(
            seen.insert(canonical(&fixtures().join(path))),
            "{path} is listed twice in CASES"
        );
        if let Some(id) = identity(&fixtures().join(path)) {
            if let Some(other) = by_identity.insert(id, path.to_string()) {
                panic!(
                    "{path} is the same file as {other}, a hard link, so one file is counted twice"
                );
            }
        }
    }
    for (name, real) in walk(&fixtures()) {
        let in_corpus = CORPUS_FOLDERS
            .iter()
            .any(|folder| name.starts_with(&format!("{folder}/")));
        if in_corpus {
            assert!(
                listed_names.contains(&name),
                "{name} is in the corpus but not in CASES"
            );
        } else if is_yaml_name(&name) || is_yaml_name(&real.to_string_lossy()) {
            let found = errors_in_every_format(&std::fs::read(&real).expect("the fixture is read"));
            assert!(
                listed_names.contains(&name) || found.is_empty(),
                "{name} has errors but is not in CASES: {:?}",
                describe(&found)
            );
        }
    }
    for (path, code, fragment, format) in CASES {
        if let Some(name) = format {
            assert!(
                Format::from_name(name).is_some(),
                "{path}: {name} is not an export format"
            );
        }
        let bytes = std::fs::read(fixtures().join(path)).expect("the case is read");
        let found = errors_of(&bytes, *format);
        assert!(
            found
                .iter()
                .any(|d| d.code == *code && mentions(d, fragment)),
            "{path}: expected {code} mentioning {fragment:?}, found {:?}",
            describe(&found)
        );
        if format.is_some() {
            let (_, report) = load_bytes(&bytes);
            assert!(
                report
                    .diagnostics
                    .iter()
                    .all(|d| d.severity() != Severity::Error),
                "{path} has check errors, so its export would not run"
            );
        }
    }
    for (label, bytes, code) in byte_cases() {
        let found = errors_of(&bytes, None);
        assert!(
            found.iter().any(|d| d.code == code),
            "{label}: expected {code}, found {:?}",
            describe(&found)
        );
    }
}

#[test]
fn every_error_case_carries_a_hint_and_the_codes_are_exactly_e001_to_e020() {
    let mut total = 0;
    let mut without_hint = Vec::new();
    let mut produced = BTreeSet::new();
    let mut tally = |label: &str, found: Vec<Diagnostic>| {
        for d in found {
            total += 1;
            produced.insert(d.code);
            let hinted = d
                .help
                .as_deref()
                .is_some_and(|help| lattice_ontology::diagnostic::says_something(help, &d.message));
            if !hinted {
                without_hint.push(format!("{label}: {}", d.code));
            }
        }
    };
    // Every format is tried for each case, so an error in a format that the case does not name is counted too.
    for (path, _, _, _) in CASES {
        let bytes = std::fs::read(fixtures().join(path)).expect("the case is read");
        tally(path, errors_in_every_format(&bytes));
    }
    for (label, bytes, _) in byte_cases() {
        tally(label, errors_of(&bytes, None));
    }
    assert!(total > 0, "the corpus produced no errors");
    // Shown with `cargo test -- --nocapture`; a passing run prints nothing otherwise.
    eprintln!(
        "hint coverage: {} of {total} error diagnostics carry a hint",
        total - without_hint.len()
    );
    assert!(
        without_hint.is_empty(),
        "{} error diagnostics carry no hint that says something: {without_hint:?}",
        without_hint.len()
    );
    let expected: BTreeSet<String> = (1..=20).map(|n| format!("LAT-E{n:03}")).collect();
    let produced: BTreeSet<String> = produced.into_iter().map(str::to_string).collect();
    let missing: Vec<&String> = expected.difference(&produced).collect();
    let unexpected: Vec<&String> = produced.difference(&expected).collect();
    assert!(missing.is_empty(), "no case produces {missing:?}");
    assert!(
        unexpected.is_empty(),
        "cases produce {unexpected:?}, which is not in LAT-E001 to LAT-E020; list it in the corpus"
    );
}
