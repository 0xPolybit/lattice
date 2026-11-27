# 06 · Ingestion and extraction

> **Status:** draft v0.2 (2026-11-28) · decisions: [ADR-004](14-decision-records.md), [ADR-005](14-decision-records.md), [ADR-013](14-decision-records.md), [ADR-014](14-decision-records.md), [ADR-019](14-decision-records.md) · blueprint only

Ingestion turns authorized source material into candidates, each with evidence. Extraction is the part that uses a language model. Everything around it is deterministic. The rule behind the pipeline is that **a model output is a candidate, never a publication** ([ADR-004](14-decision-records.md)).

## 6.1 Pipeline

```text
Connector ─► RawItem (bytes, metadata, ACL) ─► Parser ─► Document (blocks with locators)
  ─► Chunker ─► Chunk ─► [Router: structured mapping | model extraction]
  ─► Candidate assertions and mentions ─► Entity resolution ─► Validation (SHACL, policy)
  ─► Governance lane (auto-accept | review | reject) ─► Ledger ─► Projection updates ─► Drift monitors
```

Every stage writes a **run record**: the input hashes, the configuration hash, the code version, and the model identifier. Any assertion can therefore be traced to the exact pipeline that produced it.

## 6.2 Connectors and delivery

A native connector implements one trait:

```rust
trait Connector {
    fn discover(&self) -> Result<Vec<SourceRef>>;
    fn read(&self, cursor: Cursor) -> Result<RawItemStream>;
    fn acl(&self, item: &RawItem) -> AccessLabels;
    fn checkpoint(&self) -> Result<Cursor>;
}
```

Connectors deliver three kinds of record: `UpsertRevision`, `DeleteRevision`, and `AclRevision`. Each carries the source instance, a partition, the upstream ID and generation, a revision key, its visibility, the operation, and a reference to the stored blob. The delivery rules are these:

- **Delivery is at least once.** A page is acknowledged only after its records and its cursor are durably stored. Duplicates are removed by source instance and upstream revision.
- **Divergent bytes under the same revision key** are quarantined and reported. They are never silently overwritten.
- **Expired workers are fenced.** Work is queued through an outbox, so a stale worker cannot write after its lease has expired.
- **Webhooks** are acknowledged only after durable receipt. If event order is ambiguous, the item is refetched.
- **Snapshots reconcile deletions and ACL changes.** The system must distinguish *deleted*, *inaccessible*, and *unknown*. An item that disappears from a listing is not thereby deleted.
- **A lost change-data-capture cursor** pauses the feed and triggers a resnapshot at a recorded high-water mark.
- **An upstream deletion** marks the affected evidence as withdrawn and re-evaluates the assertions that depended on it. It never deletes an assertion ([ADR-003](14-decision-records.md)).

Out-of-process connectors use **Connector Protocol v1**, which is JSON Lines over stdio, with the message types `item`, `checkpoint`, `acl`, and `log`. Teams, SharePoint, Drive, and Salesforce are expected to start as out-of-process connectors.

## 6.3 Source families

| Family | Ingestion specifics |
|---|---|
| ChatGPT and Claude exports | Versioned archive adapters keep conversations, roles, sibling branches, revisions, and timestamps. An explicit policy decides how archived branches and attachments are handled. Model-authored text is never independent corroboration ([ADR-014](14-decision-records.md)). |
| Slack and Teams | Export ingestion, and approved read-only sync where allowed. Channel, thread, and message IDs are kept, along with edits, deletions, and ACLs. A partial export never implies that a scope is muted or private. Replies carry a bounded thread context and cite exact message revisions. |
| Markdown, HTML, and wiki pages | The heading tree, document revision, anchors, and link labels are kept. Live HTML and scripts are stripped. Confluence and Notion adapters keep page or block versions, restrictions, and inherited access. |
| PDF, DOCX, PPTX, and scans | Structural blocks and tables are parsed. Pages with little text go to OCR. Page or slide numbers, bounding boxes, column order, OCR confidence, and every transformation are preserved. DOCX content is addressed by paragraph and run IDs. Macros are disabled, and active content is rejected. |
| Spreadsheets | The workbook and sheet revision, cell ranges, header context, and typed values are kept. Formula text is kept with a cached-result status. Formulas are never recalculated, and macros and remote data are never refreshed. Locale-specific dates and decimals are tagged. |
| Git and issue trackers | Authorized commits and diffs are read. Symbols are keyed by repository, revision, path, and span, using tree-sitter where a grammar exists. Ref and rename history is stored separately from identity. Jira and GitHub Issues use stable issue IDs, changelog sequence numbers, comments, and scoped ACLs. |
| SQL and NoSQL | Keys, schemas, explicit field mappings, column and field allowlists, and row revisions are captured. PostgreSQL change capture is preferred, after snapshot validation. Polled adapters keep high-water marks and reconcile periodically. Null, absent, and deleted values are treated as different things. |
| REST, GraphQL, webhooks, and file drives | Registered routes, filters, and page tokens are used. Credentials are scoped to the service. ETags or change feeds are used where available. Webhook signatures, replay windows, and event IDs are verified. Endpoint changes are operator configuration. |
| MCP sources | Ingestion reads approved, read-only resources or tool schemas, with fixed destinations and bounded outputs. Capability registration and schema changes go through operator review. The extraction model never receives the connector's tool permissions. |

