# 20 · MCP server (read-only)

> **Status:** implemented 2026-12-16 · the first Phase 03 integration · decisions: ADR-017 · read-only stdio server

`lattice mcp` runs a local Model Context Protocol (MCP) server over standard input and output. It is for an agent host that needs to inspect a Lattice project without changing it. The project is always the process working directory; no tool accepts a project or file path.

## Host setup

Run the command with the project folder as the working directory:

```sh
cd /path/to/your/project
lattice mcp
```

A stdio host usually starts the same process from its server configuration. Use the host's working-directory field (often `cwd`); the example below is the common JSON shape, and some hosts use a different key for the folder:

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

`lattice` must be on the host's `PATH`, or use its absolute path. The same binary and package install already provide this command; there is no extra server, package, port, or account.

## Protocol

- Transport: newline-delimited JSON-RPC 2.0 messages on standard input and output, one request at a time, synchronously. Standard output carries only protocol messages.
- Pinned protocol version: `2024-11-05` (`lattice_ontology::mcp::PROTOCOL_VERSION`). The `initialize` response always reports it and advertises only the `tools` capability with `"listChanged": false`.
- Supported methods: `initialize`, `notifications/initialized`, `ping`, `tools/list`, and `tools/call`. `notifications/initialized` and every other notification without an `id` produce no response.
- End of input exits with code 0. Unsupported methods and features return standard JSON-RPC errors.

## Tools

Every tool accepts one JSON object whose advertised `inputSchema` has `"type": "object"` and `"additionalProperties": false`. Unknown fields are rejected as invalid params, including `accept`, `provider`, `consent`, `model`, `base_url`, `output`, and `path`. Successful and failed tool calls both return one text content item; a tool failure sets `"isError": true`.

| Tool | Arguments | Output |
|---|---|---|
| `list_schema` | `{}` | Text containing a JSON object: `{"classes": [...], "enums": [...]}`. Both arrays hold names in the order `ontology.yaml` lists them. |
| `show_schema` | `{"class"?: string}` | Exact `Project::show()` / `lattice show` text for the whole design, or exact `Project::show_class()` text when `class` is given. |
| `check_schema` | `{}` | Text containing a JSON object: `{"valid": bool, "errors": number, "warnings": number, "hints": number, "summary": string, "findings": string}`. Counts and summary use the existing `Report` and `summary`; `findings` is the existing rendered report text. Diagnostics are normal output with `valid: false`; an unreadable project is a tool error. |
| `query_records` | `{"class": string, "filters"?: string[], "follow"?: string[], "as_of"?: string}` | Text containing the same JSON array shape and order as `lattice query --format json`. Validation matches `query_records`, including filters, relations, and RFC 3339 `as_of`. It reads the JSONL logs directly without the project lock and without reading or writing the records index. Because it takes no lock, a query that runs during a CLI write can fail on a half-written line, or read class logs from slightly different moments; retry after the write finishes. |
| `export_schema` | `{"format": "owl" \| "shacl" \| "jsonschema" \| "python" \| "typescript" \| "markdown" \| "linkml"}` | Exact export text from `Project::export` / `Format`. |
| `draft_proposals` | `{"min_support"?: integer >= 1}` | Text containing deterministic JSON: `provider` (`"heuristic"`), `prompt_version` (`"heuristic-v1"`), `documents`, `min_support`, `counts` (`classes`, `attributes`, `relations`, `rejected`), `ontology_yaml` (string or `null`), `proposals` (accepted proposals with `id`, `kind`, `name`, optional `class`, `target`, `ty`, `support`, and grounded `evidence`), and `rejected` (proposal fields, `reason`, and `evidence`). The default support threshold is 2 for five or more ingested documents and 1 otherwise. |
| `run_questions` | `{}` | Text containing `{"passed": bool, "questions": [...]}`, one entry per question in `competency-questions.json` in the project folder, in file order: `number` (from 1), `question`, `passed`, `expected`, and `actual` (the query rows, in the same shape as `query_records`). It uses the same matching rules as `lattice test`. A missing or invalid question file, an empty question list, or a question that cannot run is a tool error. Only the fixed file name is read; no path argument is accepted.

JSON results are pretty-printed text and are never truncated. `draft_proposals` reads only `.lattice/ingest/documents.jsonl` and runs the same pure in-memory heuristic pipeline as `lattice draft --provider none`. It writes no `draft/` folder, creates no model cache, starts no model client or network request, and accepts no provider, model, base URL, or consent argument.

## Read-only and privacy guarantees

