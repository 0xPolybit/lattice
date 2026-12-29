# Test the answers

Records can all be valid while an answer is wrong. **Competency questions** are the questions your business depends on, saved with their expected answers. `lattice test` runs them.

## Write the questions

Put `competency-questions.json` in the project folder. This one is for `examples/shop` in the repository:

```json
{
  "questions": [
    {
      "question": "Which orders are still waiting for payment?",
      "query": {"class": "Order", "where": ["status=pending"]},
      "expected": [{"id": "ord-100", "attrs": {"status": "pending"}}]
    },
    {
      "question": "Who placed the order waiting for payment?",
      "query": {"class": "Order", "where": ["status=pending"], "follow": ["customer"]},
      "expected": [
        {"id": "ord-100", "followed": {"customer": [{"id": "cust-ada"}]}}
      ]
    }
  ]
}
```

`query` takes a `class` and optional `where` and `follow` lists, the same as [`lattice query`](query.md).

A question can also ask for an amount, with `totals` and `group_by` as in [`lattice query`](query.md#totals):

```json
{
  "question": "What are the shipped orders worth?",
  "query": {"class": "Order", "where": ["status=shipped"], "totals": ["sum:items.price"]},
  "expected": [{"totals": {"sum:items.price": 4}}]
}
```

`having` keeps the groups whose total matches, as in `"having": ["count>2"]`, and `"count_groups": "customer.id"` [counts them](query.md#totals). `sort` and `limit` work [as they do there](query.md#sort-and-limit): `"sort": ["placed_at:desc"], "limit": 1` asks for the latest order. `"latest": "placed_at", "for_each": "customer.id"` asks for the [latest of each customer](query.md#the-latest-for-each), and `then_where` filters those.

To test an agreed definition, name a [metric](schema.md#metrics): `"totals": ["revenue"]`.

Each row holds `totals`, and `group` when you use `group_by`: `{"group": {"status": "shipped"}, "totals": {"count": 1}}`.

## How answers are compared

- Only the fields you write in `expected` are compared. Leave out timestamps and anything you do not care about.
- A list must have the same length and order as the result. Without `sort`, records are ordered by class, then id, and totals by group.
- Numbers are compared by value, so `20` matches `20.00`.
- An empty list, `[]`, asserts that nothing matches.

## Run them

```sh
lattice test
```

```text
PASS Which orders are still waiting for payment?
PASS Who placed the order waiting for payment?
```

A failure prints both sides, here shortened:

```text
FAIL Which orders are still waiting for payment?
Expected: [{"attrs":{"status":"pending"},"id":"ord-100"}]
Actual: [{... "id":"ord-100" ...},{... "id":"ord-101" ...}]
```

| Exit code | Meaning |
|---|---|
| 0 | Every question passed |
| 1 | A question failed or is invalid |
| 2 | A file could not be read |

Other forms:

```sh
lattice test path/to/questions.json
lattice test --question-numbers
lattice test --database shop.db
```

`--question-numbers` prints `FAIL question 2` with no question text or record values, which is safer in shared logs. `--database` asks a [SQLite or PostgreSQL database](tables.md#query-the-database) instead of your records.

## What makes a good question

- A report, a service, or a person relies on it.
- It would give a different answer if the data or a definition were wrong.
- Its expected answer is small enough to read.

`examples/shop` has five working questions.

## Next

[Check changes in CI](ci.md).
