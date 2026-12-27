# Export

`lattice export` turns your ontology into formats other tools read. It writes to standard output.

```sh
lattice export jsonschema > shop.schema.json
lattice export typescript > models.ts
```

| Format | Output | Useful for |
|---|---|---|
| `jsonschema` | JSON Schema 2020-12 | Validating JSON in applications |
| `python` | Dataclasses (Python 3.10+) | Typed Python code |
| `typescript` | TypeScript types | Typed web and Node code |
| `markdown` | A readable reference | Project documentation |
| `owl` | OWL in Turtle | Ontology tools such as Protégé |
| `shacl` | SHACL shapes in Turtle | Validating RDF graphs |
| `linkml` | LinkML YAML | LinkML tools |
| `ossie` | [Apache Ossie](#apache-ossie) YAML | Analytics and AI tools that query a database |

For example, the shop's `Order` in TypeScript:

```ts
/** A purchase made by one customer. */
export interface Order {
  placed_at: string;
  status: OrderStatus;
  /** The identifier of a Customer record. */
  customer: string;
  /** The identifier of a Product record. */
  items?: string[];
}
```

Exports describe the definitions, not the records. Imported definitions are included.

## What a format cannot say

No export keeps every rule. `lattice check-data` remains the complete check. Owners and reviews appear only in the `markdown` export, and [metrics](schema.md#metrics) only there and in `ossie`.

| Format | Not expressed |
|---|---|
| JSON Schema | `unique` |
| Python, TypeScript | `pattern`, `min`, `max`, `unit`, `unique`, `inverse` |
| OWL | `required`, `pattern`, `min`, `max`, `unit`, `inverse`, `examples`; `unique` is only a comment |
| SHACL | `unique`, `unit`, `inverse`, `synonyms`, `examples` |
| LinkML | `unique`, `unit`, `inverse`, `synonyms`, `examples` |
| Apache Ossie | `required`, `pattern`, `min`, `max`, `is_a`, `iri`, `examples`, and some [metrics](#apache-ossie) |

When a format would give a rule a different meaning, Lattice refuses with `LAT-E020` and writes nothing:

- OWL and SHACL need a `namespace` ending in `#` or `/`, such as `https://example.org/shop#`, and plain names.
- JSON Schema and SHACL refuse regular-expression features that they read differently, such as `\d`, `\b`, or `.` in JSON Schema. Write an explicit class like `[0-9]` instead.
- Python and TypeScript refuse names that are reserved words in that language.
- Apache Ossie refuses names that differ only in case, and two metrics with one name.

## Apache Ossie

[Apache Ossie](https://ossie.apache.org/) is a shared format for describing database tables and the numbers worked out from them. Tools such as NVIDIA Auto-Ontology, Snowflake, and dbt have converters for it.

```sh
lattice export ossie > shop.ossie.yaml
```

Name your tables and columns in [`tables.yaml`](tables.md), and the file uses them. A class that is not there gets a placeholder `source`, such as `shop.public.Customer`, for you to change. NVIDIA Auto-Ontology needs all three parts of a table's name: `database.schema.table`.

| In Lattice | In Ossie |
|---|---|
| Class | A dataset with an `id`, its attributes, and the ones it inherits. Its table should also hold the records of its subclasses. |
| Relation to one record | A column that holds the other record's `id` |
| Relation to many | A dataset of links, such as `Order_items`, with `from_id` and `to_id`. A `many` relation whose `inverse` is a relation to one needs none. |
| Metric | SQL, such as `COUNT(Orders.id) FILTER (WHERE Orders.status = 'shipped')` |

- `Order` is a word of SQL, so its dataset is `Orders`. A field such as `group` becomes `group_`. The `source` and `sql` keep your name.
- A metric is left out, with a comment at the end of the file, when SQL would give another number. That is one that goes through a relation, such as `sum:items.price`: SQL adds a product's price once, and Lattice once for each order. Filters on a `many` attribute or a date-time, and `<` or `>` on text, are left out too.
- When no record matches, a sum is empty in SQL and `0` in Lattice. Lattice rounds averages and ratios to 6 decimal places, and SQL may not.
- The file follows Ossie 0.3.0, which is still a draft and may change.

## OWL reasoners

Lattice does not run a reasoner. To check entailments, export and open the file in your own tool:

```sh
lattice export owl > ontology.ttl
```

OWL assumes that anything not stated is unknown, so a reasoner will not report a missing required value. Its results do not replace `lattice check`.

## SPARQL

A [`sparql` build](install.md#optional-features) can query the ontology's OWL form. It reads definitions only, never records. Put this in `query.rq`:

```sparql
PREFIX owl: <http://www.w3.org/2002/07/owl#>
SELECT ?class WHERE { ?class a owl:Class }
```

```sh
lattice sparql --query query.rq
```

Only `SELECT` and `ASK` are allowed, with no updates or network access. A query is limited to 64 KiB, 5 seconds, 1,000 rows, and 1 MiB of output. There is no memory limit, so run only queries you have read.

## Next

[Reuse the ontology in another project](sharing.md).
