# 14 · Decisions

> **Status:** blueprint v1.1 · owner decisions applied · 24 decisions, including Phase 0, Phase 03, and Phase 04 implementation decisions

**Status key.** *Owner decision* means the project owner agreed to this on 2026-11-28. *Blueprint default* means this is the blueprint's own choice, which follows from the decisions above it. Blueprint defaults remain open to change through the usual review. *Spike decision* means a Phase 0 test settled it, and the evidence is linked from the ADR. *Implementation decision* records behavior confirmed while bringing the code and blueprint into agreement.

| ID | Decision | Status |
|---|---|---|
| ADR-001 | The schema is a plain YAML file, not RDF | Blueprint default |
| ADR-002 | Our own simple schema language, with exports to standard formats and a LinkML export in Phase 4 | Owner decision |
| ADR-003 | Records are append-only JSON Lines files, one per class | Blueprint default |
| ADR-004 | Packages travel through PyPI, npm, and cargo; Lattice has no registry | Blueprint default |
| ADR-005 | One Rust core, with thin Python and Node bindings and a command line from the same code | Blueprint default |
| ADR-006 | AI drafting is optional and off by default; local models first; hosted models need consent on every run | Owner decision |
| ADR-007 | Every drafted proposal must quote its source verbatim; nothing is accepted automatically unless the user asks | Blueprint default |
| ADR-008 | Local first: no server, no account, no telemetry in version 1 | Blueprint default |
| ADR-009 | Plugins are separate programs that speak JSON Lines | Blueprint default |
| ADR-010 | Enterprise features are deferred and archived | Blueprint default |
| ADR-011 | The YAML parser is saphyr's event parser (`saphyr-parser`); `serde_yaml` is not used | Spike decision (2026-11-28); licence settled (ADR-013) |
| ADR-012 | Checks outside the standard are documented, not hidden | Blueprint default |
| ADR-013 | The project keeps MIT; dependencies must be permissive: MIT, Apache-2.0, BSD, ISC, Unicode-3.0, or CDLA-Permissive-2.0 for HTTPS root certificates | Owner decision (amended 2026-11-28; implementation update 2026-12-05) |
| ADR-014 | The project is Lattice; the packages are `lattice-ontology`, with the Python import `lattice_ontology` | Owner decision |
| ADR-015 | Ontology packages use semantic versions with fixed diff rules; one version number for Lattice across all registries | Blueprint default |
| ADR-016 | The Phase 0 Node API is synchronous | Implementation decision (2026-12-02) |
| ADR-017 | The first Phase 03 integration is a read-only MCP server over stdio | Implementation decision (2026-12-16) |
| ADR-018 | One `ontology.lock.json` carries local, Git, and package imports; format 3 adds installed package entries | Implementation decision (2026-12-16) |
| ADR-019 | The external-reasoner workflow is documentation only: no embedded reasoner, subprocess execution, or dependency | Implementation decision (2026-12-16) |
| ADR-020 | Declarative metrics and actions remain untriggered and unimplemented | Implementation decision (2026-12-16) |
| ADR-021 | SQLite is an optional, off-by-default derived query accelerator only; JSONL remains authoritative | Implementation decision (owner-directed, 2026-12-17) |
| ADR-022 | Source plugins are explicit, opt-in, unsandboxed protocol v1 executables; one separate local-wiki reference package | Implementation decision (owner-directed, 2026-12-17) |
| ADR-023 | SPARQL is an optional, off-by-default local read-only query over the OWL export projection only | Implementation decision (owner-directed, 2026-12-17) |
| ADR-024 | `lattice explore` is a read-only web page served to this machine only | Implementation decision (owner-directed, 2026-12-22) |

---

## ADR-001 · The schema is a plain YAML file

**Decision.** The design lives in `ontology.yaml`, a text file that people read, edit, and review. Standard formats such as OWL and SHACL are generated from it.

**Why.** Writing RDF by hand is the main obstacle for the people this tool is for. A text file also works with every existing tool for diffs and reviews.

**Alternatives rejected.** *RDF or OWL as the source.* It is powerful, but hard to learn, and it hides the design in a dense syntax.

**Revisit when.** Users in the target audience ask for RDF editing directly, or a standard requires a different source format.

## ADR-002 · Our own simple schema language

**Decision (owner, 2026-11-28).** Lattice defines its own YAML schema language ([04](04-schema-language.md)). It exports to OWL, SHACL, JSON Schema, Python, TypeScript, and Markdown. A LinkML export is planned for Phase 4.

**Why.** LinkML is mature, but it is built around Python. Reading its full meta-model in the Rust core would be a large task, and it would make the first version heavy. A smaller language is easier to learn, and the LinkML export keeps the two tools compatible.

**Alternatives rejected.** *Adopt LinkML directly.* It would tie the core to a Python toolchain, and the language is much larger than version 1 needs.

**Implementation update (2026-12-16).** A one-way LinkML export was implemented and loaded by LinkML 1.12.1's `linkml-lint` in Phase 02 ([19](19-phase02-implementation.md)); LinkML is still not a core dependency.

**Revisit when.** Users ask for LinkML compatibility in version 1, or LinkML gains support that makes reading its language practical from Rust.

## ADR-003 · Records are append-only JSON Lines files

**Decision.** Records are written as one JSON object per line, one file per class. Lines are only ever added. The current state is computed from the lines ([05](05-data-and-storage.md)).

**Why.** Plain files can be diffed, reviewed, and restored with git. Nothing is lost, because history is kept. No database is needed.

