# 18 · Development plan

> **Status:** plan v1 (2026-12-10) · proposed for owner review · builds on [17 · Ontology research and product direction](17-ontology-research-and-product-direction.md). Nothing here is published to a registry without the owner's approval.

## 1 · Where we start: pre-Phase 01

The current product is **pre-Phase 01**. It contains what [13](13-roadmap-and-decisions.md) describes as Phases 0 to 2: the schema language and checks, the exports and bindings, JSONL records with import, query and forget, and local ingestion, drafting and review. Its exit checks are still open.

| Area | Built | Still open |
|---|---|---|
| Schema, checks, exports, bindings (old Phase 0) | `init`, `check`, `show`, `fmt`, `add`, `diff`, `export` (six formats); Rust, Python and Node bindings; release and version guards | Remote CI confirmation; registry publication and install checks; two first-time users complete the shop tutorial in under ten minutes |
| Records (old Phase 1) | JSONL add, link, unlink, delete; `check-data`; CSV and JSON import; `query` with filters, `--follow` and `--as-of`; `forget`; one-million-operation benchmark | No query threshold: the recorded median selective query is 3.945 s. Human usability is unmeasured; the owner accepted four AI judgments in place of five sessions |
| Drafting and review (old Phase 2) | `ingest`; `draft` with the heuristic, Ollama and OpenAI-compatible providers; grounded quotes; consent on each hosted run; `review` | Three-domain evaluation against the heuristic baseline and hand-authored designs has not run; two non-programmers have not completed a draft review. The test-to-exit mapping for consent and verified quotes is recorded in [08](08-ai-drafting.md) |
| Phase 01 competency questions | Five shop and five clinic questions with expected answers run by `scripts/test_local.py` against copied example data; local verification passes | Full CI confirmation is pending for the clinic questions |
| Draft evaluation | Protocol and scoring rules recorded in [phase2-evaluation.md](phase2-evaluation.md) | Owner-selected domains, source sets, gold designs, and model condition are needed before the runner and results can be completed |
| Launch items | Landing page in `web/`; MIT licence | `SECURITY.md`; `cargo audit` and `cargo deny` in CI; trademark search |
| Research follow-through | Plain-language boundary in the README and docs 00, 01, 02, 04 and 15; research synthesis in [17](17-ontology-research-and-product-direction.md) | Duplicate research material still sits in the repository (Phase 01, Delete) |

The old phase names stay in the docs as the record of what pre-Phase 01 contains. New work is numbered from Phase 01.

## 2 · Working rules

- A phase ends when its Verify items pass, not on a date.
- Each phase has five workstreams: **Build** (new implementation), **Modify** (changes to what exists), **Delete** (what the phase retires), **Document**, and **Verify**.
- Owner-gated actions are never taken by the agent alone: publishing to PyPI, npm or crates.io; a licence change or a new non-permissive dependency; hosted models on by default; a change to a non-goal in section 7.
- A feature enters a phase only with a named user job and a test.
- Verify items use the measures in section 8.

## 3 · Phase 01 · Prove the core

**Goal:** show that the current product works for new users, and that the drafting claims hold, before adding features.

**Audience:** app developers and domain experts.

**Build**
- Competency questions: a checked-in file per example, listing questions and expected answers, run by `scripts/test_local.py`. The examples are the shop and a clinic appointment schedule; clinic data is fictional and contains no medical details. The local runner passes all ten questions.
- Query speed: a median under one second for the selective query over one million operations on the benchmark machine ([phase1-benchmark](phase1-benchmark.md)); the baseline is 3.945 s. Use a rebuildable index beside the JSONL logs; the logs stay the source of truth. SQLite is not chosen in this phase.
- A drafting evaluation runner in `scripts/`, not in the CLI. It runs `draft` on fixed source sets and scores the proposals against hand-authored designs.

**Modify**
- Completed: mapped the consent and verified-quote tests to the Phase 2 exit wording in [08](08-ai-drafting.md); the existing checks pass.
- Completed: reviewed the README and docs 00 and 04; their closed-world rules and projection-export limits were already committed, so no edits were needed.

**Delete**
- Remove the duplicate research material from the repository: `reports/` (two copies of the report, a build script and a verification file) and `research_notes/` (about 19 MB of paper PDFs, extracted text and notes). Keep [17](17-ontology-research-and-product-direction.md) and the guide PDF. The owner approves this first, because the notes may be cited elsewhere.

