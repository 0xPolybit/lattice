//! The Python library for Lattice. It is a thin layer over the Rust core: each method calls the core's
//! `Project` and converts what it returns to a Python value. It adds no rules of its own, so a call gives
//! what the `lattice` command gives.

use std::ffi::OsString;
use std::path::PathBuf;

use pyo3::create_exception;
use pyo3::exceptions::{
    PyException, PyFileExistsError, PyFileNotFoundError, PyOSError, PyPermissionError, PyValueError,
};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyModule};

use lattice_ontology::add::{AddError, AttributeSpec, Change, RelationSpec};
use lattice_ontology::diagnostic::Diagnostic;
use lattice_ontology::export::Format;
use lattice_ontology::query::{
    AttributeInfo, ClassInfo, EnumInfo, MetricInfo, RelationInfo, Review,
};
use lattice_ontology::records::{QueryOptions, TotalsOptions};
use lattice_ontology::schema::Number;
use lattice_ontology::{OpenError, Project, ProjectError, Severity};

// The exceptions are named for the package, so that their repr and pickling use the name that
// `import lattice_ontology` gives.
create_exception!(
    lattice_ontology,
    LatticeError,
    PyException,
    "A design cannot be read, checked, changed, or exported. The message says why."
);

create_exception!(
    lattice_ontology,
    ValidationError,
    LatticeError,
    "The design has errors, so the operation did not run. The diagnostics attribute lists each finding."
);

create_exception!(
    lattice_ontology,
    ExportError,
    LatticeError,
    "The design is valid, but the format cannot express it. The diagnostics attribute lists each problem."
);

/// One design: its file, its text, and what the checks found. Each method runs an operation of the
/// `lattice` command on it. A design with errors refuses the operations with a `ValidationError`.
#[pyclass(name = "Project", module = "lattice_ontology")]
pub struct PyProject {
    inner: Project,
}

#[pymethods]
impl PyProject {
    /// Reads the design in a folder, through its `ontology.yaml`, or in a file, and checks it. A design
    /// with errors is still returned, so that its findings can be read.
    #[staticmethod]
    fn open(path: PathBuf) -> PyResult<Self> {
        Project::open(&path)
            .map(|inner| Self { inner })
            .map_err(open_error)
    }

    /// Checks a design that is already in memory. It has no file, so it cannot be changed on disk.
    #[staticmethod]
    fn from_text(text: &str) -> Self {
        Self {
            inner: Project::from_text(text),
        }
    }

    /// The file that the design was read from, or `None` for a design from text.
    #[getter]
    fn path(&self) -> Option<String> {
        self.inner.path().map(|path| path.display().to_string())
    }

    /// The text of the design, as it was read.
    #[getter]
    fn text(&self) -> String {
        self.inner.text().to_string()
    }

    /// Whether the design has no errors. Only a valid design can be queried, shown, exported, or changed.
    fn is_valid(&self) -> bool {
        self.inner.schema().is_some()
    }

