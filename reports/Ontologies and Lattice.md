# Ontologies and Lattice

**Research report · 2026-12-10 · research and synthesis by Kimi K3.1 Pro**

## Executive summary

An ontology is an explicit, shared model of a domain: the kinds of things that matter, what they mean, their properties and relationships, and, when required, logical axioms that support inference. It is not automatically a graph database, a collection of extracted entities, a schema, or an AI memory. Different applications need different points on that spectrum.

Palantir's Foundry Ontology is best understood as a **governed operational layer**, not merely a formal ontology. It combines semantic objects/properties/links with actions, functions, security, writeback, applications and change management. AIP adds model-powered agents, typed session state, evaluation and observability. Its lesson for Lattice is the coherence of the operational contract—not that Lattice should recreate an enterprise control plane.

`fabio-rovai/open-ontologies` is now a substantial Rust RDF/OWL engine with CLI, MCP, SPARQL, SHACL, native reasoning, lifecycle operations and Lean-checked certificate paths. It directly contradicts the previous blueprint's “Rust is not crowded” assumption. Its own trusted-computing-base documentation is also a model of honest limits: certificates cover recorded derivations under explicit assumptions, not the whole engine or reasoner completeness.

Lattice should not compete with either by accumulating features. Its strongest thesis is:

> **Lattice turns a small, readable YAML domain model into validated records and portable schemas, types and documentation—locally, with optional evidence-reviewed drafting.**

The boundary is equally important: **author and validate; do not reason over the world or run the enterprise.** Lattice should integrate with external reasoners and operational systems rather than embed them.

## 1. Research method and evidence limits

Research covered:

- W3C RDF/RDFS/OWL 2, SKOS, SHACL, SPARQL, JSON-LD and PROV-O documentation.
- Official Palantir documentation for the Ontology, actions, object permissioning, edits, branching, OSDK, SuperRepo, AIP, Agent Stack, Evals, observability and ontology-augmented generation.
- Source files and primary documentation for Open Ontologies, NVIDIA Auto Ontology, Ontexus and HelixDB Foundry.
- Full PDF text of all seven previously supplied arXiv papers, emphasizing method, baselines, evaluation and limitations.
- Lattice's current README, blueprint, Rust manifests/core, examples and test inventory.

No repository was executed and no third-party benchmark was reproduced. Repository capabilities are source-verified, while performance and evaluation numbers are author-reported. Lattice status is based on the checkout, not a claim that remote CI is currently green. The detailed evidence notes are in `research_notes/Ontologies and Lattice Codex/`.

## 2. Ontologies from first principles

### 2.1 The practical definition

W3C's OWL 2 Primer describes an ontology as a computational artifact of precise descriptive statements about a domain. Those statements define terms and relationships to reduce human ambiguity and make software behavior consistent. OWL adds formal semantics so tools can derive implicit knowledge and test consistency.

For product design, the essential questions are:

1. What things exist in this domain?
2. What makes one thing different from another?
3. What facts can each thing carry?
4. How can things relate?
5. Which statements are constraints on data, and which are axioms that support inference?
6. What questions should the model answer, and when should it abstain?

A lightweight class/attribute/relation model can be an ontology without being a description-logic knowledge base. The product must state which meaning it supports rather than relying on the word “ontology” as a feature claim.

### 2.2 Neighboring artifacts

- A **controlled vocabulary** standardizes names.
- A **taxonomy** organizes broader/narrower categories, often informally.
- A **thesaurus** organizes preferred/alternative labels and associations for discovery.
- An **ER/conceptual model** describes system entities and relationships.
- A **schema** prescribes valid data, commonly under closed-world application rules.
- A **formal ontology** states machine-interpretable axioms with explicit semantics.
- A **knowledge graph** stores connected instance facts, with or without a formal ontology.
- A **digital twin** represents and operates a real system through state and behavior.
- A **semantic layer** maps business concepts and metrics to physical data for applications and analytics.

These can compose, but one does not imply another. An LLM entity extraction is not automatically an ontology; a graph store is not automatically a knowledge graph with shared meaning; JSON Schema is not an OWL ontology.

### 2.3 TBox, ABox and semantics

The **TBox** defines general terminology and axioms; the **ABox** contains facts about individuals. Lattice's YAML is TBox-like and its JSONL records are ABox-like.

Attributes connect an entity to a literal; relations connect entities. Relations with their own metadata generally need an intermediate entity. Stable identity requires more than a label: RDF uses IRIs, and OWL does not assume different names mean different individuals.

An **axiom** supports inference. A **constraint** judges conformance. OWL domain/range declarations can infer unintended types rather than reject a record. SHACL validates RDF graphs against shapes. JSON Schema validates JSON-shaped application data. These are different jobs.

