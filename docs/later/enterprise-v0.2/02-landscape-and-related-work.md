# 02 · Landscape and related work

> **Status:** draft v0.1 (2026-11-28) · blueprint only, no code

This document places Lattice against the ten sources the project was asked to study: three repositories and seven arXiv papers. Each source has a tag, [S1] to [S10], used throughout the blueprint.

Every claim about a source carries one of two labels:

- **verified**: checked by us in the source's README, abstract, or section text.
- **reported**: a number or claim the source makes about itself, which we have not reproduced.

## 2.1 The sources

| Tag | Source | Kind | Last update / version | License | Main language(s) |
|---|---|---|---|---|---|
| S1 | NVIDIA Auto Ontology, `github.com/NVIDIA/auto-ontology` | Repository | updated 2026-11-27 | Apache-2.0 | Python; Next.js UI |
| S2 | Ontexus, `github.com/jingw2/ontexus` | Repository | updated 2026-11-27 | PolyForm Noncommercial 1.0.0 | Python; React |
| S3 | Helix Foundry, `github.com/HelixDB/helix-foundry` | Repository | updated 2026-11-27 | Apache-2.0 | Go; TypeScript. Its storage engine, HelixDB core, is Rust (`github.com/HelixDB/helix-db`, Apache-2.0) |
| S4 | arXiv:2609.10413, *Fortunate Recall: Ontology-Driven Memory Lifecycle Management for Persistent Coherence in LLMs* | Paper | 2026-09-09 (v1) | n/a | n/a |
| S5 | arXiv:2604.14362, *APEX-MEM: Agentic Semi-Structured Memory with Temporal Reasoning for Long-Term Conversational AI* | Paper | 2026-04-15 (v1) | n/a | n/a |
| S6 | arXiv:2608.13662, *Ontology-Grounded Project Memory for Coding Agents* (MOOSEDev) | Paper | 2026-08-13 (v1) | n/a | n/a |
| S7 | arXiv:2608.28978, *Selective Forgetting: A Graph-Based Memory Framework for Long-Term LLM Agents* | Paper | 2026-08-29 (v1) | n/a | n/a |
| S8 | arXiv:2505.06328, *A Grounded Memory System For Smart Personal Assistants* | Paper | 2025-05-09 (v1) | n/a | n/a |
| S9 | arXiv:2507.03724, *MemOS: A Memory OS for AI System* | Paper | 2025-07-04 (v4) | n/a | n/a |
| S10 | arXiv:2605.15156, *MeMo: Memory as a Model* | Paper | 2026-05-14 (v2) | n/a | n/a |

Repository metadata comes from the GitHub API. Paper dates come from the arXiv API.

## 2.2 Three repositories, three centers of gravity

**S1 is an analytics semantic layer.** It builds an ontology from database metadata (tables, columns, keys, views, query history, sampled values) so that text-to-SQL agents can resolve business terms to tables, joins, and reviewed SQL. Its eleven listed sources are all SQL engines; it has no document or chat connector. Experts certify each element before agents rely on it. *verified.* The README claims first place on the BIRD-Interact and BEAVER leaderboards. *reported.*

**S2 is an object platform modeled on Palantir Foundry.** Its vocabulary is object types, link types, logic rules, and actions, built from curated datasets through a visual pipeline. Its LLM path extracts a graph from uploaded documents in one run. Its agent runtime includes approval flows and a reconciliation step for side effects whose outcome is unknown. *verified.*

**S3 is the closest to the brief.** It connects SQL databases, SaaS tools (including Slack, Notion, GitHub, Linear, and a meeting-notes app), and documents. An agent drafts an ontology, a person reviews and versions it, and the result loads into HelixDB as one graph. Every value traces back to a database row or to a quote in a document, and values that documents disagree on wait for human review. *verified.*

Three consequences for Lattice:

1. **Chat is only partly covered.** S3 treats Slack and meeting notes as connector sources. No reviewed source treats conversation logs as a first-class input with speakers, turns, and timestamps. The memory papers do.
2. **Rust is not crowded at the ontology layer.** The only Rust in these stacks is HelixDB's core, which its repository describes as "an OLTP graph database with native vector and full-text search built in Rust on Object Storage." *verified.* Foundry's backend is Go, and S1 and S2 are Python. The performance case for a Rust core still has to be shown with benchmarks; this document does not establish it.
3. **HelixDB is a possible storage backend.** It is Apache-2.0 and written in Rust. Whether Lattice builds its own store or targets HelixDB is an open decision, covered in [09-storage-query-and-retrieval.md](09-storage-query-and-retrieval.md).

