//! Sets or removes one value in the text of a YAML file, such as `ontology.yaml`, and keeps every
//! other line as it was.
//!
//! A path names the value by its keys, such as `classes`, `Order`, `attributes`, `status`. The
//! editor rewrites the smallest entry of a block mapping that holds the value. The new text is read
//! back, and it must hold the old design with that one change and nothing else.
//!
//! This checks the shape of the text only. Whether the result is a valid ontology is for the caller
//! to check.

use std::fmt;

use crate::canon::text_value;
use crate::diagnostic::Pos;
use crate::yaml::{self, Entry, Node, Scalar, Value};

/// The widest line that a new list or mapping is written on in flow style.
const FLOW_WIDTH: usize = 100;

/// One change to a file.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// Replaces the value at `path`, or adds it with every key that is missing on the way.
    Set {
        path: Vec<String>,
        value: serde_json::Value,
    },
    /// Removes the key or list item at `path`.
    Remove { path: Vec<String> },
    /// Gives the key at `path` another name. Only the key changes, not what refers to it.
    Rename { path: Vec<String>, to: String },
}

/// Why an edit is not made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    /// The file cannot be read.
    Unreadable(String),
    /// Nothing is at the path.
    Missing(String),
    /// The edit cannot be written: a `null` value, an empty path, or a list index out of range.
    Invalid(String),
    /// The lines to rewrite hold comments, which would be lost.
    Comment { line: usize },
    /// The edited text did not read back as the expected design.
    NotSafe,
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::Unreadable(reason) => write!(f, "the file cannot be read: {reason}"),
            EditError::Missing(path) => write!(f, "there is nothing at {path}"),
            EditError::Invalid(reason) => write!(f, "{reason}"),
            EditError::Comment { line } => write!(
                f,
                "line {line} has a comment that this change would remove, so make this change by hand"
            ),
            EditError::NotSafe => write!(
                f,
                "the change cannot be made without altering something else, so make it by hand"
            ),
        }
    }
}

impl std::error::Error for EditError {}

/// The text with one change made. A refusal returns no text.
pub fn apply(text: &str, edit: &Edit) -> Result<String, EditError> {
    let tree = read(text)?;
    let (path, value) = match edit {
        Edit::Set { path, value } => (path, Some(node_of(value)?)),
        Edit::Remove { path } => (path, None),
        Edit::Rename { path, to } => return rename(text, &tree, path, to),
    };
    if path.is_empty() {
        return Err(EditError::Invalid("the path is empty".to_string()));
    }

    // Removing the only entry of a section would leave a key with no value.
    if value.is_none() && path.len() > 1 {
        let parent = &path[..path.len() - 1];
        if let Some(Value::Map(entries)) = find(&tree, parent).map(|node| &node.value) {
            if entries.len() == 1 && entries[0].key == path[path.len() - 1] {
                let section = matches!(
                    parent[parent.len() - 1].as_str(),
                    "attributes" | "relations" | "metrics" | "enums" | "imports"
                );
                let has_siblings = matches!(
                    find(&tree, &parent[..parent.len() - 1]).map(|node| &node.value),
                    Some(Value::Map(siblings)) if siblings.len() > 1
                );
                let next = if section && has_siblings {
                    Edit::Remove {
                        path: parent.to_vec(),
                    }
                } else {
                    Edit::Set {
                        path: parent.to_vec(),
                        value: serde_json::json!({}),
                    }
                };
                return apply(text, &next);
            }
        }
    }

    let mut expected = tree.clone();
    change(&mut expected, path, value.as_ref())?;
    // One word for another is swapped where it stands, which keeps the line and its comment.
    let swapped = match (find(&tree, path), &value) {
        (Some(old), Some(new)) => match (&old.value, &new.value) {
            (Value::Scalar(old_scalar), Value::Scalar(new_scalar)) => {
                swap(text, old.pos, old_scalar, &write_scalar(new_scalar, true))
            }
            _ => None,
        },
        _ => None,
    };
    if let Some(edited) = swapped {
        if read(&edited).is_ok_and(|read| same(&read, &expected)) {
            return Ok(edited);
        }
    }
    let edited = rewrite(text, &tree, &expected, path)?;
    if same(&read(&edited)?, &expected) {
        Ok(edited)
    } else {
        Err(EditError::NotSafe)
    }
}