Under the **open-world assumption**, a missing fact is unknown, not false. Under common application **closed-world validation**, a missing required field is invalid. Classical OWL entailment is monotonic; supersession, last-write-wins and deletion are application policies, not OWL behavior.

### 2.4 Standards map

| Standard | Job |
|---|---|
| RDF | Graph data model using subject–predicate–object statements |
| RDFS | Classes, properties, hierarchy, domain/range and simple entailment |
| OWL 2 | Formal classes, properties, individuals and logical axioms |
| SKOS | Taxonomies, thesauri and other knowledge organization systems |
| SHACL | Shapes and constraints for validating RDF data graphs |
| SPARQL | Query and graph-pattern matching over RDF datasets |
| JSON-LD | JSON-based Linked Data serialization |
| PROV-O | Provenance entities, activities, agents and relationships |

As of the research date, RDF 1.2 Concepts is a Candidate Recommendation Draft and SPARQL 1.2 Query is a Working Draft. Lattice should target the stable RDF/SPARQL 1.1 ecosystem unless a tested requirement says otherwise.

### 2.5 Engineering method

A sound ontology workflow starts with **competency questions**, not features. It chooses validation versus inference per task, reuses stable vocabularies, separates identity from labels, defines ownership and deprecation, keeps modules small, reviews change impact, and evaluates against simpler alternatives.

An exact source quote proves presence, not correct interpretation. Provenance improves reviewability but does not make a statement true. Human approval is meaningful only when the reviewer can inspect evidence and change the proposal.

## 3. Palantir Foundry Ontology and AIP

### 3.1 Operational semantics and kinetics

Palantir defines the Ontology as an operational layer over integrated datasets, virtual tables and models. Semantic elements are object types, properties and link types; kinetic elements are actions, functions and dynamic security. Interfaces describe shared object shapes and capabilities.

Action types define a transaction over one or more objects, properties or links, with parameters, validation/rules and side effects. Functions implement business logic. The same object/action model feeds Foundry applications and generated TypeScript, Python and Java SDKs.

This is not primarily an OWL reasoning system. Its distinctive feature is the governed connection between business meaning and controlled change.

### 3.2 Data, edits and governance

Actions update indexed views and are persistently reconciled through managed writeback pipelines. The documentation distinguishes durable source datasets, user edits, materialized views and conflict-resolution strategies. Consistency guarantees are explicitly bounded rather than universal.

Permissions distinguish ontology resources from object/link data. Global Branching adds isolated development, protected resources, proposals, reviews, rebasing and merge checks. OSDK access uses scoped tokens, but read-time controls do not automatically secure downstream payloads.

SuperRepo, currently Beta, adds TypeScript Ontology-as-code, local embedded preview, generated OSDK types, reproducible artifacts, CI and deployment. This strongly validates Lattice's code-generation and reviewable-package instincts at a smaller scale.

### 3.3 AIP

AIP adds agents and workflows over the Ontology. Agent Stack represents work as sessions with typed context items, events and state transitions, preserving review and execution history. AIP Evals supports test cases, expected outputs, evaluation functions, model/target comparisons and variance analysis. Observability includes execution history, traces, logs, metrics and token usage where permitted.

Palantir's own retrieval guidance starts with simple retrieval—or no search when context fits—before HyDE, query augmentation or hybrid fusion. That supports Lattice's baseline-first evaluation posture.

### 3.4 Lattice implications

Adopt typed generation, explicit semantic contracts, reviewable changes, evaluation suites and transparent evidence. Defer hosted writeback, distributed transactions, granular security, autonomous side effects, a Marketplace and a general agent runtime. Do not import Foundry's action vocabulary without its execution and governance semantics.

## 4. Open Ontologies

Open Ontologies 2.1.0 is a Rust 2024, Rust-1.89+, MIT-licensed engine with RDF/OWL building, querying and reasoning, SHACL and SPARQL, a CLI and MCP server. Source inspection confirms modules and commands for:

- RDF/OWL load/save/query/diff/lint/convert and structured-data ingestion.
- RDFS, OWL-RL variants and native SHIQ tableaux reasoning.
- SHACL validation, finite-model and external-prover paths.
- Alignment/crosswalks, temporal/truth maintenance, derivation provenance and justification.
- Change plan/apply/lock/drift/monitor/lineage, versions and rollback.
- Optional PostgreSQL/DuckDB, local ONNX embeddings, WASM plugins and Studio/agent transports.

It uses Oxigraph for graphs, SQLite for state, and a patched Oxigraph fork pinned by revision. Its native model is RDF/OWL rather than a simple custom YAML language.

