# 09 · Sources and plugins

> **Status:** draft v1 (2026-12-05; updated 2026-12-17) · local files, ChatGPT and Slack export ZIPs, Git revisions, and PDF text ingestion are implemented; explicit opt-in source plugin ingestion (protocol v1) and one separate reference plugin package are implemented under ADR-022 · decisions: ADR-009, ADR-022

A source is anywhere documents or records come from. Lattice reads common files and exports directly. It can also run one explicit source plugin executable chosen by the user with `lattice ingest ... --plugin <path>`. Plugins are opt-in, unsandboxed separate programs; Lattice never searches `PATH` for them, installs them, schedules them, or runs them from MCP.

## Built-in sources (version 1)

| Source | How to use it | Notes |
|---|---|---|
| Local files | `lattice ingest ./folder` | Markdown, plain text, CSV, JSON, and JSON Lines; folders are recursive |
| ChatGPT data export | `lattice ingest export.zip --as chatgpt` | Reads text from `conversations.json` and numbered conversation JSON files; non-text parts are skipped. See [OpenAI's export guide](https://help.openai.com/en/articles/7260999-exporting-your-chatgpt-history-and-data). |
| Slack export | `lattice ingest slack-export.zip --as slack` | Reads date-named channel and conversation message files; includes timestamps, users, and thread timestamps. File attachments are not included. See [Slack's export guide](https://slack.com/help/articles/220556107-How-to-read-Slack-data-exports). |
| Git repository | `lattice ingest ./repo --git --rev HEAD` | Reads supported text files tracked at the selected commit, using Git |
| PDF text | `lattice ingest ./papers --as pdf` | Uses `pdftotext` from Poppler; Lattice does not bundle a PDF engine |
| Source plugin | `lattice ingest ./input --plugin ./local_wiki.py` | Explicit path only; protocol v1 JSON Lines; unsandboxed and confirmed (see below) |

Each source writes `.lattice/ingest/documents.jsonl`, replacing the previous ingest only after the entire source has been read. An input with no supported documents or a source read error leaves the previous ingest file intact. Folder paths become normalized, stable source IDs. Git reads a commit snapshot and ignores uncommitted files. ChatGPT conversations and Slack message files become separate documents. PDF folders are processed recursively; scanned pages without embedded text produce no OCR because Lattice only calls `pdftotext`. Every source uses the same document format.

## The document format

Sources write documents as JSON Lines, one document per line. The file is kept in `.lattice/ingest/`.

```json
{"id":"doc:handbook/leave.md","source":"handbook/leave.md","text":"Employees accrue 1.5 days of leave per month…","metadata":{}}
```

| Field | Meaning |
|---|---|
| `id` | Stable for the source item; every document ID must be unique within the ingest file. |
| `source` | Where the text came from, such as a file path, ChatGPT conversation ID, Slack export path, or Git path |
| `time` | Optional source timestamp. Built-in readers currently omit this field; Slack message timestamps remain in the transcript text. Plugin documents may include a non-empty string. |
| `text` | The text itself |
| `metadata` | Other source details as a JSON object with string values; ChatGPT includes a conversation title and Slack includes the export path |

Drafting and imports read this format, so any source that writes it works with them.

## Source plugins (implemented, opt-in, unsandboxed)

`lattice ingest <input> --plugin <path>` runs one explicit plugin executable for that ingest. Without `--plugin`, existing ingest behavior is unchanged. There is no automatic discovery, no `PATH` search for `lattice-source-*`, no background scanning, no auto-install, no saved plugin registry or consent setting, no Python or Node binding API, and no MCP exposure (`lattice mcp` keeps its six read-only tools).

### Unsandboxed warning and confirmation

A plugin is a separate process running with the user's permissions. **Lattice does not sandbox its filesystem, environment, or network access and cannot stop it from reading files, using credentials available to it, or contacting the network. Run only plugins you trust.** A plugin that contacts a live service does so outside Lattice's control and must say so in its own description and documentation. The core itself makes no network call for plugin ingestion.

Before the first ingestion run of a plugin in an invocation, Lattice runs `--describe` to obtain the name and description, shows the resolved executable path, name, description, and the unsandboxed/no-sandbox warning, then asks `y/N`:

- Interactive runs default to refusal on anything other than `y` or `yes`.
- A refused or empty answer exits 2 without starting the plugin ingestion run and changes no ingest file. The `--describe` metadata handshake is the only plugin invocation made while showing the prompt.
- Non-interactive scripts must pass the explicit per-run flag `--consent-plugin`. Consent is never written to `lattice.toml`, a project file, or any registry, and it is not remembered for the next run.
- The explicit path must name an existing file resolved against the current directory. Lattice never searches `PATH` for a missing plugin. On all platforms a `.py` plugin path is run directly with the `python` interpreter (`python3` on Unix) as an argument-array spawn with no shell; other paths are executed directly. Paths with spaces or shell metacharacters are passed as arguments, never interpolated into a shell.
- Plugin stdout is data, never executed.

### Protocol version 1

The protocol is versioned JSON Lines on standard input and output with diagnostics only on standard error. The version integer is `1`; a mismatch or unknown field is a clear error.

Invoking the plugin with `--describe` prints one JSON object on standard output and exits 0:

```json
{
  "protocol": 1,
  "name": "local-wiki",
  "description": "Reads Markdown notes from a local wiki folder as Lattice documents. Offline, no network, read-only, and unsandboxed.",
  "capabilities": ["documents"]
}
```

| Field | Rule |
|---|---|
| `protocol` | Required integer `1` |
| `name` | Required non-empty string |
| `description` | Required non-empty string |
| `capabilities` | Optional array of strings; protocol 1 supports only `"documents"` |

Unknown fields, missing required fields, wrong types, non-UTF-8 output, a non-zero exit, or output over 64 KiB fail clearly. The description is one JSON object (extra non-whitespace content is invalid JSON).

A normal invocation receives one JSON request line on standard input and then end-of-file:

```json
{"protocol":1,"input":"./wiki"}
```

Only `protocol` and `input` are sent. The request does not include ontology contents, records, secrets, or model-provider settings. The plugin resolves `input` relative to the working directory Lattice passed to it (the project folder). Unknown request fields, a missing field, or a mismatched protocol are errors in the plugin; the bundled reference plugin rejects them explicitly.

The plugin writes one JSON object per line on standard output in the existing document format:

```json
{"id":"doc:wiki:handbook/leave.md","source":"handbook/leave.md","time":"2026-12-17T10:00:00Z","text":"Employees accrue leave.","metadata":{"plugin":"local-wiki","path":"handbook/leave.md"}}
```

| Field | Rule |
|---|---|
| `id` | Required non-empty string, unique across the run |
| `source` | Required non-empty string |
| `time` | Optional non-empty string |
| `text` | Required string |
| `metadata` | Optional object whose values are strings; defaults to `{}` |

Unknown fields, missing required fields, wrong types, duplicate IDs, invalid UTF-8 or invalid JSON, and empty output fail clearly. Every emitted document is validated before publish.

### Limits, environment, and atomic publish

- **Timeout:** `--plugin-timeout <SECONDS>` defaults to `60` seconds and applies to each plugin invocation (the `--describe` handshake and the ingestion run). Zero is rejected as a usage error.
- **Output bounds:** `--describe` output is at most `65,536` bytes (`64 KiB`). Each document line is at most `1,048,576` bytes (`1 MiB`), and total document output per run is at most `4,194,304` bytes (`4 MiB`). Exceeding any bound fails the run and stops the child.
- **Stderr:** diagnostics are forwarded to Lattice's standard error while stdout is parsed separately. Forwarding is bounded (at most `65,536` bytes per run plus a truncation notice), and plugin stdout stays clean JSON Lines.
- **Environment:** the child inherits the user's environment except every `LATTICE_*` variable, including `LATTICE_API_KEY`, which is removed. Plugins that need service credentials must read user-set environment variables or the user's own credential store. Lattice never writes secrets into the request, project files, argv, logs, or ingest output. The plugin can read whatever other credentials the user exposes to it.
- **Failure handling:** invalid output, non-zero exit, missing executable, early exit, closed stdin, timeout, or cancellation/interrupt terminate and wait for the child with no orphan, and leave the previous `.lattice/ingest/documents.jsonl` byte-identical. A partial output is never published. On success only, the complete validated document list is written atomically to `.lattice/ingest/documents.jsonl`.
- **No persistence:** no plugin registry, auto-install list, `PATH` search setting, scheduled sync, or saved consent exists.

### Reference plugin package

[`plugins/local-wiki/`](../plugins/local-wiki/README.md) is the single separate reference plugin package. It is a Python 3.10+ standard-library executable that recursively reads a local folder of Markdown (`.md`) files and emits protocol v1 documents. It imports no Lattice crate or module, is not part of the `lattice-ontology` crate or its lockfile, requires no network, and works unchanged as an external process. It has its own `README.md`, `LICENSE`, `pyproject.toml` metadata (not published), fictional fixture notes, and offline tests:

```sh
python -m unittest discover -s plugins/local-wiki/tests -v
```

Use it explicitly:

```sh
lattice ingest ./wiki --plugin ./plugins/local-wiki/local_wiki.py
lattice ingest ./wiki --plugin ./plugins/local-wiki/local_wiki.py --consent-plugin
```

### Non-goals

Sandboxing or permission isolation; automatic discovery, auto-install, marketplace, or a plugin catalog; more than the one reference plugin; live two-way sync or writing back to a service; plugin access to ontology editing, review writes, record writes, model providers, MCP tools, or scheduling; passing ontology data or secrets to plugins by default; executing plugin code in-process; parsing service APIs or adding service SDKs to the core.

## Limits in version 1

- Plugins run only through an explicit `--plugin <path>` flag with confirmation or per-run `--consent-plugin`; there is no `PATH` discovery, auto-install, saved consent, plugin registry, scheduling, or MCP/binding plugin surface.
- Built-in sources have no live connections and read on request from files or exports. A plugin may use the network itself, but that use is outside Lattice's control and is not enabled by any hidden default; the reference plugin is offline.
- No scheduling. Re-running an ingest is the user's job, or a job the user sets up in their own system.
- No automatic removal of personal data from documents. See [11](11-security-and-privacy.md).
- ChatGPT and Slack exports must be JSON ZIP exports. Git ingestion requires the `git` command; PDF ingestion requires `pdftotext` from Poppler.
