# Development guidance

## Project and repository map

Lattice lets users define ontologies in YAML, validate and query local records, reuse ontology definitions, and export schemas. It has a Rust core and CLI, Python and Node bindings, document ingestion and drafting, and a read-only MCP server. Explain ontology concepts through concrete examples when changing user-facing text.

- `crates/lattice-ontology/src/` contains the Rust library and CLI. Integration tests and export goldens are in `crates/lattice-ontology/tests/`.
- `bindings/python/` and `bindings/node/` are separate binding workspaces with their own lockfiles and tests. Changes to shared APIs or dependencies may affect both.
- `examples/shop/`, `examples/clinic/`, and `examples/package-share/` contain worked projects and fixtures. `evaluation/` contains drafting evaluation material.
- `plugins/local-wiki/` is a separate reference source plugin. `web/` is the landing site, not the core application.
- `docs/` contains user guides, architecture, decisions, research, and historical plans. Start with `README.md`, `docs/04-schema-language.md`, `docs/05-data-and-storage.md`, and `docs/07-commands-and-api.md` for current behavior. Use `docs/14-decisions.md` for decisions and `docs/README.md` to find other material. Plans and archived `docs/later/` material may describe proposals rather than implemented features; check the code and current guides before relying on them.

## Product boundaries

- JSONL files are authoritative for records. The optional `sqlite` feature provides a derived cache; preserve data integrity and existing record semantics when changing storage.
- `sparql` is an optional local, read-only schema query feature. MCP exposes read-only tools. Plugins run as explicitly selected, unsandboxed processes, and hosted model calls require per-run consent. Consult the relevant guides before changing these boundaries.
- CLI, Rust APIs, and language bindings should agree on shared behavior. Keep authored schema files distinct from resolved imports, and preserve compatibility and documented export limitations when touching imports or exporters.
- Registry packages and prebuilt releases are not yet published. Do not assume a planned integration or external service is available. Read `docs/10-install-and-distribution.md` and `docs/28-release-readiness.md` for distribution status.

## Verification

Choose checks for the affected area. `python scripts/test_local.py` runs the core local suite and example checks. `cargo test --workspace --locked`, `cargo fmt --all -- --check`, and `cargo clippy --workspace --all-targets --locked -- -D warnings` cover the Rust workspace. See the binding READMEs for Python and Node checks, and `web/README.md` for the site. Changes to optional features need checks with the relevant Cargo feature enabled. `.github/workflows/ci.yml` defines the current Windows CI jobs; the release readiness workflow checks artifacts and dependencies. Update examples, export goldens, and documentation when the corresponding behavior changes.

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
