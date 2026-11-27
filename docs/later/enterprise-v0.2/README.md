# Lattice · design blueprint

> **Status:** draft v0.2 (2026-11-28) · merged from three independent drafts · blueprint only · no code yet

Lattice is an ontology framework for developers and enterprises. It builds and maintains a network of ontology modules, and the facts that instantiate them, from chats, documents, and integrations. The core is written in Rust. Python (PyPI) and Node (npm) packages wrap the same core. The `web/` folder is reserved for the landing website.

Start with the executive summary.

## Reading order

1. [00 · Executive summary](00-executive-summary.md)
2. [01 · Vision, users, and scope](01-vision-users-and-scope.md)
3. [02 · Landscape and related work](02-landscape-and-related-work.md)
4. [03 · Architecture](03-architecture.md)
5. [04 · Ontology meta-model](04-ontology-meta-model.md)
6. [05 · Ontology network](05-ontology-network.md)
7. [06 · Ingestion and extraction](06-ingestion-and-extraction.md)
8. [07 · Governance and evolution](07-governance-and-evolution.md)
9. [08 · Validation and evaluation](08-validation-and-evaluation.md)
10. [09 · Storage, query, and retrieval](09-storage-query-and-retrieval.md)
11. [10 · Packaging, APIs, and SDKs](10-packaging-apis-and-sdks.md)
12. [11 · Security, privacy, and compliance](11-security-privacy-and-compliance.md)
13. [12 · Worked examples](12-worked-example.md)
14. [13 · Roadmap, risks, and open questions](13-roadmap-risks-and-open-questions.md)
15. [14 · Decision records (ADR-001 to ADR-019)](14-decision-records.md)
16. [15 · References and verification log](15-references.md)

## Vocabulary

- **T-box**: the schema. Classes, properties, shapes, mappings, and authority ranks. It is canonical in git, with semantic versions, and changes only through human-approved proposals.
- **A-box**: the facts. Assertions, evidence references, decisions, and releases. It is canonical in an append-only ledger.
- **Statement, assertion, evidence, decision, belief**: the parts of the fact model, defined in [04](04-ontology-meta-model.md), section 4.1.

## Conventions

- **Source tags** `[S1]` to `[S10]` refer to the sources in [15](15-references.md). S1 to S3 are repositories. S4 to S10 are arXiv papers.
- **Verified** means the claim was checked in the source text. **Reported** means the source makes the claim about itself, and it was not reproduced. **Unverified** means the claim rests only on a summary, and it is not relied on for any decision.
- **Principles** are numbered in [03](03-architecture.md). **Decisions** are ADR-001 to ADR-019 in [14](14-decision-records.md). **Open questions** are numbered in [13](13-roadmap-risks-and-open-questions.md), section 13.7.
- **Examples are fictional.** Company names and domains are placeholders. Domains use `example.com`.

## Folder map

- `docs/`: this blueprint.
- `web/`: reserved for the landing website. It holds only a placeholder README for now.

## Status

Everything here is a proposal until the project owner decides the questions in [13](13-roadmap-risks-and-open-questions.md), section 13.7. Phase 0 spikes test the riskiest assumptions before any implementation begins.
