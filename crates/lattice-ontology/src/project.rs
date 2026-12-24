//! The design as one object, for libraries: the facade over the checks, the commands, and the schema query.
//!
//! A [`Project`] holds one design, its text, and what the checks found in it. Each operation calls the
//! function that the matching command calls, so the library and the command line do the same thing. An
//! operation runs only on a design with no errors. A design with errors is refused with its report, as the
//! commands refuse it.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::add::{self, AddError, Change};
use crate::canon::{self, FormatError};
use crate::diff;
use crate::export::{self, ExportError, Format};
use crate::find::{self, FoundTerm};
use crate::query::{self, ClassInfo, EnumInfo};
use crate::records::{
    run_suite, Accelerator, QueryOptions, QueryRecord, QuestionReport, RecordError, TotalsOptions,
    TotalsRow, QUESTION_FILE,
};
use crate::report::{load_file, load_text, summary, Report};
use crate::schema::Schema;
use crate::show::{self, ShowError};

/// One design: the file it was read from, if any, its text, its schema, and what the checks found.
#[derive(Debug, Clone)]
pub struct Project {
    path: Option<PathBuf>,
    text: String,
    schema: Option<Schema>,
    report: Report,
}

impl Project {
    /// Reads the design in a folder, which is its `ontology.yaml`, or in a file, and checks it. A design
    /// with problems is still returned, with its report, so that the caller can show the findings.
    pub fn open(path: &Path) -> Result<Project, OpenError> {
        let file = if path.is_dir() {
            path.join("ontology.yaml")
        } else {
            path.to_path_buf()
        };
        let loaded = load_file(&file).map_err(|error| OpenError::Read {
            file: file.clone(),
            error,
        })?;
        Ok(Project {
            path: Some(file),
            text: loaded.text,
            schema: loaded.schema,
            report: loaded.report,
        })
    }

    /// Checks a design that is already in memory. It has no file, so it cannot be changed on disk.
    pub fn from_text(text: &str) -> Project {
        Project::with_path(None, text.to_string())
    }

    /// A project for a text and the file that it belongs to, if any.
    fn with_path(path: Option<PathBuf>, text: String) -> Project {
        let (schema, report) = load_text(&text);
        Project {
            path,
            text,
            schema,
            report,
        }
    }

    /// The file that the design was read from, when it was read from disk.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The text of the design, as it was read. Bytes that are not UTF-8 appear as the replacement
    /// character, and such a design has an error. A file over the size limit is not read, so its text
    /// is empty and its one error is its size.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Every finding about the design, in the order of the file.
    pub fn report(&self) -> &Report {
        &self.report
    }

    /// The schema, when the design has no errors. Otherwise this is `None`, even when the reader
    /// could read the text.
    ///
    /// For a file with direct local imports, this is the resolved design: the imported classes and
    /// enums follow the file's own, and changes to them belong in the imported file.
    pub fn schema(&self) -> Option<&Schema> {
        if self.report.has_errors() {
            None
        } else {
            self.schema.as_ref()
        }
    }

    /// The whole design, as the `show` command prints it.
    pub fn show(&self) -> Result<String, ProjectError> {
        Ok(show::overview(self.checked()?))
    }

    /// One class, as the `show` command prints it, with the members that it inherits.
    pub fn show_class(&self, name: &str) -> Result<String, ProjectError> {
        show::class(self.checked()?, name).map_err(ProjectError::Class)
    }

    /// The canonical layout that the `fmt` command writes. It is worked out from the text that was read when
    /// the project was opened, so neither the file nor anything on disk is read or written here. The link check
    /// that `fmt` makes before it replaces a file therefore does not apply.
    pub fn canonical_text(&self) -> Result<String, ProjectError> {
        self.checked()?;
        canon::format_authored_text(&self.text).map_err(ProjectError::Format)
    }

    /// The design in one format, as the `export` command writes it.
    pub fn export(&self, format: Format) -> Result<String, ProjectError> {
        export::export(self.checked()?, format).map_err(ProjectError::Export)
    }

