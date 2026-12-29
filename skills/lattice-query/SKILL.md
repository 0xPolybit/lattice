---
name: lattice-query
description: Use before answering any question about the business data in a folder with an ontology.yaml, such as "how much did we sell", "which orders are open", "how many customers do we have", or "what counts as revenue". Finds what the words mean in this project and works out the answer with the lattice command, in place of reading the data files. Also saves an answer as a test.
---

# Answer questions with Lattice

Lattice keeps the meaning of business data in `ontology.yaml` and the records in `data/`. Answer from those definitions and not from what a word usually means. Run `lattice` in the folder that holds `ontology.yaml`. The examples use a shop with customers, products, and orders.

If you have Lattice's MCP tools, use them. They take the same filters and totals: `find_terms`, `show_schema`, `query_records`, `run_questions`.

If `lattice` is missing, point the person to https://github.com/0xPolybit/lattice/blob/main/docs/install.md. If it does not know a command below, it is an older version: `lattice --help` lists what it has.

## 1. Find the term

```sh
lattice find client
lattice show Order
```

`find` looks at names, synonyms, allowed values, and descriptions. Try another word when nothing fits. If the project does not define the term, say so and ask what it means. Do not invent a definition.

## 2. Ask

```sh
lattice query Order --where status=pending --follow customer --format json
lattice query Order --where 'customer.name~Ada'
lattice query Order --where 'placed_at>=2026-12-01T00:00:00Z' --total count --group-by status
lattice query Order --total sum:items.price --group-by placed_at:month
lattice query Order --total sum:items.price --group-by customer.name --sort sum:items.price:desc --limit 10
lattice query Order --where 'status!=[shipped, cancelled]' --sort placed_at:desc --limit 5
lattice query Order --latest placed_at --for-each customer.id --then-where status=pending
lattice show-record Customer cust-ada
```

- Filters are `=`, `!=`, `~` (contains), `>`, `>=`, `<`, and `<=`. `'status=[pending, paid]'` takes any of a list. `'email is missing'` and `'email is present'` ask for no value or any, and also take a relation, as in `'customer is missing'`. Put filters in single quotes.
- `!=` also gives the records that have no value. Add `'status is present'` when the person does not want those.
- Repeat `--where` to require all of them. There is no "or" between two fields, so ask twice.
- For "top", "latest", or "largest", use `--sort` with `:desc` and `--limit`. Do not sort records yourself.
- For the latest record **of each** customer, use `--latest placed_at --for-each customer.id`. `--where` chooses the records it picks from, and `--then-where` filters the picked ones: "customers whose latest order is pending" needs `--then-where status=pending`. Totals then count the picked records only.
- `--follow` adds the linked records. A path such as `customer.name` or `items.price` reads them.
- Totals are `count`, `sum`, `average`, `min`, `max`, `distinct`, or the name of a metric. `'sum:quantity * unit_price'` multiplies two fields of the same record, and `'revenue / count'` divides two totals.
- To keep only the groups whose total passes a limit, such as customers with at least three orders, add `--having 'count>=3'`. It filters any `--total` or `--group-by` of the command. `--where` filters the records first.
- For how many groups are left, add `--count-groups customer.id`, naming the `--group-by` field to count. Do not count rows yourself. With `--group-by status --group-by customer.id` it counts the customers for each status.
- `count` counts the records of the class you query. For "how many customers ordered", use `--total distinct:customer.id` on `Order`: a customer with three orders counts once.
- **If a metric fits the question, use its name**, as in `--total revenue`, and do not write its sum yourself. It is the definition people agreed on.
- Let Lattice add up. Do not total records yourself or read `data/*.jsonl`: it is a log that also holds old values and deleted records.
- `--as-of 2026-12-31T00:00:00Z` answers as the records stood then.
- When the project has a `tables.yaml` and the person names a SQLite file, add `--database shop.db` to `query` or `test`. For PostgreSQL, add `--database env:NAME`, where `NAME` is the environment variable that holds the address; never write the address itself in a command or a file. It reads that database instead of `data/` and prints the SQL and any `note:` to standard error. Tell the person what a note leaves out.

More: https://github.com/0xPolybit/lattice/blob/main/docs/query.md

## 3. Answer

- Give the number or the records with their ids, and say which definition you used: "Revenue counts shipped orders only."
- Totals have no unit. `lattice show Product` gives it, such as EUR for `price`.
- An empty result means that no record matches. It does not show that a thing never happened.
- When `show` or `find` says that a definition changed since its review, say that too.
- Reading is enough to answer. Do not change `ontology.yaml` or `data/`.

## Save an answer that must not change

When the person wants an answer checked from now on, add it to the `questions` list in `competency-questions.json`:

```json
{
  "questions": [
    {
      "question": "Which orders are waiting for payment?",
      "query": {"class": "Order", "where": ["status=pending"]},
      "expected": [{"id": "ord-100"}]
    },
    {
      "question": "What are the shipped orders worth?",
      "query": {"class": "Order", "where": ["status=shipped"], "totals": ["sum:items.price"]},
      "expected": [{"totals": {"sum:items.price": 4}}]
    }
  ]
}
```

```sh
lattice test
```

Write the answer that the person confirms is right. Do not copy whatever the query returns today. Only the fields in `expected` are compared.
