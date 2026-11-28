//! Throwaway spike for ADR-011 (YAML parser choice). Not part of the product.
//!
//! `cargo run --release` runs every check. Each check runs in its own child
//! process, so a stack overflow or a hang in one check is recorded as CRASH or
//! TIMEOUT instead of stopping the run. README.md explains what each check means
//! and the rule that decides the outcome.

use std::env;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Nesting limit that the schema reader will enforce (the policy under test).
const MAX_DEPTH: usize = 64;
const BOM: char = '\u{feff}';
const CHILD_TIMEOUT: Duration = Duration::from_secs(120);

const CHECKS: &[&str] = &[
    "E1-shop-facts",
    "E2-crlf-same",
    "E3-position-typo",
    "E3b-key-positions",
    "E4-syntax-error-line",
    "E5-duplicate-key",
    "E6-depth-limit",
    "E6b-block-sequence-depth",
    "E6c-block-mapping-depth",
    "E7-anchor-alias-rejected",
    "E8-bom-policy",
    "E10-multibyte-positions",
    "E11-nul-byte-not-truncated",
    "E9-events-depth-100000-nolimit",
    "L1-loader-duplicates",
    "L2-loader-alias-bomb",
    "L3-loader-depth-1000",
    "L3-loader-depth-10000",
    "L3-loader-depth-100000",
    "L4-loader-typing",
    "L5-loader-tab-indent",
    "L6-loader-block-nesting-1000",
    "L6-loader-block-nesting-10000",
];

fn is_required(check: &str) -> bool {
    check.starts_with('E') && !check.starts_with("E9")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Candidate {
    Saphyr,
    YamlRust2,
}

impl Candidate {
    const ALL: [Candidate; 2] = [Candidate::Saphyr, Candidate::YamlRust2];

    fn name(self) -> &'static str {
        match self {
            Candidate::Saphyr => "saphyr",
            Candidate::YamlRust2 => "yaml-rust2",
        }
    }

    fn from_name(name: &str) -> Option<Candidate> {
        Candidate::ALL.into_iter().find(|c| c.name() == name)
    }
}

/// Our parser-independent view of one event. Lines are 1-based. Columns are
/// 1-based and count characters, whatever convention the library uses.
#[derive(Debug)]
enum Ev {
    Scalar { value: String, plain: bool, anchor: usize, line: usize, col: usize },
    SeqStart { anchor: usize, line: usize, col: usize },
    SeqEnd,
    MapStart { anchor: usize, line: usize, col: usize },
    MapEnd,
    Alias { line: usize, col: usize },
    DocStart,
    Other,
    End,
}

#[derive(Debug)]
struct Fail {
    line: usize,
    col: usize,
    msg: String,
}

impl Fail {
    fn at(line: usize, col: usize, msg: &str) -> Fail {
        Fail { line, col, msg: msg.to_string() }
    }
}

/// Feeds events to `f` until `f` returns false, the stream ends, or an error occurs.
/// Each library's own event type is converted to `Ev` here, and nowhere else.
fn walk(c: Candidate, text: &str, f: &mut dyn FnMut(Result<Ev, Fail>) -> bool) {
    match c {
        Candidate::Saphyr => {
            use saphyr_parser::{Event as E, Parser, ScalarStyle as Style};
            let mut parser = Parser::new_from_str(text);
            while let Some(item) = parser.next_event() {
                match item {
                    Err(e) => {
                        // saphyr reports columns 0-based, so add one.
                        f(Err(Fail::at(e.marker().line(), e.marker().col() + 1, e.info())));
                        return;
                    }
                    Ok((ev, span)) => {
                        let line = span.start.line();
                        let col = span.start.col() + 1;
                        let mapped = match ev {
                            E::Scalar(value, style, anchor, _) => Ev::Scalar {
                                value: value.into_owned(),
                                plain: matches!(style, Style::Plain),
                                anchor,
                                line,
                                col,
                            },
                            E::SequenceStart(anchor, _) => Ev::SeqStart { anchor, line, col },
                            E::SequenceEnd => Ev::SeqEnd,
                            E::MappingStart(anchor, _) => Ev::MapStart { anchor, line, col },
                            E::MappingEnd => Ev::MapEnd,
                            E::Alias(_) => Ev::Alias { line, col },
                            E::DocumentStart(_) => Ev::DocStart,
                            E::StreamEnd => Ev::End,
                            _ => Ev::Other,
                        };
                        let end = matches!(mapped, Ev::End);
                        if !f(Ok(mapped)) || end {
                            return;
                        }
                    }
                }
            }
        }
        Candidate::YamlRust2 => {
            use yaml_rust2::parser::{Event as E, Parser};
            use yaml_rust2::scanner::TScalarStyle as Style;
            let mut parser = Parser::new_from_str(text);
            loop {
                let (ev, marker) = match parser.next_token() {
                    Ok(pair) => pair,
                    Err(e) => {
                        // yaml-rust2 stores columns from 0 (scanner.rs:429 and :479), so add one.
                        f(Err(Fail::at(e.marker().line(), e.marker().col() + 1, e.info())));
                        return;
                    }
                };
                let line = marker.line();
                let col = marker.col() + 1;
                let mapped = match ev {
                    E::Scalar(value, style, anchor, _) => Ev::Scalar {
                        value,
                        plain: matches!(style, Style::Plain),
                        anchor,
                        line,
                        col,
                    },
                    E::SequenceStart(anchor, _) => Ev::SeqStart { anchor, line, col },
                    E::SequenceEnd => Ev::SeqEnd,
                    E::MappingStart(anchor, _) => Ev::MapStart { anchor, line, col },
                    E::MappingEnd => Ev::MapEnd,
                    E::Alias(_) => Ev::Alias { line, col },
                    E::DocumentStart => Ev::DocStart,
                    E::StreamEnd => Ev::End,
                    _ => Ev::Other,
                };
                let end = matches!(mapped, Ev::End);
                if !f(Ok(mapped)) || end {
                    return;
                }
            }
        }
    }
}

