# 37 · Foundry roadmap

> **Status:** proposal (2026-12-21). Lists what Lattice has, what to improve, what to add, and what to leave out as it grows from a schema toolkit into a full workflow for building and maintaining ontologies. Sources are listed at the end. Nothing here is implemented unless it says so.

## The goal

A team should be able to start from the data and documents it already has and end with a reviewed, tested ontology. Everything stays in ordinary files, runs offline, and is reviewed in Git.

For example, a shop team points Lattice at its orders export and a folder of policy documents. Lattice drafts classes and relations, asks which status values are real, and shows each proposal with its source quote. The team accepts what is right. CI then fails any later change that makes a shipped order appear in "Which orders are waiting for payment?"

## 1. What Lattice already has

- [x] **Typed classes, attributes, relations, enums, and inheritance**, with required, unique, pattern, and cardinality checks.
- [x] **Source tracing.** Each record line carries `source`, such as `import:customers.csv#row=1`.
- [x] **Point-in-time reads.** `lattice query --as-of` replays the append-only log to a timestamp. `valid_from` and `valid_to` are stored, but a `--valid-at` filter is still planned.
- [x] **Schema versions in Git**, and `lattice diff` labels each change breaking or compatible.
- [x] **Executable questions.** `lattice test` runs each competency question and fails when the answer changes.
- [x] **A review gate.** `draft` and `review` put a proposal in front of a person before it reaches `ontology.yaml`, and the pull request impact report does the same for changes.
- [x] **Read-only agent access** over MCP, with no account.
- [x] **Local model drafting** with Ollama or an OpenAI-compatible server.
- [x] **Install without Rust** on Windows x64.

## 2. What to improve

Features that exist but stop short of the workflow above.

- [ ] **Drafting from more than text.** `draft` reads text documents only. It should also read the columns and sample rows of a CSV or JSON file, so a draft can propose classes, keys, and mappings from tabular data.
- [ ] **Asking before guessing.** When `draft` is unsure, for example whether `pending` and `waiting` mean the same thing, it should write a multiple-choice question with a recommended answer to the draft bundle, and `review` should ask it first.
- [x] **Better review.** `review` is a terminal prompt with up to three quotes per proposal. Order proposals by how many records each one affects, show where each quote sits in its document, and keep a record of rejected proposals so they don't return.
- [ ] **More document formats.** Add Parquet, WebVTT transcripts, and JSON Lines tables to `ingest`. WebVTT and JSON Lines are done; Parquet is still open.
- [x] **A way to look at records.** `lattice show` and the Markdown export cover the schema only. A local, read-only record browser would help people check what a draft produced.
- [x] **Importing several sources.** `lattice import` takes one file at a time. Support a project-level import list so a refresh runs the same files in the same order.
- [ ] **Published packages.** The Python and Node bindings exist but aren't published, and only a Windows x64 CLI is released. Add macOS and Linux builds, then PyPI and npm packages.

## 3. What to add

Ordered by how much each would help current users.

- [ ] **Rules between values.** For example, `when: {status: paid}` with `require: [paid_at]`, checked by `check-data` and exported to SHACL where it fits. This is the most common thing the version 1 language can't express ([04](04-schema-language.md#what-the-language-does-not-do-in-version-1)).
- [ ] **Keys beyond `id`.** For example, `key: [email]`, so imports from two sources update one customer instead of creating a duplicate.
- [ ] **A record-level diff between two commits**, added to the impact report: "3 orders changed status, 1 customer was added."
- [ ] **Facts from documents.** Today `draft` proposes schema only. Let a reviewed run propose records too, each with its source quote, written through the same `review` step.
- [ ] **Conflicting values.** When two sources disagree on a value, keep both with their sources and let a person choose, and remember the choice for later imports.
- [ ] **Suggestions after the first draft.** Read the records and documents again and suggest relations the ontology lacks.
- [ ] **A loader for graph databases**, built from the exports, for teams that need vector or full-text search over their records.

## 4. What to leave out

Each of these would move Lattice away from files, offline use, and review in Git.

- [ ] **A database engine.** JSONL stays authoritative ([05](05-data-and-storage.md)). Export to a database instead.
- [ ] **A hosted multi-user app** with workspaces, roles, billing, and sign-in. Git and file permissions remain the access control.
- [ ] **Built-in connectors for dozens of SaaS tools.** Keep the explicit source plugin protocol ([09](09-sources-and-plugins.md)) and let connectors live outside the core.
- [ ] **Agent drafts that go live without review.** `review` stays the only way a proposal reaches `ontology.yaml`.
- [ ] **A built-in agent that answers in plain language.** The agents people already use can do this over MCP, reading Lattice's checked schema, records, and test results.
- [ ] **MCP tools that change data.** MCP stays read-only. Changes go through files and pull requests.
- [ ] **Dashboards, schedules, email, and chat bots.** CI already runs `lattice test` and the impact report.
- [ ] **Closed components in the core.** Everything Lattice runs stays in this repository.

## Suggested order

1. Rules between values.
2. Keys beyond `id`.
3. Record diff in the impact report.
4. Clarifying questions in `draft`, then drafting from tabular data.

## Sources

Reviewed on 2026-12-21:

- [HelixDB/helix-db](https://github.com/HelixDB/helix-db) at `5a716d7`, including its ontology and data guides under `docs/`.
- [HelixDB/helix-foundry](https://github.com/HelixDB/helix-foundry) at `2ce501b`. Its drafting agent ships only as a container image, so this review rests on its documentation and the interfaces in its repository, not on the agent's source.

The review is based on the code and docs. Neither project was run.
