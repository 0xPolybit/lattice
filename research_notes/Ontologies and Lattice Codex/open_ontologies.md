# Open Ontologies repository — research notes

Researcher: Kimi K3.1 Pro, in the main thread. Primary source inspected 2026-12-10; code was not executed and claims were not benchmarked.

Repository: https://github.com/fabio-rovai/open-ontologies

## 1. What it is now

Open Ontologies is a Rust 2024 single-binary RDF/OWL ontology engine, CLI and MCP server. `Cargo.toml` declares version **2.1.0**, Rust **1.89+**, and MIT license. Its package description names RDF/OWL building, validation, querying and reasoning, native SHIQ tableaux, SHACL and SPARQL with no JVM.

This directly invalidates the earlier Lattice blueprint assumption that Rust was uncrowded at the ontology layer. The project is much closer to a full formal ontology engine and operations toolkit than Lattice intends to be.

Primary sources: https://raw.githubusercontent.com/fabio-rovai/open-ontologies/main/Cargo.toml ; https://raw.githubusercontent.com/fabio-rovai/open-ontologies/main/LICENSE .

## 2. Implementation evidence, not just README claims

`src/lib.rs` publicly exposes modules for graph/storage, ingestion, schema, RDFS/OWL-RL/SHIQ reasoning, SHACL, SPARQL support through Oxigraph, alignment/crosswalks, planning, lifecycle, temporal and truth maintenance, derivation provenance and justification, module extraction, RAG evaluation and embeddings.

`src/main.rs` implements a broad CLI: load/save/query/diff/lint/convert, data ingestion and SHACL, reasoning profiles, certified inference and finite-model/prover paths, plan/apply/lock/drift/monitor/lineage, alignment feedback, versions/rollback and MCP transports.

`Cargo.toml` confirms Oxigraph, SQLite, Axum/rmcp/Tokio, optional PostgreSQL/DuckDB, optional local ONNX embeddings and WASM plugins. It also pins a patched Oxigraph fork by revision. The feature surface is large and explicitly operational.

Sources: https://raw.githubusercontent.com/fabio-rovai/open-ontologies/main/src/lib.rs ; https://raw.githubusercontent.com/fabio-rovai/open-ontologies/main/src/main.rs ; https://raw.githubusercontent.com/fabio-rovai/open-ontologies/main/docs/architecture.md .

## 3. Meta-model and architecture

Its native model is RDF/OWL, not a simplified custom YAML schema. RDF graphs are stored in Oxigraph (memory by default, persistent mode available), while SQLite holds state such as lineage/version/feedback. It supports RDFS, OWL-RL variants and native SHIQ tableaux, SHACL validation and SPARQL query.

The engine also ingests CSV, JSON, XML, YAML, XLSX and Parquet, with optional SQL sources. It provides MCP over stdio and streamable HTTP, a CLI, and a Studio architecture with an agent sidecar. Optional embeddings can be local ONNX or OpenAI-compatible.

This is a different product center from Lattice: formal graph semantics and certified/operational reasoning versus approachable YAML modeling and code generation.

## 4. Certificates: valuable but bounded

The README presents Lean 4 checkers for derivation certificates, Horn rules, finite models and SHACL. The key idea is to separate an untrusted inference producer from a small independent checker whose soundness is proved.

The project's own trusted-computing-base document is unusually explicit about limits:

- The checker sees files, not the store or execution; soundness is conditional on the engine writing truthful inputs and derivation steps.
- It certifies each recorded derivation, not reasoner completeness.
- The SHIQ model path covers positive satisfiability answers; unsatisfiability/inconsistency do not receive the same certificate guarantee.
- The Rust SHACL implementation is measured against a verified evaluator, not itself verified.
- The broader store, MCP, CLI, daemon and most of the engine remain unverified. Some proofs are bounded or about reimplementations/models, and the document distinguishes proof, enforcement and property tests.

Therefore Lattice should learn the **honest evidence boundary**, not market “verified ontology” as a feature to copy. The README itself says forged conclusions are rejected and unsupported unsatisfiability guarantees are labeled as opinions.

Sources: https://raw.githubusercontent.com/fabio-rovai/open-ontologies/main/docs/trusted-computing-base.md ; https://raw.githubusercontent.com/fabio-rovai/open-ontologies/main/README.md .

## 5. Lifecycle and evaluation ideas

Useful concepts include change planning, blast radius/risk, locked IRIs, drift, rollback, crosswalk confidence downgrade and clash probing, syntactic locality modules, conservative-extension checks, and entailment preservation of retrieval slices. These are relevant after Lattice has stable IRIs, package imports and real change-management users—not before.

Its retrieval critique is conceptually important: triple coverage is a proxy and can lose the claim that matters; entailment preservation is the property to test. Lattice can adopt the simpler version now: test competency-question evidence and answers, not graph size or retrieval count.

## 6. Comparison with Lattice

| Dimension | Open Ontologies | Lattice today |
|---|---|---|
| Authoring | Native RDF/OWL | Simple YAML classes/attributes/relations/enums/inheritance |
| Semantics | RDFS/OWL-RL/SHIQ, SHACL, SPARQL | Closed-world schema/data checks; OWL/SHACL export, no embedded reasoning |
| Architecture | Rust engine, CLI, MCP, HTTP/daemon, Studio | Rust core/CLI plus thin Python/Node bindings, no service |
| Data | Oxigraph and SQLite | Append-only per-class JSONL |
| AI | MCP and Studio agent, optional embeddings | Optional heuristic/Ollama/OpenAI-compatible drafting with exact quotes and review |
| Assurance | Lean certificates with explicit TCB | Golden/interoperability tests and export refusal on unsupported constructs |
| Scope | Very broad reasoning, alignment, lifecycle and operations | Intentionally small developer modeling toolkit |

## 7. Recommendation

Do not turn Lattice into a competitor by adding a native OWL reasoner, SPARQL engine, Lean certificates or a broad operations runtime. Preserve the usability and distribution differentiation. Add an integration boundary/documented workflow so users can hand Lattice OWL/SHACL exports to Open Ontologies, Protégé or another standards tool when they need reasoning.

Adopt its claim discipline: distinguish measured, inferred, validated, certified and unknown; explicitly document what each export does and does not preserve. Consider semantic diff/conservative-change analysis only as a later integration, after packages and mappings. Its existence makes Lattice's simplicity more important, not less.