// ---------- our tree, built from events by the reader's own code ----------

#[derive(Debug, Clone)]
enum Val {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Seq(Vec<Node>),
    Map(Vec<Entry>),
}

#[derive(Debug, Clone)]
struct Node {
    val: Val,
    line: usize,
    col: usize,
}

#[derive(Debug, Clone)]
struct Entry {
    key: String,
    kline: usize,
    kcol: usize,
    value: Node,
}

enum Frame {
    Seq { items: Vec<Node>, line: usize, col: usize },
    Map { entries: Vec<Entry>, key: Option<(String, usize, usize)>, line: usize, col: usize },
}

/// Plain (unquoted) scalars are typed with YAML 1.2 core rules, but only the
/// subset the schema language needs. Everything else is text.
fn type_plain(s: &str) -> Val {
    match s {
        "true" => Val::Bool(true),
        "false" => Val::Bool(false),
        "" | "~" | "null" => Val::Null,
        _ => match s.parse::<i64>() {
            Ok(i) => Val::Int(i),
            Err(_) => Val::Str(s.to_string()),
        },
    }
}

/// Builds the tree and enforces the reader's policy: no anchors, no aliases,
/// text keys only, no duplicate keys, nesting of at most MAX_DEPTH, one document.
fn build(c: Candidate, text: &str) -> Result<Node, Fail> {
    let mut stack: Vec<Frame> = Vec::new();
    let mut root: Option<Node> = None;
    let mut docs = 0usize;
    let mut result: Result<(), Fail> = Ok(());
    walk(c, text, &mut |item| {
        let step = match item {
            Err(f) => Err(f),
            Ok(ev) => handle(ev, &mut stack, &mut root, &mut docs),
        };
        match step {
            Ok(()) => true,
            Err(f) => {
                result = Err(f);
                false
            }
        }
    });
    result?;
    if !stack.is_empty() {
        return Err(Fail::at(1, 1, "internal error: collection not closed"));
    }
    root.ok_or_else(|| Fail::at(1, 1, "no value in the document"))
}

fn handle(ev: Ev, stack: &mut Vec<Frame>, root: &mut Option<Node>, docs: &mut usize) -> Result<(), Fail> {
    match ev {
        Ev::DocStart => {
            *docs += 1;
            if *docs > 1 {
                return Err(Fail::at(1, 1, "more than one document in one file"));
            }
            Ok(())
        }
        Ev::Scalar { value, plain, anchor, line, col } => {
            if anchor != 0 {
                return Err(Fail::at(line, col, "anchors are not allowed in ontology files"));
            }
            if let Some(Frame::Map { key, .. }) = stack.last_mut() {
                if key.is_none() {
                    // Keys are always kept as the raw text, so "1" and "true" stay names.
                    *key = Some((value, line, col));
                    return Ok(());
                }
            }
            let val = if plain { type_plain(&value) } else { Val::Str(value) };
            attach(Node { val, line, col }, stack, root)
        }
        Ev::SeqStart { anchor, line, col } => {
            if anchor != 0 {
                return Err(Fail::at(line, col, "anchors are not allowed in ontology files"));
            }
            reject_complex_key(stack, line, col)?;
            if stack.len() + 1 > MAX_DEPTH {
                return Err(Fail::at(line, col, &format!("nesting is deeper than {MAX_DEPTH} levels")));
            }
            stack.push(Frame::Seq { items: Vec::new(), line, col });
            Ok(())
        }
        Ev::MapStart { anchor, line, col } => {
            if anchor != 0 {
                return Err(Fail::at(line, col, "anchors are not allowed in ontology files"));
            }
            reject_complex_key(stack, line, col)?;
            if stack.len() + 1 > MAX_DEPTH {
                return Err(Fail::at(line, col, &format!("nesting is deeper than {MAX_DEPTH} levels")));
            }
            stack.push(Frame::Map { entries: Vec::new(), key: None, line, col });
            Ok(())
        }
        Ev::SeqEnd => match stack.pop() {
            Some(Frame::Seq { items, line, col }) => attach(Node { val: Val::Seq(items), line, col }, stack, root),
            _ => Err(Fail::at(1, 1, "internal error: unbalanced sequence end")),
        },
        Ev::MapEnd => match stack.pop() {
            Some(Frame::Map { entries, key, line, col }) => {
                if let Some((_, kl, kc)) = key {
                    return Err(Fail::at(kl, kc, "this key has no value"));
                }
                attach(Node { val: Val::Map(entries), line, col }, stack, root)
            }
            _ => Err(Fail::at(1, 1, "internal error: unbalanced mapping end")),
        },
        Ev::Alias { line, col } => Err(Fail::at(line, col, "aliases are not allowed in ontology files")),
        Ev::Other | Ev::End => Ok(()),
    }
}

