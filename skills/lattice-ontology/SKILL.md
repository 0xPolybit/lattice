---
name: lattice-ontology
description: Create or change a Lattice ontology (ontology.yaml) and load records into it. Use when a project has an ontology.yaml with classes, or when asked to model a domain, define business terms or a metric such as revenue, add a class, attribute, relation, or enum, import data into Lattice, or fix a LAT-E or LAT-W finding.
---

# Change a Lattice ontology

Lattice keeps the meaning of business data in `ontology.yaml`, and one JSON Lines file of records for each class in `data/`. The `lattice` command checks both. Run it in the folder that holds `ontology.yaml`. The examples use a shop with customers, products, and orders.

If `lattice` is missing, point the person to https://github.com/0xPolybit/lattice/blob/main/docs/install.md. If it does not know a command below, it is an older version: `lattice --help` lists what it has.

## Before you change anything

```sh
lattice show
lattice find client
```

`find` also looks at synonyms, so it shows whether the idea already exists under another name. If it does, add a synonym and not a second class. For a new project, run `lattice init <name>`.

Ask which questions the data must answer, if you do not know. The nouns in them become classes, the facts attributes, and the connections relations.

## The file

```yaml
name: shop
version: 0.1.0
description: A small online shop.

enums:
  OrderStatus:
    values: [pending, paid, shipped, cancelled]

classes:
  Customer:
    description: A person or company that buys from the shop.
    synonyms: [client, buyer]
    attributes:
      name: {type: string, required: true}
      email: {type: string, unique: true}

  Order:
    description: A purchase made by one customer.
    attributes:
      placed_at: {type: datetime, required: true}
      status: {type: OrderStatus, required: true}
      amount: {type: decimal, unit: EUR, min: 0}
      tags: {type: string, many: true}
    relations:
      customer: {to: Customer, required: true, inverse: orders}
    metrics:
      revenue:
        total: sum:amount
        where: [status=shipped]
        description: What shipped orders are worth.
```

- Classes are `CamelCase`. Attributes, relations, and metrics are `snake_case`, and share one list of names in a class.
- Types are `string`, `integer`, `decimal`, `boolean`, `date`, `datetime`, or the name of an enum.
- Use a relation for another record, never an attribute such as `customer_id`. When a link has facts of its own, such as the due date of a loan, make it a class.
- `is_a: Parent` inherits attributes, relations, and metrics.
- Every record has an `id` of its own. `id`, `op`, `at`, `source`, and `class` cannot be names.
- A metric is `count`, or `sum`, `average`, `min`, `max`, or `distinct` (how many different values) of one field, with filters. It can multiply two fields of the same record, as in `sum:quantity * unit_price`, or divide two totals or metrics once, as in `revenue / count`. There is no `+`, `-`, or brackets.
- Write a description for each class, in the person's own words. Ask when you would have to guess what a term means.

Edit the file by hand, or add to it from the command line:

```sh
lattice add class Supplier
lattice add attr Supplier name:string:required
lattice add rel Product supplier:Supplier:one
```

The full language: https://github.com/0xPolybit/lattice/blob/main/docs/schema.md

## After every change

```sh
lattice check
lattice check-data
lattice test
```

`check` reads the ontology, `check-data` the records, and `test` the saved questions in `competency-questions.json`, if the project has them. Each finding says how to fix it. Do not loosen a rule or change an expected answer only to make a check pass: say what is wrong and ask.

To see whether others are affected, compare with the version in Git, then delete `old.yaml`:

```sh
git show HEAD:./ontology.yaml > old.yaml
lattice diff old.yaml .
```

Tell the person about every breaking change.

## Load records

```sh
lattice import customers.csv --as Customer --id-column id
lattice add record Customer cust-001 --attrs '{"name":"Ada King","email":"king@example.org"}'
lattice link Order ord-100 customer cust-001
lattice check-data
```

- Use `--map column=name` for a column with another name. A column named after a relation becomes links, so map `customer_id=customer`.
- For a SQLite database, give the `.db` file and add `--table customers`. It also takes a view.
- `--on-error skip` drops bad rows. Report the rows it rejects.
- To start from a database, run `lattice ingest` on the SQLite `.db` file, or on `env:NAME` for PostgreSQL, where `NAME` is the environment variable that holds its address, and then `lattice draft`; the person then runs `lattice review draft/`, which also writes `tables.yaml`.
- When the data stays in a database, write which table and columns hold each class in `tables.yaml`, beside `ontology.yaml`, and run `lattice check`: `tables: {Order: {table: sales.orders, id: order_id, columns: {customer: customer_id}, links: {items: {table: sales.order_items, from: order_id, to: product_id}}}}`. A column with the same name as its attribute is left out. `lattice show` prints them.
- Do not edit `data/*.jsonl` by hand: the files are a log, and its order matters.

## Leave these to the person

- `lattice mark-reviewed` says that a person agreed with a definition. Run it only when they tell you to, with their name.
- `lattice merge`, `lattice delete`, and `lattice forget` change or remove records. Show what you would run and ask first. `forget` cannot be undone.
- `lattice review` asks about each drafted proposal, so the person runs it.
- `lattice draft` with a hosted model sends their documents away. Never pass `--consent-hosted` unless they agreed to that run.
