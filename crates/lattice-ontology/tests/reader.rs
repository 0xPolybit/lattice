//! Tests for the reader's policy (ADR-011). These run on the reader itself.

use std::path::Path;
use std::time::{Duration, Instant};

use lattice_ontology::yaml::{self, Entry, Node, Value};
use lattice_ontology::{check_bytes, check_text, Pos};

fn repo_file(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// The 1-based line and column of the first `needle`, counted in characters.
fn pos_of(text: &str, needle: &str) -> (usize, usize) {
    let index = text
        .find(needle)
        .unwrap_or_else(|| panic!("'{needle}' is not in the text"));
    let before = &text[..index];
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    (line, before[line_start..].chars().count() + 1)
}

/// `n` lists nested in one another, written in flow style: `[[[]]]`.
fn nested_flow(n: usize) -> String {
    format!("{}{}", "[".repeat(n), "]".repeat(n))
}

/// `n` lists nested in one another, written as block lists on one line: `- - - x`.
fn nested_dashes(n: usize) -> String {
    format!("{}x\n", "- ".repeat(n))
}

/// `depth` mappings nested by indentation, the innermost holding `leaf: 1`.
fn nested_indent(depth: usize) -> String {
    let mut text = String::new();
    for k in 0..depth - 1 {
        text.push_str(&format!("{}k{k}:\n", " ".repeat(2 * k)));
    }
    text.push_str(&format!("{}leaf: 1\n", " ".repeat(2 * (depth - 1))));
    text
}

/// Six levels, each with nine aliases of the level below. Fully expanded, that is 9^6 leaves.
fn bomb(levels: usize) -> String {
    let mut text = String::from("a0: &n0 [x, x, x, x, x, x, x, x, x]\n");
    for k in 1..levels {
        let refs: Vec<String> = (0..9).map(|_| format!("*n{}", k - 1)).collect();
        text.push_str(&format!("a{k}: &n{k} [{}]\n", refs.join(", ")));
    }
    text
}

fn entries(node: &Node) -> &[Entry] {
    match &node.value {
        Value::Map(entries) => entries.as_slice(),
        other => panic!("expected a mapping, found {other:?}"),
    }
}

fn find<'a>(entries: &'a [Entry], key: &str) -> &'a Entry {
    entries
        .iter()
        .find(|e| e.key == key)
        .unwrap_or_else(|| panic!("no key '{key}'"))
}

#[test]
fn nesting_of_64_levels_is_accepted_in_every_form() {
    assert!(yaml::read(&nested_flow(64)).is_ok());
    assert!(yaml::read(&nested_dashes(64)).is_ok());
    assert!(yaml::read(&nested_indent(64)).is_ok());
}

#[test]
fn nesting_of_65_levels_is_rejected_where_the_65th_level_starts() {
    let flow = yaml::read(&nested_flow(65)).unwrap_err();
    assert_eq!(
        (flow.code, flow.pos),
        ("LAT-E013", Pos { line: 1, col: 65 })
    );
    let dashes = yaml::read(&nested_dashes(65)).unwrap_err();
    assert_eq!((dashes.code, dashes.pos.line), ("LAT-E013", 1));
    let indent = yaml::read(&nested_indent(65)).unwrap_err();
    assert_eq!((indent.code, indent.pos.line), ("LAT-E013", 65));
}

