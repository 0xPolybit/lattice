# 01 · Users and goals

> **Status:** draft v1.1 (2026-11-28) · owner decisions applied · blueprint only

## The problem

People who need a domain model usually do one of three things. They write a database schema by hand, which captures structure but not all of its intended meaning. They write RDF or OWL by hand, which captures formal semantics but is hard to learn. Or they use a broad platform whose server and operational surface are more than they need. Lattice is for people who want a small, text-based tool that is quick to learn and produces useful application and ontology artifacts. The alternatives are compared in [02](02-landscape.md) and reassessed in [17](17-ontology-research-and-product-direction.md).

## Who it is for, in order

The project owner agreed this order on 2026-11-28.

| Priority | Person | What they want | What they touch |
|---|---|---|---|
| **1 · First** | **App developer**, including people who publish packages for others | A typed domain model for an app, an assistant, or a pipeline. A way to check data against it. A package others can depend on. | The YAML schema; the Python or Node library; exports; `pkg` commands |
| **2 · Second** | **Domain expert** | To describe their field, starting from their own documents | Drafting from documents; the review step; the YAML file |
| **3 · Third** | **Small team** | One model, kept in git, with checks in continuous integration | Diff in CI; shared packages; the same commands for everyone |
| Deferred | **Enterprise** | Governance, access control, and audit | Not in version 1 ([later/](later/README.md)) |

## What "plug-and-play" means

These are tests we can run, not slogans.

- **One install command** works from PyPI, npm, or crates.io, on Linux, macOS, and Windows.
- **Source install works** with the documented commands, using nothing beyond the language toolchain.
- **No account, server, or cloud key** is needed for any core task.
- **A first valid ontology** takes a new user under ten minutes. This is a target, to be tested with developers who have not read the documentation.
- **Mistakes come with hints.** Every error message names the problem, the place it occurs, and, where possible, the likely fix.
- **Exports load elsewhere.** The OWL export opens in Protégé, and the SHACL export passes the pySHACL reference validator on the sample models.
- **The same behaviour everywhere.** The Rust, Python, and Node libraries pass the same example tests.

## Goals for version 1

1. A simple, readable schema language, with clear checks.
2. Exports to the formats developers already use.
3. Records and queries that work with plain files.
4. Ontologies that install and depend on each other through normal package managers.
5. Diff and versioning that can run in continuous integration.
6. Optional, careful AI drafting from documents, with a human review step.

## Non-goals for version 1

- A web application or a graphical editor. Protégé already fills the expert-editor role, and the exports open there.
- Enterprise governance, multi-tenancy, residency, or federation.
- Full OWL reasoning or description-logic inference.
- Automatic publishing to any registry.
- Sending anyone's data outside their own machine, unless they configure a model provider and consent on each run.

## Measures to report

These are measured in Phases 1 and 2. None has a target yet.

- **Time to first valid ontology**, from short sessions with new users.
- **Install success** across operating systems and package managers, from continuous-integration runs.
- **Share of errors that carry a hint**, from a fixed set of error cases.
- **Review effort for drafts**, compared with designing the same ontology by hand.
- **Interoperability**: exports that load in Protégé and pass the reference SHACL validator.