fn reject_complex_key(stack: &[Frame], line: usize, col: usize) -> Result<(), Fail> {
    if let Some(Frame::Map { key: None, .. }) = stack.last() {
        return Err(Fail::at(line, col, "keys must be plain text; complex keys are not allowed"));
    }
    Ok(())
}

fn attach(node: Node, stack: &mut Vec<Frame>, root: &mut Option<Node>) -> Result<(), Fail> {
    match stack.last_mut() {
        None => {
            if root.is_some() {
                return Err(Fail::at(node.line, node.col, "more than one top-level value"));
            }
            *root = Some(node);
            Ok(())
        }
        Some(Frame::Seq { items, .. }) => {
            items.push(node);
            Ok(())
        }
        Some(Frame::Map { entries, key, .. }) => {
            let Some((k, kl, kc)) = key.take() else {
                return Err(Fail::at(node.line, node.col, "a value has no key"));
            };
            if entries.iter().any(|e| e.key == k) {
                return Err(Fail::at(kl, kc, &format!("duplicate key '{k}' in this mapping")));
            }
            entries.push(Entry { key: k, kline: kl, kcol: kc, value: node });
            Ok(())
        }
    }
}

/// Position of the first occurrence of `needle`: 1-based line, 1-based character column.
fn pos_of(text: &str, needle: &str) -> (usize, usize) {
    let idx = text.find(needle).unwrap_or_else(|| panic!("needle not found: {needle}"));
    let before = &text[..idx];
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let col = before[line_start..].chars().count() + 1;
    (line, col)
}

fn flatten(n: &Node, path: &str, out: &mut Vec<String>) {
    out.push(format!("{path} @{}:{}", n.line, n.col));
    match &n.val {
        Val::Seq(items) => {
            for (i, it) in items.iter().enumerate() {
                flatten(it, &format!("{path}[{i}]"), out);
            }
        }
        Val::Map(entries) => {
            for e in entries {
                out.push(format!("{path}.{} key @{}:{}", e.key, e.kline, e.kcol));
                flatten(&e.value, &format!("{path}.{}", e.key), out);
            }
        }
        _ => {}
    }
}

enum Want {
    S(&'static str),
    B(bool),
    I(i64),
    L(&'static [&'static str]),
    N(usize),
}

fn get<'a>(root: &'a Node, path: &[&str]) -> Option<&'a Node> {
    let mut cur = root;
    for key in path {
        match &cur.val {
            Val::Map(entries) => cur = &entries.iter().find(|e| e.key == *key)?.value,
            _ => return None,
        }
    }
    Some(cur)
}

fn holds(node: &Node, want: &Want) -> bool {
    match (&node.val, want) {
        (Val::Str(s), Want::S(w)) => s.as_str() == *w,
        (Val::Bool(b), Want::B(w)) => b == w,
        (Val::Int(i), Want::I(w)) => i == w,
        (Val::Seq(items), Want::L(w)) => {
            items.len() == w.len()
                && items.iter().zip(w.iter()).all(|(it, s)| matches!(&it.val, Val::Str(x) if x.as_str() == *s))
        }
        (Val::Map(entries), Want::N(n)) => entries.len() == *n,
        _ => false,
    }
}

fn shop_facts() -> Vec<(Vec<&'static str>, Want)> {
    vec![
        (vec!["name"], Want::S("shop")),
        (vec!["version"], Want::S("0.1.0")),
        (vec!["namespace"], Want::S("https://example.org/shop#")),
        (vec!["enums", "OrderStatus", "values"], Want::L(&["pending", "paid", "shipped", "cancelled"])),
        (vec!["classes"], Want::N(3)),
        (vec!["classes", "Customer", "synonyms"], Want::L(&["client", "buyer"])),
        (vec!["classes", "Customer", "attributes", "email", "pattern"], Want::S("^[^@]+@[^@]+$")),
        (vec!["classes", "Customer", "attributes", "name", "required"], Want::B(true)),
        (vec!["classes", "Product", "attributes", "price", "min"], Want::I(0)),
        (vec!["classes", "Product", "attributes", "price", "unit"], Want::S("EUR")),
        (vec!["classes", "Order", "attributes", "status", "type"], Want::S("OrderStatus")),
        (vec!["classes", "Order", "relations", "customer", "to"], Want::S("Customer")),
        (vec!["classes", "Order", "relations", "customer", "required"], Want::B(true)),
        (vec!["classes", "Order", "relations", "items", "many"], Want::B(true)),
    ]
}

