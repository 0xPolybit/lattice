//! The checker: the rules in docs/schema.md that need the whole schema, such as whether a class that a
//! relation names exists. Each rule reports at the position of the value it is about.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;

use crate::diagnostic::{Diagnostic, Severity};
use crate::names::{
    closest, is_camel_case, is_package_name, is_reserved, is_snake_case, to_camel_case,
    to_snake_case,
};
use crate::query::{class_review, enum_review, metric_review, Review};
use crate::records::{check_filter, check_total};
use crate::schema::{Attribute, Class, Enum, Import, Relation, Schema, Text};

/// The built-in attribute types. Any other type must be the name of an enum.
pub static BUILT_IN_TYPES: [&str; 6] = [
    "string", "integer", "decimal", "boolean", "date", "datetime",
];

/// The pattern for a semantic version, from semver.org.
const SEMVER: &str = r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-((?:0|[1-9][0-9]*|[0-9]*[a-zA-Z-][0-9a-zA-Z-]*)(?:\.(?:0|[1-9][0-9]*|[0-9]*[a-zA-Z-][0-9a-zA-Z-]*))*))?(?:\+([0-9a-zA-Z-]+(?:\.[0-9a-zA-Z-]+)*))?$";

/// What a type name in `type:` refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Resolved {
    Builtin(&'static str),
    Enum,
    Unknown,
}

/// Runs the rules that need the whole schema. Hints are added only when there are no errors,
/// because an error, such as a misspelled class, can make a class look unused.
pub fn check(schema: &Schema, diags: &mut Vec<Diagnostic>) {
    check_with_import_context(
        schema,
        schema.classes.len(),
        schema.enums.len(),
        diags,
        false,
    );
}

/// Checks authored terms against a view that also contains already-checked imported terms.
pub(crate) fn check_resolved(
    schema: &Schema,
    authored_classes: usize,
    authored_enums: usize,
    diags: &mut Vec<Diagnostic>,
) {
    check_with_import_context(schema, authored_classes, authored_enums, diags, true);
}

fn check_with_import_context(
    schema: &Schema,
    authored_classes: usize,
    authored_enums: usize,
    diags: &mut Vec<Diagnostic>,
    imports_resolved: bool,
) {
    check_top_level(schema, diags);
    check_imports(schema, diags, imports_resolved);
    let index = Index::new(schema);
    for enum_def in schema.enums.iter().take(authored_enums) {
        check_enum(enum_def, diags);
        check_review(&enum_def.name, "", enum_review(enum_def), diags);
    }
    for class in schema.classes.iter().take(authored_classes) {
        check_class(class, &index, diags);
        check_review(&class.name, "", class_review(class), diags);
        for metric in &class.metrics {
            check_review(
                &metric.name,
                &class.name.value,
                metric_review(metric),
                diags,
            );
        }
    }
    check_inheritance(schema, &index, diags);
    let clean = |diags: &[Diagnostic]| !diags.iter().any(|d| d.severity() == Severity::Error);
    // A metric is read like a query, which needs a design with no errors.
    if clean(diags) {
        for class in schema.classes.iter().take(authored_classes) {
            check_metrics(class, schema, diags);
        }
    }
    if clean(diags) {
        check_unused(schema, authored_classes, authored_enums, diags);
    }
}

/// The names of the classes and enums, for lookups and suggestions. Declaration order is kept.
struct Index<'a> {
    classes: HashMap<&'a str, &'a Class>,
    class_names: Vec<&'a str>,
    enum_names: Vec<&'a str>,
    enum_set: HashSet<&'a str>,
}

impl<'a> Index<'a> {
    fn new(schema: &'a Schema) -> Self {
        Index {
            classes: schema
                .classes
                .iter()
                .map(|c| (c.name.value.as_str(), c))
                .collect(),
            class_names: schema
                .classes
                .iter()
                .map(|c| c.name.value.as_str())
                .collect(),
            enum_names: schema.enums.iter().map(|e| e.name.value.as_str()).collect(),
            enum_set: schema.enums.iter().map(|e| e.name.value.as_str()).collect(),
        }
    }

    fn resolve(&self, ty: &str) -> Resolved {
        match BUILT_IN_TYPES.iter().find(|b| **b == ty) {
            Some(builtin) => Resolved::Builtin(builtin),
            None if self.enum_set.contains(ty) => Resolved::Enum,
            None => Resolved::Unknown,
        }
    }
}

