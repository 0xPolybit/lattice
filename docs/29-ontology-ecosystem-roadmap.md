# 29 · Ontology ecosystem and proposed roadmap

Lattice should be a local tool for developers who need to turn a domain model into a versioned contract, validate records against it, and share that model with other systems. The next milestone should prove that a developer can reuse external vocabulary, validate real-shaped data, review a breaking change, and consume an export in another tool.

This proposal follows the [release readiness plan](28-release-readiness.md) and extends the [earlier product research](17-ontology-research-and-product-direction.md). The comparisons use public documentation and adoption signals. Web domains, curated annotations, knowledge-base activity, and clinical deployments measure different things, so the examples below represent established ecosystems rather than a single popularity ranking.

## What Lattice already has

The Rust CLI and Python and Node bindings share a YAML model. Lattice checks schemas and JSONL records, imports CSV and JSON records, queries historical state, and supports locked local, Git, npm, and PyPI schema imports. Stable term IRIs, deprecation metadata, breaking-change checks, and evidence-backed mappings provide a foundation for reuse. OWL, SHACL, LinkML, and application-oriented exports cover several downstream formats. LinkML is a one-way projection. The CLI can draft proposals from documents, and read-only MCP exposes selected project operations. See the [command reference](07-commands-and-api.md), [export contracts](export-formats.md), and [Phase 02 implementation record](19-phase02-implementation.md).

The documented distribution path is still a source build. The release rehearsal provides Windows evidence. The broader package and platform gates are tracked separately. See [installation and distribution](10-install-and-distribution.md) and [release readiness](28-release-readiness.md).

## What established systems teach us

