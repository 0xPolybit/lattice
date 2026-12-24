//! `lattice diff`: compares two versions of a design, and sorts each change into breaking,
//! additive, or cosmetic (docs/ci.md).
//!
//! A breaking change can make a record, or a program that uses the old design, fail. An additive
//! change only adds something that old records and programs can ignore. A cosmetic change alters
//! words, not meaning. Terms with stable IRIs are paired across renames; dropping or changing an
//! identity is breaking.

use std::cmp::Ordering;

use crate::query::metric_info;
use crate::schema::{
    Attribute, Class, Mapping, Metric, Number, Relation, Reviewed, Schema, Spanned, Text,
};

/// How a change affects the people and programs that use the design.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Breaking,
    Additive,
    Cosmetic,
}

impl Category {
    /// The word that is printed for this category.
    pub fn label(self) -> &'static str {
        match self {
            Category::Breaking => "breaking",
            Category::Additive => "additive",
            Category::Cosmetic => "cosmetic",
        }
    }
}

/// One difference between the old design and the new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub category: Category,
    /// Where the change is: the package, an enum, a class, or `Class.member`.
    pub location: String,
    pub message: String,
}

/// Every difference from `old` to `new`, in the order of the new design. Removed items come last
/// in their section.
pub fn compare(old: &Schema, new: &Schema) -> Vec<Change> {
    let mut changes = Vec::new();
    package_changes(old, new, &mut changes);
    enum_changes(old, new, &mut changes);
    class_changes(old, new, &mut changes);
    mapping_changes(old, new, &mut changes);
    changes
}

/// The changes, one per line, with a summary line at the end. A design with no change says so.
pub fn render(changes: &[Change]) -> String {
    if changes.is_empty() {
        return "No changes.\n".to_string();
    }
    let width = changes
        .iter()
        .map(|change| change.location.chars().count())
        .max()
        .unwrap_or(0);
    let mut out = String::new();
    for change in changes {
        out.push_str(&format!(
            "{:<9} {:<width$}  {}\n",
            change.category.label(),
            change.location,
            change.message
        ));
    }
    let count = |category: Category| {
        changes
            .iter()
            .filter(|change| change.category == category)
            .count()
    };
    let total = changes.len();
    out.push_str(&format!(
        "{total} change{}: {} breaking, {} additive, {} cosmetic\n",
        if total == 1 { "" } else { "s" },
        count(Category::Breaking),
        count(Category::Additive),
        count(Category::Cosmetic),
    ));
    out
}

fn push(out: &mut Vec<Change>, category: Category, location: &str, message: impl Into<String>) {
    out.push(Change {
        category,
        location: location.to_string(),
        message: message.into(),
    });
}

fn package_changes(old: &Schema, new: &Schema, out: &mut Vec<Change>) {
    let location = new
        .name
        .as_ref()
        .or(old.name.as_ref())
        .map_or_else(|| "(package)".to_string(), |name| name.value.clone());
    if let (Some(before), Some(after)) = (&old.name, &new.name) {
        if before.value != after.value {
            push(
                out,
                Category::Breaking,
                &location,
                format!(
                    "package name changed from {} to {}",
                    before.value, after.value
                ),
            );
        }
    }
    match (&old.namespace, &new.namespace) {
        (Some(_), None) => push(out, Category::Breaking, &location, "namespace removed"),
        (None, Some(after)) => push(
            out,
            Category::Additive,
            &location,
            format!("namespace added: {}", after.value),
        ),
        (Some(before), Some(after)) if before.value != after.value => push(
            out,
            Category::Breaking,
            &location,
            format!("namespace changed from {} to {}", before.value, after.value),
        ),
        _ => {}
    }
    import_changes(old, new, &location, out);
    cosmetic_text(
        out,
        &location,
        "description",
        old.description.as_ref(),
        new.description.as_ref(),
    );
}