fn check_facts(root: &Node) -> (&'static str, String) {
    let facts = shop_facts();
    let wrong: Vec<String> = facts
        .iter()
        .filter(|(path, want)| !matches!(get(root, path), Some(n) if holds(n, want)))
        .map(|(path, _)| path.join("."))
        .collect();
    if wrong.is_empty() {
        ("PASS", format!("all {} expected values hold", facts.len()))
    } else {
        ("FAIL", format!("wrong values at: {}", wrong.join(", ")))
    }
}

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
        .replace("\r\n", "\n")
}

fn build_error(f: &Fail) -> (&'static str, String) {
    ("FAIL", format!("reader error at {}:{}: {}", f.line, f.col, f.msg))
}

// ---------- required checks (the reader's own path, both candidates) ----------

fn e1(c: Candidate) -> (&'static str, String) {
    match build(c, &fixture("shop.yaml")) {
        Ok(root) => check_facts(&root),
        Err(f) => build_error(&f),
    }
}

fn e2(c: Candidate) -> (&'static str, String) {
    let lf = fixture("shop.yaml");
    let crlf = lf.replace('\n', "\r\n");
    match (build(c, &lf), build(c, &crlf)) {
        (Ok(a), Ok(b)) => {
            let (mut pa, mut pb) = (Vec::new(), Vec::new());
            flatten(&a, "", &mut pa);
            flatten(&b, "", &mut pb);
            let (facts_status, facts_detail) = check_facts(&b);
            if pa == pb && facts_status == "PASS" {
                ("PASS", format!("{} positions identical; values correct", pa.len()))
            } else {
                ("FAIL", format!("positions identical: {}; {facts_detail}", pa == pb))
            }
        }
        (Err(f), _) | (_, Err(f)) => build_error(&f),
    }
}

fn e3(c: Candidate) -> (&'static str, String) {
    let text = fixture("shop-typo.yaml");
    let expected = pos_of(&text, "Custmer");
    match build(c, &text) {
        Err(f) => build_error(&f),
        Ok(root) => match get(&root, &["classes", "Order", "relations", "customer", "to"]) {
            Some(n) => {
                let is_text = matches!(&n.val, Val::Str(s) if s == "Custmer");
                let got = (n.line, n.col);
                if is_text && got == expected {
                    ("PASS", format!("'Custmer' reported at {}:{} (expected {}:{})", got.0, got.1, expected.0, expected.1))
                } else {
                    ("FAIL", format!("reported {}:{}, expected {}:{}", got.0, got.1, expected.0, expected.1))
                }
            }
            None => ("FAIL", "relation value not found".to_string()),
        },
    }
}

/// Position of a mapping key, found by walking to its parent and then searching by key name.
fn key_pos(root: &Node, path: &[&str]) -> Option<(usize, usize)> {
    let (last, parent) = path.split_last()?;
    match &get(root, parent)?.val {
        Val::Map(entries) => entries.iter().find(|e| e.key == *last).map(|e| (e.kline, e.kcol)),
        _ => None,
    }
}

/// Key positions at column 1 (a top-level key) and deeper in the file. E2 cannot catch a
/// position that is wrong in both the LF and CRLF versions, so this check is separate.
fn e3b(c: Candidate) -> (&'static str, String) {
    let text = fixture("shop.yaml");
    let wanted: Vec<(Vec<&str>, (usize, usize))> = vec![
        (vec!["version"], pos_of(&text, "version:")),
        (vec!["classes", "Order", "relations", "customer"], pos_of(&text, "customer:")),
    ];
    match build(c, &text) {
        Err(f) => build_error(&f),
        Ok(root) => {
            let wrong: Vec<String> = wanted
                .iter()
                .filter_map(|(path, expected)| match key_pos(&root, path) {
                    Some(got) if got == *expected => None,
                    Some(got) => Some(format!(
                        "{}: reported {}:{}, expected {}:{}",
                        path.join("."),
                        got.0,
                        got.1,
                        expected.0,
                        expected.1
                    )),
                    None => Some(format!("{}: key not found", path.join("."))),
                })
                .collect();
            if wrong.is_empty() {
                ("PASS", "key 'version' at 2:1 and key 'customer' reported exactly".to_string())
            } else {
                ("FAIL", wrong.join("; "))
            }
        }
    }
}

fn e4(c: Candidate) -> (&'static str, String) {
    let text = fixture("bad-indent.yaml");
    let (expected_line, _) = pos_of(&text, "email:");
    match build(c, &text) {
        Ok(_) => ("FAIL", "broken indentation was accepted".to_string()),
        Err(f) if f.line == expected_line => {
            ("PASS", format!("error at {}:{}: {}", f.line, f.col, f.msg))
        }
        Err(f) => ("FAIL", format!("error at {}:{} but expected line {expected_line}: {}", f.line, f.col, f.msg)),
    }
}

