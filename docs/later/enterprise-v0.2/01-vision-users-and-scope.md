# 01 · Vision, users, jobs, and scope

> **Status:** draft v0.2 (2026-11-28) · blueprint only · no code yet

## 1.1 Vision

The repository's tagline is "peak ontology". For Lattice it means making shared meaning operable. Developers can embed a fast ontology engine in their own tools. Enterprises can maintain a durable network of semantic modules, each owned by the team that understands it, where every fact traces to its source and every change is controlled.

Agent memory is one strong use of such a network, and it is not the whole product. An agent can ask what is true now, what changed, and what was decided, and receive cited answers. The ontology network is what makes those answers repeatable and auditable.

## 1.2 The problem

- Meaning is spread across chats, documents, tickets, databases, and code. The same concept carries different names and definitions in each place.
- Language models answer confidently from whichever source they retrieved. Without a governed map of meaning, an answer can be right for one team and wrong for another.
- Ontologies rot. They drift from their sources, drift from each other, and no one is accountable for them.
- Existing tools cover part of the problem. Some build analytics semantic layers from database metadata. Others turn one dataset into one graph. Few keep history, review, and multi-team modules together ([02](02-landscape-and-related-work.md)).

## 1.3 The product in one paragraph

Lattice is an embeddable ontology engineering and maintenance system. It ingests authorized sources. It proposes evidence-linked changes to the schema and to the facts. Stewards review schema changes as semantic diffs, and facts are accepted under calibrated policy. Approved changes become immutable releases built from pinned modules. The network serves time-aware, authorized answers, each with its evidence.

## 1.4 Users and jobs

| User | Job to be done | Lattice surface |
|---|---|---|
| **Application developer** | Give an agent a memory that knows what is current, what was superseded, and why. | The Rust crate, the Python and Node packages, `context()`, the MCP server |
| **Ontology engineer or data architect** | Grow and refactor the domain model without breaking downstream consumers. | Modules in git, `lattice diff`, change proposals, competency-question tests, SSSOM alignments |
| **Platform team (enterprise)** | Run one governed knowledge layer for many teams and sources, on-premises, with audit. | The server, the PostgreSQL backend, Cedar policies, OIDC, audit export |
| **Domain steward** | Approve or correct what the machine extracted, quickly, with the evidence in view. | The review queue, with evidence spans |
| **Connector author** | Write a connector that resumes after failure, and that reports what it quarantined. | The connector trait, protocol v1, checkpoints |
| **Agent or coding agent** | Ask what is true now, what changed, and what was decided, with citations. | MCP tools; context packs with citations |
| **Auditor** | Check the provenance and the policy decisions behind any answer. | The audit log and its export, provenance queries |
| **Open-source adopter** | Load a public ontology, validate their data, and compare two versions from the command line. | `lattice fmt`, `validate`, `diff`, `query`; the WebAssembly playground |

The developer's and the steward's jobs, in more detail:

- **A developer** needs one binary and a repository checkout to validate a module, build a release, and query offline. They can import Markdown, chat exports, or a repository, and get an evidence-linked draft. They can run validation and competency tests, query through Rust, the CLI, SPARQL, MCP, and the Python and Node packages, and reproduce a previous release.
- **An enterprise** needs continuous sync from authorized sources. It assigns stewardship by module and by team, resolves shared entities without merging conflicting claims, and reviews semantic changes before publication. It must show who approved what, and on what evidence. It queries the network as of a valid time and as of a transaction time, deploys in one region or in a disconnected enclave, and migrates consumers without breaking them.
- **A domain steward** distinguishes contractual, operational, and informal meanings of a term. They assign ownership and upgrade modules independently. Reviewers see clause-level evidence, with access narrowly scoped.
- **A platform operator** needs tenant restoration, audit, control over model egress, and historical reads that respect revocation.

## 1.5 Version 1 scope

- Building and maintaining ontology modules, and the facts that instantiate them, from chats, documents, and integrations.
- Two deployment profiles from one codebase: an embedded single binary, and a server.
- Python and Node packages that wrap the same core ([10](10-packaging-apis-and-sdks.md)).
- An MCP server for agents, read-only by default.
- The review queue through the CLI and the API. A graphical review console is an open question ([13](13-roadmap-risks-and-open-questions.md)).

## 1.6 Non-goals

- **Not an autonomous agent.** Lattice does not execute actions in external systems. It can describe actions as ontology terms, but it does not run them.
- **Not a text-to-SQL product.** S1 is a semantic layer for analytics. Lattice's target is wider ([02](02-landscape-and-related-work.md)).
- **Not an end-user interface.** S1, S2, and S3 each ship a full web application. Lattice is a library and a server. Interfaces are clients of it.
- **Not a universal upper ontology.** The core module is kept small, and each organization brings its own domain vocabulary.
- **Not a model-training system and not a parametric memory.** S9 and S10 are adjacent. Lattice keeps knowledge explicit and inspectable ([04](04-ontology-meta-model.md)).
- **Not a general-purpose graph database.** The store is optimized for assertion lifecycle and provenance, not for transactional throughput.
- **Not a replacement for MDM or data-catalogue platforms.** Lattice should connect to them.
- **Not complete OWL DL reasoning in the core.** The core reasons over the OWL 2 RL subset ([08](08-validation-and-evaluation.md)).
- **Not automatic schema change.** Machines propose schema changes, and people accept them ([07](07-governance-and-evolution.md)).
- **Not schema-free truth.** Every fact carries attribution, evidence, and validity.
- **`web/` is not the review console.** It is reserved for the landing website and public documentation.
- **Not a passive archive of disagreement.** Conflicts are surfaced, with their alternatives, rather than hidden under a single chosen value.

## 1.7 Constraints from the project owner

- The core is written in Rust, for performance.
- The core is later extended to publish Python packages on PyPI and Node packages on npm.
- A top-level `web/` folder is reserved for the landing website.
- This phase delivers a blueprint in `docs/`. No code is written yet.
- The repository already carries an MIT licence file. Whether MIT governs the whole project, or only part of it, is an open question for the owner ([13](13-roadmap-risks-and-open-questions.md)).

## 1.8 Measures of success

These are the measures the project will report. Targets are set after the first measured pilot, and the Phase 0 targets are hypotheses to test, not commitments ([09](09-storage-query-and-retrieval.md), section 9.10).

- **Evidence coverage.** Share of accepted assertions that have evidence. This is a hard rule, so the target is 100%.
- **Competency pass rate.** Share of competency questions passing on each release.
- **Replay equality.** Share of replays that reproduce the same release digest and findings.
- **Reviewer effort.** Review minutes per accepted change, by operation type.
- **Time to a consumable release.** From a new source to a published release, measured on the pilot.
- **Stale dependents.** Consumers pinned to a release that has lagged longer than policy allows.
- **Authorized completeness.** Share of cross-module queries that return complete answers for a principal who is entitled to see both sides.
