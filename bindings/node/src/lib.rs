//! The Node library for Lattice. It is a thin layer over the Rust core: each method calls the core's `Project` and
//! converts what it returns to a JavaScript value. It adds no rules of its own, so a call gives what the `lattice`
//! command gives. A refusal is an error with a `code`, and the findings behind it are in a `diagnostics` array.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;

use napi::bindgen_prelude::{Function, JsObjectValue, Object};
use napi::{Env, Error, Result, Status};
use napi_derive::napi;

use lattice_ontology::add::{AttributeSpec, Change as AddChange, RelationSpec};
use lattice_ontology::diagnostic::Diagnostic as CoreDiagnostic;
use lattice_ontology::export::Format;
use lattice_ontology::query::{
    AttributeInfo as CoreAttribute, ClassInfo as CoreClass, EnumInfo as CoreEnum,
    MetricInfo as CoreMetric, RelationInfo as CoreRelation, Review as CoreReview,
};
use lattice_ontology::records::{
    FollowedRecord as CoreFollowedRecord, QueryOptions as CoreQueryOptions,
    QueryRecord as CoreQueryRecord, TotalsOptions as CoreTotalsOptions,
};
use lattice_ontology::{OpenError, Project as CoreProject, ProjectError, Severity};

/// A finding about a design, as JavaScript reads it.
#[napi(object, use_nullable = true)]
pub struct Diagnostic {
    /// The code, such as LAT-E002.
    pub code: String,
    /// `error`, `warning`, or `hint`.
    pub severity: String,
    pub message: String,
    /// The line and the column, counted from 1 in characters.
    pub line: u32,
    pub column: u32,
    /// How many characters the finding underlines, from its place.
    pub length: u32,
    pub hint: Option<String>,
}

/// How many findings a design has of each severity.
#[napi(object)]
pub struct Counts {
    pub errors: u32,
    pub warnings: u32,
    pub hints: u32,
}

/// An enum and its values, in the order the file lists them.
#[napi(object, use_nullable = true)]
pub struct EnumInfo {
    pub name: String,
    pub iri: Option<String>,
    pub deprecated: Option<String>,
    pub description: Option<String>,
    pub values: Vec<String>,
    pub value_details: Vec<EnumValueInfo>,
    /// The person or team that answers for it.
    pub owned_by: Option<String>,
    pub review: Option<Review>,
}

#[napi(object, use_nullable = true)]
pub struct EnumValueInfo {
    pub name: String,
    pub iri: Option<String>,
    pub deprecated: Option<String>,
}

/// An attribute with the rules that the file states. `owner` is the class that declares it. The numbers are the
/// numbers as written, since a JavaScript number cannot keep every digit.
#[napi(object, use_nullable = true)]
pub struct AttributeInfo {
    pub name: String,
    pub iri: Option<String>,
    pub deprecated: Option<String>,
    pub owner: String,
    #[napi(js_name = "type")]
    pub ty: String,
    pub required: bool,
    pub unique: bool,
    pub many: bool,
    pub pattern: Option<String>,
    pub min: Option<String>,
    pub max: Option<String>,
    pub unit: Option<String>,
    pub description: Option<String>,
    pub synonyms: Vec<String>,
    pub examples: Vec<String>,
}

/// A relation. `owner` is the class that declares it, and `target` is the class it points to.
#[napi(object, use_nullable = true)]
pub struct RelationInfo {
    pub name: String,
    pub iri: Option<String>,
    pub deprecated: Option<String>,
    pub owner: String,
    pub target: String,
    pub required: bool,
    pub many: bool,
    pub inverse: Option<String>,
    pub description: Option<String>,
}

/// Who last agreed with a definition. `current` is false when it changed after that.
#[napi(object)]
pub struct Review {
    pub by: String,
    pub date: String,
    pub current: bool,
}

/// A named total, such as `revenue`. `owner` is the class that declares it.
#[napi(object, use_nullable = true)]
pub struct MetricInfo {
    pub name: String,
    pub deprecated: Option<String>,
    pub owner: String,
    /// `count`, or a total such as `sum:items.price` or `revenue / count`.
    pub total: String,
    /// The records that count, as query filters.
    pub filters: Vec<String>,
    pub description: Option<String>,
    pub synonyms: Vec<String>,
    /// The person or team that answers for it.
    pub owned_by: Option<String>,
    pub review: Option<Review>,
}

