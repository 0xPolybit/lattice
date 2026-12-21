//! Competency questions: saved record queries whose rows must match expected values.
//! The `lattice test` command and the read-only MCP tool both run them through here.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    query_records_read_only, query_records_with_accelerator, Accelerator, QueryOptions, RecordError,
};
use crate::schema::Schema;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct QuestionSuite {
    pub(crate) questions: Vec<Question>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Question {
    pub(crate) question: String,
    pub(crate) query: QuestionQuery,
    pub(crate) expected: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct QuestionQuery {
    pub(crate) class: String,
    #[serde(default, rename = "where")]
    pub(crate) filters: Vec<String>,
    #[serde(default)]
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
pub(crate) struct QuestionResult {
    pub(crate) number: usize,
    pub(crate) question: String,
    pub(crate) passed: bool,
    pub(crate) expected: Value,
    pub(crate) actual: Value,
}

/// Runs one question. `None` reads the logs only; `Some` uses the given accelerator, as `lattice test` does.
pub(crate) fn run_question(
    project_dir: &Path,
    schema: &Schema,
    number: usize,
    item: Question,
    accelerator: Option<Accelerator>,
) -> Result<QuestionResult, RecordError> {
    let options = QueryOptions {
        filters: item.query.filters,
        follow: item.query.follow,
        as_of: None,
    };
    let rows = match accelerator {
        Some(accelerator) => query_records_with_accelerator(
            project_dir,
            schema,
            &item.query.class,
            &options,
            accelerator,
        )?,
        None => query_records_read_only(project_dir, schema, &item.query.class, &options)?,
    };
    let actual = serde_json::to_value(rows).expect("query records serialize");
    let expected = Value::Array(item.expected);
    Ok(QuestionResult {
        number,
        question: item.question,
        passed: question_matches(&actual, &expected),
        expected,
        actual,
    })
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
