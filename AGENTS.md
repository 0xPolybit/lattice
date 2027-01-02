# Development guidance

Instructions for coding agents that work on this repository. `CLAUDE.md` imports this file, so put shared rules here. Keep each file under 200 lines, and add a rule only when its absence has caused a mistake.

## The project

Lattice lets users define ontologies in YAML, validate and query local records, reuse ontology definitions, and export schemas. It has a Rust core and CLI, Python and Node bindings, document ingestion and drafting, an MCP server, and a local web page that edits projects and runs installed AI agents. Explain ontology concepts through concrete examples when changing user-facing text.

| Path | What it is |
|---|---|
| `crates/lattice-ontology/src/` | The Rust library and CLI. Every rule lives here. |
| `crates/lattice-ontology/tests/` | Integration tests and export goldens. |
| `crates/lattice-ontology/explorer/` | The built explorer page. Generated from `web/`; never edit it by hand. |
| `bindings/python/`, `bindings/node/` | Separate Cargo workspaces with their own lockfiles and tests. Changes to shared APIs or dependencies may affect both. |
| `examples/shop/`, `examples/clinic/`, `examples/package-share/` | Worked projects and fixtures. |
| `plugins/local-wiki/` | A separate reference source plugin for Lattice. It is not a plugin for a coding agent. |
| `web/` | The landing site and docs, and in `web/src/explorer/` the source of the explorer page. Not the core application. |
| `skills/` | Guides that teach users' coding agents to run `lattice`. A test runs every command in them on the shop. |
| `docs/` | User documentation only: how to use Lattice, with examples. |

- The website renders `docs/`, and `docs/README.md` is its index and sidebar. Do not add plans, research, or development notes there. Start with `docs/schema.md`, `docs/records.md`, and `docs/cli.md`.
- Earlier plans and decision records (the `ADR-NNN` references in code) are in Git history: `git show f2f1ba5:docs/14-decisions.md`.
- `DESIGN.md` is the design system of the site, the docs, and the explorer.

## Commands

Run these from the repository root unless a folder is named.

| Task | Command |
|---|---|
| Core local suite and example checks | `python scripts/test_local.py` |
| Rust tests | `cargo test --workspace --locked` |
| Rust tests for databases | `cargo test -p lattice-ontology --locked --features sqlite,postgres` |
| One Rust test file | `cargo test -p lattice-ontology --locked --test <name>` |
| Lint | `cargo clippy --workspace --all-targets --locked -- -D warnings` |
| Format, always last before a commit | `cargo fmt --all -- --check` |
| Python binding | `python -m pip install ./bindings/python`, then `python -m unittest discover -s bindings/python/tests` |
| Node binding, in `bindings/node/` | `npm ci`, `npm run build`, `npm test` |
| Website, in `web/` | `npm ci`, `npm run dev`, `npm run build` |
| Explorer page, in `web/` | `npm run build:explorer`, then commit `crates/lattice-ontology/explorer/` |

- The READMEs in `bindings/python/`, `bindings/node/`, and `web/` explain those checks in more detail.
- Changes to optional features (`sqlite`, `postgres`, `sparql`) need tests and Clippy with that feature enabled.
- Tests marked as ignored need tools: `LATTICE_PYTHON`, `LATTICE_NODE`, and `LATTICE_TSC` name programs, and `LATTICE_POSTGRES` holds the address of a test server. Add `-- --include-ignored` to run them.
- `.github/workflows/ci.yml` runs the core and binding jobs on Windows, macOS, and Debian. Code under `#[cfg(unix)]` is not compiled on Windows, so check those jobs after changing it. The release readiness workflow checks artifacts and dependencies.

## Product boundaries

<important if="you change records, queries, or databases">

- JSONL files are authoritative for records. Preserve data integrity and existing record semantics when changing storage.
- The optional `sqlite` feature, which release builds include, imports from SQLite databases, drafts from their schema, queries one directly with `--database` and `tables.yaml`, and provides a derived cache.
- The optional `postgres` feature, also in releases, queries and drafts from PostgreSQL the same way. Its address comes from an environment variable and is never saved or shown.
- A database is only ever read, and a query on it must give the answer that the same rows give as records.

</important>

<important if="you change agents, MCP, the explorer, plugins, or model calls">

- MCP tools change no project file. `propose_changes` only saves a suggestion that a person applies in `lattice explore`. Agents never apply changes.
- `lattice explore` listens on this machine only, and its chat needs consent per run.
- Plugins run as explicitly selected, unsandboxed processes, and hosted model calls require per-run consent.
- `sparql` is an optional local, read-only schema query feature.
- Consult the relevant guides before changing these boundaries.

</important>

- CLI, Rust APIs, and language bindings should agree on shared behavior. Keep authored schema files distinct from resolved imports, and preserve compatibility and documented export limitations when touching imports or exporters.
- The CLI is released on GitHub for Windows x64 and for Linux x64 and ARM64 (v0.3.1). `cli-release.yml` builds a draft release from a tag; from the next release it also has macOS archives and Debian packages. Once a release is out, update its version in `docs/install.md`, `README.md`, and the home page.
- Registry packages are not published. Do not assume a planned integration or external service is available. See `docs/install.md`.
- Ask the owner before publishing to PyPI, npm, or crates.io, changing the licence, adding a dependency that is not permissively licensed (`deny.toml`), turning hosted models on by default, or changing what Lattice deliberately does not do.

