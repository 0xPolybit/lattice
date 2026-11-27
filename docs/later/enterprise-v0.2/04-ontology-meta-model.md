# 04 · Ontology meta-model

> **Status:** draft v0.2 (2026-11-28) · decisions: [ADR-001](14-decision-records.md), [ADR-002](14-decision-records.md), [ADR-003](14-decision-records.md), [ADR-005](14-decision-records.md), [ADR-014](14-decision-records.md), [ADR-018](14-decision-records.md) · blueprint only

The meta-model answers four questions. What is a claim? What supports it? When is it true, and when did we know it? How does it change? It has two halves. The **T-box** holds the schema: classes, properties, constraints, and mappings. The **A-box** holds the facts: individuals and their assertions. Each assertion points to **evidence**, and each change to an assertion is recorded as a **decision**.

## 4.1 Vocabulary

| Term | Meaning |
|---|---|
| **Statement** | A claim: (subject, predicate, object, graph). It has no status and no source of its own. Identified by a BLAKE3 hash of its canonical form. |
| **Assertion** | One source-supported record of a statement. It carries evidence references, polarity, a valid interval, a source-observed time, a calibrated confidence, the run that produced it, and access labels. Written once. Its status changes only through decisions. |
| **Evidence** | A locator into an immutable source revision: a text span, a page and bounding box, a table row, a JSON pointer, or a git commit and line range. It carries an optional verbatim quote and a content hash. |
| **Decision** | An append-only event: accept, reject, supersede, retract, close, or erase. It records the actor, the reason, the policy version, and its ledger position. |
| **Belief** | A derived aggregate over the assertions of one statement. Recomputable and not canonical. Section 4.7 says what it does and does not mean. |
| **Slot** | A place where at most one value is current, defined by a single-valued property plus its qualifiers (for example currency or scope). |
| **Ledger position** | The commit ordinal the system assigns to each accepted change. It is the authoritative order of knowledge. |

## 4.2 Canonical forms

Each kind of content has one canonical home ([ADR-001](14-decision-records.md)).

- **T-box** (module files, shapes, mappings, authority ranks, lockfiles) is canonical Turtle, SHACL, TOML, and SSSOM under version control in git. It carries semantic versions.
- **A-box** (assertions, evidence references, decisions, releases) is canonical in an append-only, hash-chained ledger.
- **Raw bytes** are canonical in a content-addressed store, held as evidence under retention policy.
- **Projections** (the Oxigraph SPARQL dataset, the Tantivy index, the vector index) are derived. They can be rebuilt from the three canonical homes at any time.

## 4.3 Core types

The types below live in `lattice-model`, which does no I/O ([10](10-packaging-apis-and-sdks.md)). They are a sketch. Field names may change during Phase 0.

```rust
pub struct Iri(Arc<str>);                       // validated absolute IRI, interned
pub enum Term { Iri(Iri), Blank(BlankId), Literal(Literal) }
pub struct Literal { lexical: Arc<str>, datatype: Iri, lang: Option<LangTag> }

pub struct Statement { s: Term, p: Iri, o: Term, g: GraphId }  // the claim
pub struct StatementKey([u8; 32]);                             // BLAKE3 of canonical (s, p, o, g)

pub struct Assertion {
    id: AssertionId,                      // ULID: sortable, minted once, never reused
    key: StatementKey,
    statement: Statement,
    polarity: Polarity,                   // Affirm | Negate
    valid: Interval<ValidTime>,           // when it holds in the world, half-open [from, to)
    observed_at: Option<Timestamp>,       // source time: the anchor for relative expressions
    ledger_position: Option<CommitOrdinal>, // set on acceptance; authoritative order
    confidence: Confidence,               // kind + value; kinds are never compared (4.7)
    evidence: SmallVec<[EvidenceId; 2]>,
    run: RunId,                           // which extraction or import run produced it
    labels: AccessLabels,                 // inherited source ACL and sensitivity tags
}

pub struct Evidence {
    id: EvidenceId,
    source: SourceRef,                    // connector, external id, version or etag
    locator: Locator,                     // TextSpan | Page { n, bbox } | Row { table, pk } | JsonPointer | Commit { sha, path, lines }
    quote: Option<String>,                // verbatim surface form (ADR-005)
    content_hash: Blake3,
}

pub struct Belief {                       // derived, cached, recomputable (not canonical)
    key: StatementKey,
    p_true: f32,
    support: u32,
    contradict: u32,
    as_of: AsOf,
}
```