/// A class, with its own members and the members that it inherits.
#[napi(object, use_nullable = true)]
pub struct ClassInfo {
    pub name: String,
    pub iri: Option<String>,
    pub deprecated: Option<String>,
    pub description: Option<String>,
    /// The parent class, which the file names with `is_a`.
    pub parent: Option<String>,
    pub is_abstract: bool,
    pub synonyms: Vec<String>,
    pub examples: Vec<String>,
    pub attributes: Vec<AttributeInfo>,
    pub relations: Vec<RelationInfo>,
    pub metrics: Vec<MetricInfo>,
    /// The person or team that answers for it.
    pub owned_by: Option<String>,
    pub review: Option<Review>,
}

/// One difference between two designs.
#[napi(object)]
pub struct DesignChange {
    /// `breaking`, `additive`, or `cosmetic`.
    pub category: String,
    pub location: String,
    pub message: String,
}

/// Options for the methods that change the design. With `write`, the file is changed as `lattice add` changes it.
#[napi(object)]
pub struct WriteOptions {
    pub write: Option<bool>,
}

/// Something the ontology defines, such as the attribute `Order.status`.
#[napi(object)]
pub struct FoundTerm {
    /// `class`, `attribute`, `relation`, `metric`, or `enum`.
    pub kind: String,
    pub name: String,
    /// The type of an attribute, the target of a relation, or what a metric works out.
    #[napi(js_name = "type")]
    pub ty: Option<String>,
    pub description: Option<String>,
    pub synonyms: Vec<String>,
    pub values: Vec<String>,
    pub deprecated: Option<String>,
    /// The person or team that answers for it.
    pub owned_by: Option<String>,
    pub review: Option<Review>,
}

/// Filters and relation targets to include in a record query.
#[napi(object)]
pub struct RecordQueryOptions {
    pub filters: Option<Vec<String>>,
    pub follow: Option<Vec<String>>,
    /// Only one record for each value of `forEach`: the one with the largest value of this field, such as
    /// `placed_at` for the latest order of each customer.
    pub latest: Option<String>,
    /// The field that `latest` keeps a record for, such as `customer.id`.
    pub for_each: Option<String>,
    /// Filters on the records that `latest` kept.
    pub then_where: Option<Vec<String>>,
    /// Inclusive RFC 3339 event-time cutoff.
    pub as_of: Option<String>,
    /// What to order by, such as `placed_at`, or `placed_at:desc` for the largest first.
    pub sort: Option<Vec<String>>,
    /// The most records to return.
    pub limit: Option<u32>,
}

/// What to work out about the records a query matches, such as `totals: ['sum:items.price']`.
#[napi(object)]
pub struct TotalsQueryOptions {
    pub totals: Option<Vec<String>>,
    pub group_by: Option<Vec<String>>,
    /// Only the groups that match these filters on the answer, such as `sum:items.price>100`.
    pub having: Option<Vec<String>>,
    /// An entry of `groupBy`, to get how many groups it has, in `count`, instead of the groups.
    pub count_groups: Option<String>,
    pub filters: Option<Vec<String>>,
    /// Only one record for each value of `forEach`: the one with the largest value of this field, such as
    /// `placed_at` for the latest order of each customer.
    pub latest: Option<String>,
    /// The field that `latest` keeps a record for, such as `customer.id`.
    pub for_each: Option<String>,
    /// Filters on the records that `latest` kept.
    pub then_where: Option<Vec<String>>,
    /// Inclusive RFC 3339 event-time cutoff.
    pub as_of: Option<String>,
    /// What to order by: entries of `totals` or `groupBy`, such as `count:desc` for the largest first.
    pub sort: Option<Vec<String>>,
    /// The most groups to return.
    pub limit: Option<u32>,
}

/// The totals of one group, keyed by the text that asked for them.
#[napi(object)]
pub struct TotalsResult {
    pub group: HashMap<String, serde_json::Value>,
    pub totals: HashMap<String, serde_json::Value>,
}

