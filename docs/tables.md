# Name your database tables

If your data is already in a database, `tables.yaml` says which table and columns hold each class. It sits beside `ontology.yaml`, so an ontology that you share stays free of your table names.

> Lattice does not run queries on your database yet. For now the names appear in `lattice show`, for people and assistants who write SQL, and in the [Apache Ossie export](export.md#apache-ossie). To query records with Lattice, [import them](import.md#sqlite).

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

`lattice check` reports a class, attribute, or relation that is not in your ontology. It does not open the database, so it cannot tell whether a table or column exists.

Renaming a class or attribute in the [Explorer](explorer.md) updates this file and keeps the same tables and columns. An [assistant](mcp.md#suggested-changes) can suggest changes to it.

## Next

[Export the ontology with its tables](export.md#apache-ossie).