/// Imports name a local ontology path, a pinned Git file, or a package and version range. A removed
/// import is breaking; changing a package range or a Git revision is breaking because compatibility
/// is not calculated here.
fn import_changes(old: &Schema, new: &Schema, location: &str, out: &mut Vec<Change>) {
    for after in &new.imports {
        let key = import_key(after);
        match old.imports.iter().find(|i| import_key(i) == key) {
            None => {
                let description = format!("import added: {}", import_description(after));
                push(out, Category::Additive, location, description);
            }
            Some(before) => {
                let package_version_changed =
                    text_value_of(&before.version) != text_value_of(&after.version);
                let range_changed = text_value_of(&before.range) != text_value_of(&after.range);
                let rev_changed = text_value_of(&before.rev) != text_value_of(&after.rev);
                if range_changed || package_version_changed || rev_changed {
                    let description = match (&before.version, &after.version) {
                        (Some(old), Some(new)) if old.value != new.value => format!(
                            "import {} version changed from {} to {}",
                            after.name.value, old.value, new.value
                        ),
                        _ => match (&before.range, &after.range) {
                            (Some(old), Some(new)) if old.value != new.value => format!(
                                "import {} range changed from {} to {}",
                                after.name.value, old.value, new.value
                            ),
                            _ => format!(
                                "import dependency changed: {} -> {}",
                                import_description(before),
                                import_description(after)
                            ),
                        },
                    };
                    push(out, Category::Breaking, location, description);
                }
            }
        }
    }
    for before in &old.imports {
        let key = import_key(before);
        if !new.imports.iter().any(|i| import_key(i) == key) {
            push(
                out,
                Category::Breaking,
                location,
                format!("import removed: {}", before.name.value),
            );
        }
    }
}

fn text_value_of(text: &Option<Text>) -> Option<&str> {
    text.as_ref().map(|value| value.value.as_str())
}

/// How two imports name the same dependency: a local path, a repository file, or a package and its
/// ecosystem.
fn import_key(import: &crate::schema::Import) -> String {
    if let Some(git) = &import.git {
        format!("git:{}:{}", git.value, import.name.value)
    } else if let (Some(ecosystem), Some(_)) = (&import.ecosystem, &import.version) {
        format!("package:{}:{}", ecosystem.value, import.name.value)
    } else if import.range.is_some() {
        format!("package:{}", import.name.value)
    } else {
        format!("local:{}", import.name.value)
    }
}

fn import_description(import: &crate::schema::Import) -> String {
    if let Some(git) = &import.git {
        let rev = import.rev.as_ref().map_or("", |rev| rev.value.as_str());
        return format!("git {} at {} path {}", git.value, rev, import.name.value);
    }
    if let (Some(ecosystem), Some(version)) = (&import.ecosystem, &import.version) {
        return format!(
            "package {} ({}) version {}",
            import.name.value, ecosystem.value, version.value
        );
    }
    match &import.range {
        Some(range) => format!("{} {}", import.name.value, range.value),
        None => format!("local path {}", import.name.value),
    }
}

fn enum_changes(old: &Schema, new: &Schema, out: &mut Vec<Change>) {
    for after in &new.enums {
        let location = after.name.value.as_str();
        match old
            .enums
            .iter()
            .find(|before| same_term(&before.name, &before.iri, &after.name, &after.iri))
        {
            None => push(out, Category::Additive, location, "enum added"),
            Some(before) => {
                term_changes(
                    out,
                    location,
                    &before.name,
                    &after.name,
                    &before.iri,
                    &after.iri,
                    &before.deprecated,
                    &after.deprecated,
                );
                for value in &after.values {
                    match before.values.iter().find(|previous| {
                        same_term(&previous.name, &previous.iri, &value.name, &value.iri)
                    }) {
                        None => push(
                            out,
                            Category::Additive,
                            location,
                            format!("value added: {}", value.name.value),
                        ),
                        Some(previous) => term_changes(
                            out,
                            location,
                            &previous.name,
                            &value.name,
                            &previous.iri,
                            &value.iri,
                            &previous.deprecated,
                            &value.deprecated,
                        ),
                    }
                }
                for value in &before.values {
                    if !after
                        .values
                        .iter()
                        .any(|next| same_term(&value.name, &value.iri, &next.name, &next.iri))
                    {
                        push(
                            out,
                            Category::Breaking,
                            location,
                            format!("value removed: {}", value.name.value),
                        );
                    }
                }
                cosmetic_text(
                    out,
                    location,
                    "description",
                    before.description.as_ref(),
                    after.description.as_ref(),
                );
                cosmetic_review(
                    out,
                    location,
                    (&before.owner, &before.reviewed),
                    (&after.owner, &after.reviewed),
                );
            }
        }
    }
    for before in &old.enums {
        if !new
            .enums
            .iter()
            .any(|after| same_term(&before.name, &before.iri, &after.name, &after.iri))
        {
            push(out, Category::Breaking, &before.name.value, "enum removed");
        }
    }
}

