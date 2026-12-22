# 11 · Security and privacy

> **Status:** policy blueprint (2026-11-28) · updated 2026-12-17 for the optional off-by-default derived SQLite accelerator, explicit opt-in source plugins, and the optional off-by-default local read-only SPARQL feature · some controls are planned, not yet implemented · decisions: ADR-008, ADR-013, ADR-021, ADR-022, ADR-023

Lattice is a local tool. Most of its security comes from what it refuses to do: it runs nothing from the files it reads, it writes only inside the project, and it talks to the network only when the user configures it to.

## Principles

1. **Local first.** Every core task works offline.
2. **No telemetry in version 1.** Lattice sends no usage data anywhere.
3. **Data is data.** Schemas, records, documents, and model output are never executed.
4. **Writes stay inside the project.** Lattice writes to the project folder, the `.lattice` folder inside it, and the explicit output paths the user gives.
5. **Secrets come from the environment.** They never go into a project file, a log, or a cache.
6. **The user chooses the network.** Lattice connects only to a model provider the user has configured. Local MCP is read-only and uses no network. Source plugins are explicit opt-in separate programs with no auto-discovery or saved consent; Lattice itself makes no network call for them, while a plugin may use the network and the user's environment outside Lattice's control (unsandboxed warning in [09](09-sources-and-plugins.md)). The optional feature-gated `lattice sparql` command is local and in-memory only: it has no HTTP endpoint, graph-store protocol, federation, remote `FROM`/`FROM NAMED`, `SERVICE`, or `LOAD`, and refuses those forms before execution (ADR-023).
7. **Agent access is read-only.** `lattice mcp` serves a closed set of six read-only tools over local stdio, takes the project from the working directory, writes nothing, and accepts no consent, provider, review, or path arguments ([20](20-mcp-server.md)).

## Threats and controls

| Threat | Example | Control |
|---|---|---|
| Prompt injection | A document tells the model to add a class named "Admin" | The model's output is validated, and every proposal must quote its source. Injected instructions are only text. |
| Fabricated evidence | The model invents a quote | Quotes must appear verbatim in the source. Unverified proposals are rejected. |
| Malicious schema | A YAML file that expands enormously (a "YAML bomb") | Limits on file size, nesting depth, and alias expansion. Tested with known bomb files. |
| Malicious plugin | A plugin reads files or credentials, contacts the network, or runs unexpectedly | Plugins run only through an explicit `lattice ingest --plugin <path>` file path with no `PATH` scan, auto-install, discovery, binding, or MCP surface. Each invocation shows the resolved path, `--describe` name/description, and an unsandboxed/no-sandbox warning and requires interactive `yes` or explicit per-run `--consent-plugin`; refusal or EOF never starts the ingestion run and consent is never persisted. Plugins run with user permissions and are not sandboxed; the core cannot restrict their files, environment, or network, and docs say so. `LATTICE_*` variables (including `LATTICE_API_KEY`) are removed from the child; Lattice writes no secrets to the request, argv, files, or logs ([09](09-sources-and-plugins.md), ADR-022). |
| Malicious or broken plugin output | A plugin emits malformed, enormous, noisy, hanging, or partial output, or spawns an orphan | Protocol v1 checks `--describe` and `--consent-plugin` opt-in; unknown/missing/wrong-type fields, non-UTF-8, duplicate IDs, invalid JSON, and version mismatch fail clearly. Bounds: 64 KiB description, 1 MiB line, 4 MiB total, 64 KiB bounded stderr forwarding plus truncation notice, configurable timeout default 60 s. Errors/timeout/cancel kill and wait for the child without publishing; `.lattice/ingest/documents.jsonl` is replaced atomically only after successful exit and full validation, leaving the previous file byte-identical on any failure ([09](09-sources-and-plugins.md), ADR-022). |
| Path tricks | Record data or lock files escape through a symlinked directory | The record store refuses symlinked `.lattice/` and `data/` directories, and refuses symlinked or hard-linked log files. The optional SQLite accelerator also refuses symlinked or hard-linked cache files and symlinked `.lattice/` using the same link rules, and builds through a temporary file under `.lattice/` followed by an atomic rename. Explicit output paths are checked against the project folder before any write. |
| Secret leakage | An API key ends up in a committed file or is handed to a plugin | Provider keys are read from the environment and sent in the HTTP authorization header; Lattice does not write them to project files, argv, logs, plugin requests, or plugin output. Plugin children inherit the user's environment minus every `LATTICE_*` variable; plugins needing service credentials use user-set variables or the user's credential store ([09](09-sources-and-plugins.md), ADR-022). |
| Data exposure to a provider | Personal documents sent to a remote model | Consent on every run. The prompt lists source files and sizes; local providers keep requests on the machine. |
| Compromised dependency | A library with a known vulnerability | Lock files pin versions. The Release readiness workflow checks RustSec advisories with `cargo deny`. |
| Compromised release | A tampered package on a registry | Trusted publishing, provenance, and signed checksums. Users can verify them. |
| Cache exposure | Quoted source text appears in a cached model response, or a derived query cache retains record data | Caches stay under the Git-ignored `.lattice/` folder; remove `.lattice/cache/model-responses/` to clear model responses. The optional derived SQLite cache at `.lattice/records-index.sqlite3` is opt-in, contains derived current-state index rows only, is rebuilt from JSONL, and is removed together with its side files by `lattice forget` before success (including feature-off builds). Delete `.lattice/records-index.sqlite3*` to reset it. |
| Agent access through MCP | A local agent host asks Lattice to edit files, call a remote model, review proposals, run a plugin, or expose secrets | `lattice mcp` is read-only over stdio with one closed registry of six read-only tools. It writes nothing, starts no network or model call, returns no secret or environment value, and has no write, review, or plugin tool. `query_records` reads JSONL directly without the project lock and never reads or writes `.lattice/records-index.bin` or the optional `.lattice/records-index.sqlite3` cache, even in a feature-on build. Reading a cached pinned Git import runs local read-only `git` commands (`rev-parse`, `ls-tree`, `cat-file`) against `.lattice/git`, never fetch or clone. Hosted-model and plugin consent remain CLI-only per-run choices, and MCP accepts no consent, provider, model, plugin, or path arguments. See [20](20-mcp-server.md). |
| Optional SQLite accelerator | A derived cache drifts, leaks via links, executes extensions, or exposes forgotten data | Off-by-default feature and explicit CLI flag; JSONL stays authoritative; fingerprint, magic, version, and body checksum rebuild on mismatch; symlink/hard-link refusal; bundled local-only SQLite with no extension loading and delete journal; fixed bound-parameter queries only; unwritable/suspect cache falls back; `forget` removes the cache and side files; no MCP, binding, config, or default artifact exposure (ADR-021). |
| Optional SPARQL query | A complex query exhausts CPU/memory, attempts network federation or remote graph loading, runs update/custom code, or exposes records/reasoner behavior | Off-by-default Cargo feature `sparql` with `oxigraph` default features disabled (no RocksDB or HTTP client) and an in-memory dataset built only from the asserted OWL/Turtle export projection; no records, `--as-of`, reasoner/entailment, or project/cache writes. Pre-parse 64 KiB query cap; pre-execution refusal of update/`LOAD`, `CONSTRUCT`, `DESCRIBE`, `SERVICE`, `FROM`/`FROM NAMED`, `GRAPH`, and custom extension functions; default graph only; 5 s wall-clock deadline covering parsing and evaluation, 1,000-row cap, and 1 MiB serialized output cap with clear errors and no partial stdout. Queries run on a thread with a 1 GiB reserved stack, so deeply nested text reaches a result or a limit instead of overflowing the stack. Residual risk: there is no separate memory limit: a query that builds very large strings can use gigabytes before the deadline. No HTTP endpoint/graph-store protocol, MCP tool, binding, config key, or default dependency/artifact exposure (ADR-023). |

