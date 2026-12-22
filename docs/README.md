# Lattice documentation

Lattice lets you write your business data's meaning as a plain YAML file, checks your records against it, and exports the design to other tools. Start with the [shop quickstart](36-shop-quickstart.md). It shows a changed answer caught by the same report CI runs. For the one-page overview, read the [summary](00-summary.md).

## Guides

These describe current behaviour. Check them first.

1. [Shop quickstart](36-shop-quickstart.md): catch a changed answer.
2. [Schema language](04-schema-language.md): classes, attributes, relations, and enums.
3. [Data and storage](05-data-and-storage.md): JSONL logs, import, query, and limits.
4. [Commands and library API](07-commands-and-api.md)
5. [Shop tutorial](16-shop-tutorial.md)
6. [Examples](12-examples.md)
7. [Ontology impact reports](35-ontology-impact.md): checks for pull requests.
8. [AI drafting](08-ai-drafting.md)
9. [Sources and plugins](09-sources-and-plugins.md)
10. [MCP server (read-only)](20-mcp-server.md)
11. [Packages and team sharing](21-packages.md)
12. [Export format reference](export-formats.md)
13. [Install and distribution](10-install-and-distribution.md)
14. [Security and privacy](11-security-and-privacy.md)
15. [Explorer: look at your data in a browser](41-explorer.md)

## Background

1. [Users and goals](01-users-and-goals.md)
2. [Landscape](02-landscape.md)
3. [Architecture](03-architecture.md)
4. [Packages and networks](06-packages-and-networks.md)
5. [Decisions](14-decisions.md): ADR-001 to ADR-023.
6. [Roadmap and decisions](13-roadmap-and-decisions.md)
7. [References and verification](15-references.md)
8. [Brand guide](branding.md)

## Plans and history

These describe proposals, phase records, and research. Some are not implemented. Check the guides and code before relying on them.

- [Ontology research and product direction](17-ontology-research-and-product-direction.md)
- [Development plan](18-development-plan.md)
- [Phase 02 implementation notes](19-phase02-implementation.md)
- [External reasoner workflow (optional, documented only)](22-external-reasoner.md)
- [Phase 03 verification record](23-phase03-verification.md)
- [Phase 04 conditional extensions plan](24-conditional-extensions-plan.md)
- [Phase 04 SQLite verification](25-phase04-sqlite-verification.md)
- [Phase 04 source-plugin verification](26-phase04-plugins-verification.md)
- [Phase 04 SPARQL verification](27-phase04-sparql-verification.md)
- [Release readiness](28-release-readiness.md)
- [Ontology ecosystem and proposed roadmap](29-ontology-ecosystem-roadmap.md)
- [Interoperability contracts](30-interoperability-contracts.md)
- [Shop developer walkthrough](31-shop-developer-walkthrough.md)
- [Local drafting comparison](32-local-drafting-comparison.md)
- [Feature priorities](33-feature-priorities.md)
- [File-based projects and agent interfaces](34-file-based-projects-and-agents.md)
- [Foundry roadmap](37-foundry-roadmap.md)
- [Positioning plan](38-positioning-plan.md)
- [v0.1.1 plan](39-v0.1.1-plan.md)
- [Explorer, website, and docs plan](40-explorer-website-docs-plan.md)
- [Phase 1 records benchmark](phase1-benchmark.md)
- [Phase 1 AI usability report](phase1-ai-usability.md)
- [Phase 1 human-session protocol](phase1-user-sessions.md)
- [Phase 1 drafting proxy evaluation](phase2-evaluation.md)
- [Phase 1 synthetic drafting fixtures](../evaluation/phase1/README.md)
- [Phase 1 AI proxy walkthroughs](phase1-ai-proxy-evaluation.md)
- [Enterprise-first draft (archived)](later/README.md)

## Project status

> **Status:** blueprint v1.2 · Phase 01 in progress · Phase 03 implementation and verification complete (remote CI passed on PR #4, commit `f680466`, [run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557)) · the read-only MCP server and offline package commands/fixtures are implemented; the external-reasoner workflow is documented only · Phase 04 Candidate A is implemented by owner direction (2026-12-17, ADR-021) only as an off-by-default optional derived SQLite query accelerator while the recorded 0.446 s benchmark target remains met; JSONL remains authoritative · Phase 04 Candidate B is implemented by owner direction (2026-12-17, ADR-022) as an opt-in unsandboxed source-plugin boundary (`lattice ingest --plugin`, protocol v1, confirmation, no PATH scan/saved consent/MCP/bindings) with one separate offline local-wiki reference package · Phase 04 Candidate C is implemented by owner direction (2026-12-17, ADR-023) as an off-by-default optional local read-only SPARQL query over the OWL export projection only (`lattice sparql --query` in feature-on builds; no reasoner/network/federation/update/records, no MCP/bindings/config/default dependency/artifact/feature-on CI) · its planning and owner record is [24](24-conditional-extensions-plan.md) · the earlier product (Phases 0 to 2 as built) is summarized in [13](13-roadmap-and-decisions.md) · forward work is in [18](18-development-plan.md) · the enterprise-first draft is archived in [later/](later/README.md)

## Conventions

- **Source tags** `[S1]` to `[S10]` refer to the research sources in [15](15-references.md).
- **Verified** means the claim was checked in the source. **Reported** means the source makes the claim about itself, and it was not reproduced. **Unverified** means the claim is not relied on.
- **Decisions** in [14](14-decisions.md) are marked as *owner decisions*, *blueprint defaults*, or *implementation decisions*. Blueprint defaults remain open to change through the usual review. The owner's decisions are summarized in [13](13-roadmap-and-decisions.md).
- **Names are decided.** The packages are `lattice-ontology`, the command is `lattice`, and the Python import is `lattice_ontology`. Availability was checked on 2026-11-28 ([15](15-references.md)).
- **Examples are fictional.** Domains and companies are placeholders.

## Folder map

- `docs/`: this blueprint.
- `docs/later/`: archived enterprise drafts, not part of the current plan.
- `plugins/local-wiki/`: the separate reference source-plugin package (own README, licence, fixtures, and offline tests; not in the core crate or lockfile).
- `web/`: the Vite informational landing page, maintained separately from the ontology core.
