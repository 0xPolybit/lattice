# 05 · Data and storage

> **Status:** draft v1 (2026-12-17) · JSONL replay, project loading, validated writes, `check-data`, CSV/JSON import, query, forget, a rebuildable equality-query index, an optional off-by-default SQLite derived accelerator (ADR-021), and a lock-free read-only MCP query implemented · decisions: ADR-003, ADR-017, ADR-021

Records are the things your design describes: this customer, that order. They are plain text files in your project, so git can track them, diff them, and restore them.

## The record format

Each class has one file, named after the class in snake case. `Customer` is stored in `data/customer.jsonl`. Non-CamelCase names that the schema checker allows with a warning, Windows reserved device names, and names too long for a portable filename use a stable `class-<digest>.jsonl` name instead. The project loader checks for filename collisions before reading logs.

On case-insensitive filesystems, a class log whose name differs only by case resolves to the canonical filename. On case-sensitive filesystems, a name such as `data/Customer.jsonl` is diagnosed with the expected spelling. Lattice refuses record logs or the project lock that are symlinks or have multiple hard links.

Each line is one operation, written as JSON:

```json
{"op":"put","class":"Customer","id":"cust-001","attrs":{"name":"Ada Lovelace","email":"ada@example.org"},"at":"2026-11-28T09:00:00Z","source":"import:customers.csv#row=1"}
{"op":"put","class":"Order","id":"ord-100","attrs":{"placed_at":"2026-11-28T09:05:00Z","status":"pending"},"at":"2026-11-28T09:05:00Z"}
{"op":"link","class":"Order","id":"ord-100","relation":"customer","to":"cust-001","at":"2026-11-28T09:05:01Z"}
```

| Field | Used by | Meaning |
|---|---|---|
| `op` | all | `put`, `link`, `unlink`, or `delete` |
| `class` | all | The class the record belongs to |
| `id` | all | The record's identifier, unique within its class |
| `attrs` | `put` | The attribute values to set |
| `relation`, `to` | `link`, `unlink` | The relation and the target record's `id` |
| `at` | all | When the change was made, in RFC 3339 with a time zone. Writers default to the write time. |
| `source` | optional | Where the value came from, such as a file and row, or a drafting run and evidence item |
| `valid_from`, `valid_to` | optional | Calendar dates in `YYYY-MM-DD` form for when the fact holds in the world |

Logs are UTF-8. A UTF-8 BOM is accepted only at the start of the first line. Blank lines, duplicate JSON keys, and JSON object values for attributes are errors. Each operation line is limited to 1 MiB, excluding an LF or CRLF line ending. Many-valued attributes use JSON arrays.

Writers take an exclusive OS lock at `.lattice/records.lock`, validate against the current state, append one complete line, and flush it. If a write fails partway through, the writer restores the original file length. A valid final line without a newline is accepted; the next writer inserts the separator before its own line. `check-data` takes a shared lock and creates `.lattice/records.lock`, so the project directory must allow this small local metadata write. Record writers refuse symlinked `.lattice/` or `data/` directories, symlinked or hard-linked logs, and read-only log files. `check-data` can read a read-only log.

`lattice add record`, `lattice link`, `lattice unlink`, and `lattice delete` append these operations. Each command uses the current UTC time for `at`. A write refuses malformed logs and reports the file and line to repair before trying again. Both writes and `lattice check-data` reject orphan `.jsonl` files whose class is no longer in the schema. `check-data` validates all live records together after replay and reports the log path and line for record errors.

## How the current state is computed

Lattice applies the lines of each file in order. The result is the current state.

- `put` creates a record if it does not exist. Otherwise it updates only the attributes it names. Other attributes keep their values.
- `link` adds a relation to a record and creates a relation-only record shell when its id has not appeared yet. `unlink` on an unknown id is a no-op and does not create a record.
- A **single-valued relation** (`many: false`) keeps one target. A new `link` replaces the previous target.
- A **many-valued relation** keeps a set of targets. `link` adds one, and `unlink` removes one.
- `delete` hides a record and clears its current attributes, relations, and valid-time/source metadata. Its lines stay in the file. A later `put` starts a clean record; links and unlinks between the delete and that put are ignored. Historical reads before the delete still show the earlier state.
- The CLI refuses to delete an unknown or already-deleted record, and refuses to link or unlink a deleted source record. Replay still ignores those operations if they appear in a hand-edited log.

Nothing is ever edited in place. Changing a value means adding a line. Every earlier value stays in the file, so the history of a record can always be read.

