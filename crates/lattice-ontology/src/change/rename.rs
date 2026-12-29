//! Renaming a class, attribute, relation, metric, enum, or enum value, together with everything that uses
//! the old name: the design, `mappings.yaml`, `tables.yaml`, the record logs, the questions, and `imports.json`.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{
    answers, breaking, check_design, fail, read_optional, suite, text_error, ChangeError, Plan,
    Writes,
};
use crate::edit::{self, Edit};
use crate::names::{is_camel_case, is_reserved, is_snake_case};
use crate::records::{
    check_data, class_is_or_subclass, class_log_name, class_log_names, parse_filter, parse_sort,
    replay, Question, QuestionSuite, Replay, QUESTION_FILE,
};
use crate::report::{load_file_with, Beside};
use crate::schema::{Class, Schema};

const IMPORT_LIST: &str = "imports.json";

#[derive(Debug, Clone, Copy)]
enum Term<'a> {
    Class(&'a str),
    Attribute(&'a str, &'a str),
    Relation(&'a str, &'a str),
    Metric(&'a str, &'a str),
    Enum(&'a str),
    EnumValue(&'a str, &'a str),
}

fn term(path: &[String]) -> Result<Term<'_>, ChangeError> {
    let parts: Vec<&str> = path.iter().map(String::as_str).collect();
    Ok(match parts[..] {
        ["classes", class] => Term::Class(class),
        ["classes", class, "attributes", name] => Term::Attribute(class, name),
        ["classes", class, "relations", name] => Term::Relation(class, name),
        ["classes", class, "metrics", name] => Term::Metric(class, name),
        ["enums", name] => Term::Enum(name),
        ["enums", name, "values", value] => Term::EnumValue(name, value),
        _ => {
            return fail(
                "only a class, attribute, relation, metric, enum, or enum value can be renamed",
            )
        }
    })
}

fn class<'a>(schema: &'a Schema, name: &str) -> Option<&'a Class> {
    schema.classes.iter().find(|c| c.name.value == name)
}

fn has_member(class: &Class, name: &str) -> bool {
    class.attributes.iter().any(|a| a.name.value == name)
        || class.relations.iter().any(|r| r.name.value == name)
        || class.metrics.iter().any(|m| m.name.value == name)
}

/// The attribute or relation target of `name` on a class, its own or inherited.
fn member_type(schema: &Schema, owner: &str, name: &str) -> (Option<String>, Option<String>) {
    let Ok(info) = crate::query::class(schema, owner) else {
        return (None, None);
    };
    (
        info.attributes
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.ty.clone()),
        info.relations
            .iter()
            .find(|r| r.name == name)
            .map(|r| r.target.clone()),
    )
}

/// Rewords the parts of a text between `sign`, and keeps the spaces around them.
fn each_part(text: &str, sign: char, reword: impl Fn(&str) -> String) -> String {
    let parts = text.split(sign).map(|part| {
        let start = part.len() - part.trim_start().len();
        let end = part.trim_end().len().max(start);
        format!(
            "{}{}{}",
            &part[..start],
            reword(&part[start..end]),
            &part[end..]
        )
    });
    parts.collect::<Vec<_>>().join(&sign.to_string())
}

struct Rename<'a> {
    old: &'a Schema,
    term: Term<'a>,
    to: &'a str,
}