Its Lean certificate approach separates an untrusted producer from a small independent checker. The project's own TCB document is explicit that this does **not** verify the whole engine. The checker sees files rather than the store/execution; recorded-step soundness is not completeness; SHIQ positive model certificates do not give the same guarantee for every unsatisfiability answer; the Rust SHACL validator is measured, not proved; and much of the application remains outside the verified boundary.

### Lattice implications

Open Ontologies already covers the full Rust formal-engine direction. Lattice should preserve its readable authoring and code-generation niche and offer an external-reasoner workflow. It should adopt Open Ontologies' disciplined distinction between measured, inferred, validated, certified and unknown, not its feature surface.

## 5. Earlier sources reassessed

### NVIDIA Auto Ontology

Auto Ontology drafts a database semantic layer from catalogs, sampled values and query history. It maps terms to physical columns and joins, stores reviewed SQL metrics and lineage, supports expert certification, imports/exports Apache Ossie YAML and exposes read-only MCP tools. Inferred foreign keys are checked against data. Its answering loop bounds tool use and validates SQL names and retrieved tables.

Its best ideas are certification, answerability/abstention, named calculations and with/without-ontology evaluation of accuracy and cost. The connector inventory has expanded since the earlier blueprint, but the product remains analytics/SQL-first rather than a general document ontology workbench.

### Ontexus

Ontexus provides curated pipeline mapping and one-shot LLM extraction, with entities, links, rules and executable actions. It adds curated-data approval, rule/action draft-review-publish, a graph UI and action approval/reconciliation.

The durable lessons are curated inputs, explicit review and never replaying an action with unknown outcome. These are later operational concerns. Its PolyForm Noncommercial license means no code should be copied.

### HelixDB Foundry

Helix Foundry drafts ontologies over databases, SaaS tools and documents, loads reviewed versions into HelixDB, preserves row/quote provenance, holds conflicting values for review and cites sources in answers. It is a substantial Go/Next.js platform, not a lightweight embeddable toolkit. Local single-user security and opt-out telemetry should not displace Lattice's no-account/no-telemetry posture.

### Seven arXiv papers

All seven address agent memory or knowledge integration, not ontology authoring methodology.

- **Fortunate Recall:** deterministic lifecycle policies over extracted metadata are useful; its ablation assigns the correctness gain to generic lifecycle metadata, not the behavioral ontology itself. Human validation is absent.
- **APEX-MEM:** append-only temporal facts with evidence and read-only structured query tools are useful patterns; reported QA scores do not measure ontology-authoring quality.
- **MOOSEDev:** small OWL/SHACL models outperform vector retrieval on set-completeness, negation and supersession in one corpus, while ordinary relevance is broadly comparable. Structure helps specific query types and capture discipline is costly.
- **Selective Forgetting:** the graph loses to flat retrieval overall and sharply on prior-assistant-turn recall. Preserve verbatim text and use plain baselines.
- **Grounded Memory System:** graph + vector + textual MemoryNotes can coexist; the worked example is not accuracy evidence.
- **MemOS:** content with provenance/version/governance metadata is a useful unit boundary; activation/parameter memory is out of scope.
- **MeMo:** model-weight memory has training/capacity/provenance costs and is not relevant to Lattice's current core.

The shared verdict is to adopt evidence, review, abstention, read-only queries and measured baselines—not agent-memory infrastructure.

## 6. What Lattice is today

The checkout contains:

- A bounded YAML parser and friendly schema diagnostics.
- Classes, attributes, relations, enums, inheritance, abstract classes and simple constraints.
- Editing, diff and six exports: OWL/Turtle, SHACL, JSON Schema, Python, TypeScript and Markdown.
- Append-only per-class JSONL records, validation, imports, filtering/follow/as-of query and confirmed forgetting.
- Local/export/Git/PDF ingestion and heuristic/Ollama/OpenAI-compatible drafting with exact quote verification, support counts and review.
- Rust core with thin Python and Node bindings.

Packages remain unpublished. Package resolution, plugins, SQLite, SPARQL and LinkML are not implemented. Phase 2 features exist, but their exit evaluations remain open. Remote CI, human usability and drafting-quality claims remain unproven.

Semantically, Lattice is a **schema-first ontology toolkit** with closed-world application validation and exports to formal/interchange targets. It is not a full OWL editor, reasoner, graph database, enterprise operational layer or agent-memory OS. Each export is a projection with documented limitations, not a lossless round trip.

## 7. What Lattice should become

### Product thesis

**A small local tool that turns readable domain models into validated records and portable application/ontology artifacts, with optional evidence-reviewed drafting.**

### Decision outcomes