    /// The differences from this design to `new`, as the `diff` command lists them. Both designs must
    /// have no errors.
    pub fn diff(&self, new: &Project) -> Result<Vec<diff::Change>, ProjectError> {
        let old = self.checked()?;
        Ok(diff::compare(old, new.checked()?))
    }

    /// The text of the design with the item added, as the `add` command writes it. The design is not
    /// changed.
    pub fn add_text(&self, change: &Change) -> Result<String, ProjectError> {
        if !self.checked()?.imports.is_empty() {
            return Err(ProjectError::TextAddWithImports);
        }
        add::add_to_text(&self.text, change).map_err(ProjectError::Add)
    }

    /// Adds the item to the design file, as the `add` command does. The file is read as it is now, and it is
    /// written only if the change checks and reads back as the design that was expected. After a write, the
    /// project describes the text that was written. After a refusal, the project and the file are unchanged.
    /// A design that was not read from a file cannot be changed this way.
    pub fn add_to_file(&mut self, change: &Change) -> Result<(), ProjectError> {
        let path = self.path.clone().ok_or(ProjectError::NoFile)?;
        let written = add::add_to_file(&path, change).map_err(|error| refusal(&path, error))?;
        let loaded = load_file(&path).map_err(|error| ProjectError::File {
            file: path.clone(),
            error,
        })?;
        *self = Project {
            path: Some(path),
            text: loaded.text,
            schema: loaded.schema,
            report: loaded.report,
        };
        debug_assert_eq!(self.text, written);
        Ok(())
    }

    /// The names of the classes, in the order the file lists them.
    pub fn classes(&self) -> Result<Vec<String>, ProjectError> {
        Ok(query::classes(self.checked()?))
    }

    /// The enums, in the order the file lists them.
    pub fn enums(&self) -> Result<Vec<EnumInfo>, ProjectError> {
        Ok(query::enums(self.checked()?))
    }

    /// One class, with the members that it inherits.
    pub fn class(&self, name: &str) -> Result<ClassInfo, ProjectError> {
        query::class(self.checked()?, name).map_err(ProjectError::Class)
    }

    /// The terms that a few words are about, best match first, as the `find` command lists them.
    pub fn find(&self, text: &str, limit: usize) -> Result<Vec<FoundTerm>, ProjectError> {
        Ok(find::find(self.checked()?, text, limit))
    }

    /// Queries records stored beside the schema. A project created with `from_text` has no record directory.
    pub fn query_records(
        &self,
        class_name: &str,
        options: &QueryOptions,
    ) -> Result<Vec<QueryRecord>, ProjectError> {
        let schema = self.checked()?;
        let file = self.path.as_ref().ok_or(ProjectError::NoProjectDirectory)?;
        let project_dir = file.parent().unwrap_or_else(|| Path::new("."));
        crate::records::query_records(project_dir, schema, class_name, options)
            .map_err(ProjectError::Records)
    }

    /// Works out totals, such as a count or a sum, over the records that a query matches.
    pub fn query_totals(
        &self,
        class_name: &str,
        options: &QueryOptions,
        wanted: &TotalsOptions,
    ) -> Result<Vec<TotalsRow>, ProjectError> {
        let schema = self.checked()?;
        let file = self.path.as_ref().ok_or(ProjectError::NoProjectDirectory)?;
        let project_dir = file.parent().unwrap_or_else(|| Path::new("."));
        let load = crate::records::load_snapshot;
        crate::records::query_totals(project_dir, schema, class_name, options, wanted, load)
            .map_err(ProjectError::Records)
    }

