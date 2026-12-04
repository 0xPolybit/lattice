# 09 · Sources and plugins

> **Status:** draft v1 (2026-12-05) · local files, ChatGPT and Slack export ZIPs, Git revisions, and PDF text ingestion are implemented; plugins remain planned · decisions: ADR-009

A source is anywhere documents or records come from. Version 1 reads common files and exports directly. Everything else is a plugin: a separate program, written in any language, installed through any package manager.

## Built-in sources (version 1)

| Source | How to use it | Notes |
|---|---|---|
| Local files | `lattice ingest ./folder` | Markdown, plain text, CSV, JSON, and JSON Lines; folders are recursive |
| ChatGPT data export | `lattice ingest export.zip --as chatgpt` | Reads text from `conversations.json` and numbered conversation JSON files; non-text parts are skipped. See [OpenAI's export guide](https://help.openai.com/en/articles/7260999-exporting-your-chatgpt-history-and-data). |
| Slack export | `lattice ingest slack-export.zip --as slack` | Reads date-named channel and conversation message files; includes timestamps, users, and thread timestamps. File attachments are not included. See [Slack's export guide](https://slack.com/help/articles/220556107-How-to-read-Slack-data-exports). |
| Git repository | `lattice ingest ./repo --git --rev HEAD` | Reads supported text files tracked at the selected commit, using Git |
| PDF text | `lattice ingest ./papers --as pdf` | Uses `pdftotext` from Poppler; Lattice does not bundle a PDF engine |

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
| `time` | Optional source timestamp. Built-in readers currently omit this field; Slack message timestamps remain in the transcript text. |
| `text` | The text itself |
| `metadata` | Other source details; ChatGPT includes a conversation title and Slack includes the export path |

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
- ChatGPT and Slack exports must be JSON ZIP exports. Git ingestion requires the `git` command; PDF ingestion requires `pdftotext` from Poppler.