fn check_top_level(schema: &Schema, diags: &mut Vec<Diagnostic>) {
    if let Some(name) = &schema.name {
        if !is_package_name(&name.value) {
            diags.push(
                Diagnostic::new(
                    "LAT-E018",
                    name.pos,
                    name.len,
                    format!("the name '{}' is not valid", name.value),
                )
                .with_help(
                    "use lowercase letters, digits, and hyphens only, such as 'shop' or 'shop-2'",
                ),
            );
        }
    }
    if let Some(version) = &schema.version {
        if !is_semver(&version.value) {
            diags.push(
                Diagnostic::new(
                    "LAT-E018",
                    version.pos,
                    version.len,
                    format!("the version '{}' is not a semantic version", version.value),
                )
                .with_help("use three numbers separated by dots, such as 0.1.0"),
            );
        }
    }
}

fn is_semver(version: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN
        .get_or_init(|| Regex::new(SEMVER).expect("the semver pattern is valid"))
        .is_match(version)
}

/// Checks import syntax and whether the caller has enough context to resolve each source.
fn check_imports(schema: &Schema, diags: &mut Vec<Diagnostic>, imports_resolved: bool) {
    let mut seen = HashSet::new();
    for import in &schema.imports {
        let (message, help) = match import_source(import, &mut seen, imports_resolved) {
            Ok(()) => continue,
            Err((message, help)) => (message, help),
        };
        diags.push(
            Diagnostic::new("LAT-E009", import.name.pos, import.name.len, message).with_help(help),
        );
    }
}

/// The problem with one import, if any. The key of a repeated import is its source and its path, so
/// two files from one repository are allowed.
fn import_source(
    import: &Import,
    seen: &mut HashSet<String>,
    imports_resolved: bool,
) -> Result<(), (String, &'static str)> {
    if import.range.is_some() {
        return Err((
            format!(
                "the package import '{}' is not supported; rewrite it as a local path import",
                import.name.value
            ),
            "choose a local ontology path explicitly; Lattice does not infer a path from the package name",
        ));
    }
    if import.is_package() {
        if import.name.value.trim().is_empty() {
            return Err((
                "an import package name must not be empty".to_string(),
                "name the package in its package metadata, such as acme-party",
            ));
        }
        if !is_package_name(&import.name.value) {
            return Err((
                format!(
                    "the import package name '{}' is not valid",
                    import.name.value
                ),
                "use lowercase letters, digits, and hyphens only, such as acme-party",
            ));
        }
        let ecosystem = import
            .ecosystem
            .as_ref()
            .expect("a package import has an ecosystem");
        if let Err(message) = crate::pkg::Ecosystem::parse(&ecosystem.value) {
            return Err((
                format!(
                    "the package import ecosystem '{}' is not supported: {message}",
                    ecosystem.value
                ),
                "use pypi or npm",
            ));
        }
        let version = import
            .version
            .as_ref()
            .expect("a package import has a version constraint");
        if let Err(reason) = crate::pkg::VersionReq::parse(&version.value) {
            return Err((
                format!(
                    "the package version constraint '{}' is not supported: {reason}",
                    version.value
                ),
                "use an exact X.Y.Z version or a caret range such as ^2.1.0; prereleases, wildcards, unions, tags, and Git versions are refused",
            ));
        }
        if !seen.insert(format!("package:{}", import.name.value)) {
            return Err((
                format!("the package import '{}' is repeated", import.name.value),
                "use one import per package name in a file",
            ));
        }
        if !imports_resolved {
            return Err((
                format!(
                    "the package import '{}' cannot be resolved without installed package metadata",
                    import.name.value
                ),
                "text-only checks cannot resolve package imports; use a file-based operation with the importing ontology's path",
            ));
        }
        return Ok(());
    }
    if import.name.value.trim().is_empty() {
        return Err((
            "an import path must not be empty".to_string(),
            "use one relative path per imported ontology",
        ));
    }
    if let Some(git) = &import.git {
        if url::Url::parse(git.value.as_str()).is_err() {
            return Err((
                format!(
                    "the import repository '{}' is not an absolute URL",
                    git.value
                ),
                "use a URL such as https://example.org/shared.git or file:///srv/shared.git",
            ));
        }
        if !crate::schema::is_allowed_git_url(&git.value) {
            return Err(if crate::schema::git_url_has_userinfo(&git.value) {
                (
                    "the import repository URL contains embedded credentials".to_string(),
                    "remove the user name and password from the URL, and configure credentials \
                     with Git itself",
                )
            } else {
                (
                    "the import repository URL uses an unsupported transport".to_string(),
                    "use an https, http, ssh, git, or file URL; transport helpers such as ext:: \
                     are refused",
                )
            });
        }
        let Some(rev) = &import.rev else {
            return Err((
                "a Git import is missing 'rev'".to_string(),
                "add the full 40-character commit SHA, not a branch or a tag",
            ));
        };
        if !crate::schema::is_full_commit_sha(&rev.value) {
            return Err((
                format!(
                    "the Git import revision '{}' is not a full lowercase 40-character commit SHA",
                    rev.value
                ),
                "use the full lowercase commit SHA; branches, tags, short SHAs, and uppercase \
                 letters are not accepted",
            ));
        }
        if !crate::schema::is_repository_path(&import.name.value) {
            return Err((
                format!(
                    "the Git import path '{}' must be a relative file path inside the repository",
                    import.name.value
                ),
                "use a path such as shared/ontology.yaml",
            ));
        }
        if !seen.insert(format!("git:{}:{}", git.value, import.name.value)) {
            return Err((
                format!("the Git import '{}' is repeated", import.name.value),
                "use one entry per repository file and revision",
            ));
        }
        if !imports_resolved {
            return Err((
                format!(
                    "the Git import '{}' cannot be resolved without a project folder",
                    import.name.value
                ),
                "text-only checks cannot fetch Git imports; use a file-based operation with the importing ontology's path",
            ));
        }
        return Ok(());
    }
    if !crate::schema::is_relative_import_path(&import.name.value) {
        return Err((
            format!("the import path '{}' must be relative", import.name.value),
            "use one relative path per imported ontology",
        ));
    }
    if !seen.insert(format!("local:{}", import.name.value)) {
        return Err((
            format!("the import path '{}' is repeated", import.name.value),
            "use one relative path per imported ontology",
        ));
    }
    if !imports_resolved {
        return Err((
            format!(
                "the local import '{}' cannot be resolved without its ontology file",
                import.name.value
            ),
            "text-only checks cannot resolve local imports; use a file-based operation with the importing ontology's path",
        ));
    }
    Ok(())
}