## The web explorer

`lattice explore` shows record values in a browser, so any website open in that browser is a possible attacker: pages can send requests to local ports. The command therefore listens on `127.0.0.1` only, accepts only `GET` with the expected `Host` header, sends no cross-origin headers, and requires a new random token for each run on every data request. A content security policy blocks requests to anywhere else, and values are shown as text. It writes no project file. Anyone who has the printed URL while the command runs can read the records, so do not share it ([ADR-024](14-decisions.md#adr-024--a-read-only-web-explorer-on-this-machine-only)).

## Personal data

Records about people are personal data. Lattice does not encrypt them. The protection comes from the folder's permissions and from disk encryption, both of which are the user's to manage.

`lattice forget` removes every line about one record, after confirmation, and removes the derived `.lattice/records-index.sqlite3` cache and side files before reporting success so forgotten operations do not survive in it (ADR-021). Git history can still hold older copies. Removing those means rewriting the history, which the tool does not do for the user. The documentation says so plainly.

## Licences

| Item | Position |
|---|---|
| Lattice itself | MIT, as in the repository's existing `LICENSE` file. The owner has decided to keep it ([13](13-roadmap-and-decisions.md)). |
| Dependencies | The [cargo-deny policy](../deny.toml) checks approved permissive licences, including Zlib for compression and Apache-2.0 with the LLVM exception for toolchain code. |
| Other tools in the research | Read for ideas only. No code is copied from them. This includes Ontexus (PolyForm Noncommercial) and the memory-paper code, which has no licence. |
| owlready2 | Not used. It is LGPL-3.0, which conflicts with the permissive policy. |
| Ontology packages | Each package keeps its own licence. Lattice does not currently report imported package licences, and there is no `lattice graph` command; inspect package metadata with the normal ecosystem tools. |

## Supply chain

- Dependencies are pinned in the lock files.
- The regular CI workflow runs build and test checks. The Release readiness workflow checks RustSec advisories and licences for the core and both Rust binding dependency graphs.
- Release artifacts are signed, and each release includes checksums and provenance.
- Publishing uses trusted publishing (PyPI) and provenance (npm), so no long-lived upload token is needed for PyPI.

## Reporting a vulnerability

A `SECURITY.md` file with a private reporting address is planned for the first public release. Until then, report problems privately to the project owner.
