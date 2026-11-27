# 09 · Storage, query, and retrieval

> **Status:** draft v0.2 (2026-11-28) · decisions: [ADR-002](14-decision-records.md), [ADR-003](14-decision-records.md), [ADR-005](14-decision-records.md), [ADR-007](14-decision-records.md), [ADR-011](14-decision-records.md), [ADR-012](14-decision-records.md), [ADR-016](14-decision-records.md) · blueprint only

## 9.1 Layers and what is canonical

| Layer | Holds | Embedded | Server | Canonical or derived |
|---|---|---|---|---|
| Raw objects | Source bytes, content-addressed and encrypted | Local encrypted files | S3-compatible storage | Canonical, as evidence, under retention policy |
| Ledger | Assertions, decisions, evidence references, runs, releases; hash-chained | SQLite (WAL) | PostgreSQL | Canonical |
| T-box | Modules, shapes, mappings, authority ranks, lockfiles | Git working tree | Git, plus release artifacts in object storage | Canonical |
| Metadata and jobs | Workspaces, sources, policies, job state, audit checkpoints | SQLite | PostgreSQL | Configuration is canonical. Job state is rebuildable. |
| SPARQL projection | Accepted, visible triples and their entailments, per release | Oxigraph dataset | Oxigraph, or an external SPARQL 1.1 store | Derived |
| Full-text index | BM25 over quotes and labels | Tantivy | Tantivy or a search service | Derived |
| Vector index | Embeddings, tagged with model version and release | Exact search over bounded candidate sets | pgvector or an ANN index, only if measurement requires it | Derived |

Two rules follow from this table. Only the ledger and the T-box are truth. Every derived index records the release and the ledger position it was built from, so a stale index can be detected and rebuilt.

## 9.2 The store trait

Storage sits behind one trait. Every backend implements it, and the same conformance suite tests every backend.

```rust
pub trait Store: Send + Sync {
    fn append(&self, batch: DecisionBatch) -> Result<CommitOrdinal>;     // atomic, ordered
    fn scan(&self, pattern: Pattern, at: AsOf) -> Result<AssertionStream>;
    fn evidence(&self, ids: &[EvidenceId]) -> Result<Vec<Evidence>>;
    fn snapshot(&self, at: AsOf) -> Result<Snapshot>;                    // read view, not a copy
    fn erase_subject(&self, subject: DataSubjectId) -> Result<ErasureReceipt>; // crypto-shred (11.5)
}
```

The trait has no method that updates an assertion. Assertions change only through decisions, which are appended. A property test checks this by replaying the ledger and comparing snapshots byte for byte.

## 9.3 Backends

**SQLite (embedded default).** The ledger is an append-only set of tables in SQLite, opened in WAL mode with one writer and bounded readers. Terms are dictionary-encoded as integers. Valid and recorded intervals are stored as integer microseconds, with indexes on subject, predicate, and interval bounds. The current view is a filter on decisions, not a separate table. SQLite is chosen for three reasons. It is mature and durable. Its tooling is standard, so an operator can inspect a ledger with ordinary tools. And it shares one schema with PostgreSQL, so both backends pass one conformance suite. The `rusqlite` crate is MIT-licensed (checked 2026-11-28), and it bundles SQLite.

**PostgreSQL (server).** The same schema runs on PostgreSQL through `sqlx` (Apache-2.0). Tables are partitioned by tenant and by graph. Interval columns can use `tstzrange` with GiST indexes for time-travel queries. Row-level security is enabled as defense in depth ([11](11-security-privacy-and-compliance.md), section 11.2).

**redb (evaluated, not built into v1).** `redb` is a pure-Rust embedded key-value store (Apache-2.0, checked 2026-11-28). It has no C dependency. It would require the indexes and interval queries to be written by hand, and a second schema to keep in step with PostgreSQL. It remains a candidate behind the same trait. Phase 0 benchmarks it against SQLite on load, two-hop latency, and the conformance suite. It becomes the embedded default only if it wins by a margin fixed before the benchmark is run, and only if it passes every conformance test ([ADR-007](14-decision-records.md)).

**Projections.** Oxigraph (dual-licensed Apache-2.0 or MIT, checked 2026-11-28) is the SPARQL projection. It is rebuilt from a snapshot of the ledger and the T-box. It is not the source of truth. Neo4j and HelixDB are export targets, not truth ([ADR-007](14-decision-records.md)).

## 9.4 Commit ordering and blobs

- Commit ordinals are allocated under a per-tenant serialization point, and only for finalized changes. Parsing and mining run outside that point.
- Raw content is staged to the encrypted store before any ledger entry refers to it. The entry is then committed. Staged objects that no entry references are reaped after a grace period.
- Workers are idempotent on event IDs. Ledger writes use an outbox, so an event is recorded exactly once even when a worker crashes between steps.
- Phase 0 tests simulate an object-store outage, and a process death at every commit boundary.

## 9.5 Time travel

Every query carries an `AsOf` value: `{ valid: Option<Timestamp>, recorded: Option<CommitOrdinal or Timestamp> }`.

- "What do we believe the renewal date is, as of 1 November, for a 1 December question?" is `{ recorded: 2026-11-01, valid: 2026-12-01 }`.
- Snapshots are read views over the ledger, not copies.
- `lattice graph diff --recorded 2026-11-01..2026-11-28` returns an assertion-level change log. It works like the comparison of two loads that S3's product offers [S3].
- Compaction keeps all decisions. It can move old closed history to a colder tier, but never drops a decision that a historical query might need.

