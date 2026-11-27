# 07 · Governance and evolution

> **Status:** draft v0.2 (2026-11-28) · decisions: [ADR-009](14-decision-records.md), [ADR-011](14-decision-records.md), [ADR-015](14-decision-records.md), [ADR-018](14-decision-records.md), [ADR-019](14-decision-records.md) · blueprint only

A knowledge network is maintained by people over years. Governance decides who may change what, how each change is reviewed, and how consumers survive change. Lattice has two review paths, one for the schema and one for the facts, because they change at different speeds ([ADR-009](14-decision-records.md)).

- **Schema (T-box) changes** go through change proposals. Every one is reviewed by a person. Each is mirrored as a pull request in git, so existing code review tools apply.
- **Fact (A-box) changes** go through a review queue in the ledger. Most facts are accepted automatically under a calibrated policy. The rest are reviewed.

## 7.1 Change proposals

A **ChangeProposal** holds typed operations against module files, the A-box, or both.

```yaml
id: CP-0042
title: "Add al:Amendment and al:amends"
origin: {kind: induction, run: run:induct/01JE…, support: 27, sources: [jira, files, slack]}
base_release: NR-2026-02-15
ops:
  - add_class: {iri: al:Amendment, parent: lx:Document, label: "Amendment"}
  - add_object_property: {iri: al:amends, domain: al:Amendment, range: al:Contract}
  - add_shape_property: {shape: al:AmendmentShape, path: al:amends, minCount: 1, maxCount: 1}
  - backfill: {query: "mentions typed lx:Document with label~'amendment'", reextract: true}
impact:
  semver: minor
  affected_modules: [acme-legal]
  data_migrations: 0
  cq_results: {pass: 41, fail: 0, new: 2}
reviewers: {required: ["role:legal-ontology-owner"], policy: "one of required"}
```

Approvals are bound to the parent release, the digest of the plan, and the reviewed git commit. A change proposal that is approved against one parent cannot be published on another. Deployment re-applies the current policy and revalidates any changed input or parent reference.

Sensitive evidence stays in the ledger. Pull requests refer to it by redacted identifiers and synthetic fixtures.

## 7.2 Semantic diff

`lattice diff A B` compares canonicalized graphs at the level of axioms, not lines. It reports:

- classes added, removed, or renamed (a rename carries `lx:replacedBy`);
- hierarchy moves;
- domain and range changes, and cardinality changes;
- shape and mapping changes;
- changes to import pins and to unit transforms.

Each change is classed **breaking**, **additive**, or **cosmetic**, with its semantic-version impact. The diff also reports the **data impact**: how many current assertions would fail the new shapes. It reports expected changes in inferred types and in query results, measured over the fixtures.

A tightened shape, a changed domain or range, a changed unit transform, or a new disjointness axiom can break consumers even when no term is removed. The classification therefore depends on meaning, behaviour, and shape, not on the number of lines changed.

## 7.3 Versioning

- **Module interfaces** use SemVer. Adding a compatible term bumps the minor version. Annotation-only changes bump the patch version. Changes to meaning, value type, or required validity bump the major version.
- **Network releases** use monotone publication IDs. A version IRI denotes exact content. Two releases with the same version number but different digests are a publication error.
- **Deprecations** state the reason, the replacement, and a supported sunset window.

## 7.4 Migrations

A breaking change ships with a **declarative migration**, using operations such as `rename_term`, `split_class`, `merge_terms`, `move_property`, and `retype`. Migrations write new A-box decisions under a migration run. They are therefore reversible, and nothing is rewritten in place.

Moving a dataset to a new schema follows four steps:

1. shadow-replay the affected data into the new schema;
2. rebuild the indexes and run the fixtures and a sample of real queries;
3. switch the release pointer atomically;
4. keep dual-read compatibility, through aliases, for the length of the migration window.

Rollback writes a new, signed pointer event. It then rebuilds the projections under the current access and retention rules. The migration plan is deterministic for each pair of old and new profiles. Its outputs and rejects are recorded per source, so that no admission is duplicated when two views share one ledger.

Consumers pin versions in `network.lock.json` and can preview an upgrade with `lattice upgrade --dry-run`.

## 7.5 A-box review lanes

Every candidate fact goes to one of three lanes, decided by a deterministic policy.