fn e5(c: Candidate) -> (&'static str, String) {
    let text = fixture("dup-key.yaml");
    let expected = pos_of(&text, "name: {type: integer}");
    match build(c, &text) {
        Ok(_) => ("FAIL", "duplicate key was accepted".to_string()),
        Err(f) if (f.line, f.col) == expected && f.msg.contains("duplicate") => {
            ("PASS", format!("duplicate reported at {}:{}: {}", f.line, f.col, f.msg))
        }
        Err(f) => ("FAIL", format!("reported {}:{} '{}', expected {}:{}", f.line, f.col, f.msg, expected.0, expected.1)),
    }
}

fn nested(n: usize) -> String {
    format!("{}{}", "[".repeat(n), "]".repeat(n))
}

fn e6(c: Candidate) -> (&'static str, String) {
    let ok64 = build(c, &nested(64)).is_ok();
    let at65 = matches!(build(c, &nested(65)), Err(f) if f.line == 1 && f.col == 65);
    // 100,000 levels: the requirement is a clean rejection with a position, and no crash.
    // The first run also expected our limit to fire at column 65 here. It did not: a library
    // limit fires first (see RESULTS.md), so that expectation is not part of this check.
    let deep = match build(c, &nested(100_000)) {
        Err(f) => format!("rejected at {}:{}: {}", f.line, f.col, f.msg),
        Ok(_) => "ACCEPTED".to_string(),
    };
    // The library's flow cap fires here, at column 256, in both libraries (see RESULTS.md).
    // The position is pinned, so a wrong coordinate fails the check.
    let deep_rejected = deep.starts_with("rejected at 1:256: recursion limit");
    if ok64 && at65 && deep_rejected {
        ("PASS", format!("64 accepted; 65 rejected at 1:65; 100000 levels {deep}; no crash"))
    } else {
        ("FAIL", format!("64 accepted: {ok64}; 65 rejected at 1:65: {at65}; 100000 levels: {deep}"))
    }
}

/// Six levels, each with nine aliases of the level below. Fully expanded that is
/// 9^6 = 531,441 leaves. The reader must not expand it.
fn bomb(levels: usize) -> String {
    let mut s = String::from("a0: &n0 [x, x, x, x, x, x, x, x, x]\n");
    for k in 1..levels {
        let refs: Vec<String> = (0..9).map(|_| format!("*n{}", k - 1)).collect();
        s.push_str(&format!("a{k}: &n{k} [{}]\n", refs.join(", ")));
    }
    s
}

fn e7(c: Candidate) -> (&'static str, String) {
    // An anchor with no alias: only the anchor rule can reject this.
    let anchor_only = build(c, "a: &x 1\n");
    let anchor_ok = matches!(&anchor_only, Err(f) if f.msg.contains("anchor"));
    // An anchor followed by an alias: the anchor is reached first.
    let small = build(c, "a: &x [1, 2]\nb: *x\n");
    let start = Instant::now();
    let big = build(c, &bomb(6));
    let ms = start.elapsed().as_millis();
    let is_rejection = |r: &Result<Node, Fail>| {
        matches!(r, Err(f) if f.msg.contains("anchor") || f.msg.contains("alias"))
    };
    if anchor_ok && is_rejection(&small) && is_rejection(&big) {
        let anchor_msg = match &anchor_only {
            Err(f) => format!("{}:{} {}", f.line, f.col, f.msg),
            Ok(_) => String::new(),
        };
        (
            "PASS",
            format!("anchor alone rejected ({anchor_msg}); anchor and alias rejected; 9^6 bomb rejected in {ms} ms without expanding"),
        )
    } else if !anchor_ok {
        ("FAIL", "an anchor with no alias was accepted".to_string())
    } else {
        ("FAIL", "an anchor or alias was accepted".to_string())
    }
}

fn e8(c: Candidate) -> (&'static str, String) {
    let text = format!("{BOM}{}", fixture("shop.yaml"));
    // What the library does with the BOM if we do nothing (information only).
    let mut library_keeps_bom: Option<bool> = None;
    walk(c, &text, &mut |item| match item {
        Ok(Ev::Scalar { value, .. }) => {
            library_keeps_bom = Some(value.starts_with(BOM));
            false
        }
        Ok(Ev::End) | Err(_) => false,
        _ => true,
    });
    // The reader's policy: remove the BOM before parsing.
    let stripped = text.strip_prefix(BOM).unwrap_or(text.as_str());
    match build(c, stripped) {
        Ok(root) => {
            let (status, detail) = check_facts(&root);
            (status, format!("BOM removed first; {detail}; library keeps BOM in first key: {library_keeps_bom:?}"))
        }
        Err(f) => build_error(&f),
    }
}

// ---------- informational checks ----------

/// Nested block sequences written compactly, "- - - x" with `n` dashes. These are block
/// collections, so the libraries' cap on flow nesting does not apply to them.
fn compact_sequences(n: usize) -> String {
    format!("{}x\n", "- ".repeat(n))
}