/// `tables.yaml` with the entries of these classes set.
pub(crate) fn set_tables(
    text: &str,
    entries: impl IntoIterator<Item = (String, serde_json::Value)>,
) -> Result<String, EditError> {
    entries
        .into_iter()
        .try_fold(text.to_string(), |text, (class, value)| {
            let path = vec!["tables".to_string(), class];
            apply(&text, &Edit::Set { path, value })
        })
}

/// Whether the value at `path` is a mapping.
pub(crate) fn find_mapping(tree: &Node, path: &[String]) -> bool {
    matches!(
        find(tree, path).map(|node| &node.value),
        Some(Value::Map(_))
    )
}

/// The text with the scalar that starts at `pos` written as `new`. `None` when the scalar is not
/// written on that line in the way it reads.
fn swap(text: &str, pos: Pos, old: &Scalar, new: &str) -> Option<String> {
    let bom = text.len() - yaml::strip_bom(text).len();
    let mut start = bom;
    for (number, (line, eol)) in split(&text[bom..]).into_iter().enumerate() {
        if number + 1 < pos.line {
            start += line.len() + eol.len();
            continue;
        }
        let at = start + line.char_indices().nth(pos.col - 1)?.0;
        let rest = &text[at..start + line.len()];
        let length = match rest.chars().next()? {
            quote @ ('"' | '\'') => rest[1..].find(quote)? + 2,
            _ if old.quoted => return None,
            _ if rest.starts_with(&old.text) => old.text.len(),
            _ => return None,
        };
        return Some(format!("{}{new}{}", &text[..at], &text[at + length..]));
    }
    None
}

fn rename(text: &str, tree: &Node, path: &[String], to: &str) -> Result<String, EditError> {
    let missing = || EditError::Missing(path.join("."));
    let (last, parent) = path.split_last().ok_or_else(missing)?;
    let Some(Value::Map(entries)) = find(tree, parent).map(|node| &node.value) else {
        return Err(missing());
    };
    let found = entries
        .iter()
        .find(|e| e.key == *last)
        .ok_or_else(missing)?;
    if entries.iter().any(|e| e.key == to) {
        return Err(EditError::Invalid(format!("'{to}' is already there")));
    }
    let mut expected = tree.clone();
    let mut node = &mut expected;
    for key in parent {
        node = match &mut node.value {
            Value::Map(entries) => entries
                .iter_mut()
                .find(|e| e.key == *key)
                .map(|e| &mut e.value),
            Value::Seq(items) => key.parse::<usize>().ok().and_then(|i| items.get_mut(i)),
            Value::Scalar(_) => None,
        }
        .ok_or_else(missing)?;
    }
    if let Value::Map(entries) = &mut node.value {
        for entry in entries.iter_mut().filter(|e| e.key == *last) {
            entry.key = to.to_string();
        }
    }
    let old = Scalar {
        text: last.clone(),
        quoted: false,
    };
    let edited = swap(text, found.key_pos, &old, &text_value(to)).ok_or(EditError::NotSafe)?;
    if same(&read(&edited)?, &expected) {
        Ok(edited)
    } else {
        Err(EditError::NotSafe)
    }
}

fn read(text: &str) -> Result<Node, EditError> {
    match yaml::read(text) {
        Ok(Some(node)) if matches!(node.value, Value::Map(_)) => Ok(node),
        Ok(_) => Err(EditError::Unreadable(
            "it does not hold a mapping".to_string(),
        )),
        Err(diagnostic) => Err(EditError::Unreadable(diagnostic.message)),
    }
}

fn node(value: Value) -> Node {
    Node {
        value,
        pos: Pos::START,
        len: 0,
    }
}

fn entry(key: &str, value: Node) -> Entry {
    Entry {
        key: key.to_string(),
        key_pos: Pos::START,
        key_len: 0,
        value,
    }
}