| Lane | Conditions |
|---|---|
| **Auto-accept** | Limited to A-box facts. Calibrated confidence is at or above the class threshold, and the held-out precision bound (below) for the cell is met. Every shape passes. No accepted statement contradicts it with confidence of at least 0.8. The source is not capped. No `injectionSuspect` flag is set. |
| **Review** | Everything else in the A-box. All induced schema. All contradictions. |
| **Reject** | Fails the grounding check. Violates a shape at violation severity that cannot be repaired. Comes from a source that has been explicitly blocked. |

Two statistical gates sit on top of the auto-accept conditions. Both are policy inputs and are set per cell (an operation, a source, and a class).

- **The class threshold.** A calibrated confidence threshold. An illustrative default is 0.92.
- **The precision bound.** The lower bound, at 95% confidence, of the precision measured on a held-out, representative sample of the narrow slice (a predicate and source). An illustrative pilot target is a bound of at least 0.99. A cell whose sample is too small to support the bound is not auto-accepted. Review is mandatory for that cell.

Auto-accept stays honest through **audit sampling**. A risk-stratified sample of auto-accepted facts goes to review. The illustrative rate is 5% at the start, and policy can lower it once a cell has been stable. A **pause rule** applies. If a cell's rolling bound fails, a high-severity error turns up in the sample, or the monitoring itself becomes unreliable, auto-accept is paused for that cell.

Some decisions always need a human. These are contractual terms, personal data, closed-world completeness scopes, destructive changes, schema changes, cross-tenant links, and changes to authority ranks. An extractor never reviews its own output.

## 7.6 Conflicts and authority

1. **Disjoint valid intervals** are both kept, as history. A new value in a slot closes the old one ([04](04-ontology-meta-model.md), section 4.5).
2. **Overlapping intervals** are resolved by the authority rank of the predicate ([04](04-ontology-meta-model.md), section 4.6). The higher-ranked source wins.
3. **Equal authority** forms a conflict group, which goes to review with each source's quotes. Unresolved high-risk overlaps return the alternatives, or an abstention.
4. **Polarity conflicts** always go to review.
5. **Query time.** An unresolved conflict reaches the agent as a conflict, with both evidence sets. It is never collapsed silently. S5 also resolves conflicts at retrieval time, but it does not keep the alternatives visible [S5].

Four cases are kept distinct: contradiction, retraction, expiry, and deletion at the source. Each has its own decision type.

## 7.7 Drift monitors

| Drift | Signal | Response |
|---|---|---|
| Schema pressure | Unmapped rate per source and class over a rolling window | Induction proposal (section 6.14) |
| Source schema drift | Connector catalogue diff: a column added or renamed, a field changed | Mapping proposal and connector alert |
| Distribution drift | Population stability index (PSI) of class and property frequencies against a 30-day baseline | Investigate. PSI above 0.2 raises an alert. It may indicate an extractor regression. |
| Definitional drift | Cosine shift of a class's mention-context centroid between quarters | Proposal to split the class or refine its definition or hint |
| Extractor drift | The same sample of chunks re-extracted after a model upgrade, compared by assertion-level F1 with the previous run | The upgrade is blocked if F1 falls below 0.95 against accepted output |
| Alignment drift | An imported module's new version breaks an SSSOM row (a term removed or deprecated) | Alignment proposal |

Each alert needs both an absolute and a relative deviation from a versioned baseline, and enough samples to be meaningful. A missing required upstream column pauses its mapping until it is repaired. Two causes are kept apart: a change in the upstream shape, and a change in the extraction model. The pinned artifacts and a shadow canary separate them. A connector is judged stale from the lag since its last observed change and from its poll success, not from a quiet feed alone.

Drift monitors never delete or rename anything automatically.

## 7.8 Deprecation and erasure

**Deprecation** keeps the IRI, sets `owl:deprecated true`, names a replacement (`lx:replacedBy`), and sets a sunset version. Extraction stops emitting the term straight away, and queries that use it return warnings. Removal waits for the next major version and its migration.

**Erasure** is a different operation. It is legal removal of personal data, governed by [11](11-security-privacy-and-compliance.md) (section 11.5). Deprecation never deletes data, and erasure never deprecates a term.

## 7.9 Roles

- **Source administrator:** manages connectors and sync.
- **Ontology steward:** owns terms and mappings within a domain.
- **Module owner:** owns a module's releases and imports.
- **Reviewer:** approves proposals and reviews fact queues.
- **Policy owner:** owns security, retention, and PII policy.
- **Consumer:** reads releases.
- **Auditor:** reads provenance and policy decisions.

One person can hold several roles. Two-person rules always require two different people.
