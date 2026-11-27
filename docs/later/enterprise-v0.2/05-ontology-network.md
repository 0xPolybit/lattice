# 05 · Ontology network

> **Status:** draft v0.2 (2026-11-28) · decisions: [ADR-006](14-decision-records.md), [ADR-017](14-decision-records.md), [ADR-018](14-decision-records.md) · blueprint only

An **ontology network** is what Lattice maintains. It is a set of ontology modules, each owned by a team or an organization. The modules are connected by pinned imports and by explicit alignments. A graph of facts instantiates them. Consumers query the network. People change the modules.

## 5.1 Terms

| Term | Meaning |
|---|---|
| **Module** | A named ontology (classes, properties, shapes, labels, and mappings) with a stable IRI, an owner, and a namespace. |
| **Module release** | An immutable snapshot of a module: a version IRI, a content digest, and its pinned imports. |
| **Import** | A dependency on another module release. Imports point toward more general layers and are pinned exactly. |
| **Alignment** | A reviewed set of mappings between two modules, held in its own file and owned by the person who approved it. |
| **Network release** | An immutable record that names every module release, alignment, shape set, and CQ suite the network uses. It is the network's lockfile, `network.lock.json`. |
| **Assertion** | An instance-level fact, as defined in [04](04-ontology-meta-model.md). |

## 5.2 Layers

Five layers are used. The layer decides who owns a module and how often it changes.

| Layer | Owner | Examples | Change cadence | Approval |
|---|---|---|---|---|
| **L0 Upper / core** | Lattice project | `lx-core`: about 25 classes, including Agent, Person, Organization, Document, Message, Event, Artifact, Concept, Place, TimeInterval, Decision, Task. `lx-prov`: a PROV-O profile. | Yearly | Lattice maintainers |
| **L1 Public domain** | Community or vendors | A subset of FIBO, a subset of schema.org, SKOS vocabularies. Imported as published. | Upstream | Pinned import |
| **L2 Enterprise** | Central data or ontology team | `acme-core`: Customer, Product, Contract, Employee | Monthly | Ontology board |
| **L3 Team** | Teams | `acme-legal`, `acme-sales`, `acme-eng` | Weekly | Team owners, plus an L2 reviewer when a change touches an L2 term |
| **L4 Source mappings** | Connector owners | `map-jira-legal`, `map-slack-sales` | Continuous | Team owners |

BFO is optional, because requiring it raises the barrier for developers. An `lx-core-bfo` alignment covers organizations that want BFO, and S6 recommends BFO and CCO without requiring them [S6].

L4 mappings are T-box artifacts. Every change to one is a reviewed change, even though the facts they produce are A-box facts under the auto-accept policy ([07](07-governance-and-evolution.md)).

## 5.3 Imports

- An import is pinned to a version IRI and to a content digest. It is recorded in `network.lock.json`.
- Imports point to the same layer or a lower one. L4 may map anything.
- Imports form an acyclic graph. The validator rejects cycles, with the path of the cycle.
- The validator resolves the entire import closure before it validates anything.
- An `owl:imports` URL found inside a file is never fetched during validation. Imports resolve only from the trusted registry or from vendored bundles.
- Schema import grants definitions and their semantics within the chosen profile. It grants no access to any facts or evidence.
- Two versions of the same module IRI in one closure are rejected.

## 5.4 Alignments

Alignments carry the cross-module meaning. They are held as SSSOM files, in TSV with a YAML header, under `alignments/`. Each row has a subject, a predicate, an object, a justification, a confidence, and an author. Each row is reviewed by the owners of both modules.

The mapping kinds are:

- **Vocabulary matches**, as SKOS statements about concepts: `exactMatch`, `closeMatch`, `broadMatch`, `narrowMatch`, `relatedMatch`.
- **Logical directional bridges**, such as a scoped subclass bridge.
- **Typed transforms**, such as minutes converted to hours, with unit checks. Each transform needs fixtures for datatype, cardinality, and totality.
- **Proposed identity links** between individuals. These are never applied without evidence.

