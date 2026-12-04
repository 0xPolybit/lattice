# 09 · Sources and plugins

> **Status:** draft v1 (2026-11-28) · recursive local text-file ingestion is implemented; export, Git, PDF, and plugin sources remain planned · decisions: ADR-009

A source is anywhere documents or records come from. Version 1 reads common files and exports directly. Everything else is a plugin: a separate program, written in any language, installed through any package manager.

## Built-in sources (version 1)

| Source | How to use it | Notes |
|---|---|---|
| A folder of text files | `lattice ingest ./folder` | Markdown, plain text, CSV, JSON, and JSON Lines |
| ChatGPT data export | `lattice ingest export.zip --as chatgpt` | Reads the conversation file from the export. The exact layout is confirmed against real exports in Phase 2. |
| Slack export | `lattice ingest slack-export.zip --as slack` | Channel and thread structure are kept. Layout confirmed in Phase 2. |
| Git repository | `lattice ingest ./repo --git --rev HEAD` | Reads the files at a revision, using the `git` command |
| PDF text | `lattice ingest ./papers --as pdf` | Uses `pdftotext` if it is installed. Lattice does not bundle a PDF engine in version 1. |

The local source is implemented. It reads a supported file or recursively reads Markdown, plain text, CSV, JSON, and JSON Lines from a folder. Folder ingestion skips `.git`, `.lattice`, `draft`, `node_modules`, `target`, and `.lattice-draft-tmp-*`, and does not follow symbolic links. It writes `.lattice/ingest/documents.jsonl`, replacing the previous ingest file. An input with no supported files is an error and leaves the previous file intact. Folder IDs use normalized paths relative to the selected folder; a single file uses its file name. Other listed source types remain planned. Every source produces the same thing: a list of documents.

## The document format

Sources write documents as JSON Lines, one document per line. The file is kept in `.lattice/ingest/`.

```json
{"id":"doc:handbook/leave.md","source":"handbook/leave.md","text":"Employees accrue 1.5 days of leave per month…","metadata":{}}
```

| Field | Meaning |
|---|---|
| `id` | Stable for the path within the selected folder; every document ID must be unique within the ingest file. A single-file input uses its file name. |
| `source` | Where the text came from, such as a file path or an export reference |
| `time` | When the text was written, when that is known. Local file ingestion omits it. |
| `text` | The text itself |
| `metadata` | Anything else the source knows, such as a section or author |

Drafting and imports read this format, so any source that writes it works with them.

## Plugins

A plugin is an executable named `lattice-source-<name>`, found on the `PATH`. It can come from PyPI, npm, or a binary release, and it can be written in any language.

```bash
lattice ingest --plugin jira --project-key PAY
```

Lattice runs the plugin with the arguments given. The plugin writes documents as JSON Lines to standard output. Progress messages and errors go to standard error. A zero exit code means success.

Each plugin describes itself when asked:

```bash
lattice-source-jira --describe
```

```json
{"name":"jira","version":"0.3.0","network":true,"reads":["Jira issues and comments"],"writes":"none"}
```

Lattice shows that description before the first run of a plugin, and asks for confirmation.

### Trust

Plugins run with the user's permissions. Version 1 does not sandbox them. Lattice says so in the documentation and in the `--describe` output. A user should install only plugins they trust, just as with any other package.

### Plugins that could exist

These are not part of version 1. Each would be a separate package.

- Issue trackers, such as Jira, GitHub Issues, and Linear.
- Wikis, such as Confluence and Notion.
- Live database schemas, read-only.
- Meeting-notes services.

## Limits in version 1

- No live connections. Sources are read on request, from files or exports.
- No scheduling. Re-running an ingest is the user's job, or a job the user sets up in their own system.
- No automatic removal of personal data from documents. See [11](11-security-and-privacy.md).