/// A record returned by a query. Attribute values keep their JSON types.
#[napi(object, use_nullable = true)]
pub struct RecordQueryResult {
    pub class: String,
    pub id: String,
    pub attrs: HashMap<String, serde_json::Value>,
    pub relations: HashMap<String, Vec<String>>,
    pub source: Option<String>,
    pub valid_from: Option<String>,
    pub valid_to: Option<String>,
    pub updated_at: String,
    pub followed: HashMap<String, Vec<FollowedQueryResult>>,
}

/// A one-level relation target included in a query result.
#[napi(object, use_nullable = true)]
pub struct FollowedQueryResult {
    pub class: String,
    pub id: String,
    pub attrs: HashMap<String, serde_json::Value>,
    pub relations: HashMap<String, Vec<String>>,
    pub source: Option<String>,
    pub valid_from: Option<String>,
    pub valid_to: Option<String>,
    pub updated_at: String,
}

/// One design: its file, its text, and what the checks found. Each method runs an operation of the `lattice` command
/// on it. A design with errors refuses the operations with an error whose `code` is `LATTICE_VALIDATION`.
#[napi]
pub struct Project {
    inner: CoreProject,
}

#[napi]
impl Project {
    /// Reads the design in a folder, through its ontology.yaml, or in a file, and checks it. A design with errors is
    /// still returned, so that its findings can be read. A file that cannot be read throws an error whose `code` is
    /// the file error's code, such as `ENOENT`.
    #[napi(factory)]
    pub fn open(env: Env, path: String) -> Result<Project> {
        CoreProject::open(&PathBuf::from(path))
            .map(|inner| Project { inner })
            .map_err(|error| open_error(&env, error))
    }

    /// Checks a design that is already in memory. It has no file, so it cannot be changed on disk.
    #[napi(factory)]
    pub fn from_text(text: String) -> Project {
        Project {
            inner: CoreProject::from_text(&text),
        }
    }

    /// The file that the design was read from, or `null` for a design from text.
    #[napi(getter)]
    pub fn path(&self) -> Option<String> {
        self.inner.path().map(|path| path.display().to_string())
    }

    /// The text of the design, as it was read.
    #[napi(getter)]
    pub fn text(&self) -> String {
        self.inner.text().to_string()
    }

    /// Whether the design has no errors. Only a valid design can be queried, shown, exported, or changed.
    #[napi]
    pub fn is_valid(&self) -> bool {
        self.inner.schema().is_some()
    }

    /// How many findings there are of each severity.
    #[napi]
    pub fn counts(&self) -> Counts {
        let report = self.inner.report();
        Counts {
            errors: count(report.count(Severity::Error)),
            warnings: count(report.count(Severity::Warning)),
            hints: count(report.count(Severity::Hint)),
        }
    }

