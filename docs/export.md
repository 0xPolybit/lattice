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

No export keeps every rule. `lattice check-data` remains the complete check. [Metrics](schema.md#metrics), owners, and reviews appear only in the `markdown` export.

| Format | Not expressed |
|---|---|
| JSON Schema | `unique` |
| Python, TypeScript | `pattern`, `min`, `max`, `unit`, `unique`, `inverse` |
| OWL | `required`, `pattern`, `min`, `max`, `unit`, `inverse`, `examples`; `unique` is only a comment |
| SHACL | `unique`, `unit`, `inverse`, `synonyms`, `examples` |
| LinkML | `unique`, `unit`, `inverse`, `synonyms`, `examples` |

When a format would give a rule a different meaning, Lattice refuses with `LAT-E020` and writes nothing:

- OWL and SHACL need a `namespace` ending in `#` or `/`, such as `https://example.org/shop#`, and plain names.
- JSON Schema and SHACL refuse regular-expression features that they read differently, such as `\d`, `\b`, or `.` in JSON Schema. Write an explicit class like `[0-9]` instead.
- Python and TypeScript refuse names that are reserved words in that language.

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
