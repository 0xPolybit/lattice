# Schema language

`ontology.yaml` describes your domain: classes, their attributes, and the relations between them.

## A complete example

```yaml
name: shop
version: 0.1.0
description: A small online shop.
namespace: https://example.org/shop#

enums:
  OrderStatus:
    values: [pending, paid, shipped, cancelled]

classes:
  Customer:
    description: A person or company that buys from the shop.
    synonyms: [client, buyer]
    attributes:
      name:  {type: string, required: true}
      email: {type: string, required: true, unique: true, pattern: "^[^@]+@[^@]+$"}

  Product:
    description: Something the shop sells.
    attributes:
      sku:   {type: string, required: true, unique: true}
      price: {type: decimal, required: true, unit: EUR, min: 0}

  Order:
    description: A purchase made by one customer.
    attributes:
      placed_at: {type: datetime, required: true}
      status:    {type: OrderStatus, required: true}
    relations:
      customer: {to: Customer, required: true}   # exactly one customer
      items:    {to: Product, many: true}        # zero or more products
```

## Top-level keys

| Key | Required | Meaning |
|---|---|---|
| `name` | yes | Lowercase letters, digits, and hyphens |
| `version` | yes | A semantic version, such as `0.1.0` |
| `description` | no | One or two sentences |
| `namespace` | for OWL and SHACL | A base address ending in `#` or `/` |
| `imports` | no | [Shared ontologies](sharing.md) |
| `enums` | no | Named lists of allowed values |
| `classes` | yes | At least one class |

## Classes