    /// Every finding, in the order of the file.
    #[napi]
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        findings(&self.inner.report().diagnostics)
    }

    /// The whole design, as the `lattice show` command prints it.
    #[napi]
    pub fn show(&self, env: Env) -> Result<String> {
        self.inner
            .show()
            .map_err(|error| project_error(&env, error))
    }

    /// One class, as `lattice show NAME` prints it, with the members that it inherits.
    #[napi]
    pub fn show_class(&self, env: Env, name: String) -> Result<String> {
        self.inner
            .show_class(&name)
            .map_err(|error| project_error(&env, error))
    }

    /// The canonical layout that `lattice fmt` writes. The design is not changed.
    #[napi]
    pub fn canonical_text(&self, env: Env) -> Result<String> {
        self.inner
            .canonical_text()
            .map_err(|error| project_error(&env, error))
    }

    /// The design in one format: `owl`, `shacl`, `jsonschema`, `python`, `typescript`, `markdown`, `linkml`, or `ossie`. The text is what
    /// `lattice export` writes.
    #[napi]
    pub fn export(&self, env: Env, format: String) -> Result<String> {
        let Some(chosen) = Format::from_name(&format) else {
            let names: Vec<&str> = Format::ALL.iter().map(|known| known.name()).collect();
            let message = format!(
                "'{format}' is not a format. Choose one of: {}.",
                names.join(", ")
            );
            return Err(throw(&env, "ERR_INVALID_ARG_VALUE", &message, None));
        };
        self.inner
            .export(chosen)
            .map_err(|error| project_error(&env, error))
    }

    /// The names of the classes, in the order the file lists them.
    #[napi]
    pub fn classes(&self, env: Env) -> Result<Vec<String>> {
        self.inner
            .classes()
            .map_err(|error| project_error(&env, error))
    }

    /// The enums, with their values in the order the file lists them.
    #[napi]
    pub fn enums(&self, env: Env) -> Result<Vec<EnumInfo>> {
        let enums = self
            .inner
            .enums()
            .map_err(|error| project_error(&env, error))?;
        Ok(enums.into_iter().map(enum_js).collect())
    }

    /// One class, with its own members and the members that it inherits. Each member names the class that declares
    /// it.
    #[napi]
    pub fn class_info(&self, env: Env, name: String) -> Result<ClassInfo> {
        let info = self
            .inner
            .class(&name)
            .map_err(|error| project_error(&env, error))?;
        Ok(class_js(info))
    }

    /// The terms that a few words are about, best match first. The limit is 10 when none is given.
    #[napi]
    pub fn find(&self, env: Env, text: String, limit: Option<u32>) -> Result<Vec<FoundTerm>> {
        let found = self
            .inner
            .find(&text, limit.unwrap_or(10) as usize)
            .map_err(|error| project_error(&env, error))?;
        Ok(found
            .into_iter()
            .map(|term| FoundTerm {
                kind: term.kind.to_string(),
                name: term.name,
                ty: term.ty,
                description: term.description,
                synonyms: term.synonyms,
                values: term.values,
                deprecated: term.deprecated,
                owned_by: term.owned_by,
                review: term.review.map(review_js),
            })
            .collect())
    }

    /// Query records stored beside this project's schema.
    #[napi]
    pub fn query_records(
        &self,
        env: Env,
        class_name: String,
        options: Option<RecordQueryOptions>,
    ) -> Result<Vec<RecordQueryResult>> {
        let options = options.unwrap_or(RecordQueryOptions {
            filters: None,
            follow: None,
            latest: None,
            for_each: None,
            then_where: None,
            as_of: None,
            sort: None,
            limit: None,
        });
        let core_options = CoreQueryOptions {
            filters: options.filters.unwrap_or_default(),
            follow: options.follow.unwrap_or_default(),
            latest: options.latest,
            for_each: options.for_each,
            then_where: options.then_where.unwrap_or_default(),
            as_of: options.as_of,
            sort: options.sort.unwrap_or_default(),
            limit: options.limit.map(|limit| limit as usize),
        };
        let records = self
            .inner
            .query_records(&class_name, &core_options)
            .map_err(|error| project_error(&env, error))?;
        Ok(records.into_iter().map(query_record_js).collect())
    }

    /// Work out totals, such as a count or a sum, over the records a query matches.
    #[napi]
    pub fn query_totals(
        &self,
        env: Env,
        class_name: String,
        options: Option<TotalsQueryOptions>,
    ) -> Result<Vec<TotalsResult>> {
        let options = options.unwrap_or(TotalsQueryOptions {
            totals: None,
            group_by: None,
            having: None,
            count_groups: None,
            filters: None,
            latest: None,
            for_each: None,
            then_where: None,
            as_of: None,
            sort: None,
            limit: None,
        });
        let query = CoreQueryOptions {
            filters: options.filters.unwrap_or_default(),
            follow: Vec::new(),
            latest: options.latest,
            for_each: options.for_each,
            then_where: options.then_where.unwrap_or_default(),
            as_of: options.as_of,
            sort: options.sort.unwrap_or_default(),
            limit: options.limit.map(|limit| limit as usize),
        };
        let wanted = CoreTotalsOptions {
            totals: options.totals.unwrap_or_default(),
            group_by: options.group_by.unwrap_or_default(),
            having: options.having.unwrap_or_default(),
            count_groups: options.count_groups,
        };
        let rows = self
            .inner
            .query_totals(&class_name, &query, &wanted)
            .map_err(|error| project_error(&env, error))?;
        Ok(rows
            .into_iter()
            .map(|row| TotalsResult {
                group: row.group.into_iter().collect(),
                totals: row.totals.into_iter().collect(),
            })
            .collect())
    }

    /// Runs the competency questions in `competency-questions.json` beside the design, as `lattice test` does.
    #[napi]
    pub fn run_questions(&self, env: Env) -> Result<QuestionReport> {
        let report = self
            .inner
            .run_questions()
            .map_err(|error| project_error(&env, error))?;
        Ok(QuestionReport {
            passed: report.passed,
            questions: report
                .questions
                .into_iter()
                .map(|question| QuestionResult {
                    number: question.number as u32,
                    question: question.question,
                    passed: question.passed,
                    expected: question.expected,
                    actual: question.actual,
                })
                .collect(),
        })
    }

    /// The differences from this design to `other`. Both designs must have no errors.
    #[napi]
    pub fn diff(&self, env: Env, other: &Project) -> Result<Vec<DesignChange>> {
        let changes = self
            .inner
            .diff(&other.inner)
            .map_err(|error| project_error(&env, error))?;
        Ok(changes
            .into_iter()
            .map(|change| DesignChange {
                category: change.category.label().to_string(),
                location: change.location,
                message: change.message,
            })
            .collect())
    }

    /// Adds a class, and returns the new text. With `write`, the file is changed as `lattice add` changes it, and this
    /// project then describes the new text.
    #[napi]
    pub fn add_class(
        &mut self,
        env: Env,
        name: String,
        options: Option<WriteOptions>,
    ) -> Result<String> {
        let change = AddChange::Class { name };
        self.apply(&env, &change, writes(options))
    }

    /// Adds an attribute to a class, and returns the new text. The spec is `name:type`, with `:required`, `:unique`,
    /// and `:many` after it when wanted, such as `total:decimal:required`.
    #[napi]
    pub fn add_attribute(
        &mut self,
        env: Env,
        class_name: String,
        spec: String,
        options: Option<WriteOptions>,
    ) -> Result<String> {
        let spec = AttributeSpec::parse(&spec).map_err(|error| add_error(&env, error))?;
        let change = AddChange::Attribute {
            class: class_name,
            spec,
        };
        self.apply(&env, &change, writes(options))
    }

    /// Adds a relation to a class, and returns the new text. The spec is `name:TARGET:one` or `name:TARGET:many`, with
    /// `:required` after it when wanted, such as `placed_by:Customer:one:required`.
    #[napi]
    pub fn add_relation(
        &mut self,
        env: Env,
        class_name: String,
        spec: String,
        options: Option<WriteOptions>,
    ) -> Result<String> {
        let spec = RelationSpec::parse(&spec).map_err(|error| add_error(&env, error))?;
        let change = AddChange::Relation {
            class: class_name,
            spec,
        };
        self.apply(&env, &change, writes(options))
    }
}

