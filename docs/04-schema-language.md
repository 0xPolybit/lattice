# 04 · Schema language

> **Status:** draft v1 (2026-11-28) · blueprint only · this is the part most users will read

The schema language lets you describe a domain in a YAML file. You need no knowledge of RDF or OWL. Lattice is **schema-first**: its own record checks use closed-world application rules, while the OWL export represents only the supported logical subset under OWL's open-world semantics. SHACL and Lattice constraints validate data; they do not ask an OWL reasoner to infer new facts. Every export is a documented projection, not a lossless round trip. The design goals are:

- readable in two minutes;
- covers most domain models without workarounds;
- mistakes produce messages that say what to fix;
- every feature maps onto a standard format on export.

## A complete example

This is a small shop, the example used throughout the blueprint.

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
      items:    {to: Product, many: true}         # zero or more products
```

## Top-level keys

| Key | Required | Meaning |
|---|---|---|
| `name` | yes | Lowercase letters, digits, and hyphens. Used as the package name. |
| `version` | yes | A semantic version, such as `0.1.0` ([06](06-packages-and-networks.md)). |
| `description` | no | One or two sentences. |
| `namespace` | for exports | The base address for names in OWL and JSON-LD. It is an IRI (RFC 3987) with a scheme that ends in `#` or `/` and has no other `#`, such as `https://example.org/shop#`, so that a name can be joined to it. |
| `imports` | no | Shared ontology sources: a relative local path such as `- path: ../shared/ontology.yaml`, a pinned Git file with `git`, `rev`, and `path`, or an installed package with `package`, `ecosystem` (`pypi` or `npm`), and `version`. `lattice lock` records the full graph in `ontology.lock.json` format 3 when packages are present; `lattice pkg add`, `pkg check`, and `pkg update` manage package imports and their lock entries ([06](06-packages-and-networks.md), [19](19-phase02-implementation.md)). |
| `enums` | no | Named lists of allowed values. |
| `classes` | yes | At least one class. |

An optional `mappings.yaml` beside `ontology.yaml` records correspondences between terms. It is separate from the schema file; see [Phase 02 mappings](19-phase02-implementation.md).

### Imports

`imports` accepts three list-entry forms:

```yaml
imports:
  - path: ../shared/ontology.yaml
  - git: https://example.org/team/shared.git
    rev: 0123456789abcdef0123456789abcdef01234567
    path: ontologies/customer.yaml
  - package: acme-hr-ontology
    ecosystem: pypi
    version: "^2.1.0"
```

Local paths are relative to the file that names them and may themselves import other local or pinned
files. A cycle is refused and named. A Git entry must name a full lowercase 40-character commit SHA;
a branch, a tag, a short SHA, or an uppercase SHA is refused. The URL must use `https`, `http`, `ssh`,
`git`, or `file` and must not carry an embedded user name or password; transport helpers such as
`ext::` are refused. `lattice lock` caches the repository under the project's `.lattice` folder and
checks out the exact commit. Other commands read that cache and never clone or fetch; when the cache is
missing they refuse and ask for `lattice lock`.

A package entry names an installed PyPI or npm package discovered offline through metadata (no package
manager, registry, network, or package code) with a plain package name, ecosystem, and either an exact
`X.Y.Z` version constraint or a caret range such as `^2.1.0`. Prereleases, wildcards, unions, tags, and
Git versions are refused. Packages may import only other packages, never local or pinned Git files.
Imported classes and enums use their plain names, with no package prefix; class and enum namespaces
stay separate, and a duplicate class or enum name across sources is an error naming both sources
([06](06-packages-and-networks.md)).

`lattice lock` writes `ontology.lock.json` in format 3 when packages are present (and format 2 for
local/Git-only projects) with every file in the graph and its BLAKE3 hash plus each package's name,
ecosystem, version, and digest; `lattice check` and `lattice pkg check` refuse a changed, missing,
added, stale, or malformed entry. The lock and import contract is in [19](19-phase02-implementation.md)
and [06](06-packages-and-networks.md).

## Classes

| Key | Meaning |
|---|---|
| `description` | Recommended. Used in exports and in drafting. |
| `synonyms` | Other names for the class. Used when matching drafts and documents. |
| `examples` | Example instances, in plain text. |
| `is_a` | The parent class. One parent only in version 1. May name a class from an import by its plain name, such as `Employee`. A package-qualified name such as `acme-hr-ontology:Employee` is not supported. |
| `abstract` | `true` means no records of this class can be created directly. Used for base classes. |
| `iri` | Optional absolute IRI that gives the class a stable identity across renames. |
| `deprecated` | Optional non-empty note describing the deprecation and, when applicable, its replacement. |
| `attributes` | Scalar values, such as text, numbers, and dates. |
| `relations` | Links to other classes. |

