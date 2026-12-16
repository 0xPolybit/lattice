# 07 · Commands and library API

> **Status:** full-version blueprint · Phase 1 features and Phase 2 source ingestion, model-assisted drafting, and proposal review are implemented. Record operations and the Phase 2 draft flow are available from the CLI; query functions are available from the Rust, Python, and Node APIs. The first Phase 03 integration, the read-only `lattice mcp` stdio server, is implemented. Phase 0 exit status is tracked in [13](13-roadmap-and-decisions.md#current-phase-0-status).

The long-term goal is to make each feature available from the command line and the Rust, Python, and Node libraries. The Phase 0 section describes the schema API. Phase 1 record writes, checks, CSV/JSON import, queries, and forget are available from the CLI; query functions are also available in the Rust, Python, and Node APIs. Phase 2 ingestion, drafting, and proposal review are available from the CLI. The read-only MCP server is available from the CLI ([20](20-mcp-server.md)).

## Command line

Usage: `lattice <command> [options]`

| Command | What it does | Example | Phase |
|---|---|---|---|
| `init` | Creates a project, optionally from a template | `lattice init shop --template shop` | 0 |
| `check` | Validates the schema and its locked import graph | `lattice check` | 0 / 02 |
| `lock` | Writes or refreshes the lock for the local and pinned Git import graph | `lattice lock` | 02 |
| `check-data` | Validates live records against the schema and their links | `lattice check-data` | 1 · implemented |
| `show` | Prints the classes, attributes, and relations | `lattice show Order` | 0 |
| `graph` | Prints packages and mappings | `lattice graph --format dot` | 3 |
| `fmt` | Rewrites the schema in canonical form | `lattice fmt` | 0 |
| `add` | Adds a class, attribute, or relation to the schema, or creates or updates a record. | `lattice add class Invoice` · `lattice add attr Invoice total:decimal:required` · `lattice add rel Invoice customer:Customer:one` · `lattice add record Customer cust-001 --attrs '{"name":"Ada"}'` | 0 / 1 · record writes implemented |
| `link`, `unlink`, `delete` | Adds or removes a relation target, or hides and clears a record. | `lattice link Order ord-100 customer cust-001` · `lattice delete Customer cust-001` | 1 · implemented |
| `diff` | Classifies changes between two schemas | `lattice diff old.yaml ontology.yaml --fail-on breaking` | 0 |
| `export` | Writes an export format to standard output | `lattice export owl > shop.ttl` | 0 |
| `import` | Loads records from a headered CSV or JSON array | `lattice import customers.csv --as Customer --id-column email --map display_name=name` | 1 · implemented |
| `query` | Filters records and follows relations | `lattice query Order --where status=pending --follow customer` | 1 · implemented |
| `forget` | Removes every operation for one record, after confirmation | `lattice forget Customer cust-001 --yes` | 1 · implemented |
| `ingest` | Reads local files, ChatGPT/Slack exports, Git revisions, or PDF text into `.lattice/ingest/documents.jsonl` | `lattice ingest ./policies --as documents` · `lattice ingest export.zip --as chatgpt` · `lattice ingest ./repo --git --rev HEAD` | 2 · implemented |
| `draft` | Proposes a grounded ontology from ingested documents using heuristics or a chat model | `lattice draft --provider ollama --model llama3.1` | 2 · heuristic and model providers implemented |
| `review` | Reviews evidence-backed proposals and adds confirmed items to `ontology.yaml` | `lattice review draft/` | 2 · implemented |
| `mcp` | Runs the read-only MCP server over standard input and output | `lattice mcp` | 03 · implemented |
| `pkg add`, `pkg check`, `pkg update` | Manages ontology packages and their version ranges | `lattice pkg add acme-hr-ontology` | 3 |

Exports are: `owl` (Turtle), `shacl`, `jsonschema`, `python`, `typescript`, `markdown`, and `linkml`.

`import` accepts `--as CLASS`, `--id-column COLUMN`, repeatable `--map COLUMN=ATTRIBUTE`, and `--on-error fail|skip`. It validates each row and its relation links together, then publishes accepted rows as one class-log update. See [05 · Data and storage](05-data-and-storage.md#importing) for type conversion, relation fields, source metadata, and failure behavior.

`forget` lists the class log it will replace and asks for confirmation. Use `--yes` (or `-y`) to skip the prompt in scripts. It removes the selected record's operations from that class log only; it does not edit Git history or remove references in other class logs.

`lock [PATH]` writes `ontology.lock.json` beside the ontology file for the whole import graph: relative local paths, including imports inside imported files, and pinned Git files. Commit this file with the project. Each entry records a BLAKE3 hash of the exact file bytes; a Git entry also records `git`, `rev`, and `path`. Run `lock` after intentionally changing an imported file, an import path, or a Git revision. When the ontology has no imports, `lock` removes an unused lock file. `check [PATH]` verifies every recorded hash and refuses a changed, missing, added, or stale entry, then makes imported classes and enums available to file-based project operations. `fmt`, `review`, and file-based `add` validate imports and keep the imported definitions out of the root file; `add` refuses to change a class that an import declares. Text-only calls (`load_text`, `check_text`, `Project::from_text`, and `Project::add_text`) cannot resolve imports. A Git import names an absolute `https`, `http`, `ssh`, `git`, or `file` URL without embedded credentials, a full lowercase 40-character commit SHA, and a relative file path inside the repository; branches, tags, short SHAs, uppercase SHAs, transport helpers such as `ext::`, symbolic links, and submodules are refused. Only `lock` clones or fetches; it caches the repository under `.lattice/git`, and other commands read that cache and refuse with guidance to run `lock` when it is missing. Recursive cycles are refused and named. Package imports remain planned for Phase 03. The full syntax and lock format are in [19](19-phase02-implementation.md).

`ingest` replaces `.lattice/ingest/documents.jsonl` after it has read the full source successfully. Local files include Markdown, text, CSV, JSON, and JSONL; folders are read recursively, skipping `.git`, `.lattice`, `draft`, `node_modules`, `target`, and `.lattice-draft-tmp-*`, without following symbolic links. ChatGPT and Slack inputs are ZIP exports. `--git --rev REVISION` reads supported text files tracked at that commit and requires Git. `--as pdf` extracts text from a PDF file or folder with `pdftotext` from Poppler. An input with no supported documents is an error and leaves the previous ingest file intact. Folder inputs use paths relative to the selected folder; a single file uses its file name.

`draft` reads `.lattice/ingest/documents.jsonl` and writes a proposal bundle to `draft/`. The folder must be new or empty. The default `--provider none` uses simple heuristics; `ollama` uses a local Ollama server, and `openai-compatible` uses a chat-completions endpoint. Pass `--model` for either model provider and `--base-url` for a custom endpoint. Remote endpoints require consent on each run; interactive runs ask, and scripts pass `--consent-hosted`. `LATTICE_API_KEY` supplies an OpenAI API key. `--max-tokens` caps the output for each document chunk. Model responses are cached under `.lattice/cache/model-responses/`. Every proposal needs an exact quote from the source; only grounded quotes count toward `--min-support`. The support threshold defaults to two distinct documents when at least five were ingested and one otherwise. If class proposals are found but none meets that threshold, Lattice saves `rejected.jsonl` and `report.md` without an ontology. If no class candidates are found, it reports an error and writes no bundle. Move or remove `draft/` before running draft again.

`review [DRAFT]` displays each eligible class, attribute, or relation proposal with its full type/cardinality, support, and up to three evidence quotes from the ingested documents. Use `a` to accept, `r` to reject for this run, or `q` to stop. The default draft folder is `draft`; `--min-support` defaults to one distinct document. It only filters proposals present in `DRAFT/ontology.yaml`; lower `lattice draft --min-support` and create a new draft to recover proposals dropped during drafting. Classes already in the checked design, including imported classes, are reused; a proposal to add a member to an imported class is skipped, because that class is changed in its own file. Review adds members without replacing the project's name, version, description, or namespace. It applies each accepted change to a checked in-memory copy and refuses unsupported enums or extra proposal metadata instead of dropping them. It writes `ontology.yaml` only after the proposed file passes validation and you confirm. `--accept-all` accepts every eligible proposal but still asks for that final confirmation. Rejected decisions are not saved, so a later review starts over.

`mcp` runs a synchronous MCP server over newline-delimited JSON-RPC 2.0 on standard input and output in the current folder. It exposes six read-only tools: `list_schema`, `show_schema`, `check_schema`, `query_records`, `export_schema`, and `draft_proposals`. It takes no project path argument, writes no files, starts no network or model call, exposes no review or write tool, and accepts no consent argument. The exact tool table, stdio host setup, protocol version, read-only boundary, imports and lock behavior, errors, and limits are in [20](20-mcp-server.md).

### Planned shared options

| Option | Meaning |
|---|---|
| `--project <dir>` | Use this folder instead of the current one |
| `--json` | Print machine-readable output, for scripts |
| `--quiet` | Print only errors |
| `--as-of <timestamp>` | Read the records as they were at this time ([05](05-data-and-storage.md)) |

### Exit codes

| Code | Meaning |
|---|---|
| 0 | Success, with no errors |
| 1 | Errors were found in the schema, the records, or the diff |
| 2 | The command was used incorrectly, a file could not be read, or the output could not be written |
| 3 | An external step failed, such as an unreachable model provider |

### Planned settings and their order

Settings come from four places, in this order of priority:

1. Command-line options.
2. Environment variables, named `LATTICE_*`.
3. `lattice.toml` in the project.
4. Built-in defaults.

Secrets, such as model API keys, come only from environment variables. Lattice never writes them to a project file or to a log.

## Phase 0 library APIs

The current bindings synchronously load and check a schema. The Node API follows the same shape as Rust and Python; it does not return promises.

### Python

```python
import lattice_ontology as lattice

project = lattice.Project.open("examples/shop")
assert project.is_valid()
print(project.classes())
print(project.class_info("Order"))
models = project.export("python")
updated_text = project.add_attribute("Order", "total:decimal:required")
```

### Planned Phase 3 package loading

The current bindings do not resolve packages. A later-phase API may load one by name:

```python
ontology = lattice.load_package("acme-hr-ontology")
print(ontology.classes["Employee"].attributes.keys())
```

### Node

```js
import { Project } from "lattice-ontology";

const project = Project.open("examples/shop");
if (!project.isValid()) throw new Error('The design has errors');
console.log(project.classes());
console.log(project.classInfo("Order"));
const types = project.export("typescript");
const updatedText = project.addAttribute("Order", "total:decimal:required");
```

### Rust

```rust
use lattice_ontology::{export::Format, Project};
use std::path::Path;

let project = Project::open(Path::new("examples/shop"))?;
let classes = project.classes()?;
let order = project.class("Order")?;
let types = project.export(Format::TypeScript)?;
```

## Phase 1 record query APIs

The Rust, Python, and Node `Project` APIs read the JSONL files beside the `ontology.yaml` loaded by `Project.open`. `Project.from_text` has no project directory, so record queries are unavailable on it. A query includes records of the named class and its subclasses. `filters` use the same syntax as repeated CLI `--where` options, and `follow` names relations to include one level deep.

### Python

```python
project = lattice.Project.open("examples/shop")
orders = project.query_records(
    "Order",
    filters=["status=pending", "placed_at>=2026-11-01T00:00:00Z"],
    follow=["customer"],
    as_of="2026-11-15T00:00:00Z",
)
print(orders[0]["followed"]["customer"][0]["attrs"])
```

### Node

```js
const project = Project.open("examples/shop");
const orders = project.queryRecords("Order", {
  filters: ["status=pending"],
  follow: ["customer"],
  asOf: "2026-11-15T00:00:00Z",
});
console.log(orders[0].followed.customer[0].attrs);
```

### Rust

```rust
use lattice_ontology::records::QueryOptions;
use std::path::Path;

let project = Project::open(Path::new("examples/shop"))?;
let orders = project.query_records(
    "Order",
    &QueryOptions {
        filters: vec!["status=pending".into()],
        follow: vec!["customer".into()],
        as_of: Some("2026-11-15T00:00:00Z".into()),
    },
)?;
```

Results contain the record's class, id, attributes, relation ids, source, valid-time metadata, and last event timestamp. They also contain a `followed` map keyed by relation, with the matching target records. Rust and Python use `valid_from`, `valid_to`, and `updated_at`; Node uses `validFrom`, `validTo`, and `updatedAt`. Python returns dictionaries and converts decimal JSON numbers to `decimal.Decimal`; Node returns ordinary JavaScript values.

## Library rules

- Record-changing SDK methods and paged query results remain planned. Current-state selective equality queries may use the rebuildable index; other query shapes replay the JSONL snapshot. Results are returned synchronously. The [Phase 1 benchmark](phase1-benchmark.md) records one-million-operation warm latency and first-build cost for deciding when pagination or asynchronous Node calls become necessary.
- Phase 0 schema calls remain synchronous in Rust, Python, and Node. Each reads one schema capped at 1 MiB and performs schema operations.
- No function prints to the terminal, except the command line itself.

## Stability

Version 1 is pre-1.0 while the design settles. Commands and functions may change in a minor release, and every change is listed in the changelog. From version 1.0, the command names, the library functions, and the record format change only in major releases.