fn check_enum(enum_def: &Enum, diags: &mut Vec<Diagnostic>) {
    let name = &enum_def.name;
    check_term_metadata(name, &enum_def.iri, &enum_def.deprecated, diags);
    if BUILT_IN_TYPES.contains(&name.value.as_str()) {
        diags.push(
            Diagnostic::new(
                "LAT-E001",
                name.pos,
                name.len,
                format!(
                    "the enum name '{}' is also the name of a built-in type",
                    name.value
                ),
            )
            .with_help("choose another name for the enum"),
        );
    }
    if !is_camel_case(&name.value) {
        diags.push(name_warning(
            name,
            "enum name",
            "CamelCase",
            to_camel_case(&name.value),
        ));
    }
    if enum_def.values.is_empty() {
        diags.push(
            Diagnostic::new(
                "LAT-E005",
                name.pos,
                name.len,
                format!("enum '{}' has no values", name.value),
            )
            .with_help("list at least one value, such as: values: [one, two]"),
        );
    }
    let mut seen: HashSet<&str> = HashSet::new();
    for value in &enum_def.values {
        check_term_metadata(&value.name, &value.iri, &value.deprecated, diags);
        if !is_snake_case(&value.name.value) {
            diags.push(name_warning(
                &value.name,
                "value",
                "snake_case",
                to_snake_case(&value.name.value),
            ));
        }
        if !seen.insert(value.name.value.as_str()) {
            diags.push(
                Diagnostic::new(
                    "LAT-E005",
                    value.name.pos,
                    value.name.len,
                    format!(
                        "the value '{}' is listed twice in enum '{}'",
                        value.name.value, name.value
                    ),
                )
                .with_help("remove the repeated value"),
            );
        }
    }
}

