# 03 · Architecture

> **Status:** draft v0.2 (2026-11-28) · decisions: [ADR-001](14-decision-records.md) to [ADR-019](14-decision-records.md) · blueprint only

## 3.1 Overview

Lattice is one Rust core. It runs in three profiles: embedded, server, and air-gapped. Every interface calls the same stable façade: the CLI, HTTP, gRPC, MCP, Python, and Node. Semantics live in the core. Interfaces carry requests and responses, and nothing more ([10](10-packaging-apis-and-sdks.md)).

| Component | Responsibility | Crates (working names) |
|---|---|---|
| Model | Terms, statements, assertions, intervals, identifiers. No I/O. | `lattice-model` |
| RDF I/O | Turtle, N-Quads, JSON-LD, RDF/XML; canonical formatting | `lattice-rdf` |
| Ontology | Modules, manifests, lockfiles, OWL, SHACL, SKOS model | `lattice-ontology` |
| Network | Imports, SSSOM alignments, registry client, health metrics | `lattice-network` |
| Store | The ledger, behind a trait, with SQLite and PostgreSQL backends | `lattice-store`, `lattice-store-sqlite`, `lattice-store-pg` |
| Index | Full text, vectors, Oxigraph SPARQL projection | `lattice-index` |
| Query | Typed queries, SPARQL bridge, time travel, `context()` | `lattice-query` |
| Reasoning | OWL 2 RL materialization, SHACL validation | `lattice-reason` |
| Ingestion | Connector runtime, parsing, chunking | `lattice-ingest`, `lattice-connectors`, `lattice-parse` |
| Extraction | Model gateway and cache, schema slicing, constrained output, grounding, entity resolution | `lattice-llm`, `lattice-extract`, `lattice-resolve` |
| Governance | Change proposals, semantic diff, review lanes, migrations | `lattice-govern` |
| Evolution | Drift detection and schema induction (experimental) | `lattice-evolve` |
| Policy and audit | Cedar authorization, tenancy, ACL inheritance, hash-chained audit | `lattice-policy`, `lattice-audit` |
| Evaluation | Benchmark harness, competency-question runner, judges | `lattice-eval` |
| Façade and interfaces | Stable DTOs, server, MCP, CLI | `lattice-api`, `lattice-server`, `lattice-mcp`, `lattice-cli` |

The full workspace and phase-0 subset are in [10](10-packaging-apis-and-sdks.md).

## 3.2 Canonical stores and what each holds

Lattice has two lifecycles, and they are stored separately ([ADR-001](14-decision-records.md)).

- **T-box** (schema). Modules are Turtle, SHACL, TOML, and SSSOM files in git, each with a semantic version. They change only through reviewed change proposals. A reviewed change proposal is mirrored as a pull request.
- **A-box** (facts). Assertions, evidence references, decisions, and releases are in an append-only, hash-chained ledger. Facts arrive continuously. They are accepted under policy, not by a pull request.
- **Raw bytes.** Source revisions are stored content-addressed, encrypted, and retained under policy. They are evidence.
- **Projections.** The SPARQL dataset (Oxigraph), the full-text index (Tantivy), and the vector index are derived. Each records the release and ledger position it was built from.

## 3.3 Data flows

**Candidate path (ingestion).** Nothing in this path publishes a fact or a schema change. Publication is a separate, governed step.

```text
source ──► connector ──► raw object (content-addressed, encrypted)
                             │
                             ▼
                      parse and chunk (sandboxed worker)
                             │
                             ▼
              extract (model gateway, schema slice, constrained output)
                             │
                             ▼
     grounding check, entity resolution, SHACL, policy ──► candidate assertions
                             │
                             ▼
      governance lane:  auto-accept | review | reject
                             │
                             ▼
          decisions appended to the ledger ──► projections rebuilt or patched
```

**Answer path (retrieval).** Authorization comes first. Nothing is retrieved, expanded, aggregated, or cached before the caller's scope is known.

```text
question ──► authorize (principal, purpose, residency)
         ──► classify question type ──► link entities within the release
         ──► route: typed query | temporal query | verbatim search | bounded expansion
         ──► ContextPack: facts with status and validity, conflicts, quoted evidence,
             and "not found in scope X" where that applies
```

## 3.4 Releases and publication

A **release** is an immutable record. It binds three things: a network lockfile (the exact digest of every module and alignment), a ledger position, and a policy epoch. Every read also applies the caller's current authorization, so a release never grants access by itself.

Publication builds the projections for a release off to the side. When they are complete and verified, the system switches an atomic pointer to the new ready manifest. Readers see either the old release or the new one, never a partial state. A stale fallback is served only when the caller opts in and the policy epoch is still current. Revoking access or deleting content invalidates any projection that depends on it, immediately. Release IDs are monotone publication IDs ([07](07-governance-and-evolution.md), section 7.4).

## 3.5 Deployment profiles

| | Embedded | Server | Air-gapped |
|---|---|---|---|
| Packaging | One binary and a data directory | Containers and a Helm chart | Signed offline bundle |
| Ledger | SQLite (WAL) | PostgreSQL (`sqlx`), tenant-partitioned | As embedded or server, chosen by size |
| Raw objects | Local encrypted files | S3-compatible storage | Local |
| Full text | Tantivy | Tantivy or a search service | Tantivy |
| Vectors | Exact search first ([09](09-storage-query-and-retrieval.md)) | pgvector or an ANN index, if measurement requires it | Exact search |
| SPARQL | Oxigraph projection | Oxigraph projection, or an external SPARQL 1.1 store | Oxigraph projection |
| Models | Hosted or local OpenAI-compatible endpoint | Hosted or local | Local only |
| Telemetry | Off | Off | Off, with no egress |

