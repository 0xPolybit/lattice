# 24 · Phase 04 conditional extensions plan

> **Status:** planning artifact · 2026-12-17 · Candidate A **implemented by explicit owner direction as an optional, off-by-default feature** (ADR-021), Candidate B **implemented by explicit owner direction as an opt-in unsandboxed plugin boundary plus one separate local-wiki reference package** (ADR-022, no live service/network), and Candidate C **implemented by explicit owner direction as an optional, off-by-default local read-only SPARQL query over the OWL export projection only** (ADR-023) · planning text retained as the original record · Phase 04 source: [18 · Development plan](18-development-plan.md) section 6 · decisions: [14 · Decisions](14-decisions.md) ADR-003, ADR-008, ADR-009, ADR-013, ADR-017 to ADR-023

This document is the implementation-ready plan for **Phase 04 · Conditional stores and extensions**. The planning text below was written when no trigger was met: it did not approve or start any Phase 04 candidate, and each candidate normally needs its own trigger evidence and a new owner-approved decision record before runtime work begins. **Owner update (2026-12-17):** the owner explicitly directed implementation of Candidate A while the recorded 0.446 s warm median still meets the one-second target. ADR-021 records that SQLite is a strictly opt-in, off-by-default derived accelerator only; JSONL remains authoritative; no migration, binding, MCP, config, feature-on artifact publication, registry publication, or feature-on CI is approved. **Owner update (2026-12-17, Candidate B):** with no named external service previously recorded, the owner directed the bounded opt-in plugin boundary plus one separate reference plugin under ADR-022; the concrete reference trigger is a local Markdown wiki-folder source in `plugins/local-wiki/`, offline with no live service or network dependency, and all plugin boundaries remain opt-in and unsandboxed with no discovery, saved consent, binding, MCP, or registry publication approval. **Owner update (2026-12-17, Candidate C):** with no prior SPARQL workflow request recorded, the owner directed implementation of the optional off-by-default `sparql` feature under ADR-023 using the checked-in shop OWL projection SELECT/ASK queries as the bounded worked example. It remains a strictly local, in-memory, read-only query over the existing OWL/Turtle export projection with no embedded reasoner, no network/federation/update, no record querying, no MCP/binding/config exposure, no default dependency or artifact change, and no feature-on CI job; verification is in [27](27-phase04-sparql-verification.md).

Tags used below:

- **Verified:** checked against the repository and documents named in the text on 2026-12-17 (main at commit `176e940`).
- **Recommendation:** the proposed implementation choice if the trigger is met; it is not current behavior.
- **Owner-gated:** requires an explicit owner decision before work starts.
- **Conditional / unimplemented:** no code, dependency, flag, configuration, or test exists now.

## 1 · Inherited state from Phase 03

The following facts are **verified** and bound what Phase 04 may change.

