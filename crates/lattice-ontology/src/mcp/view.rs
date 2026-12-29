//! The project view behind every MCP tool. It changes nothing except to save a suggestion. Each method opens the project in the
//! process working directory, reads only the logged data it needs, and returns text for the
//! protocol layer.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::export::Format;
use crate::project::{Project, ProjectError};
use crate::records::{
    run_suite, run_suite_on_database, Database, QueryOptions, RecordError, TotalsOptions,
    QUESTION_FILE,
};
use crate::report::{render, summary};
use crate::Severity;

const PROJECT_FILE: &str = "ontology.yaml";
const PROJECT_DIR: &str = ".";

#[derive(Serialize)]
struct SchemaListing {
    classes: Vec<String>,
    enums: Vec<String>,
}

#[derive(Serialize)]
struct CheckSchema {
    valid: bool,
    errors: usize,
    warnings: usize,
    hints: usize,
    summary: String,
    findings: String,
}

pub(crate) struct ProjectView {
    /// A database that queries and questions read instead of the records.
    pub(crate) database: Option<PathBuf>,
}

/// An answer from a database, with the SQL that gave it.
#[derive(Serialize)]
struct DatabaseAnswer<T> {
    rows: Vec<T>,
    sql: Vec<String>,
    notes: Vec<String>,
}

/// What `query_records` takes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct QueryRecordsArgs {
    class: String,
    #[serde(default)]
    filters: Vec<String>,
    #[serde(default)]
    follow: Vec<String>,
    #[serde(default)]
    latest: Option<String>,
    #[serde(default)]
    for_each: Option<String>,
    #[serde(default)]
    then_where: Vec<String>,
    #[serde(default)]
    totals: Vec<String>,
    #[serde(default)]
    group_by: Vec<String>,
    #[serde(default)]
    having: Vec<String>,
    #[serde(default)]
    count_groups: Option<String>,
    #[serde(default)]
    sort: Vec<String>,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    as_of: Option<String>,
}

impl ProjectView {
    pub(crate) fn list_schema(&self) -> Result<String, String> {
        let project = open()?;
        let classes = project.classes().map_err(|error| error.to_string())?;
        let enums = project
            .enums()
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|item| item.name)
            .collect();
        encode(&SchemaListing { classes, enums })
    }

    pub(crate) fn find_terms(&self, text: &str) -> Result<String, String> {
        encode(&open()?.find(text, 10).map_err(|error| error.to_string())?)
    }

    pub(crate) fn show_schema(&self, class: Option<&str>) -> Result<String, String> {
        let project = open()?;
        let text = match class {
            Some(name) => project.show_class(name),
            None => project.show(),
        };
        text.map_err(|error| error.to_string())
    }

    pub(crate) fn check_schema(&self) -> Result<String, String> {
        let project = open()?;
        let report = project.report();
        let file = project
            .path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| PROJECT_FILE.to_string());
        let output = CheckSchema {
            valid: !report.has_errors(),
            errors: report.count(Severity::Error),
            warnings: report.count(Severity::Warning),
            hints: report.count(Severity::Hint),
            summary: summary(report),
            findings: render(report, &file, project.text()),
        };
        encode(&output)
    }

    pub(crate) fn query_records(&self, args: QueryRecordsArgs) -> Result<String, String> {
        let project = open()?;
        let Some(schema) = project.schema() else {
            return Err(ProjectError::Invalid(project.report().clone()).to_string());
        };
        let class = &args.class;
        let options = QueryOptions {
            filters: args.filters,
            follow: args.follow,
            latest: args.latest,
            for_each: args.for_each,
            then_where: args.then_where,
            as_of: args.as_of,
            sort: args.sort,
            limit: args.limit,
        };
        let wanted = TotalsOptions {
            totals: args.totals,
            group_by: args.group_by,
            having: args.having,
            count_groups: args.count_groups,
        };
        if wanted != TotalsOptions::default() {
            if let Some(path) = &self.database {
                return on_database(path, |database| {
                    database.query_totals(schema, class, &options, &wanted)
                });
            }
            let rows = crate::records::query_totals(
                Path::new(PROJECT_DIR),
                schema,
                class,
                &options,
                &wanted,
                crate::records::load_project_records,
            )
            .map_err(|error| error.to_string())?;
            return encode(&rows);
        }
        if let Some(path) = &self.database {
            return on_database(path, |database| {
                database.query_records(schema, class, &options)
            });
        }
        let records = crate::records::query_records_read_only(
            Path::new(PROJECT_DIR),
            schema,
            class,
            &options,
        )
        .map_err(|error| error.to_string())?;
        encode(&records)
    }

    pub(crate) fn find_duplicates(&self, class: &str, by: &[String]) -> Result<String, String> {
        let project = open()?;
        let Some(schema) = project.schema() else {
            return Err(ProjectError::Invalid(project.report().clone()).to_string());
        };
        let records = crate::records::load_project_records(Path::new(PROJECT_DIR), schema, None)
            .map_err(|error| error.to_string())?;
        encode(&crate::records::find_duplicates(
            schema, &records, class, by,
        )?)
    }

    pub(crate) fn export_schema(&self, format: Format) -> Result<String, String> {
        open()?.export(format).map_err(|error| error.to_string())
    }

    pub(crate) fn draft_proposals(&self, min_support: Option<usize>) -> Result<String, String> {
        let outcome = crate::draft::heuristic_proposals(Path::new(PROJECT_DIR), min_support)
            .map_err(|error| error.to_string())?;
        encode(&outcome)
    }

    pub(crate) fn run_questions(&self) -> Result<String, String> {
        let project = open()?;
        let Some(schema) = project.schema() else {
            return Err(ProjectError::Invalid(project.report().clone()).to_string());
        };
        if let Some(path) = &self.database {
            let database = Database::open(path).map_err(|error| error.to_string())?;
            return encode(&run_suite_on_database(
                schema,
                Path::new(QUESTION_FILE),
                &database,
            )?);
        }
        encode(&run_suite(
            Path::new(PROJECT_DIR),
            schema,
            Path::new(QUESTION_FILE),
            None,
        )?)
    }

    pub(crate) fn read_questions(&self) -> Result<String, String> {
        encode(&crate::records::read_suite(Path::new(QUESTION_FILE))?)
    }

    pub(crate) fn propose_changes(
        &self,
        summary: String,
        changes: Vec<crate::change::Change>,
    ) -> Result<String, String> {
        let (id, preview) = crate::proposals::save(Path::new(PROJECT_DIR), summary, changes)?;
        encode(&serde_json::json!({
            "suggestion": id,
            "waiting": "A person has to apply it in `lattice explore`.",
            "preview": preview
        }))
    }
}

fn on_database<T: Serialize>(
    path: &Path,
    answer: impl FnOnce(&Database) -> Result<Vec<T>, RecordError>,
) -> Result<String, String> {
    let database = Database::open(path).map_err(|error| error.to_string())?;
    let rows = answer(&database).map_err(|error| error.to_string())?;
    encode(&DatabaseAnswer {
        rows,
        sql: database.take_sql(),
        notes: database.take_notes(),
    })
}

fn open() -> Result<Project, String> {
    Project::open(Path::new(PROJECT_FILE)).map_err(|error| error.to_string())
}

fn encode<T: Serialize + ?Sized>(value: &T) -> Result<String, String> {
    serde_json::to_string_pretty(value).map_err(|error| error.to_string())
}
