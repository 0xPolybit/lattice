//! The read-only project view behind every MCP tool. Each method opens the project in the
//! process working directory, reads only the logged data it needs, and returns text for the
//! protocol layer.

use std::path::Path;

use serde::Serialize;

use crate::export::Format;
use crate::project::{Project, ProjectError};
use crate::records::{read_suite, run_question, QueryOptions, QuestionResult, QUESTION_FILE};
use crate::report::{render, summary};
use crate::Severity;

const PROJECT_FILE: &str = "ontology.yaml";
const PROJECT_DIR: &str = ".";

#[derive(Serialize)]
struct QuestionReport {
    passed: bool,
    questions: Vec<QuestionResult>,
}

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

pub(crate) struct ProjectView;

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

    pub(crate) fn query_records(
        &self,
        class: &str,
        filters: &[String],
        follow: &[String],
        as_of: Option<&str>,
    ) -> Result<String, String> {
        let project = open()?;
        let Some(schema) = project.schema() else {
            return Err(ProjectError::Invalid(project.report().clone()).to_string());
        };
        let options = QueryOptions {
            filters: filters.to_vec(),
            follow: follow.to_vec(),
            as_of: as_of.map(str::to_string),
        };
        let records = crate::records::query_records_read_only(
            Path::new(PROJECT_DIR),
            schema,
            class,
            &options,
        )
        .map_err(|error| error.to_string())?;
        encode(&records)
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
        let suite = read_suite(Path::new(QUESTION_FILE))?;
        let mut questions = Vec::new();
        for (index, item) in suite.questions.into_iter().enumerate() {
            let result = run_question(Path::new(PROJECT_DIR), schema, index + 1, item, None)
                .map_err(|error| format!("question {} could not run: {error}", index + 1))?;
            questions.push(result);
        }
        encode(&QuestionReport {
            passed: questions.iter().all(|question| question.passed),
            questions,
        })
    }
}

fn open() -> Result<Project, String> {
    Project::open(Path::new(PROJECT_FILE)).map_err(|error| error.to_string())
}

fn encode<T: Serialize + ?Sized>(value: &T) -> Result<String, String> {
    serde_json::to_string_pretty(value).map_err(|error| error.to_string())
}