    /// How many findings there are, as a dict with `errors`, `warnings`, and `hints`.
    fn counts<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let report = self.inner.report();
        let counts = PyDict::new(py);
        counts.set_item("errors", report.count(Severity::Error))?;
        counts.set_item("warnings", report.count(Severity::Warning))?;
        counts.set_item("hints", report.count(Severity::Hint))?;
        Ok(counts)
    }

    /// Every finding, in the order of the file. Each one is a dict with `code`, `severity`, `message`,
    /// `line`, `column`, `length`, and `hint`.
    fn diagnostics<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        diagnostic_list(py, &self.inner.report().diagnostics)
    }

    /// The whole design, as the `lattice show` command prints it.
    fn show(&self, py: Python<'_>) -> PyResult<String> {
        self.inner.show().map_err(|error| project_error(py, error))
    }

    /// One class, as `lattice show NAME` prints it, with the members that it inherits.
    fn show_class(&self, py: Python<'_>, name: &str) -> PyResult<String> {
        self.inner
            .show_class(name)
            .map_err(|error| project_error(py, error))
    }

    /// The canonical layout that `lattice fmt` writes. The design is not changed.
    fn canonical_text(&self, py: Python<'_>) -> PyResult<String> {
        self.inner
            .canonical_text()
            .map_err(|error| project_error(py, error))
    }

    /// The design in one format: `owl`, `shacl`, `jsonschema`, `python`, `typescript`, `markdown`, `linkml`, or `ossie`.
    /// The text is what `lattice export` writes.
    fn export(&self, py: Python<'_>, format: &str) -> PyResult<String> {
        let Some(chosen) = Format::from_name(format) else {
            let names: Vec<&str> = Format::ALL.iter().map(|known| known.name()).collect();
            return Err(PyValueError::new_err(format!(
                "'{format}' is not a format. Choose one of: {}.",
                names.join(", ")
            )));
        };
        self.inner
            .export(chosen)
            .map_err(|error| project_error(py, error))
    }

    /// The names of the classes, in the order the file lists them.
    fn classes(&self, py: Python<'_>) -> PyResult<Vec<String>> {
        self.inner
            .classes()
            .map_err(|error| project_error(py, error))
    }

    /// The enums, as dicts with `name`, `description`, and `values`.
    fn enums<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        let enums = self
            .inner
            .enums()
            .map_err(|error| project_error(py, error))?;
        let list = PyList::empty(py);
        for info in &enums {
            list.append(enum_dict(py, info)?)?;
        }
        Ok(list)
    }

    /// One class, as a dict with its own members and the members that it inherits. Each member names the
    /// class that declares it. A number is an `int` when it is written as a whole number, and a `Decimal`
    /// otherwise, so that it keeps every digit as it was written.
    fn class_info<'py>(&self, py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyDict>> {
        let info = self
            .inner
            .class(name)
            .map_err(|error| project_error(py, error))?;
        class_dict(py, &info)
    }

    /// The terms that a few words are about, best match first, as dictionaries with `kind` and `name`, and
    /// `type`, `description`, `synonyms`, `values`, and `deprecated` where the design has them.
    #[pyo3(signature = (text, *, limit=10))]
    fn find<'py>(&self, py: Python<'py>, text: &str, limit: usize) -> PyResult<Bound<'py, PyAny>> {
        let found = self
            .inner
            .find(text, limit)
            .map_err(|error| project_error(py, error))?;
        let json = serde_json::to_string(&found)
            .map_err(|error| PyValueError::new_err(format!("cannot encode terms: {error}")))?;
        json_to_python(py, json)
    }

    /// Query records in the project. Filters use `field=value`, `field~text`, comparisons such as `age>=18`,
    /// `field!=value`, `field=[a, b]`, or `field is missing`. `sort` holds attributes such as `placed_at`, or
    /// `placed_at:desc` for the largest first, and `limit` is the most records to return.
    /// `latest='placed_at', for_each='customer.id'` keeps the latest order of each customer, and `then_where`
    /// filters the records that were kept.
    /// The result is a list of dictionaries; JSON decimal values become `decimal.Decimal` to retain their digits.
    #[pyo3(signature = (class_name, *, filters=None, follow=None, as_of=None, sort=None, limit=None, latest=None, for_each=None, then_where=None))]
    fn query_records<'py>(
        &self,
        py: Python<'py>,
        class_name: &str,
        filters: Option<Vec<String>>,
        follow: Option<Vec<String>>,
        as_of: Option<String>,
        sort: Option<Vec<String>>,
        limit: Option<usize>,
        latest: Option<String>,
        for_each: Option<String>,
        then_where: Option<Vec<String>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let options = QueryOptions {
            filters: filters.unwrap_or_default(),
            follow: follow.unwrap_or_default(),
            latest,
            for_each,
            then_where: then_where.unwrap_or_default(),
            as_of,
            sort: sort.unwrap_or_default(),
            limit,
        };
        let records = self
            .inner
            .query_records(class_name, &options)
            .map_err(|error| project_error(py, error))?;
        let json = serde_json::to_string(&records).map_err(|error| {
            PyValueError::new_err(format!("cannot encode query results: {error}"))
        })?;
        json_to_python(py, json)
    }

    /// Work out totals over the records a query matches. `totals` holds `count`, or `sum:`, `average:`, `min:`,
    /// `max:`, or `distinct:` with an attribute, such as `sum:items.price`; `group_by` holds attributes such as `status`.
    /// `having` keeps the groups that match filters on either, such as `count>2`.
    /// `count_groups` names an entry of `group_by`, to get how many groups it has, in `count`, instead of the groups.
    /// `sort` holds entries of either, such as `count:desc`, and `limit` is the most groups to return.
    /// `latest`, `for_each`, and `then_where` choose the records first, as in `query_records`.
    /// Returns a list of dictionaries with `group` and `totals`; amounts are `decimal.Decimal`.
    #[pyo3(signature = (class_name, *, totals=None, group_by=None, filters=None, as_of=None, sort=None, limit=None, having=None, count_groups=None, latest=None, for_each=None, then_where=None))]
    fn query_totals<'py>(
        &self,
        py: Python<'py>,
        class_name: &str,
        totals: Option<Vec<String>>,
        group_by: Option<Vec<String>>,
        filters: Option<Vec<String>>,
        as_of: Option<String>,
        sort: Option<Vec<String>>,
        limit: Option<usize>,
        having: Option<Vec<String>>,
        count_groups: Option<String>,
        latest: Option<String>,
        for_each: Option<String>,
        then_where: Option<Vec<String>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let options = QueryOptions {
            filters: filters.unwrap_or_default(),
            follow: Vec::new(),
            latest,
            for_each,
            then_where: then_where.unwrap_or_default(),
            as_of,
            sort: sort.unwrap_or_default(),
            limit,
        };
        let wanted = TotalsOptions {
            totals: totals.unwrap_or_default(),
            group_by: group_by.unwrap_or_default(),
            having: having.unwrap_or_default(),
            count_groups,
        };
        let rows = self
            .inner
            .query_totals(class_name, &options, &wanted)
            .map_err(|error| project_error(py, error))?;
        let json = serde_json::to_string(&rows)
            .map_err(|error| PyValueError::new_err(format!("cannot encode totals: {error}")))?;
        json_to_python(py, json)
    }

    /// Run the competency questions in `competency-questions.json` beside the design, as `lattice test` does.
    /// Returns a dictionary with `passed` and a list of `questions`; each question has `number`, `question`,
    /// `passed`, `expected`, and `actual`. JSON decimal values become `decimal.Decimal`.
    fn run_questions<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let report = self
            .inner
            .run_questions()
            .map_err(|error| project_error(py, error))?;
        let json = serde_json::to_string(&report).map_err(|error| {
            PyValueError::new_err(format!("cannot encode question results: {error}"))
        })?;
        json_to_python(py, json)
    }

    /// The differences from this design to `other`, as dicts with `category`, `location`, and `message`.
    /// Both designs must have no errors.
    fn diff<'py>(&self, py: Python<'py>, other: &PyProject) -> PyResult<Bound<'py, PyList>> {
        let changes = self
            .inner
            .diff(&other.inner)
            .map_err(|error| project_error(py, error))?;
        let list = PyList::empty(py);
        for change in &changes {
            let item = PyDict::new(py);
            item.set_item("category", change.category.label())?;
            item.set_item("location", change.location.as_str())?;
            item.set_item("message", change.message.as_str())?;
            list.append(item)?;
        }
        Ok(list)
    }

    /// Adds a class, and returns the new text. With `write`, the file is changed as `lattice add` changes
    /// it, and this project then describes the new text.
    #[pyo3(signature = (name, *, write=false))]
    fn add_class(&mut self, py: Python<'_>, name: &str, write: bool) -> PyResult<String> {
        let change = Change::Class {
            name: name.to_string(),
        };
        self.apply(py, &change, write)
    }

    /// Adds an attribute to a class, and returns the new text. The spec is `name:type`, with `:required`,
    /// `:unique`, and `:many` after it when wanted, such as `total:decimal:required`. `write` works as for
    /// `add_class`.
    #[pyo3(signature = (class_name, spec, *, write=false))]
    fn add_attribute(
        &mut self,
        py: Python<'_>,
        class_name: &str,
        spec: &str,
        write: bool,
    ) -> PyResult<String> {
        let spec = AttributeSpec::parse(spec).map_err(|error| add_error(py, error))?;
        let change = Change::Attribute {
            class: class_name.to_string(),
            spec,
        };
        self.apply(py, &change, write)
    }

    /// Adds a relation to a class, and returns the new text. The spec is `name:TARGET:one` or
    /// `name:TARGET:many`, with `:required` after it when wanted, such as `placed_by:Customer:one:required`.
    /// `write` works as for `add_class`.
    #[pyo3(signature = (class_name, spec, *, write=false))]
    fn add_relation(
        &mut self,
        py: Python<'_>,
        class_name: &str,
        spec: &str,
        write: bool,
    ) -> PyResult<String> {
        let spec = RelationSpec::parse(spec).map_err(|error| add_error(py, error))?;
        let change = Change::Relation {
            class: class_name.to_string(),
            spec,
        };
        self.apply(py, &change, write)
    }

    fn __repr__(&self) -> String {
        match self.inner.path() {
            Some(path) => format!("Project(path={:?})", path.display().to_string()),
            None => "Project(from text)".to_string(),
        }
    }
}