fn class_changes(old: &Schema, new: &Schema, out: &mut Vec<Change>) {
    for after in &new.classes {
        match old
            .classes
            .iter()
            .find(|before| same_term(&before.name, &before.iri, &after.name, &after.iri))
        {
            None => push(out, Category::Additive, &after.name.value, "class added"),
            Some(before) => class_pair(old, new, before, after, out),
        }
    }
    for before in &old.classes {
        if !new
            .classes
            .iter()
            .any(|after| same_term(&before.name, &before.iri, &after.name, &after.iri))
        {
            push(out, Category::Breaking, &before.name.value, "class removed");
        }
    }
}

fn class_pair(
    old_schema: &Schema,
    new_schema: &Schema,
    old: &Class,
    new: &Class,
    out: &mut Vec<Change>,
) {
    let location = new.name.value.as_str();
    match (&old.is_a, &new.is_a) {
        (None, Some(parent)) => push(
            out,
            Category::Breaking,
            location,
            format!("now inherits from {}", parent.value),
        ),
        (Some(parent), None) => push(
            out,
            Category::Breaking,
            location,
            format!("no longer inherits from {}", parent.value),
        ),
        (Some(before), Some(after))
            if !same_class_reference(old_schema, new_schema, &before.value, &after.value) =>
        {
            push(
                out,
                Category::Breaking,
                location,
                format!("parent changed from {} to {}", before.value, after.value),
            )
        }
        _ => {}
    }
    term_changes(
        out,
        location,
        &old.name,
        &new.name,
        &old.iri,
        &new.iri,
        &old.deprecated,
        &new.deprecated,
    );
    let was_abstract = flag(old.is_abstract.as_ref());
    let is_abstract = flag(new.is_abstract.as_ref());
    if was_abstract != is_abstract {
        if is_abstract {
            push(
                out,
                Category::Breaking,
                location,
                "now abstract, so records cannot be created directly",
            );
        } else {
            push(out, Category::Additive, location, "no longer abstract");
        }
    }
    cosmetic_text(
        out,
        location,
        "description",
        old.description.as_ref(),
        new.description.as_ref(),
    );
    cosmetic_list(out, location, "synonyms", &old.synonyms, &new.synonyms);
    cosmetic_list(out, location, "examples", &old.examples, &new.examples);
    cosmetic_review(
        out,
        location,
        (&old.owner, &old.reviewed),
        (&new.owner, &new.reviewed),
    );

    for after in &new.attributes {
        let member = format!("{}.{}", location, after.name.value);
        match old
            .attributes
            .iter()
            .find(|before| same_term(&before.name, &before.iri, &after.name, &after.iri))
        {
            None if flag(after.required.as_ref()) => {
                push(out, Category::Breaking, &member, "required attribute added")
            }
            None => push(out, Category::Additive, &member, "optional attribute added"),
            Some(before) => attribute_pair(old_schema, new_schema, before, after, &member, out),
        }
    }
    for before in &old.attributes {
        if !new
            .attributes
            .iter()
            .any(|after| same_term(&before.name, &before.iri, &after.name, &after.iri))
        {
            let member = format!("{}.{}", location, before.name.value);
            push(out, Category::Breaking, &member, "attribute removed");
        }
    }
    for after in &new.relations {
        let member = format!("{}.{}", location, after.name.value);
        match old
            .relations
            .iter()
            .find(|before| same_term(&before.name, &before.iri, &after.name, &after.iri))
        {
            None if flag(after.required.as_ref()) => {
                push(out, Category::Breaking, &member, "required relation added")
            }
            None => push(out, Category::Additive, &member, "optional relation added"),
            Some(before) => relation_pair(old_schema, new_schema, before, after, &member, out),
        }
    }
    for before in &old.relations {
        if !new
            .relations
            .iter()
            .any(|after| same_term(&before.name, &before.iri, &after.name, &after.iri))
        {
            let member = format!("{}.{}", location, before.name.value);
            push(out, Category::Breaking, &member, "relation removed");
        }
    }
    for after in &new.metrics {
        let member = format!("{}.{}", location, after.name.value);
        match old
            .metrics
            .iter()
            .find(|m| m.name.value == after.name.value)
        {
            None => push(out, Category::Additive, &member, "metric added"),
            Some(before) => metric_pair(before, after, &member, out),
        }
    }
    for before in &old.metrics {
        if !new
            .metrics
            .iter()
            .any(|m| m.name.value == before.name.value)
        {
            let member = format!("{}.{}", location, before.name.value);
            push(out, Category::Breaking, &member, "metric removed");
        }
    }
}

