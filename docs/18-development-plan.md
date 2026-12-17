# 18 · Development plan

> **Status:** plan v1 (2026-12-12) · Phase 01 underway with the owner's decisions recorded below · builds on [17 · Ontology research and product direction](17-ontology-research-and-product-direction.md). Nothing here is published to a registry without the owner's approval.

## 1 · Phase 01 checkpoint

The core from the earlier phases is implemented. Phase 01 is proving its examples, query performance, and drafting/review claims before expanding the product.

| Area | Built | Still open |
|---|---|---|
| Schema, checks, exports, bindings (old Phase 0) | `init`, `check`, `show`, `fmt`, `add`, `diff`, `export` (seven formats); Rust, Python and Node bindings; local verification | Registry publication and install checks remain owner-gated; two first-time-user tutorial sessions were replaced by the accepted AI proxy decision; no human times are claimed |
| Records (old Phase 1) | JSONL add, link, unlink, delete; `check-data`; CSV and JSON import; indexed `query` with filters, `--follow` and `--as-of`; `forget`; one-million-operation benchmark | Warm selective query target met: `0.446 s` median; first index build `6.723 s`. Four AI usability judgments were accepted by the owner as proxies; no human completion time is measured |
| Drafting and review (old Phase 2) | `ingest`; heuristic, Ollama and OpenAI-compatible `draft`; grounded quotes; hosted consent; `review`; three-domain proxy evaluation; AI walkthrough in [phase1-ai-proxy-evaluation.md](phase1-ai-proxy-evaluation.md) | A model-provider comparison and independent or human review measurements remain unrun. Consent and verified-quote test mapping is in [08](08-ai-drafting.md) |
| Phase 01 competency questions | Five shop and five clinic questions with expected answers run by `scripts/test_local.py`; all ten pass locally and CI passed on commit `c0a8cc8` (run `48969578697`) | Repeat after changes |
| Draft evaluation | Fixed synthetic product catalog, clinic scheduling, and library lending sources; AI-authored references; offline runner and proxy results in [phase2-evaluation.md](phase2-evaluation.md) | No model-provider condition, independent evaluator, human review decisions, or human review time has been measured |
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
- Query speed: a warm median under one second for the selective query over one million operations on the benchmark machine ([phase1-benchmark](phase1-benchmark.md)); the unindexed baseline was 3.945 s. The first index build is also recorded. The rebuildable index lives beside the JSONL logs; the logs stay the source of truth. SQLite is not chosen in this phase.
- A drafting evaluation runner in `scripts/`, not in the CLI. It runs the offline `draft` provider on fixed synthetic sources and scores proposals against AI-authored reference designs. The proxy results are published; model and human conditions are not claimed.

**Modify**
- Completed: mapped the consent and verified-quote tests to the Phase 2 exit wording in [08](08-ai-drafting.md); the existing checks pass.
- Completed: reviewed the README and docs 00 and 04; their closed-world rules and projection-export limits were already committed, so no edits were needed.

**Delete**
- Remove the duplicate research material from the repository: `reports/` (two copies of the report, a build script and a verification file) and `research_notes/` (about 19 MB of paper PDFs, extracted text and notes). Keep [17](17-ontology-research-and-product-direction.md) and the guide PDF. The owner approves this first, because the notes may be cited elsewhere.

**Document**
- Keep the status table in [13](13-roadmap-and-decisions.md) current after each Verify item.
- Add `SECURITY.md` with a private reporting address, which the owner supplies.
- Completed: fixed synthetic sources and AI-authored references, ran the offline evaluation, and published its results and limitations in [phase2-evaluation.md](phase2-evaluation.md).

