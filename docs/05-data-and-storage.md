# 05 · Data and storage

> **Status:** draft v1 (2026-11-28) · blueprint only · decisions: ADR-003

Records are the things your design describes: this customer, that order. They are plain text files in your project, so git can track them, diff them, and restore them.

## The record format

Each class has one file, named after the class in snake case. `Customer` is stored in `data/customer.jsonl`. Each line is one operation, written as JSON:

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
| `at` | all | When the change was made, in ISO 8601 with a time zone. Defaults to the write time. |
| `source` | optional | Where the value came from, such as a file and row, or a drafting run and evidence item |
| `valid_from`, `valid_to` | optional | The dates the fact holds in the world, when they are known |

## How the current state is computed

Lattice applies the lines of each file in order. The result is the current state.

- `put` creates a record if it does not exist. Otherwise it updates only the attributes it names. Other attributes keep their values.
- A **single-valued relation** (`many: false`) keeps one target. A new `link` replaces the previous target.
- A **many-valued relation** keeps a set of targets. `link` adds one, and `unlink` removes one.
- `delete` hides a record from queries. Its lines stay in the file.

Nothing is ever edited in place. Changing a value means adding a line. Every earlier value stays in the file, so the history of a record can always be read.

If the `at` values inside a file go backwards, Lattice warns, because the order of the lines and the order of time disagree.

## Asking "what was true then?"

Two filters are available on every query.

- `--as-of <timestamp>` applies only the lines whose `at` is at or before the timestamp. It answers "what did the system know then?"
- `--valid-at <date>` keeps records whose `valid_from` and `valid_to` cover the date. It answers "what was true in the world then?"

Both are optional, and both work on plain files.

## What is checked, and when

| Check | When | Why |
|---|---|---|
| Class exists and is not abstract | on every write | A typo should fail at once |
| Attribute exists, and its value has the right type | on every write | Errors are caught where they are made |
| Enum value, `pattern`, `min`, `max` | on every write | Same |
| `unique` among current records | on every write | Uniqueness needs the current state, which is available at write time |
| Relation target class is correct | on every write | A link to the wrong kind of thing fails at once |
| Relation target exists | by `lattice check-data` | Records are often created in any order, so a dangling target is only a problem at the end |
| Required attributes and relations are present | by `lattice check-data` | Records are often built up in several steps |
| Deleted records still referenced | by `lattice check-data` | Shows where a deletion leaves a loose end |

`lattice import` runs the write-time checks on every row. With `--on-error skip` it reports rejected rows and keeps the rest. With the default, `--on-error fail`, it stops at the first error.

## Importing

```bash
lattice import customers.csv --as Customer --id-column email
lattice import orders.json --as Order --id-column id
```

- Columns named like attributes are imported directly. Other columns are ignored, with a warning.
- A column named like a relation holds the target's `id`, and it becomes a `link`.
- `--map column=attribute` renames a column.
- Each imported row gets `source: import:<file>#row=<n>`, so every value can be traced back.

## Querying

```bash
lattice query Order --where status=pending --follow customer
lattice query Customer --where 'name~Ada' --format json
lattice query Order --where placed_at>=2026-11-01 --as-of 2026-11-15T00:00:00Z
```

Filters are equality (`=`), substring (`~`), and comparison (`>=`, `<=`, `>`, `<`). `--follow` adds one level of related records. Output formats are table, JSON, and CSV.

The same queries exist in code, as shown in [07](07-commands-and-api.md).

## Removing data

`lattice forget Customer cust-001` removes every line about one record from its file. It is destructive, so it asks for confirmation, and it lists the files it will change.

Git keeps old copies of any file that was committed. To remove those as well, the history must be rewritten, and the tool says so. A person whose data must be removed completely should be handled through the repository's own history tools. Version 1 does not do this automatically.

## Storage backends

| Backend | When to use it | Status |
|---|---|---|
| JSON Lines files (default) | Most projects. Diffable, reviewable, and easy to back up. | Version 1 |
| SQLite (optional) | Large data sets, where loading every file on each run becomes slow | Version 1.x, behind the same interface |

The default is the files. SQLite stores the same operations in a table, with the current state kept in a second table. Switching backends requires one setting in `lattice.toml`, and `lattice export data` moves the data back to files.

## Performance

These are hypotheses to test in Phase 1, not promises.

- Loading one million operations and answering an indexed query within a few seconds on a typical laptop.
- Writing one thousand records per second through the Python library.

Each measurement will record the hardware, the size of the data, and the version of the tool.

## Privacy

Records about people are personal data. The files are only as private as the folder they sit in. Keep personal data out of shared repositories unless that is intended, and use your disk's encryption. Version 1 has no encryption of its own.
