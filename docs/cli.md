# Command line

Run commands inside a project folder. `lattice <command> --help` shows every option.

## The ontology

| Command | Does |
|---|---|
| `lattice init <NAME> [--template blank\|shop]` | Creates a project |
| `lattice check [PATH]` | Checks the ontology and its imports |
| `lattice show [NAME]` | Prints classes, attributes, and relations |
| `lattice find <WORDS>` | Finds the [terms](schema.md#find-a-term) some words are about (`--format text\|json`) |
| `lattice fmt [--check]` | Rewrites the file in a standard layout |
| `lattice add class <NAME>` | Adds a class |
| `lattice add attr <CLASS> <NAME>:<TYPE>[:required]` | Adds an attribute |
| `lattice add rel <CLASS> <NAME>:<TARGET>:<one\|many>` | Adds a relation |
| `lattice mark-reviewed <TERM>... --by <NAME>` | Records a [review](schema.md#owners-and-reviews) of a class, metric, or enum |
| `lattice diff <OLD> <NEW> [--fail-on breaking]` | Compares two versions |
| `lattice export <FORMAT>` | [Exports](export.md) `owl`, `shacl`, `jsonschema`, `python`, `typescript`, `markdown`, `linkml`, or `ossie` |

## Records

| Command | Does |
|---|---|
| `lattice add record <CLASS> <ID> --attrs '<JSON>'` | Creates or updates a [record](records.md) |
| `lattice link <CLASS> <ID> <RELATION> <TARGET_ID>` | Links records |
| `lattice unlink <CLASS> <ID> <RELATION> <TARGET_ID>` | Removes a link |
| `lattice delete <CLASS> <ID>` | Hides a record |
| `lattice forget <CLASS> <ID> [--yes]` | Removes a record's history |
| `lattice check-data` | Checks all records |
| `lattice duplicates <CLASS>` | Finds [probable duplicates](records.md#duplicates) (`--by`) |
| `lattice merge <CLASS> <KEEP_ID> <OTHER_ID>` | [Merges](records.md#duplicates) one record into another (`--yes`) |
| `lattice show-record <CLASS> <ID>` | Shows one record (`--as-of`, `--format text\|json`) |
| `lattice import <FILE> --as <CLASS> --id-column <COL>` | [Imports](import.md) CSV, JSON, or a SQLite `--table` (`--map`, `--on-error`) |
| `lattice import --all` | Runs `imports.json` |
| `lattice query <CLASS>` | [Queries](query.md) (`--where`, `--follow`, `--latest`, `--for-each`, `--then-where`, `--total`, `--group-by`, `--having`, `--count-groups`, `--sort`, `--limit`, `--as-of`, `--format`, `--database`) |
| `lattice test [FILE]` | Runs [competency questions](testing.md) (`--question-numbers`, `--database`) |
| `lattice explore` | Opens the [browser view](explorer.md) to look at, change, and chat about the project (`--port`, `--no-open`, `--read-only`). |

## Drafting

| Command | Does |
|---|---|
| `lattice ingest <PATH>` | Reads [sources](sources.md) (`--as`, `--git --rev`, `--plugin`) |
| `lattice draft` | [Proposes](drafting.md) an ontology (`--provider`, `--model`, `--min-support`) |
| `lattice review [DRAFT]` | Accepts or rejects proposals (`--min-support`, `--accept-all`) |

## Sharing and integration

| Command | Does |
|---|---|
| `lattice lock [PATH]` | Records [imports](sharing.md) in `ontology.lock.json` |
| `lattice pkg add\|check\|update` | Manages package imports |
| `lattice mcp [DIR]` | Serves [MCP](mcp.md) to an AI assistant (`--read-only`, `--database`) |
| `lattice sparql --query <FILE>` | [SPARQL](export.md#sparql), in `sparql` builds only |

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | Problems found in the ontology, records, questions, or diff |
| 2 | Wrong usage, or a file could not be read or written |
| 3 | An external step failed, such as an unreachable model |

## Environment variables

| Variable | Used for |
|---|---|
| `LATTICE_API_KEY` | The key for a hosted drafting model |
| `LATTICE_PYTHON` | The Python environment to read packages from |

## What a project folder contains

| Path | Commit it? |
|---|---|
| `ontology.yaml`, `ontology.lock.json`, `mappings.yaml`, [`tables.yaml`](tables.md) | yes |
| `data/*.jsonl` | yes, unless the records are private |
| `competency-questions.json`, `imports.json` | yes |
| `.lattice/` (indexes, caches, ingested text) | no; `lattice init` ignores it |