fn check_class(class: &Class, index: &Index<'_>, diags: &mut Vec<Diagnostic>) {
    let name = &class.name;
    check_term_metadata(name, &class.iri, &class.deprecated, diags);
    if !is_camel_case(&name.value) {
        diags.push(name_warning(
            name,
            "class name",
            "CamelCase",
            to_camel_case(&name.value),
        ));
    }
    let described = class
        .description
        .as_ref()
        .is_some_and(|d| !d.value.trim().is_empty());
    if !described {
        diags.push(
            Diagnostic::new(
                "LAT-W002",
                name.pos,
                name.len,
                format!("class '{}' has no description", name.value),
            )
            .with_help("add a one-line description; exports and drafts use it"),
        );
    }
    if let Some(parent) = &class.is_a {
        check_class_reference(
            parent,
            index,
            &format!("'is_a' on class '{}'", name.value),
            diags,
        );
    }
    for attribute in &class.attributes {
        check_attribute(attribute, index, diags);
    }
    for relation in &class.relations {
        check_relation(relation, class, index, diags);
    }
    for metric in &class.metrics {
        let name = &metric.name;
        check_term_metadata(name, &None, &metric.deprecated, diags);
        if name.value == "count" || name.value.contains([':', '/']) {
            diags.push(
                Diagnostic::new(
                    "LAT-E023",
                    name.pos,
                    name.len,
                    format!("a metric cannot be named '{}'", name.value),
                )
                .with_help("queries already read that as a total; use a name such as revenue"),
            );
        } else if !is_snake_case(&name.value) {
            diags.push(name_warning(
                name,
                "metric name",
                "snake_case",
                to_snake_case(&name.value),
            ));
        }
    }
    // Attributes, relations, and metrics share one list of names within a class.
    let mut seen: HashSet<&str> = HashSet::new();
    let names = class
        .attributes
        .iter()
        .map(|a| &a.name)
        .chain(class.relations.iter().map(|r| &r.name))
        .chain(class.metrics.iter().map(|m| &m.name));
    for n in names {
        if !seen.insert(n.value.as_str()) {
            diags.push(
                Diagnostic::new(
                    "LAT-E003",
                    n.pos,
                    n.len,
                    format!("'{}' is used twice in class '{}'", n.value, name.value),
                )
                .with_help("rename one of them; attributes, relations, and metrics share one list of names"),
            );
        }
    }
}

fn check_review(name: &Text, owner: &str, review: Option<Review>, diags: &mut Vec<Diagnostic>) {
    let Some(review) = review.filter(|review| !review.current) else {
        return;
    };
    let term = if owner.is_empty() {
        name.value.clone()
    } else {
        format!("{owner}.{}", name.value)
    };
    diags.push(
        Diagnostic::new(
            "LAT-W004",
            name.pos,
            name.len,
            format!("'{term}' has {review}"),
        )
        .with_help(format!(
            "read the definition again, then run: lattice mark-reviewed {term} --by \"your name\""
        )),
    );
}

/// A metric's total and filters must be ones that a query of the class accepts.
fn check_metrics(class: &Class, schema: &Schema, diags: &mut Vec<Diagnostic>) {
    for metric in &class.metrics {
        let owner = class.name.value.as_str();
        let total = metric
            .total
            .iter()
            .map(|text| (text, check_total(schema, owner, &text.value)));
        let filters = metric
            .filters
            .iter()
            .map(|text| (text, check_filter(schema, owner, &text.value)));
        for (text, result) in total.chain(filters) {
            if let Err(error) = result {
                diags.push(
                    Diagnostic::new(
                        "LAT-E023",
                        text.pos,
                        text.len,
                        format!("metric '{}' cannot be worked out: {error}", metric.name.value),
                    )
                    .with_help("write 'total' and 'where' as `lattice query` takes them, such as total: sum:price or total: revenue / count, and where: [status=paid]"),
                );
            }
        }
    }
}

/// `to` and `is_a` name a class in this file or in one of its local imports. A name with a colon
/// names a package, which this version cannot read.
fn check_class_reference(
    target: &Text,
    index: &Index<'_>,
    context: &str,
    diags: &mut Vec<Diagnostic>,
) {
    if target.value.contains(':') {
        diags.push(
            Diagnostic::new(
                "LAT-E009",
                target.pos,
                target.len,
                format!(
                    "'{}' cannot be checked: packages are not supported in this version",
                    target.value
                ),
            )
            .with_help(
                "remove the package prefix and use the class name; classes from local imports are \
                 available by name",
            ),
        );
        return;
    }
    if index.classes.contains_key(target.value.as_str()) {
        return;
    }
    let diagnostic = Diagnostic::new(
        "LAT-E002",
        target.pos,
        target.len,
        format!(
            "{context} points to '{}', which is not a class",
            target.value
        ),
    );
    let diagnostic = match closest(&target.value, index.class_names.iter().copied()) {
        Some(suggestion) => diagnostic.with_help(format!("did you mean '{suggestion}'?")),
        None => diagnostic.with_help("add a class with this name, or correct the spelling"),
    };
    diags.push(diagnostic);
}

