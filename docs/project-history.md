# Project history

Plans, research, and verification records. Some describe proposals that were never built. Check the guides and the code before relying on them.

- [Examples](12-examples.md)
- [Landscape](02-landscape.md)
- [Brand guide](branding.md)
- [Ontology research and product direction](17-ontology-research-and-product-direction.md)
- [Phase 02 implementation notes](19-phase02-implementation.md)
- [Phase 03 verification record](23-phase03-verification.md)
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

## Project status

> **Status:** blueprint v1.2 · Phase 01 in progress · Phase 03 implementation and verification complete (remote CI passed on PR #4, commit `f680466`, [run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557)) · the read-only MCP server and offline package commands/fixtures are implemented; the external-reasoner workflow is documented only · Phase 04 Candidate A is implemented by owner direction (2026-12-17, ADR-021) only as an off-by-default optional derived SQLite query accelerator while the recorded 0.446 s benchmark target remains met; JSONL remains authoritative · Phase 04 Candidate B is implemented by owner direction (2026-12-17, ADR-022) as an opt-in unsandboxed source-plugin boundary (`lattice ingest --plugin`, protocol v1, confirmation, no PATH scan/saved consent/MCP/bindings) with one separate offline local-wiki reference package · Phase 04 Candidate C is implemented by owner direction (2026-12-17, ADR-023) as an off-by-default optional local read-only SPARQL query over the OWL export projection only (`lattice sparql --query` in feature-on builds; no reasoner/network/federation/update/records, no MCP/bindings/config/default dependency/artifact/feature-on CI) · its planning and owner record is [24](24-conditional-extensions-plan.md) · the earlier product (Phases 0 to 2 as built) is summarized in [13](13-roadmap-and-decisions.md) · forward work is in [18](18-development-plan.md) · the enterprise-first draft is archived in [later/](later/README.md)

## Conventions

- **Source tags** `[S1]` to `[S10]` refer to the research sources in [15](15-references.md).
- **Verified** means the claim was checked in the source. **Reported** means the source makes the claim about itself, and it was not reproduced. **Unverified** means the claim is not relied on.
- **Decisions** in [14](14-decisions.md) are marked as *owner decisions*, *blueprint defaults*, or *implementation decisions*. Blueprint defaults remain open to change through the usual review. The owner's decisions are summarized in [13](13-roadmap-and-decisions.md).
- **Names are decided.** The packages are `lattice-ontology`, the command is `lattice`, and the Python import is `lattice_ontology`. Availability was checked on 2026-11-28 ([15](15-references.md)).
- **Examples are fictional.** Domains and companies are placeholders.

## Folder map

- `docs/`: these documents.
- `docs/later/`: archived enterprise drafts, not part of the current plan.
- `plugins/local-wiki/`: the separate reference source-plugin package (own README, licence, fixtures, and offline tests; not in the core crate or lockfile).
- `web/`: the website and the source of the explorer page.