/// Nested block mappings written with indentation, `depth` mappings in all. Each level's key
/// sits two spaces further in than the level above, and the innermost mapping holds `leaf: 1`.
fn indented_mappings(depth: usize) -> String {
    let mut s = String::new();
    for k in 0..depth - 1 {
        s.push_str(&format!("{}k{k}:\n", " ".repeat(2 * k)));
    }
    s.push_str(&format!("{}leaf: 1\n", " ".repeat(2 * (depth - 1))));
    s
}

fn e6b(c: Candidate) -> (&'static str, String) {
    let ok64 = build(c, &compact_sequences(64)).is_ok();
    let at65 = matches!(build(c, &compact_sequences(65)), Err(f) if f.line == 1 && f.msg.contains("deeper than"));
    let deep = match build(c, &compact_sequences(100_000)) {
        Err(f) if f.msg.contains("deeper than") => format!("rejected by the reader's limit at {}:{}", f.line, f.col),
        Err(f) => format!("rejected by another error at {}:{}: {}", f.line, f.col, f.msg),
        Ok(_) => "ACCEPTED".to_string(),
    };
    if ok64 && at65 && deep == "rejected by the reader's limit at 1:129" {
        ("PASS", format!("64 accepted; 65 rejected by the reader's limit at 1:129; 100000 dashes {deep}; no crash"))
    } else {
        ("FAIL", format!("64 accepted: {ok64}; 65 rejected by the limit: {at65}; 100000 dashes: {deep}"))
    }
}

fn e6c(c: Candidate) -> (&'static str, String) {
    let ok64 = build(c, &indented_mappings(64)).is_ok();
    let at65 = matches!(build(c, &indented_mappings(65)), Err(f) if f.msg.contains("deeper than"));
    let deep = match build(c, &indented_mappings(2_000)) {
        Err(f) if f.msg.contains("deeper than") => format!("rejected by the reader's limit at {}:{}", f.line, f.col),
        Err(f) => format!("rejected by another error at {}:{}: {}", f.line, f.col, f.msg),
        Ok(_) => "ACCEPTED".to_string(),
    };
    // The line is pinned, not the column: yaml-rust2 reports a mapping's start three columns
    // further along than saphyr does (by our reading, the colon after the first key).
    if ok64 && at65 && deep.starts_with("rejected by the reader's limit at 65:") {
        ("PASS", format!("64 levels accepted; 65 rejected by the reader's limit; 2000 levels {deep}; no crash"))
    } else {
        ("FAIL", format!("64 accepted: {ok64}; 65 rejected by the limit: {at65}; 2000 levels: {deep}"))
    }
}

/// Positions after multi-byte characters must count characters, not bytes.
fn e10(c: Candidate) -> (&'static str, String) {
    let flow = "k: {a: \"é\", bb: 1}\n";
    let block = "a: |\n  héllo\nb: 1\n";
    let want_bb = pos_of(flow, "bb:");
    let want_b = pos_of(block, "b: 1");
    let got_bb = match build(c, flow) {
        Ok(root) => key_pos(&root, &["k", "bb"]),
        Err(f) => return build_error(&f),
    };
    let got_b = match build(c, block) {
        Ok(root) => key_pos(&root, &["b"]),
        Err(f) => return build_error(&f),
    };
    let mut problems = Vec::new();
    if got_bb != Some(want_bb) {
        problems.push(format!("'bb' after a multibyte flow value: reported {got_bb:?}, expected {want_bb:?}"));
    }
    if got_b != Some(want_b) {
        problems.push(format!("'b' after a multibyte block scalar: reported {got_b:?}, expected {want_b:?}"));
    }
    if problems.is_empty() {
        ("PASS", format!("'bb' at {}:{}, 'b' at {}:{} (characters, not bytes)", want_bb.0, want_bb.1, want_b.0, want_b.1))
    } else {
        ("FAIL", problems.join("; "))
    }
}

/// A NUL byte in the middle of a file must be an error. Silently keeping the part before it
/// would accept a truncated schema.
fn e11(c: Candidate) -> (&'static str, String) {
    let text = "name: shop\n\0version: 0.1.0\n";
    match build(c, text) {
        Err(f) => ("PASS", format!("rejected at {}:{}: {}", f.line, f.col, f.msg)),
        Ok(root) => {
            let kept = match &root.val {
                Val::Map(entries) => entries.len(),
                _ => 0,
            };
            ("FAIL", format!("accepted the file cut short after the NUL byte: {kept} key(s) kept, 'version' silently lost"))
        }
    }
}

fn e9(c: Candidate) -> (&'static str, String) {
    let text = nested(100_000);
    let mut depth = 0usize;
    let mut max = 0usize;
    let mut events = 0usize;
    let mut error: Option<Fail> = None;
    walk(c, &text, &mut |item| {
        match item {
            Ok(Ev::SeqStart { .. }) | Ok(Ev::MapStart { .. }) => {
                depth += 1;
                max = max.max(depth);
            }
            Ok(Ev::SeqEnd) | Ok(Ev::MapEnd) => depth = depth.saturating_sub(1),
            Ok(Ev::End) => return false,
            Err(f) => {
                error = Some(f);
                return false;
            }
            _ => {}
        }
        events += 1;
        true
    });
    match error {
        None => ("INFO", format!("event parser finished: max depth {max}, {events} events, no limit applied")),
        Some(f) => ("INFO", format!("scanner error at {}:{}: {}", f.line, f.col, f.msg)),
    }
}