**Document**
- Keep the status table in [13](13-roadmap-and-decisions.md) current after each Verify item.
- Add `SECURITY.md` with a private reporting address, which the owner supplies.
- Completed: wrote the drafting evaluation protocol in [phase2-evaluation.md](phase2-evaluation.md). Publish the results whatever they show.

**Verify (exit)**
1. **Completed:** the full GitHub Actions matrix passed on Linux, macOS, and Windows; the run is recorded in [13](13-roadmap-and-decisions.md).
2. Two first-time users complete the shop tutorial in under ten minutes. Their times are recorded.
3. **Local verification passed:** all ten competency questions across the shop and clinic appointment examples return their expected answers in `scripts/test_local.py`. Full CI confirmation is pending.
4. The drafting evaluation runs on three domains: product catalog, clinic appointment scheduling, and library lending. Source documents are synthetic and contain no real personal or medical data. Precision and recall by construct, unsupported rate, accept, edit and reject rates, and review minutes are published against the heuristic baseline and a clearly labeled AI-authored reference design. AI evaluations are reported as proxies, not human-participant results.
5. Two people who are not programmers complete a draft review using only the guide. Their time and errors are recorded.
6. **Completed:** tests show that no proposal is accepted without a verified quote and that no hosted call is made without consent on that run; the test mapping is in [08](08-ai-drafting.md).
7. Packages install from PyPI, npm and crates.io on the three OS families, after the owner approves publishing.
8. **Completed by owner decision:** four AI judgments were accepted for the usability baseline; [phase1-ai-usability.md](phase1-ai-usability.md) records the decision and states that no human sessions or human completion times are claimed.

**Owner decisions:** query target (under one second); the clinic appointment example; synthetic drafting domains; AI evaluations as clearly labeled usability proxies; publishing and its timing; the trademark search and the `SECURITY.md` address; approval to remove the duplicate research material. The human-usability baseline decision is recorded in [phase1-ai-usability.md](phase1-ai-usability.md).

## 4 · Phase 02 · Ontology reuse

**Goal:** let one model build on another, with pinned versions, stable names and explicit mappings.

**Audience:** domain experts and small teams, with developers' help.

**Build**
- Pinned imports: an `imports` list in `ontology.yaml`, naming a local path or a git revision. A lock file records the resolved revision and a content hash. `check` refuses a stale lock.
- Stable identity: an optional `iri` on each class, attribute, relation and enum value, and a `deprecated` note that names the replacement. A rename that keeps the IRI is a change that `diff` can classify.
- Explicit mappings: a `mappings.yaml` file. Each mapping names two terms, a match type (exact, close, broad or narrow) and the evidence for it. A mapping without evidence fails `check`.
- A one-way LinkML export, with a conformance test.

**Modify**
- The reader, checker, `fmt`, exporters and `diff` learn imports, IRIs and mappings. `fmt` keeps the order of imports and mappings.
- [04](04-schema-language.md) and [07](07-commands-and-api.md) describe the new fields.

**Delete**
- The `graph` command leaves the plan. Nothing needs it yet.
- Package commands move to Phase 03, so this phase covers reuse within the repository and its lock file.

**Document**
- An import and mapping guide, with one worked example.
- An external-reasoner workflow: export to OWL, then run an optional reasoner such as Protégé or Open Ontologies. No reasoner is required.
- A design note for JSON-LD and PROV-O, stating their loss and provenance contracts, before any code.

**Verify (exit)**
1. Import tests: a cycle is refused; a changed import without a lock update is refused; a missing file is refused.
2. Identity tests: a rename that keeps its IRI is classified as additive or cosmetic; removing an IRI is breaking.
3. `diff --fail-on breaking` passes on twenty import and identity change cases, with the expected categories recorded.
4. The LinkML export of the shop loads in LinkML's own tools.
5. Two example projects import one shared ontology at pinned revisions. Rust, Python and Node produce the same golden output.

## 5 · Phase 03 · Narrow integrations on evidence

**Goal:** add integrations only where a real user asks for one.

Each item starts only when its trigger holds, and the decision is recorded in [14](14-decisions.md).

