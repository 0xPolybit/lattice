//! Optional read-only SPARQL queries over the OWL/Turtle export projection (feature `sparql`,
//! ADR-023).
//!
//! The dataset is built in memory from the same `lattice export owl` projection that the exporter
//! writes. It contains only the asserted schema triples; JSONL records are not queried, and no
//! RDFS or OWL entailment is added. Only read-only `SELECT` and `ASK` queries over the default
//! graph are accepted. Update operations, `CONSTRUCT`, `DESCRIBE`, `SERVICE`, `FROM`/`FROM NAMED`,
//! `GRAPH`, and custom extension functions are refused before execution.

use std::fmt;
use std::io::{self, Write};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use oxigraph::io::{RdfFormat, RdfParser};
use oxigraph::sparql::results::{QueryResultsFormat, QueryResultsSerializer};
use oxigraph::sparql::{CancellationToken, QueryResults, SparqlEvaluator};
use oxigraph::store::Store;
use spargebra::algebra::{
    AggregateExpression, AggregateFunction, Expression, Function, GraphPattern, OrderExpression,
};
use spargebra::{Query, SparqlParser};

use crate::diagnostic::Diagnostic;
use crate::export::{export, ExportError, Format};
use crate::schema::Schema;

/// Largest accepted SPARQL query text, in UTF-8 bytes.
pub const MAX_QUERY_TEXT_BYTES: usize = 64 * 1024;
/// Default wall-clock deadline for one query.
pub const DEFAULT_QUERY_TIMEOUT: Duration = Duration::from_secs(5);
/// Default maximum number of result rows for a `SELECT` query.
pub const MAX_RESULT_ROWS: usize = 1_000;
/// Default maximum size of the serialized SPARQL Query Results JSON output.
pub const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

/// Stack of the query thread. The SPARQL parser and evaluator recurse once per nested or chained term, and about
/// 100 levels overflow a default stack, which aborts the process. This size held for every query shape tried at
/// [`MAX_QUERY_TEXT_BYTES`], in debug and release builds. It is address space; pages are used only when touched.
const WORKER_STACK_BYTES: usize = 1024 * 1024 * 1024;

const XSD_NAMESPACE: &str = "http://www.w3.org/2001/XMLSchema#";
const OUTPUT_LIMIT_MESSAGE: &str = "lattice sparql output limit exceeded";

/// Limits applied to one SPARQL query. The defaults match the values documented in ADR-023.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryLimits {
    /// Wall-clock deadline from parsing the query through result serialization.
    pub timeout: Duration,
    /// Largest number of `SELECT` solutions returned.
    pub max_rows: usize,
    /// Largest serialized JSON output, in bytes.
    pub max_output_bytes: usize,
}

impl Default for QueryLimits {
    fn default() -> Self {
        Self {
            timeout: DEFAULT_QUERY_TIMEOUT,
            max_rows: MAX_RESULT_ROWS,
            max_output_bytes: MAX_OUTPUT_BYTES,
        }
    }
}

/// Why a SPARQL query could not be answered.
#[derive(Debug)]
pub enum SparqlError {
    /// The query text is larger than [`MAX_QUERY_TEXT_BYTES`].
    QueryTooLarge,
    /// The query text did not parse as a SPARQL 1.1 query.
    InvalidQuery(String),
    /// The query uses a form that this read-only local feature refuses.
    RefusedQuery(String),
    /// The OWL export cannot represent the design. The CLI reports these diagnostics like
    /// `lattice export owl`.
    Export(Vec<Diagnostic>),
    /// The exported Turtle could not be loaded into the in-memory dataset.
    Dataset(String),
    /// The query hit the wall-clock timeout and was cancelled.
    Timeout(Duration),
    /// The query produced more rows than the configured limit; nothing is truncated.
    RowLimit(usize),
    /// The serialized result exceeded the configured byte limit; nothing is truncated.
    OutputLimit(usize),
    /// Query evaluation or result serialization failed.
    Evaluation(String),
}