fn check_attribute(attribute: &Attribute, index: &Index<'_>, diags: &mut Vec<Diagnostic>) {
    let name = &attribute.name;
    check_term_metadata(name, &attribute.iri, &attribute.deprecated, diags);
    if !is_snake_case(&name.value) {
        diags.push(name_warning(
            name,
            "attribute name",
            "snake_case",
            to_snake_case(&name.value),
        ));
    }
    if is_reserved(&name.value) {
        diags.push(reserved_error(name));
    }
    let ty = attribute.ty.as_ref().map(|t| {
        if t.value.contains(':') {
            diags.push(
                Diagnostic::new(
                    "LAT-E009",
                    t.pos,
                    t.len,
                    format!(
                        "'{}' cannot be checked: packages are not supported in this version",
                        t.value
                    ),
                )
                .with_help(
                    "remove the package prefix and use the enum name; enums from package imports are available by plain name",
                ),
            );
            (t, Resolved::Unknown)
        } else {
            (t, index.resolve(&t.value))
        }
    });
    if let Some((t, Resolved::Unknown)) = ty {
        if !t.value.contains(':') {
            diags.push(unknown_type(t, name, index));
        }
    }
    // `known` is false when the type is missing or unknown, so that one mistake does not
    // produce a second, guessed error.
    let known = matches!(ty, Some((_, r)) if r != Resolved::Unknown);
    let numeric = matches!(ty, Some((_, Resolved::Builtin("integer" | "decimal"))));
    let type_name = attribute.ty.as_ref().map_or("", |t| t.value.as_str());

    if let Some(unit) = &attribute.unit {
        if known && !numeric {
            diags.push(
                Diagnostic::new(
                    "LAT-W003",
                    unit.pos,
                    unit.len,
                    format!("unit '{}' is used on attribute '{}', which has type '{type_name}'", unit.value, name.value),
                )
                .with_help("units apply to integer and decimal attributes; remove the unit, or change the type"),
            );
        }
    }
    if let Some(pattern) = &attribute.pattern {
        if known && !matches!(ty, Some((_, Resolved::Builtin("string")))) {
            diags.push(
                Diagnostic::new(
                    "LAT-E016",
                    pattern.pos,
                    pattern.len,
                    format!("pattern applies only to string attributes, but '{}' has type '{type_name}'", name.value),
                )
                .with_help("remove the pattern, or change the type to string"),
            );
        }
        if let Err(error) = Regex::new(&pattern.value) {
            diags.push(
                Diagnostic::new(
                    "LAT-E006",
                    pattern.pos,
                    pattern.len,
                    format!(
                        "the pattern '{}' is not a valid regular expression",
                        pattern.value
                    ),
                )
                .with_help(format!("the regex parser says: {}", regex_reason(&error))),
            );
        }
    }
    if known && !numeric {
        for limit in [&attribute.min, &attribute.max].into_iter().flatten() {
            diags.push(
                Diagnostic::new(
                    "LAT-E016",
                    limit.pos,
                    limit.len,
                    format!("min and max apply only to integer and decimal attributes, but '{}' has type '{type_name}'", name.value),
                )
                .with_help("remove min and max, or change the type to integer or decimal"),
            );
        }
    }
    if let (Some(min), Some(max)) = (&attribute.min, &attribute.max) {
        if min.value.compare(&max.value) == std::cmp::Ordering::Greater {
            diags.push(
                Diagnostic::new(
                    "LAT-E007",
                    min.pos,
                    min.len,
                    format!(
                        "min ({}) is greater than max ({}) for attribute '{}'",
                        min.value.text, max.value.text, name.value
                    ),
                )
                .with_help(
                    "swap the two values, or change them so that min is no greater than max",
                ),
            );
        }
    }
    if let (Some(unique), Some(many)) = (&attribute.unique, &attribute.many) {
        if unique.value && many.value {
            diags.push(
                Diagnostic::new(
                    "LAT-E008",
                    unique.pos,
                    unique.len,
                    format!("attribute '{}' cannot be both unique and many", name.value),
                )
                .with_help("remove 'unique', or remove 'many'"),
            );
        }
    }
}

fn check_relation(
    relation: &Relation,
    class: &Class,
    index: &Index<'_>,
    diags: &mut Vec<Diagnostic>,
) {
    let name = &relation.name;
    check_term_metadata(name, &relation.iri, &relation.deprecated, diags);
    if !is_snake_case(&name.value) {
        diags.push(name_warning(
            name,
            "relation name",
            "snake_case",
            to_snake_case(&name.value),
        ));
    }
    if is_reserved(&name.value) {
        diags.push(reserved_error(name));
    }
    if let Some(target) = &relation.to {
        let context = format!("relation '{}' on class '{}'", name.value, class.name.value);
        check_class_reference(target, index, &context, diags);
    }
    if let Some(inverse) = &relation.inverse {
        if is_reserved(&inverse.value) {
            diags.push(reserved_error(inverse));
        }
        if !is_snake_case(&inverse.value) {
            diags.push(name_warning(
                inverse,
                "inverse name",
                "snake_case",
                to_snake_case(&inverse.value),
            ));
        }
    }
}

