# What is an ontology?

An ontology is a written definition of the things your business deals with, the facts each one has, and how they connect. It is the agreed meaning of words like "customer" and "paid order", in a form a computer can check.

## A shop, in four ideas

| Idea | Meaning | In the shop |
|---|---|---|
| Class | A kind of thing | `Customer`, `Order`, `Product` |
| Attribute | A fact about one thing | an order's `status` and `placed_at` |
| Relation | A link between things | an order's `customer` and `items` |
| Rule | What must be true | every order has exactly one customer |

Written for Lattice, part of it looks like this:

```yaml
name: shop
version: 0.1.0
enums:
  OrderStatus:
    values: [pending, paid, shipped, cancelled]
classes:
  Customer:
    description: A person or company that buys from the shop.
    attributes:
      name: {type: string, required: true}
  Order:
    description: A purchase made by one customer.
    attributes:
      status: {type: OrderStatus, required: true}
    relations:
      customer: {to: Customer, required: true}
```

A **record** is one actual thing: order `ord-101`, whose status is `shipped`.

## Why write it down

Without a written definition, each report, service, and assistant guesses what a word means. With one, `lattice check-data` rejects a record that breaks it, such as an order with no customer or a status of `sent`.

Rules cannot catch everything. If an update marks a shipped order as `pending`, the record is still valid, but "Which orders are waiting for payment?" now has a wrong answer. Save that question with its expected answer, and `lattice test` fails when a change alters it.

## What a project looks like

```text
shop/
├── ontology.yaml                the definitions: classes, attributes, relations
├── data/                        the records, one file per class
│   ├── customer.jsonl
│   └── order.jsonl
└── competency-questions.json    questions with their expected answers (optional)
```

## Next

Follow the [quickstart](quickstart.md), then read the [schema language](schema.md).