## 9.6 Query surfaces

1. **LQ (Lattice Query).** A typed JSON and builder API for patterns, bounded-hop paths, filters, and aggregations. It takes an `AsOf` and a view (`current`, `all`, or `conflicts`). Every binding exposes LQ natively.
2. **SPARQL 1.1** (`SELECT`, `ASK`, `CONSTRUCT`) over the caller's visible projection. The following are disabled: remote `SERVICE`, `UPDATE`, and unregistered functions. Limits apply to parse size, path evaluation, rows, result bytes, and runtime. Configurable defaults are set below S6's own cap of 1,000 rows and 10 seconds [S6].
3. **Search.** Full text (Tantivy), vector search, and hybrid search that fuses the two rankings with reciprocal rank fusion.
4. **Typed calls.** `get_term`, `get_entity`, `get_evidence`, `list_changes`, and a bounded `neighbors`.

Cypher and GQL are deferred. They would be added only if design partners require them.

## 9.7 Inference inside the query

Entailments are materialized per authorization scope, not once over the whole store. The rule is that an inferred fact is visible only if every premise that produced it is visible to the caller. Otherwise a restricted premise could be inferred back out through a visible conclusion. A cursor or cached result is bound to its view, its query, and its authorization epoch ([11](11-security-privacy-and-compliance.md), section 11.3).

## 9.8 `context()`: routing and the ContextPack

`context()` answers an agent's question with facts and evidence. It proceeds in four steps.

1. **Classify** the question: lookup, set or count, negation, temporal, history or "why", verbatim quote, or open.
2. **Link** the entities in the question to nodes in the release, using labels, alternative labels, and an approximate match.
3. **Route** the question. Sets, counts, and negation go to LQ, with completeness checked against the declared scope. Temporal and history questions go to a bitemporal query along the supersession chain. Verbatim questions go to full-text and vector search over the quotes, because S7 showed that surface form is what graph memory loses [S7]. Open questions go to bounded expansion from seeds, ranked with PageRank-style weights and decay (S8 uses PageRank-based expansion [S8]).
4. **Assemble** a `ContextPack`: the facts with status, validity, and confidence; conflicts shown as conflicts, never collapsed; quotes with citations; explicit "not found in scope X" notes; and everything within the token budget.

Starting defaults, to be tuned by the evaluation: 25 seeds, two hops, and 100 edges, within a token and latency budget. Complete-set and count answers come from deterministic rows, not from summaries. A model may write the final prose, but only over rows and citations that were supplied to it, and the evaluation measures any claim it adds that the rows do not support.

The `ContextPack` is the integration point for agent frameworks. The MCP tools that expose it are listed in [10](10-packaging-apis-and-sdks.md).

## 9.9 Vectors: exact first

Vector search is exact first. Exact cosine similarity over a bounded, authorized candidate set is simple and avoids approximation error. An approximate index is added only if a measured exact-search p95 misses its target at representative scale ([ADR-016](14-decision-records.md)). Candidates are usearch (Apache-2.0, checked 2026-11-28), `hnsw_rs` (MIT or Apache-2.0), and pgvector (PostgreSQL License, checked 2026-11-28) on servers. Each choice is benchmarked before it is pinned. Embeddings are tagged with their model version. Vectors from different versions are never compared, and any index that mixes versions is treated as stale.

## 9.10 Performance hypotheses

The following are targets to test, not claims. They will be revised by measurement, not by preference ([03](03-architecture.md), principle 13).

- On a corpus of 1 million claims, including 100,000 historical ones: a warm, indexed two-hop query has p95 below 250 ms with 8 concurrent readers. A scoped view of 10,000 claims is built in under five seconds.
- Bulk load into the ledger, single writer: at least 200,000 assertions per second. This target was set for a redb-style backend, so it is re-based for SQLite during Phase 0.
- If the first two targets are missed, the first remedy is a colder tier for superseded history. Changing the indexes comes second.

Every measurement records the hardware, the corpus shape, the concurrency, the model and its version, and the index freshness.

## 9.11 Retention and decay

- Old raw objects and indexes can move to cheaper storage under retention policy.
- Centrality, access frequency, and age never delete an assertion ([ADR-011](14-decision-records.md)). S7's forgetting score removed 9.8% of nodes with a measured cost in judged correctness (1.6 points). That is a result to measure, not a policy to copy [S7]. Lattice uses such a score only as a signal for moving data between hot and cold tiers.
- Half-lives (`lx:halfLife`) change ranking only, and every ranking change can be explained and reversed.

## 9.12 Alternatives considered

- **Neo4j or HelixDB as the source of truth.** Rejected: an external server, and no native bitemporal provenance. Both remain export targets. HelixDB's core is Apache-2.0 and written in Rust, so it is a candidate for a future backend. It must pass the same conformance suite before it could be used ([15](15-references.md)).
- **Oxigraph as the source of truth.** Rejected: it has no range-indexed time annotations for evidence-carrying assertions. It is kept as a projection.
- **A property graph as the main model.** Rejected: it gives no standard interchange and no structured provenance ([ADR-002](14-decision-records.md)).
- **Vector-only retrieval.** Rejected: it fails supersession, negation, and complete-set questions in S6's evaluation [S6] ([ADR-005](14-decision-records.md)).
