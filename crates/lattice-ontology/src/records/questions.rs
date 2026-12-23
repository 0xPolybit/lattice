//! Competency questions: saved record queries whose rows must match expected values.
//! The `lattice test` command and the read-only MCP tool both run them through here.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    load_project_records, query_records_from_snapshot, query_records_with_cached_snapshot,
    Accelerator, QueryOptions, QueryRecord, RecordError, Replay,
};
use crate::schema::Schema;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct QuestionSuite {
    pub(crate) questions: Vec<Question>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Question {
    pub(crate) question: String,
    pub(crate) query: QuestionQuery,
    pub(crate) expected: Vec<Value>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct QuestionQuery {
    pub(crate) class: String,
    #[serde(default, rename = "where", skip_serializing_if = "Vec::is_empty")]
    pub(crate) filters: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) follow: Vec<String>,
}

pub(crate) const QUESTION_FILE: &str = "competency-questions.json";

/// Reads and checks a question file. The messages are shown to MCP callers as tool errors.
pub(crate) fn read_suite(path: &Path) -> Result<QuestionSuite, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read '{}': {error}", path.display()))?;
    let suite: QuestionSuite = serde_json::from_str(&text)
        .map_err(|error| format!("invalid question file '{}': {error}", path.display()))?;
    if suite.questions.is_empty() {
        return Err("question file contains no questions".to_string());
    }
    Ok(suite)
}

#[derive(Serialize)]
pub struct QuestionResult {
    pub number: usize,
    pub question: String,
    pub passed: bool,
    pub expected: Value,
    pub actual: Value,
}

/// Every question's outcome. `passed` is true only when all questions pass.
#[derive(Serialize)]
pub struct QuestionReport {
    pub passed: bool,
    pub questions: Vec<QuestionResult>,
}

/// Runs the suite in `file` in order. `None` loads the logs once and reads only, which MCP needs;
/// `Some` uses the accelerator per question, as `lattice test` does.
pub(crate) fn run_suite(
    project_dir: &Path,
    schema: &Schema,
    file: &Path,
    accelerator: Option<Accelerator>,
) -> Result<QuestionReport, String> {
    let suite = read_suite(file)?;
    let mut questions = Vec::new();
    match accelerator {
        None => {
            let snapshot = load_project_records(project_dir, schema, None)
                .map_err(|error| format!("question 1 could not run: {error}"))?;
            for (index, item) in suite.questions.into_iter().enumerate() {
                let result = run_question_in_snapshot(schema, &snapshot, index + 1, item)
                    .map_err(|error| format!("question {} could not run: {error}", index + 1))?;
                questions.push(result);
            }
        }
        Some(accelerator) => {
            let mut snapshot = None;
            for (index, item) in suite.questions.into_iter().enumerate() {
                let result = run_question(
                    project_dir,
                    schema,
                    index + 1,
                    item,
                    accelerator,
                    &mut snapshot,
                )
                .map_err(|error| format!("question {} could not run: {error}", index + 1))?;
                questions.push(result);
            }
        }
    }
    Ok(QuestionReport {
        passed: questions.iter().all(|question| question.passed),
        questions,
    })
}

/// Runs one question against a snapshot that was already loaded.
pub(crate) fn run_question_in_snapshot(
    schema: &Schema,
    snapshot: &BTreeMap<String, Replay>,
    number: usize,
    item: Question,
) -> Result<QuestionResult, RecordError> {
    let options = QueryOptions {
        filters: item.query.filters.clone(),
        follow: item.query.follow.clone(),
        as_of: None,
    };
    let rows = query_records_from_snapshot(snapshot, schema, &item.query.class, &options)?;
    Ok(question_outcome(number, item, rows))
}

/// Runs one question with `accelerator`, reusing `snapshot` across calls when the index cannot
/// serve it, as `lattice test` does.
pub(crate) fn run_question(
    project_dir: &Path,
    schema: &Schema,
    number: usize,
    item: Question,
    accelerator: Accelerator,
    snapshot: &mut Option<BTreeMap<String, Replay>>,
) -> Result<QuestionResult, RecordError> {
    let options = QueryOptions {
        filters: item.query.filters.clone(),
        follow: item.query.follow.clone(),
        as_of: None,
    };
    let rows = query_records_with_cached_snapshot(
        project_dir,
        schema,
        &item.query.class,
        &options,
        accelerator,
        snapshot,
    )?;
    Ok(question_outcome(number, item, rows))
}

fn question_outcome(number: usize, item: Question, rows: Vec<QueryRecord>) -> QuestionResult {
    let actual = serde_json::to_value(rows).expect("query records serialize");
    let expected = Value::Array(item.expected);
    QuestionResult {
        number,
        question: item.question,
        passed: question_matches(&actual, &expected),
        expected,
        actual,
    }
}

fn question_matches(actual: &Value, expected: &Value) -> bool {
    match (actual, expected) {
        (Value::Object(actual), Value::Object(expected)) => expected.iter().all(|(key, value)| {
            actual
                .get(key)
                .is_some_and(|item| question_matches(item, value))
        }),
        (Value::Array(actual), Value::Array(expected)) => {
            actual.len() == expected.len()
                && actual
                    .iter()
                    .zip(expected)
                    .all(|(a, e)| question_matches(a, e))
        }
        _ => actual == expected,
    }
}

#[cfg(test)]
mod tests {
    use super::question_matches;
    use serde_json::json;

    #[test]
    fn selected_fields_and_ordered_rows_are_checked() {
        assert!(question_matches(
            &json!([{"id":"a","extra":1}]),
            &json!([{"id":"a"}])
        ));
        assert!(!question_matches(
            &json!([{"id":"a"},{"id":"b"}]),
            &json!([{"id":"a"}])
        ));
        assert!(!question_matches(
            &json!([{"id":"b"},{"id":"a"}]),
            &json!([{"id":"a"},{"id":"b"}])
        ));
        assert!(!question_matches(
            &json!([{"id":"a"}]),
            &json!([{"id":"a","attrs":{"status":"pending"}}])
        ));
    }
}
