# Connect an AI assistant

`lattice mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) server. It lets an assistant read one project's definitions and records, so it answers from your meanings and not from guesses. It cannot change anything.

## Set up

Add it to your assistant's MCP configuration, with the project folder as the working directory:

```json
{
  "mcpServers": {
    "lattice": {
      "command": "lattice",
      "args": ["mcp"],
      "cwd": "/absolute/path/to/your/project"
    }
  }
}
```

Some apps use a different key for the folder. If `lattice` is not on their `PATH`, use its full path.

## Tools

| Tool | Arguments | Returns |
|---|---|---|
| `list_schema` | none | Class and enum names |
| `show_schema` | `class` (optional) | The design, or one class |
| `check_schema` | none | Whether the ontology is valid, with findings |
| `query_records` | `class`, `filters`, `follow`, `as_of` | Records, as `lattice query --format json` |
| `export_schema` | `format` | Any [export](export.md) |
| `draft_proposals` | `min_support` (optional) | Offline [draft](drafting.md) proposals from ingested documents |
| `run_questions` | none | [Competency question](testing.md) results |

For example, the arguments of a `query_records` call:

```json
{"class": "Order", "filters": ["status=pending"], "follow": ["customer"]}
```

With the server connected, ask things like "Which orders are waiting for payment, and who placed them?"

## Safety

The server writes no files, calls no model, opens no network connection, and runs no plugin. It takes no file paths, so it stays on the one project.

The assistant **can read every record**, and may send what it reads to its model provider. Connect only projects you are willing to share with that provider.

It handles one request at a time and returns complete results without paging, so narrow large queries with filters. A query made while another command is writing can fail; retry it. Run `lattice lock` yourself if imports changed.

## Next

[Read what stays private](security.md).