| Area | Current state | Evidence |
|---|---|---|
| Phase 03 | Implementation and verification are complete. Remote CI passed on PR [#4](https://github.com/0xPolybit/lattice/pull/4), commit `f680466`, in [run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557), with 17 checks on Linux, macOS, and Windows. | [18](18-development-plan.md), [23](23-phase03-verification.md) |
| Read-only MCP | `lattice mcp` is a local stdio JSON-RPC server with one closed six-tool registry. Every `Tool` maps to `ToolAccess::ReadOnly`; handlers use only the read-only `ProjectView`. `query_records` reads JSONL logs directly without the project lock and without reading or writing `.lattice/records-index.bin`. MCP writes nothing, uses no network, model provider, or reasoner, and accepts no path, consent, provider, or write argument. | [20](20-mcp-server.md), ADR-017 in [14](14-decisions.md), `crates/lattice-ontology/src/mcp/tools.rs`, `src/mcp/view.rs`, `src/mcp/mod.rs` |
| Packages and reuse | Local imports, pinned Git imports, installed npm and PyPI ontology package imports, and the single committed `ontology.lock.json` (format 2 for local/Git, format 3 with packages) are implemented. `pkg add`, `pkg check`, and `pkg update` resolve installed metadata offline; Lattice never invokes `pip`, `npm`, `cargo`, a registry, or installed package code. The team-sharing check is an automated three-clone local simulation, not a human study. | [06](06-packages-and-networks.md), [21](21-packages.md), ADR-018 in [14](14-decisions.md) |
| Registry publication | Packages are unpublished. `crates/lattice-ontology/Cargo.toml` sets `publish = false`; installs are from source. Publication and registry install checks are owner-gated release actions. | [10](10-install-and-distribution.md), [13](13-roadmap-and-decisions.md), [23](23-phase03-verification.md) |
| CI | The current workflow gate runs on Windows only (`windows-latest`). The core job runs `python scripts/test_local.py --ci-core`; Python and Node jobs run on Windows; the website builds on Windows. Linux and macOS CI checks are deferred to be added later. The earlier three-OS matrix result is historical. | `.github/workflows/ci.yml`, [23](23-phase03-verification.md) |
| Reasoning and actions | No embedded OWL reasoner, subprocess reasoner, or reasoner dependency exists; the external-reasoner workflow is documentation only. Declarative metrics and actions remain untriggered and unimplemented, with no syntax or runtime. | [22](22-external-reasoner.md), ADR-019 and ADR-020 in [14](14-decisions.md) |
| Record storage | Records are append-only per-class JSONL logs under `data/`; replay computes current state. Writers take `.lattice/records.lock`, validate, append, flush, and restore on partial failure. `forget` atomically removes a record's operations after confirmation. JSONL remains the source of truth. | [05](05-data-and-storage.md), ADR-003 in [14](14-decisions.md), `src/records/store.rs` |
| Query index | A rebuildable equality index lives at `.lattice/records-index.bin`. It stores record offsets and equality postings and is keyed by a BLAKE3 fingerprint of the schema and logs plus a body checksum. Eligible current-state equality queries use it; `--as-of`, range, substring, no useful equality filter, or a broad match use full replay. Writes through Lattice invalidate it automatically; the next eligible query rebuilds it. | [05](05-data-and-storage.md), `src/records/index.rs`, `src/records/query.rs` |
| Measured query performance | On the Phase 1 benchmark machine (HP EliteBook 845 G11, AMD Ryzen 7 8840HS, 31.3 GiB RAM, Windows 11 build `10.0.26300`), one million `put` operations in one 112.3 MiB log returned 1,000 records for `Item where bucket=42`. Warm median was **`0.446 s`** across four warm runs (`0.418`, `0.475`, `0.414`, `0.487 s`), under the owner's one-second target. First query after a change, including index construction, was `6.723 s`; the index is 58.9 MiB. The measured commit was `c0a8cc8`, Lattice `0.1.0`. | [phase1-benchmark.md](phase1-benchmark.md), [05](05-data-and-storage.md) |
| Configuration | `lattice init` writes a placeholder `lattice.toml` that says every setting is optional; no code reads settings from it yet. `lattice.toml` precedence is still a planned design in [07](07-commands-and-api.md). | `src/init.rs`, [03](03-architecture.md), [07](07-commands-and-api.md) |
| Cargo features and dependencies | The workspace has one member crate, `lattice-ontology`. At the Phase 03 baseline its `Cargo.toml` defined no `[features]`, there was no `rusqlite` or Oxigraph dependency, and `oxrdf` and `oxttl` were dev-dependencies only. The optional off-by-default `sqlite` (ADR-021) and `sparql` (ADR-023) features were added on 2026-12-17; default builds still compile neither dependency. | [Cargo.toml](../Cargo.toml), `crates/lattice-ontology/Cargo.toml`, [03](03-architecture.md) |
| Plugins | At the Phase 03 baseline no plugin protocol, loader, executable search, or `--plugin` option existed and Lattice did not search `PATH` for `lattice-source-*`. ADR-009 records the blueprint default of separate programs speaking JSON Lines; [09](09-sources-and-plugins.md) now documents the owner-directed opt-in protocol v1 boundary and reference package under ADR-022 (2026-12-17): explicit `--plugin` path only, confirmation, unsandboxed, no PATH scan/auto-install/MCP/bindings. | [09](09-sources-and-plugins.md), ADR-009 and ADR-022 in [14](14-decisions.md) |
| SPARQL | At the Phase 03 baseline no SPARQL parser, engine, command, feature flag, or dependency existed. The owner-directed optional off-by-default `sparql` feature now exists under ADR-023 (2026-12-17; section 6.1). Search is not a runtime query surface. SHACL `pattern` documentation refers to XPath 2.0/SPARQL regex semantics only. | [03](03-architecture.md), [07](07-commands-and-api.md), [15](15-references.md), [20](20-mcp-server.md) |
| Bindings | Rust, Python (PyO3/maturin), and Node (napi-rs) are thin layers over the core. `Project.query_records` / `queryRecords` expose record queries; record writes and plugins are not in the bindings. No standalone `load_package` API exists. | [03](03-architecture.md), [07](07-commands-and-api.md), `bindings/python/src/lib.rs`, `bindings/node/src/lib.rs` |

## 2 · Evidence and trigger matrix

No candidate starts merely because this plan exists. The table states the exact trigger, current evidence, owner, and decision record required.

| Candidate | Trigger | Current evidence | Trigger met? | Who approves | Decision record before code |
|---|---|---|---|---|---|
| **A · Optional SQLite store** | The rebuildable index fails the owner's measured warm selective-query threshold on the benchmark machine under the protocol in section 4, **and** the owner approves an SQLite slice. First-build cost alone, index size, a larger synthetic dataset, or a slow machine does not trigger it unless the owner approves a new threshold. | Warm median `0.446 s` against the under-one-second target; all four warm runs were under `0.5 s`; first build `6.723 s` is recorded and accepted. Target met. **Owner direction (2026-12-17): implemented anyway as a strictly opt-in, off-by-default derived accelerator under ADR-021; JSONL stays authoritative; no migration/binding/MCP/artifact/CI approval.** | **No (trigger still not met; owner-directed opt-in slice implemented)** | Project owner | ADR-021 in [14](14-decisions.md) records the owner direction, dependency/licence build choice, feature/CLI contract, lifecycle, non-goals, and fallback rules |
| **B · Plugins (issue tracker or wiki)** | A concrete user request for a named issue tracker or wiki source with a named job and test (for example, a specific service export or API the user wants to ingest). A general "plugins would be nice" or this plan is not a trigger. | No named external service request was previously recorded. **Owner direction (2026-12-17): implemented the bounded opt-in plugin boundary and one separate reference plugin under ADR-022, with the concrete local Markdown wiki-folder source as the reference trigger; no live service or network dependency.** Protocol/loader exists for explicit `--plugin` only; no discovery, saved consent, bindings, MCP, or registry publication. | **No named-service trigger; owner-directed opt-in reference slice implemented** | Project owner for the trigger, protocol boundary, and reference plugin scope; registry publication of the separate plugin package remains owner-gated | ADR-022 in [14](14-decisions.md) covers the local wiki reference job, consent UX, protocol v1, limits, unsandboxed warning, environment/secret rule, and separate-package boundary |
| **C · Optional SPARQL behind a feature flag** | A concrete user request to run a SPARQL query against a Lattice projection (or a specific interoperability workflow with an expected query and result). Having OWL/Turtle export or research notes mentioning SPARQL is not a trigger. | No request was previously recorded. **Owner direction (2026-12-17): implemented the optional off-by-default `sparql` feature under ADR-023 using shop OWL projection SELECT/ASK golden queries as the bounded worked example; local in-memory read-only projection query only, with no reasoner, network/federation/update, record mapping, MCP/binding/config exposure, default dependency/artifact change, or feature-on CI.** | **No named external trigger; owner-directed opt-in slice implemented** | Project owner for the feature flag/CLI surface, dependency/licence/build review, and scope | ADR-023 in [14](14-decisions.md) names the owner-directed workflow, Oxigraph/spargebra version and transitive licences, limits, output contract, and no-federation/no-reasoner/no-update boundary |

**Decision-record requirement.** Before any implementation slice for A, B, or C, record a new ADR in [14 · Decisions](14-decisions.md) with an ID after ADR-020 (ADR-021 is the next unused ID today; IDs are assigned sequentially when approved, not reserved here). Each ADR must contain: the verified trigger evidence (benchmark output with machine, commit, version, and timings for A; named user job and test for B/C), the owner approval date, smallest approved scope, dependency and licence decision if any, security and data-lifecycle boundaries, explicit non-goals, acceptance tests, and revisit/deletion conditions. This planning document is not an ADR and grants no approval.

## 3 · Shared Phase 04 rules

- **Recommendation:** start at most one candidate at a time, on its own branch, with its own ADR and verification record. Do not open speculative scaffolding or add dependencies for untriggered candidates.
- **Owner-gated:** new non-default dependencies still need their licence verified against ADR-013, and any change to a non-goal in [18](18-development-plan.md) section 7 needs a decision record. Publishing Lattice or any plugin package to a registry remains owner-gated.
- **Verified:** the default build and existing commands must remain unchanged when an optional feature is off. Default tests, the Windows CI core job, and the existing MCP read-only guarantees are regression gates for every candidate.
- **Verified:** Phase 01-03 records and historical verification pages are not rewritten. A Phase 04 record, when work happens, is appended as a new document and linked from [18](18-development-plan.md) and the docs index.

## 4 · Candidate A · Optional SQLite store

### 4.1 Trigger, evaluation protocol, and recommendation

**Current recommendation (2026-12-17): do not implement SQLite now.** The measured warm selective-query median `0.446 s` meets the owner's under-one-second target on the benchmark machine. Keep the JSONL logs as the source of truth and the rebuildable `.lattice/records-index.bin` equality index. Do not add `rusqlite`, a Cargo feature, a CLI option, or a cache file.

**Owner direction update (2026-12-17).** Despite the trigger not being met and the target still being met, the owner explicitly directed implementation of Candidate A as a strictly opt-in, off-by-default derived accelerator for evaluation. ADR-021 records the decision and its boundaries: optional Cargo feature `sqlite` (off by default), optional bundled `rusqlite`, `.lattice/records-index.sqlite3` derived cache, `lattice query --accelerator sqlite` only in feature builds, JSONL authority, `forget` cache deletion, fallback rules, and no migration/binding/MCP/config/feature-on artifact/registry/feature-on CI approval. Sections below retain the original conditional plan text.

If the index is later suspected of missing the target, the evaluation protocol is fixed before rerunning:

1. Use the release binary built with `cargo build --release --locked -p lattice-ontology --bin lattice` and the unchanged `scripts/benchmark_records.py` on the benchmark machine named in [phase1-benchmark.md](phase1-benchmark.md) (or a successor machine named in the ADR). Record OS build, CPU, RAM, Lattice version, commit, log size, index size, and result count.
2. Run `python scripts/benchmark_records.py --runs 5` twice independently (two fresh temporary projects), keeping the existing one-million-`put`, one-class, 1,000-result dataset and `Item where bucket=42` query. Do not clear the OS file cache, matching the recorded method. Confirm each query returns 1,000 records.
3. Trigger is met only if the **warm median is `>= 1.000 s` in both runs**, or the average of the two medians is `>= 1.000 s`, with all five warm timings and the first-build time recorded. A single noisy run, a slower shared machine, or the `6.723 s` first-build time is not a trigger. Investigate load, disk, and background processes and record the investigation before concluding.
4. The owner reviews the results and either records an ADR approving a bounded SQLite slice or declines and keeps JSONL. The owner may separately approve a new threshold or dataset in a new ADR; until then the trigger remains the recorded one-second warm target.

### 4.2 Smallest coherent scope if triggered

**Recommendation:** a feature-gated **derived acceleration cache**, not a new canonical database and not a data migration.

- Add an optional Cargo feature `sqlite` (off by default) in `crates/lattice-ontology/Cargo.toml`, with `rusqlite` as an optional dependency (0.43.x, MIT, verified candidate in [03](03-architecture.md) and [15](15-references.md); verify the current version, bundled-versus-system SQLite choice, and transitive licences in the ADR). Default builds keep the current dependency graph.
- The cache lives under `.lattice/` as a derived, deletable file (for example `.lattice/records-index.sqlite3`), rebuilt from JSONL only when its fingerprint does not match the current schema and logs. JSONL remains authoritative and exportable; deleting the cache never loses data.
- First slice covers only current-state queries that the existing equality index already accelerates, using the same prepared query, canonical value rules, subclass handling, filter semantics, ordering, `follow`, and output shape. `--as-of` and non-indexed query shapes keep their existing full-replay path. SQLite is an implementation detail of candidate lookup, not a user-facing SQL query language.
- No automatic migration: never move, rewrite, or replace `data/*.jsonl`, never enable the feature implicitly, and never create the SQLite cache unless the user invokes the opt-in path.

### 4.3 Architecture, API, config, CLI, packaging, and bindings impact

- **Architecture:** keep the public query semantics in `src/records/query.rs`. Add a `#[cfg(feature = "sqlite")]` accelerator beside `src/records/index.rs` that implements the same candidate-lookup/record-loading contract as `RecordIndex`, with a fingerprint and checksum like the existing `LATQIDX1` index. The store, replay, validation, import, and `forget` paths stay JSONL-only. Writes through Lattice still take the project lock and append JSONL; cache invalidation uses the schema/log fingerprint plus explicit deletion where required (see 4.4).
- **CLI:** add one explicit opt-in flag on the existing `query` command (for example `--accelerator sqlite`) available only in builds with the feature. With the feature off, the flag is absent or clearly refused as unsupported. Normal queries without the flag keep using the existing `.lattice/records-index.bin` path. No new `lattice sqlite` administration command is needed in the first slice; deleting `.lattice/records-index.sqlite3*` is the reset.
- **Config:** no `lattice.toml` setting in the first slice. `lattice.toml` is currently a placeholder and settings precedence is still planned; adding a persistent setting would add parser and precedence work not needed to test the trigger. If the owner wants persistent opt-in later, that is a separate slice and decision.
- **Library API:** no public `QueryOptions` change is required in the first slice; the accelerator is selected by an internal/core option used by the CLI and feature-gated tests. Keep `QueryRecord` and `QueryOptions` shapes unchanged.
- **Bindings:** Python and Node bindings expose unchanged `query_records` / `queryRecords` behavior and are not built with the optional feature in the first slice. If a later slice exposes the accelerator to bindings, it needs a separate decision covering build flags, wheel/native-module packaging, and a cross-language parity test. Default bindings keep the JSONL index path.
- **Packaging:** default Cargo, Python, and Node packages carry no SQLite dependency and no new native build requirement. A feature-on binary is a local source build for evaluation first; shipping feature-on artifacts is a later owner-gated packaging decision. The ADR must choose `rusqlite` bundled SQLite versus system SQLite and record the Windows build impact; bundled SQLite adds C compilation and binary size even though it avoids requiring a system library.

### 4.4 Data safety, security, and consistency boundaries

- **Source of truth:** JSONL logs remain authoritative and human-readable. The SQLite file contains derived current-state index data only and is ignored by Git under `.lattice/`. There is no write-through path from SQLite to JSONL.
- **Consistency and parity:** use one BLAKE3 fingerprint over schema bytes and all class-log bytes with the same domain-tag/length framing style as `src/records/index.rs`, plus a format version, magic, and body checksum. Any mismatch, malformed database, truncated file, wrong version, or foreign schema triggers a rebuild from JSONL; fingerprint and parity tests must show byte-for-byte-equivalent query results (JSON output text and record order) between replay, existing index, and SQLite accelerator.
- **Locking and concurrency:** take the same shared/exclusive `.lattice/records.lock` sequence as `RecordIndex::load_or_build`; build atomically in a temporary file under `.lattice/` and rename into place. Never read a half-built cache. Refuse symlinked or hard-linked cache files and symlinked `.lattice/` using the existing `files::link_problem` rules. Set SQLite to a bounded, local configuration (no network, no extensions loading); prefer a single-file rollback journal or delete WAL side files so no derived data lingers outside the known cache path.
- **Forgotten data:** `lattice forget` must remove the derived SQLite cache (or rebuild it without the forgotten record) before reporting success, so forgotten operations do not survive in a derived cache. Tests must assert the forgotten id is absent from both JSONL and the cache after `forget`. `delete` and `import` changes are covered by fingerprint invalidation.
- **Corruption and fallback:** if the cache cannot be read, verified, or written, fall back to the existing JSONL replay/`records-index.bin` path and leave JSONL untouched. Never return wrong data from a suspect cache. Report a normal storage error only if the fallback itself fails.
- **Query safety:** no user-supplied SQL; fixed schema/queries with bound parameters only; canonical value encoding must match `canonical_value` for strings, integers/decimals (exact digits), datetimes, booleans, and many-valued attributes. Broad matches use the same cutoff and fallback as `indexed_candidates`.
- **MCP read-only boundary:** `lattice mcp` keeps its six tools and the ADR-017 guarantee: `query_records` reads JSONL without the project lock and without reading or writing any records index. The SQLite cache is not exposed to MCP; feature compilation must not change MCP code paths or write files from MCP. A read-only cache read through MCP is a separate decision and is not part of this slice.

### 4.5 Explicit non-goals

- Replacing JSONL as the canonical record store, migrating data into SQLite, or making SQLite required.
- Record writes, `forget`, or `import` through SQLite; dual-write consistency.
- SQL output, a SQL console, user-defined schemas, or arbitrary SQLite file paths.
- Semantic changes to filters, `--as-of`, `follow`, ordering, validation, or the JSON/CSV/table output contract.
- Encryption at rest, server mode, multi-user access, or enterprise storage from [later/](later/README.md).
- MCP exposure, binding exposure, registry publication, or changing CI to run feature-on jobs in the first slice.

### 4.6 Acceptance tests and expected verification commands

When triggered and implemented, add feature-gated tests covering:

1. Parity across replay, existing index, and SQLite for equality filters on string, integer, decimal, datetime, boolean, enum, and many-valued attributes; multiple filters; subclass queries; `follow`; ordering; deleted records and unknown targets; broad matches; and `--as-of` still taking the replay path.
2. Cache lifecycle: first query builds the cache; second uses it; schema or JSONL edit invalidates it; truncation, bad checksum, wrong magic/version, missing file, and a corrupt SQLite file rebuild or fall back without wrong results; symlink/hard-link cache is refused.
3. `forget` removes the forgotten record from the cache; `import`, `add record`, `link`, `unlink`, and `delete` invalidate it; a read-only project or unwritable cache falls back without corrupting logs.
4. Feature-off build has no SQLite dependency and all existing tests pass; MCP tests still prove no index or cache file is created and no write occurs.
5. Benchmark the feature-on binary with the same one-million-operation dataset and opt-in flag, recording machine, commit, first-build/warm latencies, cache size, and result count against the existing `0.446 s` baseline.

Expected commands after an approved implementation:

```bash
cargo test --locked -p lattice-ontology
cargo clippy --locked -p lattice-ontology --all-targets -- -D warnings
cargo fmt -p lattice-ontology -- --check
cargo test --locked -p lattice-ontology --features sqlite
cargo build --release --locked -p lattice-ontology --bin lattice --features sqlite
python scripts/test_local.py --ci-core
```

Feature-on CI is not added automatically; if the owner wants it gated in CI, that is a separate workflow decision.

### 4.7 Migration, rollback, compatibility, docs, sequencing, and risks

- **Migration / rollback:** none. Delete `.lattice/records-index.sqlite3*` and stop passing the flag to roll back; JSONL data is untouched. Feature-off builds behave exactly as today. Output formats and exit codes stay compatible.
- **Documentation impact:** update [05](05-data-and-storage.md) storage table and performance notes, [03](03-architecture.md) component table and technology table, [07](07-commands-and-api.md) command/API notes, [11](11-security-and-privacy.md) cache/forget notes if applicable, [18](18-development-plan.md), [14](14-decisions.md) with the new ADR, and the docs index; add a benchmark record if one is run. Write a new verification record; do not edit Phase 01 records.
- **Deletion impact:** if the feature later goes unused after being built, the deletion review removes the feature, optional dependency, accelerator module, CLI flag, tests, and docs, and records the decision in [14](14-decisions.md). Nothing needs deleting now because nothing exists.
- **Sequencing:** only after the trigger and ADR: (1) record benchmark evidence and ADR; (2) add the feature-gated accelerator with parity/lifecycle tests; (3) add the CLI opt-in, run the comparison benchmark, and update docs. Relative size is medium to high because exact decimal/datetime canonicalization, locking, invalidation, and forgotten-data cleanup must match existing behavior.
- **Risks:** C toolchain/native build friction for bundled SQLite on Windows; binary growth; cache drift or stale data after `forget`; duplicated query semantics causing silent result differences; accidental default enablement or dependency leakage into bindings; Windows-only CI hiding Linux/macOS native build issues. Mitigations are feature-off defaults, parity tests, fingerprint/checksum, fallback, explicit cache deletion tests, and an owner-approved packaging decision before any feature-on artifact ships.

## 5 · Candidate B · Plugins (issue tracker, wiki)

### 5.1 Trigger and current state

**Current recommendation (2026-12-17): do not implement plugins now.** No user has asked for a specific issue tracker or wiki source. No plugin protocol or loader code exists; the old blueprint design is explicitly deferred in [09](09-sources-and-plugins.md) and ADR-009, and Phase 03 left the protocol out of the roadmap unless a user asks. Do not assume removed code exists or revive the historical candidate list; build only the one plugin the concrete request names.

**Owner direction update (2026-12-17, supersedes the deferral for this bounded slice).** No named external service was previously recorded; the project owner explicitly directed implementation on branch `conditional-extensions-plan` (base `a28207d`) anyway, with a local Markdown wiki-folder source as the concrete reference trigger. ADR-022 records the direction and boundaries: explicit `lattice ingest --plugin <path>` only with `--plugin-timeout` (default 60 s) and per-run `--consent-plugin`; no `PATH` search, auto-install, background sync, saved consent/config, binding API, or MCP exposure; protocol v1 (`--describe` and request `protocol`/`input`, document output in the existing format); confirmation shows path/name/description and the unsandboxed/no-sandbox warning; `LATTICE_*` environment variables are stripped; output/stderr/timeout are bounded; the child is killed and waited on failures/timeout/cancellation; `.lattice/ingest/documents.jsonl` is published atomically only after successful exit and full validation. The one separate package is `plugins/local-wiki/` (stdlib Python, own README/licence/version/fixtures/offline tests, no Lattice import, no network, not in the core crate or lockfile). No issue-tracker adapter or live service integration is built. Sections 5.2-5.7 retain the original conditional plan text; implementation checks are recorded in [26](26-phase04-plugins-verification.md).

**Trigger:** a named user workflow against a specific issue tracker or wiki (for example a particular service export or API), with a test fixture or expected documents, and owner approval recorded in a new ADR after ADR-020. Under this plan only **one reference plugin** is built when triggered, as a separate package outside the core crate, not an issue tracker plus wiki pair by default.

### 5.2 Smallest coherent scope if triggered

- One core plugin ingestion path, activated only by an explicit new flag such as `lattice ingest --plugin <name-or-path> ...`. No automatic `PATH` discovery, no background scanning, no auto-install. Resolve an explicit plugin executable path or a single explicitly named executable only after confirmation; invoke it directly with an argument array, never through a shell.
- One separate plugin package/repository folder, for example `lattice-plugin-<name>`, owned and versioned separately from `lattice-ontology`. It implements the protocol and the requested service adapter; the core contains no service SDK, API client, or service credentials.
- **Protocol (versioned JSON Lines on stdin/stdout):** write the contract from scratch and document it. Recommendation: protocol version integer `1`. Invocation with `--describe` prints one JSON object on stdout with `protocol: 1`, `name`, `description`, optional declared `capabilities: ["documents"]`, and exits 0; progress and diagnostics go only to stderr. A normal run receives one JSON request line on stdin (`{"protocol":1, ...}` with only documented fields such as input location/options; no ontology or record contents unless the ADR adds them) and writes one JSON object per line on stdout in the existing document format from [09](09-sources-and-plugins.md) (`id`, `source`, optional `time`, `text`, `metadata`). Protocol version mismatch, unknown required fields, or missing fields is a clear error. This preserves the ADR-009 separate-program/JSON-Lines sketch while using the implemented ingest document contract.
- Core validates every emitted document with the existing ingest document rules (unique `id`, required fields, UTF-8, line and total size limits), treats all plugin output as data and never executes it, and publishes `.lattice/ingest/documents.jsonl` atomically only after the plugin exits successfully and the whole output validates. Existing ingest replacement behavior stays: an empty, malformed, failed, timed-out, or cancelled run leaves the previous ingest file intact.
- Add a configurable per-invocation timeout (recommendation: default 60 seconds, with a CLI flag such as `--plugin-timeout`) and handle Ctrl-C/interrupt by terminating the child and preserving the previous ingest. No scheduling or automatic sync.

### 5.3 Consent, capabilities, secrets, and network boundary

- **Unsandboxed boundary (documented):** the plugin is a separate process running with the user's permissions. Lattice does not sandbox its filesystem, environment, or network access, cannot stop it from reading files or contacting the network, and says so in [09](09-sources-and-plugins.md), [11](11-security-and-privacy.md), the CLI confirmation, and the plugin package README. A user must only run plugins they trust.
- **Confirmation before first use:** on the first use of a plugin in a project/session, show the executable path, `--describe` name/description, and the unsandboxed/no-sandbox warning, and require an explicit interactive yes before running it. No silent PATH execution in MCP or scripts. For non-interactive scripts, require an explicit per-run consent flag analogous to `--consent-hosted` (for example `--consent-plugin`); never persist consent in `lattice.toml` or a project file, and never expose plugin invocation through MCP.
- **Capabilities:** protocol v1 carries documents only. It cannot modify `ontology.yaml`, records, locks, draft reviews, or settings; it writes no files through Lattice. The core enforces the output contract and limits, not the plugin's internal behavior.
- **Secrets and environment:** Lattice never writes secrets into project files, argv, logs, or ingest output. Recommendation: run the child with the user's environment minus Lattice-specific variables (at least `LATTICE_API_KEY` and other `LATTICE_*` variables), so a model key is not handed to a source plugin by default; plugins that need service credentials read user-set environment variables or the user's own credential store. The ADR must settle this environment rule and document that the plugin can read whatever credentials the user exposes to it. Core stderr forwarding must not echo environment values.
- **Network:** the core makes no network call. The plugin may use the network if its adapter requires it (for example a live issue tracker); that network use is outside Lattice's control, must be stated in the plugin's description and docs, and is not enabled by any hidden default. Offline fixture/mock tests must not require network access.

### 5.4 Architecture, API, config, CLI, packaging, and bindings impact

- **Architecture:** add a small core plugin runner beside `src/ingest.rs` (for example `src/ingest/plugin.rs`) that handles discovery-by-explicit-request, `--describe`, confirmation, spawn, streaming line parsing with bounds, timeout/cancel, and atomic publish. Reuse the existing document validation and ingest publish path; do not add a general action/event runtime or change the record/schema core. The plugin package is a standalone executable (any language; recommendation: Python or Node only if it is the natural fit for a separate package, with no new core dependency).
- **CLI:** extend `ingest` with `--plugin`, `--plugin-timeout`, and the explicit consent flag; the exact names go in the ADR. Interactive confirmation is the default; a refused confirmation exits without spawning. `lattice mcp` is unchanged and cannot run plugins.
- **Config:** no plugin registry, auto-install list, PATH search setting, or saved consent in `lattice.toml`. Config stays user-driven via explicit CLI arguments.
- **API and bindings:** the Rust library may expose a feature-independent ingestion function internally if needed by the CLI; no Python or Node binding API for plugins in the first slice. Drafting consumes the resulting `documents.jsonl` exactly as today.
- **Packaging:** the core adds no default dependency and no bundled adapter. The reference plugin is a separate package with its own licence, README, version, tests, and (if later published) owner-gated distribution; it is not in the `lattice-ontology` crate or its lockfile. Lattice never installs it.

### 5.5 Explicit non-goals

- Sandboxing, permission enforcement, or isolation of plugin processes.
- Automatic discovery, auto-install, a plugin marketplace, or running arbitrary executables without confirmation.
- More than one plugin in the triggered slice; building both an issue tracker and a wiki without two requests; live two-way sync or writing back to the service.
- Plugin access to ontology editing, review writes, record writes, model providers, MCP tools, or background scheduling.
- Passing Lattice ontology data or secrets to plugins by default; executing plugin code in-process.
- Parsing service-specific APIs in the core or adding service SDKs to the core dependency tree.

### 5.6 Acceptance tests and expected verification commands

When triggered and implemented, tests use a checked-in fixture plugin written independently of core internals (proving a plugin outside the project works with no Lattice change):

1. **External plugin works unchanged:** fixture executable implements `--describe` and emits valid JSON Lines documents; `lattice ingest --plugin ...` publishes the existing document format, and draft/import read it without core changes. Assert the plugin's source imports no Lattice crate/module.
2. **Confirmation:** first use prompts and shows name/path/unsandboxed warning; refusal never spawns the plugin; non-interactive use without explicit consent refuses; consent is not persisted; MCP has no plugin path.
3. **Malformed output:** invalid JSON line, non-UTF-8, wrong field types, missing `id`/`text`, duplicate ids, unknown protocol fields/version, oversized line or total output — each fails with a clear error and leaves the previous `.lattice/ingest/documents.jsonl` byte-identical; partial output is never published.
4. **Failure and stderr:** non-zero exit, missing executable, early exit, noisy stderr, and stdout closed early behave deterministically; stderr does not corrupt stdout parsing or leak environment values.
5. **Timeout and cancel:** a fixture that sleeps is killed/terminated at the configured timeout; an interrupt during streaming kills the child and preserves the previous ingest file; no orphan child remains in tests.
6. **Process safety:** executable path is passed without shell interpolation (test a path containing spaces/metacharacters safely fails or runs directly); no `PATH` scan for unnamed plugins; no auto-install; Lattice-specific environment variables are absent from the child (if the ADR adopts stripping).
7. **Protocol docs:** `--describe` schema and JSON Lines examples are checked against golden fixtures and the documented protocol version.

Expected verification commands after an approved implementation:

```bash
cargo test --locked -p lattice-ontology
cargo clippy --locked -p lattice-ontology --all-targets -- -D warnings
cargo fmt -p lattice-ontology -- --check
python scripts/test_local.py --ci-core
```

plus the reference plugin package's own offline test command (documented in that package; no network needed for tests).

### 5.7 Migration, rollback, compatibility, docs, sequencing, and risks

- **Migration / rollback:** additive. Existing ingest sources are untouched; the plugin path only activates on the explicit flag. Stop passing the flag and remove the separate plugin package to roll back. `documents.jsonl` format does not change. Protocol v1 is versioned; a future v2 needs a compatibility/refusal decision.
- **Documentation impact:** rewrite the deferred sections in [09](09-sources-and-plugins.md) with the implemented protocol, unsandboxed warning, confirmation, limits, and reference plugin; update [11](11-security-and-privacy.md) threat/control rows, [07](07-commands-and-api.md) `ingest` options, [03](03-architecture.md) Sources row, [18](18-development-plan.md), [14](14-decisions.md) with the new ADR, and the docs index. Add a plugin author guide and a Phase 04 verification record. Do not edit Phase 01-03 historical records.
- **Deletion impact:** no plugin code exists now, so nothing is deleted now. When implemented, the deletion review re-checks whether the reference plugin is still requested; if unused, remove the plugin package and, if no external plugin workflow remains, the loader/protocol code and docs, recorded in [14](14-decisions.md). The separate package stays out of the core crate.
- **Sequencing:** only after trigger and ADR: (1) protocol spec, fixture plugin, and core runner with confirmation/validation/failure tests; (2) one real reference plugin package and its offline tests; (3) docs, verification record, and deletion review. Relative size is medium; the hard part is process lifecycle/cancel/timeout across Windows and future platforms, not service logic in the core.
- **Risks:** unsandboxed plugin reads/exfiltrates data or credentials; overbroad environment inheritance; protocol ambiguity across languages; orphan processes on timeout/cancel; Windows quoting/process differences; a plugin package masquerading as official; scope creep into live sync or a plugin catalog. Mitigations are explicit consent with plain warnings, minimal environment with no Lattice secrets, protocol versioning and validation, bounded output/timeouts, fixture tests, separate package ownership, and a strict one-trigger/one-plugin rule.

## 6 · Candidate C · Optional SPARQL behind a feature flag

### 6.1 Trigger and current state

**Current recommendation (2026-12-17): do not implement SPARQL now.** No user has asked for SPARQL, and no SPARQL code, command, feature flag, or dependency exists. The OWL/Turtle export and external-reasoner workflow already cover the documented interoperability path.

**Owner direction update (2026-12-17).** No prior SPARQL workflow request was recorded; the project owner directed implementation on branch `conditional-extensions-plan` (base `3c07ff7`) anyway, with checked-in shop SELECT and ASK queries over the OWL export projection as the bounded workflow and expected results. ADR-023 records the direction and boundaries: optional off-by-default Cargo feature `sparql` with optional `oxigraph` `0.5.13` (`default-features = false`) and `spargebra` `0.4.8`; `src/sparql.rs` builds an in-memory read-only dataset from the existing `export(Format::Owl)` projection only; feature-on `lattice sparql --query <FILE|->` accepts read-only `SELECT`/`ASK` on the default graph and returns SPARQL 1.1 Query Results JSON; query text over 64 KiB, wall-clock deadline 5 s, row limit 1,000, and output limit 1 MiB; update/CONSTRUCT/DESCRIBE/SERVICE/FROM/FROM NAMED/GRAPH/LOAD/custom extension functions are refused; no reasoner, record querying, network/federation, HTTP endpoint/graph-store protocol, MCP/binding/config exposure, default dependency/artifact change, or feature-on CI. Verification is in [27](27-phase04-sparql-verification.md); sections below retain the original conditional plan text.

**Trigger:** a concrete user request with a named query or interoperability workflow and expected result against a Lattice projection, plus owner approval recorded in a new ADR after ADR-020. Merely having OWL/RDF exports or research notes mentioning SPARQL is not a trigger.

### 6.2 Smallest coherent scope if triggered

- Add an optional Cargo feature `sparql` (off by default) and a small library module gated by `#[cfg(feature = "sparql")]` that builds an **in-memory, read-only RDF dataset from the existing OWL/Turtle export projection** (same namespace, classes, attributes, relations, enums, and flattened imported/package terms as `lattice export owl`, with the same lock/import validation requirements). It does not query JSONL records and does not add a new RDF record mapping in the first slice.
- Add one CLI command, for example `lattice sparql --query <file>` (or query text from standard input), available only in feature-on builds. First slice supports read-only `SELECT` and `ASK` queries and returns SPARQL 1.1 Query Results JSON; `CONSTRUCT`/`DESCRIBE`, update operations, and graph-store protocols are refused initially unless the triggered workflow's ADR explicitly includes one. Exit codes follow [07](07-commands-and-api.md): invalid/refused query or validation failure is code 1, usage/I/O failure is code 2; query text and results are the only stdout output.
- **No embedded reasoner:** the dataset contains only the asserted exported triples. No RDFS/OWL entailment, rule expansion, or inferred triples are added. The manual external-reasoner workflow in [22](22-external-reasoner.md) remains separate; docs must say SPARQL here queries the lossy export projection, not full OWL semantics.
- **No federation or network:** in-memory dataset only. Refuse `SERVICE`, `FROM`/`FROM NAMED` with network IRIs, `LOAD`, and any remote graph access before execution; no HTTP endpoint and no external SPARQL store. Network federation requires a separate trigger and ADR.

### 6.3 Dependency, licence, validation, and cost limits

- **Dependency:** the verified candidate in [03](03-architecture.md) and [15](15-references.md) is Oxigraph (Apache-2.0 or MIT), not a current dependency. Before adding it, the ADR must pin the version and audit transitive crates against ADR-013, build time, binary size, Windows native/toolchain needs, and maintenance state; no new dependency is added to default builds. The feature is optional in `crates/lattice-ontology/Cargo.toml`, and `Cargo.lock` changes only when the ADR approves implementation.
- **Dependency/licence sizing gate:** if Oxigraph's transitive tree, licence findings, or build size are unacceptable, stop and return to the owner rather than adding a different engine silently. No new default dependency is permitted by this plan.
- **Query validation and limits (recommendation; exact values in the ADR):** reject query text larger than 64 KiB before parsing; parse and validate before execution; refuse update operations, `SERVICE`, network `FROM` clauses, `LOAD`, and custom extension functions; allow only the in-memory default graph; enforce a wall-clock deadline (for example 5 seconds), a maximum result row count (for example 1,000 rows), and a maximum serialized output size (for example 1 MiB), truncating nothing silently—return a clear limit error with non-zero exit. Property paths and regex are bounded by the timeout/row/output limits; no unbounded streaming to stdout. No query is written into project files or caches.
- **Read-only MCP interaction:** `lattice mcp` keeps its six read-only tools unchanged. SPARQL is not exposed through MCP in the first slice; adding a read-only `sparql` tool later requires a separate decision, an update to the closed `Tool` registry/read-only tests in [20](20-mcp-server.md), and a guarantee of no files, no network, and no consent argument. Feature compilation must not alter MCP behavior when the feature is off.

### 6.4 Architecture, API, config, CLI, packaging, and bindings impact

- **Architecture:** add e.g. `src/sparql.rs` gated by the feature; reuse `Project`/`export::Format::Owl` generation rather than a second schema-to-RDF mapper; build the in-memory store per invocation, validate/execute with limits, serialize JSON. No on-disk database or cache.
- **CLI:** feature-on `lattice sparql` subcommand only; feature-off builds omit or clearly reject it. Exact command name, input form (`--query FILE`/stdin), output format, and supported query forms are fixed in the ADR.
- **Config:** none. No `lattice.toml` setting and no default-on flag. CLI opt-in is the only surface in the first slice.
- **Library API:** feature-gated Rust function returning serialized JSON results; no changes to default `Project` API.
- **Bindings:** Python and Node APIs, wheels, and native modules are unchanged and built without the feature in the first slice. Any later binding or feature-on artifact needs a separate packaging and ownership decision.
- **Packaging:** default Cargo, Python, and Node artifacts do not include SPARQL dependencies. Only local feature-on source builds during implementation; publishing a feature-on artifact is owner-gated and not planned here.

### 6.5 Explicit non-goals

- Embedded OWL/RDFS reasoner, entailment checks, or claiming SPARQL results equal full OWL semantics.
- Network federation, `SERVICE`, remote `FROM`/`FROM NAMED`, SPARQL endpoints, graph-store HTTP protocol, or loading remote files.
- SPARQL Update, writes, persistence, a triple store, RDF-native authoring, or changing `ontology.yaml` representation.
- Querying JSONL record instances or inventing a new record-to-RDF projection in the first slice.
- SPARQL 1.2 conformance claims; target the stable SPARQL 1.1 surface actually tested.
- MCP exposure, binding exposure, default dependency, or registry artifacts in the first slice.

### 6.6 Acceptance tests and expected verification commands

When triggered and implemented, add feature-gated tests and golden files:

1. Golden SELECT and ASK queries over the shop (and clinic if useful) OWL projection return documented JSON results; query files and expected output are checked in and linked from docs.
2. Output matches the exported OWL/Turtle terms, including imported/package flattening and lock validation; errors for invalid schema or missing/stale lock match existing export behavior.
3. Invalid syntax, update queries, `SERVICE`, remote `FROM`, `LOAD`, unknown extension functions, oversized query text, timeout, row limit, and output limit each return a clear non-zero error and no partial/garbled stdout; no network call is attempted (guard test).
4. `--as-of`/records and reasoning are not implied; tests confirm non-schema data is not queried/hidden reasoner behavior is absent.
5. Default feature-off build has no SPARQL dependency and all existing tests/MCP read-only tests pass; feature-on tests run separately.

Expected commands after an approved implementation:

```bash
cargo test --locked -p lattice-ontology
cargo clippy --locked -p lattice-ontology --all-targets -- -D warnings
cargo fmt -p lattice-ontology -- --check
cargo test --locked -p lattice-ontology --features sparql
python scripts/test_local.py --ci-core
```

Feature-on CI is not added automatically; it needs a separate workflow decision if desired.

### 6.7 Migration, rollback, compatibility, docs, sequencing, and risks

- **Migration / rollback:** none. No data format or on-disk cache changes; disable/remove the feature to return to the current build. Default builds remain dependency-compatible. CLI surface is new, so no existing command changes meaning.
- **Documentation impact:** update [07](07-commands-and-api.md) with the feature-gated command, limits, and output; [03](03-architecture.md) query/dependency table; [15](15-references.md) if a dependency is approved; [11](11-security-and-privacy.md) for query/network limits if applicable; [18](18-development-plan.md); [14](14-decisions.md) with the new ADR; docs index; and a new Phase 04 verification record. Keep the no-reasoner statement in README and [22](22-external-reasoner.md) accurate. Do not edit historical Phase 01-03 records.
- **Deletion impact:** nothing exists now, so nothing is deleted now. If implemented and later unused, remove the feature, dependency, module, CLI command, golden files, and docs in a deletion review recorded in [14](14-decisions.md).
- **Sequencing:** only after trigger and ADR: (1) dependency/licence/size evaluation and ADR; (2) feature-gated in-memory query module with validation/limits and golden tests; (3) CLI/docs/verification record. Relative size is medium; dependency review and cost-limit enforcement dominate.
- **Risks:** large transitive dependency tree/build time/binary size, licence audit drift, query complexity denial-of-service via regex/paths, accidental network access through query syntax, users mistaking the schema projection for full OWL reasoning, feature unification leaking into binding builds, and Windows-only CI hiding portability issues. Mitigations are optional off-by-default feature, dependency/size gate, pre-execution refusal of network/update forms, hard time/row/output caps, explicit lossy-projection docs, and separate binding/CI decisions.

## 7 · Do-not-start-yet gates and execution order

All gates are **owner-gated** and currently closed. This plan itself is Gate 0 (documentation only).

| Gate | Requirement | Current status |
|---|---|---|
| 0 · Plan | This document exists, is linked from [18](18-development-plan.md) and the docs index, and introduces no runtime/dependency/test/CI changes. | Complete with this document |
| 1 · Trigger evidence | One candidate supplies verified evidence: A two-run benchmark miss under section 4.1; B a named user request for a specific issue tracker/wiki workflow and test; C a named SPARQL query/workflow with expected result. | **Open; no named external trigger met** (recorded Candidate A target remains met; B implemented by owner direction with local Markdown wiki reference trigger under ADR-022; C implemented by owner direction with shop OWL projection golden SELECT/ASK queries under ADR-023) |
| 2 · Owner ADR | Owner records a new ADR after ADR-020 with trigger evidence, smallest scope, dependency/licence decision, security/data boundaries, non-goals, acceptance tests, and deletion/revisit terms. | **ADR-021 recorded for owner-directed Candidate A; ADR-022 for Candidate B; ADR-023 for Candidate C opt-in slices** |
| 3 · Implementation | One candidate at a time on its own branch, with tests, docs, verification record, and deletion review; default build and existing guarantees unchanged. Registry publication stays owner-gated. | **Candidate A, B, and C opt-in slices implemented by owner direction (ADR-021/ADR-022/ADR-023); default builds and MCP unchanged; no feature-on CI** |

Do not pre-create candidate code, feature flags, dependencies, placeholder commands, CI jobs, or plugin packages while gates are closed. If more than one trigger later exists, the owner chooses the order; do not parallelize candidates by default.

## 8 · Owner decisions and checklist

- [ ] Confirm Phase 04 remains conditional and unstarted; this plan is not approval.
- [x] **Candidate A owner direction (2026-12-17):** the owner directed implementation while the recorded 0.446 s benchmark target remains met. ADR-021 records the owner direction, `sqlite` feature/default-off rule, bundled `rusqlite` 0.37.0 choice, `--accelerator sqlite` CLI opt-in, `.lattice/records-index.sqlite3` cache path/lifecycle, `forget` deletion, fallback rules, and explicit non-goals. Feature-on CI is not added; feature-on artifact/registry publication is not approved.
- [ ] If Candidate A is later proposed for a new trigger, artifact shipping, binding/MCP exposure, persistent config, or CI gating: evaluate and record a separate owner decision before doing so.
- [x] **Candidate B owner direction (2026-12-17):** with no named external service previously recorded, the owner directed the bounded opt-in plugin boundary and one separate reference plugin on branch `conditional-extensions-plan` (base `a28207d`); the concrete reference trigger is a local Markdown wiki-folder source in `plugins/local-wiki/` with no live service or network dependency. ADR-022 records explicit `--plugin <path>` only, protocol v1, `--plugin-timeout` default 60 s, per-run `--consent-plugin`, confirmation showing path/name/description and the unsandboxed/no-sandbox warning, no PATH scan/discovery/auto-install/saved consent/registry, `LATTICE_*` environment stripping, limits (64 KiB description, 1 MiB line, 4 MiB total, 64 KiB stderr forwarding), child kill/wait, atomic publish only after success/full validation, no binding/MCP exposure, and package ownership/licence (MIT) with publication owner-gated. Verification is in [26](26-phase04-plugins-verification.md).
- [ ] If Candidate B is later proposed to add a live service adapter or another plugin, sandboxing, saved consent/config, bindings or MCP exposure, discovery, or publication: evaluate and record a separate owner decision before doing so.
- [x] **Candidate C owner direction (2026-12-17):** with no prior SPARQL workflow request recorded, the owner directed the optional off-by-default `sparql` feature on branch `conditional-extensions-plan` (base `3c07ff7`), using shop OWL projection SELECT/ASK golden queries as the bounded worked example. ADR-023 records `oxigraph` `0.5.13` (`default-features = false`) + `spargebra` `0.4.8`, transitive licence audit, `lattice sparql --query <FILE|->`, read-only `SELECT`/`ASK` default-graph JSON output, pre-execution refusals (update/CONSTRUCT/DESCRIBE/SERVICE/FROM/FROM NAMED/GRAPH/LOAD/custom functions), limits (64 KiB query, 5 s deadline, 1,000 rows, 1 MiB output), no reasoner/records/network/update, and no MCP/binding/config/default-dependency/artifact/feature-on CI changes. Verification is in [27](27-phase04-sparql-verification.md).
- [ ] If Candidate C is later proposed to add federation/network, an endpoint, SPARQL Update, reasoner entailment, record querying, MCP or binding exposure, persistent config, feature-on artifacts, or CI gating: evaluate and record a separate owner decision before doing so.
- [ ] Assign each approved candidate a new ADR ID after ADR-020 in [14](14-decisions.md); do not modify ADR-001 to ADR-020 or rewrite earlier ADRs.
- [ ] Keep registry publication and package publication owner-gated; no release claim is made by planning or implementation alone.
- [ ] Run a deletion review at the end of any triggered implementation and record the result in [14](14-decisions.md).

## 9 · Deletion and cleanup review

**Verified now (2026-12-17):** there is no plugin or SPARQL runtime code, dependency, feature flag, CLI option, config key, test suite, or workflow change to delete. Active docs describe plugins and SPARQL as conditional, deferred, or unimplemented; they are accurate and should stay: [03](03-architecture.md), [05](05-data-and-storage.md), [09](09-sources-and-plugins.md), [11](11-security-and-privacy.md), [14](14-decisions.md) ADR-003/009/017/020, [15](15-references.md), [18](18-development-plan.md), [20](20-mcp-server.md), and [23](23-phase03-verification.md). The historical plugin sketch in [09](09-sources-and-plugins.md) and ADR-009 remains a deferred design pointer, not stale implemented behavior. No planned-design text is copied into runtime work by this plan.

**Candidate A update (2026-12-17):** the owner-directed opt-in SQLite accelerator (ADR-021) now exists as an off-by-default feature with its module, optional dependency, CLI flag, tests, and documentation. It is derived-only; JSONL remains authoritative and feature-off builds/dependencies are unchanged. Verification and the local benchmark sanity record are in [25](25-phase04-sqlite-verification.md); the default index benchmark still meets the target. If it goes unused after evaluation, a deletion review removes the feature, optional dependency, accelerator module, CLI flag, tests, and docs and records the decision in [14](14-decisions.md).

**Candidate B update (2026-12-17):** the owner-directed opt-in plugin boundary (ADR-022) now exists as `src/ingest/plugin.rs`, CLI `--plugin`/`--plugin-timeout`/`--consent-plugin`, tests, and documentation, with one separate reference package `plugins/local-wiki/` outside the core crate and lockfile. Plugin output is data; previous ingest files stay byte-identical on refusal/failure/timeout/cancel; default ingest, bindings, and MCP are unchanged. Verification is in [26](26-phase04-plugins-verification.md). If the plugin slice goes unused, a deletion review removes the plugin module, CLI flags, tests, docs, and `plugins/local-wiki/` and records the decision in [14](14-decisions.md).

**Candidate C update (2026-12-17):** the owner-directed optional SPARQL slice (ADR-023) now exists as feature-gated `src/sparql.rs`, `lattice sparql --query <FILE|->` in feature-on builds, feature-on/feature-off tests and golden files under `tests/golden/sparql/`, and documentation. It builds only an in-memory read-only dataset from the existing OWL/Turtle export projection, refuses update/network/reasoner-like/non-default-graph forms, enforces query/time/row/output limits, and leaves default builds, bindings, config, and MCP six-tool behavior unchanged. Verification is in [27](27-phase04-sparql-verification.md). If the slice goes unused, a deletion review removes the feature, optional dependencies, module, CLI subcommand, tests, golden files, and docs and records the decision in [14](14-decisions.md).

The Phase 01 deletion item for duplicate research material is separate and remains whatever the owner left recorded in [18](18-development-plan.md); Phase 04 does not revive or remove it. Each triggered candidate's own deletion review (sections 4.7, 5.7, 6.7) applies only after implementation.

## 10 · Risks

| Risk | Response |
|---|---|
| The plan is mistaken for approval and triggers speculative code or dependencies | Gate table in section 7; ADR required after ADR-020; no runtime/dependency/flag changes in this planning branch |
| SQLite cache drifts from JSONL or retains forgotten data | Fingerprint/checksum rebuilds, parity tests, fallback, explicit cache deletion on `forget`, JSONL remains authoritative |
| SQLite feature leaks into default builds/bindings/native packaging | Optional off-by-default feature, no default dependency, separate owner decision for binding/feature-on artifacts |
| Unsandboxed plugin misuses files, network, or secrets | Explicit confirmation with plain path/name/description and warning, per-run script consent not persisted, `LATTICE_*` stripped from the child environment, no auto-install/PATH sweep/discovery, one separate trusted reference package, no MCP/binding surface ([09](09-sources-and-plugins.md), ADR-022) |
| Plugin protocol or process handling breaks or leaves orphans | Versioned protocol, validation/limits, timeout/cancel kill tests, malformed-output tests preserving previous ingest |
| SPARQL bloats dependencies or becomes a hidden network/reasoner feature | Off-by-default feature, licence/size gate before dependency, no network/update/federation, no reasoner, hard cost limits, docs state lossy projection |
| Windows-only CI hides portability or native build problems | Case-by-case owner decision on platform checks; record limits honestly; no Linux/macOS CI claim |
| Scope creeps into non-goals (enterprise server, actions, hosted service, default database) | [18](18-development-plan.md) section 7 non-goals; any change needs a decision record |

## 11 · Measurable success criteria

For this planning branch:

1. This page is the Phase 04 planning artifact linked from [18](18-development-plan.md) and [docs/README.md](README.md), with Phase 04 explicitly conditional and unstarted.
2. `git diff` changes documentation only: this file plus minimal index/plan links; no runtime code, dependencies, lockfiles, tests, CI, or workflow edits.
3. All relative Markdown links in the changed documents resolve, and `git diff --check` passes.
4. No ADR-021 or candidate status/completion is invented before a trigger and owner approval.

For Phase 04 after any future trigger:

1. Each started candidate has a new ADR after ADR-020 with verified trigger evidence, owner approval, scope, boundaries, tests, and revisit/deletion terms.
2. Its acceptance tests in sections 4.6, 5.6, or 6.6 pass; default feature-off builds, existing tests, MCP read-only guarantees, and licences remain unchanged.
3. If no trigger ever occurs, the measurable success is that nothing was implemented, no dependency was added, and the deferred docs remain accurate.
