# 22 · External reasoner workflow (optional)

> **Status:** documented 2026-12-16 · documentation only; no execution integration or reasoner dependency · decisions: ADR-019 · related: [04](04-schema-language.md), [export-formats.md](export-formats.md), [18](18-development-plan.md)

Lattice does not embed an OWL reasoner, run a reasoner subprocess, or claim that any reasoner has been run. This guide documents the optional manual workflow for loading Lattice's existing OWL export into an external tool. Normal Lattice use, tests, and CI do not require any reasoner to be installed, and the repository contains no reasoner integration code.

## Supported workflow

From the project folder, run the existing commands:

```sh
lattice check
lattice export owl > ontology.ttl
```

`lattice check` verifies the schema and its locked import graph. `lattice export owl` writes the OWL/Turtle projection to standard output; the shell redirects it to `ontology.ttl`. File-based export refuses a design or lock that does not check, so resolve any reported diagnostics first.

Then load `ontology.ttl` into an external tool such as Protégé, Open Ontologies, or another RDF/OWL reasoner and run its consistency or entailment checks there. Read that tool's output and assumptions yourself. Lattice does not observe, parse, or verify the external result, and Lattice makes no guarantee that an external tool's results are equivalent to Lattice's own checks or that a consistent result means Lattice records are valid.

No external reasoner run is part of Lattice's tests, CI, or this workflow's verification, and no external reasoner output or entailment result is claimed.

## Imports, packages, and locks

Imported and installed package terms are flattened into the resolved OWL export alongside the root design's own terms. The export does not keep package names, versions, ecosystems, source files, or the import graph as provenance, and imported or package `mappings.yaml` files are not flattened into the root export.

Before exporting, package, local, and pinned Git locks must be current. `lattice check` and file-based export verify the committed `ontology.lock.json`; a missing, changed, malformed, or stale lock is refused. Refresh it with `lattice lock` or the package commands (`pkg add`, `pkg update`) as documented in [06](06-packages-and-networks.md) and [21](21-packages.md). Installed packages must still be installed; Lattice resolves them offline and never installs, fetches, or runs package code.

## What the OWL projection represents

The export is a projection, not a lossless round trip ([export-formats.md](export-formats.md)). It carries classes and `rdfs:subClassOf`, enums as classes with `owl:oneOf` and named individuals, attributes and relations as `Class.member` datatype or object properties with `rdfs:domain` and `rdfs:range`, single-valued properties as `owl:FunctionalProperty`, explicit IRIs, descriptions, synonyms (`skos:altLabel`), deprecation flags and notes, and root `mappings.yaml` correspondences as SKOS mapping predicates. Abstract-class and unique-attribute notes are comments only.

## What the OWL projection omits or does not represent

- **Closed-world application validation.** OWL uses open-world semantics: a missing statement is unknown, not false. Lattice's closed-world record and schema validation rules are not OWL axioms and are not checked by an external reasoner.
- **`unique`.** OWL cannot state it; Lattice emits only a comment note and enforces uniqueness itself. An external reasoner will not enforce it.
- **`required` and cardinality shapes where not exported.** `required` is omitted. Single-valued attributes and relations are marked `owl:FunctionalProperty` when `many` is false, but required presence and count constraints are not represented. Lattice, and the SHACL export where applicable, carries those rules.
- **`pattern` and numeric range constraints.** `pattern`, `min`, and `max` are omitted. The export states datatype and class ranges, but not regular-expression or numeric bound constraints.
- **`unit` semantics.** Units such as `EUR` are omitted; there is no unit conversion or unit checking in the projection.
- **`inverse` metadata.** Relation `inverse` declarations are omitted.
- **`examples` and other annotations.** `examples` are omitted; descriptions and synonyms are annotation-like and are not validation rules.
- **Mapping evidence.** Mappings are projected only as SKOS predicates. For the root `mappings.yaml`, the evidence text is written as a plain `rdfs:comment` annotation; it is not structured, verified, or interpreted as provenance or logic, and imported or package mapping files are not added to the export.
- **Record validity.** The export contains no JSONL records or record state from `data/*.jsonl`. Record validation, links, queries, `as-of` reads, and `forget` are not represented in the exported ontology.
- **Operational actions and runtime behavior.** No declarative metrics, actions, side effects, hidden execution, plugins, or model calls are represented or run by this workflow.
- **Import graph and lock metadata.** Lock entries, package coordinates, versions, digests, local paths, Git revisions, and source file locations are not part of the OWL graph.

An external tool may report entailments or inconsistencies from the OWL axioms it receives. Those results apply only to that projection and that tool's semantics; they do not replace `lattice check`, `lattice check-data`, or the schema's other checks.

## Why this is documentation only

The Phase 03 Build list includes a reasoner step with the trigger "a user needs entailment checks on a change" ([18](18-development-plan.md)). That trigger has not been demonstrated: the owner asked to complete Phase 03, and no user workflow, sample change, or expected reasoner output was supplied. ADR-019 therefore records documentation of the existing export workflow, with no embedded reasoner, no reasoner subprocess, no new dependency, and no claimed reasoner run. Adding execution or result-parsing integration would need a separate triggered decision, a named user job, tests, and a licence review. No fake integration or run claim is introduced here.
