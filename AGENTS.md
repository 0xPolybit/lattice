# Development guidance

## Project and repository map

Lattice lets users define ontologies in YAML, validate and query local records, reuse ontology definitions, and export schemas. It has a Rust core and CLI, Python and Node bindings, document ingestion and drafting, an MCP server, and a local web page that edits projects and runs installed AI agents. Explain ontology concepts through concrete examples when changing user-facing text.

- `crates/lattice-ontology/src/` contains the Rust library and CLI. Integration tests and export goldens are in `crates/lattice-ontology/tests/`.
- `bindings/python/` and `bindings/node/` are separate binding workspaces with their own lockfiles and tests. Changes to shared APIs or dependencies may affect both.
- `examples/shop/`, `examples/clinic/`, and `examples/package-share/` contain worked projects and fixtures.
- `plugins/local-wiki/` is a separate reference source plugin. `web/` is the landing site, not the core application.
- `skills/` holds the guides that teach users' coding agents to run `lattice`. A test runs every command in them on the shop.
- `docs/` is user documentation only: how to use Lattice, with examples. The website renders it, and `docs/README.md` is its index and sidebar. Do not add plans, research, or development notes there. Start with `docs/schema.md`, `docs/records.md`, and `docs/cli.md`. Earlier plans and decision records (the `ADR-NNN` references in code) are in Git history: `git show f2f1ba5:docs/14-decisions.md`.

## Product boundaries

- JSONL files are authoritative for records. The optional `sqlite` feature, which release builds include, imports from SQLite databases, drafts from their schema, queries one directly with `--database` and `tables.yaml`, and provides a derived cache. The optional `postgres` feature, also in releases, queries and drafts from PostgreSQL the same way; its address comes from an environment variable and is never saved or shown. A database is only ever read, and a query on it must give the answer that the same rows give as records; preserve data integrity and existing record semantics when changing storage.
- `sparql` is an optional local, read-only schema query feature. MCP tools change no project file; `propose_changes` only saves a suggestion that a person applies in `lattice explore`. Agents never apply changes. `lattice explore` listens on this machine only, and its chat needs consent per run. Plugins run as explicitly selected, unsandboxed processes, and hosted model calls require per-run consent. Consult the relevant guides before changing these boundaries.
- CLI, Rust APIs, and language bindings should agree on shared behavior. Keep authored schema files distinct from resolved imports, and preserve compatibility and documented export limitations when touching imports or exporters.
- The CLI is released on GitHub for Windows x64 and for Linux x64 and ARM64 (v0.3.1). `cli-release.yml` builds a draft release from a tag; from the next release it also has macOS archives and Debian packages. Once a release is out, update its version in `docs/install.md`, `README.md`, and the home page. Registry packages are not published. Do not assume a planned integration or external service is available. See `docs/install.md`.
- Ask the owner before publishing to PyPI, npm, or crates.io, changing the licence, adding a dependency that is not permissively licensed (`deny.toml`), turning hosted models on by default, or changing what Lattice deliberately does not do.

## Verification

Choose checks for the affected area. `python scripts/test_local.py` runs the core local suite and example checks. `cargo test --workspace --locked`, `cargo fmt --all -- --check`, and `cargo clippy --workspace --all-targets --locked -- -D warnings` cover the Rust workspace. See the binding READMEs for Python and Node checks, and `web/README.md` for the site. Changes to optional features need checks with the relevant Cargo feature enabled. `.github/workflows/ci.yml` runs the core and binding jobs on Windows, macOS, and Debian; the release readiness workflow checks artifacts and dependencies. Update examples, export goldens, and documentation when the corresponding behavior changes.

## Commit attribution

- Do not add Claude or other AI systems as authors or co-authors in commits, pull requests, or contributor lists. Use the repository owner's configured Git identity for commits.

## Keep the implementation simple

- Prefer the smallest clear implementation that meets the documented behavior.
- Avoid speculative fallbacks, retries, compatibility paths, abstractions, and duplicate checks. Add them when a supported scenario, a reproduced defect, or an explicit requirement calls for them.
- Do not add branches solely to cover vanishingly unlikely cases when a simple, documented behavior has bounded consequences. Keep safeguards for data integrity, access control, and failures that can corrupt or lose user data.
- Prefer a clear assumption and a direct error over silently guessing among several recovery paths.
- Keep user-facing flows simple. Explain unfamiliar ontology terms with short examples and actionable commands.

## Make changes proportionate

- Read the existing implementation and nearby tests before changing behavior.
- Keep changes focused on the requested behavior. Do not add unrelated features or infrastructure.
- Reuse existing project patterns when they are clear; avoid new abstractions for one-off operations.
- Add regression tests for demonstrated bugs and tests for documented behavior. Do not build speculative test frameworks.
- Update documentation when behavior or user instructions change.

## Delegated work

- For tasks the user has already requested, do not ask the user to approve routine tool use, read-only reviews, or implementation steps. Continue within the granted scope.
- Run delegated agents in full-access mode. Automatic mode still pauses on routine read-only commands, and a paused agent never finishes. State clearly whether the task is read-only or may edit files, and instruct each agent not to ask the user for permission or clarification.
- Give each delegated agent a written safety policy. It may read files, build, test, run git commands, and edit files inside its own worktree. It must not publish to a registry, force-push, write or delete outside its worktree, read credentials, or install global software. It decides whether any other command is safe, skips it when unsure, and reports what it skipped.
- If a tool is blocked by an approval gate, report the block to the coordinating agent and continue with work that remains available; do not turn it into a user permission request.
