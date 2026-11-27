# 13 · Roadmap, risks, and open questions

> **Status:** draft v0.2 (2026-11-28) · blueprint only · phases end at exit criteria, not dates

The roadmap is organized in phases. A phase ends when its stated criteria pass, not when a date arrives. Numerical targets are given as hypotheses that Phase 0 tests. They are revised by measurement, not by preference.

## 13.1 Phase 0: foundations and spikes

**Goal.** Prove the core invariants before any interface is built on them.

**Build.** The model, RDF I/O with canonical formatting, modules and the lockfile, the ledger and its conformance suite (SQLite first), LQ basics, a SHACL Core subset, the CLI commands `fmt`, `validate`, `diff`, and `query`, and a Python skeleton.

**Exit criteria.** All of the following pass on documented fixtures.

- Round-trip isomorphism on the core ontology, PROV-O, SKOS, and a schema.org subset.
- `lattice fmt` is idempotent and byte-stable.
- The append-only property holds: a replay of the ledger produces byte-identical snapshots.
- Crash-injection tests pass at every commit boundary.
- A release built in the embedded profile verifies identically in the server profile.
- A benchmark of 1 million claims, including 100,000 historical ones, is recorded with its hardware. The working targets are the following hypotheses, which the benchmark tests. At 8 concurrent readers, a warm, indexed two-hop query has p95 below 250 ms. A scoped view of 10,000 claims is built in under five seconds.

**Spikes.** Each spike ends in a recorded go or no-go decision.

| Spike | Question | Output |
|---|---|---|
| Embedded store | SQLite against `redb` behind the same trait: load, two-hop latency, and the conformance suite | A decision, made against a margin fixed beforehand ([ADR-007](14-decision-records.md)) |
| OWL 2 RL engine | `ascent` against a custom engine over the W3C RL rule set | Decision, and an entailment test suite |
| SHACL engine | `rudof` (0.1.12) against Lattice's own shapes, against a custom Core validator | Decision, and conformance results |
| Projection scale | Oxigraph load and query at pilot scale; reification against named graphs | Benchmark report ([09](09-storage-query-and-retrieval.md), section 9.10) |
| PDF parsing | PDFium through `pdfium-render`, against Rust-native parsers and the Tika sidecar, on the pilot's documents | Accuracy report, and the PDFium licence and distribution check |
| Model contract | Constrained-output conformance of two hosted models and one local model | Pass or fail per model |
| Cedar integration | Policy evaluation for ABAC over source labels, at representative scale | Latency and correctness report |

## 13.2 Phase 1: extraction MVP

**Goal.** A developer can take real sources through the full loop on one machine.

**Build.** Markdown, PDF, chat-export, Slack, and Git connectors; the LLM layer with its cache and replay; constrained extraction and grounding; entity resolution v1; the review queue through the CLI and the API; `context()`; a read-only MCP server; and the LX-Extract and LX-Lifecycle benchmarks at version 0.

**Exit criteria.**

- Replay determinism is 100% on the suite.
- Assertion F1 and calibration error are reported. No target is set until a baseline exists.
- Graph-plus-quote retrieval is at least as good as flat RAG on LX-Lifecycle at a matched budget, or the gap is documented.
- Adversarial tests for injection, forged claims, and attempted side effects pass with zero unauthorized side effects.
- Duplicate-page recovery is tested.

## 13.3 Phase 2: governance and network

**Goal.** Several teams maintain connected modules over time.

**Build.** Change proposals with the git mirror, semantic diff, migrations, SSSOM alignments, the OCI registry for T-box packages, drift monitors, schema induction (experimental), the Postgres backend, OWL 2 RL in the release gates, and the npm binding.

**Exit criteria.**

- A change proposal is demonstrated end to end across three modules.
- Two teams upgrade independently, without breaking each other.
- LX-Induce v0 numbers are published, however weak.
- The npm and PyPI packages pass their parity tests.

## 13.4 Phase 3: enterprise

**Goal.** An organization can run Lattice under its own controls.

**Build.** Cedar policies with source-ACL inheritance for Slack, Confluence, Jira, and Git; the hash-chained audit log; OIDC and SCIM; PII detection and crypto-shredding; the air-gapped bundle; a high-availability server; and expiring, revocable A-box bundles.

**Exit criteria.**

- The ACL-leak suite passes with zero failures.
- An erasure passes a forensic test.
- An air-gapped install works on a network-isolated virtual machine, with a local model.
- Expired grants block stale results.