The native connector set is: filesystem and S3, Markdown and HTML, ChatGPT and Claude exports, Slack exports and API, Git (`gix`, Apache-2.0, checked 2026-11-28), GitHub Issues, Jira, Confluence, Notion, PostgreSQL, MySQL, and SQLite (`sqlx`), declarative REST and GraphQL specifications, HMAC-signed webhooks, and MCP servers (through `rmcp`, Apache-2.0 at crate level).

## 6.4 Parsing

Parsers run in sandboxed workers, with limits on memory, CPU, file access, and network. Each parser sits behind a trait, so it can be replaced.

| Input | Default | Notes |
|---|---|---|
| PDF | `pdfium-render` (MIT or Apache-2.0, crate 0.9.6, checked 2026-11-28) for text and layout | Requires the PDFium native library. Its own license and distribution build must be checked before release. |
| Scanned pages | OCR sidecar: Tesseract (Apache-2.0, checked) or a vision-language model, over the connector protocol | Used only for pages with little or no text. |
| DOCX and PPTX | ZIP container with an XML parser (`quick-xml`) | Macros and embedded active content are rejected. |
| Spreadsheets | `calamine` (MIT, checked) | Sheets, cells, and ranges are kept. |
| Markdown | `pulldown-cmark` (MIT, checked) | |
| HTML | `html5ever` or `scraper` | Licenses to confirm before adoption. |
| Code | `tree-sitter` (MIT, checked), one grammar per language | |
| Git history | `gix` (Apache-2.0, checked) | |
| Apache Tika | Optional sidecar only (Apache-2.0, checked) | Java: it needs a JVM, so it is never part of the default build. |

A PDF parser switch is gated by a benchmark. The switch happens only if a Rust-native layout parser reaches parity with PDFium on a table-heavy benchmark ([13](13-roadmap-risks-and-open-questions.md)).

Chunks keep their structure: page, slide, sheet, cell, heading path, message or thread, code symbol, and exact character or byte offsets. Tables remain cells and rows. They are not flattened into prose.

## 6.5 Chunking

Chunking follows structure first, and size second.

- **Documents** are chunked by heading or section.
- **Chat** is chunked by thread: a message, its replies, and the ten preceding messages as context.
- **Tickets** are chunked by issue, with its comments.
- **Code** is chunked by function or class.
- The default size cap is about 1,200 tokens, with overlap at semantic boundaries and repeated header or clause context where needed. Chunking is tuned against per-source coverage.

Duplicate chunks are removed by source locator. Every chunk keeps its locators back to characters, pages, or rows.

## 6.6 Schema slice and compilation

For each chunk, the source's L4 mapping ([05](05-ontology-network.md)) names the candidate classes. An embedding match against the chunk adds the top-k further classes. The result is a **schema slice**. It is compiled into JSON Schema, so that a constrained decoder can produce only well-formed output:

- classes become `oneOf` entity types;
- properties become typed fields;
- `sh:in` becomes `enum`.

Shapes that cannot be compiled are flagged. The slice is refused in that case, rather than silently weakened.

## 6.7 The extraction contract

1. **Prompt.** A versioned, hashed template. It holds the class definitions with their `lx:extractionHint`s, three to five few-shot examples (the practice S5 uses [S5]), and the chunk, enclosed in a data envelope with a random boundary token for each call. The chunk is declared to be data. The prompt includes a `no_claim` path, so that the model can decline.
2. **Output.** Constrained JSON with mentions (with character offsets), assertions over those mentions, polarity, times resolved against `observed_at`, and a self-reported confidence. The confidence is a feature, not a probability (section 6.10).
3. **Decoding.** Provider-native JSON Schema modes, or grammar-constrained decoding on local servers. Provider constraints are not trusted. Lattice re-validates every output in its own code.
4. **Repair.** One repair attempt is allowed, against the same schema. Its output is validated like any other output. A chunk that still fails is marked `extract_failed`.
5. **Grounding.** Each quote must match the source at the cited offsets. A fuzzy match of at least 0.9 is accepted. An assertion without a grounded quote is dropped. This removes most fabricated entities cheaply.
6. **Unmapped content.** Triples whose predicates fall outside the schema go to the induction queue (section 6.14). They never enter the A-box.

Unsupported or unanchored content may appear in the run diagnostics. It is never released.

## 6.8 Relations and modality

Relations are extracted with their modality. The extractor records whether a statement is negated, whether it is reported speech, whether it is a plan, and what interval it applies to. "We plan to move to 12 hours" becomes a **proposal** for a 12-hour target. It is not an existing obligation. Relations in structured sources (foreign keys, Jira links, commit-to-file links) are produced deterministically through the L4 mappings, with no model involved. S1 confirms its inferred links against the data in the same way [S1].