impl fmt::Display for SparqlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SparqlError::QueryTooLarge => write!(
                f,
                "SPARQL query text is over the {MAX_QUERY_TEXT_BYTES} byte limit (64 KiB)"
            ),
            SparqlError::InvalidQuery(message) => {
                write!(f, "invalid SPARQL query: {message}")
            }
            SparqlError::RefusedQuery(message) => {
                write!(f, "SPARQL query refused: {message}")
            }
            SparqlError::Export(_) => {
                write!(f, "the design cannot be exported as OWL for SPARQL")
            }
            SparqlError::Dataset(message) => {
                write!(f, "cannot load the OWL export projection: {message}")
            }
            SparqlError::Timeout(timeout) => {
                write!(f, "query exceeded the time limit of {timeout:?}")
            }
            SparqlError::RowLimit(limit) => {
                write!(
                    f,
                    "query result exceeds the maximum of {limit} rows; no rows were written"
                )
            }
            SparqlError::OutputLimit(limit) => {
                write!(
                    f,
                    "query JSON output exceeds the maximum of {limit} bytes; no output was written"
                )
            }
            SparqlError::Evaluation(message) => {
                write!(f, "SPARQL query evaluation failed: {message}")
            }
        }
    }
}

impl std::error::Error for SparqlError {}

/// Runs one read-only `SELECT` or `ASK` query over the OWL/Turtle export projection of `schema`
/// and returns the SPARQL 1.1 Query Results JSON text.
///
/// The function is available only when the optional `sparql` Cargo feature is enabled. It builds
/// an in-memory dataset from the existing `export(Format::Owl)` projection, validates the query
/// before execution, and enforces [`QueryLimits`]. It never reads records, writes project files,
/// uses the network, or adds OWL/RDFS entailment.
pub fn query_schema(
    schema: &Schema,
    query_text: &str,
    limits: &QueryLimits,
) -> Result<String, SparqlError> {
    if query_text.len() > MAX_QUERY_TEXT_BYTES {
        return Err(SparqlError::QueryTooLarge);
    }
    let turtle = export(schema, Format::Owl)
        .map_err(|ExportError::Problems(diagnostics)| SparqlError::Export(diagnostics))?;
    run_query(turtle, query_text.to_string(), limits)
}

fn parse_and_validate_query(query_text: &str) -> Result<Query, SparqlError> {
    let parser = SparqlParser::new();
    let parsed = match parser.parse_query(query_text) {
        Ok(parsed) => parsed,
        Err(query_error) => {
            if SparqlParser::new().parse_update(query_text).is_ok() {
                return Err(SparqlError::RefusedQuery(
                    "SPARQL Update is not supported; only read-only SELECT and ASK queries are allowed"
                        .to_string(),
                ));
            }
            return Err(SparqlError::InvalidQuery(query_error.to_string()));
        }
    };
    let pattern = match &parsed {
        Query::Select { pattern, .. } => pattern,
        Query::Ask { pattern, .. } => pattern,
        Query::Construct { .. } => {
            return Err(SparqlError::RefusedQuery(
                "CONSTRUCT queries are not supported; only read-only SELECT and ASK queries are allowed"
                    .to_string(),
            ))
        }
        Query::Describe { .. } => {
            return Err(SparqlError::RefusedQuery(
                "DESCRIBE queries are not supported; only read-only SELECT and ASK queries are allowed"
                    .to_string(),
            ))
        }
    };
    if parsed.dataset().is_some() {
        return Err(SparqlError::RefusedQuery(
            "FROM and FROM NAMED clauses are not supported; only the in-memory default graph is available"
                .to_string(),
        ));
    }
    validate_pattern(pattern)?;
    Ok(parsed)
}