/// A metric that works out something else gives everyone who uses it another number.
fn metric_pair(old: &Metric, new: &Metric, member: &str, out: &mut Vec<Change>) {
    let before = metric_info(old, "").definition();
    let after = metric_info(new, "").definition();
    if before != after {
        push(
            out,
            Category::Breaking,
            member,
            format!("changed from {before} to {after}"),
        );
    }
    cosmetic_text(
        out,
        member,
        "deprecation note",
        old.deprecated.as_ref(),
        new.deprecated.as_ref(),
    );
    cosmetic_text(
        out,
        member,
        "description",
        old.description.as_ref(),
        new.description.as_ref(),
    );
    cosmetic_list(out, member, "synonyms", &old.synonyms, &new.synonyms);
    cosmetic_review(
        out,
        member,
        (&old.owner, &old.reviewed),
        (&new.owner, &new.reviewed),
    );
}

fn attribute_pair(
    old_schema: &Schema,
    new_schema: &Schema,
    old: &Attribute,
    new: &Attribute,
    member: &str,
    out: &mut Vec<Change>,
) {
    let (before, after) = (text(&old.ty), text(&new.ty));
    if !same_enum_reference(old_schema, new_schema, before, after) {
        push(
            out,
            Category::Breaking,
            member,
            format!(
                "type changed from {} to {}",
                before.unwrap_or("(none)"),
                after.unwrap_or("(none)")
            ),
        );
    }
    flag_change(
        out,
        member,
        flag(old.required.as_ref()),
        flag(new.required.as_ref()),
        (Category::Breaking, "now required"),
        (Category::Additive, "no longer required"),
    );
    flag_change(
        out,
        member,
        flag(old.unique.as_ref()),
        flag(new.unique.as_ref()),
        (Category::Breaking, "now unique"),
        (Category::Additive, "no longer unique"),
    );
    flag_change(
        out,
        member,
        flag(old.many.as_ref()),
        flag(new.many.as_ref()),
        (Category::Breaking, "now a list"),
        (Category::Breaking, "no longer a list"),
    );
    pattern_change(out, member, text(&old.pattern), text(&new.pattern));
    bound_change(
        out,
        member,
        "minimum",
        old.min.as_ref(),
        new.min.as_ref(),
        true,
    );
    bound_change(
        out,
        member,
        "maximum",
        old.max.as_ref(),
        new.max.as_ref(),
        false,
    );
    unit_change(out, member, old.unit.as_ref(), new.unit.as_ref());
    term_changes(
        out,
        member,
        &old.name,
        &new.name,
        &old.iri,
        &new.iri,
        &old.deprecated,
        &new.deprecated,
    );
    cosmetic_text(
        out,
        member,
        "description",
        old.description.as_ref(),
        new.description.as_ref(),
    );
    cosmetic_list(out, member, "synonyms", &old.synonyms, &new.synonyms);
    cosmetic_list(out, member, "examples", &old.examples, &new.examples);
}

fn relation_pair(
    old_schema: &Schema,
    new_schema: &Schema,
    old: &Relation,
    new: &Relation,
    member: &str,
    out: &mut Vec<Change>,
) {
    let (before, after) = (text(&old.to), text(&new.to));
    if !same_class_reference(
        old_schema,
        new_schema,
        before.unwrap_or(""),
        after.unwrap_or(""),
    ) {
        push(
            out,
            Category::Breaking,
            member,
            format!(
                "target changed from {} to {}",
                before.unwrap_or("(none)"),
                after.unwrap_or("(none)")
            ),
        );
    }
    flag_change(
        out,
        member,
        flag(old.required.as_ref()),
        flag(new.required.as_ref()),
        (Category::Breaking, "now required"),
        (Category::Additive, "no longer required"),
    );
    flag_change(
        out,
        member,
        flag(old.many.as_ref()),
        flag(new.many.as_ref()),
        (Category::Breaking, "now allows many targets"),
        (Category::Breaking, "now allows only one target"),
    );
    match (&old.inverse, &new.inverse) {
        (None, Some(inverse)) => push(
            out,
            Category::Additive,
            member,
            format!("inverse name added: {}", inverse.value),
        ),
        (Some(inverse), None) => push(
            out,
            Category::Breaking,
            member,
            format!("inverse name removed: {}", inverse.value),
        ),
        (Some(before), Some(after)) if before.value != after.value => push(
            out,
            Category::Breaking,
            member,
            format!(
                "inverse name changed from {} to {}",
                before.value, after.value
            ),
        ),
        _ => {}
    }
    term_changes(
        out,
        member,
        &old.name,
        &new.name,
        &old.iri,
        &new.iri,
        &old.deprecated,
        &new.deprecated,
    );
    cosmetic_text(
        out,
        member,
        "description",
        old.description.as_ref(),
        new.description.as_ref(),
    );
}