**Verify (exit)**
1. **Completed:** the full GitHub Actions matrix passed on Linux, macOS, and Windows; the run is recorded in [13](13-roadmap-and-decisions.md). This is a historical result: the current CI workflow runs on Windows only, and Linux and macOS CI checks are deferred to be added later.
2. **AI proxy walkthrough completed:** the shop tutorial's CLI path is recorded in [phase1-ai-proxy-evaluation.md](phase1-ai-proxy-evaluation.md). No human completion time is claimed.
3. **Verification passed:** all ten competency questions across the shop and clinic appointment examples return their expected answers in `scripts/test_local.py`; CI passed on commit `c0a8cc8` (run `48969578697`).
4. **Proxy evaluation completed:** the offline heuristic ran on synthetic product catalog, clinic appointment scheduling, and library lending sources. Construct-level scores, field omissions, evidence grounding, and source hashes are in [phase2-evaluation.md](phase2-evaluation.md). AI-authored references are proxies, not independent gold standards. No model condition or human review time was measured.
5. **AI proxy walkthrough completed:** tutorial and draft-review paths are recorded in [phase1-ai-proxy-evaluation.md](phase1-ai-proxy-evaluation.md). No human review completion time is claimed.
6. **Completed:** tests show that no proposal is accepted without a verified quote and that no hosted call is made without consent on that run; the test mapping is in [08](08-ai-drafting.md).
7. Packages install from PyPI, npm and crates.io on the three OS families, after the owner approves publishing.
8. **Completed by owner decision:** four AI judgments were accepted for the usability baseline; [phase1-ai-usability.md](phase1-ai-usability.md) records the decision and states that no human sessions or human completion times are claimed.

**Owner decisions:** query target (under one second); the clinic appointment example; synthetic drafting domains; AI evaluations as clearly labeled usability proxies; publishing and its timing; the trademark search and the `SECURITY.md` address; approval to remove the duplicate research material. The human-usability baseline decision is recorded in [phase1-ai-usability.md](phase1-ai-usability.md).

## 4 · Phase 02 · Ontology reuse

**Goal:** let one model build on another, with pinned versions, stable names and explicit mappings.

**Audience:** domain experts and small teams, with developers' help.

**Build**
- Local imports: relative paths with a content lock, resolved recursively from the root's imports. A cycle is refused and named. Pinned Git imports use a supported URL without credentials, a full lowercase commit SHA, and a file path, with the repository cached under the project's `.lattice` folder by `lattice lock` only; other commands read that cache.
- Stable identity: optional IRIs and deprecation notes on classes, attributes, relations, enums, and enum values; `diff` pairs stable IRIs across renames and treats identity removal as breaking.
- Explicit mappings: adjacent `mappings.yaml` files with exact, close, broad, or narrow match types and required evidence are checked and exported.
- One-way LinkML export is implemented and loads in LinkML's own linter (LinkML 1.12.1, no errors).

The implementation order, the import and lock contract, and the verification matrix are in [19](19-phase02-implementation.md).

**Modify**
- The reader, checker, `fmt`, exporters, diff, Rust API, and Python and Node query APIs carry identity metadata. Canonical formatting preserves identity fields, enum-value metadata, and both import forms; the adjacent `mappings.yaml` is read in order and projected, but is not rewritten by `fmt`.
- Import diagnostics, mapping diagnostics, and lock diagnostics name the file and line they point into.
- [04](04-schema-language.md) and [07](07-commands-and-api.md) describe the new fields and commands.

**Delete**
- The `graph` command leaves the plan. Nothing needs it yet.
- Package commands move to Phase 03, so this phase covers reuse within the repository and its lock file.

**Document**
- An import and mapping guide, with one worked example.
- An external-reasoner workflow: export to OWL, then run an optional reasoner such as Protégé or Open Ontologies. No reasoner is required.
- A design note for JSON-LD and PROV-O, stating their loss and provenance contracts, before any code.

**Verify (exit)**
1. Import tests: a two-file and a three-file cycle are refused; a changed transitive import and a missing file are refused; a lock refresh accepts the new contents.
2. Identity tests: a rename that keeps its IRI is classified as cosmetic; removing or changing an IRI is breaking.
3. `diff --fail-on breaking` passes on twenty import and identity change cases, with the expected categories recorded in [19](19-phase02-implementation.md).
4. The LinkML export of the shop loads in LinkML's own tools: `linkml-lint` 1.12.1 reports no errors.
5. Two example projects import one shared ontology at a pinned revision. Rust, Python and Node produce the same golden output.