If a line's `at` value is earlier than any earlier line's timestamp, Lattice warns, because the order of the lines and the order of time disagree.

## Asking "what was true then?"

Phase 1 implements the event-time filter. Valid-time metadata is preserved and date-checked; the `--valid-at` query filter is planned for a later phase.

- `--as-of <timestamp>` applies only the lines whose `at` is at or before the timestamp. It answers "what did the system know then?"

`--as-of` is optional and uses an RFC 3339 timestamp with a time zone.

## What is checked, and when

| Check | When | Why |
|---|---|---|
| Class exists and is not abstract | on every write | A typo should fail at once |
| Attribute exists, and its value has the right type | on every write | Errors are caught where they are made |
| Enum value, `pattern`, `min`, `max` | on every write | Same |
| `unique` among current records of the declaring class and its subclasses | on every write | Uniqueness needs the current state, which is available at write time |
| Relation exists on the source class | on every link or unlink | A typo should fail at once |
| Relation target class is correct | on link when an existing target id is found; missing targets by `lattice check-data` | A target may be a record of the declared class or any subclass; records can be created in any order |
| Required attributes and relations are present | by `lattice check-data` | Records are often built up in several steps |
| Deleted records still referenced | by `lattice check-data` | Shows where a deletion leaves a loose end |

The current writer and whole-project checks are used by the Rust CLI. Required attributes and relations may be built over several operations; `check-data` reports them when they are still missing from a live record. An inherited `unique` constraint applies across the declaring class and descendants that inherit that declaration. A child declaration with the same member name and kind shadows the parent's constraint and type for that child. A relation to an abstract base class can point to any matching descendant. Linking to an existing deleted target is refused; a missing target is deferred to `check-data`. If multiple live records in the target class or its descendants share an id, the target is ambiguous; one live match takes precedence over deleted matches with that id. If only deleted matching records remain, `check-data` reports them as deleted. A deleted record in an unrelated class does not block a forward reference.

`lattice import` runs the write-time checks on every row. It validates a row's `put` and relation links together, so an invalid relation does not leave a partially imported record. Accepted rows are written to the class log with one atomic replacement. With `--on-error skip` it reports rejected rows and continues. With the default, `--on-error fail`, it stops at the first invalid row while keeping the accepted prefix. A structural CSV or JSON parse error stops either mode after preserving all complete rows read before that error.

## Importing

```bash
lattice import customers.csv --as Customer --id-column email
lattice import orders.json --as Order --id-column id
```

CSV input has a header row; JSON input is an array of flat objects. Both formats may start with a UTF-8 BOM. Duplicate JSON object keys are errors. `--id-column` names the input field used as the record id. JSON ids must be non-empty strings. A field named like an attribute is imported directly; `--map COLUMN=ATTRIBUTE` maps another field name to an attribute. The id field is also retained as an attribute when it matches a declared attribute, even when a mapping also copies it to another attribute. If multiple fields would provide the same attribute, the row is rejected. Unknown fields are ignored with a warning.

CSV cells are converted using the schema type: strings, dates, datetimes, and enum values stay strings; integer, decimal, and boolean cells are parsed as JSON scalar values. A many-valued attribute or relation uses JSON array syntax in a CSV cell. JSON values keep their JSON types. Empty CSV cells and absent JSON fields are omitted; JSON `null` is passed to attribute validation and rejected as a relation value. A relation field contains one target id, or an array of string ids for a many-valued relation, and becomes one or more `link` operations. A map source must appear in the CSV header. A JSON map source must appear in at least one object row when the array parses successfully; if the JSON structure is malformed, that structural error takes precedence and complete preceding rows may still be imported.

Each imported row gets `source: import:<file>#row=<n>`, where `n` is its one-based data-row number, so every value can be traced back. All operations in an accepted import batch share one UTC timestamp assigned after the project lock is acquired. `--on-error` accepts `fail` (the default) or `skip`. The command reports rejected rows and exits with code 1 when any row or structural parse error occurs; file and storage errors use code 2. A structural parse error preserves the preceding complete rows; an input read error aborts without writing any rows. Successful accepted rows are published as one atomic class-log replacement. Existing file mode and ownership are retained on Unix; Windows replacements retain the existing owner, group, and DACL. Imports currently have no hard size limit: the parser buffers decoded source rows and staged encoded events, and atomic replacement also reads the existing class log and complete replacement into memory. The [Phase 1 scale benchmark](phase1-benchmark.md) records query latency and log size, but it does not measure peak import memory or set a safe maximum size.

