# 17 · Ontology research and product direction

> **Status:** research synthesis v1 (2026-12-10) · recommendations, not new owner decisions · full evidence report: [Ontologies and Lattice](../reports/Ontologies%20and%20Lattice.md)

## The conclusion

Lattice should be a **schema-first ontology toolkit**, not a full reasoning engine, enterprise control plane, graph server or agent-memory operating system.

> **Lattice turns a small, readable YAML domain model into validated records and portable schemas, types and documentation—locally, with optional evidence-reviewed drafting.**

The short boundary is: **author and validate; do not reason over the world or run the enterprise.**

## What an ontology is

An ontology is an explicit, shared model of a domain: the kinds of things that matter, what they mean, their properties and relationships, and, when needed, logical axioms that support inference. It is not automatically a database schema, graph database, set of extracted entities or LLM memory.

Lattice already fits the lightweight end of that definition. Its `ontology.yaml` describes general domain structure (TBox-like); its JSONL files describe changes to individual records (ABox-like). Lattice validates application data under closed-world rules. OWL instead uses open-world semantics: missing information is unknown, not false.

Three distinctions must stay visible in user documentation:

- **Axiom vs constraint:** an OWL axiom supports inference; a SHACL/JSON/Lattice constraint judges whether data conforms.
- **Inference vs validation:** inference derives implicit statements; validation accepts or rejects a record/graph.
- **Ontology vs knowledge graph:** the ontology defines meaning; the knowledge graph stores connected facts.

The stable standards baseline is RDF/SPARQL 1.1, OWL 2, SHACL, SKOS, JSON-LD 1.1 and PROV-O. RDF 1.2 Concepts is still a Candidate Recommendation Draft and SPARQL 1.2 Query a Working Draft as of this research.

## What the comparison systems show

### Palantir Foundry Ontology + AIP

Palantir's Ontology is a governed operational layer. Objects, properties and links provide semantics; actions, functions and dynamic security provide kinetics. It adds writeback, granular permissions, proposals/reviews, applications and generated SDKs. AIP adds typed agent sessions, evaluation and observability. SuperRepo adds code-defined ontologies, local preview, generated types and reproducible deployment.

**Lesson:** typed artifacts, explicit change contracts and evaluations are valuable. A full Foundry clone is not Lattice's job.

### Open Ontologies

Open Ontologies is now a broad MIT-licensed Rust RDF/OWL engine with CLI, MCP, SPARQL, SHACL, native reasoning, lifecycle operations and Lean-checked certificate paths. It supersedes the earlier blueprint's assumption that Rust was uncrowded in this space.

Its own trusted-computing-base documentation is a useful model of claim discipline: certificates cover recorded derivations under assumptions, not the entire engine or reasoner completeness.

**Lesson:** integrate with external reasoners and adopt honest evidence boundaries; do not recreate its feature surface.

### NVIDIA Auto Ontology

Auto Ontology builds a SQL analytics semantic layer with physical mappings, joins, reviewed SQL metrics, lineage, certification, answerability checks and bounded query tools.

**Lesson:** certification, named calculations, abstention and with/without-ontology evaluation are useful. Its analytics architecture is not a general document/chat modeling template.

### Ontexus

Ontexus combines curated pipelines, LLM extraction, object/link/rule/action models, approval workflows and side-effect reconciliation.

**Lesson:** curated inputs and draft-review-publish are useful; unknown actions must never be replayed blindly. Its noncommercial code is not reused.

### HelixDB Foundry

Helix Foundry builds a reviewed ontology over databases, SaaS tools and documents, retaining row/quote provenance and holding conflicting values for review.

**Lesson:** preserve value-level evidence and original sources; conflicts need review, not silent winner selection. Its platform/telemetry model is not copied.

### Seven agent-memory papers

The papers are adjacent research, not ontology-authoring evidence. They show that typed structure can help set-completeness, absence and supersession queries; generic lifecycle metadata may matter more than a rich ontology; graph extraction can lose the exact wording needed for recall; and plain vector/search baselines can win.

**Lesson:** preserve verbatim sources, use deterministic policies, evaluate by task type and never assume a graph is better because it is a graph.

## Current product boundary

The checkout implements:

- simple YAML classes, attributes, relations, enums, inheritance and constraints;
- friendly checks, editing and diff;
- OWL/Turtle, SHACL, JSON Schema, Python, TypeScript and Markdown exports;
- append-only JSONL records, validation, imports, queries and confirmed forgetting;
- local/export/Git/PDF ingestion and heuristic/Ollama/OpenAI-compatible drafting with exact quote verification and review;
- one Rust core with Python and Node bindings.

