//! Competency questions: saved record queries whose rows must match expected values.
//! The `lattice test` command and the read-only MCP tool both run them through here.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    load_project_records, load_snapshot, query_records_from_snapshot,
    query_records_with_cached_snapshot, query_totals_from_snapshot, Accelerator, Database,
    QueryOptions, RecordError, Replay, TotalsOptions,
};
use crate::schema::{parse_number, Schema};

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) latest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) for_each: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) then_where: Vec<String>,
    /// With `totals` or anything about groups, the answer is totals and not a list of records.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) totals: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) group_by: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) having: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) count_groups: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) sort: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) limit: Option<usize>,
}

impl QuestionQuery {
    fn options(&self) -> QueryOptions {
        QueryOptions {
            filters: self.filters.clone(),
            follow: self.follow.clone(),
            latest: self.latest.clone(),
            for_each: self.for_each.clone(),
            then_where: self.then_where.clone(),
            as_of: None,
            sort: self.sort.clone(),
            limit: self.limit,
        }
    }

    fn wanted_totals(&self) -> Option<TotalsOptions> {
        let wanted = TotalsOptions {
            totals: self.totals.clone(),
            group_by: self.group_by.clone(),
            having: self.having.clone(),
            count_groups: self.count_groups.clone(),
        };
        (wanted != TotalsOptions::default()).then_some(wanted)
    }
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
    let options = item.query.options();
    if let Some(wanted) = item.query.wanted_totals() {
        let class = &item.query.class;
        let rows = query_totals_from_snapshot(snapshot, schema, class, &options, &wanted)?;
        return Ok(question_outcome(number, item, &rows));
    }
    let rows = query_records_from_snapshot(snapshot, schema, &item.query.class, &options)?;
    Ok(question_outcome(number, item, &rows))
}

/// Runs the suite in `file` on a database instead of the project's records.
pub(crate) fn run_suite_on_database(
    schema: &Schema,
    file: &Path,
    database: &Database,
) -> Result<QuestionReport, String> {
    let questions = (1..)
        .zip(read_suite(file)?.questions)
        .map(|(number, item)| {
            run_question_on_database(schema, database, number, item)
                .map_err(|error| format!("question {number} could not run: {error}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(QuestionReport {
        passed: questions.iter().all(|question| question.passed),
        questions,
    })
}

/// Runs one question on a database instead of the project's records.
pub(crate) fn run_question_on_database(
    schema: &Schema,
    database: &Database,
    number: usize,
    item: Question,
) -> Result<QuestionResult, RecordError> {
    let (class, options) = (&item.query.class, item.query.options());
    if let Some(wanted) = item.query.wanted_totals() {
        let rows = database.query_totals(schema, class, &options, &wanted)?;
        return Ok(question_outcome(number, item, &rows));
    }
    let rows = database.query_records(schema, class, &options)?;
    Ok(question_outcome(number, item, &rows))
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
    if item.query.wanted_totals().is_some() {
        if snapshot.is_none() {
            *snapshot = Some(load_snapshot(project_dir, schema, None)?);
        }
        let loaded = snapshot.as_ref().expect("snapshot was loaded");
        return run_question_in_snapshot(schema, loaded, number, item);
    }
    let options = item.query.options();
    let rows = query_records_with_cached_snapshot(
        project_dir,
        schema,
        &item.query.class,
        &options,
        accelerator,
        snapshot,
    )?;
    Ok(question_outcome(number, item, &rows))
}

fn question_outcome<T: Serialize>(number: usize, item: Question, rows: &[T]) -> QuestionResult {
    let actual = serde_json::to_value(rows).expect("query results serialize");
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
        // 20 and 20.00 are the same amount.
        (Value::Number(actual), Value::Number(expected)) => {
            actual == expected
                || parse_number(&actual.to_string())
                    .ok()
                    .zip(parse_number(&expected.to_string()).ok())
                    .is_some_and(|(actual, expected)| actual.compare(&expected).is_eq())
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