## Querying

```bash
lattice query Order --where status=pending --follow customer
lattice query Customer --where 'name~Ada' --format json
lattice query Order --where placed_at>=2026-11-01 --as-of 2026-11-15T00:00:00Z
```

Filters are equality (`=`), substring (`~`), and comparison (`>=`, `<=`, `>`, `<`) against attributes. Repeat `--where` to combine filters; every filter must match. A filter may name an attribute on the requested class or any of its subclasses; records without that attribute do not match. Integer and decimal comparisons retain exact digits. For many-valued attributes, a comparison matches when any item matches. `--follow` may be repeated and includes one level of live records for each named relation. Querying a class includes its subclasses.

`--as-of` is inclusive and applies to every class log in the same snapshot. Followed targets are resolved only within the relation's declared target class and its descendants; missing and deleted targets are omitted. The result order follows class order in `ontology.yaml`, then record id order.

Output formats are table, JSON, and CSV. JSON returns an array of records with `class`, `id`, `attrs`, `relations`, source and valid-time metadata, `updated_at`, and a `followed` map keyed by relation. CSV has the same record values, with `attrs`, `relations`, and `followed` encoded as JSON cells. Table output is tab-separated with attributes and relations shown as compact JSON; control characters in class names and ids are escaped so each record stays on one row.

The same query function is available in the Rust, Python, and Node libraries for projects opened from disk. A project created from schema text has no record directory and cannot query records. See [07](07-commands-and-api.md).

Current-state queries with a selective equality filter may use a rebuildable index in `.lattice/records-index.bin`. Lattice checks the schema and record-log contents before using it; writes through Lattice invalidate it automatically, and edits to JSONL are detected on the next query. JSONL remains the source of truth. The index keeps record offsets and equality postings, not a second authoritative copy of the data. Queries with `--as-of`, range or substring filters, no useful equality filter, or a broad match use full replay instead. The first query after the logs change rebuilds the index and takes longer; repeated selective queries use it.

In builds compiled with the optional, off-by-default `sqlite` feature, `lattice query ... --accelerator sqlite` selects an additional derived acceleration cache at `.lattice/records-index.sqlite3`. It is strictly opt-in: the default `query` path, feature-off builds, bindings, and MCP never create or use it. JSONL remains authoritative; the cache holds derived current-state index rows only and is rebuilt from JSONL when the shared schema/log fingerprint, magic, format version, or body checksum does not match. It uses the same canonical equality semantics, subclasses, filters, cutoff/fallback, ordering, `follow`, and output shape as `.lattice/records-index.bin`; `--as-of` and non-equality shapes keep full replay. Builds take the project lock, use a temporary file and rename, refuse symlinked or hard-linked cache files and symlinked `.lattice/`, use local-only SQLite with no extension loading and `journal_mode=DELETE`, and fall back to the existing JSONL/index path if the cache cannot be read, verified, or written. Delete `.lattice/records-index.sqlite3*` to reset it (ADR-021). `lattice forget` removes this derived cache and its side files before reporting success, including from feature-off builds, so forgotten operations do not survive in it.

The `query_records` MCP tool runs the same validation and returns the same JSON array shape and order, but it reads the JSONL logs directly without the project lock and without reading or writing `.lattice/records-index.bin` or `.lattice/records-index.sqlite3`. Running it leaves `.lattice/records.lock` and both derived caches untouched, whether or not the `sqlite` feature is compiled in ([20](20-mcp-server.md)). Because it takes no lock, a query concurrent with a CLI write can fail on a half-written line or read class logs at slightly different moments; retry after the write finishes.

## Removing data

`lattice forget Customer cust-001` removes every operation for one record from its class log. It lists the file it will change and asks for confirmation; `--yes` skips the prompt for scripts. The log is replaced atomically while holding the project lock, so other record operations cannot be lost. It also removes the derived `.lattice/records-index.sqlite3` cache and side files (including when built without the `sqlite` feature) before reporting success; the binary `.lattice/records-index.bin` index is invalidated by fingerprint and rebuilt on the next eligible query. Forget does not rewrite Git history or remove relation lines from other class logs. After forgetting a target that other records link to, `lattice check-data` reports those links as missing.

Git keeps old copies of any file that was committed. To remove those as well, the history must be rewritten, and the tool says so. A person whose data must be removed completely should be handled through the repository's own history tools. Version 1 does not do this automatically.