    /// Runs `competency-questions.json` beside the design, as `lattice test` does, with the same index.
    pub fn run_questions(&self) -> Result<QuestionReport, ProjectError> {
        let schema = self.checked()?;
        let file = self.path.as_ref().ok_or(ProjectError::NoProjectDirectory)?;
        let project_dir = file.parent().unwrap_or_else(|| Path::new("."));
        run_suite(
            project_dir,
            schema,
            &project_dir.join(QUESTION_FILE),
            Some(Accelerator::EqualityIndex),
        )
        .map_err(ProjectError::Questions)
    }

    /// The schema of a design with no errors. Any other design is refused with its report.
    fn checked(&self) -> Result<&Schema, ProjectError> {
        self.schema()
            .ok_or_else(|| ProjectError::Invalid(self.report.clone()))
    }
}

/// The error for a change that the file refused. A file with errors is reported as the design's errors, and
/// a file that cannot be read or written is named by its path.
fn refusal(path: &Path, error: AddError) -> ProjectError {
    match error {
        AddError::Invalid { report, .. } => ProjectError::Invalid(report),
        AddError::Io(error) => ProjectError::File {
            file: path.to_path_buf(),
            error,
        },
        other => ProjectError::Add(other),
    }
}

/// Why an operation on a design did not run.
#[derive(Debug)]
pub enum ProjectError {
    /// The design has errors, so the operation does not run. The report lists them.
    Invalid(Report),
    /// The design was not read from a file, so the file cannot be changed.
    NoFile,
    /// The design was created from text, so it has no directory containing record logs.
    NoProjectDirectory,
    /// A text-only add cannot resolve the file imports of an otherwise valid project.
    TextAddWithImports,
    /// No class has the name that was asked for.
    Class(ShowError),
    /// The layout cannot be written, for example because the file has a comment.
    Format(FormatError),
    /// The design cannot be written in the format.
    Export(ExportError),
    /// The item cannot be added. The message names the file, or the problem with the item.
    Add(AddError),
    /// A record log is malformed, or a record query cannot be performed.
    Records(RecordError),
    /// The file cannot be read or written.
    File {
        file: PathBuf,
        error: std::io::Error,
    },
    /// The question file cannot be read, or a question cannot run. The message names the file or question.
    Questions(String),
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProjectError::Invalid(report) => {
                write!(f, "the design has errors ({})", summary(report))
            }
            ProjectError::NoFile => write!(
                f,
                "the design was not read from a file, so it cannot be changed on disk"
            ),
            ProjectError::NoProjectDirectory => write!(
                f,
                "the design was created from text, so no project directory is available for this operation"
            ),
            ProjectError::TextAddWithImports => write!(
                f,
                "text-based add cannot resolve local imports; use add_to_file on the importing ontology"
            ),
            ProjectError::Class(error) => write!(f, "{error}"),
            ProjectError::Format(FormatError::Invalid(report)) => {
                write!(f, "the design has errors ({})", summary(report))
            }
            ProjectError::Format(FormatError::Comment { line }) => write!(
                f,
                "the layout cannot keep comments yet. Line {line} has a '#' that may start a comment. \
                 Remove it, or move it into a description. If the '#' is part of a text, write it as \
                 \\x23 and format again."
            ),
            ProjectError::Format(FormatError::NotSafe) => {
                write!(f, "the new layout would not read back as the same design")
            }
            ProjectError::Export(ExportError::Problems(problems)) => write!(
                f,
                "the design has {} problem(s) that this format cannot express",
                problems.len()
            ),
            ProjectError::Add(error) => write!(f, "{error}"),
            ProjectError::Records(error) => write!(f, "{error}"),
            ProjectError::File { file, error } => {
                write!(f, "cannot read or write {}: {error}", file.display())
            }
            ProjectError::Questions(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for ProjectError {}

/// Why a design cannot be read from disk.
#[derive(Debug)]
pub enum OpenError {
    /// The file, or the `ontology.yaml` in the folder, cannot be read.
    Read {
        file: PathBuf,
        error: std::io::Error,
    },
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::Read { file, error } => write!(f, "cannot read {}: {error}", file.display()),
        }
    }
}

impl std::error::Error for OpenError {}
