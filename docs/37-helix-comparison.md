# 37 · Lattice compared with HelixDB and Helix Foundry

> **Status:** research checklist (2026-12-21). Compares Lattice `main` at `417154d` with
> [HelixDB/helix-db](https://github.com/HelixDB/helix-db) at `5a716d7` and
> [HelixDB/helix-foundry](https://github.com/HelixDB/helix-foundry) at `2ce501b`.
> The comparison uses each repository's code, README, `AGENTS.md`, and the Foundry and
> HelixDB guides in `helix-db/docs/`.

## What each project is

| | Lattice | HelixDB | Helix Foundry |
|---|---|---|---|
| What it is | A file-based ontology toolkit: YAML schema, JSONL records, checks, tests, exports | A graph database with vector and BM25 search, built in Rust on object storage | A hosted or Docker web app that connects company data, has an agent draft an ontology, and loads it into HelixDB |
| Where the ontology lives | `ontology.yaml` in Git, reviewed in pull requests | No ontology. The store is schemaless: labels, properties, and indexes | Versioned `ontology.toml` and `mappings.toml` in Foundry's MySQL store, edited in the browser |
| Who it is for | Developers who want to define, test, and share what their data means | Developers building apps that need graph, vector, and text search | Teams that want a company knowledge graph and cited answers without writing a schema |
| How you run it | A single CLI binary, or Rust, Python, and Node libraries, with no server | Helix Cloud, a local server (Docker), or embedded in a process | Helix Cloud, or `docker compose up` with the site, API, ontology agent, MySQL, object storage, and HelixDB |
| License | MIT | Apache 2.0 | Apache 2.0. The ontology agent ships as a prebuilt image (`ghcr.io/helixdb/ontology-agent`). Its source is not in either repository. |

Foundry is the closer competitor. HelixDB is mostly relevant as the storage and query layer Foundry depends on.

For example, a shop team using Lattice writes `Order.status` as an enum in YAML, adds the question "Which orders are waiting for payment?" with its expected answer, and CI fails when a change makes a shipped order look pending. A Foundry user instead connects the shop's PostgreSQL database and Stripe, writes "I want to understand late payments", and gets an agent-drafted ontology loaded into a graph they can explore and ask questions about.

## 1. Implemented to their level

- [x] **Typed classes, properties, and links.** Lattice classes, attributes, relations, enums, and inheritance cover the same ground as Foundry's types, properties, and links. Lattice also has single inheritance, which the Foundry docs don't describe. Foundry states cardinality as a constraint, and Lattice states it on each relation.
- [x] **Value checks on records.** Lattice's `required`, `unique`, `pattern`, enum, and cardinality checks in `check-data` match the property-level checks Foundry reports as rule breaks after a load.
- [x] **Every value traced to its source.** Each Lattice record line carries `source`, for example `import:customers.csv#row=1`. Foundry traces each value to a table row or a document quote. Both meet the same need for structured imports.
- [x] **Point-in-time reads.** `lattice query --as-of` replays the append-only log to a timestamp. Foundry's `asked_at` and `valid_at` reads do the same over a load. Lattice already stores `valid_from` and `valid_to`, but `--valid-at` is still planned.
- [x] **Versioned schemas you can roll back.** Foundry keeps immutable versions and lets you make an older one current. Lattice uses Git history, and `lattice diff` classifies changes as breaking or compatible. Foundry has nothing like this classification.
- [x] **Questions the ontology should answer.** Foundry stores competency questions (`cq.*`) with each version and shows them as example questions. Lattice goes further: `lattice test` runs each question and fails when the answer changes.
- [x] **Reviewing a change before it is used.** Foundry's draft-then-make-current flow and its Check gate match Lattice's `draft` → `review` flow and the pull request impact report. Lattice's report is better suited to developers because it runs in CI and works with branch protection.
- [x] **Agent access over MCP.** Both expose read tools: Foundry's `helix_foundry_get_context` and `read_graph`, Lattice's `show_schema` and `query_records`. Lattice runs locally over stdio with no account required.
- [x] **Local model providers.** Both run drafting against Ollama or an OpenAI-compatible server, so data can stay on the machine.
- [x] **Windows install without a toolchain.** Lattice v0.1.0 and the HelixDB CLI both install from one PowerShell command.

## 2. Implemented, but theirs is better

- [ ] **Drafting an ontology from data.** Foundry drafts types, links, keys, mappings from each table, document routes, rules, and questions in one run, starting from a written goal. When the agent is unsure, it pauses to ask you multiple-choice questions and marks its recommended answer. Lattice's `draft` proposes classes, attributes, and relations from text documents only. It doesn't read database tables, propose mappings, or ask clarifying questions.
- [ ] **Reviewing proposals.** Foundry shows review cards with the quote and its location, sorts them so the cards that affect the most facts come first, and supports re-checks and random checks that measure how often reviewers agree. Lattice's `review` is a terminal prompt (`a`/`r`/`q`) with up to three quotes per proposal.
- [ ] **Document ingestion.** Foundry reads Markdown, text, PDF, WebVTT transcripts, CSV, TSV, JSON, JSONL, and Parquet, and syncs document sets from Slack, Notion, Google Workspace, and Granola. Lattice reads local files, PDF text, Git revisions, and ChatGPT or Slack exports, with no live sync and no Parquet or VTT support.
- [ ] **Importing records.** Foundry syncs more than 35 sources, using change data capture where PostgreSQL and MySQL support it. Lattice imports one CSV or JSON file at a time with `lattice import`, plus explicitly run plugins.
- [ ] **Visual exploration.** Foundry's Explorer renders the loaded graph, expands neighbors, has keyboard search, shows each entity on its own page, and **compares two loads side by side**. Lattice has `lattice show`, the Markdown export, and a schema graph on the landing site. It has no viewer for records.
- [ ] **Answering questions.** Foundry's Analyst answers plain-language questions with charts, the queries it ran, and a numbered source for every claim. Lattice answers structured queries (`query --where --follow`) and SPARQL over the schema. It has no question-answering in plain language.
- [ ] **Agent onboarding.** `helix chef` and "Set up Helix Foundry with me: https://foundry.new" get a coding agent to install skills, start the service, and build a first project. Lattice has an MCP guide and nothing that sets up a project for an agent.
- [ ] **Query performance and scale.** HelixDB has a cost-based planner, secondary, range, text, and vector indexes, and object-storage durability. Lattice replays JSONL, with an equality index and an optional SQLite cache. That's fine for project fixtures and small datasets, but Lattice isn't a database, and its imports have no tested size limit.
- [ ] **Language coverage.** HelixDB publishes Rust, TypeScript, Python, and Go SDKs to their registries. Lattice's Python and Node bindings exist but aren't published, and only a Windows x64 CLI is released.

## 3. Not implemented

Ranked by how much each would help Lattice's current users.

- [ ] **Rules between values and derived facts.** Foundry evaluates rules and constraints on read. Its Derived tab shows each derived fact with a "Why" trail back to the stated facts. Lattice version 1 can't express "if status is paid, `paid_at` is required" (see [04](04-schema-language.md#what-the-language-does-not-do-in-version-1)).
- [ ] **Entity resolution and keys beyond `id`.** Foundry treats the same customer in Stripe and PostgreSQL as one entity, matched by key, email, or ID. When a name matches no record or several, it holds the match for a person to resolve. Lattice identifies records only by `id`.
- [ ] **Facts extracted from documents into records.** Foundry's loads turn quotes into links and values, and route the claims they're unsure of to review. Lattice's drafting proposes **schema** from documents but never writes **records**.
- [ ] **Conflicting values.** When documents and tables disagree, Foundry keeps the table's value and queues a review where you can keep it or replace it with the document's value. The decision applies to later loads too. Lattice has no notion of competing values.
- [ ] **Self-healing suggestions.** Foundry audits each load for relationships its documents mention that the ontology lacks, and suggests links to add. Lattice has nothing that reads data and suggests schema changes after the first draft.
- [ ] **Comparing data snapshots.** Foundry compares two loads entity by entity. Lattice compares schemas (`diff`) and question results (impact report), but not record sets between two commits.
- [ ] **Vector and full-text search.** HelixDB has HNSW vector search and BM25. Lattice can only match substrings in queries.
- [ ] **Graph query languages.** HelixDB supports Cypher, SQL, and a typed query DSL. Lattice supports its own filter-and-follow queries and read-only SPARQL over the schema only.
- [ ] **Access control.** Foundry has roles, directory sync, per-source grants, and keys for each agent, and hides any fact whose source the reader can't see. Lattice has no users. Files and Git permissions are its access control.
- [ ] **Usage budgets.** Foundry caps spending per question, load, and workspace. Lattice asks for consent on each hosted model run but has no spending limit.
- [ ] **Scheduled workflows and dashboards.** Foundry runs workflows on schedules, syncs, loads, and review counts, and publishes dashboards with public snapshot links.
- [ ] **Agent memory.** API sources accept notes from agents, and `helix_foundry_recall` reads them back.
- [ ] **Migration and conformance tools.** HelixDB has a Neo4j migration tool and runs the openCypher TCK.
- [ ] **macOS and Linux releases** and registry packages on PyPI, npm, and crates.io.

## 4. Don't implement

Each of these would move Lattice away from what makes it useful: a project lives in ordinary files, runs offline, and is reviewed in Git.

- [ ] **A database engine.** Object storage, WAL, a query planner, HNSW, and BM25 are HelixDB's product. JSONL stays authoritative in Lattice ([05](05-data-and-storage.md)). Export to a graph database instead, for example a Cypher or HelixDB loader built from the OWL or JSON Schema export.
- [ ] **A hosted multi-tenant web app.** Workspaces, billing, RBAC, directory sync, and SSO account for much of Foundry's backend and site. Lattice's access control should stay Git and file permissions.
- [ ] **35+ built-in SaaS connectors.** Each one needs credentials, rate limits, and upkeep. Keep the explicit source plugin protocol ([09](09-sources-and-plugins.md)) and let connectors live outside the core.
- [ ] **Agent-generated ontologies made current without review.** Foundry loads a workspace's first draft with no review. Lattice should keep `review` as the only way a proposal reaches `ontology.yaml`, and keep CI as the gate.
- [ ] **An agent that answers in plain language and writes its own queries.** That's what Foundry's Analyst does, and the agents people already use can do it over Lattice's MCP. Lattice should keep providing the checked schema, records, and test results those agents read.
- [ ] **Write tools over MCP.** Foundry's agent actions need confirmation and are limited for agent keys. Lattice's MCP is read-only by design, and changes go through files and pull requests.
- [ ] **Dashboards, scheduled workflows, email, and Slack bots.** These belong in the user's CI and existing tools. GitHub Actions already runs `lattice test` and the impact report.
- [ ] **A closed component in the core.** Foundry's drafting and extraction agent ships only as an image. Everything Lattice runs should stay in this repository.

## What to borrow first

These items help most while keeping Lattice local, file-based, and reviewed in Git:

1. **Rules between values**, for example `when: {status: paid} require: [paid_at]`, checked by `check-data` and exported to SHACL where possible. This is the most common question the version 1 limits leave unanswered.
2. **Keys beyond `id`**, for example `key: [email]`, so imports from two sources update the same customer instead of creating a duplicate. Leave name matching from documents for later.
3. **A record-level diff between two commits**, added to the impact report: "3 orders changed status, 1 customer was added." This is Foundry's load comparison, done in CI.
4. **Clarifying questions during `draft`**, written to the draft bundle as multiple-choice items with a recommended answer, which `review` asks before it shows proposals.