fn node_of(value: &serde_json::Value) -> Result<Node, EditError> {
    use serde_json::Value as Json;
    let plain = |text: String| {
        Value::Scalar(Scalar {
            text,
            quoted: false,
        })
    };
    Ok(node(match value {
        Json::Null => {
            return Err(EditError::Invalid(
                "null cannot be written; remove the key instead".to_string(),
            ))
        }
        Json::Bool(flag) => plain(flag.to_string()),
        Json::Number(number) => plain(number.to_string()),
        Json::String(text) => Value::Scalar(Scalar {
            text: text.clone(),
            quoted: text_value(text).starts_with('"'),
        }),
        Json::Array(items) => Value::Seq(items.iter().map(node_of).collect::<Result<_, _>>()?),
        Json::Object(map) => {
            let mut entries = map
                .iter()
                .map(|(key, value)| Ok(entry(key, node_of(value)?)))
                .collect::<Result<Vec<_>, EditError>>()?;
            entries.sort_by_key(|entry| rank(&entry.key));
            Value::Map(entries)
        }
    }))
}

/// The order of keys that the file did not have yet, as the shop example writes them.
fn rank(key: &str) -> usize {
    const ORDER: [&str; 28] = [
        "name",
        "package",
        "git",
        "rev",
        "path",
        "ecosystem",
        "version",
        "type",
        "from",
        "to",
        "match",
        "evidence",
        "values",
        "description",
        "synonyms",
        "examples",
        "iri",
        "deprecated",
        "is_a",
        "abstract",
        "required",
        "unique",
        "many",
        "pattern",
        "min",
        "max",
        "unit",
        "inverse",
    ];
    ORDER.iter().position(|k| *k == key).unwrap_or(ORDER.len())
}

fn child<'a>(node: &'a Node, key: &str) -> Option<&'a Node> {
    match &node.value {
        Value::Map(entries) => entries.iter().find(|e| e.key == key).map(|e| &e.value),
        Value::Seq(items) => key.parse::<usize>().ok().and_then(|i| items.get(i)),
        Value::Scalar(_) => None,
    }
}

fn find<'a>(tree: &'a Node, path: &[String]) -> Option<&'a Node> {
    path.iter().try_fold(tree, |node, key| child(node, key))
}

/// Makes the change in the tree. This is what the edited text has to read back as.
fn change(tree: &mut Node, path: &[String], value: Option<&Node>) -> Result<(), EditError> {
    let (key, rest) = path.split_first().expect("the path is not empty");
    let missing = || EditError::Missing(path.join("."));
    match &mut tree.value {
        Value::Map(entries) => {
            let found = entries.iter().position(|e| e.key == *key);
            match (found, rest.is_empty(), value) {
                (Some(at), true, Some(value)) => {
                    let old = std::mem::replace(&mut entries[at].value, value.clone());
                    keep_order(&mut entries[at].value, &old);
                }
                (Some(at), true, None) => {
                    entries.remove(at);
                }
                (Some(at), false, _) => change(&mut entries[at].value, rest, value)?,
                (None, true, Some(value)) => entries.push(entry(key, value.clone())),
                (None, false, Some(_)) => {
                    let mut next = node(Value::Map(Vec::new()));
                    change(&mut next, rest, value)?;
                    entries.push(entry(key, next));
                }
                (None, _, None) => return Err(missing()),
            }
        }
        Value::Seq(items) => {
            let at: usize = key.parse().map_err(|_| missing())?;
            match (at.cmp(&items.len()), rest.is_empty(), value) {
                (std::cmp::Ordering::Less, true, Some(value)) => {
                    let old = std::mem::replace(&mut items[at], value.clone());
                    keep_order(&mut items[at], &old);
                }
                (std::cmp::Ordering::Less, true, None) => {
                    items.remove(at);
                }
                (std::cmp::Ordering::Less, false, _) => change(&mut items[at], rest, value)?,
                (std::cmp::Ordering::Equal, true, Some(value)) => items.push(value.clone()),
                _ => return Err(missing()),
            }
        }
        Value::Scalar(_) => return Err(missing()),
    }
    Ok(())
}

/// Puts the keys of a new mapping in the order the old one had, with new keys after them.
fn keep_order(new: &mut Node, old: &Node) {
    let (Value::Map(new), Value::Map(old)) = (&mut new.value, &old.value) else {
        return;
    };
    new.sort_by_key(|e| old.iter().position(|o| o.key == e.key).unwrap_or(old.len()));
    for entry in new {
        if let Some(before) = old.iter().find(|o| o.key == entry.key) {
            keep_order(&mut entry.value, &before.value);
        }
    }
}