## 2.3 Seven papers, one shared direction

All seven papers are about memory for LLM agents. Six build that memory on a graph, a typed ontology, or typed records. The seventh (S10) encodes memory in model weights. Four findings recur.

**Finding 1: how a fact changes over time should decide how it is stored and retired.** S4 classifies each extracted fact into one of "10+1 behavioral categories" by how it changes over time, not by its cognitive type. The category sets the decay rate, the supersession rule, expiry, and retrieval routing. *verified: section 3.1.* S6 keeps lifecycle status, provenance, and supersession links on every typed record. *verified: abstract.* S5 stores conversation facts append-only and resolves conflicts at retrieval time. *verified: abstract.*

**Finding 2: vector top-k retrieval fails on set-complete, negation, and supersession questions.** S6 reports that its typed records return 0.98 to 1.00 of the expected answer sets on those question types, against 6% to 27% for a production vector-memory baseline, over 835 typed records. *reported.* Per task class, the typed graph scores 1.00, 0.98, and 0.98 on set completeness, negation, and supersession traversal. The mem0 baseline scores 0.18, 0.06, and 0.27, and a flat document search scores 0.08, 0.00, and 0.12. *verified in the full text.* The mem0 baseline holds 553 memories built from the same material, against the typed graph's 835 records, so the comparison is not a matched store size. The same paper reports equal relevance recall and token cost, so the gain is specific to those question types.

**Finding 3: decomposing text into entities can discard the surface form that questions need.** S7 builds a knowledge graph from every conversational turn. Overall it does not beat a flat vector baseline (token F1 0.417 vs 0.468; paired-bootstrap Δ −0.050, 95% CI [−0.085, −0.016]). The gap is largest when a question asks for a specific earlier assistant turn; judged correctness drops from 0.911 to 0.607. The authors attribute this to entity decomposition discarding wording. Their forgetting module removes 9.8% of nodes and 9.5% of stored bytes with token F1 unchanged (+0.001). *reported.* S7 also states that a single small extractor and a single benchmark limit how far the result generalizes. *verified.*

**Finding 4: keep the LLM at the edges, and make the policies deterministic.** S4 applies lifecycle policies "as deterministic functions over LLM-extracted metadata." *verified: abstract.* Its ablation credits the typed layer with lower confabulation (12.0% vs 24.2%, p < 0.001), while generic lifecycle metadata carries the correctness gain. *reported.* S9 treats memory as a managed resource and builds its unit, the MemCube, around content plus metadata such as provenance and versioning. *verified: abstract.*

Two papers sit outside Lattice's design space. S10 encodes new knowledge into a separate memory model while the LLM's weights stay fixed. *verified: abstract.* S9 includes parameter-level memory as one of its memory types. *verified: abstract.* We treat both as adjacent, not as inputs to v1.

## 2.4 Verdicts

*Adopt* means the idea goes into the design. *Adapt* means it goes in with changes. *Avoid* means it is a documented anti-pattern for Lattice.