**Alternatives rejected.** *A database by default.* It adds a service to install and back up, and it hides the data from git. *Editing records in place.* It loses history.

**Revisit when.** Data sets become too large for files to load quickly. An SQLite backend then keeps the same interface.

## ADR-004 · Packages travel through existing package managers

**Decision.** An ontology is a normal PyPI, npm, or cargo package, or a path or git source. Lattice finds installed packages, records them in a lock file, and runs no registry ([06](06-packages-and-networks.md)).

**Why.** Developers already know these tools, and they already handle installation, versions, and publishing. Building a registry would be a large project with no clear gain.

**Alternatives rejected.** *A Lattice registry.* It would need hosting, accounts, and moderation.

**Revisit when.** There is clear demand for ontologies that are not code packages, such as standalone downloads.

## ADR-005 · One Rust core, with thin bindings

**Decision.** All behaviour lives in one Rust library. The command line, the Python library (PyO3 with maturin), and the Node library (napi-rs) are thin layers over it ([03](03-architecture.md)).

**Why.** One implementation means one set of rules. Rust is fast, and it produces a single binary.

**Alternatives rejected.** *Separate implementations per language.* They would drift apart. *Python only.* It would be slower on large data, and it would not reach the Node audience.

**Revisit when.** A language binding cannot offer something its users need through the core's interface.

## ADR-006 · AI drafting is optional and off by default

**Decision (owner, 2026-11-28).** Drafting uses a model only when the user configures a provider. It is off by default. Local models, through Ollama, are the recommended first choice. A hosted provider needs consent on every run, given with `--consent-hosted`. That consent is never saved in a file ([08](08-ai-drafting.md)).

**Why.** Many people need no model at all. Private documents should never leave a machine without the user's choice, and a per-run consent keeps that choice visible.

**Alternatives rejected.** *A hosted model by default.* It would send data without an explicit decision. *A saved consent setting.* It would send data on later runs without anyone noticing.

**Revisit when.** Local models reach a quality that makes a default safe, with the user's agreement.

## ADR-007 · Drafts must quote their sources

**Decision.** Every proposal must cite quotes that appear verbatim in the source text. Proposals without a verified quote are rejected. Nothing is accepted without a person's decision, unless they ask for it on the command line.

**Why.** It is the simplest defence against invented structure, and it lets a reviewer check each item in seconds.

**Alternatives rejected.** *Showing model confidence instead.* Model confidence is not a probability, and presenting it as one would mislead reviewers.

**Revisit when.** Never for grounding. The review rules may be relaxed for a class of items after they have been measured.

## ADR-008 · Local first

**Decision.** Version 1 needs no server, no account, and no telemetry. The only network use is an optional model provider or plugin, chosen by the user ([11](11-security-and-privacy.md)).

**Why.** It keeps the tool simple, private, and easy to try.

**Alternatives rejected.** *A hosted service from the start.* It would add cost and accounts before the core is proven.

**Revisit when.** The owner decides to offer a hosted service ([13](13-roadmap-and-decisions.md)).

## ADR-009 · Plugins are separate programs

**Decision.** A source plugin is an executable named `lattice-source-<name>`. It writes JSON Lines to standard output, and it can be written in any language ([09](09-sources-and-plugins.md)).

**Why.** Any team can add a source without changing Lattice. Separate programs are easier to install and update than code built into the core.

**Implementation status (2026-12-16).** No plugin protocol or loader code exists. Plugins are deferred unless a user asks ([18](18-development-plan.md), [09](09-sources-and-plugins.md)).

**Alternatives rejected.** *Plugins loaded inside the core.* They would need one binary per language, and a crash would take the core down.

**Revisit when.** Plugins need sandboxing. Version 1 does not provide it, and that limit is stated.

## ADR-010 · Enterprise features are deferred

**Decision.** Server operation, access control, audit ledgers, data residency, and federation are not part of version 1. Their earlier design is archived in [later/](later/README.md).

**Why.** The first users need a simple tool. Enterprise features would delay that and add complexity the early users do not need.

**Alternatives rejected.** *Build the enterprise design first.* It answers the wrong question for the first users.

**Revisit when.** Phase 4 is complete, and real users ask for these features.

## ADR-011 · The YAML parser is saphyr's event parser

**Decision (spike, 2026-11-28).** The schema reader uses `saphyr-parser` 0.4.1, the event parser of the saphyr project (MIT OR Apache-2.0). It reads the parser's events, builds its own tree, and enforces these rules itself: no anchors or aliases; a nesting limit of 64 levels, for block and flow nesting alike; no duplicate keys; no NUL byte; a leading byte-order mark removed; and 1-based line and character-column positions for every key and value. It never uses a library's loader on input files. The evidence is in [spikes/yaml-parser/RESULTS.md](../spikes/yaml-parser/RESULTS.md).

**Why.** yaml-rust2 fails a required check: a NUL byte makes it silently drop the rest of the file, so a truncated schema would be accepted with no error. Both libraries' loaders overflow the stack on 10,000 levels of nested block sequences, so the reader must not use them. saphyr passed every required check. Its loader also rejects duplicate keys and stops alias bombs with a budget of 100,000 nodes, where yaml-rust2 expanded a six-level bomb to 672,604 nodes.

**Alternatives rejected.** *yaml-rust2* 0.13.2, which fails a required check (silent truncation after a NUL byte). It also has no alias budget in its loader, and its documentation says its columns are 1-based when they are 0-based. *`serde_yaml`,* which is deprecated. *`serde_yml`,* a pre-1.0 fork with uncertain maintenance.