impl Rename<'_> {
    /// Whether the member being renamed is meant on records of `name`: the class that declares it,
    /// a subclass, or, in a question, an ancestor that has no member of that name itself.
    fn concerns(&self, name: &str) -> bool {
        match self.term {
            Term::Attribute(owner, member)
            | Term::Relation(owner, member)
            | Term::Metric(owner, member) => {
                class_is_or_subclass(self.old, name, owner)
                    || (class_is_or_subclass(self.old, owner, name)
                        && class(self.old, name).is_some_and(|c| !has_member(c, member)))
            }
            _ => false,
        }
    }

    fn class_name(&self, name: &mut String) {
        if let Term::Class(old) = self.term {
            if name == old {
                *name = self.to.to_string();
            }
        }
    }

    /// The new name of an attribute of records of `owner`.
    fn attribute<'b>(&'b self, owner: &str, name: &'b str) -> &'b str {
        match self.term {
            Term::Attribute(_, old) if name == old && self.concerns(owner) => self.to,
            _ => name,
        }
    }

    fn relation<'b>(&'b self, owner: &str, name: &'b str) -> &'b str {
        match self.term {
            Term::Relation(_, old) if name == old && self.concerns(owner) => self.to,
            _ => name,
        }
    }

    /// The class and attribute at the end of a path such as `customer.name`.
    fn end_of<'b>(&self, owner: &str, path: &'b str) -> (String, &'b str) {
        let mut owner = owner.to_string();
        let mut rest = path;
        while let Some((relation, next)) = rest.split_once('.') {
            owner = member_type(self.old, &owner, relation)
                .1
                .unwrap_or_default();
            rest = next;
        }
        (owner, rest)
    }

    /// The new wording of a path such as `customer.name`.
    fn path(&self, owner: &str, path: &str) -> String {
        match path.split_once('.') {
            // A filter such as `customer is missing` ends at a relation.
            None => self
                .attribute(owner, self.relation(owner, path))
                .to_string(),
            Some((relation, rest)) => {
                let target = member_type(self.old, owner, relation).1.unwrap_or_default();
                format!(
                    "{}.{}",
                    self.relation(owner, relation),
                    self.path(&target, rest)
                )
            }
        }
    }

    /// `sum:items.price`, `count`, or the name of a metric, or two of these as in `revenue / count`.
    fn total(&self, owner: &str, total: &str) -> String {
        each_part(total, '/', |part| match part.split_once(':') {
            Some((function, path)) => {
                let path = each_part(path, '*', |path| self.path(owner, path));
                format!("{function}:{path}")
            }
            None => match self.term {
                Term::Metric(_, old) if part == old && self.concerns(owner) => self.to,
                _ => part,
            }
            .to_string(),
        })
    }

    /// `status=pending`, or `customer.name~Ada`. One that names nothing renamed is left as it is.
    fn filter(&self, owner: &str, filter: &str) -> String {
        let Ok(old) = parse_filter(filter) else {
            return filter.to_string();
        };
        let mut new = old.clone();
        let (end, field) = self.end_of(owner, &old.field);
        for text in &mut new.values {
            let mut value = Value::from(text.as_str());
            self.value(&end, field, &mut value);
            *text = value.as_str().unwrap_or_default().to_string();
        }
        new.field = self.path(owner, &old.field);
        if new == old {
            filter.to_string()
        } else {
            new.to_string()
        }
    }

    /// `customer.name`, or `placed_at:month`.
    fn group(&self, owner: &str, group: &str) -> String {
        match group.split_once(':') {
            Some((path, part)) => format!("{}:{part}", self.path(owner, path)),
            None => self.path(owner, group),
        }
    }

    /// Renames an enum value held by the attribute `name` of `owner`, alone or in a list.
    fn value(&self, owner: &str, name: &str, value: &mut Value) {
        let Term::EnumValue(enum_name, old) = self.term else {
            return;
        };
        if member_type(self.old, owner, name).0.as_deref() != Some(enum_name) {
            return;
        }
        let items = match value {
            Value::Array(items) => items.iter_mut().collect(),
            value => vec![value],
        };
        for item in items {
            if item.as_str() == Some(old) {
                *item = Value::from(self.to);
            }
        }
    }

    /// Renames the keys of an `attrs` object, and the enum values in it.
    fn attributes(
        &self,
        owner: &str,
        attrs: &mut serde_json::Map<String, Value>,
    ) -> Result<(), ChangeError> {
        for (name, mut value) in std::mem::take(attrs) {
            self.value(owner, &name, &mut value);
            let new = self.attribute(owner, &name).to_string();
            if attrs.insert(new.clone(), value).is_some() {
                return fail(format!("a record of '{owner}' already has '{new}'"));
            }
        }
        Ok(())
    }

    /// One line of the log of `owner`. `None` when nothing in it is renamed.
    fn record_line(&self, owner: &str, line: &str) -> Result<Option<String>, ChangeError> {
        let before: Value = serde_json::from_str(line).map_err(text_error)?;
        let mut record = before.clone();
        let Some(fields) = record.as_object_mut() else {
            return Ok(None);
        };
        if let Some(Value::String(name)) = fields.get_mut("class") {
            self.class_name(name);
        }
        if let Some(Value::Object(attrs)) = fields.get_mut("attrs") {
            self.attributes(owner, attrs)?;
        }
        if let Some(Value::Array(names)) = fields.get_mut("unset") {
            for name in names {
                if let Some(old) = name.as_str() {
                    *name = Value::from(self.attribute(owner, old));
                }
            }
        }
        if let Some(Value::String(name)) = fields.get_mut("relation") {
            *name = self.relation(owner, name).to_string();
        }
        if record == before {
            Ok(None)
        } else {
            serde_json::to_string(&record).map(Some).map_err(text_error)
        }
    }

    fn log(&self, owner: &str, text: &str) -> Result<String, ChangeError> {
        let mut out = String::with_capacity(text.len());
        for piece in text.split_inclusive('\n') {
            let line = piece.trim_end_matches(['\r', '\n']);
            let ending = &piece[line.len()..];
            let body = line.trim_start_matches('\u{feff}');
            match (!body.trim().is_empty())
                .then(|| self.record_line(owner, body))
                .transpose()?
                .flatten()
            {
                Some(new) => out.push_str(&new),
                None => out.push_str(line),
            }
            out.push_str(ending);
        }
        Ok(out)
    }

    /// An expected row of a question. `declared` is the class the query or relation names.
    fn row(&self, declared: &str, row: &mut Value) -> Result<(), ChangeError> {
        let Some(fields) = row.as_object_mut() else {
            return Ok(());
        };
        let owner = fields
            .get("class")
            .and_then(Value::as_str)
            .unwrap_or(declared)
            .to_string();
        if let Some(Value::String(name)) = fields.get_mut("class") {
            self.class_name(name);
        }
        if let Some(Value::Object(attrs)) = fields.get_mut("attrs") {
            self.attributes(&owner, attrs)?;
        }
        if let Some(Value::Object(group)) = fields.get_mut("group") {
            for (name, mut value) in std::mem::take(group) {
                let path = name.split(':').next().unwrap_or_default();
                let (end, attribute) = self.end_of(&owner, path);
                self.value(&end, attribute, &mut value);
                group.insert(self.group(&owner, &name), value);
            }
        }
        if let Some(Value::Object(totals)) = fields.get_mut("totals") {
            for (name, value) in std::mem::take(totals) {
                totals.insert(self.total(&owner, &name), value);
            }
        }
        if let Some(Value::Object(followed)) = fields.get_mut("followed") {
            for (relation, mut rows) in std::mem::take(followed) {
                if let (Some(target), Value::Array(rows)) =
                    (member_type(self.old, &owner, &relation).1, &mut rows)
                {
                    for row in rows {
                        self.row(&target, row)?;
                    }
                }
                followed.insert(self.relation(&owner, &relation).to_string(), rows);
            }
        }
        Ok(())
    }

    fn question(&self, question: &mut Question) -> Result<(), ChangeError> {
        let owner = question.query.class.clone();
        self.class_name(&mut question.query.class);
        let query = &mut question.query;
        for filter in query.filters.iter_mut().chain(&mut query.then_where) {
            *filter = self.filter(&owner, filter);
        }
        for field in query.latest.iter_mut().chain(&mut query.for_each) {
            *field = self.group(&owner, field);
        }
        for relation in &mut question.query.follow {
            *relation = self.relation(&owner, relation).to_string();
        }
        let totals = question.query.totals.clone();
        let column = |name: &str| {
            if totals.iter().any(|total| total.trim() == name) {
                self.total(&owner, name)
            } else {
                self.group(&owner, name)
            }
        };
        for having in &mut question.query.having {
            let Ok(mut filter) = parse_filter(having) else {
                continue;
            };
            let field = column(&filter.field);
            let is_total = totals.iter().any(|total| total.trim() == filter.field);
            if !is_total && !filter.field.contains(':') {
                // A group of an enum can also have a renamed value.
                *having = self.filter(&owner, having);
            } else if field != filter.field {
                filter.field = field;
                *having = filter.to_string();
            }
        }
        if let Some(counted) = &mut question.query.count_groups {
            *counted = self.group(&owner, counted);
        }
        for sort in &mut question.query.sort {
            let (name, _) = parse_sort(sort);
            let order = &sort.trim()[name.len()..];
            *sort = format!("{}{order}", column(name));
        }
        for total in &mut question.query.totals {
            *total = self.total(&owner, total);
        }
        for group in &mut question.query.group_by {
            *group = self.group(&owner, group);
        }
        for row in &mut question.expected {
            self.row(&owner, row)?;
        }
        Ok(())
    }

    /// The entries of `imports.json` that load the renamed thing.
    fn imports(&self, text: &str) -> Result<Option<String>, ChangeError> {
        let before: Value = serde_json::from_str(text)
            .map_err(|error| ChangeError(format!("{IMPORT_LIST}: {error}")))?;
        let mut list = before.clone();
        for entry in list["imports"].as_array_mut().into_iter().flatten() {
            let owner = entry["as"].as_str().unwrap_or_default().to_string();
            if let Term::Class(old) = self.term {
                if owner == old {
                    entry["as"] = Value::from(self.to);
                }
            }
            if let Some(Value::Object(map)) = entry.get_mut("map") {
                for target in map.values_mut() {
                    if let Some(old) = target.as_str() {
                        let new = self.attribute(&owner, self.relation(&owner, old));
                        *target = Value::from(new);
                    }
                }
            }
        }
        if list == before {
            return Ok(None);
        }
        let text = serde_json::to_string_pretty(&list).map_err(text_error)?;
        Ok(Some(text + "\n"))
    }

    /// The parts of the design that refer to the old name, then the name itself.
    fn design(&self, path: &[String], ontology: &str) -> Result<String, ChangeError> {
        let mut edits = Vec::new();
        for class in &self.old.classes {
            let owner = class.name.value.as_str();
            for metric in &class.metrics {
                let mut reword = |parts: &[&str], old: &str, new: String| {
                    if new != old {
                        let at = ["classes", owner, "metrics", &metric.name.value];
                        edits.push(Edit::Set {
                            path: at
                                .iter()
                                .chain(parts)
                                .map(|part| part.to_string())
                                .collect(),
                            value: Value::from(new),
                        });
                    }
                };
                if let Some(total) = metric.total.as_ref().map(|text| text.value.trim()) {
                    reword(&["total"], total, self.total(owner, total));
                }
                for (index, filter) in metric.filters.iter().enumerate() {
                    let new = self.filter(owner, &filter.value);
                    // The same filter with other spaces is left as it was written.
                    if new.replace(' ', "") != filter.value.replace(' ', "") {
                        reword(&["where", &index.to_string()], &filter.value, new);
                    }
                }
            }
        }
        let mut set = |parts: &[&str]| {
            edits.push(Edit::Set {
                path: parts.iter().map(|part| part.to_string()).collect(),
                value: Value::from(self.to),
            });
        };
        for class in &self.old.classes {
            let name = class.name.value.as_str();
            match self.term {
                Term::Class(old) => {
                    for relation in &class.relations {
                        if relation.to.as_ref().is_some_and(|to| to.value == old) {
                            set(&["classes", name, "relations", &relation.name.value, "to"]);
                        }
                    }
                    if class
                        .is_a
                        .as_ref()
                        .is_some_and(|parent| parent.value == old)
                    {
                        set(&["classes", name, "is_a"]);
                    }
                }
                Term::Enum(old) => {
                    for attribute in &class.attributes {
                        if attribute.ty.as_ref().is_some_and(|ty| ty.value == old) {
                            set(&["classes", name, "attributes", &attribute.name.value, "type"]);
                        }
                    }
                }
                _ => {}
            }
        }
        let definition = match self.term {
            Term::EnumValue(enum_name, value) => {
                let found = self
                    .old
                    .enums
                    .iter()
                    .find(|e| e.name.value == enum_name)
                    .and_then(|e| e.values.iter().position(|v| v.name.value == value));
                let Some(index) = found else {
                    return fail(format!("'{enum_name}' has no value '{value}'"));
                };
                let index = index.to_string();
                let mut at = vec![
                    "enums".to_string(),
                    enum_name.to_string(),
                    "values".to_string(),
                    index,
                ];
                // A value is written as a word, or as a mapping with a `name`.
                let as_word = Edit::Set {
                    path: at.clone(),
                    value: Value::from(self.to),
                };
                at.push("name".to_string());
                let tree = crate::yaml::read(ontology).ok().flatten();
                let is_map = tree.is_some_and(|tree| edit::find_mapping(&tree, &at[..4]));
                if is_map {
                    Edit::Set {
                        path: at,
                        value: Value::from(self.to),
                    }
                } else {
                    as_word
                }
            }
            _ => Edit::Rename {
                path: path.to_vec(),
                to: self.to.to_string(),
            },
        };
        edits.push(definition);
        let mut text = ontology.to_string();
        for change in &edits {
            text = edit::apply(&text, change).map_err(text_error)?;
        }
        Ok(text)
    }

    /// The new name of one end of a mapping.
    fn mapped(&self, end: &str) -> Option<String> {
        let to = self.to;
        match self.term {
            Term::Class(old) | Term::Enum(old) => {
                if end == old {
                    return Some(to.to_string());
                }
                let rest = end.strip_prefix(old)?.strip_prefix('.')?;
                Some(format!("{to}.{rest}"))
            }
            Term::Attribute(_, old) | Term::Relation(_, old) => {
                let (owner, member) = end.split_once('.')?;
                (member == old && self.concerns(owner)).then(|| format!("{owner}.{to}"))
            }
            Term::EnumValue(enum_name, value) => {
                (end == format!("{enum_name}.{value}")).then(|| format!("{enum_name}.{to}"))
            }
            Term::Metric(..) => None,
        }
    }

    fn mappings(&self, text: &str) -> Result<String, ChangeError> {
        let mut out = text.to_string();
        for (index, mapping) in self.old.mappings.iter().enumerate() {
            for (key, end) in [("from", &mapping.from), ("to", &mapping.to)] {
                if let Some(new) = self.mapped(&end.value) {
                    let change = Edit::Set {
                        path: vec!["mappings".to_string(), index.to_string(), key.to_string()],
                        value: Value::from(new),
                    };
                    out = edit::apply(&out, &change).map_err(text_error)?;
                }
            }
        }
        Ok(out)
    }

    /// `tables.yaml` with the new name, and the same tables and columns as before.
    fn tables(&self, text: &str) -> Result<String, ChangeError> {
        let mut edits = Vec::new();
        for class in &self.old.classes {
            let name = class.name.value.as_str();
            let Some(table) = &class.table else {
                continue;
            };
            let path = |parts: &[&str]| {
                let start = ["tables", name];
                let parts = start.iter().chain(parts).map(|part| part.to_string());
                parts.collect::<Vec<_>>()
            };
            match self.term {
                Term::Class(old) if old == name => edits.push(Edit::Rename {
                    path: path(&[]),
                    to: self.to.to_string(),
                }),
                Term::Attribute(owner, old) | Term::Relation(owner, old)
                    if class_is_or_subclass(self.old, name, owner) =>
                {
                    let key = if table.link_table(old).is_some() {
                        "links"
                    } else {
                        "columns"
                    };
                    if key == "links" || table.columns.iter().any(|(item, _)| item.value == old) {
                        edits.push(Edit::Rename {
                            path: path(&[key, old]),
                            to: self.to.to_string(),
                        });
                    } else if !crate::query::class(self.old, name)
                        .is_ok_and(|info| info.relations.iter().any(|r| r.name == old && r.many))
                    {
                        // Its column had the old name without saying so.
                        edits.push(Edit::Set {
                            path: path(&[key, self.to]),
                            value: Value::from(old),
                        });
                    }
                }
                _ => {}
            }
        }
        edits.iter().try_fold(text.to_string(), |text, change| {
            edit::apply(&text, change).map_err(|error| ChangeError(format!("tables.yaml: {error}")))
        })
    }

    /// A member may not be renamed onto a name its class family has, nor when it is redeclared.
    fn check_member(&self) -> Result<(), ChangeError> {
        let (Term::Attribute(owner, member)
        | Term::Relation(owner, member)
        | Term::Metric(owner, member)) = self.term
        else {
            return Ok(());
        };
        for other in &self.old.classes {
            let name = &other.name.value;
            if !class_is_or_subclass(self.old, name, owner)
                && !class_is_or_subclass(self.old, owner, name)
            {
                continue;
            }
            if has_member(other, self.to) {
                return fail(format!("'{name}' already has '{}'", self.to));
            }
            if name != owner && has_member(other, member) {
                return fail(format!(
                    "'{member}' is declared by both '{owner}' and '{name}', so rename it by hand"
                ));
            }
        }
        Ok(())
    }
}