## How to work

### Think before coding

- Read the existing implementation and nearby tests before changing behavior.
- State the assumptions that matter. Ask only when two readings of the request would lead to different work; otherwise choose the sensible one, say so, and continue.
- If a simpler approach would do, say so before building the larger one.

### Keep the implementation simple

- Prefer the smallest clear implementation that meets the documented behavior.
- Avoid speculative fallbacks, retries, compatibility paths, abstractions, and duplicate checks. Add them when a supported scenario, a reproduced defect, or an explicit requirement calls for them.
- Do not add branches solely to cover vanishingly unlikely cases when a simple, documented behavior has bounded consequences. Keep safeguards for data integrity, access control, and failures that can corrupt or lose user data.
- Prefer a clear assumption and a direct error over silently guessing among several recovery paths.
- Keep user-facing flows simple. Explain unfamiliar ontology terms with short examples and actionable commands.

### Make proportionate changes

- Keep changes focused on the requested behavior: every changed line should trace to the request. Do not add unrelated features or infrastructure, or tidy code that the task does not touch.
- Reuse existing project patterns when they are clear; avoid new abstractions for one-off operations.
- Remove what your change leaves unused. Mention older dead code, but do not delete it.
- Update examples, export goldens, documentation, and the Unreleased section of `CHANGELOG.md` when the corresponding behavior or user instructions change.

### Work toward a check

- Turn the task into something that can be shown to pass. For a bug, first write a test that reproduces it. For a feature, test its documented behavior.
- Add regression tests for demonstrated bugs. Do not build speculative test frameworks.
- Choose checks for the affected area, run them, and report what ran, what failed, and what was skipped.

### Places that are easy to miss

- A new query option must reach `cli/records.rs`, `mcp/tools.rs`, `mcp/view.rs`, `records/questions.rs`, `change/rename.rs`, both bindings, `web/src/explorer/forms.ts`, `ChatTrace.tsx`, the docs, and `skills/lattice-query/`.
- Anything new that stores the name of a class or member must be added to `change/rename.rs`.
- `tests/skills.rs` holds the number of commands in each guide in `skills/`.

## Code maps

Both maps are built on your machine and are not in Git. Use them to find code, then read the code before you change it. If a map is missing or older than the code, build it or search the files instead.

- **Graphify** answers exact questions about symbols: `graphify def <name>`, `graphify callers <name>`, `graphify tests <name>`, and `graphify query "<question>"`. Build or refresh it with `graphify update .`, which runs offline. Use `callers` before you change a shared function.
- **Floorplan** shows how the parts fit together: `node floorplan/query.mjs overview`, `find "<words>"`, and `show <id>`. Ask for "a floorplan" to build it, and "update the floorplan" after larger changes.

## Skills

Before you start, check whether an installed skill fits the task, and load only the ones that do. Skip them for a question or a small, obvious edit. If a skill is not installed, continue without it. The user's request and the rules in this file win over a skill.

| When | Skill |
|---|---|
| Any code change | `ponytail`, for the smallest complete change |
| A request with unclear goals, or a large feature | `interview-me`, `spec-driven-development`, `planning-and-task-breakdown` |
| Building in steps, or fixing a bug | `incremental-implementation`, `test-driven-development`, `debugging-and-error-recovery` |
| A public API, CLI option, or binding | `api-and-interface-design` |
| The website or the explorer | `DESIGN.md` first, then `product-design-rules`, `accessibility-engineering` |
| File writes, processes, network, consent, or untrusted input | `security-and-hardening` |
| Slow commands or queries | `performance-optimization`, with a measurement before and after |
| Workflows, packages, or a release | `ci-cd-and-automation`, `shipping-and-launch` |
| Finding code, or what a change affects | `graphify`; `floorplan` for the overall picture |
| Before a pull request | `code-review-and-quality`, `ponytail-review` |
| Docs, README, changelog, website text, or a pull request description | `ai-slop-detector` |

## Git and attribution

- Work on a branch, not on `main`. Commit each finished step, and open a pull request only when asked.
- Do not add Claude or other AI systems as authors or co-authors in commits, pull requests, or contributor lists. Use the repository owner's configured Git identity for commits.

## Delegated work

- For tasks the user has already requested, do not ask the user to approve routine tool use, read-only reviews, or implementation steps. Continue within the granted scope.
- Run delegated agents in full-access mode. Automatic mode still pauses on routine read-only commands, and a paused agent never finishes. State clearly whether the task is read-only or may edit files, and instruct each agent not to ask the user for permission or clarification.
- Give each delegated agent a written safety policy. It may read files, build, test, run git commands, and edit files inside its own worktree. It must not publish to a registry, force-push, write or delete outside its worktree, read credentials, or install global software. It decides whether any other command is safe, skips it when unsure, and reports what it skipped.
- If a tool is blocked by an approval gate, report the block to the coordinating agent and continue with work that remains available; do not turn it into a user permission request.
