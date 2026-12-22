# 07 · Commands and library API

> **Status:** full-version blueprint · Phase 1 features and Phase 2 source ingestion, model-assisted drafting, and proposal review are implemented. Record operations and the Phase 2 draft flow are available from the CLI; query functions are available from the Rust, Python, and Node APIs. The read-only `lattice mcp` stdio server, the offline package commands `lattice pkg add`, `pkg check`, and `pkg update` with the shared format 3 package lock, explicit opt-in source plugins (`lattice ingest --plugin`, protocol v1), and the optional off-by-default `sparql` feature with `lattice sparql --query` in feature-on builds are implemented. Phase 0 exit status is tracked in [13](13-roadmap-and-decisions.md#current-phase-0-status).

The long-term goal is to make each feature available from the command line and the Rust, Python, and Node libraries. The Phase 0 section describes the schema API. Phase 1 record writes, checks, CSV/JSON import, queries, and forget are available from the CLI; query functions are also available in the Rust, Python, and Node APIs. Phase 2 ingestion, drafting, and proposal review are available from the CLI. The read-only MCP server is available from the CLI ([20](20-mcp-server.md)), and installed npm/PyPI package imports, lock verification, and package updates are available from the CLI ([06](06-packages-and-networks.md)).

## Command line

Usage: `lattice <command> [options]`

| Command | What it does | Example | Phase |
|---|---|---|---|
| `init` | Creates a project, optionally from a template | `lattice init shop --template shop` | 0 |
| `check` | Validates the schema and its locked import graph | `lattice check` | 0 / 02 / 03 |
| `lock` | Writes or refreshes the lock for the local, pinned Git, and package import graph | `lattice lock` | 02 / 03 |
| `check-data` | Validates live records against the schema and their links | `lattice check-data` | 1 · implemented |
| `show` | Prints the classes, attributes, and relations | `lattice show Order` | 0 |
| `fmt` | Rewrites the schema in canonical form | `lattice fmt` | 0 |
| `add` | Adds a class, attribute, or relation to the schema, or creates or updates a record. | `lattice add class Invoice` · `lattice add attr Invoice total:decimal:required` · `lattice add rel Invoice customer:Customer:one` · `lattice add record Customer cust-001 --attrs '{"name":"Ada"}'` | 0 / 1 · record writes implemented |
| `link`, `unlink`, `delete` | Adds or removes a relation target, or hides and clears a record. | `lattice link Order ord-100 customer cust-001` · `lattice delete Customer cust-001` | 1 · implemented |
| `diff` | Classifies changes between two schemas | `lattice diff old.yaml ontology.yaml --fail-on breaking` | 0 |
| `export` | Writes an export format to standard output | `lattice export owl > shop.ttl` | 0 |
| `import` | Loads records from a headered CSV or JSON array | `lattice import customers.csv --as Customer --id-column email --map display_name=name` | 1 · implemented |
| `query` | Filters records and follows relations; optional `--accelerator sqlite` in feature-on builds | `lattice query Order --where status=pending --follow customer` | 1 · implemented; optional `sqlite` feature (ADR-021) |
| `show-record` | Shows one record with its attributes, relations, source and last change, and the records that link to it; `--as-of` and `--format json` are optional | `lattice show-record Customer cust-001 --as-of 2026-01-01T00:00:00Z` | 1 · implemented |
| `sparql` | Runs one read-only SPARQL `SELECT` or `ASK` query over the OWL export projection; only in feature-on builds | `lattice sparql --query query.rq` | 04 · optional off-by-default `sparql` feature (ADR-023) |
| `forget` | Removes every operation for one record, after confirmation | `lattice forget Customer cust-001 --yes` | 1 · implemented |
| `ingest` | Reads local files, ChatGPT/Slack exports, Git revisions, PDF text, or an explicit source plugin into `.lattice/ingest/documents.jsonl` | `lattice ingest ./policies --as documents` · `lattice ingest export.zip --as chatgpt` · `lattice ingest ./repo --git --rev HEAD` · `lattice ingest ./wiki --plugin ./plugins/local-wiki/local_wiki.py` | 2 / 04 · implemented (plugin protocol v1, ADR-022) |
| `draft` | Proposes a grounded ontology from ingested documents using heuristics or a chat model | `lattice draft --provider ollama --model llama3.1` | 2 · heuristic and model providers implemented |
| `review` | Reviews evidence-backed proposals and adds confirmed items to `ontology.yaml` | `lattice review draft/` | 2 · implemented |
| `mcp` | Runs the read-only MCP server over standard input and output | `lattice mcp` | 03 · implemented |
| `explore` | Serves a read-only web page over the project on this machine ([guide](41-explorer.md)); `--port` and `--no-open` are optional | `lattice explore` | 0.2 · on `main` |
| `pkg add`, `pkg check`, `pkg update` | Adds an installed package import, verifies package locks read-only, or refreshes one direct package and its transitive lock entries | `lattice pkg add acme-hr-ontology --constraint '^2.1.0'` · `lattice pkg check` · `lattice pkg update acme-hr-ontology` | 03 · implemented |

`ingest` also reads local WebVTT transcripts (`.vtt`), one line per turn, and JSON Lines files (`.jsonl`); Parquet is not supported. See [08 · AI drafting](08-ai-drafting.md).

Exports are: `owl` (Turtle), `shacl`, `jsonschema`, `python`, `typescript`, `markdown`, and `linkml`.

`import` accepts `--as CLASS`, `--id-column COLUMN`, repeatable `--map COLUMN=ATTRIBUTE`, and `--on-error fail|skip`. `import --all` runs the entries of `imports.json` in the project folder, in order: each entry has `file`, `as`, `id_column`, and optional `map` and `on_error`. Each entry is its own all-or-nothing import, so a failing entry stops the list and leaves the entries before it imported. Unknown keys are refused before any entry runs. It validates each row and its relation links together, then publishes accepted rows as one class-log update. See [05 · Data and storage](05-data-and-storage.md#importing) for type conversion, relation fields, source metadata, and failure behavior.

`forget` lists the class log it will replace and asks for confirmation. Use `--yes` (or `-y`) to skip the prompt in scripts. It removes the selected record's operations from that class log only; it does not edit Git history or remove references in other class logs. It also removes the derived `.lattice/records-index.sqlite3` cache and side files before reporting success, including in feature-off builds; the binary equality index is invalidated by fingerprint.

`query` supports an explicit opt-in flag, `--accelerator sqlite`, only when the binary is built with the optional Cargo feature `sqlite` (`cargo build --locked -p lattice-ontology --bin lattice --features sqlite`, or the matching release build). The feature is off by default. Feature-off builds omit the flag from help and reject it as an unknown argument. Without the flag, normal queries keep using `.lattice/records-index.bin`; the flag selects the derived `.lattice/records-index.sqlite3` cache with the same query semantics and output, rebuilt when the schema/log fingerprint, magic, version, or body checksum changes. `--as-of` and non-equality query shapes still use full replay and do not create the SQLite cache. Delete `.lattice/records-index.sqlite3*` to reset it. There is no `lattice.toml` setting, no new admin command, no public `QueryOptions` or `QueryRecord` change, no Python or Node binding exposure, no MCP exposure, and no feature-on CI job or artifact publication (ADR-021).

`sparql --query <FILE>` is available only in builds with the optional, off-by-default Cargo feature `sparql` (`cargo build --locked -p lattice-ontology --bin lattice --features sparql`, or the matching release build). Feature-off builds omit the subcommand from help and reject it as an unknown subcommand. `--query -` reads the query text from standard input. It loads `ontology.yaml` from the current folder with the same schema/import/lock validation as `lattice export owl`, builds a fresh in-memory read-only RDF dataset from the existing OWL/Turtle export projection (asserted schema triples only; no JSONL records, `--as-of`, reasoner, or inferred triples), runs one read-only `SELECT` or `ASK` query over the default graph, and writes only SPARQL 1.1 Query Results JSON to standard output on success. Update operations (including `LOAD`), `CONSTRUCT`, `DESCRIBE`, `SERVICE`, `FROM`/`FROM NAMED`, `GRAPH`, and custom extension functions outside standard XSD datatype casts are refused before execution; there is no HTTP endpoint, graph-store protocol, or network/federation access. Defaults: query text at most `65,536` bytes (64 KiB), wall-clock deadline `5` seconds covering parsing through result serialization, at most `1,000` result rows, and serialized JSON output at most `1,048,576` bytes (1 MiB). Limits fail clearly without silent truncation or partial JSON. There is no separate memory limit: a query that builds very large strings can use gigabytes before the deadline, so run only queries you trust or have read. Exit codes: `0` success with JSON only on stdout; `1` invalid/refused query, schema/import/lock/export failure, or a limit/timeout; `2` usage error or query/ontology I/O failure. Query text and results are never written into the project or caches. There is no `lattice.toml` setting, no `Project` API change (the feature-gated Rust API is `lattice_ontology::sparql::query_schema` with `QueryLimits` and `SparqlError`), no Python or Node binding exposure, and no MCP tool: `lattice mcp` keeps its six read-only tools. No feature-on CI or artifact publication is added (ADR-023; [27](27-phase04-sparql-verification.md)).

`lock [PATH]` writes `ontology.lock.json` beside the ontology file for the whole import graph: relative local paths, including imports inside imported files, pinned Git files, and installed package entries. Commit this file with the project. Each local/Git entry records a BLAKE3 hash of the exact file bytes; a Git entry also records `git`, `rev`, and `path`. Each package entry records `name`, `ecosystem`, `version`, and a canonical `digest`. The lock is format 2 for local/Git-only projects and format 3 when packages are present; an unknown format, a format 2 lock carrying packages, and a stale package list are refused. Run `lock` after intentionally changing an imported file, an import path, or a Git revision. When the ontology has no imports, `lock` removes an unused lock file. `check [PATH]` verifies every recorded hash and package digest and refuses a changed, missing, added, or stale entry, then makes imported classes and enums available to file-based project operations. `fmt`, `review`, and file-based `add` validate imports and keep the imported definitions out of the root file; `add` refuses to change a class that an import declares. Text-only calls (`load_text`, `check_text`, `Project::from_text`, and `Project::add_text`) cannot resolve imports. A Git import names an absolute `https`, `http`, `ssh`, `git`, or `file` URL without embedded credentials, a full lowercase 40-character commit SHA, and a relative file path inside the repository; branches, tags, short SHAs, uppercase SHAs, transport helpers such as `ext::`, symbolic links, and submodules are refused. Only `lock` clones or fetches; it caches the repository under `.lattice/git`, and other commands read that cache and refuse with guidance to run `lock` when it is missing. Recursive cycles are refused and named. Package imports use `package`, `ecosystem` (`pypi` or `npm`), and `version` (exact `X.Y.Z` or caret range), are discovered offline from installed metadata, and never invoke a package manager, registry, or installed package code. See [06](06-packages-and-networks.md) and [19](19-phase02-implementation.md).

`pkg add <NAME> [--constraint <RANGE>] [--ecosystem pypi|npm]` discovers the installed package offline (inferring the ecosystem only when it is found in exactly one of npm and PyPI; pass `--ecosystem` when both are installed), validates the package and complete dependency graph, inserts a list-form package import into `ontology.yaml` without rewriting unrelated text or comments, and writes `ontology.lock.json` format 3 atomically. Without `--constraint` it records the installed exact version; with `--constraint` it writes the given allowed exact or caret constraint. Adding an existing package import is refused. On validation or write failure neither file changes. `pkg check [PATH]` is read-only focused package/graph/lock verification; `PATH` defaults to `.` and may be a project folder or the `ontology.yaml` file. It resolves installed packages and checks constraints, graph validity, single versions, metadata, versions, and digests against the committed lock, including changed installed ontologies or mappings. It exits 0 when matching, 1 for a package/graph/digest/lock mismatch, and 2 for usage or I/O failures, and writes nothing. `pkg update <NAME> [PATH]` requires `NAME` to be a direct package import, re-reads the installed package, requires its installed version to satisfy the authored constraint, and refreshes that package and its transitive package entries in `ontology.lock.json` while preserving unrelated entries and import text; it never edits `ontology.yaml` or the version constraint, refuses an out-of-constraint version, and reports old/new version and digest including when unchanged. There is no `pkg remove`: remove the import manually and run `lattice lock`. Lattice never runs `pip`, `npm`, `cargo`, a registry, or a package manager, though a missing-package error may name the expected install command. Full package contract and constraints are in [06](06-packages-and-networks.md).

`ingest` replaces `.lattice/ingest/documents.jsonl` after it has read the full source successfully. Local files include Markdown, text, CSV, JSON, and JSONL; folders are read recursively, skipping `.git`, `.lattice`, `draft`, `node_modules`, `target`, and `.lattice-draft-tmp-*`, without following symbolic links. ChatGPT and Slack inputs are ZIP exports. `--git --rev REVISION` reads supported text files tracked at that commit and requires Git. `--as pdf` extracts text from a PDF file or folder with `pdftotext` from Poppler. An input with no supported documents is an error and leaves the previous ingest file intact. Folder inputs use paths relative to the selected folder; a single file uses its file name.

`ingest <input> --plugin <PATH>` runs one explicit source plugin executable instead of a built-in source and cannot be combined with `--as`, `--git`, or `--rev`. `--plugin-timeout <SECONDS>` sets the per-invocation timeout (default `60`; zero is rejected). Plugins are unsandboxed separate processes speaking protocol version 1 JSON Lines with `protocol` and `input` only in the request; the plugin must be an existing explicit file path (no `PATH` search) and an explicit `.py` path runs with the `python` interpreter (`python3` on Unix) without a shell. The resolved path, `--describe` name/description, and unsandboxed warning are shown before the interactive `[y/N]` prompt; refusal or EOF exits 2 without starting the ingestion run. Non-interactive scripts pass per-run `--consent-plugin`; consent is never saved. `LATTICE_*` environment variables are removed from the child, stderr is forwarded with a bounded limit, every emitted document is validated against the existing format, and the file is published atomically only after a successful exit with fully valid output. Limits, exact fields, failure behavior, and the separate reference plugin `plugins/local-wiki/` are in [09](09-sources-and-plugins.md) and ADR-022.

`draft` reads `.lattice/ingest/documents.jsonl` and writes a proposal bundle to `draft/`. The folder must be new or empty. The default `--provider none` uses simple heuristics; `ollama` uses a local Ollama server, and `openai-compatible` uses a chat-completions endpoint. Pass `--model` for either model provider and `--base-url` for a custom endpoint. Remote endpoints require consent on each run; interactive runs ask, and scripts pass `--consent-hosted`. `LATTICE_API_KEY` supplies an OpenAI API key. `--max-tokens` caps the output for each document chunk. Model responses are cached under `.lattice/cache/model-responses/`. Every proposal needs an exact quote from the source; only grounded quotes count toward `--min-support`. The support threshold defaults to two distinct documents when at least five were ingested and one otherwise. If class proposals are found but none meets that threshold, Lattice saves `rejected.jsonl` and `report.md` without an ontology. If no class candidates are found, it reports an error and writes no bundle. Move or remove `draft/` before running draft again.

`review [DRAFT]` displays each eligible class, attribute, or relation proposal with its full type/cardinality, support, and up to three evidence quotes from the ingested documents. When the draft asked a question about a proposal (see `questions.jsonl` in [08 · AI drafting](08-ai-drafting.md)), its question and recommended answer appear on that card. Cards are ordered by how many documents support them, most first. A rejected proposal is saved in `.lattice/review-rejections.jsonl`, and later drafts leave it out; delete that file to propose it again. Use `a` to accept, `r` to reject (remembered, see above), or `q` to stop. The default draft folder is `draft`; `--min-support` defaults to one distinct document. It only filters proposals present in `DRAFT/ontology.yaml`; lower `lattice draft --min-support` and create a new draft to recover proposals dropped during drafting. Classes already in the checked design, including imported classes, are reused; a proposal to add a member to an imported class is skipped, because that class is changed in its own file. Review adds members without replacing the project's name, version, description, or namespace. It applies each accepted change to a checked in-memory copy and refuses unsupported enums or extra proposal metadata instead of dropping them. It writes `ontology.yaml` only after the proposed file passes validation and you confirm. `--accept-all` accepts every eligible proposal but still asks for that final confirmation. Rejections are remembered in `.lattice/review-rejections.jsonl`, so a later draft does not repeat them; delete that file to start over.

`mcp` runs a synchronous MCP server over newline-delimited JSON-RPC 2.0 on standard input and output in the current folder. It exposes seven read-only tools: `list_schema`, `show_schema`, `check_schema`, `query_records`, `export_schema`, `draft_proposals`, and `run_questions`. It takes no project path, plugin, or consent argument, writes no files, starts no network or model call, runs no plugin, and exposes no review or write tool. The exact tool table, stdio host setup, protocol version, read-only boundary, imports and lock behavior, errors, and limits are in [20](20-mcp-server.md).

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

### Package loading in libraries

`Project::open` and the other file-based library operations resolve local, pinned Git, and installed
package imports through the same core resolver and require the same committed `ontology.lock.json`
shown in [06](06-packages-and-networks.md). Package discovery is offline and read-only; no library or
MCP operation installs packages or invokes a package manager. There is no standalone `load_package`
API; package add/update commands are CLI operations, plugin ingestion is a CLI-only explicit opt-in
with no Python/Node binding API, and `lattice mcp` exposes only the seven read-only tools in
[20](20-mcp-server.md).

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

- Record-changing SDK methods and paged query results remain planned. Current-state selective equality queries may use the rebuildable index; other query shapes replay the JSONL snapshot. Results are returned synchronously. The [Phase 1 benchmark](phase1-benchmark.md) records one-million-operation warm latency and first-build cost for deciding when pagination or asynchronous Node calls become necessary. The optional SQLite accelerator is CLI-only and off by default; library `query_records` / `queryRecords` and `QueryOptions` shapes are unchanged and never expose or create the SQLite cache. The recorded `0.446 s` warm median still meets the one-second target, so SQLite stays opt-in (ADR-021).
- Phase 0 schema calls remain synchronous in Rust, Python, and Node. Each reads one schema capped at 1 MiB and performs schema operations.
- No function prints to the terminal, except the command line itself.

## Stability

Version 1 is pre-1.0 while the design settles. Commands and functions may change in a minor release, and every change is listed in the changelog. From version 1.0, the command names, the library functions, and the record format change only in major releases.

### Testing competency questions

Run `lattice test` in a project containing `competency-questions.json`, or pass a path to another question file with `lattice test PATH`. The file contains a `questions` array. Each question has a `question` string, a `query` with `class` and optional `where` and `follow` arrays, and an `expected` array. See the shop example for a complete fixture.

The query runs against the current project records. Expected objects select the fields to compare. Arrays require the same length and order as query results, including followed records. A mismatch prints expected and actual results and exits 1. Invalid questions or query errors exit 1, and file or storage errors exit 2. The query may create the normal derived record index.

Use `lattice test --question-numbers` to report each outcome by its position in the question file, starting at 1. This omits question text and record values from the outcome lines. The [pull request impact report](35-ontology-impact.md) uses those numbers in shared reports.

### Competency questions in libraries

Python's `Project.run_questions()`, Node's `Project.runQuestions()`, and Rust's `Project::run_questions()` run the same questions as `lattice test` for a design opened from a file or folder, using the same index. They return a report with `passed` (true only when every question passes) and `questions` in file order, each with `number`, `question`, `passed`, `expected`, and `actual`. A missing or invalid question file or a question that cannot run is an error whose message names the file or question. Python returns dictionaries, Node returns the object described in `index.d.ts`, and Rust returns `QuestionReport`. `from_text` / `fromText` has no folder beside the design, so it cannot run questions.