fn count_saphyr(y: &saphyr::Yaml) -> usize {
    match y {
        saphyr::Yaml::Sequence(v) => 1 + v.iter().map(count_saphyr).sum::<usize>(),
        saphyr::Yaml::Mapping(m) => 1 + m.iter().map(|(_, v)| count_saphyr(v)).sum::<usize>(),
        _ => 1,
    }
}

fn count_rust2(y: &yaml_rust2::Yaml) -> usize {
    match y {
        yaml_rust2::Yaml::Array(v) => 1 + v.iter().map(count_rust2).sum::<usize>(),
        yaml_rust2::Yaml::Hash(h) => 1 + h.iter().map(|(_, v)| count_rust2(v)).sum::<usize>(),
        _ => 1,
    }
}

fn l1(c: Candidate) -> (&'static str, String) {
    let text = fixture("dup-key.yaml");
    let detail = match c {
        Candidate::Saphyr => {
            use saphyr::LoadableYamlNode;
            match saphyr::Yaml::load_from_str(&text) {
                Ok(_) => "loader accepted duplicate keys".to_string(),
                Err(e) => format!("loader rejects duplicate keys: {} at {}:{}", e.info(), e.marker().line(), e.marker().col() + 1),
            }
        }
        Candidate::YamlRust2 => match yaml_rust2::YamlLoader::load_from_str(&text) {
            Ok(docs) => format!(
                "loader accepts duplicate keys silently; kept name = {:?}",
                docs[0]["classes"]["Customer"]["attributes"]["name"]
            ),
            Err(e) => format!("loader error: {} at {}:{}", e.info(), e.marker().line(), e.marker().col() + 1),
        },
    };
    ("INFO", detail)
}

fn l2(c: Candidate) -> (&'static str, String) {
    let text = bomb(6);
    match c {
        Candidate::Saphyr => {
            use saphyr::LoadableYamlNode;
            let start = Instant::now();
            let result = saphyr::Yaml::load_from_str(&text);
            let ms = start.elapsed().as_millis();
            match result {
                Ok(docs) => ("INFO", format!("loaded {} nodes in {ms} ms", count_saphyr(&docs[0]))),
                Err(e) => ("INFO", format!("rejected by the loader after {ms} ms: {}", e.info())),
            }
        }
        Candidate::YamlRust2 => {
            let start = Instant::now();
            let result = yaml_rust2::YamlLoader::load_from_str(&text);
            let ms = start.elapsed().as_millis();
            match result {
                Ok(docs) => ("INFO", format!("expanded to {} nodes in {ms} ms (no limit)", count_rust2(&docs[0]))),
                Err(e) => ("INFO", format!("loader error after {ms} ms: {}", e.info())),
            }
        }
    }
}

fn l3(c: Candidate, levels: usize) -> (&'static str, String) {
    let text = nested(levels);
    match c {
        Candidate::Saphyr => {
            use saphyr::LoadableYamlNode;
            match saphyr::Yaml::load_from_str(&text) {
                Ok(_) => ("INFO", format!("loaded {levels} levels; value dropped without overflow")),
                Err(e) => ("INFO", format!("loader error at {levels} levels: {}", e.info())),
            }
        }
        Candidate::YamlRust2 => match yaml_rust2::YamlLoader::load_from_str(&text) {
            Ok(_) => ("INFO", format!("loaded {levels} levels; value dropped without overflow")),
            Err(e) => ("INFO", format!("loader error at {levels} levels: {}", e.info())),
        },
    }
}

/// The libraries' own loaders on nested block sequences (information only). Their stacks are
/// used by recursion in the loader, so very deep input may overflow the stack and crash.
fn l6(c: Candidate, n: usize) -> (&'static str, String) {
    let text = compact_sequences(n);
    match c {
        Candidate::Saphyr => {
            use saphyr::LoadableYamlNode;
            match saphyr::Yaml::load_from_str(&text) {
                Ok(_) => ("INFO", format!("loader returned {n} nested block sequences")),
                Err(e) => ("INFO", format!("loader error at {n} levels: {}", e.info())),
            }
        }
        Candidate::YamlRust2 => match yaml_rust2::YamlLoader::load_from_str(&text) {
            Ok(_) => ("INFO", format!("loader returned {n} nested block sequences")),
            Err(e) => ("INFO", format!("loader error at {n} levels: {}", e.info())),
        },
    }
}

fn truncate(s: String) -> String {
    let flat: String = s.chars().map(|ch| if matches!(ch, '\n' | '\r' | '\t') { ' ' } else { ch }).collect();
    if flat.chars().count() > 700 {
        format!("{}...", flat.chars().take(700).collect::<String>())
    } else {
        flat
    }
}