**Current status (2026-12-16):** the Phase 02 build and all five exit checks are complete. Recursive local imports, pinned Git imports, identity-aware diff, evidence-checked mappings, LinkML own-tool validation, the 20-case matrix, and cross-language shared-import parity are implemented and tested. The optional external-reasoner workflow from the Document list is documented in [22](22-external-reasoner.md) as a manual external-tool workflow with no execution integration (ADR-019). The JSON-LD/PROV-O design note remains unwritten and is not part of these exit checks. Package commands are implemented in Phase 03 ([21](21-packages.md)).

## 5 · Phase 03 · Narrow integrations on evidence

**Goal:** add integrations only where a real user asks for one.

Each item starts only when its trigger holds, and the decision is recorded in [14](14-decisions.md).

**Current status (2026-12-16):** Phase 03 implementation and verification are complete. The read-only MCP server is implemented as the first Phase 03 integration; the owner asked to start Phase 03 for read-only agent access, ADR-017 records the trigger and boundary, and [20](20-mcp-server.md) documents the six tools. The offline package core and the CLI commands `pkg add`, `pkg check`, and `pkg update` with the shared `ontology.lock.json` format 3 contract are implemented and documented in [06](06-packages-and-networks.md) and [07](07-commands-and-api.md). The checked-in package-sharing fixtures in `examples/package-share/` and the standard-library offline runner `scripts/test_packages.py` are documented in [21](21-packages.md). Locally, that runner verifies both ecosystems, the package-to-package dependency, changed ontology and mappings detection, and an automated three-clone Git-sharing simulation with a clean CI-style clone; this is an automated local simulation, not a human team study or registry publication. Exit checks 1-4 passed locally and in remote CI on PR [#4](https://github.com/0xPolybit/lattice/pull/4), commit `f680466`, in [GitHub Actions run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557), with all 17 checks passing on Linux, macOS, and Windows; see [23](23-phase03-verification.md). The current CI workflow gate runs on Windows only (`windows-latest`); Linux and macOS CI checks are deferred to be added later. The external-reasoner workflow is documented only in [22](22-external-reasoner.md), with no embedded reasoner, subprocess execution, new dependency, or claimed reasoner run (ADR-019). Declarative metrics and actions remain untriggered and unimplemented (ADR-020); because no user workflow trigger exists, they are not a blocker to Phase 03 exit.

**Build (each with its trigger)**
- A read-only MCP server: list, show, check, query and export, plus draft proposals. It writes nothing and accepts no reviews. Trigger: a user asks for agent access.
- A reasoner step through an external reasoner, after the Phase 02 imports exist. Trigger: a user needs entailment checks on a change. The manual workflow is documented in [22](22-external-reasoner.md) only; no execution integration (ADR-019).
- Package commands, `pkg add`, `pkg check` and `pkg update`, for PyPI and npm packages with a lock file. Trigger: two packages exist and a second team uses them. Implemented; see [21](21-packages.md).
- A declarative metric or action, only for a workflow that someone runs today, with no hidden execution. Untriggered and unimplemented; no syntax or runtime (ADR-020).

**Modify:** nothing in the core. Each integration is additive.

**Delete:** the plugin protocol and the SPARQL flag leave the roadmap unless a user asks for them (Phase 04).

**Document:** the MCP safety boundary (read-only, no secrets in responses, hosted-model consent unchanged) in [20](20-mcp-server.md); the setup for the external reasoner and what it does not check in [22](22-external-reasoner.md).

**Verify (exit)**
1. **Complete (2026-12-16):** a test lists every advertised MCP tool and fails if any tool is not read-only; the closed `Tool` enum maps every variant to `ToolAccess::ReadOnly`, and source guards cover `src/mcp/tools.rs`, `src/mcp/view.rs`, and `src/mcp/mod.rs`. See [20](20-mcp-server.md). Verified locally and in the remote CI run on commit `f680466` ([verification record](23-phase03-verification.md)).
2. **Complete (2026-12-16):** the Rust test suite, formatting check, Clippy, and `python scripts/test_local.py --ci-core` (including a clean Cargo install) pass with no external reasoner installed; the MCP server invokes no reasoner. Verified locally and in the remote CI run on commit `f680466` ([verification record](23-phase03-verification.md)).
3. **Complete (2026-12-16):** `pkg check` detects a package whose installed ontology or mappings changed since its lock was written, refuses stale/malformed locks, and writes nothing; `pkg add` and `pkg update` preserve the locked contract. `scripts/test_packages.py` exercises the installed Python and npm fixture packages, their package-to-package dependency, and the committed format 3 fixture lock offline. Verified locally and in the remote CI run on commit `f680466` ([verification record](23-phase03-verification.md)).
4. **Complete as an automated simulation (2026-12-16):** `scripts/test_packages.py` builds local package snapshots, installs them offline into isolated environments, and runs `pkg check` in three separate local Git clones of `examples/package-share/consumer` at a local commit, plus a clean CI-style clone. It requires all three clones to pass, then changes only one clone's installed ontology or mappings with the version unchanged and requires that clone to exit 1 while the other two still pass. This is an automated local simulation, not a human team study or registry publication; the package-sharing checks passed in the remote CI run on commit `f680466` ([verification record](23-phase03-verification.md)), and no human team-use claim is made.

**Closure / deletion review (2026-12-16):** No runtime code exists for `lattice graph`, plugins, or SPARQL; no new features were implemented for Phase 03 closure. Stale references to a planned `lattice.lock`, package-prefix imports, `[sources]` overrides, `load_package`, and the `lattice graph` command were removed or reconciled in Slices 1-3 and this slice where they described current behavior; the plugin protocol and SPARQL flag are left out of the roadmap unless a user asks (Phase 04). Declarative metrics and actions remain untriggered (ADR-020) and are not a blocker to Phase 03 exit because no user workflow trigger exists. Phase 03 implementation and verification are complete: local exit checks passed and remote CI passed on PR [#4](https://github.com/0xPolybit/lattice/pull/4), commit `f680466`, in [run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557) ([verification record](23-phase03-verification.md)).

## 6 · Phase 04 · Conditional stores and extensions

Only on measured need.

**Plan (2026-12-17):** [24 · Phase 04 conditional extensions plan](24-conditional-extensions-plan.md) is the Phase 04 planning artifact. The original plan was planning only and did not start a candidate; the planning text is retained there. **Owner update (2026-12-17):** the owner explicitly directed implementation of Candidate A while the recorded Phase 1 warm median `0.446 s` still meets the one-second target. ADR-021 records that SQLite is implemented only as a strictly opt-in, off-by-default derived accelerator; JSONL remains authoritative. The owner also directed the bounded Candidate B plugin boundary and one separate reference plugin under ADR-022 using a local Markdown wiki-folder source (no live service or network dependency); plugins remain explicit opt-in and unsandboxed. The owner also directed Candidate C under ADR-023 while no prior SPARQL workflow request was recorded: the optional off-by-default `sparql` feature is a local in-memory read-only `SELECT`/`ASK` query over the existing OWL/Turtle export projection only, with no embedded reasoner, network/federation/update, record querying, default dependency, MCP/binding/config exposure, artifact publication, or feature-on CI. No feature-on SQLite CI, plugin binding/MCP exposure, persistent plugin config/consent, artifact publication, or registry publication is approved.

- **SQLite store (optional derived accelerator):** implemented as the off-by-default Cargo feature `sqlite` (`rusqlite` 0.37.0 with bundled SQLite) behind `lattice query --accelerator sqlite`; cache `.lattice/records-index.sqlite3` is derived and rebuildable from JSONL, `forget` removes it, writes/import/delete invalidate by fingerprint, links are refused, and suspect/unwritable caches fall back to the existing JSONL/index path. Default builds, bindings, and MCP are unchanged and never create or read it (ADR-021). Verification and feature-on benchmark sanity are recorded in [25](25-phase04-sqlite-verification.md); the default index benchmark still meets the target.
- **Plugins** (optional, explicit source plugins): implemented as the opt-in `lattice ingest <input> --plugin <path>` boundary with `--plugin-timeout` (default 60 s) and per-run `--consent-plugin`, protocol v1 JSON Lines (`--describe` plus request `protocol`/`input` -> existing document format), unsandboxed warning/confirmation, no `PATH` search/auto-install/saved consent, `LATTICE_*` environment stripping, bounded output/stderr/timeout, child kill/wait, and atomic publish only after successful exit and full validation. The single separate reference package `plugins/local-wiki/` reads local Markdown notes offline and is not in the core crate or lockfile. Default builds, ingest behavior without `--plugin`, bindings, and MCP are unchanged (ADR-022; verification [26](26-phase04-plugins-verification.md)). Registry publication of the plugin package remains owner-gated.
- **SPARQL behind a feature flag (optional, owner-directed):** implemented as the off-by-default Cargo feature `sparql` (`oxigraph` 0.5.13 with default features disabled + `spargebra` 0.4.8) behind `lattice sparql --query <FILE|->` in feature-on builds. It reuses `lattice export owl` for an in-memory, read-only, asserted-triples-only dataset; accepts only `SELECT`/`ASK` on the default graph and returns SPARQL 1.1 Query Results JSON; refuses update/`LOAD`, `CONSTRUCT`, `DESCRIBE`, `SERVICE`, `FROM`/`FROM NAMED`, `GRAPH`, and custom extension functions before execution; enforces 64 KiB query text, 5 s deadline, 1,000 rows, and 1 MiB output limits without truncation. No embedded reasoner, records/`--as-of` querying, network/federation, HTTP endpoint/graph-store protocol, config, MCP/binding exposure, default dependency/artifact change, or feature-on CI (ADR-023; verification [27](27-phase04-sparql-verification.md)).

## Phase 05 · Release readiness

Prepare and verify the default distribution from local artifacts. See the [Phase 05 plan](28-release-readiness.md) for acceptance checks and public release gates.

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
| Human usability stays unmeasured | The owner accepted clearly labeled AI proxies for Phase 01; keep human timing separate if collected later. |
| Query speed limits the product | Owner threshold first, a rebuildable index second, SQLite only on evidence; the 0.446 s target remains met, so SQLite stays an off-by-default opt-in derived accelerator (ADR-021). |
| Source plugins are mistaken for sandboxed or auto-discovered | Explicit `--plugin` file path only with no PATH scan/discovery/auto-install/saved consent; unsandboxed warning and confirmation; per-run `--consent-plugin`; `LATTICE_*` stripped; bounded output/stderr/timeout with child kill and atomic publish; no MCP/bindings surface; one separate reference package (ADR-022). |
| SPARQL bloats dependencies or becomes a hidden network/reasoner feature | Off-by-default feature with Oxigraph default features (RocksDB/HTTP client) disabled, `spargebra` pinned to Oxigraph's version; licence/size audit recorded; local in-memory OWL projection only; pre-execution refusals and 64 KiB/5 s/1,000-row/1 MiB caps; docs state lossy projection and no reasoner/MCP/bindings/records (ADR-023). |
| LinkML or JSON-LD loses meaning | The projection docs state what is lost. A design note comes before code. |
| Scope creeps back toward enterprise features | The non-goals in section 7. A change needs a decision record. |
| The name conflicts with a trademark | The owner's search runs before publishing. |

## 11 · Owner decisions and remaining external items

Recorded: the under-one-second warm query target; the clinic appointment example; product catalog, clinic scheduling, and library lending as synthetic drafting domains; and AI proxy evaluations in place of human sessions for this phase. The references and proxy scores are labeled accordingly. Also recorded (2026-12-17): owner direction to implement Candidate A as a strictly opt-in, off-by-default derived SQLite accelerator under ADR-021 while the benchmark target remains met; no migration, binding/MCP/config exposure, feature-on artifact publication, registry publication, or feature-on CI is approved. Also recorded (2026-12-17): owner direction to implement the bounded Candidate B explicit opt-in source-plugin boundary and one separate local Markdown wiki reference plugin under ADR-022 with no live service/network dependency; plugins are unsandboxed with per-run consent and no PATH scan, saved consent, binding/MCP exposure, or registry publication. Also recorded (2026-12-17): owner direction to implement Candidate C under ADR-023 while no prior SPARQL workflow request was recorded, as the optional off-by-default local read-only SPARQL query over the OWL/Turtle export projection only, with shop golden `SELECT`/`ASK` queries, no reasoner/network/federation/update/records, and no MCP/binding/config/default-dependency/artifact/feature-on CI changes.

Registry publication and install checks remain an external release action. Trademark results and the private reporting contact for `SECURITY.md` are still needed before launch. Human usability evidence may be collected later, but is not required for the owner-approved Phase 01 proxy check.