**Consequences.**
- The product depends on `saphyr-parser` 0.4.1 only. That tree has seven crates, all MIT, Apache-2.0, or both, except `unicode-ident`, which is `(MIT OR Apache-2.0) AND Unicode-3.0`. The Unicode-3.0 part is needed only at compile time. `thiserror`, which brings it in, has no feature flag to turn it off. On 2026-11-28 the owner added Unicode-3.0 to ADR-013's list, as recommended, so the decision is final.
- Nesting: flow nesting is capped by the libraries at 255 levels. Block nesting is capped by neither. saphyr's fix is open pull request #157, "parser: limit block collection nesting depth" (checked 2026-11-28). The reader's own limit of 64 levels is therefore the protection that counts.
- The file size limit (1 MiB, LAT-E011) and the one-document rule (LAT-E012) are reader policies. Phase 0 built and tested both in `crates/lattice-ontology`.

**Revisit when.** The parser is abandoned, or a later check finds a safety problem.

## ADR-012 · Checks outside the standard are documented

**Decision.** Some rules, such as uniqueness, cannot be expressed in standard SHACL. Lattice checks them itself, and the exports record that they are checked outside the standard ([04](04-schema-language.md)).

**Why.** Users should never be surprised by a rule that exists in one format and not in another.

**Alternatives rejected.** *Hide the gap.* It would give false confidence in the exported shapes.

**Revisit when.** A standard adds the missing construct.

## ADR-013 · Licence and dependencies

**Decision (owner, 2026-11-28; implementation update 2026-12-05).** The project keeps the MIT licence in its `LICENSE` file. Dependencies must be permissive: MIT, Apache-2.0, BSD, ISC, Unicode-3.0, or CDLA-Permissive-2.0 for HTTPS root certificates. The research sources are read for ideas only, and no code is copied from them. The owlready2 library is not used, because its licence is LGPL-3.0 ([11](11-security-and-privacy.md)).

**Amended 2026-11-28.** Unicode-3.0 was added to the list, for `unicode-ident`. That crate is a compile-time dependency of `saphyr-parser`, through `thiserror` (see ADR-011). The owner agreed with the recommendation.