fn validate_pattern(pattern: &GraphPattern) -> Result<(), SparqlError> {
    match pattern {
        GraphPattern::Bgp { .. } | GraphPattern::Path { .. } | GraphPattern::Values { .. } => {
            Ok(())
        }
        GraphPattern::Join { left, right }
        | GraphPattern::Lateral { left, right }
        | GraphPattern::Union { left, right }
        | GraphPattern::Minus { left, right } => {
            validate_pattern(left)?;
            validate_pattern(right)
        }
        GraphPattern::LeftJoin {
            left,
            right,
            expression,
        } => {
            validate_pattern(left)?;
            validate_pattern(right)?;
            if let Some(expression) = expression {
                validate_expression(expression)?;
            }
            Ok(())
        }
        GraphPattern::Filter { expr, inner } => {
            validate_expression(expr)?;
            validate_pattern(inner)
        }
        GraphPattern::Graph { .. } => Err(SparqlError::RefusedQuery(
            "GRAPH clauses are not supported; only the in-memory default graph is available"
                .to_string(),
        )),
        GraphPattern::Extend {
            inner, expression, ..
        } => {
            validate_expression(expression)?;
            validate_pattern(inner)
        }
        GraphPattern::OrderBy { inner, expression } => {
            validate_pattern(inner)?;
            for ordering in expression {
                match ordering {
                    OrderExpression::Asc(expr) | OrderExpression::Desc(expr) => {
                        validate_expression(expr)?;
                    }
                }
            }
            Ok(())
        }
        GraphPattern::Project { inner, .. }
        | GraphPattern::Distinct { inner }
        | GraphPattern::Reduced { inner }
        | GraphPattern::Slice { inner, .. } => validate_pattern(inner),
        GraphPattern::Group {
            inner, aggregates, ..
        } => {
            validate_pattern(inner)?;
            for (_, aggregate) in aggregates {
                if let AggregateExpression::FunctionCall { name, expr, .. } = aggregate {
                    if let AggregateFunction::Custom(iri) = name {
                        return Err(custom_function_error(iri.as_str()));
                    }
                    validate_expression(expr)?;
                }
            }
            Ok(())
        }
        GraphPattern::Service { .. } => Err(SparqlError::RefusedQuery(
            "SERVICE clauses are not supported; network federation is disabled".to_string(),
        )),
    }
}

fn validate_expression(expression: &Expression) -> Result<(), SparqlError> {
    match expression {
        Expression::NamedNode(_)
        | Expression::Literal(_)
        | Expression::Variable(_)
        | Expression::Bound(_) => Ok(()),
        Expression::Or(left, right)
        | Expression::And(left, right)
        | Expression::Equal(left, right)
        | Expression::SameTerm(left, right)
        | Expression::Greater(left, right)
        | Expression::GreaterOrEqual(left, right)
        | Expression::Less(left, right)
        | Expression::LessOrEqual(left, right)
        | Expression::Add(left, right)
        | Expression::Subtract(left, right)
        | Expression::Multiply(left, right)
        | Expression::Divide(left, right) => {
            validate_expression(left)?;
            validate_expression(right)
        }
        Expression::In(left, values) => {
            validate_expression(left)?;
            for value in values {
                validate_expression(value)?;
            }
            Ok(())
        }
        Expression::UnaryPlus(inner) | Expression::UnaryMinus(inner) | Expression::Not(inner) => {
            validate_expression(inner)
        }
        Expression::Exists(pattern) => validate_pattern(pattern),
        Expression::If(condition, then_value, else_value) => {
            validate_expression(condition)?;
            validate_expression(then_value)?;
            validate_expression(else_value)
        }
        Expression::Coalesce(expressions) => {
            for expression in expressions {
                validate_expression(expression)?;
            }
            Ok(())
        }
        Expression::FunctionCall(function, arguments) => {
            if let Function::Custom(name) = function {
                // Standard XSD datatype casts are parsed as IRI function calls; Oxigraph evaluates
                // them as built-ins. Other IRI function calls would be extension functions.
                if !name.as_str().starts_with(XSD_NAMESPACE) {
                    return Err(custom_function_error(name.as_str()));
                }
            }
            for argument in arguments {
                validate_expression(argument)?;
            }
            Ok(())
        }
    }
}

fn custom_function_error(name: &str) -> SparqlError {
    SparqlError::RefusedQuery(format!(
        "custom extension function <{name}> is not supported"
    ))
}

fn build_store(turtle: &str) -> Result<Store, SparqlError> {
    let store = Store::new().map_err(|error| {
        SparqlError::Dataset(format!("cannot create in-memory dataset: {error}"))
    })?;
    let parser = RdfParser::from_format(RdfFormat::Turtle).without_named_graphs();
    store
        .load_from_slice(parser, turtle.as_bytes())
        .map_err(|error| SparqlError::Dataset(error.to_string()))?;
    Ok(store)
}

