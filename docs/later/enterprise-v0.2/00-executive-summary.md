# 00 · Executive summary

> **Status:** draft v0.2 (2026-11-28) · merged from three independent drafts · blueprint only · no code yet

## What Lattice is

Lattice is an embeddable ontology engineering and maintenance system, written in Rust, for developers and enterprises. It turns chats, documents, and integrations into a network of ontology modules and a populated set of facts. Each fact is attributed to its source, tied to evidence, and given a validity period. The schema changes only through reviewed proposals. Facts are accepted under calibrated policy. Consumers query the network through SPARQL, a typed query language, the CLI, HTTP and gRPC, Python, Node, and MCP. Authorization runs before any retrieval or inference.

The project's own tagline, "peak ontology", describes the aim: shared meaning that can be operated, versioned, and audited, not just stored.

## The core bet

An organization's ontology should be treated like source code. It is modular, versioned, reviewed, tested, and integrated continuously. The difference is that most of the candidate changes are proposed by machines that read the organization's conversations, documents, and systems. Three ideas follow from that:

- **Schema and facts have separate lifecycles.** The schema changes through reviewed proposals in git. Facts arrive continuously, and they are accepted under calibrated, sampled policy in an append-only ledger.
- **Every fact is attributed, evidenced, and time-scoped.** Nothing is overwritten. A new value closes the old one, and retraction is a new record.
- **Language models propose and never publish.** A model's output is a candidate. Deterministic code validates it, authorizes it, versions it, and publishes it.

## The decisions that shape everything

The full records are in [14](14-decision-records.md), which holds nineteen of them.

1. **Two canonical homes** ([ADR-001](14-decision-records.md)). The schema is Turtle and SHACL in git. The facts are a hash-chained ledger. Oxigraph and the search indexes are derived projections.
2. **Assertions, not triples** ([ADR-002](14-decision-records.md)). A fact is an assertion, backed by evidence, with confidence and validity. Belief is a derived summary, and it is not a probability unless it has been validated.
3. **Append-only, bitemporal history** ([ADR-003](14-decision-records.md)). Knowledge is ordered by ledger position, not by client timestamps.
4. **Deterministic control plane** ([ADR-004](14-decision-records.md)). Models propose. Code decides.
5. **Verbatim evidence kept, with hybrid retrieval** ([ADR-005](14-decision-records.md)). Each question type is routed to the method that suits it, and a raw-text baseline is always measured.
6. **Pinned releases, reviewed alignments** ([ADR-006](14-decision-records.md)). No live imports. No equivalence by similarity.
7. **SQLite for embedded use, PostgreSQL for servers** ([ADR-007](14-decision-records.md)). Oxigraph serves SPARQL only as a projection.
8. **OWL 2 RL and SHACL Core in the core; no DL reasoner** ([ADR-008](14-decision-records.md)).
9. **The schema is always human-approved; facts use calibrated lanes** ([ADR-009](14-decision-records.md)).
10. **One stable façade for every binding** ([ADR-010](14-decision-records.md)).
11. **Authorization before retrieval and before inference** ([ADR-012](14-decision-records.md)). Cedar policies. Inferences only from visible premises.
12. **Erasure by destroying per-subject keys** ([ADR-015](14-decision-records.md)). This keeps the ledger append-only.
13. **Permissive-only licences in the core** ([ADR-013](14-decision-records.md)).

## What the research says

Full analysis is in [02](02-landscape-and-related-work.md).

- All seven papers (S4 to S10) are about memory for LLMs and agents. None is about ontology construction, and none measures schema induction. Their mechanisms transfer. Their benchmark numbers are evidence only for their own settings.
- Two results matter most, and both are self-reported. S7 found that its graph pipeline scored below a flat baseline overall, and furthest below on recalling specific earlier turns. S6 found that its typed records answered set, negation, and supersession questions where top-k vector retrieval did not. S6's own relevance numbers were roughly equal to the vector baseline's.
- The three repositories cover different ground. NVIDIA's Auto Ontology builds a semantic layer from database metadata, for text-to-SQL. HelixDB's Foundry builds one graph from company data, with incremental sync and cited answers. Ontexus is an object platform under a noncommercial licence, so its code cannot be reused.
- The only Rust precedent among these sources is HelixDB's database core. Whether a Rust core is faster for this workload has not been tested.

## What was verified

- Claims about the papers were checked against their full text. Checked items include S6's token costs, class counts, and per-task breakdown; S9's inconsistent list of lifecycle states; S10's efficiency figures; S4's statement that human validation has not yet been run, and its "retraction is not deletion" argument; and S7's interference explanation.
- Components the blueprint depends on were checked for licence and maturity ([15](15-references.md)). Three need action: Openllet's text refers to AGPL-3.0 terms, `horned-owl` is LGPL-3.0, and Apache Tika needs a JVM.
- Package and crate names were checked on crates.io, PyPI, and npm. The bare name `lattice` is taken on all three. `lattice-ontology` is free on all three.

## What is not yet known

- Whether the SQLite-based ledger, the projections, and the OWL RL engine meet the target scale. Phase 0 tests this.
- Whether extraction is accurate on real chats and documents. No such benchmark exists, so no accuracy figure is claimed.
- Whether auto-accept thresholds can be measured precisely enough to be useful. The gates are designed, but they are untested.
- Whether schema induction works at all. No source measures it.

## Decisions needed from the project owner

These are listed in [13](13-roadmap-risks-and-open-questions.md), section 13.7:

1. Licence and business model: Apache-2.0 throughout, or an open-core split?
2. The first wedge and a named pilot, with its sources and competency questions.
3. Whether a hosted cloud is planned, which decides when multi-tenancy and residency arrive.
4. Whether a hosted model is acceptable by default, or the first run must be local-model-first.
5. Whether SPARQL and OWL are first-class in the public API, or interchange formats behind the typed query language.
6. The project name and package names.
7. Who may approve schema and facts, and what can be delegated to automation.
8. The dataset sizes and latencies the first release must support.

## Next steps

Phase 0 builds the ledger, the schema pipeline, and the conformance suite. It also runs seven spikes, each ending in a go or no-go decision: the embedded store, the OWL RL engine, the SHACL engine, the projection, PDF parsing, the model contract, and Cedar integration. Nothing in `web/` starts until the project owner decides its scope.
