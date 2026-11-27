# 10 · Packaging, APIs, and SDKs

> **Status:** draft v0.2 (2026-11-28) · decisions: [ADR-010](14-decision-records.md), [ADR-013](14-decision-records.md) · blueprint only · **names are pending the project owner's decision (see 13.7)**

## 10.1 Principles

- **One implementation of behaviour.** Every binding wraps the same stable façade, `lattice-api`. No binding reimplements validation, governance, or retrieval.
- **A small compatibility surface.** Only `lattice-model` and `lattice-api` are compatibility commitments. Every other crate is internal and is versioned in lockstep with the façade.
- **Native first.** Python and Node get the full native core. The browser build is a reduced subset. Capabilities that only work natively are not forced into WebAssembly.

## 10.2 Registry names

The names below were checked on 2026-11-28. A name that is free today is not reserved. Reserving a name means publishing under it, which is an outward-facing action. It should wait for the naming decision.

| Registry | Taken | Free |
|---|---|---|
| crates.io | `lattice`, `lattice-core` (version 0.1.0) | `lattice-model`, `lattice-api`, `lattice-store`, `lattice-cli`, `lattice-ontology` |
| PyPI | `lattice` | `lattice-ontology` |
| npm | `lattice`, `@lattice/core` | `lattice-ontology` |

`@lattice/core` is reported as taken in the Opus draft and was not checked independently. The other entries were checked against each registry.

**Recommended names.** The distribution name is `lattice-ontology` on PyPI and npm. The Python import name is `lattice_ontology`, not `lattice`. The bare name `lattice` is already taken on PyPI, and an import name that collides with another installed package would cause silent breakage. Crates are published under the `lattice-ontology-*` prefix, if the project name is kept. Otherwise they can be renamed before any release ([13](13-roadmap-risks-and-open-questions.md)).

## 10.3 Workspace

The target workspace below is the full layout. Phase 0 builds only the subset marked **P0**.

```text
lattice/
├── Cargo.toml                       # workspace; edition 2024
├── crates/
│   ├── lattice-model/               # P0  terms, statements, assertions, intervals, identifiers; no I/O, no async
│   ├── lattice-rdf/                 # P0  Turtle, N-Quads, JSON-LD, RDF/XML; RDFC-1.0; canonical formatting
│   ├── lattice-ontology/            # P0  modules, manifests, lockfile, OWL, SHACL, SKOS model
│   ├── lattice-network/             #     imports, SSSOM alignments, OCI registry client, health metrics
│   ├── lattice-store/               # P0  the Store trait and its conformance suite
│   ├── lattice-store-sqlite/        # P0  embedded backend
│   ├── lattice-store-pg/            #     PostgreSQL backend (feature-gated)
│   ├── lattice-index/               #     Tantivy full text, vector search, Oxigraph projection
│   ├── lattice-query/               # P0  LQ planner and executor, time travel, SPARQL bridge, context()
│   ├── lattice-reason/              #     OWL 2 RL materialization, SHACL Core validation
│   ├── lattice-ingest/              #     connector runtime, protocol v1, scheduling, checkpoints
│   ├── lattice-connectors/          #     native connectors, one feature flag each
│   ├── lattice-parse/               #     document parsing, chunking, tree-sitter
│   ├── lattice-llm/                 #     model providers, content-addressed cache, budgets
│   ├── lattice-extract/             #     schema slicing, prompts, constrained output, grounding
│   ├── lattice-resolve/             #     blocking, scoring, adjudication, union-find identity
│   ├── lattice-govern/              #     change proposals, semantic diff, review lanes, migrations
│   ├── lattice-evolve/              #     drift detection, schema induction (experimental)
│   ├── lattice-policy/              #     Cedar authorization, tenancy, ACL inheritance
│   ├── lattice-audit/               #     hash-chained audit log
│   ├── lattice-eval/                #     benchmark harness, CQ runner, judges
│   ├── lattice-api/                 # P0  the stable façade: DTOs and Workspace and Session handles
│   ├── lattice-server/              #     axum HTTP with OpenAPI, tonic gRPC
│   ├── lattice-mcp/                 #     MCP server (rmcp)
│   └── lattice-cli/                 # P0  the `lattice` binary (clap)
├── bindings/
│   ├── python/                      #     PyO3 and maturin; PyPI `lattice-ontology`; import `lattice_ontology`
│   ├── node/                        #     napi-rs; npm `lattice-ontology`, with per-platform optional packages
│   └── wasm/                        #     wasm-bindgen; npm `lattice-ontology-wasm`
├── proto/lattice/v1/                #     gRPC contract
├── schemas/api/v1/                  #     JSON Schema for façade DTOs, generated and checked in CI
├── ontologies/                      #     lx-core, lx-prov, lx-core-bfo (see 05, section 5.8)
├── connectors/examples/             #     protocol-v1 connectors in Python and TypeScript
├── bench/                           #     benchmark scenarios and recorded hardware
├── docs/                            #     this blueprint
└── web/                             #     landing website; reserved; not a Cargo member
```