| Reference | Adoption or role | Lesson for Lattice |
| --- | --- | --- |
| [Schema.org usage data](https://schema.org/docs/usage_stats.html) and [Web Data Commons crawl evidence](https://lists.w3.org/Archives/Public/public-schemaorg/2025Jan/0000.html) | A web vocabulary with observed use across millions of sites. The October 2024 crawl reported Product markup on about 3.3 million sites. | Use a small, versioned Product and Offer profile to show how a local application can reuse public IRIs. Keep Lattice's application rules distinct from [Google rich result requirements](https://developers.google.com/search/docs/appearance/structured-data/product-snippet). |
| [Gene Ontology](https://geneontology.org/stats) and [OBO Foundry](https://obofoundry.org/principles/fp-000-summary.html) | A scientific ontology with archived term and annotation statistics, supported by a broader ecosystem with explicit principles for identifiers and versions. | Keep term identity stable, make deprecation and source versions visible, and test vocabulary upgrades against pinned fixtures. |
| [Wikidata statistics](https://www.wikidata.org/wiki/Special:Statistics) and [statement model](https://www.wikidata.org/wiki/Help:Data_model) | A public knowledge base with persistent entity identifiers and statements that can carry references, qualifiers, and ranks. | A record timestamp and a source for a claim answer different questions. Keep evidence attached to the mapping or proposal it supports, and require a concrete use case before introducing general relationship qualifiers. |
| [SNOMED CT International Edition](https://www.nlm.nih.gov/healthit/snomedct/international.html) | Clinical terminology supplied in versioned editions through licensed distribution channels. | Document version and licensing expectations for external vocabulary. Keep the clinic example fictional and use open or synthetic fixtures for routine checks. |

## How Lattice compares with developer tools

| Tool | Design to learn from | Lattice's next move |
| --- | --- | --- |
| [LinkML](https://linkml.io/linkml/) | YAML schemas feed validation, code generation, and other consumers. | Make the existing export useful in a consumer workflow and document which semantics survive. Require real source projects before adding an importer. |
| [Protégé and WebProtégé](https://protege.stanford.edu/software/) and [ROBOT](https://robot.obolibrary.org/report) | OWL editing, reasoning, collaboration, and ontology quality reports have established tools. | Add a reproducible external-tool walkthrough and test emitted artifacts. Use Lattice's existing schema diff and checks in CI. |
| [SSSOM](https://mapping-commons.github.io/sssom/) and [Ontology Access Kit](https://incatools.github.io/ontology-access-kit/guide/mappings.html) | Mappings can carry globally scoped identifiers, predicate direction, justification, and other metadata in a portable table. | Prototype a narrow SSSOM export from evidence-backed mappings. Document which evidence has a portable representation and how remaining details can be traced back to the source. |
| [Open Ontologies](https://github.com/fabio-rovai/open-ontologies) and [Foundry Ontology](https://www.palantir.com/docs/foundry/ontology/overview/) | The former emphasizes reviewing the impact of changes. The latter ties a model to operational applications. | Demonstrate a change review that shows affected imports and validation failures in example data before adoption. Scope any operational integration around a specific user workflow. |

## Signals to plan around

- **Portability across runtimes.** LinkML and established web formats make a model useful well beyond its editor. A reasonable expectation is that developers will want a model they can lint in CI and consume from the language or data tool they already use. Measure this with one independent consumer per new output. See [LinkML](https://linkml.io/linkml/) and [JSON-LD 1.1](https://www.w3.org/TR/json-ld11/).
- **Evidence and controlled AI assistance.** GraphRAG demonstrates an adjacent demand for extracting entities and relationships from text. That is a signal to measure evidence quality and review effort in Lattice's existing draft workflow. It does not establish demand for a built-in retrieval system. See [Microsoft GraphRAG](https://microsoft.github.io/graphrag/index/overview/).
- **Standards are evolving.** At the time of review, RDF 1.2 Concepts is a Candidate Recommendation Draft and SHACL 1.2 Core is a Working Draft. Use stable formats for new defaults and track the drafts against actual consumer requirements. See [RDF 1.2 Concepts](https://www.w3.org/TR/rdf12-concepts/) and [SHACL 1.2 Core](https://www.w3.org/TR/shacl12-core/).

## Proposed sequence

| Stage | Work | Exit evidence |
| --- | --- | --- |
| 1 · Prove a complete developer workflow | Use the shop example to show fresh install, import and validation, reuse of a pinned small public vocabulary, an intentional breaking change, and a successful downstream export. Add one reusable CI example using the existing `check`, `check-data`, and `diff --fail-on breaking` commands. Record vocabulary source, version, and licence. Continue existing release readiness work alongside the example. | A clean clone can reproduce the workflow. The breaking fixture fails CI and a compatible edit passes. An external tool consumes the export. Observe at least three independent developer attempts and record the time and failure points. Treat this as a small usability sample. |
| 2 · Exchange reviewed mappings and records | Start with a one-way SSSOM export prototype. Specify stable IDs, predicate direction, justification, and evidence losses first. Use the shop profile to test demand for a bounded JSON-LD 1.1 export of selected records with a local context. Write the existing JSON-LD and provenance design note before coding. Define how absent values, relationships, and identity map to RDF. | A second tool reads the mappings and preserves endpoint IDs and match direction. If the JSON-LD workflow has a consumer, an independent processor confirms the emitted graph against expected triples. Document losses and ensure the examples run offline with pinned inputs. |
| 3 · Make evidence review measurable | Build on the existing three-domain drafting evaluation. Compare the offline baseline with one configured provider using human-reviewed expected results where available. Measure unsupported proposals, review time, provenance traceability, and accepted changes that pass schema and record validation. Use results to decide whether a versioned evidence export would help a concrete consumer. | Publish reproducible evaluation inputs and results with proxy and human results labeled. Continue provider work only if it saves review effort without lowering evidence quality. Keep application of proposals behind explicit review. |

The first implementation slice is the shop workflow and CI example. Keep full OWL or LinkML import, an embedded reasoner, a registry service, and a hosted editor out of the proposed milestones. Revisit them when real projects show repeated demand, identify the specific semantics users need, and provide fixtures to test against. Treat a customer request for graph storage, federated queries, or agent writes the same way and record the decision before expanding the runtime.

The [shop interoperability example](../examples/shop-interoperability/README.md) checks a pinned Schema.org profile, loads product and offer fixtures, exercises compatible and breaking changes, and verifies an OWL export with RDFLib.

- **Stage 1.** Three independent OpenCode free-tier AI proxies completed the [walkthrough](31-shop-developer-walkthrough.md). Their findings informed the instructions and an OWL export fix.
- **Stage 2.** The [exchange contracts](30-interoperability-contracts.md) document the verified SSSOM exchange and the JSON-LD record prototype. The JSON-LD prototype selects shop records and uses RDFLib as its reference consumer.
- **Stage 3.** The [local model comparison](32-local-drafting-comparison.md) reports paired results across all three synthetic domains. Human review time remains unmeasured.