impl PyProject {
    /// Adds the change to the text, or, with `write`, to the file. Returns the text that the project now has.
    fn apply(&mut self, py: Python<'_>, change: &Change, write: bool) -> PyResult<String> {
        if write {
            self.inner
                .add_to_file(change)
                .map_err(|error| project_error(py, error))?;
            Ok(self.inner.text().to_string())
        } else {
            self.inner
                .add_text(change)
                .map_err(|error| project_error(py, error))
        }
    }
}

/// The Python error for an operation that did not run. Each kind of refusal has its own exception. The
/// findings behind a refusal are in the `diagnostics` attribute, and a file that cannot be read or written
/// raises the matching `OSError` subclass.
/// Parses JSON into Python objects. Decimal values become `decimal.Decimal` to keep their digits.
fn json_to_python<'py>(py: Python<'py>, json: String) -> PyResult<Bound<'py, PyAny>> {
    let kwargs = PyDict::new(py);
    kwargs.set_item(
        "parse_float",
        PyModule::import(py, "decimal")?.getattr("Decimal")?,
    )?;
    PyModule::import(py, "json")?.call_method("loads", (json,), Some(&kwargs))
}

fn project_error(py: Python<'_>, failure: ProjectError) -> PyErr {
    let message = failure.to_string();
    match &failure {
        ProjectError::Invalid(report) => {
            with_diagnostics(py, ValidationError::new_err(message), &report.diagnostics)
        }
        ProjectError::Export(lattice_ontology::export::ExportError::Problems(problems)) => {
            with_diagnostics(py, ExportError::new_err(message), problems)
        }
        ProjectError::File { error, .. } => os_error(error, message),
        _ => LatticeError::new_err(message),
    }
}