impl Project {
    /// Adds the change to the text, or, with `write`, to the file. Returns the text that the project now has.
    fn apply(&mut self, env: &Env, change: &AddChange, write: bool) -> Result<String> {
        let outcome = if write {
            self.inner
                .add_to_file(change)
                .map(|()| self.inner.text().to_string())
        } else {
            self.inner.add_text(change)
        };
        outcome.map_err(|error| project_error(env, error))
    }
}

/// Runs the `lattice` command with the arguments, which are the words after `lattice` on the command line, and
/// returns its exit code. The output goes to the process's standard output and standard error, or to the `stdout`
/// and `stderr` functions of the optional streams object, which receive each piece of text in order.
#[napi]
pub fn run_cli(args: Vec<String>, streams: Option<Object<'_>>) -> Result<u32> {
    let (stdout, stderr) = match streams {
        Some(streams) => (
            streams.get_named_property::<Option<Function<'_, String, ()>>>("stdout")?,
            streams.get_named_property::<Option<Function<'_, String, ()>>>("stderr")?,
        ),
        None => (None, None),
    };
    let mut js_stdout = stdout.map(|callback| JsStream { callback });
    let mut js_stderr = stderr.map(|callback| JsStream { callback });
    let process_stdout = io::stdout();
    let process_stderr = io::stderr();
    let mut process_stdout = process_stdout.lock();
    let mut process_stderr = process_stderr.lock();
    let out: &mut dyn Write = match js_stdout.as_mut() {
        Some(stream) => stream,
        None => &mut process_stdout,
    };
    let err: &mut dyn Write = match js_stderr.as_mut() {
        Some(stream) => stream,
        None => &mut process_stderr,
    };
    let args =
        std::iter::once(OsString::from("lattice")).chain(args.into_iter().map(OsString::from));
    Ok(u32::from(lattice_ontology::cli::run_with(args, out, err)))
}

