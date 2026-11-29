# Lattice · blueprint (plug-and-play)

> **Status:** draft v1.1 (2026-11-28) · owner decisions applied · blueprint only · Phase 0 in progress · replaces the enterprise-first draft, which is archived in [later/](later/README.md)

Lattice is a small tool for designing ontologies. You describe your domain in a simple YAML file, Lattice checks it, exports it to the formats other tools use, and stores and queries records that follow it. It installs from PyPI, npm, crates.io, or source. It needs no server and no account.

Start with the summary.

## Reading order

1. [00 · Summary](00-summary.md)
2. [01 · Users and goals](01-users-and-goals.md)
3. [02 · Landscape](02-landscape.md)
4. [03 · Architecture](03-architecture.md)
5. [04 · Schema language](04-schema-language.md)
6. [05 · Data and storage](05-data-and-storage.md)
7. [06 · Packages and networks](06-packages-and-networks.md)
8. [07 · Commands and library API](07-commands-and-api.md)
9. [08 · AI drafting](08-ai-drafting.md)
10. [09 · Sources and plugins](09-sources-and-plugins.md)
11. [10 · Install and distribution](10-install-and-distribution.md)
12. [11 · Security and privacy](11-security-and-privacy.md)
13. [12 · Examples](12-examples.md)
14. [13 · Roadmap and decisions](13-roadmap-and-decisions.md)
15. [14 · Decisions (ADR-001 to ADR-015)](14-decisions.md)
16. [15 · References and verification](15-references.md)
17. [16 · Shop tutorial](16-shop-tutorial.md)

## Conventions

- **Source tags** `[S1]` to `[S10]` refer to the research sources in [15](15-references.md).
- **Verified** means the claim was checked in the source. **Reported** means the source makes the claim about itself, and it was not reproduced. **Unverified** means the claim is not relied on.
- **Decisions** are numbered ADR-001 to ADR-015 in [14](14-decisions.md). Each is marked either *owner decision* (agreed with the project owner on 2026-11-28) or *blueprint default*. The owner's decisions are summarized in [13](13-roadmap-and-decisions.md).
- **Names are decided.** The packages are `lattice-ontology`, the command is `lattice`, and the Python import is `lattice_ontology`. Availability was checked on 2026-11-28 ([15](15-references.md)).
- **Examples are fictional.** Domains and companies are placeholders.

## Folder map

- `docs/`: this blueprint.
- `docs/later/`: archived enterprise drafts, not part of the current plan.
- `web/`: reserved for the landing page. It holds only a placeholder README for now.
