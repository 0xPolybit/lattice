# 33 · Feature priorities for developer and team adoption

**Proposal · December 2026.** The features below are candidates, not shipped commands or release commitments. This list builds on the [ecosystem roadmap](29-ontology-ecosystem-roadmap.md) and its experiments. Priorities reflect expected usefulness and implementation dependencies. We have no market-share or retention data yet.

**Make Lattice the easiest way to test whether a change to a shared definition changes the answers people get.** Start with developers who own data pipelines, APIs or AI tools and already review changes in Git. Give the person who understands the business a way to review the same change without reading YAML.

## The demo to build first

A shop asks “Which orders are still waiting for payment?” Its test data has a pending order and a paid order. A contributor changes the import mapping and accidentally labels the paid order as pending. The YAML still parses, both statuses are allowed, and every record is valid.

The pull request should show the question, the unexpected order, the input field and mapping responsible, and the change that would restore the expected answer. A reviewer should be able to reproduce it locally. If the business intentionally changed its definition, the reviewer should see the updated expectation alongside the rule change.

This demonstrates why a team would keep Lattice installed after generating its first schema. The same workflow can protect a clinic's appointment list or the context an agent uses to answer a support ticket.

## What the three readings change

| Reading | Useful idea | Decision for Lattice |
| --- | --- | --- |
| [Dawiso · AI ontology tools for enterprise](https://www.dawiso.com/blog-post/ai-ontology-tools-enterprise) | Editing a vocabulary, storing a graph, executing actions and agreeing on business definitions are distinct jobs. Agents need to know whose definition applies. | Make ownership, scope, review status and evidence travel with a definition. Integrate with the systems that store data and execute actions. |
| [Stardog · What is an ontology?](https://www.stardog.com/what-is-an-ontology/) | A model connects concepts, individual things, relationships and rules. Its value depends on the questions it can answer. | Teach with records and counterexamples. Test rules against actual answers. Clearly distinguish facts in the data, validation failures and conclusions from an external reasoner. |
| [Atlan · Best ontology tools for enterprises](https://atlan.com/know/ai-agent/ontology/best-ontology-tools-for-enterprises/) | Evaluate a tool by changing a rule, tracing concepts to data, following relationships, checking access and moving the model to another tool. | Turn those five tests into public, reproducible examples with expected failures as well as successes. |

All three publishers sell products in this space. Their articles suggest useful tests, but do not establish buyer demand or a ranking. Use external projects and observed repeat use to decide what graduates from prototype to supported feature.

## Starting point

- The [shop questions](../examples/shop/competency-questions.json) and [clinic questions](../examples/clinic/competency-questions.json) already pair questions with queries and expected results. The [repository test runner](../scripts/test_local.py) runs them. A team should be able to do that in its own repository with the installed CLI.
- [Schema checks, diffs, imports and record queries](07-commands-and-api.md) already work. [Locked dependencies](06-packages-and-networks.md) make examples reproducible. The missing piece is a single review of what changed for downstream users.
- The [walkthrough](31-shop-developer-walkthrough.md) exposed stale binaries and confusing setup. Three AI proxies completed it using checkout builds. First-time human installation remains unmeasured.
- In the [drafting comparison](32-local-drafting-comparison.md), the heuristic recovered all 28 expected names but got none of the 15 attribute specifications entirely right. The small local model recovered seven names. Matching a quote proves it exists, not that it supports a rule.
- [MCP](20-mcp-server.md) already exposes six read-only tools. [SSSOM and shop JSON-LD](30-interoperability-contracts.md) have narrow prototypes. The website has a [schema visualization](../web/src/SchemaGraph.tsx). Extend these where evidence warrants it.

## Build first · Remove adoption barriers and prove recurring value

Keep the project usable from files and the CLI. Give agents the same checked operations through the existing read-only interface as use cases justify them. The [architecture recommendation and evaluation plan](34-file-based-projects-and-agents.md) explains what belongs in a project and how to measure the value of agent assistance.

Work on distribution in parallel with the question runner. Build the PR report from the runner's results, then put the same example in the browser.

| ID | Feature | First useful version and acceptance test |
| --- | --- | --- |
| A1 | One-command install and upgrade | Finish the [release rehearsal](28-release-readiness.md), verify each advertised artifact in a clean environment and publish only after owner clearance. Lead with one tested install per platform that needs no Rust compiler. Show binary path, version, feature flags and supported lock formats in diagnostics. An older binary must recommend upgrading before anyone rewrites a newer lock. |
| A2 | Executable questions | Add a proposed `lattice test` command for local fixtures. Reuse the existing question format, validate it and document ordering, missing fields, duplicate rows and empty results. Support exact result membership with selected field assertions. Run both example suites offline. An extra paid order in the pending list must fail with a readable difference and a nonzero exit. |
| A3 | Pull request impact report | Combine schema diff, lock changes, record validation and question results into one Markdown summary and versioned JSON result. Compare base and candidate on the same fixtures, then show edits to expectations separately. Provide a reusable GitHub Actions example. A valid but wrong answer fails CI. A description-only edit passes. Hide record values and source excerpts by default in shared reports. |
| A4 | Try it without installing | Extend the website with an editable shop exercise. Break a rule, inspect a failing question, fix it and download a working project. Run the supported subset of the Rust core locally in the browser, with networking and plugins disabled. Check examples against CLI results. Share preset links without embedding private input. |
| A5 | Start with your own file | Infer a proposed schema from a local CSV or JSON sample. Show ambiguous dates, leading-zero IDs, nulls and candidate keys. Ask users to confirm types and relationships before writing. A SKU of `0012` survives import, and a small sample never silently establishes uniqueness. |
| A6 | Editor help and quick fixes | Publish a versioned authoring schema for YAML editors. Add project-aware completion and go-to-definition for imported names when static completion falls short. A misspelled relation target should point to the exact line, offer the valid name and open its defining file. |

**First PR scope.** Implement A2 against the existing fixtures plus one deliberately wrong answer. Keep fixtures isolated from live project logs. Run the installed binary in a temporary consumer repository without the Lattice source tree. Keep the existing Python runner as a parity check until the new command covers both example suites, then remove duplicate assertion logic. No model, account or hosted service is needed.

## Build next · Make a definition trustworthy across teams

| ID | Feature | First useful version and acceptance test |
| --- | --- | --- |
| B1 | Scoped glossary and owners | Add optional business definitions, examples, exclusions, team owner, scope and lifecycle state keyed by stable term identifiers. Show Sales and Billing definitions of “customer” side by side. An unqualified lookup returns both interpretations and asks for scope. A synonym alone never merges them. |
| B2 | Reviewable source bindings | Save column-to-term mappings separately from vocabulary equivalence mappings. Start with CSV headers and exported database metadata. Record source, key, units and transformation reference without credentials. Renaming a mapped price column identifies the affected offer and question before ingestion. |
| B3 | Explain an answer | Trace a result through record IDs, relation edges, applicable rules, source bindings and locked ontology versions. Distinguish recorded evidence from unknown origin. For the demo, trace the extra order to the bad status mapping. Never invent provenance for old logs. |
| B4 | Searchable, shareable reference | Generate a static site from a resolved project with term search, synonyms, ownership, examples, inbound links, focused diagrams and stable URLs. Show changes since a selected version. An analyst can find the meaning of “buyer” and its owner without Git or a server. Exclude records and private evidence by default. |
| B5 | Team review and migration guidance | Generate reviewer suggestions from ownership and route approvals through the existing Git host. Show replacement terms, affected consumers and a dry-run migration plan. A stable-IRI rename warns about name-based clients even when semantic identity survives. Never rewrite historical logs automatically. |
| B6 | More expressive checks | Add cross-field checks first, such as appointment end after start, with failing records and plain-language explanations. Then test conditional requirements and relationship counts against real requests. Document how absent values behave and flag rules lost on export. Keep external OWL reasoning separate. |
| B7 | Protect shared context | Start with explicit allowlists and separate least-privilege project views for MCP and generated docs. Enforce restrictions before querying or serializing. Test schema discovery, traversal, exports, errors and caches with two differently scoped clients. A restricted email must never reach the second client. File access still requires operating-system controls. |
| B8 | Evidence-aware agent answers | After B1, B3 and B7, expose scoped term lookup and bounded relationship paths through read-only MCP. Return definition version, source references and ambiguity alongside results. Test a question spanning customer, order and product, an ambiguous term and an unsupported claim. Require a clarification or an explicit unknown when evidence runs out. |
| B9 | Better draft review | Highlight inferred types, required fields, units and cardinality separately from quoted facts. Let reviewers correct an individual proposal and rerun checks before acceptance. Compare review minutes, unsupported rules and full specification accuracy against manual authoring. Retain per-run hosted consent. |

## Expand when users bring real projects

| ID | Candidate | Evidence needed before expanding |
| --- | --- | --- |
| C1 | Data stack adapters | Start with one requested integration, such as a dbt manifest or SQL DDL snapshot. Two independent teams must reproduce the same drift problem. Prove offline ingestion and column-level impact before maintaining live warehouse connectors. |
| C2 | Portable records and mappings | Promote the JSON-LD or SSSOM scripts individually when a downstream consumer supplies fixtures. Verify identity, direction, datatypes and documented losses with an independent reader and an unrelated second domain. |
| C3 | Import existing ontologies | Take two real LinkML, SHACL or OWL projects in the same format. Implement the smallest shared subset with a loss report and source locations. Refuse unsupported semantics that would weaken validation silently. |
| C4 | Reusable domain kits | Publish licensed, versioned starter projects with sample data, tests, mappings and migration notes. Begin with commerce and fictional appointments. Accept a community kit only when a second project can reuse it via a locked import. |
| C5 | Quality and scale reports | Report stale mappings, terms without owners, disconnected concepts and untested rules as optional checks. Publish reproducible time and memory measurements for cold and warm queries, import, validation and question suites before adding a new storage engine. |
| C6 | International teams and accessible review | Test localized labels and definitions under one stable identifier with a bilingual project. Keep keyboard navigation, readable text alternatives and non-color failure indicators in the first browser demo. |
| C7 | Application integration | Generate a typed client or form from a real consumer's model when current TypeScript and Python exports fall short. Demonstrate a schema change caught in that consumer's build. Keep actions and write permissions in the application. |

Defer a hosted graph database, general-purpose natural-language query engine, autonomous agent writes, full OWL reasoner and proprietary package registry. Each would introduce substantial maintenance or trust requirements. Revisit a candidate when multiple teams can show where the file-based workflow fails and supply a test case.

## Make adoption measurable

These are proposed targets for the first public pilot. Record counts and denominators, separate AI proxy runs from people, and recruit beyond existing contributors. Use voluntary walkthroughs, public repositories and opt-in feedback. Keep the CLI free of background telemetry.

| Goal | Experiment | Initial decision rule |
| --- | --- | --- |
| First success | Recruit ten developers unfamiliar with Lattice. Measure setup separately, then time from opening the demo to fixing the first failed answer. | Aim for eight unaided completions within ten minutes. Fix the most common obstacle before adding more templates. |
| Real use | Help five external projects add one domain question and run it on a PR. | If fewer than three run it again on a different change within 30 days, interview the teams before expanding the integration surface. |
| Reviewer usefulness | Give five domain reviewers the same impact report with one deliberate semantic error. | Four should identify the changed answer and responsible rule without reading YAML. Revise the report if they cannot. |
| Agent reliability | Publish the five tests from the readings as fixtures. Change one rule, bind two sources, traverse three concepts, isolate two access scopes and load an export elsewhere. | Publish expected and actual results per release. A restricted-data leak blocks the affected sharing feature. Never average it away. |
| Community growth | Offer a starter repository, copyable CI workflow, searchable example gallery and small issues with failing fixtures. Invite users to contribute a domain question before writing Rust. | Track outside projects retaining the workflow, independently maintained kits and returning contributors. Use stars and downloads to measure interest separately. |

For launch, show the same wrong-but-valid order in a short video, interactive demo, README and runnable repository. Publish one guide each for a Python data engineer, a TypeScript application developer and an MCP user. Link each guide directly to a working fixture. Ask early users what answer they need to protect, then prioritize the recurring answers.
