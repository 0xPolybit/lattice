# 03 · Architecture

> **Status:** blueprint v1 (2026-11-28) · updated 2026-12-17 for the owner-directed optional off-by-default SQLite derived accelerator (ADR-021), explicit opt-in source plugins with one separate reference package (ADR-022), and the owner-directed optional off-by-default local read-only SPARQL feature over the OWL export projection only (ADR-023), alongside the single lock file, package resolution, and MCP server

## The idea in one picture

```text
  ontology.yaml ──┐
  data/*.jsonl ───┼──►  Lattice core (Rust)  ──►  checks · exports · queries · diff
  ontology.lock.json ─┘        ▲
                               │  the same behaviour everywhere
   lattice (command line)   lattice_ontology (Python)   lattice-ontology (Node)   lattice-ontology (Rust crate)
```

There is one core. Every interface is a thin layer over it, so a rule that holds in Python also holds in the command line and in Node.

## Parts

| Part | Job | Notes |
|---|---|---|
| **Schema reader** | Reads `ontology.yaml` and resolves names | Uses a maintained YAML parser ([14](14-decisions.md), ADR-011) |
| **Checker** | Applies the rules in [04](04-schema-language.md) and writes friendly messages | Errors, warnings, and hints |
| **Model** | The in-memory form of a checked schema | Classes, attributes, relations, enums, and imports |
| **Record store** | Reads and writes the JSON Lines files, and builds an in-memory index | JSONL stays authoritative; the optional `sqlite` feature adds an off-by-default derived query accelerator selected only by `query --accelerator sqlite` ([05](05-data-and-storage.md), ADR-021) |
| **Validator** | Checks records against the schema | Types, required values, uniqueness, enums, and relation targets |
| **Query engine** | Filters records and follows relations | JSONL record queries; the optional `sparql` feature adds a separate read-only SPARQL surface over the OWL export projection only (ADR-023), not record queries |
| **SPARQL (optional)** | Runs read-only `SELECT` and `ASK` queries over the in-memory OWL/Turtle export projection and returns SPARQL 1.1 Query Results JSON | Off-by-default Cargo feature `sparql` (`lattice sparql --query <FILE|->` in feature-on builds); reuses `export(Format::Owl)`, asserted triples only, no records/reasoner/network/update; query 64 KiB, 5 s deadline, 1,000 rows, 1 MiB output; not in default builds, bindings, config, or MCP (ADR-023) |
| **Exporters** | Writes OWL, SHACL, JSON Schema, Python, TypeScript, Markdown, and LinkML | Each exporter has golden-file tests; LinkML also has an own-tool check ([19](19-phase02-implementation.md)) |
| **Diff** | Compares two versions of a schema and classifies the changes | Used by the command line and in continuous integration |
| **Package resolver** | Finds installed PyPI and npm ontology packages and records the whole import graph in `ontology.lock.json` | Reads installed metadata offline; no package-manager calls, registry, or package code ([06](06-packages-and-networks.md), [21](21-packages.md)) |
| **Drafting** | Proposes a draft ontology from documents, with optional models | Off by default ([08](08-ai-drafting.md)) |
| **Sources** | Reads documents from built-in local files, exports, Git revisions, and PDF text; optional explicit source plugins | Built-in sources always available. `lattice ingest --plugin <path>` runs one explicit unsandboxed plugin executable speaking versioned JSON Lines v1 after confirmation or per-run `--consent-plugin`; no `PATH` scan, auto-install, saved consent, binding API, or MCP exposure. The separate `plugins/local-wiki/` package is a reference local Markdown plugin, not a core dependency ([09](09-sources-and-plugins.md), ADR-022) |
| **MCP server** | Serves six read-only tools over stdio | Closed read-only tool registry; no writes, network, model, or reasoner ([20](20-mcp-server.md)) |

## Interfaces

| Interface | Package name | Who uses it |
|---|---|---|
| Command line | `lattice` | Everyone. Built from source today; installable with `pip`, `npm`, or `cargo` after publication ([10](10-install-and-distribution.md)). |
| Python library | `lattice_ontology` (PyPI: `lattice-ontology`) | App developers and data people |
| Node library | `lattice-ontology` (npm) | Web and Node developers |
| Rust crate | `lattice-ontology` (crates.io) | Rust developers, and the source of everything else |

The Python and Node libraries are built with PyO3 and maturin, and with napi-rs. Both are thin. They call the Rust core and convert values, and they add no logic of their own ([10](10-install-and-distribution.md)).

## Project layout (what a user sees)

