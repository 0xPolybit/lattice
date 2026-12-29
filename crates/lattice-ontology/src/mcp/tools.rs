//! Closed tool registry for the MCP server. No tool changes the ontology, the records, or the
//! questions; `propose_changes` only saves a suggestion for a person to decide on.

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use super::view::{ProjectView, QueryRecordsArgs};

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolAccess {
    ReadOnly,
    /// Saves a suggestion and nothing else.
    Suggest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    ListSchema,
    FindTerms,
    ShowSchema,
    CheckSchema,
    QueryRecords,
    FindDuplicates,
    ExportSchema,
    DraftProposals,
    RunQuestions,
    ReadQuestions,
    ProposeChanges,
}

impl Tool {
    pub(crate) const ALL: [Tool; 11] = [
        Tool::ListSchema,
        Tool::FindTerms,
        Tool::ShowSchema,
        Tool::CheckSchema,
        Tool::QueryRecords,
        Tool::FindDuplicates,
        Tool::ExportSchema,
        Tool::DraftProposals,
        Tool::RunQuestions,
        Tool::ReadQuestions,
        Tool::ProposeChanges,
    ];

    fn name(self) -> &'static str {
        match self {
            Tool::ListSchema => "list_schema",
            Tool::FindTerms => "find_terms",
            Tool::ShowSchema => "show_schema",
            Tool::CheckSchema => "check_schema",
            Tool::QueryRecords => "query_records",
            Tool::FindDuplicates => "find_duplicates",
            Tool::ExportSchema => "export_schema",
            Tool::DraftProposals => "draft_proposals",
            Tool::RunQuestions => "run_questions",
            Tool::ReadQuestions => "read_questions",
            Tool::ProposeChanges => "propose_changes",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Tool::ListSchema => {
                "List the classes and enums in ontology.yaml in project order. Read-only; changes nothing."
            }
            Tool::FindTerms => {
                "Find the classes, attributes, relations, metrics, and enums that some words are about, best match first. Start here to turn a question into the project's own terms. It compares words with names, synonyms, allowed values, and descriptions, so try another word when nothing fits. When a term says `current: false`, its definition changed after a person agreed with it, so say so. If no term fits, say that the project does not define it. Read-only; changes nothing."
            }
            Tool::ShowSchema => "Show the whole design or one class as plain text.",
            Tool::CheckSchema => {
                "Check ontology.yaml and return validity, counts, a summary, and rendered findings."
            }
            Tool::QueryRecords => {
                "Query the project's records as JSON rows. When the server reads a database, the answer has `rows` and the `sql` that gave them, so show that SQL when a person wants to check the answer, and tell them what `notes` says is left out. Read-only; changes nothing."
            }
            Tool::FindDuplicates => {
                "Find records of a class that are probably the same thing: their text matches once case, spacing, and punctuation are ignored. A match is only a candidate. To suggest joining two, use a merge change in propose_changes. Read-only; changes nothing."
            }
            Tool::ExportSchema => "Return ontology.yaml in one supported export format.",
            Tool::DraftProposals => {
                "Return heuristic ontology proposals from the project source documents as JSON. Read-only; nothing is added to ontology.yaml."
            }
            Tool::RunQuestions => {
                "Run the project's competency-questions.json against its records and report each question as pass or fail, with expected and actual rows."
            }
            Tool::ReadQuestions => {
                "Return the project's competency questions as they are defined, with each query and its expected rows."
            }
            Tool::ProposeChanges => {
                "Suggest changes to the ontology, mappings, records, or questions. Nothing is changed: the suggestion waits until a person applies or discards it in `lattice explore`. Returns what it would do, including record problems and questions that would fail."
            }
        }
    }

    fn input_schema(self) -> Value {
        match self {
            Tool::ListSchema | Tool::CheckSchema | Tool::RunQuestions | Tool::ReadQuestions => {
                json!({
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                })
            }
            Tool::ProposeChanges => json!({
                "type": "object",
                "properties": {
                    "summary": {
                        "type": "string",
                        "description": "One sentence that tells the person what this does and why"
                    },
                    "changes": {
                        "type": "array",
                        "minItems": 1,
                        "items": {"type": "object"},
                        "description": CHANGE_FORMS
                    }
                },
                "required": ["summary", "changes"],
                "additionalProperties": false
            }),
            Tool::FindTerms => json!({
                "type": "object",
                "properties": {
                    "text": {
                        "type": "string",
                        "description": "A few words, such as client or order status"
                    }
                },
                "required": ["text"],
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
                        "description": "Filters as FIELD=VALUE, FIELD!=VALUE, FIELD~TEXT, or FIELD>=VALUE. FIELD=[A, B] takes any of a list, and FIELD!=[A, B] none of it. 'FIELD is missing' and 'FIELD is present' ask for no value or any, and FIELD can then be a relation. Records must match all filters. FIELD is an attribute or id, and may go through relations, such as customer.name or customer.id"
                    },
                    "follow": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Relation names whose targets to include one level deep"
                    },
                    "latest": {
                        "type": "string",
                        "description": "Keep one record for each value of for_each: the one with the largest value of this field. The latest order of each customer: latest placed_at, for_each customer.id. Totals are then about the kept records only. Use this and do not pick records yourself"
                    },
                    "for_each": {
                        "type": "string",
                        "description": "The field that latest keeps a record for, such as customer.id"
                    },
                    "then_where": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Filters on the records that latest kept, written as in filters. Customers whose latest order is paid need status=paid here. In filters it would give the latest paid order of each customer, even when a newer one is not paid"
                    },
                    "totals": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Return totals instead of records: count, sum:FIELD, average:FIELD, min:FIELD, or max:FIELD, such as sum:items.price. distinct:FIELD counts the different values, so distinct:customer.id is how many customers there are among the orders, however many each has. sum:quantity * unit_price multiplies two attributes of a record, and revenue / count divides two totals. When the class has a metric for it, such as revenue, give its name instead: that is the agreed definition. Prefer this to adding up records yourself"
                    },
                    "group_by": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Totals for each value of these fields, such as status, customer.name, or placed_at:month"
                    },
                    "having": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Keep only the groups whose total matches, such as sum:items.price>100 or count>=3. Takes the same operators as filters, on an entry of totals or group_by written the same way. Use filters for conditions on the records themselves"
                    },
                    "count_groups": {
                        "type": "string",
                        "description": "Count the groups that are left after having, instead of listing them. Name one of the group_by fields. How many customers in each segment ordered for less than 100: group_by [customer.segment, customer.id], totals [sum:items.price], having [sum:items.price<100], count_groups customer.id. Without another group_by field it gives one number. The answer is in count. Use this and do not count rows yourself"
                    },
                    "sort": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "What to order by, such as placed_at, or placed_at:desc for the largest first. With totals, name one of the totals or group_by fields, such as revenue:desc"
                    },
                    "limit": {
                        "type": "integer",
                        "minimum": 0,
                        "description": "The most records or groups to return. With sort, this gives the top ones, such as the 10 customers with the most revenue"
                    },
                    "as_of": {
                        "type": "string",
                        "description": "RFC 3339 timestamp for a historical read"
                    }
                },
                "required": ["class"],
                "additionalProperties": false
            }),
            Tool::FindDuplicates => json!({
                "type": "object",
                "properties": {
                    "class": {
                        "type": "string",
                        "description": "Class to search, such as Customer"
                    },
                    "by": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Attributes to compare, such as name. Omit for the unique text attributes."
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
                        "enum": ["owl", "shacl", "jsonschema", "python", "typescript", "markdown", "linkml", "ossie"]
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

    #[cfg(test)]
    fn access(self) -> ToolAccess {
        match self {
            Tool::ListSchema
            | Tool::FindTerms
            | Tool::ShowSchema
            | Tool::CheckSchema
            | Tool::QueryRecords
            | Tool::FindDuplicates
            | Tool::ExportSchema
            | Tool::DraftProposals
            | Tool::RunQuestions
            | Tool::ReadQuestions => ToolAccess::ReadOnly,
            Tool::ProposeChanges => ToolAccess::Suggest,
        }
    }

    fn call(self, view: &ProjectView, arguments: Value) -> Result<String, ToolCallError> {
        match self {
            Tool::ListSchema => {
                let _: EmptyArgs = parse_arguments(self, arguments)?;
                view.list_schema().map_err(ToolCallError::Execution)
            }
            Tool::FindTerms => {
                let args: FindTermsArgs = parse_arguments(self, arguments)?;
                view.find_terms(&args.text)
                    .map_err(ToolCallError::Execution)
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
                view.query_records(args).map_err(ToolCallError::Execution)
            }
            Tool::FindDuplicates => {
                let args: FindDuplicatesArgs = parse_arguments(self, arguments)?;
                view.find_duplicates(&args.class, &args.by)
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
            Tool::ReadQuestions => {
                let _: EmptyArgs = parse_arguments(self, arguments)?;
                view.read_questions().map_err(ToolCallError::Execution)
            }
            Tool::ProposeChanges => {
                let args: ProposeChangesArgs = parse_arguments(self, arguments)?;
                view.propose_changes(args.summary, args.changes)
                    .map_err(ToolCallError::Execution)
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
struct FindTermsArgs {
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShowSchemaArgs {
    #[serde(default)]
    class: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FindDuplicatesArgs {
    class: String,
    #[serde(default)]
    by: Vec<String>,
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
    #[serde(rename = "ossie")]
    Ossie,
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
            ExportFormatArg::Ossie => crate::export::Format::Ossie,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposeChangesArgs {
    summary: String,
    changes: Vec<crate::change::Change>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftProposalsArgs {
    #[serde(default)]
    min_support: Option<usize>,
}

const CHANGE_FORMS: &str = r#"Each item is one of:
{"op":"set","path":["classes","Order","attributes","total"],"value":{"type":"decimal","required":true}} sets a part of ontology.yaml (add "file":"mappings" for mappings.yaml);
{"op":"set","file":"tables","path":["tables","Order"],"value":{"table":"sales.orders","id":"order_id","columns":{"customer":"customer_id"},"links":{"items":{"table":"sales.order_items","from":"order_id","to":"product_id"}}}} says in tables.yaml which database table holds a class; an attribute with no column has the column of its own name;
{"op":"set","path":["classes","Order","metrics","revenue"],"value":{"total":"sum:items.price","where":["status=paid"],"description":"What paid orders are worth."}} defines a metric, a total with a name, which can also be "sum:quantity * unit_price" or "revenue / count";
{"op":"remove","path":["classes","Order","attributes","total"]};
{"op":"rename","path":["classes","Customer"],"to":"Buyer"} (also attributes, relations, metrics, enums, and ["enums","OrderStatus","values","paid"]; it must be the only item);
{"op":"put_record","class":"Order","id":"o-9","attrs":{"status":"paid","note":null}} creates or updates a record, and null clears a value;
{"op":"delete_record","class":"Order","id":"o-9"};
{"op":"merge","class":"Customer","keep":"c-1","other":"c-7"} moves the values and links of "other" to "keep", whose values win, then deletes "other";
{"op":"link","class":"Order","id":"o-9","relation":"customer","to":"c-1"} and "unlink";
{"op":"set_question","question":{"question":"Which orders are paid?","query":{"class":"Order","where":["status=paid"]},"expected":[]}} adds a question, or replaces one with "number"; its query also takes "follow", "latest", "for_each", "then_where", "totals", "group_by", "having", "count_groups", "sort", and "limit" as query_records does;
{"op":"remove_question","number":2}."#;

#[cfg(test)]
mod tests {
    use super::{Tool, ToolAccess};

    #[test]
    fn only_propose_changes_is_not_read_only_and_every_schema_is_an_object() {
        for tool in Tool::ALL {
            assert_eq!(
                tool.access() == ToolAccess::Suggest,
                tool == Tool::ProposeChanges
            );
            let schema = tool.input_schema();
            assert_eq!(schema["type"], "object");
            assert_eq!(schema["additionalProperties"], false);
        }
    }
}
