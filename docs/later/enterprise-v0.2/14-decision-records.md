# 14 · Decision records

> **Status:** draft v0.2 (2026-11-28) · nineteen records · each has context, decision, alternatives, consequences, and a condition for revisiting it.

These records explain why Lattice is built the way it is. A record stays in place when its decision is revised. The revised record says so and points to its replacement.

| ID | Decision |
|---|---|
| ADR-001 | Two canonical forms: T-box in git, A-box in a ledger; the RDF projection is derived |
| ADR-002 | An assertion-centric model; statements carry no status; belief is derived |
| ADR-003 | Append-only bitemporal history; knowledge is ordered by ledger position |
| ADR-004 | A deterministic control plane; the model proposes and never publishes |
| ADR-005 | Verbatim evidence is first-class; retrieval is hybrid and routed by question type |
| ADR-006 | Pinned module releases and SSSOM alignments; no live imports |
| ADR-007 | SQLite as the embedded default; PostgreSQL for servers; Oxigraph as a projection only |
| ADR-008 | OWL 2 RL and SHACL Core in the core; no DL reasoner in the core |
| ADR-009 | Two review paths: the schema is always human-approved; facts go through calibrated lanes |
| ADR-010 | One stable façade for every binding |
| ADR-011 | No autonomous semantic forgetting |
| ADR-012 | Authorization before retrieval and before inference |
| ADR-013 | A permissive-only licence policy for the core |
| ADR-014 | Statements are attributed; assistant output is never evidence |
| ADR-015 | Erasure by destroying per-subject keys, with a reverse-dependency purge |
| ADR-016 | Exact vector search before any approximate index |
| ADR-017 | T-box packages through OCI; A-box sharing through expiring, revocable bundles; live federation deferred |
| ADR-018 | Source authority is declared per predicate, in reviewed mappings |
| ADR-019 | Schema induction is experimental and always reviewed |

---

## ADR-001 · Two canonical forms

**Context.** Schema changes need code review. Facts arrive continuously and cannot each wait for a pull request. The two also change at very different rates and need different tooling.

**Decision.** The T-box (modules, shapes, mappings, authority ranks, and lockfiles) is canonical Turtle, SHACL, TOML, and SSSOM in git, with semantic versions. The A-box (assertions, evidence references, decisions, and releases) is canonical in an append-only, hash-chained ledger. Raw bytes are canonical in a content-addressed store. Every projection is derived.

**Alternatives rejected.** *Both lifecycles in the database*, because schema history would be invisible to code review. *Both in git*, because the A-box would be too large and changes too fast. *RDF canonical for everything, including assertions*, because closing an interval would then be an in-place edit, which breaks append-only storage at the physical level. An earlier draft made this choice, and this record replaces it.

**Consequences.** Two canonical homes must agree. The lockfile pins every snapshot to module versions, and migrations bridge the two. Projections are rebuilt and checked against the ledger in the conformance suite.

**Revisit when.** The project owner confirms that RDF interchange is needed only at export. That would not change the two-home design, but it would change how much schema work is kept in RDF.

## ADR-002 · An assertion-centric model

**Context.** Every fact needs provenance, confidence, and time. The model must also support standard interchange.