/// Whether two trees hold the same design. Quotes matter only where they change the meaning.
fn same(a: &Node, b: &Node) -> bool {
    match (&a.value, &b.value) {
        (Value::Scalar(a), Value::Scalar(b)) => {
            a.text == b.text
                && (a.quoted == b.quoted
                    || text_value(&a.text) == a.text
                    || a.text.contains([',', '[', ']', '{', '}', '\n']))
        }
        (Value::Seq(a), Value::Seq(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        // Keys are unique in a mapping, and their order has no meaning.
        (Value::Map(a), Value::Map(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|a| b.iter().any(|b| a.key == b.key && same(&a.value, &b.value)))
        }
        _ => false,
    }
}

/// The lines of a file, each with its line break.
fn split(text: &str) -> Vec<(&str, &str)> {
    let mut start = 0;
    yaml::lines(text)
        .into_iter()
        .map(|line| {
            let rest = &text[start + line.len()..];
            let eol = if rest.starts_with("\r\n") {
                &rest[..2]
            } else {
                &rest[..rest.len().min(1)]
            };
            start += line.len() + eol.len();
            (line, eol)
        })
        .filter(|(line, eol)| !(line.is_empty() && eol.is_empty()))
        .collect()
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// Where a comment starts on a line: a `#` at the start or after a space, outside quotes.
fn comment_at(line: &str) -> Option<usize> {
    let mut quote = None;
    let mut before = ' ';
    let mut escaped = false;
    for (at, c) in line.char_indices() {
        match quote {
            Some('"') if escaped => escaped = false,
            Some('"') if c == '\\' => escaped = true,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '#' && before.is_whitespace() => return Some(at),
            // A quote opens a scalar only where a value can start, not inside a word.
            None if (c == '"' || c == '\'')
                && (before.is_whitespace() || "[{,".contains(before)) =>
            {
                quote = Some(c)
            }
            None => {}
        }
        before = c;
    }
    None
}

/// Whether a value starts on this line with `{` or `[`, or with another given mark.
fn starts_with_mark(line: &str, pos: Pos, marks: &[char]) -> bool {
    line.chars()
        .nth(pos.col - 1)
        .is_some_and(|c| marks.contains(&c))
}

/// Writes the change into the text: it replaces, removes, or adds the lines of one entry.
fn rewrite(text: &str, tree: &Node, expected: &Node, path: &[String]) -> Result<String, EditError> {
    let bom = if text.starts_with('\u{feff}') {
        "\u{feff}"
    } else {
        ""
    };
    let lines = split(yaml::strip_bom(text));
    let eol = lines
        .iter()
        .map(|(_, eol)| *eol)
        .find(|eol| !eol.is_empty())
        .unwrap_or("\n");

    // Walk down the block mappings as far as the path goes.
    let mut map = tree;
    let mut depth = 0;
    let (found, parent) = loop {
        let Value::Map(entries) = &map.value else {
            return Err(EditError::NotSafe);
        };
        let Some(found) = entries.iter().find(|e| e.key == path[depth]) else {
            break (None, map);
        };
        let block_map = matches!(&found.value.value, Value::Map(m) if !m.is_empty())
            && !starts_with_mark(lines[found.value.pos.line - 1].0, found.value.pos, &['{']);
        if depth + 1 == path.len() || !block_map {
            break (Some(found), map);
        }
        map = &found.value;
        depth += 1;
    };
    let key = &path[depth];
    let new = find(expected, &path[..=depth]);

    let mut before_next = false;
    let mut out: Vec<(String, &str)> = lines.iter().map(|(l, e)| (l.to_string(), *e)).collect();
    let (range, indent, style, comment) = match found {
        Some(found) => {
            let first = found.key_pos.line - 1;
            let indent = found.key_pos.col - 1;
            let header = lines[first].0;
            let block_scalar = matches!(found.value.value, Value::Scalar(_))
                && comment_at(header)
                    .map_or(header, |at| &header[..at])
                    .trim_end()
                    .trim_end_matches(['+', '-', '1', '2', '3', '4', '5', '6', '7', '8', '9'])
                    .ends_with(['|', '>']);
            let last = last_line(&lines, first, indent, block_scalar);
            if !block_scalar {
                if let Some(at) = (first + 1..=last).find(|&i| comment_at(lines[i].0).is_some()) {
                    return Err(EditError::Comment { line: at + 1 });
                }
            }
            let comment = comment_at(header).map(|at| {
                let spaces = header[..at].len() - header[..at].trim_end().len();
                header[at - spaces..].to_string()
            });
            let flow = starts_with_mark(
                lines[found.value.pos.line - 1].0,
                found.value.pos,
                &['{', '['],
            );
            let empty = match &found.value.value {
                Value::Map(m) => m.is_empty(),
                Value::Seq(s) => s.is_empty(),
                Value::Scalar(_) => true,
            };
            let style = match (empty, flow) {
                (true, _) => None,
                (false, flow) => Some(flow),
            };
            (first..last + 1, indent, style, comment)
        }
        None => {
            let Value::Map(siblings) = &parent.value else {
                return Err(EditError::NotSafe);
            };
            // A new top-level section goes in its usual place, above the comments of the next.
            let after = (depth == 0)
                .then(|| siblings.iter().find(|s| section(&s.key) > section(key)))
                .flatten();
            if let Some(next) = after {
                let mut at = next.key_pos.line - 1;
                while at > 0 && lines[at - 1].0.trim_start().starts_with('#') {
                    at -= 1;
                }
                before_next = true;
                (at..at, next.key_pos.col - 1, None, None)
            } else {
                let (indent, at) = match siblings.last() {
                    Some(sibling) => {
                        let indent = sibling.key_pos.col - 1;
                        let first = sibling.key_pos.line - 1;
                        (indent, last_line(&lines, first, indent, false) + 1)
                    }
                    None => (0, lines.len()),
                };
                (at..at, indent, None, None)
            }
        }
    };

    let mut added = Vec::new();
    if let Some(new) = new {
        write_entry(key, new, indent, style, &mut added);
        if let Some(comment) = &comment {
            added[0].push_str(comment);
        }
    }
    if before_next {
        added.push(String::new());
    }
    let removed_all = added.is_empty();
    let start = range.start;
    // A line before the new ones may be the last of the file, with no line break.
    if start > 0 && out.get(start - 1).is_some_and(|(_, e)| e.is_empty()) {
        out[start - 1].1 = eol;
    }
    let last_eol = if range.end >= lines.len() {
        lines.last().map_or(eol, |(_, e)| *e)
    } else {
        eol
    };
    let count = added.len();
    out.splice(
        range,
        added
            .into_iter()
            .enumerate()
            .map(|(i, line)| (line, if i + 1 == count { last_eol } else { eol })),
    );
    // Removing an entry between two blank lines would leave both.
    if removed_all
        && start > 0
        && out.get(start).is_some_and(|(l, _)| l.trim().is_empty())
        && out[start - 1].0.trim().is_empty()
    {
        out.remove(start);
    }
    Ok(std::iter::once(bom.to_string())
        .chain(out.into_iter().map(|(line, eol)| line + eol))
        .collect())
}

/// The place of a top-level key, as `lattice fmt` orders them.
fn section(key: &str) -> usize {
    const ORDER: [&str; 7] = [
        "name",
        "version",
        "description",
        "namespace",
        "imports",
        "enums",
        "classes",
    ];
    ORDER.iter().position(|k| *k == key).unwrap_or(ORDER.len())
}

/// The last line of the entry whose key is on line `first` at `indent`. Comments and blank lines
/// after the entry are not part of it.
fn last_line(lines: &[(&str, &str)], first: usize, indent: usize, block_scalar: bool) -> usize {
    let mut last = first;
    for (at, (line, _)) in lines.iter().enumerate().skip(first + 1) {
        let text = line.trim_start();
        if text.is_empty() || (text.starts_with('#') && !block_scalar) {
            continue;
        }
        let depth = indent_of(line);
        // A block list may start in the column of its key.
        let item = depth == indent && (text == "-" || text.starts_with("- "));
        if depth <= indent && !item {
            break;
        }
        last = at;
    }
    last
}

/// The lines of `key: value`. `flow` keeps the style the entry had; `None` picks one.
fn write_entry(key: &str, value: &Node, indent: usize, flow: Option<bool>, out: &mut Vec<String>) {
    let pad = " ".repeat(indent);
    let head = format!("{pad}{}:", text_value(key));
    if let Some(inline) = inline(value) {
        let short = head.chars().count() + inline.chars().count() < FLOW_WIDTH;
        let scalar_or_empty = matches!(value.value, Value::Scalar(_))
            || matches!(&value.value, Value::Map(m) if m.is_empty())
            || matches!(&value.value, Value::Seq(s) if s.is_empty());
        if scalar_or_empty || flow.unwrap_or(short) {
            out.push(format!("{head} {inline}"));
            return;
        }
    }
    out.push(head);
    match &value.value {
        Value::Map(entries) => {
            for e in entries {
                write_entry(&e.key, &e.value, indent + 2, None, out);
            }
        }
        Value::Seq(items) => {
            for item in items {
                let start = out.len();
                match &item.value {
                    Value::Map(entries) if !entries.is_empty() => {
                        for e in entries {
                            write_entry(&e.key, &e.value, indent + 4, None, out);
                        }
                    }
                    _ => out.push(format!(
                        "{}{}",
                        " ".repeat(indent + 4),
                        inline(item).unwrap_or_default()
                    )),
                }
                out[start].replace_range(indent + 2..indent + 4, "- ");
            }
        }
        Value::Scalar(_) => unreachable!("a scalar is always written inline"),
    }
}

/// The value on one line, if it can be: a scalar, or a list or mapping of scalars and short lists.
fn inline(value: &Node) -> Option<String> {
    fn flow(node: &Node, nested: bool) -> Option<String> {
        Some(match &node.value {
            Value::Scalar(scalar) => write_scalar(scalar, nested),
            Value::Seq(items) => {
                let items = items
                    .iter()
                    .map(|item| match item.value {
                        Value::Scalar(_) => flow(item, true),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()?;
                format!("[{}]", items.join(", "))
            }
            Value::Map(entries) => {
                let entries = entries
                    .iter()
                    .map(|e| match e.value.value {
                        Value::Map(_) => None,
                        _ => Some(format!("{}: {}", text_value(&e.key), flow(&e.value, true)?)),
                    })
                    .collect::<Option<Vec<_>>>()?;
                format!("{{{}}}", entries.join(", "))
            }
        })
    }
    flow(value, false)
}

fn write_scalar(scalar: &Scalar, in_flow: bool) -> String {
    let needs_quotes = scalar.quoted
        || scalar.text.contains('\n')
        || (in_flow && scalar.text.contains([',', '[', ']', '{', '}']));
    if needs_quotes {
        // A JSON string is a YAML double-quoted scalar.
        serde_json::Value::from(scalar.text.as_str()).to_string()
    } else {
        scalar.text.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SHOP: &str = "\
name: shop   # the project
version: 0.1.0

enums:
  OrderStatus:
    values: [pending, paid]

classes:
  # People who buy.
  Customer:
    description: A buyer.
    attributes:
      name:  {type: string, required: true}
      email: {type: string, unique: true}   # one per person

  Order:
    attributes:
      status: {type: OrderStatus, required: true}
    relations:
      customer: {to: Customer, required: true}
";

    fn path(text: &str) -> Vec<String> {
        text.split('.').map(str::to_string).collect()
    }

    fn set(text: &str, at: &str, value: serde_json::Value) -> Result<String, EditError> {
        apply(
            text,
            &Edit::Set {
                path: path(at),
                value,
            },
        )
    }

    fn remove(text: &str, at: &str) -> Result<String, EditError> {
        apply(text, &Edit::Remove { path: path(at) })
    }

    /// Asserts that only the given part of the text changed.
    fn swapped(edited: Result<String, EditError>, old: &str, new: &str) {
        assert!(SHOP.contains(old), "{old:?} is not in the fixture");
        assert_eq!(edited.unwrap(), SHOP.replacen(old, new, 1));
    }

    #[test]
    fn a_value_is_set_and_every_other_line_stays() {
        swapped(
            set(SHOP, "name", json!("store")),
            "name: shop",
            "name: store",
        );
        swapped(
            set(
                SHOP,
                "classes.Customer.description",
                json!("A person: any."),
            ),
            "description: A buyer.",
            "description: \"A person: any.\"",
        );
        swapped(
            set(
                SHOP,
                "enums.OrderStatus.values",
                json!(["pending", "paid", "shipped"]),
            ),
            "[pending, paid]",
            "[pending, paid, shipped]",
        );
    }

    #[test]
    fn an_entry_on_one_line_keeps_its_style_its_order_and_its_comment() {
        swapped(
            set(
                SHOP,
                "classes.Customer.attributes.email.required",
                json!(true),
            ),
            "email: {type: string, unique: true}",
            "email: {type: string, unique: true, required: true}",
        );
        swapped(
            remove(SHOP, "classes.Customer.attributes.name.required"),
            "name:  {type: string, required: true}",
            "name: {type: string}",
        );
    }

    #[test]
    fn new_entries_and_sections_are_added() {
        swapped(
            set(SHOP, "classes.Order.attributes.total", json!({"required": true, "type": "decimal"})),
            "      status: {type: OrderStatus, required: true}\n",
            "      status: {type: OrderStatus, required: true}\n      total: {type: decimal, required: true}\n",
        );
        swapped(
            set(
                SHOP,
                "classes.Customer.relations.friend",
                json!({"to": "Customer"}),
            ),
            "# one per person\n",
            "# one per person\n    relations:\n      friend: {to: Customer}\n",
        );
        let product = set(SHOP, "classes.Product", json!({})).unwrap();
        assert_eq!(product, format!("{SHOP}  Product: {{}}\n"));
        let grown = set(
            &product,
            "classes.Product.attributes.sku",
            json!({"type": "string"}),
        )
        .unwrap();
        assert!(
            grown.ends_with("  Product:\n    attributes:\n      sku: {type: string}\n"),
            "{grown}"
        );
    }

    #[test]
    fn a_list_is_rewritten_as_a_list() {
        let text = set(SHOP, "imports", json!([{"path": "core.yaml"}])).unwrap();
        assert!(
            text.contains("version: 0.1.0\n\nimports:\n  - path: core.yaml\n\nenums:\n"),
            "{text}"
        );
        let two = set(&text, "imports.1", json!({"path": "extra.yaml"})).unwrap();
        let none = remove(&remove(&two, "imports.1").unwrap(), "imports.0").unwrap();
        assert!(read(&none).is_ok());
    }

    #[test]
    fn removing_leaves_no_empty_section() {
        swapped(
            remove(SHOP, "classes.Order.relations.customer"),
            "    relations:\n      customer: {to: Customer, required: true}\n",
            "",
        );
        let bare = remove(
            &remove(SHOP, "classes.Order.relations.customer").unwrap(),
            "classes.Order.attributes.status",
        )
        .unwrap();
        assert!(bare.ends_with("  Order:\n    attributes: {}\n"), "{bare}");
    }

    #[test]
    fn line_breaks_and_the_byte_order_mark_are_kept() {
        let windows = format!("\u{feff}{}", SHOP.replace('\n', "\r\n"));
        let edited = set(&windows, "classes.Order.description", json!("A purchase.")).unwrap();
        assert!(edited.starts_with('\u{feff}'));
        assert_eq!(edited.matches('\n').count(), edited.matches("\r\n").count());
    }

    #[test]
    fn a_change_that_would_lose_a_comment_is_refused() {
        assert!(matches!(
            set(SHOP, "classes.Customer", json!({})),
            Err(EditError::Comment { .. })
        ));
    }

    #[test]
    fn a_key_or_a_word_is_swapped_where_it_stands() {
        let renamed = |at: &str, to: &str| {
            apply(
                SHOP,
                &Edit::Rename {
                    path: path(at),
                    to: to.to_string(),
                },
            )
        };
        swapped(
            renamed("classes.Customer", "Client"),
            "  Customer:",
            "  Client:",
        );
        swapped(
            renamed("classes.Customer.attributes.email", "mail"),
            "      email: {",
            "      mail: {",
        );
        swapped(
            set(SHOP, "classes.Order.relations.customer.to", json!("Client")),
            "{to: Customer,",
            "{to: Client,",
        );
        swapped(
            set(SHOP, "enums.OrderStatus.values.1", json!("settled")),
            "paid]",
            "settled]",
        );
        assert!(renamed("classes.Customer", "Order").is_err());
    }

    #[test]
    fn what_is_not_there_and_null_are_refused() {
        assert!(matches!(
            remove(SHOP, "classes.Nobody"),
            Err(EditError::Missing(_))
        ));
        assert!(matches!(
            set(SHOP, "name", json!(null)),
            Err(EditError::Invalid(_))
        ));
        assert!(matches!(
            set("[", "name", json!("x")),
            Err(EditError::Unreadable(_))
        ));
    }
}