fn unknown_type(ty: &Text, attribute: &Text, index: &Index<'_>) -> Diagnostic {
    let diagnostic = Diagnostic::new(
        "LAT-E001",
        ty.pos,
        ty.len,
        format!(
            "unknown type '{}' for attribute '{}'",
            ty.value, attribute.value
        ),
    );
    if index.classes.contains_key(ty.value.as_str()) {
        return diagnostic.with_help(format!(
            "'{}' is a class; link to a class with a relation instead",
            ty.value
        ));
    }
    let candidates = BUILT_IN_TYPES
        .iter()
        .copied()
        .chain(index.enum_names.iter().copied());
    match closest(&ty.value, candidates) {
        Some(suggestion) => diagnostic.with_help(format!("did you mean '{suggestion}'?")),
        None => diagnostic.with_help(
            "use one of: string, integer, decimal, boolean, date, datetime, or the name of an enum",
        ),
    }
}

/// Gives each class its table from `tables.yaml`, and reports what does not fit the ontology. Whether the
/// tables exist is not known here: no database is opened.
pub fn check_tables(
    schema: &mut Schema,
    tables: Vec<(Text, crate::schema::Table)>,
    diags: &mut Vec<Diagnostic>,
) {
    let mut problem = |at: &Text, message: String, help: String| {
        diags.push(Diagnostic::new("LAT-E024", at.pos, at.len, message).with_help(help));
    };
    for (class, table) in tables {
        let Ok(info) = crate::query::class(schema, &class.value) else {
            let names = schema.classes.iter().map(|item| item.name.value.as_str());
            let help = match closest(&class.value, names) {
                Some(name) => format!("did you mean '{name}'?"),
                None => "name a class of this ontology".to_string(),
            };
            problem(
                &class,
                format!("there is no class named '{}' to give a table", class.value),
                help,
            );
            continue;
        };
        for name in std::iter::once(&table.name).chain(table.links.iter().map(|(_, l)| &l.name)) {
            let parts: Vec<_> = name.value.split('.').collect();
            if parts.len() > 3 || !parts.iter().all(|part| is_sql_text(part)) {
                problem(
                    name,
                    format!("'{}' is not the name of a table", name.value),
                    "write it without quotes, such as customers, crm.customers, or shop.crm.customers"
                        .to_string(),
                );
            }
        }
        let columns = table.id.iter().chain(table.columns.iter().map(|(_, c)| c));
        for column in columns.chain(table.links.iter().flat_map(|(_, l)| [&l.from, &l.to])) {
            if !is_sql_text(&column.value) {
                problem(
                    column,
                    format!("'{}' is not the name of a column", column.value),
                    "write it without quotes, such as full_name".to_string(),
                );
            }
        }
        let relation = |name: &str| info.relations.iter().find(|item| item.name == name);
        for (name, _) in &table.columns {
            let is_attribute = info.attributes.iter().any(|item| item.name == name.value);
            match relation(&name.value) {
                Some(relation) if relation.many => problem(
                    name,
                    format!(
                        "the relation '{}' can have many links, so one column cannot hold it",
                        name.value
                    ),
                    "put the table that holds its links under 'links', with 'table', 'from', and 'to'"
                        .to_string(),
                ),
                None if !is_attribute => {
                    let members = info.attributes.iter().map(|item| item.name.as_str());
                    let members = members.chain(
                        info.relations
                            .iter()
                            .filter(|item| !item.many)
                            .map(|item| item.name.as_str()),
                    );
                    let help = match closest(&name.value, members) {
                        Some(name) => format!("did you mean '{name}'?"),
                        None => "write the name in the ontology first, then the column, as in name: full_name"
                            .to_string(),
                    };
                    problem(
                        name,
                        format!(
                            "'{}' has no attribute or relation named '{}'",
                            class.value, name.value
                        ),
                        help,
                    );
                }
                _ => {}
            }
        }
        for (name, _) in &table.links {
            match relation(&name.value) {
                None => problem(
                    name,
                    format!("'{}' has no relation named '{}'", class.value, name.value),
                    "name a relation that can have many links".to_string(),
                ),
                Some(relation) if !relation.many => problem(
                    name,
                    format!("the relation '{}' has at most one link", name.value),
                    "put its column under 'columns'".to_string(),
                ),
                _ => {}
            }
        }
        for item in &mut schema.classes {
            if item.name.value == class.value {
                item.table = Some(table.clone());
            }
        }
    }
}