#[test]
fn very_deep_input_is_rejected_quickly_and_without_a_crash() {
    let started = Instant::now();
    assert_eq!(
        yaml::read(&nested_flow(100_000)).unwrap_err().code,
        "LAT-E013"
    );
    assert_eq!(
        yaml::read(&nested_dashes(100_000)).unwrap_err().code,
        "LAT-E013"
    );
    assert_eq!(
        yaml::read(&nested_indent(200)).unwrap_err().code,
        "LAT-E013"
    );
    // 2,000 levels of indentation are about 4 MB of spaces, so the size limit applies first.
    assert_eq!(
        yaml::read(&nested_indent(2_000)).unwrap_err().code,
        "LAT-E011"
    );
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[test]
fn an_anchor_is_rejected_even_without_an_alias() {
    let error = yaml::read("a: &x 1\n").unwrap_err();
    assert_eq!(error.code, "LAT-E012");
    assert!(error.message.contains("anchors"), "{}", error.message);
}

#[test]
fn an_anchored_mapping_is_refused_at_its_anchor() {
    // A mapping carries an anchor too, at the root and below a key.
    let root = yaml::read("&m\nname: shop\n").unwrap_err();
    assert_eq!((root.code, root.pos), ("LAT-E012", Pos { line: 1, col: 1 }));
    assert!(root.message.contains("anchors"), "{}", root.message);
    let nested = yaml::read("a: &m\n  b: 1\n").unwrap_err();
    assert_eq!(
        (nested.code, nested.pos),
        ("LAT-E012", Pos { line: 1, col: 4 })
    );
    assert!(nested.message.contains("anchors"), "{}", nested.message);
}

#[test]
fn an_alias_with_no_anchor_is_refused_as_an_alias() {
    // The parser reports an alias whose anchor it has not seen. The finding says what the file may not contain.
    let error = yaml::read("a: *x\n").unwrap_err();
    assert_eq!(
        (error.code, error.pos),
        ("LAT-E012", Pos { line: 1, col: 4 })
    );
    assert!(error.message.contains("aliases"), "{}", error.message);
}

#[test]
fn a_billion_laughs_bomb_is_refused_at_its_first_anchor() {
    // The first anchor is refused on sight, so no alias is read and nothing expands. The position shows that the
    // reader stopped at the anchor. The time bound is only a sanity check.
    let started = Instant::now();
    let error = yaml::read(&bomb(6)).unwrap_err();
    assert_eq!(
        (error.code, error.pos),
        ("LAT-E012", Pos { line: 1, col: 5 })
    );
    assert!(error.message.contains("anchors"), "{}", error.message);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_list_or_a_mapping_as_a_key_is_refused_at_its_bracket() {
    for text in ["{[a]: 1}\n", "{{a: 1}: 2}\n"] {
        let error = yaml::read(text).unwrap_err();
        assert_eq!(
            (error.code, error.pos),
            ("LAT-E012", Pos { line: 1, col: 2 }),
            "{text}"
        );
        assert!(
            error.message.contains("keys must be plain text"),
            "{}",
            error.message
        );
    }
}

#[test]
fn a_repeated_key_is_rejected_at_its_second_position() {
    let error = yaml::read("name: shop\nname: other\n").unwrap_err();
    assert_eq!(
        (error.code, error.pos),
        ("LAT-E014", Pos { line: 2, col: 1 })
    );
}

#[test]
fn a_nul_byte_is_an_error_and_not_a_silent_truncation() {
    let report = check_text("name: shop\n\0version: 0.1.0\nclasses: {}\n");
    assert_eq!(report.diagnostics.len(), 1, "{:#?}", report.diagnostics);
    let d = &report.diagnostics[0];
    assert_eq!((d.code, d.pos), ("LAT-E010", Pos { line: 2, col: 1 }));
}

#[test]
fn a_second_document_is_rejected() {
    let error = yaml::read("a: 1\n---\nb: 2\n").unwrap_err();
    assert_eq!((error.code, error.pos.line), ("LAT-E012", 2));
}

#[test]
fn broken_indentation_is_reported_on_the_line_that_is_wrong() {
    let text = repo_file("tests/fixtures/bad-indent.yaml");
    let error = yaml::read(&text).unwrap_err();
    assert_eq!(error.code, "LAT-E010");
    assert_eq!(error.pos.line, pos_of(&text, "email:").0);
}

#[test]
fn tabs_used_for_indentation_are_rejected() {
    let error = yaml::read("classes:\n\tCustomer:\n\t\tattributes: {}\n").unwrap_err();
    assert_eq!(error.code, "LAT-E010");
}

#[test]
fn a_file_over_one_megabyte_is_rejected_before_it_is_parsed() {
    let text = "#\n".repeat(600_000);
    assert_eq!(yaml::read(&text).unwrap_err().code, "LAT-E011");
}

#[test]
fn text_that_is_not_utf8_is_reported_with_its_position() {
    let report = check_bytes(b"a: \xff\n");
    assert_eq!(report.diagnostics.len(), 1);
    let d = &report.diagnostics[0];
    assert_eq!((d.code, d.pos), ("LAT-E010", Pos { line: 1, col: 4 }));
}

#[test]
fn positions_count_characters_not_bytes() {
    let flow = "k: {a: \"é\", bb: 1}\n";
    let root = yaml::read(flow).unwrap().expect("a document");
    let k = find(entries(&root), "k");
    let bb = find(entries(&k.value), "bb");
    assert_eq!((bb.key_pos.line, bb.key_pos.col), pos_of(flow, "bb:"));

    let block = "a: |\n  héllo\nb: 1\n";
    let root = yaml::read(block).unwrap().expect("a document");
    let b = find(entries(&root), "b");
    assert_eq!((b.key_pos.line, b.key_pos.col), pos_of(block, "b: 1"));
}

#[test]
fn explicit_tags_are_rejected_on_every_kind_of_node() {
    assert_eq!(yaml::read("a: !!str true\n").unwrap_err().code, "LAT-E012");
    assert_eq!(yaml::read("a: !!seq [1]\n").unwrap_err().code, "LAT-E012");
    assert_eq!(yaml::read("!!map\na: 1\n").unwrap_err().code, "LAT-E012");
}

#[test]
fn a_carriage_return_alone_is_a_line_break_for_positions() {
    // The NUL byte is on line 3, after a lone CR and then a CRLF pair.
    let nul = check_bytes(b"name: shop\rversion: 0.1.0\r\0");
    let d = &nul.diagnostics[0];
    assert_eq!((d.code, d.pos), ("LAT-E010", Pos { line: 3, col: 1 }));
    // A CRLF pair counts as one line break, so the bad byte is on line 3 here too.
    let bad = check_bytes(b"name: shop\r\nversion: 0.1.0\r\n\xff");
    let d = &bad.diagnostics[0];
    assert_eq!((d.code, d.pos), ("LAT-E010", Pos { line: 3, col: 1 }));
}

#[test]
fn parser_positions_are_right_when_lines_end_with_a_carriage_return() {
    let text =
        "name: shop\rversion: 0.1.0\rclasses:\r  Customer: {description: A buyer., is_a: Nope}\r";
    let report = check_text(text);
    assert_eq!(report.diagnostics.len(), 1, "{:#?}", report.diagnostics);
    let d = &report.diagnostics[0];
    assert_eq!((d.code, d.pos.line, d.pos.col), ("LAT-E002", 4, 43));
}
