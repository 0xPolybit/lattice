//! Tests for `lattice fmt`: the layout it writes, and what it refuses.

use std::path::Path;

use lattice_ontology::canon::{first_comment_line, format_text, FormatError};

fn read_fixture(name: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(root.join("tests/fixtures").join(name))
        .unwrap_or_else(|e| panic!("cannot read the fixture {name}: {e}"))
}

/// Formatting a layout again must change nothing.
fn assert_stable(layout: &str) {
    assert_eq!(
        format_text(layout).expect("the layout formats again"),
        layout
    );
}

#[test]
fn the_shop_without_comments_is_written_as_the_golden_file() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let golden =
        std::fs::read_to_string(root.join("tests/golden/shop-fmt.yaml")).expect("the golden file");
    let layout = format_text(&read_fixture("shop-no-comments.yaml")).expect("the shop formats");
    assert_eq!(layout, golden);
}

#[test]
fn formatting_twice_changes_nothing() {
    let once = format_text(&read_fixture("shop-no-comments.yaml")).expect("it formats");
    assert_stable(&once);
}

#[test]
fn keys_are_reordered_and_values_are_quoted_only_when_needed() {
    let text = "name: \"2026\"\nversion: 0.1.0\nclasses:\n  Thing:\n    description: \"\"\n    attributes:\n      level: {type: integer, required: false, min: -5, max: +3}\n";
    let layout = format_text(text).expect("it formats");
    assert_eq!(
        layout,
        "name: \"2026\"\nversion: 0.1.0\n\nclasses:\n  Thing:\n    description: \"\"\n    attributes:\n      level:\n        type: integer\n        required: false\n        min: -5\n        max: +3\n"
    );
}

#[test]
fn a_file_with_a_comment_is_refused_and_the_line_is_given() {
    let text = "name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    description: A buyer.  # who buys\n";
    match format_text(text) {
        Err(FormatError::Comment { line }) => assert_eq!(line, 5),
        other => panic!("expected a refusal for the comment, got {other:?}"),
    }
}

#[test]
fn a_comment_after_a_byte_order_mark_is_refused() {
    let text = "\u{feff}# header\nname: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    description: A buyer\n";
    match format_text(text) {
        Err(FormatError::Comment { line }) => assert_eq!(line, 1),
        other => panic!("expected a refusal for the comment, got {other:?}"),
    }
}

#[test]
fn a_byte_order_mark_without_a_comment_is_not_written() {
    let text =
        "\u{feff}name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    description: A buyer.\n";
    let layout = format_text(text).expect("it formats");
    assert_eq!(
        layout,
        "name: shop\nversion: 0.1.0\n\nclasses:\n  Customer:\n    description: A buyer.\n"
    );
}

#[test]
fn an_escaped_space_before_a_hash_is_written_so_the_result_is_stable() {
    let text =
        "name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    description: \"a\\x20# b\"\n";
    let once = format_text(text).expect("it formats");
    assert!(once.contains("\\x23"), "{once}");
    assert_eq!(first_comment_line(&once), None);
    assert_stable(&once);
}

#[test]
fn text_that_yaml_would_read_as_something_else_stays_quoted() {
    let text = "name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    description: \"null\"\n    synonyms: [\"yes\", \"2026\", \"~\", \"0x1F\", \"-5\"]\n";
    let layout = format_text(text).expect("it formats");
    assert!(layout.contains("    description: \"null\"\n"), "{layout}");
    assert!(
        layout.contains("    synonyms: [\"yes\", \"2026\", \"~\", \"0x1F\", \"-5\"]\n"),
        "{layout}"
    );
    assert_stable(&layout);
}

#[test]
fn a_class_with_nothing_in_it_is_written_as_an_empty_mapping() {
    let text = "name: shop\nversion: 0.1.0\nclasses:\n  Customer: {}\n";
    let layout = format_text(text).expect("it formats");
    assert_eq!(
        layout,
        "name: shop\nversion: 0.1.0\n\nclasses:\n  Customer: {}\n"
    );
    assert_stable(&layout);
}

#[test]
fn a_long_list_is_written_one_item_per_line() {
    let values: Vec<String> = (1..=30).map(|n| format!("value{n}")).collect();
    let text = format!(
        "name: shop\nversion: 0.1.0\nenums:\n  Long:\n    values: [{}]\nclasses:\n  Thing:\n    description: A thing.\n",
        values.join(", ")
    );
    let layout = format_text(&text).expect("it formats");
    assert!(layout.contains("    values:\n      - value1\n"), "{layout}");
    assert!(layout.contains("      - value30\n"), "{layout}");
    assert_stable(&layout);
}

#[test]
fn windows_line_endings_are_read_and_written_as_plain_newlines() {
    let text =
        "name: shop\r\nversion: 0.1.0\r\nclasses:\r\n  Customer:\r\n    description: A buyer.\r\n";
    let layout = format_text(text).expect("it formats");
    assert_eq!(
        layout,
        "name: shop\nversion: 0.1.0\n\nclasses:\n  Customer:\n    description: A buyer.\n"
    );
}

#[test]
fn a_block_scalar_is_written_as_one_quoted_line_with_the_same_text() {
    let text = "name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    description: |\n      A buyer.\n      Also a seller.\n";
    let layout = format_text(text).expect("it formats");
    assert!(
        layout.contains("    description: \"A buyer.\\nAlso a seller.\\n\"\n"),
        "{layout}"
    );
    assert_stable(&layout);
}

#[test]
fn names_with_spaces_and_accents_survive_the_layout() {
    let text =
        "name: shop\nversion: 0.1.0\nclasses:\n  Café Order:\n    description: \"Café — order\"\n";
    let layout = format_text(text).expect("it formats");
    assert!(layout.contains("  \"Café Order\":\n"), "{layout}");
    assert!(
        layout.contains("    description: \"Café — order\"\n"),
        "{layout}"
    );
    assert_stable(&layout);
}

#[test]
fn a_hash_after_a_byte_order_mark_inside_quotes_is_written_as_an_escape() {
    let text =
        "name: shop\nversion: 0.1.0\nclasses:\n  Customer:\n    description: \"\u{feff}\\x23b\"\n";
    let layout = format_text(text).expect("it formats");
    assert!(layout.contains("\\x23"), "{layout}");
    assert_eq!(first_comment_line(&layout), None);
    assert_stable(&layout);
}

#[test]
fn a_file_with_errors_is_refused_with_its_report() {
    let text = "name: shop\nversion: 0.1.0\nclasses:\n  Order:\n    relations:\n      customer: {to: Custmer}\n";
    match format_text(text) {
        Err(FormatError::Invalid(report)) => assert!(report.has_errors()),
        other => panic!("expected the errors, got {other:?}"),
    }
}