/// Whether a part of a table or column name can be put in SQL between quotes.
fn is_sql_text(name: &str) -> bool {
    !name.trim().is_empty() && !name.contains(|c: char| c == '"' || c.is_control())
}

/// Checks the mappings loaded from `mappings.yaml` against the resolved ontology.
pub fn check_mappings(schema: &Schema, diags: &mut Vec<Diagnostic>) {
    let mut terms = HashSet::new();
    for enum_def in &schema.enums {
        terms.insert(enum_def.name.value.clone());
        if let Some(iri) = &enum_def.iri {
            terms.insert(iri.value.clone());
        }
        for value in &enum_def.values {
            terms.insert(value.name.value.clone());
            if let Some(iri) = &value.iri {
                terms.insert(iri.value.clone());
            }
            let qualified = format!("{}.{}", enum_def.name.value, value.name.value);
            terms.insert(qualified);
        }
    }
    for class in &schema.classes {
        terms.insert(class.name.value.clone());
        if let Some(iri) = &class.iri {
            terms.insert(iri.value.clone());
        }
        for (name, iri) in class
            .attributes
            .iter()
            .map(|term| (&term.name, &term.iri))
            .chain(class.relations.iter().map(|term| (&term.name, &term.iri)))
        {
            let qualified = format!("{}.{}", class.name.value, name.value);
            terms.insert(qualified);
            if let Some(iri) = iri {
                terms.insert(iri.value.clone());
            }
        }
    }
    for mapping in &schema.mappings {
        for (term, side) in [(&mapping.from, "from"), (&mapping.to, "to")] {
            if term.value.trim().is_empty() || !terms.contains(&term.value) {
                diags.push(
                    Diagnostic::new(
                        "LAT-E022",
                        term.pos,
                        term.len,
                        format!("mapping {side} term '{}' does not exist", term.value),
                    )
                    .with_help(
                        "name an ontology term or its IRI, such as Customer or Customer.email",
                    ),
                );
            }
        }
        if !matches!(
            mapping.match_type.value.as_str(),
            "exact" | "close" | "broad" | "narrow"
        ) {
            diags.push(
                Diagnostic::new(
                    "LAT-E022",
                    mapping.match_type.pos,
                    mapping.match_type.len,
                    format!(
                        "mapping match type '{}' is not supported",
                        mapping.match_type.value
                    ),
                )
                .with_help("choose exact, close, broad, or narrow"),
            );
        }
        if mapping.evidence.value.trim().is_empty() {
            diags.push(
                Diagnostic::new(
                    "LAT-E022",
                    mapping.evidence.pos,
                    mapping.evidence.len,
                    "a mapping needs non-empty evidence",
                )
                .with_help(
                    "state the source, definition, or observation that supports the mapping",
                ),
            );
        }
    }
}

fn check_term_metadata(
    name: &Text,
    iri: &Option<Text>,
    deprecated: &Option<Text>,
    diags: &mut Vec<Diagnostic>,
) {
    if let Some(iri) = iri {
        if oxiri::Iri::parse(iri.value.as_str()).is_err() {
            diags.push(
                Diagnostic::new(
                    "LAT-E021",
                    iri.pos,
                    iri.len,
                    format!("the identity IRI '{}' is not an absolute IRI", iri.value),
                )
                .with_help("use a stable absolute IRI, such as https://example.org/terms/customer"),
            );
        }
    }
    if let Some(note) = deprecated {
        if note.value.trim().is_empty() {
            diags.push(
                Diagnostic::new(
                    "LAT-E021",
                    note.pos,
                    note.len,
                    format!("the deprecation note for '{}' is empty", name.value),
                )
                .with_help("name the replacement term in the note, such as 'use Customer'"),
            );
        }
    }
}

fn name_warning(name: &Text, what: &str, style: &str, suggestion: String) -> Diagnostic {
    let help = if suggestion.is_empty() {
        format!("use {style}")
    } else {
        format!("use {style}, such as '{suggestion}'")
    };
    Diagnostic::new(
        "LAT-W001",
        name.pos,
        name.len,
        format!("{what} '{}' should be {style}", name.value),
    )
    .with_help(help)
}

