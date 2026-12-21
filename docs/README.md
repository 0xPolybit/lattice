# Lattice · blueprint (plug-and-play)

> **Status:** blueprint v1.2 · Phase 01 in progress · Phase 03 implementation and verification complete (remote CI passed on PR #4, commit `f680466`, [run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557)) · the read-only MCP server and offline package commands/fixtures are implemented; the external-reasoner workflow is documented only · Phase 04 Candidate A is implemented by owner direction (2026-12-17, ADR-021) only as an off-by-default optional derived SQLite query accelerator while the recorded 0.446 s benchmark target remains met; JSONL remains authoritative · Phase 04 Candidate B is implemented by owner direction (2026-12-17, ADR-022) as an opt-in unsandboxed source-plugin boundary (`lattice ingest --plugin`, protocol v1, confirmation, no PATH scan/saved consent/MCP/bindings) with one separate offline local-wiki reference package · Phase 04 Candidate C is implemented by owner direction (2026-12-17, ADR-023) as an off-by-default optional local read-only SPARQL query over the OWL export projection only (`lattice sparql --query` in feature-on builds; no reasoner/network/federation/update/records, no MCP/bindings/config/default dependency/artifact/feature-on CI) · its planning and owner record is [24](24-conditional-extensions-plan.md) · the earlier product (Phases 0 to 2 as built) is summarized in [13](13-roadmap-and-decisions.md) · forward work is in [18](18-development-plan.md) · the enterprise-first draft is archived in [later/](later/README.md)

Lattice is a small tool for designing ontologies. You describe your domain in a simple YAML file, Lattice checks it, and exports it to the formats other tools use. Phase 1 JSONL record writes, data validation, CSV/JSON import, query, and forget are implemented. The one-million-operation benchmark is recorded. The owner accepted four AI usability judgments in place of the planned new-user sessions; these are not human test results. See the [AI usability report](phase1-ai-usability.md). The packages are not published yet; Lattice builds from source and needs no server or account. The read-only MCP server (`lattice mcp`) is implemented ([20](20-mcp-server.md)), and offline package imports, locking, and verification are implemented ([21](21-packages.md)). The optional external-reasoner workflow is documented only in [22](22-external-reasoner.md); Lattice does not embed or invoke a reasoner. Phase 03 implementation and verification are complete: local checks passed and remote CI passed on commit `f680466` in [run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557); see the [verification record](23-phase03-verification.md).

Start with the summary.

For implementation progress, the Phase 03 verification record, and remaining external checks, see the [roadmap](13-roadmap-and-decisions.md), [development plan](18-development-plan.md), and [verification record](23-phase03-verification.md).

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
15. [14 · Decisions (ADR-001 to ADR-023)](14-decisions.md)
16. [15 · References and verification](15-references.md)
17. [16 · Shop tutorial](16-shop-tutorial.md)
18. [Phase 1 records benchmark](phase1-benchmark.md)
19. [Phase 1 AI usability report](phase1-ai-usability.md)
20. [Phase 1 human-session protocol](phase1-user-sessions.md)
21. [Export format reference](export-formats.md)
22. [Brand guide](branding.md)
23. [17 · Ontology research and product direction](17-ontology-research-and-product-direction.md)
24. [18 · Development plan](18-development-plan.md)
25. [Phase 1 drafting proxy evaluation](phase2-evaluation.md)
26. [Phase 1 synthetic drafting fixtures](../evaluation/phase1/README.md)
27. [Phase 1 AI proxy walkthroughs](phase1-ai-proxy-evaluation.md)
28. [Phase 02 implementation notes](19-phase02-implementation.md)
29. [20 · MCP server (read-only)](20-mcp-server.md)
30. [21 · Packages and team sharing](21-packages.md)
31. [22 · External reasoner workflow (optional)](22-external-reasoner.md)
32. [23 · Phase 03 verification record](23-phase03-verification.md)
33. [24 · Phase 04 conditional extensions plan (Candidates A, B, and C owner-directed opt-in records)](24-conditional-extensions-plan.md)
34. [25 · Phase 04 SQLite opt-in verification record](25-phase04-sqlite-verification.md)
35. [26 · Phase 04 source-plugin opt-in verification record](26-phase04-plugins-verification.md)
36. [27 · Phase 04 SPARQL opt-in verification record](27-phase04-sparql-verification.md)
37. [28 · Phase 05 release readiness](28-release-readiness.md)
38. [29 · Ontology ecosystem and proposed roadmap](29-ontology-ecosystem-roadmap.md)
39. [30 · Interoperability contracts](30-interoperability-contracts.md)
40. [31 · Shop developer walkthrough](31-shop-developer-walkthrough.md)
41. [32 · Local drafting comparison](32-local-drafting-comparison.md)
42. [33 · Feature priorities for developer and team adoption](33-feature-priorities.md)
43. [34 · File-based projects and agent interfaces](34-file-based-projects-and-agents.md)
44. [35 · Ontology impact reports](35-ontology-impact.md)
45. [36 · Catch a changed answer in the shop](36-shop-quickstart.md)
46. [37 · Foundry roadmap](37-foundry-roadmap.md)
47. [38 · Positioning plan](38-positioning-plan.md)
48. [39 · v0.1.1 plan](39-v0.1.1-plan.md)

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