| Tag | Adopt | Adapt | Avoid |
|---|---|---|---|
| S1 | Expert certification as an explicit state. `check_answerable` before answering, with a coverage score. Reviewed SQL reused as named metrics. Apache Ossie export. | Catalog-first generation, extended with document and chat extraction and span-level provenance. | Unauthenticated internal ingest endpoints. Trusting a forwarded identity header. Regenerating over human edits without field ownership (its README says each compilation re-selects join keys). |
| S2 | Draft → review → publish for rules and actions. Reconciliation for side effects with unknown outcomes, never auto-replayed. Quality-scored curated datasets. Link inference by foreign key, value normalization (`SUP-001` ↔ `SUP001`), and alternate keys. | Its object / link / action vocabulary, mapped to classes, properties, and actions in Lattice's meta-model. | Its PolyForm license for any code. Default admin credentials (`admin / admin123` in its quickstart). Unbounded parallel LLM extraction (its README reports out-of-memory failures and defaults to serial extraction). |
| S3 | Value-level provenance (row or quote). Conflicting values held for review, not silently resolved. Incremental change-data-capture sync. Connector secrets sealed per connector. One-command local start with guidance on destructive resets. | Numbered sources on every answer, generalized into a citation contract. | Telemetry on by default (it is opt-out). A no-sign-in mode where the only boundary is the localhost port binding. |
| S4 | Lifecycle policy chosen by temporal behavior. Deterministic policies over LLM-extracted metadata. Pre-registered ablations. | Its 10+1 categories as a starting set for Lattice's lifecycle classes, to be validated on our own data. | Taking its self-authored LifecycleBench as independent evidence. |
| S5 | Append-only event storage. Retrieval-time conflict resolution. Schema-inspection tools for agents. | Its "GraphSQL" tool, rebuilt as a read-only, restricted query language. | Unrestricted SQL over the graph store. |
| S6 | Supersession links and lifecycle status on every record. MCP exposure of the memory. | Its record types (decision, lesson, constraint, rationale) as a template for project memory. | Depending on its proprietary MOOSE engine. Generalizing from one corpus. |
| S7 | A small fixed starter label set (its nine labels). Importance scoring for forgetting, with its cost measured. Edge attributes in place of extra nodes. | Two-hop subgraph retrieval, combined with vector search. | Graph-only retrieval. Discarding the verbatim text of turns. |
| S8 | Graph plus vector dual index. Graph query generation for question answering. "Memory notes" as the unit of memory. | Vision-language perception (captioning, entity disambiguation) as a later connector. | Taking its single worked example as evidence of accuracy. |
| S9 | A unit that carries content with provenance and versioning (MemCube). Composable, migratable memories. | Memory tiers as storage policies (hot and cold). | Parameter-level memory in v1. |
| S10 | (none) | (none) | Out of scope for v1. A possible future export target. |

## 2.5 The white space

No reviewed source combines the six items below. This check rests on the READMEs and abstracts, not on full repositories or papers, so each item must be re-checked before Lattice makes public claims.

1. **One pipeline over SQL, documents, chats, and SaaS, with provenance on every assertion.** S3 is closest. S1 has no document or chat connector. S2 is built around files and databases.
2. **An ontology lifecycle with semantic diffs, review policies, migrations, and deprecation.** S1 has certification, S2 has draft, review, and publish, and S3 has versions. None describes semantic diffs or migrations in its README.
3. **A bitemporal fact store with supersession and lifecycle policies.** S4, S6, and S7 show the need. None of the three repositories documents bitemporal queries.
4. **An ontology network of several versioned modules linked by pinned imports and mappings.** As the READMEs describe them, the repositories produce one ontology per project or one graph per load. None describes modules that import one another.
5. **A Rust core with Python and npm bindings, usable embedded and offline.** The only Rust here is HelixDB's database core, not an ontology toolkit.
6. **Standards-based interchange.** S1 exports Apache Ossie YAML. S2 exports Turtle, JSON, YAML, CSV, and HTML. Neither README mentions OWL, SHACL, SKOS, or PROV-O.

## 2.6 What Lattice inherits from the landscape

- **Self-reported numbers.** The leaderboard badges in S1 and every quantitative claim in S4 to S7 and S9 are the authors' own. We have not reproduced them. [08-validation-and-evaluation.md](08-validation-and-evaluation.md) defines how Lattice will test comparable claims.
- **License.** S2 is licensed under PolyForm Noncommercial 1.0.0, which requires a separate commercial license from its copyright holder. GitHub's metadata labels it "Other." Its ideas can inform the design; no code may be copied. S7's code repository has no licence at all, so it is not reused either. MOOSE, the engine behind S6, is proprietary, so only the patterns from S6 are used.
- **Documented security gaps.** S1's README states that its ingestion endpoints have no authentication of their own and that its API trusts a forwarded user header. S2's quickstart uses default admin credentials. Lattice must not repeat either pattern.
- **Language of documentation.** S2's architecture guide (`ONTOLOGY.md`, 2,727 lines) is written in Chinese. Lattice's documentation is English first.

- **Inconsistent figures.** S5's Table 10 gives a mean of 81,604 tokens per query. A figure of about 30,000 tokens, from its cost appendix, could not be reconciled with it in the text reviewed. Only the table figure is cited.
- **Internal numeric mismatches.** S9 lists five lifecycle states in one section and four in another. S10 gives two different synthesis step counts, and two different MuSiQue scores. Figures from those papers are cited only where the text was checked.

## 2.7 What we did not verify

- We did not run any of the three repositories and did not reproduce any benchmark.
- For the papers, we read all seven abstracts, all seven section outlines, and the ontology or schema sections of S4, S5, and S7. We have not read the experimental sections or appendices in full. Numbers attributed to S4 to S7 and S9 remain *reported* until someone reproduces them.
