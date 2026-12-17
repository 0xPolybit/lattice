# 13 · Roadmap and decisions

> **Status:** blueprint v1.2 · Phase 01 in progress · Phase 03 implementation and verification complete (remote CI passed on PR #4, commit `f680466`, [run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557)) · the read-only MCP server and offline package commands/fixtures are implemented · external-reasoner workflow documented only · the pre-Phase 01 product is described below as Phases 0 to 2 · forward work is in [18](18-development-plan.md)

## 1 · Decisions made

On 2026-11-28 the project owner agreed with the recommendation on each of the five open questions. These decisions are now part of the blueprint.

| Question | Decision | What it changes |
|---|---|---|
| Name and packages | The project is **Lattice**. The packages are `lattice-ontology` on PyPI, npm, and crates.io. The Python import is `lattice_ontology`, and the command is `lattice`. | Package names throughout ([10](10-install-and-distribution.md)). Names are reserved by publishing the first release. A trademark search is a launch step (section 4). |
| Schema language | Lattice has its own simple YAML language ([04](04-schema-language.md)). A LinkML export was originally planned for Phase 4; a one-way export was implemented in Phase 02 ([19](19-phase02-implementation.md)). | No LinkML dependency in version 1. |
| First audience | **1. App developers**, including people who publish packages for them. **2. Domain experts.** **3. Small teams.** Enterprise is deferred. | The order of work in section 3, and the examples in [12](12-examples.md). |
| Licence | Keep **MIT**, as in the repository's `LICENSE` file. Dependencies stay permissive: MIT, Apache-2.0, BSD, ISC, Unicode-3.0, or CDLA-Permissive-2.0 for HTTPS root certificates. | [11](11-security-and-privacy.md) and ADR-013 |
| AI drafting | **Off by default.** Local models come first, and Ollama is the recommended option. A hosted model needs consent on every run. | [08](08-ai-drafting.md) and ADR-006 |

## 2 · Who it is for, phase by phase

| Phase | Main audience | What they can do |
|---|---|---|
| 0 | App developers | Install, check, and export a model. Use it from Python or Node. |
| 1 | App developers | Store, import, and query records. |
| 2 | Domain experts, with developers' help | Draft from documents, and review the draft. |
| 3 | Small teams | Share models as packages, and check them in continuous integration. |
| 4 | Everyone | Plugins, an SQLite option, and the LinkML export. |

Enterprise features remain deferred ([later/](later/README.md)). The LinkML export was implemented in Phase 02; current Phase 04 scope is tracked in [18](18-development-plan.md), where SQLite is an owner-directed, strictly opt-in off-by-default derived accelerator only (ADR-021; the recorded 0.446 s benchmark target remains met), explicit opt-in unsandboxed source plugins and one separate local-wiki reference package are implemented by owner direction (ADR-022; no live service/network dependency), and the owner-directed optional off-by-default local read-only SPARQL query over the OWL export projection only is implemented under ADR-023 (no reasoner/network/federation/update/records, no MCP/bindings/config/default dependency/artifact/feature-on CI changes; verification [27](27-phase04-sparql-verification.md)).

## 3 · Phases

Each phase ends when its exit criteria pass, not when a date arrives. Numbers are targets to test, not promises.

The project has entered Phase 01. The sections below record the earlier product and its phase status. Current work and decisions from Phase 01 onward are in [18 · Development plan](18-development-plan.md), which replaces the Phase 3 and Phase 4 entries here. The first Phase 03 integration, the read-only stdio MCP server (`lattice mcp`), is implemented; its boundary is in ADR-017 and [20](20-mcp-server.md). Offline package resolution, the package commands, and package-sharing fixtures are also implemented ([06](06-packages-and-networks.md), [21](21-packages.md)). The optional external-reasoner workflow is documented only in [22](22-external-reasoner.md) (ADR-019), with no reasoner execution integration or dependency; declarative metrics and actions remain untriggered (ADR-020). Phase 03 implementation and verification are complete: local checks passed and remote CI passed on commit `f680466` in [run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557) ([verification record](23-phase03-verification.md)).

### Phase 0 · Language and command line

**Audience:** app developers.

**Build.** The schema reader, with a parser chosen by a spike ([14](14-decisions.md), ADR-011). The checker, with error codes and hints. The `init` templates. The commands `check`, `show`, `fmt`, `add`, `diff`, and `export`, covering OWL, SHACL, JSON Schema, Python, TypeScript, and Markdown. The Rust library. The Python and Node libraries, with `check`, `add`, and a basic `query`. Installation through PyPI, npm, and cargo.

**Exit criteria.**

- The shop example checks and exports the same way in Rust, Python, and Node, confirmed by golden files.
- `pip install`, `npm install`, and `cargo install` work on Linux, macOS, and Windows, in continuous integration (the current CI gate runs on Windows only; Linux and macOS CI checks are deferred to be added later).
- The SHACL export passes pySHACL on the sample models, and the OWL export opens in Protégé.
- Tests with known YAML bomb files pass.
- At least 90% of the error cases in the test set carry a hint.
- The owner accepted AI proxy walkthroughs in place of the planned first-time-user checks. The [AI usability report](phase1-ai-usability.md) and [tutorial/review proxy report](phase1-ai-proxy-evaluation.md) record the limits; no human completion time is claimed.

### Current Phase 0 status

Reviewed against the repository on 2026-12-12. The full GitHub Actions matrix, including competency questions in the clean-install core run, passed in [run 48960987162](https://github.com/0xPolybit/lattice/actions/runs/48960987162).

The matrix results recorded in this section are historical. The current CI workflow runs on Windows only (`windows-latest`); Linux and macOS CI checks are deferred to be added later.

| Requirement | Repository status | Remaining work |
|---|---|---|
| YAML reader, checker, diagnostics, and Phase 0 commands | Implemented: `init`, `check`, `show`, `fmt`, `add`, `diff`, and `export` | None identified in this review |
| Rust library and Python and Node bindings | Implemented, with matching schema checks, edits, exports, and basic schema queries | None identified in this review |
| Fast local verification | `python scripts/test_local.py` runs the Rust tests, builds the CLI, checks the shop schema and records, runs each example's competency questions, and compares all six CLI exports with their golden files. It needs Python 3.10+ and stable Rust; no Python or Node binding build is required. | Run after core changes; CI calls the full mode |
| Six exports and cross-language golden coverage | All Rust, Python, Node, and website jobs passed in [GitHub Actions run 48960987162](https://github.com/0xPolybit/lattice/actions/runs/48960987162), including Rust core on Linux, macOS, and Windows. | Repeat on changes |
| One version across package manifests | `scripts/check_versions.py` is part of the full core CI workflow; the workflow passed in [run 48960987162](https://github.com/0xPolybit/lattice/actions/runs/48960987162). | Repeat on changes |
| Install/build on Linux, macOS, and Windows | Cargo, Python, and Node build/install jobs passed across the CI matrix in [run 48960987162](https://github.com/0xPolybit/lattice/actions/runs/48960987162). | Packages remain unpublished; registry installation checks still require an approved release. |
| SHACL and OWL interoperability | Python's pySHACL checks pass; automated OWL parsing passes; Protégé 5.6.9 opened the shop export on Windows on 2026-12-02; the latest CI matrix passed in [run 48960987162](https://github.com/0xPolybit/lattice/actions/runs/48960987162). | Repeat on exporter changes |
| YAML bomb resistance | Known bomb and malformed-input fixtures pass locally and in the full Rust CI job in [run 48960987162](https://github.com/0xPolybit/lattice/actions/runs/48960987162). | Repeat on parser changes |
| Error hints | The local corpus check passes for LAT-E001 through LAT-E020 and requires non-empty help on every error diagnostic; this exceeds the 90% target | Review wording when changing diagnostics; no lexical scoring rule is used |
| Shop tutorial | CLI steps and expected outputs are checked locally and written up in [16](16-shop-tutorial.md); the owner accepted AI proxy walkthroughs | No human completion time was measured |

Phase 0 feature implementation is complete: no missing product feature was identified, both local-runner modes pass on Windows, and the remote matrix passed in the run above. The remaining phase exit criterion is registry publication and install verification, which is an external release action listed in section 4 and has not been done. The owner accepted AI proxy walkthroughs for the tutorial check; no human time is reported.

### Scope review of the current implementation

- The command set, schema features, exporters, edit behavior, and `diff` rules match the Phase 0 plan. Phase 1 JSONL record operations, `check-data`, CSV/JSON import, query, and forget are implemented. Rust, Python, and Node expose record queries. Phase 2 local/export ingestion, Git and PDF sources, heuristic and model-assisted drafting, and evidence-backed review are implemented. Phase 03 contributes the read-only `lattice mcp` stdio server, offline package resolution with the package commands and sharing fixtures, and documentation of an optional external-reasoner workflow ([22](22-external-reasoner.md)) without execution integration; declarative metrics/actions and enterprise services remain later or untriggered work. Phase 04 Candidate A adds only an owner-directed, off-by-default optional derived SQLite query accelerator (`sqlite` feature; ADR-021) while JSONL stays authoritative; it is not exposed through MCP or bindings. Phase 04 Candidate B adds an owner-directed, opt-in CLI source-plugin boundary (`lattice ingest --plugin` protocol v1, confirmation, unsandboxed, no PATH scan/saved consent/MCP/bindings) and one separate offline Markdown wiki reference package `plugins/local-wiki/` (ADR-022). Phase 04 Candidate C adds the owner-directed, off-by-default optional `sparql` feature and `lattice sparql --query` in feature-on builds only: a local in-memory read-only `SELECT`/`ASK` query over the existing OWL/Turtle export projection (asserted schema triples only), with query/time/row/output limits and pre-execution refusals, no reasoner/records/network/federation/update, and no MCP/bindings/config/default dependency/artifact/feature-on CI changes (ADR-023). The informational landing page is a separate Vite site.
- The reader's file-size and nesting limits, bomb fixtures, complete error corpus, and full hint coverage improve reliability for the specified reader and diagnostics. Keep them.
- `add` preserving comments and the exporters refusing designs they cannot represent improve the documented editing and interoperability behavior. Keep them.
- The Node release guard and platform packages add release checks beyond the command-line feature list. They protect Phase 0 distribution by checking the actual npm tarball contents, platform module headers, and included licences. Keep this release support.
- The package-version guard adds no user-facing feature, but it enforces ADR-015 before releases and prevents the Rust, Python, Node, lockfile, or platform packages from drifting apart. Keep it.
- The previous hint gate used word-count and filler heuristics to guess whether prose was useful. Those rules did not measure whether a fix was helpful and imposed arbitrary constraints, so they have been removed. The gate now checks the roadmap requirement directly: a non-empty hint on each error diagnostic.
- The Node API is synchronous for Phase 0 schema operations, matching the Rust and Python APIs. Phase 0 accepts one schema of at most 1 MiB. Phase 1 record I/O will determine whether binding calls need asynchronous APIs; the schema API remains synchronous.
- The 2026-12-10 [ontology research and product-direction review](17-ontology-research-and-product-direction.md) recommends keeping the local-first schema-first core, prioritizing package reuse and external-reasoner integration, and treating Phase 2 implementation and its still-open evaluation as separate statuses. These are recommendations, not new owner decisions.

### Phase 1 · Records

**Audience:** app developers.

**Build.** The JSON Lines store, with add, link, unlink, and delete. `check-data`. `import` from CSV and JSON. `query`, with filters, `--follow`, and `--as-of`. `forget`. The query functions in the libraries.

**Current implementation status (2026-12-12).** JSONL replay and writes, `check-data`, CSV/JSON import, query, forget, and Rust/Python/Node query functions are implemented. Import/query output round-trip tests pass. The rebuildable equality index meets the owner's warm-query target: `0.446 s` median over one million operations, with a `6.723 s` first build; see [the Phase 1 benchmark](phase1-benchmark.md). The owner accepted four independent AI usability judgments in place of the planned new-user sessions; all four ontologies passed an independent `lattice check`. See the [AI usability report](phase1-ai-usability.md).

**Exit criteria.**

- Round-trip tests pass for import, query, and export; see the CLI integration suite and the binding tests.
- A benchmark of one million operations is recorded, with its hardware and data size; see [the Phase 1 benchmark](phase1-benchmark.md).
- A warm selective equality query over one million operations has a median latency under one second on the benchmark machine; the JSONL logs remain the source of truth and the index is rebuildable. The first query after data changes is slower because it creates the index.
- At least ten competency questions across the shop and clinic appointment examples pass through the local and CI runners.
- Original usability target: run five short sessions with new users and measure time to a first valid ontology; see the [human-session protocol](phase1-user-sessions.md). On 2026-12-04, the owner accepted four independent AI judgments as a substitute for this phase's exit check; the [AI usability report](phase1-ai-usability.md) records the results. This closes Phase 1 by owner decision, but does not represent measured human usability.

### Phase 2 · Drafting and review

**Audience:** domain experts, with developers' help.

**Build.** `ingest` for folders, ChatGPT and Slack exports, git repositories, and PDF text through `pdftotext`. `draft` with the `ollama` and `openai-compatible` providers, and the heuristic baseline. `review`. Grounding and caching. Consent on every hosted run.

**Current implementation status (2026-12-12).** `lattice ingest` reads local Markdown, text, CSV, JSON, and JSONL files, ChatGPT and Slack JSON ZIP exports, tracked Git revisions, and PDF text via `pdftotext`. It replaces `.lattice/ingest/documents.jsonl` only after the source is fully read. `lattice draft` supports the offline heuristic baseline, local Ollama, and OpenAI-compatible chat completions. Model output must include exact source quotes; only grounded quotes count toward support, invalid model responses are retried once and then skipped, and valid responses are cached under `.lattice/cache/`. Remote endpoints require consent on each invocation. `lattice review` displays support and source quotes, checks the final ontology, and writes accepted proposals only after confirmation. The automated consent and verified-quote exit checks are mapped to their tests in [08](08-ai-drafting.md).

**Exit criteria.**

- The offline heuristic is evaluated on three synthetic domains against AI-authored reference designs; its proxy scores and limitations are published in [the Phase 1 drafting evaluation](phase2-evaluation.md). No model-provider condition or human review time is claimed.
- A test confirms that no proposal is accepted without a verified quote.
- A test confirms that no hosted call is made without consent on that run.
- An AI proxy walkthrough of draft review is documented separately from human usability evidence. No human review time is claimed.

### Phase 3 · Packages and teams (superseded by [18](18-development-plan.md))

**Audience:** small teams.

**Status note (2026-12-16):** Historical blueprint. `pkg add`, `pkg check`, and `pkg update` with the shared format 3 `ontology.lock.json` are implemented ([21](21-packages.md)), using plain imported names and no source overrides. There is no `graph` command and no `lattice.lock` file.

**Build.** `pkg add`, `pkg check`, and `pkg update`. Discovery for PyPI and npm packages. `imports`, `mappings.yaml`, `graph`, and the lock file.

**Exit criteria.**

- Two example packages, one on PyPI and one on npm, depend on each other. A third project uses both after a clean install.
- `pkg check` detects a package that has changed.
- `diff --fail-on breaking` is tested on twenty change cases.
- A team of three shares a package through git, and runs `pkg check` in continuous integration.

### Phase 4 · Extensions (superseded by [18](18-development-plan.md))

**Audience:** everyone.

**Status note (2026-12-16; updated 2026-12-17):** Historical blueprint. The LinkML export is implemented in Phase 02 ([19](19-phase02-implementation.md)). The owner-directed opt-in source-plugin boundary and one separate local-wiki reference package are implemented under ADR-022 (`lattice ingest --plugin`, unsandboxed with confirmation, no MCP/bindings). SPARQL is implemented by owner direction only as an optional, off-by-default local read-only query over the OWL export projection under ADR-023 (feature-gated `lattice sparql --query`; no reasoner/network/federation/update/records, no MCP/bindings/config/default dependency/artifact/feature-on CI changes; [27](27-phase04-sparql-verification.md)).

**Build.** The plugin protocol, with one issue-tracker plugin and one wiki plugin, each as a separate package. The SQLite store. Optional SPARQL, behind a feature flag. The LinkML export. The informational site in `web/` is already present and remains separate from the core.

**Exit criteria.** A plugin written by someone outside the project works without any change to Lattice. The LinkML export of the shop example loads in LinkML's own tools.

## 4 · Launch checklist

Before the first public release:

- [ ] Publish `lattice-ontology` on PyPI, npm, and crates.io. Publishing reserves the names.
- [ ] Run a trademark search for "Lattice" in software classes. This is a legal check for the owner or a lawyer, and it has not been done yet.
- [ ] Check that the MIT `LICENSE` file is present in every published package.
- [ ] Add a `SECURITY.md` file with a private reporting address.
- [x] Add RustSec advisory and licence checks with `cargo deny` to the Release readiness workflow.
- [ ] Run the Release readiness workflow on the release commit before publication.
- [ ] Set up trusted publishing on PyPI, provenance on npm, and a scoped token on crates.io.
- [ ] Pass the install tests on every platform listed in [10](10-install-and-distribution.md).
- [x] Write a [changelog](../CHANGELOG.md) and a short [getting-started guide](../README.md#quick-start).

## 5 · Later, and not planned now

- **Enterprise profile:** a shared server, access control, audit, residency, and federation. The earlier design is archived in [later/](later/README.md).
- **A browser playground,** built with WebAssembly.
- **A graphical editor.** Until then, Protégé covers experts through the OWL export.
- **Spreadsheet review for domain experts,** if the Phase 2 testing shows that it is needed.
- **Language features:** relations with their own attributes, multiple inheritance, rules between values, and unit conversion.

## 6 · Risks

| Risk | What we will do |
|---|---|
| Drafting is weaker than hoped | Keep the heuristic baseline. Report results honestly. Keep review mandatory. |
| Installation fails on some platform | Continuous-integration matrix. Source build as the fallback. |
| The YAML parser has problems | Spike first. Switch to the other candidate if needed. |
| Scope creeps back toward enterprise features | The non-goals in [01](01-users-and-goals.md). A change needs a decision record. |
| Plugins are misused | Confirmation before first use. Documentation that says plugins are not sandboxed. |
| Optional SPARQL is mistaken for a network endpoint or OWL reasoner | Off-by-default feature, in-memory OWL/Turtle projection only, pre-execution refusals of update/network/`SERVICE`/`FROM`/`GRAPH`/custom functions, hard limits, no MCP/bindings/default artifact; docs state lossy projection and no reasoner (ADR-023). |
| Users expect a graphical editor | The OWL export works with Protégé in version 1. A playground later, if asked for. |
| The name conflicts with an existing trademark | The trademark search in section 4, before launch. |
| Hosted-model use without consent | The final endpoint is parsed before classifying it as local or hosted. Consent is required on every hosted run; Lattice writes no model-request log. |

## 7 · Team decisions in Phase 0

These are engineering choices the team settles with tests. They are not questions for the owner.

- The YAML parser: **decided on 2026-11-28** as saphyr's event parser, `saphyr-parser`. See [ADR-011](14-decisions.md) and the [spike results](../spikes/yaml-parser/RESULTS.md).
- The wording of error messages and hints.
- Phase 1 exit-check work. JSONL storage, validated writes, `check-data`, CSV/JSON import, queries, and forget are implemented; see [05](05-data-and-storage.md).
- The SHACL export details for each constraint.