/// A JavaScript function that receives text, as a Rust writer. Each write calls the function with the text, so the
/// text arrives in the order the command wrote it.
struct JsStream<'env> {
    callback: Function<'env, String, ()>,
}

impl Write for JsStream<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let text = std::str::from_utf8(bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        self.callback
            .call(text.to_string())
            .map_err(|error| io::Error::other(error.to_string()))?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Whether the options ask for the change to be written to the file. It is not written by default.
fn writes(options: Option<WriteOptions>) -> bool {
    options.and_then(|options| options.write).unwrap_or(false)
}

fn count(value: usize) -> u32 {
    value as u32
}

fn diagnostic(finding: &CoreDiagnostic) -> Diagnostic {
    Diagnostic {
        code: finding.code.to_string(),
        severity: finding.severity().label().to_string(),
        message: finding.message.clone(),
        line: count(finding.pos.line),
        column: count(finding.pos.col),
        length: count(finding.len),
        hint: finding.help.clone(),
    }
}

fn findings(diagnostics: &[CoreDiagnostic]) -> Vec<Diagnostic> {
    diagnostics.iter().map(diagnostic).collect()
}

fn enum_js(info: CoreEnum) -> EnumInfo {
    EnumInfo {
        name: info.name,
        iri: info.iri,
        deprecated: info.deprecated,
        description: info.description,
        values: info.values,
        value_details: info
            .value_details
            .into_iter()
            .map(|value| EnumValueInfo {
                name: value.name,
                iri: value.iri,
                deprecated: value.deprecated,
            })
            .collect(),
        owned_by: info.owned_by,
        review: info.review.map(review_js),
    }
}

fn attribute_js(info: CoreAttribute) -> AttributeInfo {
    AttributeInfo {
        name: info.name,
        iri: info.iri,
        deprecated: info.deprecated,
        owner: info.owner,
        ty: info.ty,
        required: info.required,
        unique: info.unique,
        many: info.many,
        pattern: info.pattern,
        min: info.min.map(|number| number.text),
        max: info.max.map(|number| number.text),
        unit: info.unit,
        description: info.description,
        synonyms: info.synonyms,
        examples: info.examples,
    }
}

fn metric_js(info: CoreMetric) -> MetricInfo {
    MetricInfo {
        name: info.name,
        deprecated: info.deprecated,
        owner: info.owner,
        total: info.total,
        filters: info.filters,
        description: info.description,
        synonyms: info.synonyms,
        owned_by: info.owned_by,
        review: info.review.map(review_js),
    }
}

fn review_js(review: CoreReview) -> Review {
    Review {
        by: review.by,
        date: review.date,
        current: review.current,
    }
}

fn relation_js(info: CoreRelation) -> RelationInfo {
    RelationInfo {
        name: info.name,
        iri: info.iri,
        deprecated: info.deprecated,
        owner: info.owner,
        target: info.target,
        required: info.required,
        many: info.many,
        inverse: info.inverse,
        description: info.description,
    }
}

fn query_record_js(record: CoreQueryRecord) -> RecordQueryResult {
    RecordQueryResult {
        class: record.class,
        id: record.id,
        attrs: record.attrs.into_iter().collect(),
        relations: record.relations.into_iter().collect(),
        source: record.source,
        valid_from: record.valid_from,
        valid_to: record.valid_to,
        updated_at: record.updated_at,
        followed: record
            .followed
            .into_iter()
            .map(|(name, records)| (name, records.into_iter().map(followed_record_js).collect()))
            .collect(),
    }
}

fn followed_record_js(record: CoreFollowedRecord) -> FollowedQueryResult {
    FollowedQueryResult {
        class: record.class,
        id: record.id,
        attrs: record.attrs.into_iter().collect(),
        relations: record.relations.into_iter().collect(),
        source: record.source,
        valid_from: record.valid_from,
        valid_to: record.valid_to,
        updated_at: record.updated_at,
    }
}

fn class_js(info: CoreClass) -> ClassInfo {
    ClassInfo {
        name: info.name,
        iri: info.iri,
        deprecated: info.deprecated,
        description: info.description,
        parent: info.parent,
        is_abstract: info.is_abstract,
        synonyms: info.synonyms,
        examples: info.examples,
        attributes: info.attributes.into_iter().map(attribute_js).collect(),
        relations: info.relations.into_iter().map(relation_js).collect(),
        metrics: info.metrics.into_iter().map(metric_js).collect(),
        owned_by: info.owned_by,
        review: info.review.map(review_js),
    }
}

/// The code that a file error has. The three common failures have the code that Node gives them, and a name that is
/// not a valid path has Node's code for that. Any other failure has the code of this library, so that no code is
/// invented for it. Several kinds, such as a full disk, are still unstable in the standard library, so they are not
/// matched here.
fn file_code(kind: io::ErrorKind) -> &'static str {
    match kind {
        io::ErrorKind::NotFound => "ENOENT",
        io::ErrorKind::PermissionDenied => "EACCES",
        io::ErrorKind::AlreadyExists => "EEXIST",
        io::ErrorKind::InvalidInput => "ERR_INVALID_ARG_VALUE",
        _ => "LATTICE_ERROR",
    }
}