An accepted equivalence is applied as a query-time rewrite rule. It is never copied into the data. Team modules therefore stay independent. A bridge can be removed in a later release without touching its endpoint modules. In v1, only approved one-hop bridges are executed. Contradictory paths and non-terminating inference are rejected.

`owl:equivalentClass` is rare. It is asserted only for reviewed exact matches. A model never proposes it as a default, and a steward must justify it. The worked example in [12](12-worked-example.md), Example A, shows a steward rejecting an initially suggested equivalence, because not every counterparty is a supplier.

## 5.5 Network release manifest

The manifest below is the subset used in Example A of [12](12-worked-example.md). It is written as `network.lock.json`.

```json
{
  "network_release": "NR-2026-04-01",
  "parent_release": "NR-2026-02-15",
  "modules": [
    {"iri": "https://ontology.example.com/upper/core", "version": "1.2.0", "digest": "sha256:4c1e…"},
    {"iri": "https://ontology.example.com/domain/procurement", "version": "2.1.0", "digest": "sha256:7b02…",
     "imports": ["upper/core@1.2.0"]},
    {"iri": "https://ontology.example.com/enterprise/finance", "version": "4.0.0", "digest": "sha256:c39a…",
     "imports": ["upper/core@1.2.0"]},
    {"iri": "https://ontology.example.com/enterprise/identity", "version": "3.3.0", "digest": "sha256:9d41…",
     "imports": ["upper/core@1.2.0"]},
    {"iri": "https://ontology.example.com/team/eu-procurement", "version": "1.7.0", "digest": "sha256:e5d8…",
     "imports": ["domain/procurement@2.1.0", "enterprise/finance@4.0.0"]}
  ],
  "alignments": [
    {"iri": "https://ontology.example.com/alignment/procurement-finance", "version": "0.6.0", "digest": "sha256:0bf3…",
     "connects": ["domain/procurement@2.1.0", "enterprise/finance@4.0.0"]},
    {"iri": "https://ontology.example.com/alignment/party-organization", "version": "0.9.0", "digest": "sha256:a2f0…",
     "connects": ["enterprise/identity@3.3.0", "enterprise/finance@4.0.0"]}
  ],
  "shapes": ["shapes/eu-contracts@1.1.0"],
  "competency_suites": ["cq/procurement@3.0.0"],
  "approvals": [
    {"role": "domain-steward", "actor": "steward:procurement"},
    {"role": "module-owner", "actor": "owner:eu-procurement"}
  ]
}
```

| Module | Version | Imports | Aligned with |
|---|---|---|---|
| upper/core | 1.2.0 | none | none |
| domain/procurement | 2.1.0 | upper/core 1.2.0 | enterprise/finance (alignment 0.6.0) |
| enterprise/finance | 4.0.0 | upper/core 1.2.0 | domain/procurement (0.6.0); enterprise/identity (0.9.0) |
| enterprise/identity | 3.3.0 | upper/core 1.2.0 | enterprise/finance (alignment 0.9.0) |
| team/eu-procurement | 1.7.0 | domain/procurement 2.1.0; enterprise/finance 4.0.0 | none |

Publishing a network release requires three things. Every module and alignment release must have passed its own gates. The lockfile must close over every import. And the approvals must meet the policy in [07](07-governance-and-evolution.md).

## 5.6 Distribution and federation

**T-box packages** are published as signed `.lxpkg` artifacts to an OCI registry. Enterprises can reuse existing registries, including air-gapped mirrors. A consumer verifies signatures and digests locally before it imports. Cross-organization sharing of schema means importing another organization's published version, together with an alignment that the importer owns.

**A-box sharing** is narrower. Only approved facts are shared, and only through signed bundles that are:

- allowlisted, to named recipients;
- expiring, with an expiry recorded in the bundle;
- revocable, through a revocation manifest that the recipient checks;
- scoped, with a statement of which completeness scope the bundle covers;
- fresh, with a freshness timestamp.

A recipient's authorized region holds the replica. Source-region references are kept. Evidence can be fetched only through a separate authorization check, if the source allows it. When a grant expires, or the upstream policy changes, the affected views are revoked. Gaps in upstream coverage are reported as incomplete coverage.

