# Export format reference

Use `lattice export FORMAT` to write a schema to standard output. For example,
save JSON Schema with:

```sh
lattice export jsonschema > shop.schema.json
```

Lattice checks the schema before exporting. When a target format cannot express
a rule, the export reports the limitation and refuses to write an incomplete
result. JSON Schema, OWL, and SHACL refusals use `LAT-E020`.

A project with local, pinned Git, or installed package imports is exported as the
resolved design, so imported classes and enums appear alongside its own and the
committed `ontology.lock.json` must be current. OWL and SHACL name every term with
its explicit IRI when present, falling back to the exporting design's namespace for
terms without one ([19](19-phase02-implementation.md), [21](21-packages.md)).

| Format | Output | Useful for |
|---|---|---|
| `jsonschema` | JSON Schema draft 2020-12 | Validating JSON in applications |
| `owl` | OWL in Turtle | Ontology tools such as Protégé |
| `shacl` | SHACL shapes in Turtle | Checking RDF graphs |
| `python` | Python dataclasses | Python type hints |
| `typescript` | TypeScript types | Type checking in Node and web projects |
| `markdown` | A readable schema reference | People and project docs |
| `linkml` | LinkML YAML schema | LinkML validators and generators |

## JSON Schema

Each class and enum becomes an entry in `$defs`. A child class refers to its
parent with `allOf`. Relations hold the target record's identifier, or a list
of identifiers when the relation allows many.

JSON Schema cannot express Lattice's `unique` rule. Lattice still checks that
rule when validating records. Patterns are exported only when every part has
the same meaning in both regular-expression languages. Supported syntax is
literal characters, escaped syntax characters, `\n`, `\t`, `\xHH`, and
`\uHHHH`, anchors, `(?:...)` groups, quantifiers after a character, escape,
class, or group (including lazy quantifiers), and classes of plain characters
and ranges. Unsupported syntax includes `\d`, `\b`, `\u{...}`, the dot, a
class inside a class, set operations (`&&`, `--`, `~~`), and quantifiers after
`^`, `$`, or another quantifier. A character beyond U+FFFF in a pattern also
stops the export. Class and enum names may contain only letters, digits, `_`,
and `-`, and a class and enum cannot share a name.

## OWL

The output is Turtle. Each class is an `owl:Class`; each enum is a class whose
values are listed with `owl:oneOf`. Attributes and relations become properties
named `Class.member`, so two classes can both have a property named `name`.
Single-valued properties are marked functional. An enum attribute is an object
property; other scalar attributes are datatype properties.

OWL cannot state `required`, `pattern`, `min`, `max`, `unit`, `inverse`, or
`examples`. An abstract class and a unique attribute are noted in comments,
since OWL cannot state those rules. The namespace must be an IRI with a scheme,
must end in `#` or `/`, and must contain no other `#`, such as
`https://example.org/shop#`. Class, enum, attribute, and relation names may
contain only letters, digits, `_`, and `-`. Characters in enum values outside
letters, digits, `-`, `.`, `_`, and `~` are percent-encoded.

## SHACL

Each class becomes a node shape that targets the class. The shape includes its
own members and inherited members. Scalar attributes use `sh:datatype`, enum
attributes use `sh:in`, and relations use `sh:class`. Required members set
`sh:minCount 1`; single-valued members set `sh:maxCount 1`. Numeric `min` and
`max` constraints become inclusive bounds. Descriptions and notes for abstract
classes and unique attributes are included as descriptions.

SHACL Core cannot state `unique`. `synonyms`, `unit`, `inverse`, and `examples`
are also omitted. Patterns are exported only when their meaning matches the
pattern syntax SHACL uses (XPath 2.0). Patterns containing `\x41`, `\f`,
`\s`, `\w`, or `(?:` are refused; so is an unescaped `^` inside a class or a
`-` that is neither first, last, nor a range. The same namespace and naming
rules as OWL apply. A shape called `CustomerShape` conflicts with a class
called `CustomerShape` and is refused.

## Python dataclasses

Enums become `str` and `Enum` subclasses. Classes become keyword-only
dataclasses; child classes subclass their parents. Scalar fields use `str`,
`int`, `Decimal`, `bool`, `date`, or `datetime`. Relations use string IDs.
Optional fields default to `None`; many-valued fields are lists. The output
requires Python 3.10 or later.

Dataclasses cannot enforce `pattern`, `min`, `max`, `unit`, `unique`, `inverse`,
`synonyms`, or `examples`. Descriptions and notes for abstract classes and
unique attributes appear as comments, but the generated code does not enforce
those rules. Class, enum, and field names must be valid Python identifiers and
cannot be keywords, names used by the generated module, or names with two
leading underscores. The generated module needs Python 3.10 or later.

## TypeScript

Enums become unions of string literals. Classes become interfaces, and child
interfaces extend their parents. Scalar attributes use `string`, `number`, or
`boolean`; dates and datetimes are strings, and decimals are numbers. Relations
use string IDs. Optional fields use `?`, and many-valued fields are arrays.

TypeScript types cannot enforce `pattern`, `min`, `max`, `unit`, `unique`,
`inverse`, `synonyms`, or `examples`. Descriptions and notes for abstract
classes and unique attributes appear as comments, but the generated types do
not enforce those rules, and a `*/` in a description is escaped. Class and
enum names must be identifiers, cannot be reserved words or predeclared types
such as `string`, and cannot use the type operators `keyof`, `readonly`,
`unique`, `infer`, or `as`. A class and enum cannot share a name. Property
names that are not identifiers are quoted.

## Markdown

Markdown lists each enum and class, its description, attributes, relations,
and their constraints. It includes the schema name and
description, and any version, namespace, or imports present in the input. Each
class lists its own members; inheritance is shown by naming its parent. Names
and patterns use code spans; descriptions and table values are escaped so
punctuation is displayed as text. This export states every field in a valid
schema and does not refuse schemas that check successfully.

## LinkML

`linkml` writes a one-way projection of the checked schema. It maps class,
attribute, enum, and value IRIs to LinkML URI fields; maps exact, close, broad,
and narrow correspondences to LinkML mapping fields; and projects descriptions,
inheritance, supported ranges, cardinality, patterns, and numeric bounds.
Imported terms are flattened into the output.

Some Lattice information is not represented. Deprecation notes become a
boolean, mapping evidence remains in the adjacent `mappings.yaml`, and
`unique`, `unit`, `inverse`, `synonyms`, and `examples` are omitted. On
2026-12-14, LinkML 1.12.1's `linkml-lint` loaded the shop export with no errors;
its remaining recommendation warnings are not conformance failures
([19](19-phase02-implementation.md)). The external-reasoner workflow and what the
OWL projection does not carry are in [22](22-external-reasoner.md).