/// Throws a JavaScript error with a `code`, and the findings in a `diagnostics` array when there are any. It returns
/// the error that tells napi the exception is already thrown, so the caller returns it unchanged.
fn throw(env: &Env, code: &str, message: &str, findings: Option<Vec<Diagnostic>>) -> Error {
    let thrown = env
        .create_error(Error::new(Status::GenericFailure, message))
        .and_then(|mut error| {
            error.set_named_property("code", code)?;
            if let Some(findings) = findings {
                error.set_named_property("diagnostics", findings)?;
            }
            env.throw(error)
        });
    match thrown {
        Ok(()) => Error::new(Status::PendingException, message),
        Err(error) => error,
    }
}

/// The error for an operation that did not run. A design with errors carries its findings, and a file error carries
/// the code of the file error.
fn project_error(env: &Env, failure: ProjectError) -> Error {
    let message = failure.to_string();
    match &failure {
        ProjectError::Invalid(report) => throw(
            env,
            "LATTICE_VALIDATION",
            &message,
            Some(findings(&report.diagnostics)),
        ),
        ProjectError::Export(lattice_ontology::export::ExportError::Problems(problems)) => {
            throw(env, "LATTICE_EXPORT", &message, Some(findings(problems)))
        }
        ProjectError::File { error, .. } => throw(env, file_code(error.kind()), &message, None),
        _ => throw(env, "LATTICE_ERROR", &message, None),
    }
}

fn add_error(env: &Env, error: lattice_ontology::add::AddError) -> Error {
    project_error(env, ProjectError::Add(error))
}

fn open_error(env: &Env, error: OpenError) -> Error {
    let message = error.to_string();
    match &error {
        OpenError::Read { error: source, .. } => {
            throw(env, file_code(source.kind()), &message, None)
        }
    }
}

/// The outcome of every competency question. `passed` is true only when all of them pass.
#[napi(object)]
pub struct QuestionReport {
    pub passed: bool,
    pub questions: Vec<QuestionResult>,
}

/// One question: its number from 1, its text, whether it passed, and the expected and actual rows.
#[napi(object)]
pub struct QuestionResult {
    pub number: u32,
    pub question: String,
    pub passed: bool,
    pub expected: serde_json::Value,
    pub actual: serde_json::Value,
}