**Implementation update (2026-12-05).** `webpki-roots`, used by the optional HTTPS model client, is licensed under [CDLA-Permissive-2.0](https://cdla.dev/permissive-2-0/). This permissive licence was added to the accepted dependency list. `blake3`'s declared licence also offers an Apache-2.0 option.

**Amended 2026-12-22.** The SIL Open Font License 1.1 is accepted for fonts only, so that the website and the explorer built into the CLI can use Manrope, the project's typeface ([design system](../DESIGN.md)). Its notice travels with the font.

**Why.** Permissive licences are simple for users and for companies that adopt the tool. Unicode-3.0 is also a permissive licence: its only conditions are to keep the copyright and licence notices.

**Alternatives rejected.** *Copyleft dependencies.* They would limit how the tool can be used. *Copying code from Ontexus.* Its PolyForm Noncommercial licence forbids it. *Allowing one crate by name.* It would need an exception list to maintain, for one compile-time dependency.

**Revisit when.** The owner chooses a different licence.

## ADR-014 · Project and package names

**Decision (owner, 2026-11-28).** The project is Lattice. The packages are `lattice-ontology` on PyPI, npm, and crates.io. The Python import is `lattice_ontology`, and the command is `lattice`. The names are reserved by publishing the first release. A trademark search for "Lattice" comes before launch ([13](13-roadmap-and-decisions.md), section 4).

**Why.** The name is free on all three registries, at the check, and it is consistent across them.

**Alternatives rejected.** *The bare name `lattice`,* which is taken on all three registries. *Different names per registry,* which would confuse users.

**Revisit when.** The trademark search finds a conflict, or the owner changes the project name.

## ADR-015 · Versions

**Decision.** Ontology packages follow semantic versioning, and the diff rules in [06](06-packages-and-networks.md) decide what kind of bump a change needs. Lattice itself uses one version number on all three registries.

**Why.** Users know what a version number means. Using one number for the tool everywhere avoids confusion about which release they have.

**Alternatives rejected.** *Calendar versions for ontologies.* They say nothing about compatibility.

**Revisit when.** Users find the diff rules unclear. The rules are then refined, not replaced.

## ADR-016 · The Phase 0 Node API is synchronous

**Decision (implementation, 2026-12-02).** The Phase 0 Node binding exposes synchronous calls, matching the Rust and Python bindings. The earlier API sketch showed promises for Node methods; that does not match the implemented interface and is updated in [07](07-commands-and-api.md).

**Why.** Phase 0 reads one schema capped at 1 MiB and performs schema checks, queries, edits, and exports. It has no record store or large data operations. A promise wrapper around these bounded synchronous calls would add an API and runtime layer without moving useful I/O off the event loop. Keep the interface direct and consistent across languages for this phase.

**Revisit when.** Phase 1 adds record operations or another Node operation that benefits from non-blocking I/O. A new asynchronous API should be added deliberately, with compatibility for existing synchronous calls considered.

## ADR-017 · A read-only MCP server over stdio

**Trigger (2026-12-16).** The owner asked to start Phase 03 for read-only agent access. This ADR covers only the read-only MCP scope. Package commands were subsequently implemented under ADR-018; the external-reasoner workflow was documented without execution integration under ADR-019, and declarative metrics and actions remain untriggered under ADR-020. Plugins, SPARQL, SQLite, HTTP MCP, authentication, write tools, reviews, and model-provider access through MCP remain untriggered.

**Decision (implementation, 2026-12-16).** `lattice mcp` serves MCP over standard input and output using newline-delimited JSON-RPC 2.0 and no new dependency. It pins protocol version `2024-11-05` and advertises only the `tools` capability with `listChanged: false`. It exposes one closed registry of six read-only tools: `list_schema`, `show_schema`, `check_schema`, `query_records`, `export_schema`, and `draft_proposals`. The project is always the process working directory, and no tool accepts a project or file path. Every `Tool` variant maps exhaustively to `ToolAccess::ReadOnly`, and handlers receive only a read-only `ProjectView`. `query_records` uses a read-only helper over `load_project_records` that takes no project lock and reads or writes no records index. `draft_proposals` runs only the pure in-memory heuristic pipeline over `.lattice/ingest/documents.jsonl`, with no model client, cache, consent prompt, elapsed-time field, or draft write. No tool writes, renames, or deletes files, uses the network, reviews proposals, or returns secrets; imported projects follow the existing read-only lock and cache rules, and MCP never locks, clones, or fetches. Pinned Git imports run local read-only `git` commands (`rev-parse`, `ls-tree`, `cat-file`) against the existing `.lattice/git` cache, with `GIT_TERMINAL_PROMPT=0` and no fetch or clone.

**Alternatives rejected.** *An HTTP server or authenticated endpoint.* Local stdio is enough for the requested agent access, and those features are not triggered. *Reusing the CLI record query path.* It creates `.lattice/records.lock` and may write `.lattice/records-index.bin`. *Exposing `draft` with model providers.* Hosted consent is interactive and per run, and MCP accepts no consent, provider, or model arguments.

**Revisit when.** Another Phase 03 item is triggered by its own owner request, a host requires a different MCP protocol version, or a read-only tool needs an additive result or query change.

## ADR-018 · One lock file and the format 3 package contract

**Decision (implementation, 2026-12-16).** Local, pinned Git, and installed package imports share the single committed `ontology.lock.json` beside `ontology.yaml`. Format 2 remains the local/Git-only format. Format 3 adds a name-sorted `packages` array whose entries are `name`, `ecosystem`, `version`, and `digest`; it is written whenever packages are present and refused for unknown formats or a format 2 lock carrying packages. A package digest is BLAKE3 over its canonical authored ontology and canonical mappings (`from`, `to`, `match`, `evidence`) with a domain tag and length prefixes.

Package imports use the list form with `package`, `ecosystem` (`pypi` or `npm`), and an exact `X.Y.Z` or caret `version` constraint. The legacy map form, package-qualified names, wildcards/prereleases/Git constraints, and non-package imports inside packages are refused. Installed packages are discovered offline from npm `node_modules` metadata or Python `importlib.metadata`/`RECORD`; Lattice never invokes `pip`, `npm`, `cargo`, a registry, a package manager, or installed package code. Imported terms use plain names with collision checks across sources. `lattice pkg add` inserts the import while preserving unrelated text/comments and writes both files atomically; `lattice pkg check` verifies read-only against the committed lock; `lattice pkg update` refreshes one direct package and its transitive package entries while preserving unrelated entries and never editing `ontology.yaml`. There is no `pkg remove`; remove the import manually and run `lattice lock`. MCP exposes no package commands and uses the same read-only resolver without writes.

**Why.** One lock file keeps a project's complete import graph reproducible and auditable in one deterministic JSON file, reuses the Phase 02 traversal and diagnostics, and avoids a second registry-like configuration surface (`lattice.toml` sources or a separate `lattice.lock`). Offline metadata discovery and canonical digests let CI detect changed installed ontologies or mappings without invoking package code or the network.

**Alternatives rejected.** *A separate `lattice.lock` with `[sources]` overrides.* It duplicates the import graph, creates a second source of truth, and conflicts with the implemented offline lock contract. *Package-prefixed names or loading package code.* Plain names match local/Git imports and collisions are already diagnosable; running package code would widen the trust boundary.

**Verification (2026-12-16).** The Phase 03 package-sharing checks have checked-in fixtures in `examples/package-share/` and a standard-library offline runner in `scripts/test_packages.py`, documented in [21](21-packages.md). The runner verifies both ecosystems, the package-to-package dependency, and changed installed ontology or mappings detection against the format 3 lock, and simulates three team members with three local Git clones plus a clean CI-style clone. That simulation is automated local verification, not a human team study or registry publication. It is included in `scripts/test_local.py --ci-core`; the core CI job passed on Linux, macOS, and Windows in [run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557) on commit `f680466` (see the [verification record](23-phase03-verification.md)). The current CI workflow gate runs on Windows only; Linux and macOS CI checks are deferred to be added later.

**Revisit when.** Another ecosystem (such as cargo packages) or multiple simultaneous package versions is supported, a later API needs standalone package loading, or package update needs a semantic diff against prior installed contents.

## ADR-019 · External-reasoner workflow is documentation only

**Decision (implementation, 2026-12-16).** The supported external-reasoner workflow is documented in [22](22-external-reasoner.md): run `lattice check` and `lattice export owl > ontology.ttl`, then load the OWL file into an external tool such as Protégé, Open Ontologies, or another reasoner and run consistency or entailment checks there. Lattice does not embed an OWL reasoner, execute a reasoner subprocess, add a reasoner dependency, or claim that any reasoner was run. Normal tests and CI do not require a reasoner installed. The guide states what the OWL projection omits, that imported and package terms are flattened and locks must be current before export, and that users must check external tool output themselves with no guarantee of equivalence to Lattice checks.

**Trigger assessment (2026-12-16).** The Phase 03 reasoner trigger is a user needing entailment checks on a change. That trigger has not been demonstrated; the owner asked to complete Phase 03 without supplying such a workflow or expected reasoner output. Documenting the existing export path adds no runtime code or dependency and does not invent an integration or a run claim.

**Alternatives rejected.** *Embedding a reasoner or spawning an external reasoner automatically.* Neither is triggered, both would add a dependency and a new semantic surface, and invoking an installed tool without a real workflow was not requested. *Claiming equivalence between OWL entailment and Lattice's closed-world checks.* They answer different questions and the projection is lossy.

**Revisit when.** A user supplies a concrete workflow that needs entailment checks on a change. Then record a new decision covering the tool, invocation, output contract, failure handling, tests, and licence before adding execution code.

## ADR-020 · Declarative metrics and actions remain untriggered

**Decision (implementation, 2026-12-16).** Lattice adds no declarative metric or action syntax, runtime, or hidden execution in Phase 03. The Phase 03 Build item allows a declarative metric or action only for a workflow someone runs today; no such workflow was supplied. The item remains untriggered and unimplemented, and it is not a blocker to closing Phase 03 because its trigger does not exist.

**Alternatives rejected.** *Adding speculative metric or action syntax without a user workflow.* It would imply execution semantics the product does not have and violate the no-hidden-execution rule. *Reinterpreting `draft` or `mcp` as an action runtime.* Drafting and MCP are review/read-only tools with their own boundaries, not workflow execution.

**Revisit when.** A user demonstrates a metric or action they run today, with a named job and test, and a decision records the syntax, execution boundary, and confirmation rules.

## ADR-021 · SQLite is an optional, off-by-default derived query accelerator only

**Trigger and owner direction (2026-12-17).** The recorded Phase 1 benchmark on the benchmark machine (HP EliteBook 845 G11, AMD Ryzen 7 8840HS, 31.3 GiB RAM, Windows 11 build `10.0.26300`) measured a warm selective-query median of **`0.446 s`** for `Item where bucket=42` over one million `put` operations, below the owner's one-second target; all four warm runs were under `0.5 s`, and the first build was `6.723 s` ([phase1-benchmark.md](phase1-benchmark.md), [05](05-data-and-storage.md)). The Candidate A trigger in [24](24-conditional-extensions-plan.md) section 2 is therefore still not met, and the target is still met. On 2026-12-17 the project owner explicitly directed implementation of Candidate A anyway as a strictly opt-in experiment. This ADR records that direction rather than a benchmark-miss trigger.

**Decision.** SQLite is an optional, **off-by-default** derived acceleration cache for evaluation only. JSONL remains the authoritative, human-readable, exportable source of truth. There is no data migration, no dual write, no public `QueryOptions` or `QueryRecord` shape change, no `lattice.toml` setting, no binding exposure, no MCP exposure, no new admin command, no feature-on CI job, and no registry publication or feature-on artifact approval.

- **Feature and dependency:** `crates/lattice-ontology/Cargo.toml` defines an optional Cargo feature `sqlite` (`default = []`, `sqlite = ["dep:rusqlite"]`). Default builds and their compiled dependency graph remain unchanged. The implementation uses `rusqlite` `0.37.0` with bundled SQLite (`libsqlite3-sys` `0.35.0`; both MIT), chosen because that version is verified in the offline build cache; the plan's `0.43.x` was a candidate note and was not available offline. Bundled SQLite adds a C compile step and binary size only when the feature is enabled, and avoids requiring a system SQLite library on Windows and elsewhere. `Cargo.lock` changes only for this optional tree.
- **Cache lifecycle and authority:** the feature-gated accelerator lives beside `src/records/index.rs` in `src/records/sqlite_index.rs` and writes only `.lattice/records-index.sqlite3` under the Git-ignored `.lattice/` folder. The cache is derived, deletable, and rebuilt from JSONL whenever the shared schema/log BLAKE3 fingerprint, format magic (`LATQSQL1`), format version (`1`), or BLAKE3 body checksum over its derived rows mismatches. JSONL never depends on it, and deleting `.lattice/records-index.sqlite3*` is the reset. Current-state equality query shapes use the same canonical value encoding, subclass handling, filter semantics, candidate cutoff/fallback, ordering, follow, and output contract as the existing equality index; `--as-of` and non-equality shapes keep full replay.
- **CLI opt-in:** `lattice query ... --accelerator sqlite` is available only in feature-on builds and is absent from feature-off help and argument parsing. Without the flag, `lattice query` keeps using the existing `.lattice/records-index.bin` path and never creates the SQLite cache. Exposing it to bindings, MCP, configuration, or shipped artifacts needs a separate owner decision.
- **Safety and concurrency:** builds take the existing shared/exclusive `.lattice/records.lock` sequence, build in a temporary file under `.lattice/`, sync, and rename into place. Symlinked or hard-linked cache files and symlinked `.lattice/` are refused with the existing `files::link_problem` rules. The connection is local-only with bundled SQLite, no extension loading (`load_extension` is not enabled), fixed schema and fixed bound-parameter queries only (no user SQL), and `journal_mode=DELETE` plus temporary-file cleanup so no derived side files linger. If the cache cannot be read, verified, or written, queries fall back to the existing JSONL/equality-index path without modifying logs or returning suspect-cache results; a failed fallback reports a normal storage error.
- **Forgotten data and MCP:** `lattice forget` removes the derived SQLite cache (and side files) before reporting success, including in feature-off builds, so forgotten operations do not survive in it. Writes, links, unlinks, deletes, imports, and schema changes invalidate by fingerprint. MCP keeps its six read-only tools and ADR-017 boundary: `query_records` reads JSONL directly without the project lock and never reads or writes any records index or SQLite cache, whether or not the feature is compiled in.

**Non-goals.** Replacing or migrating JSONL into SQLite; SQL output or a SQL console; user-defined SQLite schemas or arbitrary cache paths; encryption at rest, server mode, or multi-user storage; record writes, import, or forget through SQLite; MCP or binding exposure; shipping feature-on artifacts or publishing to a registry; changing Windows-only CI to add feature-on jobs in this slice.

**Acceptance verification.** Feature-off and feature-on Rust test suites, Clippy with `-D warnings`, formatting, and release build checks cover parity across replay, the existing index, and SQLite; value types, many-valued attributes, subclasses, multiple filters, follow, ordering, deletion, broad-match fallback, and `--as-of` replay; cache build/reuse/missing/corrupt/truncated/wrong magic/version/fingerprint/checksum/table-tamper rebuild; symlink and hard-link refusal; write/import/delete/forget invalidation; forgotten-id absence from cache and JSONL; and unwritable-cache fallback. The feature-off build is checked to have no `rusqlite`/`libsqlite3-sys` dependency. Current CI remains Windows-only; feature-on CI is not added. The 0.446 s benchmark target remains recorded as met (rechecked at `0.441 s` warm median in the local feature-on release sanity run); the opt-in SQLite run was `0.836 s` warm median, so the opt-in feature is not a claim that SQLite is required or faster ([25](25-phase04-sqlite-verification.md)).

**Revisit and deletion.** If the owner later wants feature-on artifacts, bindings, MCP, persistent configuration, or CI coverage, that needs a separate decision covering packaging, cross-language parity, and feature-unification risks. If the optional accelerator is unused after evaluation, a deletion review removes the feature, `rusqlite` dependency, accelerator module, CLI flag, tests, and docs and records the decision here.

## ADR-022 · Source plugins are explicit, opt-in, unsandboxed protocol v1 executables; one separate local-wiki reference package

**Trigger and owner direction (2026-12-17).** The Candidate B trigger in [24](24-conditional-extensions-plan.md) section 2 asks for a concrete named source workflow and test; no named external service was previously recorded. On 2026-12-17 the project owner directed implementation on this branch anyway. The concrete reference trigger is a **local Markdown wiki-folder source** implemented as a separate package (`plugins/local-wiki/`, checked-in fictional fixture notes), with no live service or network dependency. This ADR records that owner direction and the bounded opt-in slice; it is not a claim of a live issue-tracker/wiki API integration or registry publication.

**Decision.** Lattice supports source plugins only through an explicit CLI opt-in: `lattice ingest <input> --plugin <path>`, optional `--plugin-timeout <SECONDS>` (default `60`, zero rejected), and per-run `--consent-plugin`. There is no automatic `PATH` discovery, auto-install, background sync, plugin registry, `lattice.toml` setting, saved consent, bindings API, or MCP exposure. Without `--plugin`, existing ingest behavior is unchanged. The default core adds no dependencies; `Cargo.toml` and `Cargo.lock` are unchanged.

- **Consent and unsandboxed boundary:** the plugin is a separate process running with the user's permissions. Lattice does not sandbox its filesystem, environment, or network access and says so in the CLI warning, [09](09-sources-and-plugins.md), [11](11-security-and-privacy.md), and the reference package README. Before the ingestion run, Lattice runs the plugin's `--describe` metadata handshake, displays the resolved executable path, name, description, and the unsandboxed/no-sandbox warning, then prompts `[y/N]`. Only `y` or `yes` proceeds; refusal or EOF exits 2 without starting the ingestion run or changing any ingest file. Non-interactive scripts must pass `--consent-plugin` for each run; consent is never persisted. The explicit path must resolve to an existing file relative to the working directory; a missing path errors even if a matching name exists on `PATH`.
- **Protocol version 1:** `--describe` prints one JSON object on stdout (`protocol: 1`, non-empty `name`, non-empty `description`, optional `capabilities` containing only `"documents"`) and exits 0; diagnostics go only to stderr. A normal run receives one JSON request line on stdin containing only `protocol: 1` and `input` (the CLI input location), with no ontology contents, records, credentials, or model settings. It prints one JSON object per line on stdout in the existing ingest document format: required non-empty `id` and `source`, optional non-empty `time`, required string `text`, optional `metadata` object of string values. Unknown fields, missing required fields, wrong types, non-UTF-8/invalid JSON, duplicate IDs, protocol mismatch, empty output, and non-zero exit are clear failures. Plugin output is data and is never executed.
- **Process and safety rules:** Lattice spawns an argument array directly, never through a shell. Paths with spaces or shell metacharacters pass as arguments. An explicit `.py` path is run directly with the `python` interpreter (`python3` on Unix) with the script path as an argument; other paths execute directly. The child inherits the user's environment with every `LATTICE_*` variable removed (including `LATTICE_API_KEY`). Secrets are never written into the request, argv, project files, logs, or ingest output. Stderr is forwarded/captured with a `65,536`-byte bound and a truncation notice; noisy stderr does not corrupt stdout parsing. Each `--describe` or ingestion run is bounded (64 KiB description; 1,048,576-byte line; 4,194,304-byte total output) and timed out by killing and waiting for the child. Candidate cancellation/interrupt kills and reaps the child; cancellation flag, timeout, early exit, closed stdin, and closed/truncated stdout are tested.
- **Atomic publish and data lifecycle:** every emitted document is validated with the existing document rules before anything is written. `.lattice/ingest/documents.jsonl` is replaced atomically only after the plugin exits successfully and all output validates; refusal, failure, malformed output, timeout, or cancellation leaves the previous ingest file byte-identical and never publishes partial output. Drafting reads the published document format unchanged.
- **Reference package boundary:** the single reference plugin is the separate `plugins/local-wiki/` package with its own README, MIT licence, version metadata, Python 3.10+ standard-library executable source, fictional Markdown fixtures, and offline tests. It imports no Lattice crate or module, is not in the `lattice-ontology` crate, workspace, or lockfile, never touches the network, and works unchanged as an external process. No live issue-tracker/wiki adapter, service SDK, or second plugin is built. Publication of the core or plugin package to any registry remains owner-gated.
- **MCP and bindings unchanged:** `lattice mcp` keeps its closed six read-only tools and accepts no plugin, path, or consent arguments; plugin code is not exposed through MCP. Python and Node bindings expose no plugin API. The reference plugin has no server or account requirement.

**Non-goals.** Sandboxing, permission isolation, automatic discovery, auto-install, marketplace/catalog, scheduling or live two-way sync, service API clients/SDKs in the core, executing plugin code in-process, passing ontology data or Lattice secrets to plugins by default, plugin access to record writes/review/ontology edits/model providers/MCP, and more than one reference plugin in this slice.

**Acceptance verification.** Offline fixture and reference plugin tests cover `--describe`, successful ingest into the existing format consumed by `draft`, path spaces/metacharacters without shell interpolation, explicit path/no `PATH` scan, environment stripping including `LATTICE_*`, confirmation showing path/name/description/warning, refusal and non-interactive refusal without running ingestion, non-persistence of consent, MCP six-tool inventory with no plugin surface, malformed/non-UTF-8/wrong-type/missing/duplicate/unknown-field/version/oversized line and total failures preserving the previous ingest file byte-for-byte, non-zero exit/missing executable/early exit/truncated stdout/noisy stderr, timeout killing without orphan, cancellation flag, and the reference plugin's independence from Lattice imports. Checks and results are recorded in [26](26-phase04-plugins-verification.md).

**Revisit and deletion.** If the owner later wants more plugins, live service adapters, sandboxing, saved opt-in, bindings or MCP exposure, discovery, or registry publication, that requires a separate decision covering each boundary. If the plugin slice goes unused, a deletion review removes the plugin module, CLI flags, tests, docs, and the `plugins/local-wiki/` package and records the decision here; default ingest remains unchanged.

## ADR-023 · SPARQL is an optional, off-by-default local read-only query over the OWL export projection only

**Trigger and owner direction (2026-12-17).** The Candidate C trigger in [24](24-conditional-extensions-plan.md) section 2 asks for a concrete user request with a named SPARQL query or interoperability workflow and expected result; no prior SPARQL workflow request was recorded. On 2026-12-17 the project owner directed implementation of Candidate C anyway on branch `conditional-extensions-plan` (base `3c07ff7`), using the checked-in shop OWL projection SELECT and ASK queries as the bounded workflow and expected results. This ADR records that owner direction and the smallest optional slice; it is not a claim of a general federation, reasoner, or SPARQL endpoint feature.

**Decision.** SPARQL is an optional, **off-by-default** local read-only query surface over the existing OWL/Turtle export projection only. There is no embedded OWL/RDFS reasoner, entailment expansion, record-to-RDF mapping, JSONL record querying, network federation, update operation, HTTP endpoint or graph-store protocol, `lattice.toml` setting, MCP tool, binding exposure, default dependency, feature-on artifact publication, registry publication, or feature-on CI job in this slice.

- **Feature and dependency:** `crates/lattice-ontology/Cargo.toml` defines an optional Cargo feature `sparql` (`default = []`, `sparql = ["dep:oxigraph", "dep:spargebra"]`). Default builds and their compiled dependency graph remain unchanged. The implementation uses `oxigraph` `=0.5.13` with `default-features = false` (so the RocksDB store and `http-client` features are not compiled) and `spargebra` `=0.4.8`, the parser crate Oxigraph 0.5.13 already uses, for pre-execution AST validation. Oxigraph 0.5.14 was not chosen because it pins `oxrdf =0.3.6`, which conflicts with the existing `oxrdf =0.3.5`/`oxttl 0.2.5` test dependency; 0.5.13 pins `oxrdf =0.3.5`. Both crates are MIT OR Apache-2.0. The transitive tree (34 added lockfile packages, including the direct parser) was audited against ADR-013; each is MIT, MIT OR Apache-2.0, or (`ryu-js` only) Apache-2.0 OR BSL-1.0, used under its Apache-2.0 option. No C/native build step is added beyond the existing tree, and `Cargo.lock` changes only for this optional tree. `cargo tree` confirms no `oxigraph`/`spargebra` in the feature-off normal graph and no `oxhttp`/RocksDB feature in the feature-on graph.
- **Projection and data boundary:** the feature-gated module `src/sparql.rs` builds a fresh in-memory Oxigraph `Store` per invocation from the output of the existing `export(schema, Format::Owl)` projection. It reuses the same namespace, classes, attributes, relations, enums, flattened imported/package terms, and lock/import validation as `lattice export owl`; there is no second schema-to-RDF mapper. The dataset contains only the asserted exported triples; no inferred triples, RDFS/OWL entailment, JSONL records, `--as-of` history, or persisted database are added. Nothing is written to project files or caches.
- **CLI and output contract:** in feature-on builds only, `lattice sparql --query <FILE>` runs one query in the current project folder (`ontology.yaml`); `--query -` reads query text from standard input. Feature-off builds omit the subcommand from help and reject it as an unknown subcommand. Only read-only `SELECT` and `ASK` queries over the in-memory default graph are accepted; success prints only SPARQL 1.1 Query Results JSON (compact, trailing newline) to standard output. Invalid or refused query text, schema/lock/export failure, and limit hits exit 1 with diagnostics on standard error and no standard-output JSON; query-file/ontology I/O or usage errors exit 2. Query text and results are never written into the project or cache.
- **Validation, refusals, and limits:** query text over `65,536` bytes (64 KiB) is rejected before parsing. Parsed queries are validated before execution; SPARQL Update (including `LOAD`), `CONSTRUCT`, `DESCRIBE`, `SERVICE`, `FROM`/`FROM NAMED`, `GRAPH`, and custom extension functions (IRI function calls outside the standard XSD datatype casts) are refused before execution. The in-memory default graph is the only graph. The default wall-clock deadline is `5` seconds, the maximum `SELECT` result rows is `1,000`, and the maximum serialized JSON output is `1,048,576` bytes (1 MiB). Results are serialized into a bounded buffer and only written on success; exceeding a limit returns a clear error with non-zero exit and never truncates silently. One worker thread parses, validates, and runs the query, so the deadline covers parsing too. At the deadline the command returns the error at once and asks Oxigraph to stop through its cancellation token; the process exit ends any remaining work, while in a library host the thread ends on its own later. The worker reserves a 1 GiB stack because the parser and evaluator recurse per nested or chained term: on a default stack about 100 nested parentheses aborted the process. There is no separate memory limit: a query that builds very large strings can use gigabytes before the deadline. No remote graph access is possible: the evaluator has no HTTP service handler feature, no `SERVICE`/`FROM` form passes validation, and the dataset is in memory only.
- **Architecture, API, config, bindings, MCP, and packaging:** the Rust library exposes feature-gated `sparql::query_schema` plus `QueryLimits`, constants, and `SparqlError`; the default `Project` API is unchanged. No config key is read from `lattice.toml`. `lattice mcp` keeps its closed six read-only tools and no SPARQL tool; feature compilation does not alter MCP code paths or feature-off behavior. Python and Node bindings, default wheels/native modules, and default Cargo artifacts are unchanged and do not build the feature. Feature-on release binaries are local source-build evaluation artifacts only; shipping feature-on artifacts or adding feature-on CI remains owner-gated. Current CI remains Windows-only.

**Non-goals.** Embedded OWL/RDFS reasoner or entailment claims; network federation, `SERVICE`, remote `FROM`/`FROM NAMED`, endpoints, graph-store HTTP protocol, or remote file loading; SPARQL Update, writes, persistence, triple-store authoring, or changing `ontology.yaml` representation; querying JSONL records or adding a record-to-RDF mapping; SPARQL 1.2 conformance claims; MCP or binding exposure; default dependency or registry/artifact publication; feature-on CI changes.

**Acceptance verification.** Feature-on unit and CLI tests cover golden `SELECT` and `ASK` queries over the shop OWL projection (`crates/lattice-ontology/tests/golden/sparql/`), imported local and package term flattening and lock/digest validation matching export, invalid syntax, update/CONSTRUCT/DESCRIBE/SERVICE/FROM/FROM NAMED/LOAD/GRAPH/custom-function refusals with empty stdout and no project writes, oversized query text, row/output limits without partial output, default 5-second timeout on a complex query, deeply nested and long chained queries without a stack overflow, and absence of record data or inferred triples. Feature-off tests cover omission and rejection of the command, and the existing suite/MCP six-tool tests remain unchanged. Checks and results are recorded in [27](27-phase04-sparql-verification.md).

**Revisit and deletion.** If the owner later wants feature-on artifacts, bindings, MCP exposure, configuration, federation, an endpoint, record querying, a reasoner, or CI coverage, that needs a separate decision covering packaging, cross-language parity, network/security, and feature-unification risks. If the optional SPARQL slice goes unused after evaluation, a deletion review removes the feature, optional dependencies, `src/sparql.rs`, CLI subcommand, golden/test files, and docs and records the decision here; default builds remain unchanged.

## ADR-024 · A read-only web explorer on this machine only

**Trigger and owner direction (2026-12-22).** The owner asked for a web interface for looking at an ontology and its records, and agreed that the first version is view-only ([40](40-explorer-website-docs-plan.md)).

**Decision.** `lattice explore` serves an embedded page and a small JSON API over HTTP until the user stops it.

- It listens on `127.0.0.1` only. No option changes the address.
- It accepts only `GET`, and only when the `Host` header names that address or `localhost` with the right port. It sends no cross-origin headers.
- Every data request needs a random token made for that run. The token travels in a request header; the page receives it in the URL fragment, which browsers do not send to servers.
- Every response forbids outside requests with a content security policy, and the page shows record values as text.
- It writes nothing: no record logs, ontology, lock file, or index.

**Why.** A page is the quickest way to see what a draft produced and why a question fails. This is a command the user starts, not the server that [ADR-008](#adr-008--local-first) rules out: it needs no account and no internet connection, and only this machine can reach it. It is not the graphical editor or hosted service that the [development plan](18-development-plan.md) rules out, because it cannot change anything.

**Alternatives rejected.** *A static HTML export.* It would copy every record into a file and could not page a large project. *A listening address option.* Sharing records over a network would need sign-in and transport security. *An HTTP server dependency.* Serving a few `GET` routes to one local user needs little code.

**Revisit when.** Reviewing drafts in the page is requested. That writes, so it needs its own decision.
