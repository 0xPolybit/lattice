//! Closed read-only tool registry for the MCP server.

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use super::view::ProjectView;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolAccess {
    ReadOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    ListSchema,
    ShowSchema,
    CheckSchema,
    QueryRecords,
    ExportSchema,
    DraftProposals,
    RunQuestions,
}

impl Tool {
    pub(crate) const ALL: [Tool; 7] = [
        Tool::ListSchema,
        Tool::ShowSchema,
        Tool::CheckSchema,
        Tool::QueryRecords,
        Tool::ExportSchema,
        Tool::DraftProposals,
        Tool::RunQuestions,
    ];

    fn name(self) -> &'static str {
        match self {
            Tool::ListSchema => "list_schema",
            Tool::ShowSchema => "show_schema",
            Tool::CheckSchema => "check_schema",
            Tool::QueryRecords => "query_records",
            Tool::ExportSchema => "export_schema",
            Tool::DraftProposals => "draft_proposals",
            Tool::RunQuestions => "run_questions",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Tool::ListSchema => {
                "List the classes and enums in ontology.yaml in project order. Read-only; changes nothing."
            }
            Tool::ShowSchema => "Show the whole design or one class as plain text.",
            Tool::CheckSchema => {
                "Check ontology.yaml and return validity, counts, a summary, and rendered findings."
            }
            Tool::QueryRecords => {
                "Query records from the project data logs as JSON rows. Read-only; changes nothing."
            }
            Tool::ExportSchema => "Return ontology.yaml in one supported export format.",
            Tool::DraftProposals => {
                "Return heuristic ontology proposals from the project source documents as JSON. Read-only; nothing is added to ontology.yaml."
            }
            Tool::RunQuestions => {
                "Run the project's competency-questions.json against its records and report each question as pass or fail, with expected and actual rows."
            }
        }
    }

    fn input_schema(self) -> Value {
        match self {
            Tool::ListSchema | Tool::CheckSchema | Tool::RunQuestions => json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
            Tool::ShowSchema => json!({
                "type": "object",
                "properties": {
                    "class": {
                        "type": "string",
                        "description": "A class name, such as Order. Omit for the whole design."
                    }
                },
                "additionalProperties": false
            }),
            Tool::QueryRecords => json!({
                "type": "object",
                "properties": {
                    "class": {
                        "type": "string",
                        "description": "Class to search, such as Order"
                    },
                    "filters": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Filters as FIELD=VALUE, FIELD~TEXT, or FIELD>=VALUE"
                    },
                    "follow": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Relation names whose targets to include one level deep"
                    },
                    "as_of": {
                        "type": "string",
                        "description": "RFC 3339 timestamp for a historical read"
                    }
                },
                "required": ["class"],
                "additionalProperties": false
            }),
            Tool::ExportSchema => json!({
                "type": "object",
                "properties": {
                    "format": {
                        "type": "string",
                        "enum": ["owl", "shacl", "jsonschema", "python", "typescript", "markdown", "linkml"]
                    }
                },
                "required": ["format"],
                "additionalProperties": false
            }),
            Tool::DraftProposals => json!({
                "type": "object",
                "properties": {
                    "min_support": {
                        "type": "integer",
                        "minimum": 1,
                        "description": "Minimum number of supporting documents"
                    }
                },
                "additionalProperties": false
            }),
        }
    }

    fn access(self) -> ToolAccess {
        match self {
            Tool::ListSchema
            | Tool::ShowSchema
            | Tool::CheckSchema
            | Tool::QueryRecords
            | Tool::ExportSchema
            | Tool::DraftProposals
            | Tool::RunQuestions => ToolAccess::ReadOnly,
        }
    }

    fn call(self, view: &ProjectView, arguments: Value) -> Result<String, ToolCallError> {
        debug_assert_eq!(self.access(), ToolAccess::ReadOnly);
        match self {
            Tool::ListSchema => {
                let _: EmptyArgs = parse_arguments(self, arguments)?;
                view.list_schema().map_err(ToolCallError::Execution)
            }
            Tool::ShowSchema => {
                let args: ShowSchemaArgs = parse_arguments(self, arguments)?;
                view.show_schema(args.class.as_deref())
                    .map_err(ToolCallError::Execution)
            }
            Tool::CheckSchema => {
                let _: EmptyArgs = parse_arguments(self, arguments)?;
                view.check_schema().map_err(ToolCallError::Execution)
            }
            Tool::QueryRecords => {
                let args: QueryRecordsArgs = parse_arguments(self, arguments)?;
                view.query_records(
                    &args.class,
                    &args.filters,
                    &args.follow,
                    args.as_of.as_deref(),
                )
                .map_err(ToolCallError::Execution)
            }
            Tool::ExportSchema => {
                let args: ExportSchemaArgs = parse_arguments(self, arguments)?;
                view.export_schema(args.format.format())
                    .map_err(ToolCallError::Execution)
            }
            Tool::DraftProposals => {
                let args: DraftProposalsArgs = parse_arguments(self, arguments)?;
                if args.min_support == Some(0) {
                    return Err(ToolCallError::InvalidParams(
                        "min_support must be at least 1".to_string(),
                    ));
                }
                view.draft_proposals(args.min_support)
                    .map_err(ToolCallError::Execution)
            }
            Tool::RunQuestions => {
                let _: EmptyArgs = parse_arguments(self, arguments)?;
                view.run_questions().map_err(ToolCallError::Execution)
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ToolCallError {
    InvalidParams(String),
    Execution(String),
}

pub(crate) fn list() -> Vec<Value> {
    Tool::ALL
        .iter()
        .map(|tool| {
            debug_assert_eq!(tool.access(), ToolAccess::ReadOnly);
            json!({
                "name": tool.name(),
                "description": tool.description(),
                "inputSchema": tool.input_schema()
            })
        })
        .collect()
}

pub(crate) fn call(
    name: &str,
    view: &ProjectView,
    arguments: Value,
) -> Result<String, ToolCallError> {
    let Some(tool) = Tool::ALL.into_iter().find(|tool| tool.name() == name) else {
        return Err(ToolCallError::InvalidParams(format!(
            "unknown tool '{name}'"
        )));
    };
    tool.call(view, arguments)
}

fn parse_arguments<T: DeserializeOwned>(tool: Tool, arguments: Value) -> Result<T, ToolCallError> {
    serde_json::from_value(arguments).map_err(|error| {
        ToolCallError::InvalidParams(format!("invalid arguments for '{}': {error}", tool.name()))
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShowSchemaArgs {
    #[serde(default)]
    class: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryRecordsArgs {
    class: String,
    #[serde(default)]
    filters: Vec<String>,
    #[serde(default)]
    follow: Vec<String>,
    #[serde(default)]
    as_of: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportSchemaArgs {
    format: ExportFormatArg,
}

#[derive(Deserialize)]
enum ExportFormatArg {
    #[serde(rename = "owl")]
    Owl,
    #[serde(rename = "shacl")]
    Shacl,
    #[serde(rename = "jsonschema")]
    JsonSchema,
    #[serde(rename = "python")]
    Python,
    #[serde(rename = "typescript")]
    TypeScript,
    #[serde(rename = "markdown")]
    Markdown,
    #[serde(rename = "linkml")]
    LinkML,
}

impl ExportFormatArg {
    fn format(self) -> crate::export::Format {
        match self {
            ExportFormatArg::Owl => crate::export::Format::Owl,
            ExportFormatArg::Shacl => crate::export::Format::Shacl,
            ExportFormatArg::JsonSchema => crate::export::Format::JsonSchema,
            ExportFormatArg::Python => crate::export::Format::Python,
            ExportFormatArg::TypeScript => crate::export::Format::TypeScript,
            ExportFormatArg::Markdown => crate::export::Format::Markdown,
            ExportFormatArg::LinkML => crate::export::Format::LinkML,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftProposalsArgs {
    #[serde(default)]
    min_support: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::{Tool, ToolAccess};

    #[test]
    fn every_registered_tool_is_read_only_and_has_an_object_schema() {
        for tool in Tool::ALL {
            assert_eq!(tool.access(), ToolAccess::ReadOnly);
            let schema = tool.input_schema();
            assert_eq!(schema["type"], "object");
            assert_eq!(schema["additionalProperties"], false);
        }
    }
}