Packages are unpublished. Installed npm/PyPI package imports, the package commands, package-sharing fixtures, the LinkML export, and the read-only MCP server are implemented ([20](20-mcp-server.md), [21](21-packages.md)); the optional external-reasoner workflow is documented only in [22](22-external-reasoner.md) with no execution integration or dependency. Owner-directed opt-in slices add the off-by-default derived SQLite accelerator (ADR-021), explicit unsandboxed source plugins with one separate local-wiki reference package (ADR-022), and the off-by-default local read-only SPARQL query over the OWL export projection (ADR-023). Declarative metrics/actions remain untriggered. Phase 01 has recorded a three-domain heuristic proxy evaluation and AI walkthroughs; no model-provider comparison or human usability evidence is claimed.

Each export is a **projection**, not a lossless round trip. OWL carries the supported logical subset; SHACL and Lattice carry validation rules; JSON Schema/code exports use identifiers for relations. Lattice checks uniqueness itself because SHACL Core cannot express it. Unsupported constructs must continue to fail explicitly rather than silently change meaning.

## Decisions after reassessment

| Area | Recommendation |
|---|---|
| Local-first text/YAML | **Keep**—the main usability and trust advantage. |
| Custom small meta-model | **Keep for now**—a LinkML rewrite is disproportionate; implement export later. |
| Full embedded OWL reasoning | **Reject**—use Open Ontologies, Protégé or another external reasoner. |
| JSONL records | **Keep for current scale**—SQLite only after measured need. |
| Optional AI drafting | **Keep and evaluate harder**—exact quotes are necessary but not proof of correct interpretation. |
| Rust core + thin bindings | **Keep**—consistency matters more than unqualified performance claims. |
| Package reuse | **Prioritize**—imports, identity and mappings are the next ontology-specific multiplier. |
| MCP | **Later, read-only**—schema/record inspection, exports and draft proposals only. |
| Actions and side effects | **Defer**—do not imply Foundry-style execution without the control plane. |
| Temporal/agent-memory taxonomies | **Defer**—no automatic decay or broad memory policy without a real user job. |
| Enterprise services | **Exclude from the core roadmap**—archived enterprise drafts stay archived. |

## Recommended sequence

### 1. Clarify and prove the core

- Publish the semantic contract in the README and schema guide.
- Correct universal landscape claims, including “Rust is not crowded.”
- Complete registry publication, OS-matrix installs and actual first-time-user sessions.
- Add executable competency questions to the examples.
- Run the three-domain drafting evaluation against heuristic and hand-authored baselines.

### 2. Build ontology reuse

- Implement pinned imports, stable IRI/deprecation policy and explicit mappings.
- Add LinkML export with interoperability tests.
- Consider JSON-LD and PROV-O only after their loss and provenance contracts are tested.
- Document an external-reasoner workflow without making Open Ontologies a mandatory dependency. Documented in [22](22-external-reasoner.md).

### 3. Add narrow integrations only on evidence

- Optional read-only MCP for inspection, query, export and draft proposals.
- Reasoner-assisted semantic/entailment change analysis after imports exist.
- Declarative metrics or actions only for demonstrated workflows, with no hidden execution semantics.

## Evaluation that matters

- Time to first valid model and export for new users.
- Registry install success and Rust/Python/Node behavioral parity.
- Export conformance and executable competency-question coverage.
- Draft precision/recall by construct, unsupported rate, acceptance/edit/reject rates and review minutes per accepted item.
- With/without-ontology and with/without-model downstream accuracy, abstention correctness, tokens and tool calls.
- Diff and import/mapping compatibility accuracy.
- Share of workflows that require no account, server, network or model.

## Documentation follow-through

This research should lead to small updates in:

- `README.md` and `docs/00-summary.md`: the plain-language product boundary.
- `docs/01-users-and-goals.md`: remove universal “no simple tool” wording.
- `docs/02-landscape.md` and `docs/15-references.md`: add Open Ontologies and current source scopes/statuses.
- `docs/04-schema-language.md`: state the closed-world/export semantics near the top.
- `docs/13-roadmap-and-decisions.md`: separate Phase 2 implementation from evaluation and prioritize reuse/integration.

The companion beginner guide, [Ontologies and Lattice.pdf](ontologies-and-lattice.pdf), explains these ideas with a small shop example.