## Storage backends

| Backend | When to use it | Status |
|---|---|---|
| JSON Lines files (default) | Most projects. Diffable, reviewable, and easy to back up. | Version 1; authoritative |
| SQLite (optional derived accelerator) | Explicit evaluation via a feature-on source build and `query --accelerator sqlite`; not the canonical store | Implemented behind off-by-default Cargo feature `sqlite` (ADR-021) |

JSONL remains the default and source of truth; there is no migration, dual write, or required SQLite dependency. The rebuildable current-state index `.lattice/records-index.bin` and the optional derived `.lattice/records-index.sqlite3` cache are stored under `.lattice/` and can be removed; Lattice recreates them from the logs when needed. Default builds, bindings, MCP, and `lattice.toml` expose no SQLite setting. The recorded `0.446 s` warm median still meets the one-second target, so SQLite remains opt-in and off by default; feature-on artifacts are not approved for publication.

## Performance

On the Phase 1 benchmark machine, a selective equality query over one million operations has a warm median of `0.446 s`, below the under-one-second target. The first query after the data changes takes `6.723 s` because it builds a 58.9 MiB index for the 112.3 MiB log. Each timing uses a new CLI process and includes source-file validation. These are measurements of one machine and synthetic dataset, not general guarantees; see the [Phase 1 benchmark](phase1-benchmark.md).

- Writing one thousand records per second through the Python library is deferred until the bindings expose record writes. Phase 1 exposes record queries in the language bindings and writes through the CLI.

### Command timings

Measured on the same Windows 11 machine and release binary as the Phase 1 benchmark above. The generated project has 200,000 `Item` records in a 27,958,000-byte JSONL log with three required attributes, including one unique string. Each command ran once to warm derived files and then three timed runs; the table shows median wall time and the highest peak working set across the timed runs. The impact report time includes the Python script and the commands it runs.

| Command (200,000 records) | Before this pass | After this pass |
|---|---|---|
| `check` | 0.012 s · 7 MB | 0.013 s · 7 MB |
| `check-data` | 0.939 s · 362 MB | 1.031 s · 362 MB |
| `import` (200,000 rows) | 4.283 s · 1409 MB | 4.203 s · 1185 MB |
| `query` (`code=...`, replay) | 0.797 s · 358 MB | 0.835 s · 358 MB |
| `test` (4 questions) | 3.203 s · 363 MB | 1.315 s · 388 MB |
| `show-record` | 1.025 s · 561 MB | 0.075 s · 36 MB |
| Impact report | 11.271 s · 18 MB | 5.911 s · 18 MB |
| MCP `run_questions` (4 questions) | 3.137 s · 362 MB | 1.177 s · 364 MB |

On the 7-record shop example every command finished in 0.25 s or less after the pass; the slowest was the impact report at 0.246 s, and peak working set was at most 18 MB. The unchanged `check-data`, `query`, and import times are within run-to-run variation on this machine. The speed-ups reuse one record snapshot across competency questions, load records once for MCP `run_questions`, look up one record through an existing index in `show-record`, and consume imported rows instead of cloning them. These numbers describe one machine and one synthetic project, not a guarantee; see [Phase 1 benchmark](phase1-benchmark.md#v011-command-benchmark).

Each measurement records the hardware, the size of the data, and the version of the tool.

### Import size and speed

Measured with the release `lattice` binary on one Windows 11 development machine. The input was a CSV with `id,name,email` columns imported with `--as Customer --id-column id` into the shop schema:

| Rows | `Customer.email` unique? | Time | Peak working set |
|---|---|---|---|
| 40,000 | yes | 1.9 s | 174 MB |
| 200,000 | yes | 8.5 s | 831 MB |
| 200,000 | no | 9.5 s | 683 MB |

- **Memory grows with the file.** An import reads all rows and holds them until the batch is written. On this machine a row used about 4 KB at peak, so a 1 million-row file would need roughly 4 GB.
- **Unique string attributes are checked through an index.** Each import builds a table of the live values once and updates it as rows are accepted, so they no longer make large imports slow. Before this index, 40,000 rows with a unique attribute took 112 s. Unique attributes of other types, and many-valued ones, are still checked by scanning the records.

These numbers describe one machine and one synthetic file, not a guarantee.

## Privacy

Records about people are personal data. The files are only as private as the folder they sit in. Keep personal data out of shared repositories unless that is intended, and use your disk's encryption. Version 1 has no encryption of its own.
