# 00 · Summary

> **Status:** blueprint v1.1 · Phase 0 feature implementation complete · Phase 01 in progress · Phase 03 implementation and verification complete (CI passed on commit `f680466`, [run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557)) (see [roadmap](13-roadmap-and-decisions.md))

## What it is

Lattice is a small, fast tool for designing ontologies. An ontology is a formal description of the things in a domain: what kinds of things exist, what facts each one has, and how they connect.

You describe your domain in a simple YAML file. Lattice checks it and explains mistakes in plain words. It exports the design to the formats other tools understand, such as OWL for Protégé, SHACL for validators, JSON Schema for LLM outputs, and typed code for Python and TypeScript. JSONL record operations, local and export ingestion, Git and PDF text ingestion, heuristic and model-assisted drafting, and proposal review are implemented; record queries are available from Rust, Python, Node, and the CLI.

Lattice is **schema-first**: it authors domain models and validates records under closed-world application rules. It does not contain a full OWL reasoner or an enterprise action runtime. Exports are documented projections, not lossless round trips. See [17 · Ontology research and product direction](17-ontology-research-and-product-direction.md) for the research behind this boundary.

Nothing runs in the background. There is no server and no account.

It is for people who need a domain model now. The first users are app developers who need a model for an app, an assistant, or a data pipeline. Domain experts come second, and they can start from their own documents. Small teams come third.

## Install

The registry packages are not published yet. From a repository clone, install the command with Cargo. The Python and Node source-build steps are in [10 · Install and distribution](10-install-and-distribution.md).

```sh
cargo install --path crates/lattice-ontology --locked
```

The command is `lattice`. The Python library is `lattice_ontology`.

## Phase 0 tour

This uses commands implemented in Phase 0:

```bash
lattice init shop --template shop     # creates a starter ontology.yaml
cd shop
lattice check                         # validates the design, with plain-language hints
lattice export owl > shop.ttl         # opens in Protégé and other ontology tools
lattice export python > models.py     # typed classes for your application
```

The Phase 1 record commands `add record`, `link`, `unlink`, `delete`, `check-data`, `import`, `query`, and `forget` are implemented. Query functions are available in Rust, Python, and Node. See the roadmap for exit-check status.

## What version 1 includes

- **A schema language** with classes, attributes, relations, enums, inheritance, and simple constraints (`required`, `unique`, `pattern`, `min`, `max`, `many`).
- **Friendly checks**, with "did you mean" hints.
- **Exports** to OWL (Turtle), SHACL shapes, JSON Schema, Python dataclasses, TypeScript interfaces, Markdown documentation, and a one-way LinkML projection. LinkML 1.12.1's `linkml-lint` loaded the shop export with no errors ([19](19-phase02-implementation.md)).
- **Records** stored as plain JSON Lines files in your project, so git can track them. Validated writes, `check-data`, CSV/JSON import, queries, and forget are implemented. Local files, ChatGPT/Slack JSON exports, Git revisions, and PDF text can be ingested as JSON Lines for drafting.
- **Packages.** Ontologies travel in ordinary installed PyPI or npm packages, with the package name, ecosystem, and exact or caret constraint declared in `imports`. `lattice pkg add`, `pkg check`, and `pkg update` resolve installed packages offline and check them against one committed `ontology.lock.json` (format 3 when packages are present); Lattice never installs, runs package code, or calls a registry ([06](06-packages-and-networks.md), [21](21-packages.md)). Cargo crates are not resolved as ontology packages in this version.
- **Optional external reasoner workflow.** Run `lattice check` and `lattice export owl`, then load the OWL file into Protégé, Open Ontologies, or another external tool. Lattice does not embed or invoke a reasoner; see [22](22-external-reasoner.md).
- **Diff.** Classifies changes as breaking, additive, or cosmetic, and can fail a build on a breaking change.
- **Optional ontology drafting.** The offline heuristic baseline, Ollama, OpenAI-compatible models, and evidence-backed review are available. Every proposal quotes its source; remote models require consent on every run.
- **Python, Node, and Rust libraries**, plus one command-line tool. All three behave the same.

## What version 1 does not include

- No server, accounts, or web app. A browser playground may come later.
- No enterprise features: access control, audit ledger, multi-tenancy, data residency, or federation. These are archived in [later/](later/README.md).
- No full OWL reasoning. Lattice checks its own rules. External reasoners can be run on the exports by the user ([22](22-external-reasoner.md)).
- No automatic publishing. You publish with the tools you already use.

## How it is built

A Rust core does the parsing, checking, exporting, and querying, so it is fast and runs on Linux, macOS, and Windows. Python and Node packages wrap the same core, so the three interfaces behave the same. See [03](03-architecture.md).

## Decisions made

On 2026-11-28 the project owner agreed with each recommendation. The full records are in [14](14-decisions.md).

1. **Name.** The project is Lattice. The packages are `lattice-ontology`, and the command is `lattice`. A trademark search comes before launch.
2. **Schema language.** Lattice has its own simple YAML language. The initial plan placed LinkML export in Phase 4; a one-way projection was implemented and own-tool checked in Phase 02 ([19](19-phase02-implementation.md)).
3. **First audience.** App developers first, then domain experts, then small teams. Enterprise is deferred.
4. **Licence.** The project keeps the MIT licence.
5. **AI drafting.** Off by default. Local models come first. A hosted model needs consent on every run.

## Status

The Phase 0 feature implementation and the Phase 01-02 core are complete. Run `python scripts/test_local.py` for the local Rust suite, shop CLI/golden-export smoke check, and example competency questions; it needs Python's standard library and a stable Rust toolchain, without the Python or Node binding setup. Phase 03 implementation and verification are complete: local checks passed and remote CI passed on commit `f680466` in [run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557); details are in [18](18-development-plan.md#5--phase-03--narrow-integrations-on-evidence), [13](13-roadmap-and-decisions.md), and [23](23-phase03-verification.md).

- **Implemented:** the parser was selected by a spike (ADR-011 in [14](14-decisions.md)); the schema reader, checker, all Phase 0 commands, seven exporters, and Rust, Python, and Node APIs are present. The error corpus exercises all 20 error codes and requires every error diagnostic to have a non-empty hint. The read-only MCP server and package commands are implemented, and the CI workflow builds and tests from source on Windows; Linux and macOS CI checks are deferred to be added later. The OWL export has been opened in Protégé 5.6.9 on Windows.
- **Open external items:** packages remain unpublished; registry publication and install checks are owner-gated; the three-clone package check is an automated local simulation, not human team use; and a model-provider comparison or real human usability study remains optional later evidence. No human usability or team-study claim is made; see [13](13-roadmap-and-decisions.md) and [18](18-development-plan.md).