- No tool creates, modifies, renames, or deletes files. In particular, `query_records` reads JSONL directly without the project lock and does not create, read, or write `.lattice/records-index.bin` or the optional `.lattice/records-index.sqlite3` cache (even in a feature-on build), `draft_proposals` does not create `draft/` or `.lattice/cache/`, and nothing writes import locks or the Git cache.
- The server has one closed `Tool` enum. Every variant maps exhaustively to `ToolAccess::ReadOnly`; there is no write variant or path. Tool handlers receive only a read-only `ProjectView` with the seven operations above.
- No tool uses the network, invokes a model provider, or runs an external reasoner, PDF tool, source plugin, or package executable. Pinned Git imports run local read-only `git` commands (`rev-parse`, `ls-tree`, `cat-file`) against the existing `.lattice/git` cache, with `GIT_TERMINAL_PROMPT=0` and no fetch or clone. No secrets or environment values are read into responses or standard error; tool errors contain only the core's user-facing error message.
- There is no review tool and no write tool. Hosted-model consent is unchanged: it stays an interactive per-run CLI choice for `lattice draft`, and no MCP tool can supply consent, a provider, or a model. Existing environment variables, including `LATTICE_API_KEY`, never appear in MCP output.
- Imported projects use the existing read-only loading and lock/cache rules. A current `ontology.lock.json` is required for local, pinned Git, and installed package imports; package entries use format 3 as documented in [06](06-packages-and-networks.md). A missing, changed, wrong-version, malformed, or stale lock or package entry appears as a `check_schema` finding and makes other tools return a tool error. Installed npm and PyPI packages are resolved offline through the same shared read-only resolver, with no package manager, registry, network, package code, or file write. A pinned Git import is read only from the existing `.lattice/git` cache written by `lattice lock`; a missing cache is an error. MCP never runs `lattice lock`, `lattice pkg add`, or `lattice pkg update`, and never clones, fetches, checks out, or writes the Git cache; reading a cached Git import does run the local read-only `git` commands described above. Run `lattice lock` or the package commands from the CLI outside MCP to refresh imports.

## Errors

| Situation | Response |
|---|---|
| Invalid JSON | JSON-RPC error `-32700` (parse error), `id: null` |
| Invalid JSON-RPC object or unsupported batch | JSON-RPC error `-32600` (invalid request) |
| Unknown method, or an unsupported feature such as resources or prompts | JSON-RPC error `-32601` (method not found) |
| Unknown tool, unknown tool argument, wrong argument type, or `min_support: 0` | JSON-RPC error `-32602` (invalid params) |
| The project cannot be read, the design has errors for a tool that needs a valid schema, the query is invalid, or ingest documents are missing or have no candidates | Successful JSON-RPC result with `"isError": true` and the core error message as text |
| Schema diagnostics in `check_schema` | Successful JSON-RPC result with `"isError": false` and `valid: false` in the JSON output |

Notifications without an `id` receive no response, including notification errors. Outputs are not paginated or truncated.

## Excluded operations

`lattice mcp` is the read-only MCP integration; the CLI package commands are separate and documented in [06](06-packages-and-networks.md). MCP does not expose package add, check, or update, external-reasoner execution (the manual workflow is documented separately in [22](22-external-reasoner.md)), declarative metrics or actions, source plugin ingestion (CLI-only `lattice ingest --plugin` with per-run consent, ADR-022), SPARQL (CLI-only `lattice sparql` in builds with the optional `sparql` feature; ADR-023), the optional derived SQLite accelerator (`sqlite` feature; ADR-021), HTTP or authenticated MCP, write tools, record writes, review, or hosted/model-provider access. No MCP tool accepts a plugin path or consent argument, runs a plugin, or exposes plugin code; those items remain untriggered or out of scope for MCP, and the six-tool registry stays closed and read-only with or without the feature compiled in.

## Limits

- Local stdio only: there is no authentication, HTTP transport, multi-user access control, or audit service. Trust is the host process and the project folder's permissions.
- One request at a time; long exports, queries, or draft proposals are read fully into memory and returned in full. There is no pagination, streaming, rate limit, or output truncation.
- Only the `tools` capability is advertised, with `listChanged: false`; resources, prompts, logging, sampling, and roots are not implemented.
- One protocol version is pinned. A newer MCP version needs a deliberate update to the constant and tests.
- `draft_proposals` is heuristic-only and read-only. To use a model or accept proposals into `ontology.yaml`, use `lattice draft` and `lattice review` from the CLI with their existing consent and confirmation rules.