fn l4(c: Candidate) -> (&'static str, String) {
    let text = fixture("scalars.yaml");
    let detail = match c {
        Candidate::Saphyr => {
            use saphyr::LoadableYamlNode;
            match saphyr::Yaml::load_from_str(&text) {
                Ok(docs) => format!("{:?}", docs.first()),
                Err(e) => format!("loader error: {}", e.info()),
            }
        }
        Candidate::YamlRust2 => match yaml_rust2::YamlLoader::load_from_str(&text) {
            Ok(docs) => format!("{:?}", docs.first()),
            Err(e) => format!("loader error: {}", e.info()),
        },
    };
    ("INFO", truncate(detail))
}

fn l5(c: Candidate) -> (&'static str, String) {
    let text = "name: shop\nversion: 0.1.0\nclasses:\n\tCustomer:\n\t\tattributes: {}\n";
    let loader = match c {
        Candidate::Saphyr => {
            use saphyr::LoadableYamlNode;
            match saphyr::Yaml::load_from_str(text) {
                Ok(_) => "accepted".to_string(),
                Err(e) => format!("error at {}:{}: {}", e.marker().line(), e.marker().col() + 1, e.info()),
            }
        }
        Candidate::YamlRust2 => match yaml_rust2::YamlLoader::load_from_str(text) {
            Ok(_) => "accepted".to_string(),
            Err(e) => format!("error at {}:{}: {}", e.marker().line(), e.marker().col() + 1, e.info()),
        },
    };
    let reader = match build(c, text) {
        Ok(_) => "accepted".to_string(),
        Err(f) => format!("error at {}:{}: {}", f.line, f.col, f.msg),
    };
    ("INFO", format!("loader: {loader}; reader: {reader}"))
}

fn run_check(c: Candidate, check: &str) -> (&'static str, String) {
    match check {
        "E1-shop-facts" => e1(c),
        "E2-crlf-same" => e2(c),
        "E3-position-typo" => e3(c),
        "E3b-key-positions" => e3b(c),
        "E4-syntax-error-line" => e4(c),
        "E5-duplicate-key" => e5(c),
        "E6-depth-limit" => e6(c),
        "E6b-block-sequence-depth" => e6b(c),
        "E6c-block-mapping-depth" => e6c(c),
        "E10-multibyte-positions" => e10(c),
        "E11-nul-byte-not-truncated" => e11(c),
        "L6-loader-block-nesting-1000" => l6(c, 1_000),
        "L6-loader-block-nesting-10000" => l6(c, 10_000),
        "E7-anchor-alias-rejected" => e7(c),
        "E8-bom-policy" => e8(c),
        "E9-events-depth-100000-nolimit" => e9(c),
        "L1-loader-duplicates" => l1(c),
        "L2-loader-alias-bomb" => l2(c),
        "L3-loader-depth-1000" => l3(c, 1_000),
        "L3-loader-depth-10000" => l3(c, 10_000),
        "L3-loader-depth-100000" => l3(c, 100_000),
        "L4-loader-typing" => l4(c),
        "L5-loader-tab-indent" => l5(c),
        other => ("FAIL", format!("unknown check {other}")),
    }
}

/// Runs one check in a child process and returns (status, detail).
fn spawn_check(exe: &Path, c: Candidate, check: &str) -> (String, String) {
    let mut child = match Command::new(exe)
        .args(["run", c.name(), check])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => return ("ERROR".to_string(), format!("cannot start child: {e}")),
    };
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().expect("try_wait") {
            let mut out = String::new();
            if let Some(mut stdout) = child.stdout.take() {
                let _ = stdout.read_to_string(&mut out);
            }
            return match out.lines().find(|l| l.starts_with("RESULT\t")) {
                Some(line) => {
                    let mut parts = line.splitn(3, '\t');
                    parts.next();
                    let status = parts.next().unwrap_or("?").to_string();
                    let detail = parts.next().unwrap_or("").to_string();
                    (status, detail)
                }
                None => ("CRASH".to_string(), format!("child ended with {status} and printed no result")),
            };
        }
        if started.elapsed() > CHILD_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return ("TIMEOUT".to_string(), format!("no result after {} s", CHILD_TIMEOUT.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn driver() {
    let exe = env::current_exe().expect("current executable");
    println!("saphyr 0.4.1 (event API from saphyr-parser 0.4.1); yaml-rust2 0.13.2; MAX_DEPTH = {MAX_DEPTH}");
    println!();
    println!("| Check | Required | Candidate | Result | Detail |");
    println!("|---|---|---|---|---|");
    for check in CHECKS {
        for c in Candidate::ALL {
            let (status, detail) = spawn_check(&exe, c, check);
            let required = if is_required(check) { "yes" } else { "info" };
            println!(
                "| {check} | {required} | {} | {status} | {} |",
                c.name(),
                detail.replace('|', "/")
            );
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() == 4 && args[1] == "run" {
        let c = Candidate::from_name(&args[2]).expect("candidate name");
        let (status, detail) = run_check(c, &args[3]);
        println!("RESULT\t{status}\t{}", detail.replace(['\t', '\n', '\r'], " "));
    } else {
        driver();
    }
}
