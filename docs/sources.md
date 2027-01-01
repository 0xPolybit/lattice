# Document sources and plugins

`lattice ingest` collects text for [drafting](drafting.md). Each run replaces `.lattice/ingest/documents.jsonl`.

## Built-in sources

| Source | Command |
|---|---|
| A file or folder (Markdown, text, CSV, JSON, JSON Lines, SQL, WebVTT) | `lattice ingest ./folder` |
| The schema of a [SQLite](#sqlite) or [PostgreSQL](#postgresql) database | `lattice ingest shop.db` or `lattice ingest env:SHOP_DB` |
| ChatGPT data export | `lattice ingest export.zip --as chatgpt` |
| Slack export | `lattice ingest slack-export.zip --as slack` |
| A Git commit | `lattice ingest ./repo --git --rev HEAD` |
| PDF text (needs `pdftotext` from Poppler) | `lattice ingest ./papers --as pdf` |

Folders are read recursively. Scanned PDFs without text are not read, and Parquet is not supported. If nothing can be read, the previous ingest file is kept.

## Databases

Lattice drafts classes from the tables of a database, and writes the [`tables.yaml`](tables.md) that says where each one is stored.

A draft also proposes reverse links. For example, `orders.customer_id` gives you
`Order.customer` and `Customer.orders`, backed by the same column. During review,
accept the forward link first to make its reverse link available. This also works
for links stored in a separate table, such as `order_products`.

### SQLite

```sh
lattice ingest shop.db
lattice draft
lattice review draft/
lattice query Order --total count --database shop.db
```

The last line [queries the database](tables.md#query-the-database) itself. Nothing is imported.

SQLite does not make you declare types or foreign keys, so Lattice also looks at the rows and proposes what they show:

- `customer_id` links to `customers` when at least one of its values is an id there.
- A text column that holds only dates or times gets that type.
- `status` gets a list of allowed values when it repeats a few, by [the rule for CSV columns](drafting.md#without-a-model).

The review card shows the evidence, so you can reject what is only true by chance:

```text
relation Order.customer → Customer (zero or one) — supported by 1 document(s)
  shop.db:5  "FOREIGN KEY /* not declared: 2 of its 2 different values are there */ ("customer_id") REFERENCES "customers" ("id")"
```

The file must end in `.db`, `.sqlite`, or `.sqlite3`, and you name it yourself: databases inside a folder are skipped. Lattice opens it read-only. It copies the schema and those few repeated values into `.lattice/ingest/`, and no rows. Reading a database is an [optional feature](install.md#optional-features) when you build from source.

### PostgreSQL

Put the [address of the database](tables.md#postgresql) in an environment variable, and name that variable after `env:`.

```sh
export SHOP_DB='postgres://reader:password@db.example.com/shop'
lattice ingest env:SHOP_DB
lattice draft
lattice review draft/
lattice query Order --total count --database env:SHOP_DB
```

Lattice reads the tables that this user may read, in every schema, with their keys, checks, enums, and comments. It leaves out views, the partitions of a table, and the tables of extensions. It looks at the rows for the same undeclared links, dates, and allowed values as in [SQLite](#sqlite), and copies no rows.

> To find these, Lattice reads each text column in full. For a large database, use a copy, or save the schema to a file as below.

### Other databases

Save the schema to a `.sql` file with the tool you already use, and ingest that:

| Database | Save the schema |
|---|---|
| PostgreSQL, without a connection | `pg_dump --schema-only shop > shop.sql` |
| MySQL, MariaDB | `mysqldump --no-data shop > shop.sql` |
| SQL Server | In Management Studio: Tasks → Generate Scripts |

```sh
lattice ingest shop.sql
lattice draft
lattice review draft/
```

### What the draft takes

A schema says more than a table of values does, so Lattice reads what it declares instead of guessing:

| In the schema | In the draft |
|---|---|
| `CREATE TABLE orders` | The class `Order` |
| `total numeric(10,2)` | The attribute `total`, a `decimal` |
| `customer_id int REFERENCES customers (id)` | The relation `customer`, to `Customer` |
| `CHECK (status IN ('pending', 'paid'))`, or an `ENUM` type | A list of allowed values |
| `order_products (order_id, product_id)`, two references and nothing else | The relation `products` of `Order`, to many `Product` |
| `NOT NULL` and `UNIQUE` | `required` and `unique` |
| `COMMENT` on a table or column | A description |

The primary key becomes the record's own id, unless other tables refer to another unique column, such as `cards (uuid)`: then that column is the id. A key of several columns stays as attributes and relations; the record's id is then the row number in SQLite, and for other databases the table is left out of `tables.yaml`, which `lattice draft` tells you. Defaults and views are not carried over, and an array column is drafted as a single text value: add `many` yourself after the review.

You do not need the rows in a `.sql` file. A dump that holds them works too, but its text is then copied into `.lattice/ingest/`. To bring rows in as records, [import a SQLite database](import.md#sqlite) directly, or export each table of another database as CSV and [import that](import.md).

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
