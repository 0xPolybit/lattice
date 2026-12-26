# Document sources and plugins

`lattice ingest` collects text for [drafting](drafting.md). Each run replaces `.lattice/ingest/documents.jsonl`.

## Built-in sources

| Source | Command |
|---|---|
| A file or folder (Markdown, text, CSV, JSON, JSON Lines, SQL, WebVTT) | `lattice ingest ./folder` |
| ChatGPT data export | `lattice ingest export.zip --as chatgpt` |
| Slack export | `lattice ingest slack-export.zip --as slack` |
| A Git commit | `lattice ingest ./repo --git --rev HEAD` |
| PDF text (needs `pdftotext` from Poppler) | `lattice ingest ./papers --as pdf` |

Folders are read recursively. Scanned PDFs without text are not read, and Parquet is not supported. If nothing can be read, the previous ingest file is kept.

## Databases

Drafting does not connect to a database. Save its schema to a `.sql` file with the tool you already use, and ingest that:

| Database | Save the schema |
|---|---|
| PostgreSQL | `pg_dump --schema-only shop > shop.sql` |
| MySQL, MariaDB | `mysqldump --no-data shop > shop.sql` |
| SQLite | `sqlite3 shop.db .schema > shop.sql` |
| SQL Server | In Management Studio: Tasks → Generate Scripts |

```sh
lattice ingest shop.sql
lattice draft
lattice review draft/
```

A schema says more than a table of values does, so Lattice reads what it declares instead of guessing:

| In the schema | In the draft |
|---|---|
| `CREATE TABLE orders` | The class `Order` |
| `total numeric(10,2)` | The attribute `total`, a `decimal` |
| `customer_id int REFERENCES customers (id)` | The relation `customer`, to `Customer` |
| `CHECK (status IN ('pending', 'paid'))`, or an `ENUM` type | A list of allowed values |
| `NOT NULL` and `UNIQUE` | `required` and `unique` |
| `COMMENT` on a table or column | A description |

The primary key becomes the record's own id. A key of several columns stays as plain attributes. Defaults and views are not carried over, and an array column is drafted as a single text value: add `many` yourself after the review.

You do not need the rows to draft. A dump that holds them works too, but its text is then copied into `.lattice/ingest/`. To bring rows in as records, [import a SQLite database](import.md#sqlite) directly, or export each table of another database as CSV and [import that](import.md).

## Plugins

A plugin reads a source Lattice does not know. It is a program **you** choose by path:

```sh
lattice ingest ./wiki --plugin ./plugins/local-wiki/local_wiki.py
```

> A plugin runs with your user permissions and is **not sandboxed**. It can read your files and use the network. Run only plugins you trust.

Lattice shows the plugin's path, name, and description and asks `y/N` before running it. In scripts, add `--consent-plugin`. Consent is never saved, Lattice never searches for plugins, and `LATTICE_*` variables are not passed to them.

The repository's `plugins/local-wiki` reads a folder of Markdown files and is a working starting point.

## Write a plugin

A plugin is any executable (a `.py` file runs with Python) that handles two calls.

**Describe.** When run with `--describe`, print one JSON object:

```json
{"protocol":1,"name":"notes","description":"Reads .txt files. Offline and read-only."}
```

**Ingest.** Otherwise, read one request line from standard input:

```json
{"protocol":1,"input":"./wiki"}
```

and print one document per line to standard output:

```json
{"id":"doc:leave.txt","source":"leave.txt","text":"Employees accrue leave.","metadata":{}}
```

| Field | Rule |
|---|---|
| `id` | Required, unique |
| `source` | Required: where the text came from |
| `text` | Required |
| `time` | Optional string |
| `metadata` | Optional object with string values |

A minimal plugin:

```python
import json, pathlib, sys

if "--describe" in sys.argv:
    print(json.dumps({"protocol": 1, "name": "notes", "description": "Reads .txt files."}))
else:
    request = json.loads(sys.stdin.readline())
    for path in sorted(pathlib.Path(request["input"]).glob("*.txt")):
        print(json.dumps({"id": "doc:" + path.name, "source": path.name,
                          "text": path.read_text(encoding="utf-8")}))
```

Write diagnostics to standard error. Unknown fields, duplicate ids, invalid JSON, empty output, or a non-zero exit fail the run and keep the previous file. Limits: 1 MiB a line, 4 MiB in total, and 60 seconds (change with `--plugin-timeout`).

## Next

[Draft an ontology](drafting.md) from what you ingested.