```text
shop/
├── ontology.yaml        the design (text, reviewed in git)
├── ontology.lock.json   committed lock: local/Git hashes and package versions/digests
├── lattice.toml         placeholder created by init; no settings are read from it yet
├── data/                records, one JSON Lines file per class
│   ├── customer.jsonl
│   └── order.jsonl
└── .lattice/            caches and logs; ignored by git
```

## Repository layout (proposed)

```text
Cargo.toml               workspace
crates/lattice-ontology/ the library and the `lattice` command line
bindings/python/         PyO3 and maturin → PyPI `lattice-ontology`
bindings/node/           napi-rs → npm `lattice-ontology`
plugins/local-wiki/      separate reference source plugin package (protocol v1, no core dependency or lockfile entry)
examples/                runnable examples, tested in all three languages
spikes/                  throwaway experiments that settled a decision (each has a RESULTS.md)
docs/                    this blueprint
web/                     informational Vite site (separate from the core)
```

## Technology choices

The selected libraries and licences are listed in [15](15-references.md); implementation dependency versions reflect the lockfiles dated there.

| Need | Choice | Licence | Note |
|---|---|---|---|
| Language | Rust (current stable) | n/a | Fast, and it produces one binary |
| Command line | `clap` 4.x | MIT or Apache-2.0 | Standard |
| YAML | `saphyr-parser` 0.4.1, the event parser of saphyr, chosen by a spike | MIT or Apache-2.0 | The reader builds its own tree from events. `serde_yaml` is deprecated and not used. See ADR-011. |
| JSON | `serde`, `serde_json` | MIT or Apache-2.0 | Standard |
| AI model calls (optional) | `ureq` 2.12.x | MIT or Apache-2.0 | Blocking HTTP requests, used only when a provider is configured |
| Provider endpoint parsing | `url` 2.x | MIT or Apache-2.0 | Parses hosts before consent and API-key rules are applied |
| Local record store (optional) | `rusqlite` 0.37.0 with bundled SQLite (`libsqlite3-sys` 0.35.0) | MIT | Optional, off-by-default Cargo feature `sqlite` for the derived query accelerator only; not compiled by default or in bindings; JSONL stays authoritative (ADR-021) |
| Source plugins (optional) | Separate executable packages; reference `plugins/local-wiki/` uses Python standard library | Own package licence (reference package MIT) | No core dependency, crate membership, or lockfile entry; explicit `--plugin` protocol v1 only, unsandboxed with per-run consent; not in bindings or MCP (ADR-022) |
| Turtle reader in the tests | `oxttl` 0.2.x, with `oxrdf` 0.3.x | MIT or Apache-2.0 | Reads the OWL export back, so the golden file is checked by a second parser. The writer is hand-written, because oxttl's serializer cannot write RDF lists (`owl:oneOf`). |
| SPARQL (optional) | `oxigraph` `0.5.13` with `default-features = false`, plus `spargebra` `0.4.8` for pre-execution AST validation | Apache-2.0 or MIT | Optional, off-by-default Cargo feature `sparql`; no RocksDB or HTTP client feature; local in-memory query over the OWL export projection only, no reasoner/federation/update; not compiled by default or in bindings (ADR-023). Transitive licences are recorded in [14](14-decisions.md) ADR-023 and [27](27-phase04-sparql-verification.md). |
| Python binding | PyO3 with maturin | Apache-2.0 | abi3 wheels, one wheel per platform |
| Node binding | napi-rs | MIT | Prebuilt binaries per platform |

## Design rules

1. **Text first.** The design is a YAML file a person can read. Machines read it too, and they never need a database to do so.
2. **Data as files.** Records are plain files, so they can be diffed, reviewed, and restored with the usual tools.
3. **No service.** Nothing runs in the background, and nothing needs a network connection, except an AI provider the user has chosen.
4. **One core, three front doors.** Behaviour is defined once, in Rust. The language bindings are thin.
5. **Same examples everywhere.** Each example runs in the command line, Python, and Node, and CI checks that the outputs match.
6. **Safe by default.** Schemas, records, model output, and plugin output are treated as data, never as code. Source plugins are opt-in unsandboxed executables behind confirmation or explicit per-run consent, never discovered or run by MCP.

## Testing

- **Golden files** for every exporter. A change to an output shows up as a reviewable diff.
- **Property tests** for diff and validation, which generate random schemas and check the invariants.
- **Install tests** for source builds and local installs on Windows in continuous integration (the current CI gate; Linux and macOS CI checks are deferred to be added later); registry install checks follow publication.
- **Cross-language tests** that run the same examples in Rust, Python, and Node.
