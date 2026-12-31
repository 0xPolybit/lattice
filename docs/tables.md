# Name your database tables

If your data is already in a database, `tables.yaml` says which table and columns hold each class. It sits beside `ontology.yaml`, so an ontology that you share stays free of your table names.

Lattice can then [query a SQLite or PostgreSQL database](#query-the-database) directly. For any database, the names appear in `lattice show`, for people and assistants who write SQL, and in the [Apache Ossie export](export.md#apache-ossie).

You do not have to write it by hand: [`lattice draft`](sources.md#databases) writes it from a SQLite or PostgreSQL database, or a `.sql` file, and `lattice review` adds the tables of the classes you accept. If your ontology already exists, draft anyway: a class with the same name gets its table.

## An example

```yaml
tables:
  Customer:
    table: crm.customers
    id: customer_id
    columns:
      name: full_name
  Product:
    table: products
  Order:
    table: sales.orders
    columns:
      customer: customer_id
    links:
      items: {table: sales.order_items, from: order_id, to: product_id}
```

```sh
lattice check
lattice show Order
```

`show` now has a line for the table:

```text
Order
  A purchase made by one customer.
  stored in sales.orders: customer is customer_id, items is sales.order_items from order_id to product_id
```

## What to write

| Key | Meaning |
|---|---|
| `table` | The table or view. Add its schema or database when needed, as in `crm.customers`. For NVIDIA Auto-Ontology, write all three parts, as in `shop.crm.customers`. |
| `id` | The column with the record's id. Leave it out when it is `id`. |
| `columns` | The column of an attribute, or of a relation to one record. Leave out a column that has the same name. |
| `links` | For a relation to many records: the `table` that holds the links, the column with this record's id (`from`), and the column with the other record's id (`to`) |

- Write names as they are in the database, without quotes.
- A subclass can have a table of its own. Its `columns` may name attributes that it inherits.
- When a relation has an `inverse`, describe its links on one side only. If `Customer.orders` is the inverse of `Order.customer`, the column of `Order.customer` is enough.
- You can leave out classes that are not in a database.

`lattice check` reports a class, attribute, or relation that is not in your ontology. It does not open the database, so a table or column that does not exist is reported by the first query that needs it.

Renaming a class or attribute in the [Explorer](explorer.md) updates this file and keeps the same tables and columns. An [assistant](mcp.md#suggested-changes) can suggest changes to it.

## Query the database

Add `--database` to `lattice query`. The filters, relations, totals, groups, and metrics are the [same as for records](query.md), and nothing is imported.

```sh
lattice query Order --where status=shipped --database shop.db
lattice query Order --where 'customer.name=Ada' --total count --database shop.db
```

For a `shop.db` with the tables `customers` and `orders`, the second prints its answer, and before it the SQL that was run:

```text
SELECT COUNT(*) AS "count"
FROM "orders" AS t0
WHERE t0."customer_id" IN (SELECT t1."customer_id" FROM "customers" AS t1 WHERE t1."full_name" = 'Ada');

count
2
```

The SQL goes to standard error, so a file or a program that takes the output gets only the answer. You can run the SQL yourself to check it. For an average or a ratio, it gives the parts, and Lattice divides them.

The same option works in two more places:

```sh
lattice test --database shop.db
lattice mcp /absolute/path/to/your/project --database shop.db
```

`test` runs your [saved questions](testing.md) on the database. `mcp` makes an [assistant](mcp.md#read-a-database) query it, and gives it the SQL with each answer.

### PostgreSQL

Put the address of the database in an environment variable, and give `--database` the name of that variable after `env:`.

```sh
export SHOP_DB='postgres://reader:password@db.example.com/shop'
lattice query Order --where status=shipped --database env:SHOP_DB
```

In PowerShell, write `$env:SHOP_DB = 'postgres://…'` for the first line. The address holds a password, so Lattice does not take it on the command line, save it, or show it in a message.

- Use a user that may only read. Lattice also asks for a read-only transaction, so nothing can be written.
- Write a special character in the password as its percent code, such as `%40` for `@`.
- The connection is encrypted and the server's certificate is checked, unless the server is on this machine. To trust a certificate of your own, add it to your system, or name its file in `SSL_CERT_FILE`. For a private network without encryption, add `?sslmode=disable` to the address.
- A table outside the search path of the user needs its schema, as in `sales.orders`.

### What to know

- SQLite and PostgreSQL work for now. They are [optional features](install.md#optional-features) when you build from source.
- The database is opened read-only. Lattice never changes it.
- A table name in SQLite has no schema: write `orders`, not `sales.orders`.
- Values are read as [an import](import.md#sqlite) reads them: empty text is no value, `0` and `1` are booleans, and a time with no time zone is in UTC. Times in totals and groups are shown in UTC, and PostgreSQL gives all times that way.
- A query stops when a column it filters, totals, or groups by holds something that SQL would misread, such as `1,200.00` in a number or `12/05/2026` in a date.
- SQLite adds whole numbers exactly. It adds decimals as floating point, so Lattice rounds the result to 15 digits. PostgreSQL adds both exactly.
- Attributes with `many` values can be listed, but not filtered or totalled.
- `--sort` and `--limit` are part of the SQL when you list records. For totals, Lattice applies them, `--having`, and `--count-groups` itself, after it has divided any ratios, so the SQL gives all of them.
- A record in a list has no `source` or `updated_at`, and `--as-of` does not work, because a database does not keep its history. [Import the rows](import.md#sqlite) when you need that.
- A `note:` says what is missing from an answer, such as an attribute that has no column.
- A `note:` also counts broken links that a query goes through. If 1 of 5 orders names a customer who is not in the customers table, `--total distinct:customer.id` counts the customers of the other 4, and the note says `1 of 5 links of Order.customer lead to a record that is not in the database`.
- Every other command, and the Explorer, still reads the records in `data/`.

## Next

[Export the ontology with its tables](export.md#apache-ossie).
