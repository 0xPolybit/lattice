# Quickstart

In five minutes you will create a small shop, add records, query them, and catch a bad value. [Install Lattice](install.md) first. The commands use a Unix shell or PowerShell 7.3 or later.

## Step 1 of 5: Create a project

```sh
lattice init shop --template shop
cd shop
lattice check
```

```text
./ontology.yaml: 0 errors, 0 warnings, 0 hints
```

`ontology.yaml` defines three classes. Look at one:

```sh
lattice show Order
```

```text
Order
  A purchase made by one customer.
  attributes
    placed_at  datetime     required
    status     OrderStatus  required
  relations
    customer  -> Customer  exactly one
    items     -> Product   zero or more
```

## Step 2 of 5: Add records

```sh
lattice add record Customer cust-001 --attrs '{"name":"Ada Lovelace","email":"ada@example.org"}'
lattice add record Product book-001 --attrs '{"sku":"BOOK-001","price":19.95}'
lattice add record Order ord-100 --attrs '{"placed_at":"2026-01-15T10:00:00Z","status":"pending"}'
lattice check-data
```

```text
error: data/order.jsonl: line 1: record 'Order:ord-100' is missing required relation 'customer'
Record data has 1 error(s).
```

The ontology says every order has exactly one customer. Link the order to its customer and its product:

```sh
lattice link Order ord-100 customer cust-001
lattice link Order ord-100 items book-001
lattice check-data
```

```text
Record data is valid.
```

## Step 3 of 5: Ask questions

```sh
lattice query Order --where status=pending --follow customer
lattice show-record Customer cust-001
```

```text
Customer cust-001
  email: ada@example.org
  name: Ada Lovelace
  source: none
  last changed: 2026-12-22T10:58:52.2184873Z
Linked from:
  Order ord-100 (via customer)
```

## Step 4 of 5: Watch a bad value get refused

```sh
lattice add record Order ord-101 --attrs '{"status":"sent"}'
```

```text
lattice: record 'Order:ord-101' attribute 'status' is not a valid value of enum 'OrderStatus'
```

Nothing is written. A second customer with Ada's email is refused too, because `email` is `unique`.

## Step 5 of 5: Save a question

Create `competency-questions.json` in the project folder:

```json
{
  "questions": [
    {
      "question": "Which orders are still waiting for payment?",
      "query": {"class": "Order", "where": ["status=pending"]},
      "expected": [{"id": "ord-100"}]
    }
  ]
}
```

```sh
lattice test
```

```text
PASS Which orders are still waiting for payment?
```

If a later change makes a different order look pending, this fails, even though every record is still valid.

You now have a shop with a written definition, records checked against it, and a question that guards the answer.

## Next

- [Model your own domain](tutorial.md)
- [Test the answers](testing.md) and [run the checks on pull requests](ci.md)
- [Open the project in a browser](explorer.md) (from v0.2.0, or a source build)