fn reserved_error(name: &Text) -> Diagnostic {
    Diagnostic::new(
        "LAT-E019",
        name.pos,
        name.len,
        format!("'{}' is reserved for the record format", name.value),
    )
    .with_help(
        "choose another name; 'id', 'op', 'at', 'source', and 'class' are used by the records",
    )
}

/// The reason the regex parser gives, without the layout of its message.
fn regex_reason(error: &regex::Error) -> String {
    let text = error.to_string();
    text.lines()
        .rev()
        .find_map(|line| line.strip_prefix("error: "))
        .map_or_else(
            || text.lines().next().unwrap_or_default().to_string(),
            str::to_string,
        )
}

/// Finds inheritance cycles. Each class has at most one parent, so each walk is a single chain.
fn check_inheritance(schema: &Schema, index: &Index<'_>, diags: &mut Vec<Diagnostic>) {
    let parent: HashMap<&str, &str> = schema
        .classes
        .iter()
        .filter_map(|c| {
            let p = c.is_a.as_ref()?.value.as_str();
            index
                .classes
                .contains_key(p)
                .then_some((c.name.value.as_str(), p))
        })
        .collect();
    let order: HashMap<&str, usize> = index
        .class_names
        .iter()
        .enumerate()
        .map(|(i, n)| (*n, i))
        .collect();
    // Classes whose chain of parents is already known to be finished.
    let mut done: HashSet<&str> = HashSet::new();
    for class in &schema.classes {
        let mut path: Vec<&str> = Vec::new();
        let mut current = Some(class.name.value.as_str());
        while let Some(name) = current {
            if done.contains(name) {
                break;
            }
            if let Some(start) = path.iter().position(|p| *p == name) {
                report_cycle(&path[start..], index, &order, diags);
                break;
            }
            path.push(name);
            current = parent.get(name).copied();
        }
        done.extend(path);
    }
}

fn report_cycle(
    cycle: &[&str],
    index: &Index<'_>,
    order: &HashMap<&str, usize>,
    diags: &mut Vec<Diagnostic>,
) {
    // Reported once per cycle, at the parent of the class that is declared first.
    let Some(first) = cycle
        .iter()
        .copied()
        .min_by_key(|n| order.get(n).copied().unwrap_or(usize::MAX))
    else {
        return;
    };
    let Some(class) = index.classes.get(first) else {
        return;
    };
    let Some(is_a) = &class.is_a else {
        return;
    };
    let message = if cycle.len() == 1 {
        format!("class '{first}' inherits from itself")
    } else {
        let mut chain = cycle.to_vec();
        chain.push(first);
        format!("inheritance cycle: {}", chain.join(" -> "))
    };
    diags.push(
        Diagnostic::new("LAT-E004", is_a.pos, is_a.len, message).with_help(
            "a class has one parent, and the chain of parents must end at a class with no parent",
        ),
    );
}

/// Hints about things that are declared but never used. Only run when there are no errors.
fn check_unused(
    schema: &Schema,
    authored_classes: usize,
    authored_enums: usize,
    diags: &mut Vec<Diagnostic>,
) {
    let classes = &schema.classes[..authored_classes];
    let enums = &schema.enums[..authored_enums];
    let used_types: HashSet<&str> = classes
        .iter()
        .flat_map(|c| c.attributes.iter())
        .filter_map(|a| a.ty.as_ref())
        .map(|t| t.value.as_str())
        .collect();
    for enum_def in enums {
        if !used_types.contains(enum_def.name.value.as_str()) {
            diags.push(
                Diagnostic::new(
                    "LAT-H001",
                    enum_def.name.pos,
                    enum_def.name.len,
                    format!("enum '{}' is never used", enum_def.name.value),
                )
                .with_help("use it as the type of an attribute, or remove it"),
            );
        }
    }
    // With one class there is nothing to link it to, so the hint would be noise.
    if classes.len() < 2 {
        return;
    }
    let targets: HashSet<&str> = classes
        .iter()
        .flat_map(|c| c.relations.iter())
        .filter_map(|r| r.to.as_ref())
        .chain(classes.iter().filter_map(|c| c.is_a.as_ref()))
        .map(|t| t.value.as_str())
        .collect();
    for class in classes {
        let linked = !class.relations.is_empty()
            || class.is_a.is_some()
            || targets.contains(class.name.value.as_str());
        if !linked {
            diags.push(
                Diagnostic::new(
                    "LAT-H001",
                    class.name.pos,
                    class.name.len,
                    format!("class '{}' is never used", class.name.value),
                )
                .with_help("link it to another class with a relation or a parent, or remove it"),
            );
        }
    }
}