Dependencies run in one direction. `lattice-model` sits at the bottom and has no async runtime, so the data model compiles anywhere. The façade sits above the domain crates. The bindings and the binaries sit at the top. The bindings depend only on `lattice-api`.

Phase 0 builds about eight crates: model, rdf, ontology, store, store-sqlite, query, api, and cli.

## 10.4 The façade

The façade is a set of coarse operations. Each one takes versioned request types and returns versioned result types.

| Operation | Purpose |
|---|---|
| `open` | Open a workspace, a local one or a server profile. |
| `submit_revisions` | Submit a batch of source revisions for ingestion, with an idempotency key. |
| `validate` | Validate a module, a bundle, or a proposal, and return a report. |
| `propose` | Build a change proposal against a named parent release. |
| `review` | Record an approval or rejection on a proposal or on a queued fact. |
| `publish` | Publish a proposal as a new release. |
| `query` | Run an LQ or SPARQL query over a view. |
| `context` | Build a `ContextPack` for an agent question ([09](09-storage-query-and-retrieval.md), section 9.8). |
| `explain` | Return the evidence behind one assertion, already filtered for the caller. |
| `diff` | Compare two releases or two ledger positions. |
| `replay` | Rebuild a run from recorded artifacts, with no model calls. |
| `export` | Export modules, N-Quads, or evidence manifests. |

Rules that apply at the boundary:

- **Idempotency.** A repeated `submit_revisions` with the same key returns the earlier receipt. Reusing a key with different content is a conflict.
- **Parent checks.** A `publish` against an unexpected parent returns a conflict that names the current release.
- **Identifiers.** IDs cross the boundary as strings. Integers that can exceed 2⁵³ are also strings, so that JavaScript clients keep them exact.
- **Paging.** Results are paged. Iterators never cross the boundary.
- **Errors.** The error type is a closed enum with stable codes: `LX-E1xxx` for validation, `2xxx` for storage, `3xxx` for policy, `4xxx` for models, and `5xxx` for connectors.
- **Async.** Work runs on tokio inside the core. Python sees awaitables, with blocking wrappers as well. Node sees promises.
- **Caller context.** The transport builds the caller's identity from its authentication. Rust callers pass a context that the engine issued.
- **Nothing internal leaks.** No database connection, internal index, connector secret, or Rust ABI is exported.

A sketch in Rust:

```rust
let ws = Workspace::open("./acme.lattice", OpenOptions::default()).await?;
let receipt = ws.submit_revisions(batch, IdempotencyKey::new("slack-2026-11-28")).await?;
let pack = ws.context(ContextRequest::new("Who owns the Globex renewal?")
    .as_of_valid("2026-12-01")).await?;
```

DTOs are serde types. Each has a matching JSON Schema, checked in CI, and a matching protobuf message. Generated Python and TypeScript types come from those schemas.

## 10.5 Bindings

