# Lattice current-state and product-direction audit

Researcher: Kimi K3.1 Pro, in the main thread. Local source and docs checked 2026-12-10. No source behavior was changed.

## 1. What exists now

Lattice is a Rust 2021 crate and CLI named `lattice-ontology`/`lattice`, version 0.1.0, MIT, with `publish = false`. Python/PyO3 and Node/napi-rs bindings wrap the same core. It is local-first: no account, server or telemetry.

Implemented and covered by repository tests/docs:

- A bounded YAML reader using `saphyr-parser`, with friendly diagnostics and hints.
- Classes, attributes, relations, enums, single inheritance, abstract classes, synonyms/examples and constraints (`required`, `unique`, `many`, `pattern`, `min`, `max`, `unit`).
- `init`, `check`, `show`, `fmt`, `add`, `diff`, and export commands.
- OWL/Turtle, SHACL, JSON Schema, Python dataclasses, TypeScript interfaces and Markdown exports, including refusal where a construct cannot be represented safely.
- Per-class append-only JSONL operations (`put`, `link`, `unlink`, `delete`), validated writes, `check-data`, CSV/JSON import, filtering/follow/as-of query, and destructive-with-confirmation `forget`.
- Source ingestion for local text/Markdown/CSV/JSON/JSONL, ChatGPT and Slack exports, Git revisions and PDF text via `pdftotext`.
- Offline heuristic drafting, Ollama and OpenAI-compatible chat completions; exact source-line quote verification, support counts, cache, review and final confirmation before modifying `ontology.yaml`. Hosted calls require consent on every invocation.

The Phase 2 feature code is therefore ahead of the roadmap's phase numbering, but its exit evaluations are not complete. Package resolution, registry publication, plugins, SQLite, SPARQL and LinkML remain later/unimplemented. Registry packages are not published. Remote CI and human usability checks remain open. AI usability judgments are not human-session evidence.

Primary local sources: `README.md`, `Cargo.toml`, `crates/lattice-ontology/Cargo.toml`, `src/lib.rs`, `src/model.rs`, `docs/00-summary.md`, `docs/04-schema-language.md`, `docs/05-data-and-storage.md`, `docs/08-ai-drafting.md`, `docs/13-roadmap-and-decisions.md`.

## 2. What Lattice is semantically

Lattice is best described as a **schema-first ontology toolkit**. The YAML is a lightweight domain-model/ontology-authoring language with application-oriented, closed-world validation. It is not a full OWL editor, reasoner, knowledge-graph database, enterprise operational ontology or agent-memory operating system.

OWL export covers a logical subset; SHACL and Lattice checks carry validation rules that OWL does not. `unique` is explicitly outside SHACL Core and checked by Lattice. JSON Schema/code exports intentionally represent relations as identifiers. This is coherent only if the semantic contract remains prominent: each target is a projection with documented loss/refusal, not a lossless round trip.

The current single-parent, no-rules, no-relation-attributes restrictions are reasonable scope controls. Do not add constructs until competency questions require them and every target's mapping is defined.

## 3. Strongest product assets

1. **Approachable source of truth:** YAML is reviewable in git and much easier than RDF/OWL for the target user.
2. **Useful outputs, not only a graph:** SHACL/JSON Schema/code/Markdown create immediate application value.
3. **One core, consistent bindings:** Rust/Python/Node avoids semantic drift.
4. **Local evidence loop:** ingest → draft → exact quote verification → support count → human review → final schema check.
5. **Honest safety posture:** no remote model without per-run consent, no provider redirects, no hidden acceptance.
6. **Files with history:** append-only record operations and as-of reads suit reviewable local workflows.
7. **Explicit interoperability limits:** exporters reject constructs they cannot faithfully represent instead of silently changing meaning.

## 4. Product risks exposed by new research

- **Positioning ambiguity:** “ontology design” can imply OWL-level formal semantics. Say clearly what is and is not inferred/validated.
- **Competitive overlap:** Open Ontologies now owns much of the Rust formal reasoning/MCP territory. Feature escalation would destroy Lattice's simplicity without creating a better reasoner.
- **Custom-format adoption cost:** a new YAML meta-model creates another language to learn and map. LinkML export and stable IRIs matter, but converting the core to LinkML now would be disproportionate.
- **Draft quality unknown:** grounding verifies quotes, not extraction correctness or model usefulness. The required three-domain, human-reviewed evaluation is still the decisive test.
- **Scope mismatch:** records, drafting, packages, plugins and agent features can become separate products without a shared competency-question workflow.
- **Distribution before proof:** packages are unpublished; ease of installation is still an aspiration until registry and OS-matrix verification.
- **Docs/roadmap drift:** Phase 2 code exists while exit criteria remain open; Phase 0's “no simple tool exists” and “Rust not crowded” statements are too broad.