/// The error, with the findings in its `diagnostics` attribute. If the findings cannot be converted, the
/// attribute is not set.
fn with_diagnostics(py: Python<'_>, error: PyErr, diagnostics: &[Diagnostic]) -> PyErr {
    if let Ok(list) = diagnostic_list(py, diagnostics) {
        let _ = error.value(py).setattr("diagnostics", list);
    }
    error
}

/// An `OSError`, or the subclass that Python uses for this kind of failure, so that `except
/// FileNotFoundError` works.
fn os_error(source: &std::io::Error, message: String) -> PyErr {
    match source.kind() {
        std::io::ErrorKind::NotFound => PyFileNotFoundError::new_err(message),
        std::io::ErrorKind::PermissionDenied => PyPermissionError::new_err(message),
        std::io::ErrorKind::AlreadyExists => PyFileExistsError::new_err(message),
        _ => PyOSError::new_err(message),
    }
}

fn open_error(error: OpenError) -> PyErr {
    let message = error.to_string();
    match &error {
        OpenError::Read { error: source, .. } => os_error(source, message),
    }
}

fn add_error(py: Python<'_>, error: AddError) -> PyErr {
    project_error(py, ProjectError::Add(error))
}

fn diagnostic_list<'py>(
    py: Python<'py>,
    diagnostics: &[Diagnostic],
) -> PyResult<Bound<'py, PyList>> {
    let list = PyList::empty(py);
    for diagnostic in diagnostics {
        let item = PyDict::new(py);
        item.set_item("code", diagnostic.code)?;
        item.set_item("severity", diagnostic.severity().label())?;
        item.set_item("message", diagnostic.message.as_str())?;
        item.set_item("line", diagnostic.pos.line)?;
        item.set_item("column", diagnostic.pos.col)?;
        item.set_item("length", diagnostic.len)?;
        item.set_item("hint", diagnostic.help.as_deref())?;
        list.append(item)?;
    }
    Ok(list)
}