| Target | Tooling | Artifacts | Scope |
|---|---|---|---|
| **PyPI** | PyO3 and maturin, abi3 wheels for Python 3.10 and later | manylinux x86_64 and aarch64, musllinux, macOS universal2, Windows x64 | Full façade. Async through `pyo3-async-runtimes` (name to verify; formerly `pyo3-asyncio`). |
| **npm (Node)** | napi-rs | A prebuilt `.node` file per platform, as optional dependencies | Full façade |
| **npm (browser)** | wasm-bindgen and wasm-pack, as `lattice-ontology-wasm` | An offline subset: RDF I/O, formatting, SHACL validation, diff, and LQ over an in-memory snapshot | No connectors, no store backends, no LLM |
| **Server clients** | OpenAPI and gRPC code generation | Other languages, as needed | Over HTTP or gRPC |

The Python and Node versions match the façade version. The wheel and npm matrices are widened only after Rust feature parity is verified.

Rejected alternatives:

- **UniFFI.** Better suited to Kotlin and Swift, not to Python and Node.
- **A C ABI.** It would put memory safety in every binding.
- **WebAssembly for Node.** Native napi is faster, and it has filesystem access and threads.

The PyO3 and napi-rs crates are both Rust code. PyO3's repository is Apache-2.0 and maturin's is Apache-2.0, and napi-rs is MIT under its LICENSE file, as checked on 2026-11-28 ([15](15-references.md)).

## 10.6 Command-line interface

`lattice` provides: `init`, `fmt`, `validate`, `diff`, `query`, `ingest`, `replay`, `review`, `propose`, `network health`, `upgrade`, `export`, `serve`, `mcp`, and `eval`.

Commands work on local workspaces and against server profiles. They emit stable JSON errors, so that scripts can depend on them.

## 10.7 HTTP, gRPC, and MCP

**HTTP** (axum) follows an OpenAPI 3.1 description. v1 exposes proposals, ingestion jobs, releases, queries, and evidence. `POST` returns the earlier receipt on an exact replay.

**gRPC** (tonic) is added when streaming benchmarks justify it. It calls the same application service as HTTP.

**MCP** (`rmcp`, Apache-2.0 at crate level, version 3.12.0) runs over stdio, or over streamable HTTP at `/mcp`. Its tools are:

| Tool | Scope | Behaviour |
|---|---|---|
| `lattice_context` | read | Returns a `ContextPack` for a question |
| `lattice_query` | read | Runs a bounded LQ or SPARQL query |
| `lattice_get_entity` | read | Returns one entity, with its facts |
| `lattice_history` | read | Returns the history of a fact, including its supersession chain |
| `lattice_check_answerable` | read | Reports whether the network covers a question, following S1's pattern [S1] |
| `lattice_propose_assertion` | write | Adds a candidate fact that always lands in review |

Write tools never accept T-box changes. Proposals arrive through the change-proposal path ([07](07-governance-and-evolution.md)), which needs a human approval. Agents receive evidence as quoted, labelled data ([06](06-ingestion-and-extraction.md), section 6.12).

The typed MCP surface follows S6's design [S6].

## 10.8 Versioning and compatibility

- `lattice-api` is frozen at 1.0. Within a major version, its DTOs change only additively. Its wire format carries the marker `lattice.api.v1`.
- Other crates are internal and versioned together. Python and npm versions match `lattice-api`.
- Protobuf field numbers are preserved, and removed fields are reserved. New fields are optional. Readers ignore unknown fields, except for publish inputs. An unrecognized field that could change meaning makes the request fail, rather than being ignored.
- Incompatible changes need a new major API path.
- The on-disk store has a versioned header. Newer minor versions read older formats. Migration is explicit, through `lattice store migrate`.
- The module format has its own `format_version`, separate from the API and the store.
- Backup, restore, and upgrade are tested between supported server releases.

## 10.9 Where `web/` fits

`web/` holds the landing site and the public documentation entry point. It sits outside the Cargo workspace and outside the binding builds. It may use `docs/` and the `lattice-ontology-wasm` package, for an in-browser playground. Its CI is separate, so a change to the site never triggers a Rust release. The site's own design is out of scope for this blueprint.