**Build (each with its trigger)**
- A read-only MCP server: list, show, check, query and export, plus draft proposals. It writes nothing and accepts no reviews. Trigger: a user asks for agent access.
- A reasoner step through an external reasoner, after the Phase 02 imports exist. Trigger: a user needs entailment checks on a change.
- Package commands, `pkg add`, `pkg check` and `pkg update`, for PyPI and npm packages with a lock file. Trigger: two packages exist and a second team uses them.
- A declarative metric or action, only for a workflow that someone runs today, with no hidden execution.

**Modify:** nothing in the core. Each integration is additive.

**Delete:** the plugin protocol and the SPARQL flag leave the roadmap unless a user asks for them (Phase 04).

**Document:** the MCP safety boundary (read-only, no secrets in responses, hosted-model consent unchanged); the setup for the external reasoner, and what it does not check.

**Verify (exit)**
1. A test lists every MCP tool and fails on any tool that can write.
2. CI passes with no external reasoner installed.
3. `pkg check` detects a package that changed since its lock was written.
4. When team sharing is triggered: three people share a package through git, and `pkg check` runs in CI.

## 6 · Phase 04 · Conditional stores and extensions

Only on measured need.

- **SQLite store:** only if the Phase 01 index cannot meet the query threshold on the benchmark machine, and the owner approves. JSONL stays readable and exportable.
- **Plugins** (issue tracker, wiki): only when a user asks. Each plugin is a separate package. Plugins are not sandboxed, and the documentation says so. Verify: a plugin written by someone outside the project works with no change to Lattice.
- **SPARQL** behind a feature flag: only when asked.

## 7 · Not planned

- A full embedded OWL reasoner. Use external reasoners.
- Enterprise services: a shared server, access control, audit, residency and federation. The earlier design is archived in [later/](later/README.md).
- Actions and side effects, and automatic memory decay or agent-memory policies, unless a user job needs them.
- A graphical editor. Protégé covers experts through the OWL export.
- A hosted service.

## 8 · Measures

| Measure | Checked by | First phase |
|---|---|---|
| Time to first valid model and export, for new users | Shop tutorial timing; human sessions | 01 |
| Install success, and Rust, Python and Node parity | CI and registry install checks | 01 |
| Export conformance and competency-question coverage | `test_local.py` and the interoperability checks | 01, then 02 |
| Draft precision and recall by construct; unsupported rate; accept, edit and reject rates; review minutes | The drafting evaluation runner | 01 |
| Downstream accuracy with and without the ontology, and with and without a model; abstention; tokens; tool calls | The drafting evaluation runner, where a model is used | 01 |
| Diff and import compatibility accuracy | `diff` tests | 02 |
| Share of workflows that need no account, server, network or model | Steps of the [shop tutorial](16-shop-tutorial.md), marked for each network or model call | 01, then ongoing |

## 9 · Rules for every phase

- Each exporter change updates its golden files and runs its interoperability check.
- New logic with a branch, a loop or a parser gets a test. A shortcut with a known limit gets a comment that names the limit and when to lift it.
- At the end of each phase, a deletion review lists features the examples no longer use. Each one is removed or justified in [14](14-decisions.md).
- Dependencies use permissive licences only, and no dependency is added for a few lines of code.
- Each phase updates the README quick start, [04](04-schema-language.md), [05](05-data-and-storage.md) and [07](07-commands-and-api.md) where they change, and the [docs index](README.md).

## 10 · Risks

| Risk | Response |
|---|---|
| Drafting is weaker than hoped | Publish the results. Keep the heuristic baseline and mandatory review. |
| Human usability stays unmeasured | Phase 01, Verify 8 forces a recorded decision. |
| Query speed limits the product | Owner threshold first, a rebuildable index second, SQLite only on evidence. |
| LinkML or JSON-LD loses meaning | The projection docs state what is lost. A design note comes before code. |
| Scope creeps back toward enterprise features | The non-goals in section 7. A change needs a decision record. |
| The name conflicts with a trademark | The owner's search runs before publishing. |

## 11 · Decisions needed from the owner

1. The query threshold (Phase 01).
2. The three drafting domains, their source sets, the model/provider for evaluation, and the second example.
3. Approval to publish, and when.
4. The trademark search result, and the `SECURITY.md` reporting address.
5. Human sessions, or the AI judgments as the baseline.
6. Removal of the duplicate research material from the repository.