## 5. Decision review

| Decision | Verdict | Reason / migration cost |
|---|---|---|
| Local-first text/YAML | **Keep** | Main differentiation and trust boundary. |
| Custom simple meta-model | **Keep for now** | Rewriting to LinkML is high-cost and does not improve the core user story; add LinkML export later. |
| Closed-world record checks + OWL/SHACL exports | **Keep, clarify contract** | Prevents false claims; document open-world vs validation semantics. |
| No embedded full reasoner | **Keep** | Integrate with Open Ontologies/Protégé/reasoners instead. |
| JSONL append-only records | **Keep for small/medium projects** | Simple and reviewable; add SQLite only after measured need. |
| Optional AI with exact quotes/review | **Keep, measure harder** | Exact quote is necessary but insufficient; correctness and effort need evaluation. |
| Rust core + thin bindings | **Keep** | Real distribution consistency; performance claims stay benchmark-specific. |
| Package managers for reuse | **Keep, implement before more sources** | Imports/mappings are the next ontology-specific multiplier. |
| Plugins/MCP/actions/enterprise | **Defer** | Each can become a separate platform; add only against proven workflows. |
| Temporal validity/lifecycle taxonomies | **Defer** | Preserve fields already supported, but no automatic decay or broad memory policy without a use case. |

## 6. Recommended product thesis

**Lattice turns a small, readable YAML domain model into validated records and portable schemas, types and documentation—locally, with optional evidence-reviewed drafting.**

One-sentence boundary: **author and validate; do not reason over the world or run the enterprise.**

Primary users/jobs:

1. App developer: define a domain, validate records, generate application/validation artifacts, review changes in CI.
2. Domain expert + developer: turn a bounded document set into a reviewable first model without accepting ungrounded structure.
3. Small team: share versioned modules and mappings with stable identities and compatibility checks.

## 7. Recommended sequence

### Now: clarify and prove the core

- Publish a semantic contract and comparison with formal OWL systems; remove universal white-space/Rust claims.
- Complete registry/OS-matrix release checks and actual first-time-user sessions.
- Add competency questions to examples and use them in tests; distinguish schema errors, data violations, inference (external) and unanswerable questions.
- Run the three-domain drafting evaluation against heuristic and hand-authored baselines; measure item precision/recall, unsupported rate, review minutes per accepted item and downstream task performance/cost.

### Next: ontology reuse

- Implement pinned imports, stable IRI/deprecation policy and explicit mappings before adding more connectors.
- Add LinkML and consider JSON-LD/PROV-O exports only after round-trip/loss contracts and interoperability tests exist.
- Provide a documented external-reasoner workflow, starting with Open Ontologies as one option rather than a hard dependency.

### Later: narrow integrations

- Optional read-only MCP for schema inspection, data query, export and draft proposal review. No arbitrary actions or autonomous writes.
- Semantic/entailment-aware change analysis through an external reasoner when imports and users justify it.
- Declarative action/metric definitions only after real users need portable operational semantics; never imply Foundry-style execution.

### Not in the core roadmap

Native OWL reasoner, Lean proofs, general graph database/server, full Palantir control plane, multi-tenancy/access-control plane, autonomous side effects, agent-memory scheduler, model-weight memory.

## 8. Measures that would validate the thesis

- Time to first valid model and export for new users.
- Registry install success on all supported platforms; Rust/Python/Node parity.
- Percentage of examples with executable competency questions and export conformance.
- Draft precision/recall by construct, quote validity, acceptance/edit/reject rates and review effort.
- With/without-ontology and with/without-model downstream task accuracy, abstention correctness, tokens/tool calls.
- Change-review accuracy for breaking/additive/cosmetic classification and import/mapping compatibility.
- Percentage of user tasks completed without a server, account, network or model.

## 9. Documentation requiring updates

`docs/01-users-and-goals.md` (universal “no simple tool” claim and semantic positioning); `docs/02-landscape.md` (Open Ontologies and current source scopes); `docs/15-references.md` (new sources/statuses); `docs/00-summary.md` and `README.md` (plain-language boundary); `docs/13-roadmap-and-decisions.md` (Phase 2 implementation vs exit evaluation, integration-first priorities); archived enterprise docs should remain archived.