/// Every log of the design, by class.
fn replay_all(
    schema: &Schema,
    logs: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, Replay>, ChangeError> {
    let names = class_log_names(schema).map_err(text_error)?;
    names
        .into_iter()
        .map(|(class, file)| {
            let text = logs.get(&file).map_or("", String::as_str);
            let state =
                replay(Cursor::new(text.as_bytes()), &class, schema, None).map_err(text_error)?;
            Ok((class, state))
        })
        .collect()
}

pub(super) fn plan(
    project_dir: &Path,
    path: &[String],
    to: &str,
    base: String,
) -> Result<Plan, ChangeError> {
    let ontology_path = project_dir.join("ontology.yaml");
    let Some(ontology) = read_optional(&ontology_path)? else {
        return fail("there is no ontology.yaml in this folder");
    };
    let mappings = read_optional(&project_dir.join("mappings.yaml"))?;
    let tables = read_optional(&project_dir.join("tables.yaml"))?;
    let questions = read_optional(&project_dir.join(QUESTION_FILE))?;
    let imports = read_optional(&project_dir.join(IMPORT_LIST))?;

    let before = load_file_with(&ontology_path, ontology.as_bytes(), Beside::default());
    let Some(old) = before
        .schema
        .as_ref()
        .filter(|_| !before.report.has_errors())
    else {
        return fail("fix the errors in the design before renaming anything");
    };
    let rename = Rename {
        old,
        term: term(path)?,
        to,
    };
    let allowed = match rename.term {
        Term::Class(_) | Term::Enum(_) => is_camel_case(to),
        Term::Attribute(..) | Term::Relation(..) | Term::Metric(..) => {
            is_snake_case(to) && !is_reserved(to)
        }
        Term::EnumValue(..) => !to.trim().is_empty(),
    };
    if !allowed {
        return fail(format!(
            "'{to}' cannot be used: classes and enums are CamelCase, such as CustomerOrder, and \
             attributes, relations, and metrics are lowercase, such as placed_at"
        ));
    }
    rename.check_member()?;

    let new_ontology = rename.design(path, &ontology)?;
    let new_mappings = mappings
        .as_deref()
        .map(|t| rename.mappings(t))
        .transpose()?;
    let new_tables = tables.as_deref().map(|t| rename.tables(t)).transpose()?;
    let after = load_file_with(
        &ontology_path,
        new_ontology.as_bytes(),
        Beside {
            mappings: new_mappings.as_deref(),
            tables: new_tables.as_deref(),
        },
    );
    check_design(&after, false)?;
    let Some(schema) = after.schema.as_ref() else {
        return fail("the design would have errors");
    };

    // Records, by log file. A renamed class moves to another file.
    let data = project_dir.join("data");
    let mut old_logs = BTreeMap::new();
    let mut new_logs = BTreeMap::new();
    let mut writes = Writes::default();
    let mut removes: Vec<PathBuf> = Vec::new();
    for (class, file) in class_log_names(old).map_err(text_error)? {
        let Some(text) = read_optional(&data.join(&file))? else {
            continue;
        };
        let mut new_class = class.clone();
        rename.class_name(&mut new_class);
        let new_file = class_log_name(&new_class).map_err(text_error)?;
        let new_text = rename.log(&class, &text)?;
        old_logs.insert(file.clone(), text.clone());
        if new_file != file {
            if data.join(&new_file).exists() {
                return fail(format!("data/{new_file} already exists"));
            }
            writes.add(
                data.join(&new_file),
                format!("data/{file} → data/{new_file}"),
                "",
                new_text.clone(),
            );
            removes.push(data.join(&file));
        } else {
            writes.add(
                data.join(&file),
                format!("data/{file}"),
                &text,
                new_text.clone(),
            );
        }
        new_logs.insert(new_file, new_text);
    }

    let new_questions = match questions.as_deref() {
        None => None,
        Some(text) => {
            let mut list = suite(Some(text))?;
            let unchanged = serde_json::to_value(&list).map_err(text_error)?;
            for question in &mut list {
                rename.question(question)?;
            }
            if serde_json::to_value(&list).map_err(text_error)? == unchanged {
                None
            } else {
                let suite = QuestionSuite { questions: list };
                let text = serde_json::to_string_pretty(&suite).map_err(text_error)?;
                Some(text + "\n")
            }
        }
    };
    let new_imports = imports
        .as_deref()
        .map(|text| rename.imports(text))
        .transpose()?
        .flatten();

    // Nothing that worked before may stop working.
    let old_records = replay_all(old, &old_logs)?;
    let records = replay_all(schema, &new_logs)?;
    let findings = check_data(schema, &records).errors;
    if findings.len() > check_data(old, &old_records).errors.len() {
        return fail(format!(
            "some records would no longer fit the design: {}",
            findings.join("; ")
        ));
    }
    let old_answers = answers(old, &old_records, suite(questions.as_deref())?);
    let new_answers = answers(
        schema,
        &records,
        suite(new_questions.as_deref().or(questions.as_deref()))?,
    );
    for (((text, _), was), (_, is)) in old_answers.into_iter().zip(new_answers) {
        if was.is_ok() && (is.is_err() || (was == Ok(true) && is != Ok(true))) {
            return fail(format!("the question \"{text}\" would stop working"));
        }
    }

    let mut notes = Vec::new();
    writes.add_front(ontology_path, "ontology.yaml", &ontology, new_ontology);
    if let (Some(old), Some(new)) = (mappings.as_deref(), new_mappings) {
        writes.add(
            project_dir.join("mappings.yaml"),
            "mappings.yaml".to_string(),
            old,
            new,
        );
    }
    if let (Some(old), Some(new)) = (tables.as_deref(), new_tables) {
        writes.add(
            project_dir.join("tables.yaml"),
            "tables.yaml".to_string(),
            old,
            new,
        );
    }
    if let (Some(old), Some(new)) = (questions.as_deref(), new_questions) {
        writes.add(
            project_dir.join(QUESTION_FILE),
            QUESTION_FILE.to_string(),
            old,
            new,
        );
    }
    if let (Some(old), Some(new)) = (imports.as_deref(), new_imports) {
        writes.add(
            project_dir.join(IMPORT_LIST),
            IMPORT_LIST.to_string(),
            old,
            new,
        );
    }
    if imports.is_some() {
        notes.push(
            "imports.json reads columns by name. If a source file still has the old column name, \
             add a \"map\" entry for it."
                .to_string(),
        );
    }
    notes.push("The old name is also rewritten in the record history.".to_string());
    writes.plan(
        base,
        removes,
        Vec::new(),
        Vec::new(),
        breaking(Some(old), schema),
        notes,
    )
}
