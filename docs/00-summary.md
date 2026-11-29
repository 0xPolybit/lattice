# 00 · Summary

> **Status:** draft v1.1 (2026-11-28) · owner decisions applied · blueprint only, with Phase 0 in progress (see Status below)

## What it is

Lattice is a small, fast tool for designing ontologies. An ontology is a formal description of the things in a domain: what kinds of things exist, what facts each one has, and how they connect.

You describe your domain in a simple YAML file. Lattice checks it and explains mistakes in plain words. It exports the design to the formats other tools understand, such as OWL for Protégé, SHACL for validators, JSON Schema for LLM outputs, and typed code for Python and TypeScript. It also stores and queries records that follow your design.

Nothing runs in the background. There is no server and no account.

It is for people who need a domain model now. The first users are app developers who need a model for an app, an assistant, or a data pipeline. Domain experts come second, and they can start from their own documents. Small teams come third.

## Install

The packages are not published yet. Proving that these installs work is part of Phase 0.

```bash
pip install lattice-ontology        # or: npm install lattice-ontology · cargo install lattice-ontology
```

The command is `lattice`. The Python library is `lattice_ontology`.

## A two-minute tour

This shows the planned version 1 workflow. So far `lattice init`, `lattice check`, and `lattice show` work.

```bash
lattice init shop --template shop     # creates ontology.yaml, lattice.toml and data/
cd shop
lattice check                         # validates the design, with plain-language hints
lattice export owl > shop.ttl         # opens in Protégé and other ontology tools
lattice export python > models.py     # typed classes for your application
lattice import customers.csv --as Customer
lattice query Order --where status=pending --follow customer
```

## What version 1 includes

- **A schema language** with classes, attributes, relations, enums, inheritance, and simple constraints (`required`, `unique`, `pattern`, `min`, `max`, `many`).
- **Friendly checks**, with "did you mean" hints.
- **Exports** to OWL (Turtle), SHACL shapes, JSON Schema, Python dataclasses, TypeScript interfaces, and Markdown documentation.
- **Records** stored as plain JSON Lines files in your project, so git can track them. Import from CSV and JSON, validate on write, and query.
- **Packages.** An ontology is an ordinary PyPI, npm, or crates package. Other packages depend on it by name. Lattice resolves it from what is installed, or from a folder or a git repository.
- **Diff.** Classifies changes as breaking, additive, or cosmetic, and can fail a build on a breaking change.
- **Optional AI drafting.** Off by default. A local model, through Ollama, is the recommended choice. A hosted model needs consent on every run. Every proposal must quote its source, and you accept or reject each one.
- **Python, Node, and Rust libraries**, plus one command-line tool. All three behave the same.

## What version 1 does not include

- No server, accounts, or web app. A browser playground may come later.
- No enterprise features: access control, audit ledger, multi-tenancy, data residency, or federation. These are archived in [later/](later/README.md).
- No full OWL reasoning. Lattice checks its own rules. External reasoners can run on the exports.
- No automatic publishing. You publish with the tools you already use.

## How it is built

A Rust core does the parsing, checking, exporting, and querying, so it is fast and runs on Linux, macOS, and Windows. Python and Node packages wrap the same core, so the three interfaces behave the same. See [03](03-architecture.md).

## Decisions made

On 2026-11-28 the project owner agreed with each recommendation. The full records are in [14](14-decisions.md).

1. **Name.** The project is Lattice. The packages are `lattice-ontology`, and the command is `lattice`. A trademark search comes before launch.
2. **Schema language.** Lattice has its own simple YAML language. A LinkML export is planned for Phase 4.
3. **First audience.** App developers first, then domain experts, then small teams. Enterprise is deferred.
4. **Licence.** The project keeps the MIT licence.
5. **AI drafting.** Off by default. Local models come first. A hosted model needs consent on every run.

## Status

The blueprint is written, and Phase 0 ([13](13-roadmap-and-decisions.md)) has started.

- **Done:** the YAML parser was chosen by a spike (ADR-011 in [14](14-decisions.md)). The schema reader and checker are built, with the `lattice check` command. `lattice init` creates a project from a starter template. `lattice show` prints the design, or one class. `lattice fmt` writes the canonical layout, and refuses a file with errors or with comments. `lattice add` adds a class, an attribute, or a relation, and keeps the comments in the file. `lattice diff` compares two designs and classifies each change as breaking, additive, or cosmetic. `lattice export jsonschema` writes JSON Schema, and refuses a pattern or name that JSON Schema would read differently. `lattice export owl` writes OWL as Turtle, and refuses a design without a namespace. `lattice export shacl` writes SHACL shapes, and refuses a pattern that XPath reads differently. `lattice export python` writes dataclasses, and refuses a name that Python cannot use. `lattice export typescript` writes TypeScript types, and refuses a class or enum name that TypeScript cannot use. `lattice export markdown` writes the design as a Markdown document, and refuses no design that checks. The Rust library has a `Project` facade, which runs the same operations as the commands, with a schema query.
- **Still to do:** the Python and Node libraries, and the installs from PyPI, npm, and cargo. The exit tests in [13](13-roadmap-and-decisions.md) come last.