Status is not a field of `Assertion`. Status is the result of applying the assertion's decisions in ledger order. This keeps the assertion record write-once.

## 4.4 Time

- **Valid time** is the interval during which the statement holds in the world. Intervals are half-open: `from` is included and `to` is excluded. A null `to` means the interval is open.
- **Unknown is explicit.** A date with unknown bounds is stored as unknown. It is never stored as an unbounded range. Dates keep their precision (a date without a time stays a date), and a date that depends on jurisdiction keeps its timezone.
- **Recorded time** has two parts. The ledger position is authoritative for order. A wall-clock time is kept for display. A query asking "what did we know at time T" uses ledger position. Timestamps supplied by a client never define the order of knowledge.
- **Corrections** close the old knowledge and insert corrected assertions in one transaction. They do not rewrite the earlier commit.

## 4.5 Slots and supersession

Supersession is derived from the schema, not from a fixed list of categories.

- A property whose shape has `sh:maxCount 1` defines **slots**, keyed by subject, predicate, and qualifiers.
- When an accepted assertion enters a slot, the accepted value it replaces is closed at the start of the new value's valid interval. A `superseded` decision is recorded against it.
- Two accepted values in one slot with overlapping valid intervals and equal authority form a **conflict group**. Conflict groups go to review. Until they are resolved, queries return the alternatives, or they abstain.
- Multi-valued properties have no slots. Corroboration accumulates on them.

Optional lifecycle hints sit on the schema: `lx:lifecycle` takes one of `Accumulate`, `SlotSupersede`, `EventBounded`, `StateMachine`, or `Decay`, and `lx:halfLife` sets a ranking half-life. A half-life affects ranking only, never deletion. S4's ablation found that generic lifecycle primitives (slots, event-time validity, decay, retraction) carry most of the correctness gain [S4]. This design therefore adopts those primitives and does not adopt S4's ten-plus-one personal-memory taxonomy.

## 4.6 Authority

Authority decides which source wins when values conflict in a slot. It is declared per predicate, in the mappings that the T-box owns, and it is reviewed like any other schema change.

Example ranking for `al:renewalDate`: signed contract PDF, then contract database, then Jira, then Confluence, then Slack. Authority is scoped per predicate. Contracts govern legal terms, and the service catalogue governs ownership. A model's confidence never overrides an authority rank.

## 4.7 Belief

A **Belief** summarizes the assertions for one statement. It is a derived value, and it has limits.

- The current method is a reliability-weighted noisy-OR, p = 1 − Π(1 − rₛ·cᵢ). Here rₛ is the reliability of source type s, fitted from reviewed outcomes for that class, and cᵢ is the confidence of assertion i. Negations count toward `contradict`. Correlated evidence (five Slack messages repeating one rumour) is deduplicated by thread before the product is taken.
- Until its outputs are validated against reviewed outcomes, a Belief is labelled **heuristic**. Its method is replaced if reviews show that it is over-confident.
- A Belief never settles a slot conflict. Authority and conflict rules do that.
- A Belief is computed only from evidence the caller is allowed to see ([11](11-security-privacy-and-compliance.md), section 11.3). Hidden support must not change a visible confidence.

**Confidence kinds** are `extractor_self_report`, `calibrated`, `human`, and `rule`. Values of different kinds are never compared directly. A model's self-reported 0.9 is not a calibrated 0.9. A deterministic rule's 1.0 is not a calibrated probability either.

## 4.8 Identity

- **Terms** live at `https://{org}/ont/{module}/`. Each release has a version IRI at `…/{module}/{semver}`. A term keeps its IRI across compatible changes. A semantic replacement gets a new IRI.
- **Instances** get `https://{org}/id/{class}/{ulid}`. The ID is minted once and never reused.
- **Source identifiers** (a Jira key, an email address, a legal-entity number) are bound to instances through an issuer-qualified registry. An identifier is never trusted on its own: it has to be qualified by the system that issued it ([06](06-ingestion-and-extraction.md), section 6.5).
- **Unresolved mentions** get temporary identifiers. Those never become canonical IRIs until they are resolved.
- **Merges** are `owl:sameAs` assertions with evidence. A union-find structure picks the representative. A split closes the merge assertion, so the merge is reversible.
- The A-box contains no blank nodes. T-box blank nodes are canonicalized with RDFC-1.0.