/// Parses, validates, and runs the query on one worker thread, so that the deadline covers parsing and the
/// recursive parser and evaluator run on [`WORKER_STACK_BYTES`] whatever stack the caller has.
fn run_query(
    turtle: String,
    query_text: String,
    limits: &QueryLimits,
) -> Result<String, SparqlError> {
    let limits = *limits;
    let token = CancellationToken::new();
    let worker_token = token.clone();
    let (result_tx, result_rx) = mpsc::channel();
    let worker = thread::Builder::new()
        .name("lattice-sparql-query".to_string())
        .stack_size(WORKER_STACK_BYTES)
        .spawn(move || {
            let result = parse_and_validate_query(&query_text).and_then(|query| {
                execute_query(&build_store(&turtle)?, query, &limits, &worker_token)
            });
            let _ = result_tx.send(result);
        })
        .map_err(|error| {
            SparqlError::Evaluation(format!("cannot start the SPARQL query thread: {error}"))
        })?;
    match result_rx.recv_timeout(limits.timeout) {
        Ok(result) => {
            let _ = worker.join();
            result
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            token.cancel();
            // Cancellation is cooperative and the parser does not check it, so return at the deadline
            // without waiting. The CLI then exits; in a library host the thread ends on its own later.
            drop(worker);
            Err(SparqlError::Timeout(limits.timeout))
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            let _ = worker.join();
            Err(SparqlError::Evaluation(
                "the SPARQL query thread stopped without a result".to_string(),
            ))
        }
    }
}

fn execute_query(
    store: &Store,
    query: Query,
    limits: &QueryLimits,
    token: &CancellationToken,
) -> Result<String, SparqlError> {
    let results = SparqlEvaluator::new()
        .with_cancellation_token(token.clone())
        .for_query(query)
        .on_store(store)
        .execute()
        .map_err(|error| map_evaluation_error(error, limits.timeout))?;
    let serializer = QueryResultsSerializer::from_format(QueryResultsFormat::Json);
    let mut writer = CappedWriter::new(limits.max_output_bytes);
    match results {
        QueryResults::Boolean(value) => {
            serializer
                .serialize_boolean_to_writer(&mut writer, value)
                .map_err(|error| map_output_error(error, limits.max_output_bytes))?;
        }
        QueryResults::Solutions(solutions) => {
            let variables = solutions.variables().to_vec();
            let mut results_serializer = serializer
                .serialize_solutions_to_writer(&mut writer, variables)
                .map_err(|error| map_output_error(error, limits.max_output_bytes))?;
            let mut rows = 0usize;
            for solution in solutions {
                let solution =
                    solution.map_err(|error| map_evaluation_error(error, limits.timeout))?;
                rows += 1;
                if rows > limits.max_rows {
                    return Err(SparqlError::RowLimit(limits.max_rows));
                }
                results_serializer
                    .serialize(
                        solution
                            .iter()
                            .map(|(variable, term)| (variable.as_ref(), term.as_ref())),
                    )
                    .map_err(|error| map_output_error(error, limits.max_output_bytes))?;
            }
            let _ = results_serializer
                .finish()
                .map_err(|error| map_output_error(error, limits.max_output_bytes))?;
        }
        QueryResults::Graph(_) => {
            return Err(SparqlError::RefusedQuery(
                "CONSTRUCT and DESCRIBE queries are not supported".to_string(),
            ))
        }
    }
    String::from_utf8(writer.bytes)
        .map_err(|error| SparqlError::Evaluation(format!("query output is not UTF-8: {error}")))
}

fn map_evaluation_error(
    error: oxigraph::sparql::QueryEvaluationError,
    timeout: Duration,
) -> SparqlError {
    match error {
        oxigraph::sparql::QueryEvaluationError::Cancelled => SparqlError::Timeout(timeout),
        other => SparqlError::Evaluation(other.to_string()),
    }
}

fn map_output_error(error: io::Error, limit: usize) -> SparqlError {
    if error.to_string() == OUTPUT_LIMIT_MESSAGE {
        SparqlError::OutputLimit(limit)
    } else {
        SparqlError::Evaluation(format!("cannot serialize query results: {error}"))
    }
}

struct CappedWriter {
    limit: usize,
    bytes: Vec<u8>,
}

impl CappedWriter {
    fn new(limit: usize) -> Self {
        Self {
            limit,
            bytes: Vec::new(),
        }
    }
}

impl Write for CappedWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.bytes.len().saturating_add(buf.len()) > self.limit {
            return Err(io::Error::other(OUTPUT_LIMIT_MESSAGE));
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        query_schema, QueryLimits, SparqlError, MAX_OUTPUT_BYTES, MAX_QUERY_TEXT_BYTES,
        MAX_RESULT_ROWS,
    };

    const SHOP: &str = "name: shop