/// Whether two versions name the same term. A shared IRI keeps a term's identity across a rename.
/// Terms whose IRIs differ, or where only one has an IRI, are paired by name, so that adding,
/// dropping, or changing an identity is reported as a change to that term.
fn same_term(
    old_name: &Text,
    old_iri: &Option<Text>,
    new_name: &Text,
    new_iri: &Option<Text>,
) -> bool {
    match (old_iri, new_iri) {
        (Some(old), Some(new)) if old.value == new.value => true,
        _ => old_name.value == new_name.value,
    }
}

fn same_class_reference(old: &Schema, new: &Schema, before: &str, after: &str) -> bool {
    match (
        old.classes.iter().find(|class| class.name.value == before),
        new.classes.iter().find(|class| class.name.value == after),
    ) {
        (Some(old), Some(new)) => same_term(&old.name, &old.iri, &new.name, &new.iri),
        _ => before == after,
    }
}

fn same_enum_reference(
    old: &Schema,
    new: &Schema,
    before: Option<&str>,
    after: Option<&str>,
) -> bool {
    match (before, after) {
        (Some(before), Some(after)) => match (
            old.enums.iter().find(|item| item.name.value == before),
            new.enums.iter().find(|item| item.name.value == after),
        ) {
            (Some(old), Some(new)) => same_term(&old.name, &old.iri, &new.name, &new.iri),
            _ => before == after,
        },
        (None, None) => true,
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
fn term_changes(
    out: &mut Vec<Change>,
    location: &str,
    old_name: &Text,
    new_name: &Text,
    old_iri: &Option<Text>,
    new_iri: &Option<Text>,
    old_deprecated: &Option<Text>,
    new_deprecated: &Option<Text>,
) {
    if old_name.value != new_name.value {
        push(
            out,
            Category::Cosmetic,
            location,
            format!(
                "renamed from {} to {} with the same IRI",
                old_name.value, new_name.value
            ),
        );
    }
    match (text(old_iri), text(new_iri)) {
        (Some(_), None) => push(out, Category::Breaking, location, "identity IRI removed"),
        (None, Some(after)) => push(
            out,
            Category::Additive,
            location,
            format!("identity IRI added: {after}"),
        ),
        (Some(before), Some(after)) if before != after => push(
            out,
            Category::Breaking,
            location,
            format!("identity IRI changed from {before} to {after}"),
        ),
        _ => {}
    }
    cosmetic_text(
        out,
        location,
        "deprecation note",
        old_deprecated.as_ref(),
        new_deprecated.as_ref(),
    );
}

fn mapping_changes(old: &Schema, new: &Schema, out: &mut Vec<Change>) {
    let location = new
        .name
        .as_ref()
        .or(old.name.as_ref())
        .map_or("(package)", |name| name.value.as_str());
    for after in &new.mappings {
        let key = mapping_key(new, after);
        match old
            .mappings
            .iter()
            .find(|before| mapping_key(old, before) == key)
        {
            None => push(
                out,
                Category::Additive,
                location,
                format!(
                    "mapping added: {} {} {}",
                    after.from.value, after.match_type.value, after.to.value
                ),
            ),
            Some(before) => {
                if before.match_type.value != after.match_type.value {
                    push(
                        out,
                        Category::Breaking,
                        location,
                        format!(
                            "mapping match changed: {} -> {}",
                            after.from.value, after.to.value
                        ),
                    );
                }
                if before.evidence.value != after.evidence.value {
                    push(
                        out,
                        Category::Cosmetic,
                        location,
                        format!(
                            "mapping evidence changed: {} -> {}",
                            after.from.value, after.to.value
                        ),
                    );
                }
            }
        }
    }
    for before in &old.mappings {
        let key = mapping_key(old, before);
        if !new
            .mappings
            .iter()
            .any(|after| mapping_key(new, after) == key)
        {
            push(
                out,
                Category::Breaking,
                location,
                format!(
                    "mapping removed: {} -> {}",
                    before.from.value, before.to.value
                ),
            );
        }
    }
}

/// The identity of a mapping: its two endpoints' identities. Comparing identities rather than the
/// authored names keeps a mapping across a rename that preserves the terms' IRIs.
fn mapping_key(schema: &Schema, mapping: &Mapping) -> (String, String) {
    (
        mapping_identity(schema, &mapping.from.value),
        mapping_identity(schema, &mapping.to.value),
    )
}

/// A term's identity: its IRI, or its name when it has none.
fn term_identity(name: &str, iri: &Option<Text>) -> String {
    iri.as_ref().map_or_else(
        || format!("name:{name}"),
        |iri| format!("iri:{}", iri.value),
    )
}

/// A class member's identity: its own IRI, or its owner's identity and its name.
fn member_identity(owner: &Class, name: &str, iri: &Option<Text>) -> String {
    iri.as_ref().map_or_else(
        || {
            format!(
                "member:{}:{name}",
                term_identity(&owner.name.value, &owner.iri)
            )
        },
        |iri| format!("iri:{}", iri.value),
    )
}

/// The identity of a mapping endpoint, which may name a class, an enum, a `Class.member`, an
/// `Enum.value`, or any of their IRIs.
fn mapping_identity(schema: &Schema, reference: &str) -> String {
    for class in &schema.classes {
        if class.name.value == reference {
            return term_identity(&class.name.value, &class.iri);
        }
        for attribute in &class.attributes {
            if format!("{}.{}", class.name.value, attribute.name.value) == reference {
                return member_identity(class, &attribute.name.value, &attribute.iri);
            }
        }
        for relation in &class.relations {
            if format!("{}.{}", class.name.value, relation.name.value) == reference {
                return member_identity(class, &relation.name.value, &relation.iri);
            }
        }
    }
    for enum_def in &schema.enums {
        if enum_def.name.value == reference {
            return term_identity(&enum_def.name.value, &enum_def.iri);
        }
        for value in &enum_def.values {
            if format!("{}.{}", enum_def.name.value, value.name.value) == reference {
                return value.iri.as_ref().map_or_else(
                    || {
                        format!(
                            "value:{}:{}",
                            term_identity(&enum_def.name.value, &enum_def.iri),
                            value.name.value
                        )
                    },
                    |iri| format!("iri:{}", iri.value),
                );
            }
        }
    }
    // An endpoint may be written as a term's IRI instead of its name.
    let matches_iri = schema.classes.iter().any(|class| {
        class.iri.as_ref().is_some_and(|iri| iri.value == reference)
            || class
                .attributes
                .iter()
                .any(|item| item.iri.as_ref().is_some_and(|iri| iri.value == reference))
            || class
                .relations
                .iter()
                .any(|item| item.iri.as_ref().is_some_and(|iri| iri.value == reference))
    }) || schema.enums.iter().any(|enum_def| {
        enum_def
            .iri
            .as_ref()
            .is_some_and(|iri| iri.value == reference)
            || enum_def
                .values
                .iter()
                .any(|item| item.iri.as_ref().is_some_and(|iri| iri.value == reference))
    });
    if matches_iri {
        format!("iri:{reference}")
    } else {
        format!("name:{reference}")
    }
}

/// A change to a flag. When the flag turns on, the first message and its category apply. When it
/// turns off, the second do.
fn flag_change(
    out: &mut Vec<Change>,
    member: &str,
    was: bool,
    is: bool,
    on: (Category, &str),
    off: (Category, &str),
) {
    if was == is {
        return;
    }
    let (category, message) = if is { on } else { off };
    push(out, category, member, message);
}

fn pattern_change(out: &mut Vec<Change>, member: &str, old: Option<&str>, new: Option<&str>) {
    match (old, new) {
        (None, Some(pattern)) => push(
            out,
            Category::Breaking,
            member,
            format!("pattern added: {pattern}"),
        ),
        (Some(_), None) => push(out, Category::Additive, member, "pattern removed"),
        (Some(before), Some(after)) if before != after => push(
            out,
            Category::Breaking,
            member,
            format!("pattern changed from {before} to {after}"),
        ),
        _ => {}
    }
}

/// A change to a `min` or `max` bound. A lower minimum or a higher maximum admits more values, so
/// it is additive. Any other change of a bound refuses values that were accepted before.
fn bound_change(
    out: &mut Vec<Change>,
    member: &str,
    name: &str,
    old: Option<&Spanned<Number>>,
    new: Option<&Spanned<Number>>,
    is_minimum: bool,
) {
    match (old, new) {
        (None, Some(bound)) => push(
            out,
            Category::Breaking,
            member,
            format!("{name} added: {}", bound.value.text),
        ),
        (Some(_), None) => push(out, Category::Additive, member, format!("{name} removed")),
        (Some(before), Some(after)) => {
            let order = before.value.compare(&after.value);
            if order == Ordering::Equal {
                return;
            }
            let raised = order == Ordering::Less;
            let admits_more = if is_minimum { !raised } else { raised };
            let verb = if raised { "raised" } else { "lowered" };
            let category = if admits_more {
                Category::Additive
            } else {
                Category::Breaking
            };
            push(
                out,
                category,
                member,
                format!(
                    "{name} {verb} from {} to {}",
                    before.value.text, after.value.text
                ),
            );
        }
        (None, None) => {}
    }
}

/// A change to the unit of a number. The unit is not converted, so a stored number means something
/// else after its unit changes. Adding a unit where there was none is additive, because the old
/// numbers keep their meaning.
fn unit_change(out: &mut Vec<Change>, member: &str, old: Option<&Text>, new: Option<&Text>) {
    match (text_of(old), text_of(new)) {
        (Some(before), Some(after)) if before != after => push(
            out,
            Category::Breaking,
            member,
            format!("unit changed from {before} to {after}"),
        ),
        (Some(before), None) => push(
            out,
            Category::Breaking,
            member,
            format!("unit removed: {before}"),
        ),
        (None, Some(after)) => push(
            out,
            Category::Additive,
            member,
            format!("unit added: {after}"),
        ),
        _ => {}
    }
}

type Review<'a> = (&'a Option<Text>, &'a Option<Reviewed>);

fn cosmetic_review(out: &mut Vec<Change>, location: &str, old: Review<'_>, new: Review<'_>) {
    cosmetic_text(out, location, "owner", old.0.as_ref(), new.0.as_ref());
    let said = |review: Review<'_>| {
        let review = review.1.as_ref()?;
        Some([&review.by, &review.date, &review.digest].map(|text| text.value.clone()))
    };
    if said(old) != said(new) {
        push(out, Category::Cosmetic, location, "review changed");
    }
}

fn cosmetic_text(
    out: &mut Vec<Change>,
    location: &str,
    field: &str,
    old: Option<&Text>,
    new: Option<&Text>,
) {
    if text_of(old) != text_of(new) {
        push(
            out,
            Category::Cosmetic,
            location,
            format!("{field} changed"),
        );
    }
}

/// A list of text, compared without regard to its order. The words of a synonym list say the same
/// thing in any order.
fn cosmetic_list(out: &mut Vec<Change>, location: &str, field: &str, old: &[Text], new: &[Text]) {
    let mut before: Vec<&str> = old.iter().map(|t| t.value.as_str()).collect();
    let mut after: Vec<&str> = new.iter().map(|t| t.value.as_str()).collect();
    before.sort_unstable();
    after.sort_unstable();
    if before != after {
        push(
            out,
            Category::Cosmetic,
            location,
            format!("{field} changed"),
        );
    }
}

/// The text of an optional value, without its position.
fn text_of(value: Option<&Text>) -> Option<&str> {
    value.map(|t| t.value.as_str())
}

/// The text of an optional field of a design, without its position.
fn text(value: &Option<Text>) -> Option<&str> {
    text_of(value.as_ref())
}

/// Whether a flag is written as true. A flag that is not written is false.
fn flag(value: Option<&Spanned<bool>>) -> bool {
    value.is_some_and(|flag| flag.value)
}