| Area | Decision |
|---|---|
| Local-first YAML | Keep |
| Custom small meta-model | Keep for now; add LinkML export later |
| Closed-world validation + OWL/SHACL exports | Keep and explain the semantic contract |
| Full embedded OWL reasoning | Reject; integrate externally |
| JSONL records | Keep for current scale; SQLite only on measured need |
| Optional AI with exact quotes and review | Keep and evaluate correctness/effort |
| Rust core + thin bindings | Keep |
| Package-based reuse | Implement before more integrations |
| MCP | Later, read-only and task-specific |
| Actions/enterprise/agent memory | Defer or exclude |

### Roadmap

**Now—clarify and prove:**

- Publish the semantic contract and correct broad landscape claims.
- Finish registry releases, OS-matrix installation and first-time-user tests.
- Add executable competency questions to examples.
- Run the three-domain drafting evaluation against heuristic and hand-authored baselines.

**Next—ontology reuse:**

- Implement pinned imports, stable identity/deprecation and explicit mappings.
- Add LinkML, and consider JSON-LD/PROV-O only with tested loss contracts.
- Document external reasoning through Open Ontologies, Protégé or another standards tool.

**Later—narrow integrations:**

- Read-only MCP for schema inspection, records, exports and draft proposals.
- Reasoner-assisted semantic change analysis after imports exist.
- Declarative metrics/actions only if a demonstrated user workflow requires them.

**Do not build in the core:** a native OWL reasoner, Lean proof system, general graph server, Foundry control plane, multi-tenancy, autonomous side effects, memory scheduler or model-weight memory.

## 8. Evaluation strategy

Measure the product thesis rather than graph size:

1. Time to first valid model/export for new users.
2. Registry install success and Rust/Python/Node behavioral parity.
3. Export conformance and executable competency-question coverage.
4. Draft class/attribute/relation precision and recall, unsupported-output rate, acceptance/edit/reject rates and review minutes per accepted item.
5. With/without-ontology and with/without-model downstream accuracy, abstention correctness, tool calls and token cost.
6. Diff and import/mapping compatibility accuracy.
7. Share of core workflows that need no server, account, network or model.

## 9. Primary sources

### Standards

- OWL 2 Primer: https://www.w3.org/TR/owl2-primer/
- RDF 1.2 Concepts and status: https://www.w3.org/TR/rdf12-concepts/
- SHACL: https://www.w3.org/TR/shacl/
- SPARQL 1.2 Query and status: https://www.w3.org/TR/sparql12-query/
- SKOS Reference: https://www.w3.org/TR/skos-reference/
- JSON-LD 1.1: https://www.w3.org/TR/json-ld11/
- PROV-O: https://www.w3.org/TR/prov-o/

### Palantir

- Ontology: https://www.palantir.com/docs/foundry/ontology/overview/
- Actions: https://www.palantir.com/docs/foundry/action-types/overview/
- Edits: https://www.palantir.com/docs/foundry/object-edits/how-edits-applied/
- Permissions: https://www.palantir.com/docs/foundry/object-permissioning/overview/
- Branching: https://www.palantir.com/docs/foundry/ontologies/branching-ontology/
- OSDK: https://www.palantir.com/docs/foundry/ontology-sdk/overview/
- SuperRepo: https://www.palantir.com/docs/foundry/superrepo/core-concepts/
- AIP: https://www.palantir.com/docs/foundry/aip/overview/
- Agent Stack: https://www.palantir.com/docs/foundry/aip/agent-stack/
- Evals: https://www.palantir.com/docs/foundry/aip-evals/overview/
- Observability: https://www.palantir.com/docs/foundry/aip-observability/overview/
- Ontology-augmented generation: https://www.palantir.com/docs/foundry/ontology/ontology-augmented-generation/

### Repositories

- Open Ontologies: https://github.com/fabio-rovai/open-ontologies
- Open Ontologies TCB: https://raw.githubusercontent.com/fabio-rovai/open-ontologies/main/docs/trusted-computing-base.md
- NVIDIA Auto Ontology: https://github.com/NVIDIA/auto-ontology
- NVIDIA architecture: https://raw.githubusercontent.com/NVIDIA/auto-ontology/main/docs/architecture.md
- Ontexus: https://github.com/jingw2/ontexus
- HelixDB Foundry: https://github.com/HelixDB/helix-foundry

### Papers

- https://arxiv.org/abs/2609.10413v1
- https://arxiv.org/abs/2604.14362v1
- https://arxiv.org/abs/2608.13662v1
- https://arxiv.org/abs/2608.28978v1
- https://arxiv.org/abs/2505.06328v1
- https://arxiv.org/abs/2507.03724v4
- https://arxiv.org/abs/2605.15156v2
