# Import data

`lattice import` loads records from a CSV file, a JSON array, or a SQLite database, and checks every row against your ontology. The examples use the shop from the [quickstart](quickstart.md).

## CSV

`customers.csv`:

```text
id,name,email
cust-010,Linus,linus@example.org
cust-011,Bad,not-an-email
```

```sh
lattice import customers.csv --as Customer --id-column id --on-error skip
```

```text
error: customers.csv: row 2: record 'Customer:cust-011' attribute 'email' does not match pattern '^[^@]+@[^@]+$'
Imported 1 row(s) into Customer; rejected 1 row(s).
```

## JSON, with renamed fields and links

`orders.json`:

```json
[{"order_no":"ord-200","placed":"2026-12-05T09:00:00Z","status":"paid","customer":"cust-010","items":["book-001"]}]
```

```sh
lattice import orders.json --as Order --id-column order_no --map placed=placed_at
```

A field named after a relation (`customer`, `items`) becomes a link.

## SQLite

No ontology yet? [Draft one from the database](sources.md#sqlite). To leave the rows where they are, [query the database](tables.md#query-the-database) instead.

Name the database and one of its tables. Lattice opens the file read-only and never changes it.

```sh
lattice import shop.db --table customers --as Customer --id-column id
lattice import shop.db --table orders --as Order --id-column id --map customer_id=customer
```

`--map customer_id=customer` turns the foreign key into a link. Leave out `--table` to see the tables the database has.

The file must end in `.db`, `.sqlite`, or `.sqlite3`. SQLite support is an [optional feature](install.md#optional-features) when you build from source, and it is not in the v0.3.0 download.

`--table` also takes a view. Use one to pick rows, change values, or collect links from a joining table:

```sql
CREATE VIEW orders_with_items AS
SELECT o.*, (
  SELECT json_group_array(CAST(product_id AS TEXT))
  FROM order_items WHERE order_id = o.id
) AS items
FROM orders o;
```

For another database, export each table as CSV.

## Options

| Option | Meaning |
|---|---|
| `--table <TABLE>` | The table or view to read from a SQLite database |
| `--as <CLASS>` | The class every row becomes |
| `--id-column <NAME>` | The field used as the record id |
| `--map <COLUMN>=<NAME>` | Read a differently named field as this attribute or relation. Repeat it as needed. |
| `--on-error fail` | The default: stop at the first bad row. Rows before it stay imported. |
| `--on-error skip` | Report bad rows and continue |

The command exits with 1 when any row is rejected, so scripts notice.

## Repeat a set of imports

Once your files are clean (fix the bad row above), save the list in `imports.json` in the project folder:

```json
{
  "imports": [
    {"file": "customers.csv", "as": "Customer", "id_column": "id"},
    {"file": "orders.json", "as": "Order", "id_column": "order_no", "map": {"placed": "placed_at"}}
  ]
}
```

```sh
lattice import --all
```

Entries run in order, and each may set `on_error`. An entry for a SQLite database also names its `table`. The list stops at the first entry that rejects a row; entries already imported stay.

## How values are read

- CSV needs a header row. Cells are converted to the attribute's type. Empty cells are left out.
- A `many` attribute or relation is a JSON array, written inside the cell for CSV: `"[""book-001"",""book-002""]"`.
- JSON must be an array of flat objects, and ids must be non-empty strings.
- SQLite values follow the CSV rules, and `NULL` is left out. For a `boolean`, `0` and `1` are read as false and true. A `datetime` such as `2026-12-05 09:00:00` with no time zone is read as UTC, as SQLite does. Binary columns cannot be imported.
- Fields that match no attribute or relation are ignored with a warning.
- Each imported record gets a `source` such as `import:customers.csv#row=1` or `import:shop.db#table=customers&row=1`, so you can trace it back.

Importing a row for an existing id updates that record.

## Merged records

After [`lattice merge`](records.md#duplicates), a file may still hold the old record. Lattice skips that row, so later changes to it are not imported, and points links to it at the kept record:

```text
warning: customers.csv: row 3: skipped 'cust-007', which was merged into 'cust-001'
```

Skipped rows do not count as rejected, and the command still succeeds.

## Large files

An import keeps the records it is writing in memory until it finishes. In one measurement on Windows, a million customer rows (a 56 MB file) took 8 seconds and peaked at about 1.3 GB. Split files that would not fit.

## Next

[Query what you imported](query.md), and [save the answers that must not change](testing.md).