version: 0.1.0
description: A test shop.
namespace: https://example.org/shop#
enums:
  OrderStatus:
    values: [pending, paid]
classes:
  Customer:
    description: A customer.
    attributes:
      name: {type: string}
  Order:
    description: An order.
    relations:
      customer: {to: Customer}
    attributes:
      status: {type: OrderStatus}
";

    fn schema() -> crate::schema::Schema {
        let (schema, report) = crate::load_text(SHOP);
        assert!(!report.has_errors(), "{:#?}", report.diagnostics);
        schema.expect("the design loads")
    }

    fn refused(query: &str) -> String {
        let error = query_schema(&schema(), query, &QueryLimits::default())
            .expect_err("the query should be refused");
        assert!(matches!(error, SparqlError::RefusedQuery(_)), "{error}");
        error.to_string()
    }

    #[test]
    fn default_limits_are_the_documented_values() {
        let limits = QueryLimits::default();
        assert_eq!(limits.timeout, Duration::from_secs(5));
        assert_eq!(limits.max_rows, 1_000);
        assert_eq!(limits.max_output_bytes, 1_048_576);
        assert_eq!(MAX_QUERY_TEXT_BYTES, 65_536);
        assert_eq!(MAX_RESULT_ROWS, 1_000);
        assert_eq!(MAX_OUTPUT_BYTES, 1_048_576);
    }

    #[test]
    fn select_and_ask_return_sparql_json() {
        let result = query_schema(
            &schema(),
            "PREFIX : <https://example.org/shop#> ASK { :Order a <http://www.w3.org/2002/07/owl#Class> }",
            &QueryLimits::default(),
        )
        .expect("the query succeeds");
        assert_eq!(result, r#"{"head":{},"boolean":true}"#);

        let result = query_schema(
            &schema(),
            "PREFIX : <https://example.org/shop#> SELECT (COUNT(*) AS ?count) WHERE { ?class a <http://www.w3.org/2002/07/owl#Class> . FILTER(isIRI(?class)) }",
            &QueryLimits::default(),
        )
        .expect("the query succeeds");
        let json: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(json["results"]["bindings"][0]["count"]["value"], "3");
    }

    #[test]
    fn update_construct_describe_and_network_forms_are_refused() {
        for (query, expected) in [
            (
                "INSERT DATA { <http://example.org/s> <http://example.org/p> <http://example.org/o> }",
                "Update",
            ),
            (
                "CLEAR ALL",
                "Update",
            ),
            (
                "LOAD <http://example.org/data.ttl>",
                "Update",
            ),
            (
                "CONSTRUCT { ?s ?p ?o } WHERE { ?s ?p ?o }",
                "CONSTRUCT",
            ),
            (
                "DESCRIBE * WHERE { ?s ?p ?o }",
                "DESCRIBE",
            ),
            (
                "SELECT * WHERE { SERVICE <http://example.org/sparql> { ?s ?p ?o } }",
                "SERVICE",
            ),
            (
                "SELECT * FROM <http://example.org/data.ttl> WHERE { ?s ?p ?o }",
                "FROM",
            ),
            (
                "SELECT * FROM NAMED <http://example.org/data.ttl> WHERE { ?s ?p ?o }",
                "FROM",
            ),
            (
                "SELECT * WHERE { GRAPH ?g { ?s ?p ?o } }",
                "GRAPH",
            ),
            (
                "PREFIX ex: <http://example.org/fn#> SELECT * WHERE { BIND(ex:custom(?s) AS ?x) }",
                "custom extension function",
            ),
            (
                "PREFIX ex: <http://example.org/fn#> SELECT * WHERE { FILTER(EXISTS { ?s ?p ?o . SERVICE <http://example.org/sparql> { ?a ?b ?c } }) }",
                "SERVICE",
            ),
            (
                "SELECT * WHERE { ?s ?p ?o } # CONSTRUCT SERVICE FROM",
                "",
            ),
        ] {
            if expected.is_empty() {
                assert!(query_schema(&schema(), query, &QueryLimits::default()).is_ok());
            } else {
                let message = refused(query);
                assert!(message.contains(expected), "{query}: {message}");
            }
        }
    }

    #[test]
    fn invalid_syntax_and_oversized_text_fail_clearly() {
        let error = query_schema(&schema(), "SELECT WHERE {", &QueryLimits::default())
            .expect_err("invalid syntax fails");
        assert!(matches!(error, SparqlError::InvalidQuery(_)), "{error}");

        let oversized = " ".repeat(MAX_QUERY_TEXT_BYTES + 1);
        let error = query_schema(&schema(), &oversized, &QueryLimits::default())
            .expect_err("oversized query fails");
        assert!(matches!(error, SparqlError::QueryTooLarge), "{error}");
        assert!(error.to_string().contains("64 KiB"), "{error}");
    }

    #[test]
    fn query_text_at_the_size_limit_is_accepted() {
        let mut query = "SELECT * WHERE { }".to_string();
        query.push_str(&" ".repeat(MAX_QUERY_TEXT_BYTES - query.len()));
        assert_eq!(query.len(), MAX_QUERY_TEXT_BYTES);
        assert!(query_schema(&schema(), &query, &QueryLimits::default()).is_ok());
    }

    #[test]
    fn row_and_output_limits_fail_without_truncation() {
        let limit_query = "SELECT ?s WHERE { ?s ?p ?o }";
        let error = query_schema(
            &schema(),
            limit_query,
            &QueryLimits {
                max_rows: 2,
                ..QueryLimits::default()
            },
        )
        .expect_err("too many rows fails");
        assert!(matches!(error, SparqlError::RowLimit(2)), "{error}");

        let error = query_schema(
            &schema(),
            "SELECT ?s WHERE { ?s ?p ?o }",
            &QueryLimits {
                max_output_bytes: 10,
                ..QueryLimits::default()
            },
        )
        .expect_err("too much output fails");
        assert!(matches!(error, SparqlError::OutputLimit(10)), "{error}");
    }

    #[test]
    fn a_complex_query_is_stopped_by_the_time_limit() {
        let query = "SELECT (COUNT(*) AS ?n) WHERE { ?a ?b ?c . ?d ?e ?f . ?g ?h ?i . ?j ?k ?l }";
        let error = query_schema(
            &schema(),
            query,
            &QueryLimits {
                timeout: Duration::from_millis(20),
                max_rows: 1_000_000,
                max_output_bytes: 100_000_000,
            },
        )
        .expect_err("the query times out");
        assert!(matches!(error, SparqlError::Timeout(_)), "{error}");
        assert!(error.to_string().contains("time limit"), "{error}");
    }

    #[test]
    fn deeply_nested_and_long_chained_queries_do_not_overflow_the_stack() {
        let nested = format!(
            "ASK {{ FILTER({}1{}) }}",
            "(".repeat(30_000),
            ")".repeat(30_000)
        );
        let groups = format!("ASK {}{}", "{".repeat(30_000), "}".repeat(30_000));
        let functions = format!(
            "ASK {{ FILTER({}1{}) }}",
            "STR(".repeat(12_000),
            ")".repeat(12_000)
        );
        let chain = format!("ASK {{ FILTER(1{}) }}", "+1".repeat(5_000));
        for query in [nested, groups, functions, chain] {
            match query_schema(&schema(), &query, &QueryLimits::default()) {
                Ok(_) | Err(SparqlError::Timeout(_)) => {}
                Err(error) => panic!("{error}"),
            }
        }
    }

    #[test]
    fn unknown_functions_in_the_xsd_namespace_fail() {
        let error = query_schema(
            &schema(),
            "SELECT (<http://www.w3.org/2001/XMLSchema#nope>(1) AS ?x) WHERE { }",
            &QueryLimits::default(),
        )
        .expect_err("only the standard casts exist");
        assert!(matches!(error, SparqlError::Evaluation(_)), "{error}");
    }

    #[test]
    fn export_problems_are_returned_as_diagnostics() {
        let (schema, report) = crate::load_text(
            "name: no-namespace\nversion: 0.1.0\nclasses:\n  Thing:\n    description: A thing.\n",
        );
        assert!(!report.has_errors());
        let schema = schema.unwrap();
        let error = query_schema(&schema, "ASK { ?s ?p ?o }", &QueryLimits::default())
            .expect_err("OWL export refuses a design without a namespace");
        assert!(matches!(error, SparqlError::Export(_)), "{error}");
    }
}