| Key | Meaning |
|---|---|
| `description` | Recommended; used by exports and drafting |
| `synonyms` | Other names for the class |
| `examples` | Example instances, as text |
| `is_a` | One parent class, local or imported |
| `abstract` | `true` for a base class that has no records of its own |
| `attributes` | Values such as text, numbers, and dates |
| `relations` | Links to other classes |
| `metrics` | [Totals with a name](#metrics), such as revenue |
| `iri` | A permanent identifier that survives renaming |
| `deprecated` | A note saying what to use instead |
| `owner`, `reviewed` | [Who answers for it, and who last agreed with it](#owners-and-reviews) |

## Attributes

```yaml
price: {type: decimal, required: true, min: 0, unit: EUR}
tags:  {type: string, many: true}
```

| Key | Meaning |
|---|---|
| `type` | Required: `string`, `integer`, `decimal`, `boolean`, `date`, `datetime`, or an enum's name |
| `required` | Every record must have a value |
| `unique` | No two records share a value, including subclasses. Not with `many`. |
| `many` | Holds a list |
| `pattern` | A regular expression the text must match |
| `min`, `max` | Limits for numbers |
| `unit` | A label such as `EUR`; documentation only, no conversion |
| `description`, `synonyms`, `examples`, `iri`, `deprecated` | As for classes |

Dates are written `2026-01-31`. Date-times need a time zone: `2026-01-31T09:00:00Z`.

## Relations

```yaml
customer: {to: Customer, required: true}
```

| Key | Meaning |
|---|---|
| `to` | Required: the target class. Records of its subclasses also qualify. |
| `many` | Allows several targets |
| `required` | Needs at least one target |
| `inverse` | A name for the reverse direction, such as `orders` |
| `description`, `iri`, `deprecated` | As for classes |

| `many` | `required` | Means |
|---|---|---|
| no | yes | exactly one |
| no | no | zero or one |
| yes | no | zero or more |
| yes | yes | one or more |

## Metrics

A metric gives one agreed definition to a number people keep asking for. Without it, one report may count cancelled orders as revenue and another may not.

```yaml
classes:
  Order:
    # attributes and relations as above
    metrics:
      revenue:
        total: sum:items.price
        where: [status=shipped]
        description: What shipped orders are worth.
        synonyms: [turnover]
```

Use its name wherever a total goes: [`lattice query`](query.md#totals), [saved questions](testing.md), the [libraries](libraries.md), and your [assistant](mcp.md).

```sh
lattice query Order --total revenue --group-by placed_at:month
```

| Key | Meaning |
|---|---|
| `total` | Required: any total that [queries](query.md#totals) take, such as `count`, `sum:items.price`, `distinct:customer.id`, or a [calculation](#calculated-metrics) |
| `where` | Only the records that match all of these [filters](query.md#filters) count. Quote one with a list, as in `['status=[paid, shipped]']` |
| `description`, `synonyms`, `deprecated`, `owner`, `reviewed` | As for classes |

`lattice check` refuses a metric that cannot be worked out, such as one that adds up text.

### Calculated metrics

A metric can multiply two fields of a record, or divide one total by another:

```yaml
classes:
  Order:
    relations:
      lines: {to: OrderLine, many: true}
    metrics:
      revenue:
        total: sum:lines.quantity * lines.unit_price
        description: What customers paid.
      average_order_value:
        total: revenue / count
  OrderLine:
    attributes:
      quantity:   {type: integer, required: true}
      unit_price: {type: decimal, required: true, unit: EUR}   # the price on that day
```

Each side of a `/` is a total or the name of a metric of the class, which keeps its own `where`. A `where` on the ratio applies to both sides. A ratio cannot use another ratio.

When `revenue` changes, `average_order_value` changes with it, but `lattice diff` and [reviews](#owners-and-reviews) only report `revenue`.

## Enums

```yaml
enums:
  Priority:
    description: How soon it is needed.
    values: [low, high]
```

To give a value an identifier or a deprecation note, write it as `- name: low` with `iri` or `deprecated` under it.

## Owners and reviews

Classes, metrics, and enums can say who answers for them, and when a person last agreed with them:

```yaml
Order:
  description: A purchase made by one customer.
  owner: sales
```

After reading a definition, mark it:

```sh
lattice mark-reviewed Order Order.revenue OrderStatus --by "Ada"
```

This writes `reviewed` under each one, with your name, the date, and a short code for what the definition says. When someone changes the definition later, `lattice check` warns:

```text
warning[LAT-W004]: 'Order.revenue' has changed since Ada reviewed it on 2026-12-24
```

Read the change and run `mark-reviewed` again. `lattice show`, `lattice find`, the [Explorer](explorer.md), and assistants show the same.

- Any change counts, including to a description or a name. Comments, layout, and the owner do not.
- A class covers its own attributes and relations. Its metrics, its parent, and the enums it uses are reviewed separately.
- `reviewed` is a note between people who share the file, not a signature: anyone who can edit the file can write it. To see who really changed a line, use Git.

## Inheritance

```yaml
classes:
  Party:
    abstract: true
    attributes:
      name: {type: string, required: true}
  Company:
    is_a: Party
    attributes:
      tax_id: {type: string, unique: true}
```

`Company` has `name` and `tax_id`. A child that declares a member with the same name replaces the inherited one. Metrics are inherited too.

## Names

- Classes and enums: `CamelCase`
- Attributes, relations, metrics, and enum values: `snake_case`
- `id`, `op`, `at`, `source`, and `class` cannot name attributes or relations

## Find a term

`lattice find` goes from everyday words to the names your ontology uses:

```sh
lattice find client
```

```text
class Customer, also client, buyer — A person or company that buys from the shop.
```

It looks at names, synonyms, allowed values, and descriptions, and forgives plurals and small typos. It knows only the words you wrote down, so add a synonym when a search finds nothing. Assistants search the same way.

## What the language cannot express

| You want | Do this instead |
|---|---|
| A relation with its own facts (a start date) | Make it a class with two relations |
| Two parents | Use one parent and a relation |
| Conditional rules ("if paid, needs a date") | Check them in your own code |
| Unit conversion, or OWL reasoning | Use another tool on the [export](export.md) |

A file is limited to 1 MiB and 64 levels of nesting. YAML anchors, aliases, tags, and multiple documents are not allowed.

## Errors and warnings

`lattice check` says where the problem is and, where it can, how to fix it:

```text
error[LAT-E002]: relation 'customer' on class 'Order' points to 'Custmer', which is not a class
  --> ./ontology.yaml:30:22
   |
30 |       customer: {to: Custmer, required: true}
   |                      ^^^^^^^
help: did you mean 'Customer'?
```

Errors fail the check. Warnings and hints do not. `lattice fmt` rewrites the file in a standard layout.

| Code | Problem |
|---|---|
| LAT-E001, E002 | Unknown type, or unknown class in `to` or `is_a` |
| LAT-E003, E014 | A duplicate name or key |
| LAT-E004 | Inheritance cycle |
| LAT-E005 | Enum with no values or duplicates |
| LAT-E006, E007 | Invalid `pattern`, or `min` above `max` |
| LAT-E008 | `unique` with `many` |
| LAT-E009 | An import that cannot be used, or a missing or out-of-date lock |
| LAT-E010 to E013 | Not valid YAML or UTF-8, too large, a disallowed YAML feature, or nested too deeply |
| LAT-E015 to E017 | A missing key, a wrong kind of value, or an unknown key |
| LAT-E018, E019 | Invalid `name` or `version`, or a reserved name |
| LAT-E020 | An export format cannot express the design |
| LAT-E021, E022 | An invalid IRI or deprecation note, or a bad mapping |
| LAT-E023 | A metric that cannot be worked out, or has a name queries already use |
| LAT-E024 | An entry in [`tables.yaml`](tables.md) that does not fit the ontology |
| LAT-W001, W002 | Naming convention, or a class with no description |
| LAT-W003 | `unit` on a non-number |
| LAT-W004 | A definition changed after its [review](#owners-and-reviews) |
| LAT-H001 | A class or enum nothing uses |