## 6.9 Entity resolution

Resolution decides whether two mentions refer to the same entity. A false merge usually does more harm than a false split, so the cost of each error is set for each entity type.

1. **Blocking** limits the comparisons. It uses normalized names, SKOS alternative labels, external identifiers, MinHash over tokens, and approximate nearest neighbours over mention contexts. It is restricted to the same tenant, namespace, and type.
2. **Exact keys first.** Issuer-qualified identifiers (a Jira key, a legal-entity number) link mentions directly.
3. **Scoring.** A deterministic feature model gives each candidate a score in [0, 1]. At or above 0.95 the mention links to the candidate. Below 0.6 it becomes a new entity. In between, a model arbitrates among the top-k candidates, choosing `choose_existing`, `propose_new`, or `none`, with a rationale (the pattern S5 uses [S5]). The rationale is not treated as proof.
4. **Similarity never becomes equality.** Embedding similarity alone never produces a merge. Thresholds are starting points, calibrated per entity type on reviewed outcomes.
5. **Merges are reversible.** A merge is an `owl:sameAs` assertion with evidence. A split closes it. Unresolved mentions keep temporary identifiers, which never become canonical IRIs.
6. **Cross-team inference** happens only through approved keys or approved bridges ([05](05-ontology-network.md)).

Resolution is measured with B³ and pairwise F1 ([08](08-validation-and-evaluation.md)).

## 6.10 Calibration, cost, and caching

- **Calibration.** Confidence is calibrated per cell: per model, per class, and per source type. The method is isotonic regression, fitted on reviewed outcomes. A cell with fewer than 200 labels is **uncalibrated**, and auto-accept is off for it.
- **Cost.** Chunks are deduplicated by content hash. A small model handles first passes and a larger model handles the hard cases. Each source has a token budget. `lattice ingest --estimate` gives the cost before a run starts. Billing can be reported per accepted, unique claim as well as per token, so that cost tracks outcomes.
- **Cache.** The cache key is BLAKE3 over the provider, model identifier and revision, decoding parameters, template hash, schema-slice hash, and chunk hash. It also includes the tenant and the access-control compartment, so a cached response never crosses either boundary. The cache is content-addressed and can be exported as a bundle for air-gapped replay.

## 6.11 Determinism and replay

`lattice replay --run R` serves model calls from the cache only. On a miss it fails and lists the missing keys. It never calls a model.

Determinism comes from the cache, not from a temperature of zero. Hosted models can return different outputs for the same request, even with a fixed seed and a temperature of zero. Two isolated replays from the same recorded artifacts must produce the same release digest and the same validation findings. A new model call is a new observation, and a model upgrade is a new run whose assertion-level diff against the old run goes through review ([07](07-governance-and-evolution.md)).

## 6.12 Untrusted content

Documents, chats, tickets, webhook payloads, and tool results are all untrusted.

1. The extractor has no tools, no secrets, and no network access. Its only output channel is schema-constrained JSON.
2. Content sits inside a data envelope with a per-call boundary token. Instructions found inside content are treated as text.
3. A classifier flags instruction-like content. Flagged chunks are still extracted, but their assertions carry `lx:injectionSuspect` and go to review. The classifier reduces risk; it is not a complete defense.
4. A single unverified external source, such as a web page or an inbound email, is capped at confidence 0.7. It can never be auto-accepted on its own.
5. Agents receive evidence as quoted, labelled data, never spliced into instructions. MCP write tools require explicit scopes.
6. Parsers are sandboxed against active content, outbound network access, and resource exhaustion. URL fetchers enforce an allowlist, DNS and IP checks, redirect limits, and download caps, to reduce server-side request forgery.

Phase 1 adversarial tests cover forged claims and attempted side effects. The requirement is zero unauthorized side effects.

## 6.13 Continuous sync and disagreement

Each sync creates new candidates and tombstones for deletions. It does not rewrite history. A new revision of a page is new evidence, and the earlier revision remains as historical evidence with its own validity.

Values that sources disagree on are never resolved silently. Conflicting values stay side by side with their provenance and are queued for review. S3's disagreement review is the operational precedent [S3].

## 6.14 Schema induction (experimental, always reviewed)

Each week, unmapped predicates and types are clustered by embedding. A cluster that appears at least 20 times across at least three independent source lineages opens a **change proposal**. The proposal holds a candidate term, a suggested parent with a justification, an SSSOM mapping if a close term already exists, and ten sample evidence spans. Before a proposal is opened, it is tested on frozen data, to check that it does not break existing competency questions.

Nothing is added automatically. S3's self-healing audits, which surface missing ontology terms and mappings as suggestions, are the nearest precedent in the sources. Its AGENTS.md documents a `heal-findings` endpoint [S3]. No paper in the set measures induction quality, so induction remains experimental until the LX-Induce benchmark exists ([08](08-validation-and-evaluation.md)).