**Live federation is deferred.** It waits until cross-region delegation, remote consistency, and partial-answer behaviour can be tested ([13](13-roadmap-risks-and-open-questions.md)). Raw historical queries are never routed to arbitrary remote stores. Transitive joins across tenants are off by default ([ADR-017](14-decision-records.md)).

## 5.7 Topology

```text
upper/core 1.2.0 ──┬── domain/procurement 2.1.0 ──┐
                   ├── enterprise/finance 4.0.0 ──┼── team/eu-procurement 1.7.0 (imports both)
                   └── enterprise/identity 3.3.0  │
alignment/procurement-finance 0.6.0 ──────────────┘   (domain/procurement ↔ enterprise/finance)
alignment/party-organization 0.9.0                    (enterprise/identity ↔ enterprise/finance)
```

## 5.8 Repository layout

Each module lives in its own directory. The network lockfile sits at the root.

```text
ontologies/
  lx-core/            module.toml  ontology.ttl  shapes.ttl  mappings.ndjson  tests/*.cq.yaml
  procurement/        module.toml  ontology.ttl  shapes.ttl  mappings.ndjson  tests/*.cq.yaml
  finance/            module.toml  ontology.ttl  shapes.ttl  mappings.ndjson  tests/*.cq.yaml
alignments/
  procurement-finance.sssom.tsv
fixtures/             synthetic evidence and expected bindings
network.lock.json     the network's lockfile
```

`mappings.ndjson` holds the L4 source mappings, one JSON object per line. Each object names a source field, its target predicate, its transform, and its authority rank. Fixtures carry synthetic evidence only, and their expected bindings are checked in CI.

## 5.9 Network health

Health is computed for each network release by `lattice network health`. Each metric has a starting threshold. Thresholds are tuned for each deployment after its first month of data, and they gate publication only when policy says so. A large graph or a high count of mappings is not a health metric in itself.

| Metric | Definition | Starting alert |
|---|---|---|
| Orphan class rate | Classes with no instances in 90 days, as a share of classes | Above 30% in one module |
| Unmapped-term pressure | Extraction outputs that use an `lx:Unmapped` predicate or class, as a share of outputs, per source | Above 10% over 7 days |
| Alignment coverage | Classes in L3 with at least one accepted mapping to L2, as a share of L3 classes | Below 60% |
| Import staleness | Modules pinned two or more minor versions behind their import | Any, for L2 |
| Shape conformance | Focus nodes that pass all shapes, as a share of focus nodes | Below 98% |
| Contradiction load | Statements with `contradict > 0` that have been open for more than 14 days | More than 50 per module |
| Redundancy | Pairs of classes from different modules with label-embedding cosine above 0.9 and no mapping | Any, which raises an alignment proposal |
| Review latency | Median and 95th-percentile time from proposal to decision | 95th percentile above five days |
| Evidence decay | Accepted statements whose only evidence source was deleted at its origin | Report only |
| Authorized cross-module join success | Share of cross-module joins that succeed for a principal who is allowed to see both sides | Reported per release and owner |
| Consumer version lag | Consumers pinned behind the current release, by number of releases | Per consumer, against policy |

Two release gates are always on: zero broken imports, and zero orphaned or contradictory exact mappings.

## 5.10 Failure modes

- **Import drift.** A team copies a term instead of importing it, and the copy diverges. The validator detects one IRI defined differently in two places within a network.
- **Mapping rot.** An alignment outlives the terms it connects. Mappings reference module digests, so a changed term flags every mapping that depends on it.
- **Namespace squatting.** A team publishes under another owner's namespace. Namespace ownership is a policy record, and publication checks it.
- **Politicized terms.** Two stewards disagree about the meaning of a class. The fix is to split the term: one class in each module where its meaning belongs, aligned with `skos:closeMatch` or `skos:relatedMatch` as the evidence supports. Forcing one IRI to carry both meanings produces a brittle compromise.
- **Mapping regressions.** A new release of a module makes an alignment row invalid. The alignment drift monitor raises a proposal, and the release is blocked until the row is fixed or withdrawn.
