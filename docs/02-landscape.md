# 02 · Landscape

> **Status:** draft v1 (2026-11-28) · blueprint only

This page compares Lattice with the tools that come closest to it, and with the sources the project asked us to review. Each licence and star count was checked on 2026-11-28, through the GitHub API or the repository's licence file.

## The closest tools

| Tool | What it is | Licence (verified) | What we take from it | What we avoid |
|---|---|---|---|---|
| **LinkML** | A YAML modelling language, with about thirty generator modules. Verified generators include OWL, SHACL, ShEx, Python, Java, Go, GraphQL, Protocol Buffers, SQL, OpenAPI, Markdown documentation, JSON-LD, RDF, and SPARQL. Active; 709 stars. | Apache-2.0 | Schema as readable YAML, with many outputs. A good export target. | Building our core on its Python toolchain. That would tie the tool to Python, and our Rust core would have to read LinkML's full meta-model. |
| **Protégé** | A mature desktop ontology editor (Java). Active; 1,661 stars. | BSD-style, from Stanford | What experts expect from an editor. OWL export as the interchange format. | A desktop-only, Java-based editor with no package-manager story. |
| **rdflib** | The standard RDF library for Python. Active; 2,569 stars. | BSD-3-Clause | A possible importer for existing RDF. | Making RDF the format users write. |
| **pySHACL** | A SHACL validator for Python. Active; 376 stars. | Apache-2.0 | A reference validator to test our SHACL exports against. | None. |
| **owlready2** | Pythonic access to OWL ontologies. Active; 222 stars. | LGPL-3.0 | Ideas for a friendly Python API. | Depending on it. Its licence is incompatible with our permissive core policy. |

## The sources the project asked us to review

| Source | What it does | Licence | What we take from it | What we avoid |
|---|---|---|---|---|
| **NVIDIA Auto Ontology** [S1] | Builds an ontology from database metadata. Experts certify each element. Exports to Ossie YAML. Read-only tools for agents, including `check_answerable`. | Apache-2.0 (verified) | Certification as an explicit status. A check for whether the ontology can answer a question. | Its database-only scope, and its web-app design. |
| **HelixDB Foundry** [S3] | An agent drafts an ontology from company data. Each value traces back to a row or a quoted passage. Values that documents disagree on wait for review. | Apache-2.0 (verified) | Evidence on every value. Review before anything is accepted. | Its hosted and Docker shape, which conflicts with a plug-and-play tool. |
| **Ontexus** [S2] | A Palantir-style platform of objects, links, rules, and actions. | PolyForm Noncommercial 1.0.0 (verified from the LICENSE file) | Little for version 1. | Any reuse of its code. The licence does not allow it. |
| **Memory papers** [S4] to [S10] | Memory systems for LLM agents. Several use graphs, ontologies, or typed records. | arXiv deposit licences, or CC BY (verified) | Keep history, not just the latest value. Record when a value was superseded. Keep verbatim quotes. Always compare against a plain baseline. | Graph-only memory. Claims made without a baseline. |

The memory papers all concern agent memory. None studies how people design ontologies. Their useful lessons are about history, supersession, and evidence, and those carry over to the record log in [05](05-data-and-storage.md).

## The gap this project can fill

Among the tools reviewed, none combines these four things:

1. a text-first schema language that a newcomer can read in two minutes;
2. installation through the package managers developers already use;
3. exports to several languages from one design;
4. optional AI drafting from documents, where every proposal quotes its source.

This is a finding about the reviewed set, not a claim about every tool that exists.

## What we learned from the earlier research

- **Serde-YAML is deprecated.** Its last release was in March 2024, and its repository is archived. Lattice will use a maintained parser instead, chosen in Phase 0 from saphyr and yaml-rust2, both MIT or Apache-2.0 and both updated in November 2026 ([14](14-decisions.md), ADR-011).
- **Certification and answerability** are useful ideas from NVIDIA's work. They become a `status` field on each class and a `lattice check --answers "question"` command later.
- **Evidence on every value** is the most important lesson from HelixDB. It is why drafts must quote their sources.
- **Keep history.** Several papers show that overwriting facts loses information. Lattice keeps every change in its record log.
- **Test against a plain baseline.** The memory papers show that a graph can lose to plain search on some questions. Lattice's drafting will always be compared with a simple keyword baseline.