## Attributes

| Key | Meaning |
|---|---|
| `type` | Required. One of `string`, `integer`, `decimal`, `boolean`, `date`, `datetime`, or the name of an enum, local or imported. |
| `required` | `true` means every record must have a value. Default `false`. |
| `unique` | `true` means no two records in the declaring class or descendants that inherit this declaration may share a value. Not allowed with `many`; see [05 · Data and storage](05-data-and-storage.md#what-is-checked-and-when). |
| `many` | `true` means the attribute holds a list of values. Default `false`. |
| `pattern` | A regular expression that string values must match. |
| `min`, `max` | Limits for numbers. |
| `unit` | A label such as `EUR` or `kg`. It is documentation in version 1. Lattice does not convert units. |
| `description`, `synonyms`, `examples` | As for classes. |
| `iri`, `deprecated` | As for classes. |

## Relations

| Key | Meaning |
|---|---|
| `to` | Required. The target class, local or imported by plain name. |
| `many` | `false` means at most one target. `true` means any number. |
| `required` | `true` means at least one target. |
| `inverse` | An optional name for the reverse link, such as `orders` on `Customer`. |
| `description` | As for classes. |
| `iri`, `deprecated` | As for classes. |

Relation meanings in plain words:

| `many` | `required` | Meaning |
|---|---|---|
| false | true | exactly one |
| false | false | zero or one |
| true | false | zero or more |
| true | true | one or more |

If a child declares an attribute with the same name as an inherited attribute, or a relation with the same name as an inherited relation, the child's declaration shadows that inherited member for the child. The child declaration supplies the effective type and constraints; the parent's declaration still applies to the parent and to descendants that do not redeclare it. Attribute and relation names are resolved separately.

## Enums

An enum has `values`, a list of unique names, and an optional `description`, `iri`, and `deprecated` note. An attribute uses an enum by naming it in `type`. A plain value such as `active` needs no mapping; write `- name: active` with optional `iri` and `deprecated` fields when the value needs identity metadata.

## Names

- Class and enum names use `CamelCase`, such as `CustomerOrder`.
- Attribute, relation, and enum-value names use `snake_case`, such as `placed_at`.
- Attribute and relation names must be unique within a class.
- `id`, `op`, `at`, `source`, and `class` are reserved. They are used by the record format ([05](05-data-and-storage.md)).

Names that break these conventions produce warnings. They do not stop a check. The exception is a reserved name used for an attribute or relation (LAT-E019), because the record format would break.

## Checks and messages

Errors stop a check. Warnings and hints do not. Every error has a code, and every message gives the location and, where possible, a fix. Here is an example:

```text
error[LAT-E002]: relation 'customer' on class 'Order' points to 'Custmer', which is not a class
  --> ontology.yaml:24:14
   |
24 |     customer: {to: Custmer, required: true}
   |                    ^^^^^^^
help: did you mean 'Customer'?
```

Other checks in version 1:

| Code | Check | Level |
|---|---|---|
| LAT-E001 | Unknown type | error |
| LAT-E002 | Unknown class in `to` or `is_a` | error |
| LAT-E003 | Duplicate name in a class | error |
| LAT-E004 | Inheritance cycle | error |
| LAT-E005 | Enum with no values, or duplicate values | error |
| LAT-E006 | `pattern` is not a valid regular expression | error |
| LAT-E007 | `min` is greater than `max` | error |
| LAT-E008 | `unique` combined with `many` | error |
| LAT-E009 | An import or package reference that cannot be used: the legacy package map form, a path that is not relative or is repeated, a Git revision that is not a full commit SHA, an unsupported ecosystem or package version constraint, missing/wrong package metadata or version, a conflicting package graph, a missing/stale/malformed `ontology.lock.json`, an imported ontology or package with errors, or a package-qualified class name | error |
| LAT-W001 | Name does not follow the convention | warning |
| LAT-W002 | Class has no description | warning |
| LAT-W003 | `unit` used on a non-numeric type | warning |
| LAT-H001 | Enum or class never used | hint |

What "never used" means in version 1. An enum is unused when no attribute uses it as its type. A class is unused when, in a file with at least two classes, no relation points to it, it has no parent, it is nobody's parent, and it has no relations of its own. Hints are shown only when the file has no errors, because an error, such as a misspelled class, can make a class look unused.

### Codes for the reader and the shape checks

The reader and the shape checks add codes that the table above does not list. Each one carries a hint.

| Code | Check | Level |
|---|---|---|
| LAT-E010 | The file is not valid YAML, is not UTF-8, or contains a NUL byte | error |
| LAT-E011 | The file is larger than 1 MiB | error |
| LAT-E012 | A YAML feature the schema does not allow: an anchor (`&`), an alias (`*`), a tag (such as `!!str`), a second document, or a key that is a list or a mapping | error |
| LAT-E013 | Nesting is deeper than 64 levels, for block and flow nesting alike | error |
| LAT-E014 | A key appears twice in one mapping | error |
| LAT-E015 | A required key is missing or has no value | error |
| LAT-E016 | A value has the wrong kind, such as a list where text is expected, or `"true"` in quotes where a boolean is expected | error |
| LAT-E017 | An unknown key. The closest known key is suggested | error |
| LAT-E018 | The top-level `name` or `version` is not valid | error |
| LAT-E019 | A reserved name (`id`, `op`, `at`, `source`, `class`) is used for an attribute or relation | error |
| LAT-E020 | A design cannot be written in an export format: a pattern uses a construct that the format reads differently (such as `\d`, `\b`, `\u{...}`, a dot, flags, named groups, a class inside a class, a set operation, or a quantifier that follows another quantifier, `^`, `$`, or nothing, in JSON Schema and SHACL; SHACL also refuses `\x41`, `\f`, `\s`, `\w`, and `(?:`, which XPath 2.0 reads differently or not at all), a name is not allowed by the format's rules, or a namespace is missing, or is not an IRI that ends in `#` or `/` with no other `#`, for OWL and SHACL | error |
| LAT-E021 | An identity IRI is not absolute, or a deprecation note is empty | error |
| LAT-E022 | A mapping names an unknown term, uses an unsupported match type, or has empty evidence | error |

Four rules apply in version 1. `imports` accepts relative local paths, pinned Git files, and list-form package imports with `pypi` or `npm` and an exact or caret constraint; the legacy package map form, a path that is not relative, a repeated source, a Git revision that is not a full lowercase 40-character commit SHA, a Git path outside the repository, an unsupported ecosystem or constraint, and a package-qualified class name such as `schema-core:Party` each produce LAT-E009. Packages are resolved offline from installed metadata and checked against `ontology.lock.json` (format 3 when packages are present); missing, changed, stale, or malformed entries are errors ([06](06-packages-and-networks.md)). A `pattern` must be a valid regular expression in Rust's syntax (LAT-E006). A parent or relation target may name a class from an import, and an attribute type may name an enum from one, by plain name; imported class and enum names must not collide with any other source ([19](19-phase02-implementation.md)). The exports may need a simpler pattern, and that check comes with the exporters.

## How each concept maps to other formats

| Concept | OWL (Turtle) | SHACL | JSON Schema | Python | TypeScript | LinkML |
|---|---|---|---|---|---|---|
| Class | `owl:Class` | a node shape | an object schema | a dataclass | an interface | class definition |
| `is_a` | `rdfs:subClassOf` | flattened into the child's shape | `allOf` with a reference | subclass | `extends` | `is_a` |
| Scalar attribute | datatype property with an XSD range | `sh:datatype`, cardinality and supported constraints | typed property | typed field | typed field | slot with range and supported constraints |
| `unique` | recorded as an annotation | not in SHACL Core. Checked by Lattice | not expressible | not expressible | not expressible | omitted |
| Relation | object property | `sh:class`, with cardinality | an identifier, or a list of identifiers | a string identifier | a string identifier | slot with class range |
| Enum | class with `owl:oneOf` | `sh:in` | `enum` | `Enum` subclass | union of literal types | permissible values |
| `description` | `rdfs:comment` | `sh:description` | `description` | docstring | a doc comment | `description` |
| `iri` | term IRI | target or property IRI | `x-lattice-iri` metadata | comment | comment | class/slot/enum URI |
| `deprecated` | annotation | shape description | `deprecated` metadata | comment | comment | boolean |
| `mappings.yaml` | SKOS mapping predicate | none | `x-lattice-mappings` metadata | omitted | omitted | mapping fields |
| `synonyms` | `skos:altLabel` | none | none | none | none | omitted |

In OWL, each attribute and relation is a property named `Class.name`, so two classes can each have a `name` without sharing one property. An enum value is an individual named `Enum.value`, and any character in the value is percent-encoded. The ontology is named by its namespace exactly as written, so that two namespaces never name one ontology. `unique` is written as a note in the property's comment, because OWL cannot state it. `required`, `pattern`, `min`, `max`, `unit`, `inverse`, and `examples` are not written in OWL, and SHACL and the checks carry them.

In SHACL, each class is a node shape named `ClassShape`, which targets the class with `sh:targetClass`. Each property shape names the same property as the OWL export, and an inherited attribute or relation is repeated in the child's shape. `pattern` is read as XPath 2.0 reads it, because SHACL's `sh:pattern` takes the pattern arguments of SPARQL's REGEX, which are defined by XPath 2.0. XPath 2.0 differs from ECMA-262: it has no `\x` or `\u` escapes and no `(?:` groups, and its `\s` and `\w` are different classes, so SHACL refuses those. It allows `\$`, `\^`, `\d`, `\D`, reluctant quantifiers, and `.`, which read the same way in Rust. Inside a class, an unescaped `^` is refused unless it starts the class, and a `-` is refused unless it is first, last, or a range between two characters; `\^` and `\-` are the literal forms. The exit tests in [13](13-roadmap-and-decisions.md) check the shapes with pySHACL.

In Python, each class is a `@dataclass(kw_only=True)`, and a child class subclasses its parent, which is written first. Each enum is a `str` and `Enum` subclass whose members are its values, so each value must be a Python name that does not start with an underscore and is not `name`, `value`, or `mro`, which `Enum` uses. A name may not start with two underscores, because a dataclass generates dunder methods and mangles such names inside a class body. A field that is not required is optional, and a field that holds many values is a list. A decimal is a `Decimal`, and a relation is a string identifier. Dataclasses cannot state `pattern`, `min`, `max`, `unit`, `unique`, `inverse`, `synonyms`, or `examples`, so they are not written; the abstract note and the unique note appear in a docstring and a comment.

In TypeScript, each enum is a union of its values as string literals, and each class is an interface that a child class extends. A field that is not required is optional, and a field that holds many values is an array. Dates are strings, as they are in JSON, and a decimal is a `number`. A property name that is not an identifier is quoted. A class or an enum cannot be named as a reserved word, a predeclared type such as `string`, or one of `keyof`, `readonly`, `unique`, `infer`, and `as`, which TypeScript reads as operators in a type. Types cannot state `pattern`, `min`, `max`, `unit`, `unique`, `inverse`, `synonyms`, or `examples`, so they are not written.

The LinkML output is one-way. It uses LinkML's URI and mapping fields, maps supported cardinality and value constraints, and flattens imported and package terms into the resolved schema. Lattice deprecation text becomes a boolean; mapping evidence remains in `mappings.yaml`; unsupported Lattice annotations are omitted. On 2026-12-14, LinkML 1.12.1's `linkml-lint` loaded the shop export with no errors; its remaining recommendation warnings are not conformance failures ([19](19-phase02-implementation.md)).

In Markdown, each enum and each class is a heading, and its description is the paragraph under it. A class lists what it extends, its abstract note, its synonyms, and its examples. Each attribute is a row of a table with its type, its requirement, its count, its constraints (`pattern`, `min`, `max`, `unit`, `unique`, `synonyms`, and `examples`), and its description. Each relation is a row of a second table with its target, its requirement, its count, its inverse, and its description. Markdown is for people to read, so it states every key of a design that checks. A name or a pattern is a code span, and a pipe inside a code span is escaped, so that it does not end the table cell. Other text is escaped, so that a Markdown reader shows it as written.

Two consequences matter for users. The SHACL export does not check uniqueness, because SHACL Core cannot express it, so Lattice checks uniqueness itself. Relations are exported as identifiers in JSON Schema and in code, so the links are resolved only when records are queried.

## Patterns for common needs

- **A relation that carries its own facts** (for example, an employment with a start date) becomes its own class, with two relations pointing at the people involved. Version 1 has no relations with attributes.
- **Two parents** are not supported. Use a shared class with a relation, or split the design.
- **Rules such as "if status is paid, shipping date is required"** are not supported in version 1. Check them in your own code, or wait for a later version.

## What the language does not do in version 1

- Multiple inheritance.
- Relations with their own attributes.
- Rules and conditions between values.
- Unit conversion.
- Full OWL reasoning or description logic.
- Identity between records beyond their `id`.

Each of these is a candidate for a later version, and each is listed in [13](13-roadmap-and-decisions.md).