## 13.5 Phase 4: distribution and ecosystem

**Goal.** Other people can build on Lattice.

**Build.** The browser WASM subset; connector SDKs in Python and TypeScript; more connectors; Ossie and Cypher exports, if they are needed; and a public benchmark release.

**Exit criteria.** At least three external contributors ship connectors. The benchmark can be reproduced from a clean checkout. Cross-language contract tests pass for every published package.

## 13.6 Risks and mitigations

| Risk | Likelihood and impact | Mitigation |
|---|---|---|
| Chat extraction is too noisy to auto-accept | High; high | Per-cell calibration; audit sampling; review by default; structured sources and documents before chat |
| Reviewer fatigue | High; high | Batching by cluster; queues ranked by impact; automatic closure through supersession; a queue-growth service level |
| Connector scope grows without limit | High; medium | Out-of-process protocol; native connectors for the most important sources only |
| RDF and OWL put off developers | Medium; medium | LQ and typed SDKs first; RDF as the interchange format |
| Owning the storage layout is costly | Medium; high | SQLite and PostgreSQL do the hard work; Lattice owns only the layout |
| The Rust PDF and OCR gap is larger than expected | High; medium | Sidecar parsers; a benchmark-gated switch |
| Graph retrieval loses to flat RAG, as S7 showed | Medium; high | Quotes kept, and routing by question type; mandatory baselines |
| Inference leaks restricted facts | Medium; high | Visible-premise inference; per-scope materialization; leak-suite tests |
| Identity collapse, or a plausible but wrong claim | Medium; high | Verified anchors; abstention; reversible merges; merge-error review under load |
| Projection storage and revocation cost | Medium; medium | Bounded compartment count; measured view throughput; revocation propagation time tracked |
| Connector drift and lost deletions | Medium; medium | Schema fingerprints; source-specific snapshots; explicit gaps; tests for stale cursors and shrinking ACLs |
| Profile surprises and migration debt | Medium; medium | A manifest of supported constructs; original artifacts kept; migration reports; escalation if a competency suite cannot be expressed |
| Erasure and legal holds conflict | Medium; high | Content separated from audit metadata; operator policy certified; restore drills across an erasure and a held claim |
| Dependency licence conflicts | Medium; high | ADR-013 policy; `cargo deny` in CI; copyleft components only as optional sidecars |
| Package or crate names are taken | Medium; low | Names are free at the check ([10](10-packaging-apis-and-sdks.md), section 10.2). Decide before publishing. |
| Scope expands into an action runtime or parametric memory | High; medium | Explicit non-goals ([01](01-vision-users-and-scope.md)); changes need a new decision record |
| Model cost exceeds the budget | Medium; medium | Per-run token budgets; caching; small models for first passes; reextraction only on purpose |

## 13.7 Decisions only the project owner can make

These decisions change the design. Each is a question that needs an answer from the person who owns the project.

1. **License and business model.** The repository already carries an MIT license file. Should Apache-2.0 apply across the whole project, or should the project follow an open-core model, with commercial components for access control, single sign-on, and audit? The answer sets the crate boundaries and what must be licensed separately.
2. **First wedge and pilot.** Developer agent memory, which spreads quickly, or the enterprise multi-source layer, which sells more slowly? Or a pilot with two teams sharing a vendor-obligations ontology across chat, wiki, issues, and a contract? Each choice changes which connectors come first, and what the documentation leads with. The pilot also needs a named domain, named source systems, and the competency questions that decide success.
3. **Hosted cloud.** Will there be a hosted service? A yes brings multi-tenancy into Phase 2 and forces a choice of residency regions.
4. **Model stance.** Is a hosted language model acceptable as the default? Or must the first run be local-model-first? This sets the egress policy for the first release.
5. **Standards in the public API.** Should SPARQL and OWL be first-class in the public API, or should they stay as interchange formats behind LQ? The answer decides whether the Oxigraph projection ships in Phase 1 or Phase 2.
6. **Names.** Keep "Lattice", and publish as `lattice-ontology` on PyPI and npm, with Python import name `lattice_ontology`? Or rename before Phase 0, since the bare name is taken on PyPI, npm, and crates.io?
7. **Approvals and delegation.** Who may approve schema, mappings, and facts? What retention, erasure, and risk policy may be delegated to automation, and what must stay with a person?
8. **Scale and latency commitments.** What dataset sizes and latencies must the first release support? These figures decide how much optimization and infrastructure to pay for on day one.