**Decision.** The model has four parts: a *statement* (a claim, with no status), an *assertion* (one source's support for it, with evidence, confidence, and valid time), *evidence* (a locator into an immutable source revision), and a derived *belief*. Terms are RDF-compatible. Export uses one named graph per assertion by default. Qualified claims use statement resources. RDF 1.2 triple terms may replace reification once they are a final standard, and that status is to be verified.

**Alternatives rejected.** *A property graph as the main model*, because it has no standard interchange and no structured provenance. *Bare triples*, because they have nowhere to put per-source evidence.

**Consequences.** Each fact takes more storage than a bare triple. The estimate is three to five times, and it must be measured. The cost buys auditability, conflict handling, and calibration.

**Revisit when.** RDF 1.2 becomes a final standard and the chosen stores support triple terms.

## ADR-003 · Append-only bitemporal history

**Context.** Current answers and historical explanations need different visibility. Facts change, and every correction must stay auditable.

**Decision.** Every change is a decision appended to the ledger. Current status is derived by applying decisions in ledger order. Valid time is a half-open interval. Knowledge is ordered by ledger position, which the system assigns, not by client-supplied timestamps. A correction closes the old knowledge and adds corrected assertions in one transaction.

**Alternatives rejected.** *Overwrite on update*, which discards history. *Hard deletes*, which lose audit trails. *Eager consolidation*, which replaces older facts with merged ones. Consolidation was the strongest opposing option in the sources. S5's appendix gives indirect, cross-system evidence against it: its append-only design reached 90.63% temporal accuracy on LOCOMO, against 75.71% for a consolidating system, though the systems differed in more than update strategy [S5].

**Consequences.** Storage grows, and queries are more complex. Corrections are reversible, and history is complete.

**Revisit when.** Measured storage or latency blocks the target workload. In that case compaction rules change, but the append-only rule stays.

## ADR-004 · A deterministic control plane

**Context.** Language models are useful but unreliable. S6 describes its model as "an unreliable, albeit useful sensor", consulted only at narrow declared points [S6].

**Decision.** A model's output is a candidate. Validation, authorization, versioning, and publication are deterministic and replayable.

**Alternatives rejected.** *Autonomous agent writes*, because a model could then publish changes that no one reviewed. *Rules-only extraction*, because rules cannot read free text at scale.

**Consequences.** More pipeline code. Failures stay bounded, and governance can be reproduced.

**Revisit when.** Never for publication. The candidate generator can change freely.

## ADR-005 · Verbatim evidence first; hybrid, routed retrieval

**Context.** S7's graph pipeline scored below a flat baseline overall, and furthest below on recalling specific earlier turns [S7]. S6 shows that typed, structured retrieval answers set, negation, and supersession questions where top-k vector retrieval does not [S6]. Its own relevance numbers were roughly equal to the vector baseline's.

**Decision.** Keep immutable raw spans. Route each question by type: typed queries for sets and negation, temporal queries for history, full-text and vector search over quotes for verbatim recall, and bounded expansion for open questions. Always compare against matched-budget raw-text baselines.

**Alternatives rejected.** *Graph-only memory*, on S7's result. *Vector-only retrieval*, which cannot answer complete-set questions.

**Consequences.** Larger indexes and a router that needs its own evaluation. Verbatim recall and structural completeness are both supported.

**Revisit when.** A benchmark on Lattice's own suites shows that one path dominates on every question class.

## ADR-006 · Pinned module releases and SSSOM alignments

**Context.** Teams evolve their modules independently. A silent change to a shared term would break other teams.

**Decision.** Modules are immutable releases. The network lockfile pins them by digest. Cross-module meaning lives in separate, reviewed alignments in SSSOM format. Equivalence is asserted only for reviewed exact matches ([05](05-ontology-network.md)).

**Alternatives rejected.** *Live imports*, which let a remote change alter a build without notice. *Equivalence by similarity*, which produces false merges. *One enterprise-wide ontology*, which forces ownership conflicts into one place.

**Consequences.** More releases and explicit migrations, and no surprise semantic changes.

**Revisit when.** Never for the pinning rule. The alignment review may be relaxed for a low-risk mapping type, once its precision has been measured.

## ADR-007 · SQLite embedded; PostgreSQL server; Oxigraph as projection only

**Context.** Developers need a single binary. Enterprises need PostgreSQL for high availability, backup, and residency. SPARQL needs a projection.

**Decision.** SQLite (through `rusqlite`, MIT) is the embedded default. PostgreSQL (through `sqlx`, Apache-2.0) is the server backend. Both run one schema and pass one conformance suite. Oxigraph (dual Apache-2.0 or MIT) serves SPARQL as a rebuildable projection and is never the source of truth. `redb` (Apache-2.0) is evaluated in Phase 0 behind the same store trait ([09](09-storage-query-and-retrieval.md), section 9.3).

**Alternatives rejected.** *redb as the default*, because it would need every index and interval query written by hand, and a second schema kept in step with PostgreSQL. It remains a candidate. *Oxigraph as the source of truth*, because it has no range-indexed time annotations for evidence-carrying assertions. *Neo4j or HelixDB as the source of truth*, because both need an external server and lack native bitemporal provenance. Both stay export targets.

**Consequences.** Two backends must be tested for equality. SQLite's interval handling is less direct than PostgreSQL's, so interval queries have to be benchmarked.

**Revisit when.** Phase 0 shows redb beating SQLite by a margin fixed before the benchmark, while passing every conformance test. Or the bundled SQLite build blocks a target platform.

## ADR-008 · OWL 2 RL and SHACL Core in the core; no DL reasoner in the core

**Context.** Predictable reasoning at scale is needed, without claiming complete description-logic reasoning.

**Decision.** OWL 2 RL is implemented as Datalog materialization. The candidate engine is `ascent` (MIT, crate 0.8.1), with a custom engine as the alternative. SHACL Core validation uses `rudof` (Apache-2.0 or MIT, crate 0.1.12) if it passes a spike, and a custom validator for the SHACL Core subset otherwise. A full DL reasoner is optional and runs as an isolated sidecar. Openllet's licence refers to AGPL-3.0 terms, so it is never bundled.

**Alternatives rejected.** *A tableau reasoner in the core*, which has exponential worst-case cost, and no mature Rust option was identified. *No reasoning at all*, which would leave consumers without the inferences they rely on.

**Consequences.** Axioms beyond the RL profile pass through unreasoned, and an export covers them for external reasoners. The RL engine and the SHACL validator are real engineering tasks, placed in Phase 0.

**Revisit when.** A customer requires DL-complete reasoning. The sidecar would then be evaluated under its own licence review.

## ADR-009 · Two review paths

**Context.** The schema needs accountable, human-reviewed change. The facts need automation, because there are too many to review by hand.

**Decision.** Every T-box change, including source mappings, needs human approval through a change proposal, which is mirrored as a git pull request. Only A-box facts can be auto-accepted, through calibrated lanes with audit sampling, a precision bound, and a pause rule ([07](07-governance-and-evolution.md), section 7.5). Deterministic application of an approved mapping produces A-box facts, which then follow the fact policy.

**Alternatives rejected.** *Full automation*, which leaves nothing accountable. *Fully manual review*, which overwhelms stewards. *Auto-accepting deterministic schema mappings*, which an earlier draft proposed. The schema defines what counts as a fact, so a mistake there reaches every fact.

**Consequences.** Calibration infrastructure is mandatory. Reviewer effort is concentrated on schema and on the uncertain facts.

**Revisit when.** Measured precision for a class of schema change supports a looser policy. That would need its own decision record.

## ADR-010 · One stable façade for every binding

**Context.** The Python and Node packages must behave identically. The internals will change.

**Decision.** `lattice-api` is the only crate that bindings depend on. PyO3 with maturin provides the Python package. napi-rs provides the Node package. A reduced `wasm-bindgen` build serves browsers. Operations are coarse, and every DTO has a JSON Schema and a protobuf message ([10](10-packaging-apis-and-sdks.md)).

**Alternatives rejected.** *UniFFI*, which is better suited to Kotlin and Swift. *A C ABI*, which puts memory safety in every binding. *WebAssembly for Node*, which lacks filesystem access and threads. *Separate engines per language*, which would drift apart.

**Consequences.** Every capability must be expressed as a coarse, versioned DTO call. Two packaging pipelines must be maintained, and they are tested against the same fixtures.

**Revisit when.** A binding cannot meet a native requirement through the façade.

## ADR-011 · No autonomous semantic forgetting

**Context.** S7's pruning removed 9.8% of nodes and 9.5% of stored bytes. Token F1 stayed unchanged, but judged correctness fell by 1.6 points, and the 95% interval includes zero [S7]. That is a cost to measure. It does not justify deleting enterprise evidence.

**Decision.** Decay may change ranking, and it is explainable and reversible. Retention may archive. Erasure follows policy alone. Centrality, access frequency, and age never delete an assertion. S7's score may act as a signal for moving data between hot and cold tiers.

**Alternatives rejected.** *Importance-based deletion*, which removes evidence on a score with no audit trail. *Keeping everything forever*, which would make retention and erasure obligations impossible to meet.

**Consequences.** Storage cost must be managed. Recall and audit are both safer.

**Revisit when.** Never for deletion without policy. Ranking and archival rules are tuned on measured data.

## ADR-012 · Authorization before retrieval and inference

**Context.** Graph expansion, embeddings, inference, counts, and caches can all leak restricted facts if authorization runs after them.

**Decision.** Authorization runs first, using Cedar policies. Inferences are computed only from premises the caller can see. A belief is computed only from visible evidence. Absence responses are normalized. Cursors, caches, and jobs are bound to the policy epoch ([11](11-security-privacy-and-compliance.md), section 11.3).

**Alternatives rejected.** *Role-only RBAC*, which leaks private-channel facts through the graph. *Post-generation redaction*, because the model has already seen the restricted content. *A copy of the graph for each audience*, which multiplies storage and drifts apart.

**Consequences.** Query planning is harder, and access-control bitmaps must be benchmarked. There are fewer side channels, and agent access meets enterprise requirements.

**Revisit when.** Never. This is a precondition for any deployment with more than one scope.

## ADR-013 · A permissive-only licence policy for the core

**Context.** The licence review found: Openllet's text refers to AGPL-3.0 terms; `horned-owl` is LGPL-3.0; Ontexus (S2) is PolyForm Noncommercial, though GitHub labels it "Other"; S7's code has no licence; MOOSE is proprietary; Apache Tika needs a JVM; and the official MCP Rust SDK is mid-transition from MIT to Apache-2.0 ([15](15-references.md)).

**Decision.** The core accepts only MIT, Apache-2.0, BSD, and ISC. Weak copyleft needs review. GPL, LGPL, AGPL, SSPL, and noncommercial licences are excluded from the core. CI enforces this with `cargo deny`. Optional components with stronger licences are separate programs, never bundled, and each needs a legal review. Tika is an optional sidecar.

**Alternatives rejected.** *Allowing LGPL dynamic linking in the core*, because static linking in Rust makes compliance difficult. *Reusing code from S2 or S7*, because of their licences.

**Consequences.** Some capabilities need Rust-native alternatives or optional sidecars. The dependency list is reviewed at each adoption.

**Revisit when.** The project owner chooses a licence for the project that changes which dependencies count as compatible. This record would then be revised.

## ADR-014 · Attribution, and assistant output is never evidence

**Context.** Chat sources mix speakers, questions, opinions, plans, and corrections. AI-assistant turns can be wrong. S7 measured lower recall on specific prior assistant turns [S7].

**Decision.** Every statement is attributed to its speaker or to the agent that produced it. Assistant-generated statements are labelled and never auto-accepted as facts. Promoting a statement to a fact requires corroboration from another source, or a steward's decision, depending on its impact ([04](04-ontology-meta-model.md), section 4.12; [06](06-ingestion-and-extraction.md), section 6.3).

**Alternatives rejected.** *Treating all chat as fact*, which would turn opinions and plans into facts. *Excluding chat sources*, which would drop a primary source for many organizations.

**Consequences.** More review for chat-derived facts. The system can say accurately who said what.

**Revisit when.** Measured precision on attributed chat claims supports a looser policy for specific fact types.

## ADR-015 · Erasure by destroying per-subject keys

**Context.** Legal erasure must work on an append-only ledger, in caches, and in backups. Deleting rows in place would break the ledger's guarantees.

**Decision.** Each data subject's quotes and literals are encrypted under that subject's key. Erasure destroys the key and records a content-free tombstone. A reverse-dependency index finds and purges every derived copy: embeddings, caches, derived assertions, and affected exports. Backups are encrypted under scoped keys, and restore applies pending erasure before it opens ([11](11-security-privacy-and-compliance.md), section 11.5).

**Alternatives rejected.** *Update in place*, which breaks append-only storage. *Hard deletes*, which break the ledger and miss backups.

**Consequences.** Per-subject keys must exist from day one. Mixed-subject content needs one key per subject it names, and documented limits remain for copies disclosed outside the system.

**Revisit when.** A legal review finds that the subject-level model does not match a jurisdiction's requirements.

## ADR-016 · Exact vector search before any approximate index

**Context.** Approximate indexes add error and operational complexity. Authorized candidate sets are usually small.

**Decision.** Exact cosine similarity runs over bounded, authorized candidate sets. An approximate index is added only if a measured exact-search p95 misses its target at representative scale. Embeddings are tagged with their model version, and vectors from different versions are never compared ([09](09-storage-query-and-retrieval.md), section 9.9).

**Alternatives rejected.** *An approximate index from the start*, which adds error before the need is shown.

**Consequences.** Simpler correctness. Exact search may become the bottleneck at large scale, and that is what the benchmark will show.

**Revisit when.** A measured exact-search p95 misses its target at representative scale.

## ADR-017 · Distribution: OCI for T-box, expiring bundles for A-box, live federation deferred

**Context.** Organizations need to share schema and approved facts without giving up control of either.

**Decision.** T-box packages are signed `.lxpkg` artifacts in OCI registries, which enterprises can already run and mirror. A-box sharing uses signed, allowlisted, expiring, revocable bundles of approved facts, each stating its scope and freshness. Live federation is deferred. Transitive joins across tenants are off by default ([05](05-ontology-network.md), section 5.6).

**Alternatives rejected.** *Live federation by default*, which requires cross-region delegation and partial-answer behaviour that are not yet designed. *A bespoke registry*, which duplicates OCI.

**Consequences.** Some answers reflect distribution lag. Recipients must verify signatures and expiries.

**Revisit when.** Demand for live federation is measured, and delegation semantics are secured.

## ADR-018 · Source authority declared per predicate, in reviewed mappings

**Context.** Sources disagree. A signed contract, a Jira ticket, and a Slack message can each give a different value for the same slot.

**Decision.** Authority ranks are declared per predicate and scope, in the L4 mappings, and reviewed like any T-box change. Contracts govern legal terms. The service catalogue governs ownership. A model's confidence never overrides a rank ([04](04-ontology-meta-model.md), section 4.6).

**Alternatives rejected.** *Ranking by recency*, which lets a later Slack message override a signed contract. *Ranking by model confidence*, which the calibration evidence does not support.

**Consequences.** Rankings must be maintained by people. Ties go to review.

**Revisit when.** Calibrated evidence shows that a source type is reliably over- or under-trusted.

## ADR-019 · Schema induction is experimental and always reviewed

**Context.** Automatic schema growth is attractive, and none of the seven papers measures it [S4][S5][S6][S7][S8][S9][S10].

**Decision.** Recurring unmapped predicates and types become change proposals, and only if they appear at least 20 times across at least three independent source lineages. Each proposal is tested on frozen data before it is opened. Nothing is added automatically. The feature is labelled experimental until the LX-Induce benchmark exists ([06](06-ingestion-and-extraction.md), section 6.14).

**Alternatives rejected.** *Automatic induction*, which has no measured quality. *Dropping induction*, which would leave real schema pressure unaddressed.

**Consequences.** Review effort for induced terms. The benchmark is needed before the feature leaves experimental status.

**Revisit when.** LX-Induce reports acceptable precision and recall on withheld terms.