## 4.9 Standards mapping

| Concern | Standard |
|---|---|
| Classes and properties | OWL 2 |
| Closed-world constraints | SHACL Core |
| Open-world entailment | OWL 2 RL, bounded (see [08](08-validation-and-evaluation.md)) |
| Terminology and mappings | SKOS |
| Runs, activities, agents | PROV-O |
| Application exchange | JSON-LD 1.1 |
| Bulk exchange | N-Quads, one named graph per assertion by default |

Qualified claims use statement resources (RDF reification). RDF 1.2 triple terms may replace reification once they are a final standard. Their status is to be verified before that choice is made. Every export must round-trip at the RDF graph-isomorphism level, and CI tests this on the shipped modules.

## 4.10 Versioning

T-box modules use SemVer. A major version covers removals and tightenings that invalidate existing data. A minor version covers additions. A patch version covers labels and documentation. The A-box has no versions. A snapshot of the A-box is addressed by the network release's lockfile together with a ledger position ([03](03-architecture.md)).

## 4.11 Example

This is the meta-model applied to the Globex contract used in [12](12-worked-example.md), Example B. The T-box excerpt is in `ontologies/acme-legal/contract.ttl`:

```turtle
@prefix al:  <https://acme.example/ont/legal/> .
@prefix lx:  <https://w3id.org/lattice/core#> .
@prefix sh:  <http://www.w3.org/ns/shacl#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .

al:Contract a owl:Class ; rdfs:subClassOf lx:Document ; rdfs:label "Contract"@en .
al:renewalDate a owl:DatatypeProperty ; rdfs:domain al:Contract ; rdfs:range xsd:date ;
  lx:extractionHint "The date the contract renews or must be renegotiated, not the signature date." .
al:hasCounterparty a owl:ObjectProperty ; rdfs:domain al:Contract ; rdfs:range lx:Organization .

al:ContractShape a sh:NodeShape ; sh:targetClass al:Contract ;
  sh:property [ sh:path al:renewalDate ; sh:datatype xsd:date ; sh:maxCount 1 ] ;   # => slot supersession
  sh:property [ sh:path al:hasCounterparty ; sh:class lx:Organization ; sh:minCount 1 ] .
```

The assertion the API returns for the amended renewal date is shown in JSON. Its status is derived from decisions, so the record itself does not hold it:

```json
{
  "id": "01JDZ6K3V9Q8T2N4R7W1XAB5CD",
  "statement": {"s": "https://acme.example/id/contract/01JDZ5...", "p": "https://acme.example/ont/legal/renewalDate",
                "o": {"value": "2029-02-28", "datatype": "xsd:date"}, "g": "acme:legal"},
  "polarity": "affirm",
  "valid": {"from": "2026-03-01", "to": null},
  "observed_at": "2026-02-27",
  "ledger_position": 4117,
  "confidence": {"kind": "extractor_self_report", "value": 0.94},
  "evidence": [{"source": "file:contracts/globex-msa.pdf@sha256:9f1c…", "locator": {"page": 3, "bbox": [72, 410, 540, 436]},
                "quote": "This Agreement shall renew on February 28, 2029 unless…"}],
  "decisions": [{"type": "superseded", "by": "01JE0…", "ledger_position": 4390}],
  "status": "superseded",
  "run": "run:extract/01JDZ5…",
  "labels": {"acl": ["grp:legal"], "sensitivity": "confidential"}
}
```

Here `status` is computed from `decisions`, which the API returns alongside the record.

### 4.12 Attribution

A statement made in a conversation is attributed to its speaker. The assertion records that the speaker said it, through `prov:wasAttributedTo`. That does not, by itself, make the statement true. Truth is a separate question, answered by corroboration from another source, or by a steward's decision where the stakes are high. Assistant-generated statements are labelled `assistant_generated`. They can suggest candidates, but they never become facts on their own ([ADR-014](14-decision-records.md)). Chat sources and assistant output depend on this distinction ([06](06-ingestion-and-extraction.md), section 6.3).