The profiles share one model, one validation pipeline, and one governance pipeline. A release built in one profile must verify identically in another. That is a conformance requirement, tested in Phase 0 ([13](13-roadmap-risks-and-open-questions.md)).

## 3.6 Processes and isolation

- **The API process** serves the façade, authenticates each request, and runs the read paths.
- **Workers** run ingestion, parsing, extraction, resolution, and drift checks. Each job runs under its principal's scope and within a budget.
- **Parser workers** are sandboxed, with limits on memory, CPU, file access, and network. They see only untrusted bytes and write nothing except their outputs.
- **The model gateway** is the only place where model calls leave the process. It enforces egress policy, cache rules, and token budgets.
- **Connectors** run in-process (native Rust) or out-of-process through Connector Protocol v1, which is JSON Lines over stdio. Out-of-process connectors can be written in Python or TypeScript and run sandboxed ([06](06-ingestion-and-extraction.md), section 6.2).
- Jobs are idempotent and resumable. A job records the hashes of its inputs, so a job that crashed mid-way can run again without duplicating decisions.

## 3.7 Concurrency and merge

Every change proposal names the release it was built on. Publication checks that base against the current head. If the head has moved, the proposal is rebased through a deterministic three-way merge, and any conflicts go to review. Two publications that overlap never overwrite each other silently.

Commit ordinals are allocated at a serialization point for each tenant, and only for finalized changes. Mining and parsing run outside that point, so a slow parse never blocks other writers.

## 3.8 Observability without leaking content

Logs, metrics, and traces record identifiers, counts, durations, and status codes. They never record raw content, prompts, quotes, or model outputs. When content has to be examined, the audit trail is used, under access control ([11](11-security-privacy-and-compliance.md)).

## 3.9 Design principles

Each principle comes with a test that would show it has been violated.

1. **Every fact is traceable.** Every accepted assertion has at least one evidence record that resolves to a source span, a row, or a payload hash. *Test:* `lattice audit provenance` reports zero assertions without evidence; CI fails otherwise.
2. **Append-only truth.** No API path mutates or deletes an assertion, except crypto-shredding for legal erasure ([11](11-security-privacy-and-compliance.md), section 11.5). *Test:* the store trait has no update method for assertions, and a property test replays the ledger to byte-identical snapshots.
3. **Deterministic given the cache.** Re-running ingestion over the same inputs with a warm model cache produces an identical assertion set, with the same IDs in the same order. *Test:* the `replay` CI job compares snapshot hashes.
4. **Schema changes are reviewed.** No T-box change reaches a released module version without an approved change proposal. *Test:* release tooling refuses to tag a release if any diff hunk lacks an approval record.
5. **Standards round-trip.** Exporting a module to Turtle, JSON-LD, or RDF/XML and importing it back is lossless at the level of RDF graph isomorphism. *Test:* a round-trip suite over the core ontology, PROV-O, SKOS, and a schema.org subset.
6. **The library works offline.** Parsing, validation, diff, query, reasoning, and replay from cache all run without a network connection or a language model. *Test:* the CI job runs the full non-LLM suite with networking disabled.
7. **Authorization precedes disclosure and inference.** A caller outside a scope cannot learn that a restricted record exists through edges, proof paths, totals, ranking, caches, or absence responses. *Test:* an adversarial ACL-leak suite runs on every release, including those surfaces.
8. **Structure augments surface form, and never replaces it.** Verbatim evidence stays addressable after extraction. S7 measured the cost of dropping it [S7]. *Test:* every released answer class has a raw-text baseline in the evaluation.
9. **Uncertainty stays visible.** An unresolved conflict in a single-valued slot yields alternatives or an explicit abstention. It never yields a silent winner. *Test:* ties, ambiguous dates, and overlapping intervals are covered by fixtures.
10. **No uncalibrated global threshold.** Auto-accept thresholds are set per cell (operation, source, and class), from calibration and held-out precision. A model's self-reported confidence alone never publishes a fact. *Test:* the policy linter rejects any auto-accept rule without a calibration reference.
11. **Owners upgrade independently.** A team's release never changes its neighbours' locked views. A consumer upgrades only after its compatibility and competency checks pass. *Test:* a two-team upgrade scenario in the pilot suite.
12. **Ingestion is resumable, and replay preserves results.** Killing a worker before or after a page commits must lose no item and duplicate no decision. Two isolated replays from recorded artifacts must produce the same release digest and the same validation findings. *Test:* crash-injection tests at every commit boundary, and the replay job.
13. **Performance claims are benchmarks.** Every performance target links to a benchmark scenario with its hardware, corpus, concurrency, and percentiles recorded. A docs linter rejects numbers that have no benchmark reference. *Test:* the linter in CI.
14. **The façade is stable.** Within a major version, the façade's DTOs change only additively. *Test:* a JSON Schema compatibility check against the last release runs in CI.

## 3.10 Failure and recovery

- Projections (SPARQL, full text, vectors) are rebuilt from the ledger and the raw objects. Recovery never depends on a projection being intact.
- Writes are crash-safe. Ledger entries are appended in transactions. A raw object is fully written and staged before any entry refers to it. Staged objects that nothing references are reaped after a grace period.
- `lattice replay --run R` rebuilds a run's candidates from recorded inputs and cached model responses. It fails explicitly on any cache miss, and it never calls a model ([06](06-ingestion-and-extraction.md), section 6.11).