/// A number as Python reads it. A number written as a whole number is an `int`, unless Python will not read
/// that many digits as an `int`, which is the case above its digit limit. Any other number is a `Decimal`.
/// Either way every digit is kept.
fn number_value<'py>(py: Python<'py>, number: &Number) -> PyResult<Bound<'py, PyAny>> {
    if number.integer {
        let int = PyModule::import(py, "builtins")?.getattr("int")?;
        if let Ok(value) = int.call1((number.text.as_str(),)) {
            return Ok(value);
        }
    }
    PyModule::import(py, "decimal")?
        .getattr("Decimal")?
        .call1((number.text.as_str(),))
}

fn optional_number<'py>(py: Python<'py>, number: Option<&Number>) -> PyResult<Bound<'py, PyAny>> {
    match number {
        Some(number) => number_value(py, number),
        None => Ok(py.None().into_bound(py)),
    }
}

fn enum_dict<'py>(py: Python<'py>, info: &EnumInfo) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    dict.set_item("name", info.name.as_str())?;
    dict.set_item("iri", info.iri.as_deref())?;
    dict.set_item("deprecated", info.deprecated.as_deref())?;
    dict.set_item("description", info.description.as_deref())?;
    dict.set_item("values", info.values.clone())?;
    let value_details = PyList::empty(py);
    for value in &info.value_details {
        let item = PyDict::new(py);
        item.set_item("name", value.name.as_str())?;
        item.set_item("iri", value.iri.as_deref())?;
        item.set_item("deprecated", value.deprecated.as_deref())?;
        value_details.append(item)?;
    }
    dict.set_item("value_details", value_details)?;
    set_review(&dict, &info.owned_by, &info.review)?;
    Ok(dict)
}

fn class_dict<'py>(py: Python<'py>, info: &ClassInfo) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    dict.set_item("name", info.name.as_str())?;
    dict.set_item("iri", info.iri.as_deref())?;
    dict.set_item("deprecated", info.deprecated.as_deref())?;
    dict.set_item("description", info.description.as_deref())?;
    dict.set_item("parent", info.parent.as_deref())?;
    dict.set_item("abstract", info.is_abstract)?;
    dict.set_item("synonyms", info.synonyms.clone())?;
    dict.set_item("examples", info.examples.clone())?;
    let attributes = PyList::empty(py);
    for attribute in &info.attributes {
        attributes.append(attribute_dict(py, attribute)?)?;
    }
    dict.set_item("attributes", attributes)?;
    let relations = PyList::empty(py);
    for relation in &info.relations {
        relations.append(relation_dict(py, relation)?)?;
    }
    dict.set_item("relations", relations)?;
    let metrics = PyList::empty(py);
    for metric in &info.metrics {
        metrics.append(metric_dict(py, metric)?)?;
    }
    dict.set_item("metrics", metrics)?;
    set_review(&dict, &info.owned_by, &info.review)?;
    Ok(dict)
}

