//! The feature-gated read-only `sparql` command (ADR-023).

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use clap::{Arg, ArgMatches, Command};

use super::Console;
use crate::sparql::{SparqlError, MAX_QUERY_TEXT_BYTES};

pub(super) fn command() -> Command {
    Command::new("sparql")
        .about("Run a read-only SPARQL SELECT or ASK query over the OWL export projection")
        .arg(
            Arg::new("query")
                .long("query")
                .value_name("FILE")
                .required(true)
                .value_parser(clap::builder::NonEmptyStringValueParser::new())
                .help("SPARQL query file, or - to read the query from standard input"),
        )
}

enum QueryInputError {
    Io(String),
    Query(SparqlError),
}

pub(super) fn from_args(args: &ArgMatches, console: &mut Console<'_>) -> u8 {
    let query_path = args.get_one::<String>("query").map_or("", String::as_str);
    let query_text = match read_query(Path::new(query_path)) {
        Ok(text) => text,
        Err(QueryInputError::Io(message)) => {
            console.warn_line(format!("lattice: {message}"));
            return 2;
        }
        Err(QueryInputError::Query(error)) => {
            console.warn_line(format!("lattice: {error}"));
            return 1;
        }
    };
    let file = Path::new("ontology.yaml");
    let loaded = match crate::report::load_file(file) {
        Ok(loaded) => loaded,
        Err(error) => {
            console.warn_line(format!("lattice: cannot read {}: {error}", file.display()));
            return 2;
        }
    };
    let schema = match loaded.schema {
        Some(schema) if !loaded.report.has_errors() => schema,
        _ => {
            console.warn(crate::render(&loaded.report, "ontology.yaml", &loaded.text));
            console.warn_line(format!("ontology.yaml: {}", crate::summary(&loaded.report)));
            return 1;
        }
    };
    match crate::sparql::query_schema(&schema, &query_text, &crate::sparql::QueryLimits::default())
    {
        Ok(result) => {
            console.say(&result);
            if !result.ends_with('\n') {
                console.say("\n");
            }
            0
        }
        Err(SparqlError::Export(diagnostics)) => {
            let problems = crate::Report { diagnostics };
            console.warn(crate::render(&problems, "ontology.yaml", &loaded.text));
            console.warn_line(format!("ontology.yaml: {}", crate::summary(&problems)));
            console.warn_line("lattice sparql wrote nothing.");
            1
        }
        Err(error) => {
            console.warn_line(format!("lattice: {error}"));
            1
        }
    }
}

fn read_query(path: &Path) -> Result<String, QueryInputError> {
    let limit = MAX_QUERY_TEXT_BYTES as u64;
    let mut bytes = Vec::new();
    if path == Path::new("-") {
        let stdin = io::stdin();
        stdin
            .lock()
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| {
                QueryInputError::Io(format!("cannot read query from stdin: {error}"))
            })?;
    } else {
        let file = File::open(path).map_err(|error| {
            QueryInputError::Io(format!(
                "cannot read query file {}: {error}",
                path.display()
            ))
        })?;
        file.take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| {
                QueryInputError::Io(format!(
                    "cannot read query file {}: {error}",
                    path.display()
                ))
            })?;
    }
    if bytes.len() as u64 > limit {
        return Err(QueryInputError::Query(SparqlError::QueryTooLarge));
    }
    String::from_utf8(bytes).map_err(|_| {
        QueryInputError::Query(SparqlError::InvalidQuery(
            "query text is not valid UTF-8".to_string(),
        ))
    })
}