fn attribute_dict<'py>(py: Python<'py>, info: &AttributeInfo) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    dict.set_item("name", info.name.as_str())?;
    dict.set_item("iri", info.iri.as_deref())?;
    dict.set_item("deprecated", info.deprecated.as_deref())?;
    dict.set_item("owner", info.owner.as_str())?;
    dict.set_item("type", info.ty.as_str())?;
    dict.set_item("required", info.required)?;
    dict.set_item("unique", info.unique)?;
    dict.set_item("many", info.many)?;
    dict.set_item("pattern", info.pattern.as_deref())?;
    dict.set_item("min", optional_number(py, info.min.as_ref())?)?;
    dict.set_item("max", optional_number(py, info.max.as_ref())?)?;
    dict.set_item("unit", info.unit.as_deref())?;
    dict.set_item("description", info.description.as_deref())?;
    dict.set_item("synonyms", info.synonyms.clone())?;
    dict.set_item("examples", info.examples.clone())?;
    Ok(dict)
}

/// Who answers for a definition, and its last review as `by`, `date`, and `current`.
fn set_review(
    dict: &Bound<'_, PyDict>,
    owned_by: &Option<String>,
    review: &Option<Review>,
) -> PyResult<()> {
    let review = review
        .as_ref()
        .map(|review| {
            let item = PyDict::new(dict.py());
            item.set_item("by", &review.by)?;
            item.set_item("date", &review.date)?;
            item.set_item("current", review.current)?;
            Ok::<_, PyErr>(item)
        })
        .transpose()?;
    dict.set_item("owned_by", owned_by)?;
    dict.set_item("review", review)
}

fn metric_dict<'py>(py: Python<'py>, info: &MetricInfo) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    dict.set_item("name", &info.name)?;
    dict.set_item("deprecated", &info.deprecated)?;
    dict.set_item("owner", &info.owner)?;
    dict.set_item("total", &info.total)?;
    dict.set_item("filters", &info.filters)?;
    set_review(&dict, &info.owned_by, &info.review)?;
    dict.set_item("description", &info.description)?;
    dict.set_item("synonyms", &info.synonyms)?;
    Ok(dict)
}

fn relation_dict<'py>(py: Python<'py>, info: &RelationInfo) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    dict.set_item("name", info.name.as_str())?;
    dict.set_item("iri", info.iri.as_deref())?;
    dict.set_item("deprecated", info.deprecated.as_deref())?;
    dict.set_item("owner", info.owner.as_str())?;
    dict.set_item("target", info.target.as_str())?;
    dict.set_item("required", info.required)?;
    dict.set_item("many", info.many)?;
    dict.set_item("inverse", info.inverse.as_deref())?;
    dict.set_item("description", info.description.as_deref())?;
    Ok(dict)
}

/// A Python text stream, such as `sys.stdout`, as a Rust writer. Each write calls the stream's `write` method, so a
/// redirect or a capture sees the text in the order the command wrote it.
struct PyStream<'py> {
    stream: Bound<'py, PyAny>,
}

impl std::io::Write for PyStream<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let text = std::str::from_utf8(bytes)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        self.stream
            .call_method1("write", (text,))
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.stream
            .call_method0("flush")
            .map(|_| ())
            .map_err(|error| std::io::Error::other(error.to_string()))
    }
}

/// Runs the `lattice` command in this process, with the arguments as they are on the command line, without the
/// program name. The output goes to `sys.stdout` and `sys.stderr`, and the command returns its exit code.
#[pyfunction]
fn run_cli(py: Python<'_>, args: Vec<OsString>) -> PyResult<u8> {
    let sys = PyModule::import(py, "sys")?;
    let mut stdout = PyStream {
        stream: sys.getattr("stdout")?,
    };
    let mut stderr = PyStream {
        stream: sys.getattr("stderr")?,
    };
    let args = std::iter::once(OsString::from("lattice")).chain(args);
    Ok(lattice_ontology::cli::run_with(
        args,
        &mut stdout,
        &mut stderr,
    ))
}

/// The native module, `lattice_ontology._lattice`. The package `lattice_ontology` re-exports its names.
#[pymodule]
fn _lattice(module: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = module.py();
    module.add_class::<PyProject>()?;
    module.add("LatticeError", py.get_type::<LatticeError>())?;
    module.add("ValidationError", py.get_type::<ValidationError>())?;
    module.add("ExportError", py.get_type::<ExportError>())?;
    module.add_function(wrap_pyfunction!(run_cli, module)?)?;
    module.add("__version__", env!("CARGO_PKG_VERSION"))?;
    Ok(())
}
