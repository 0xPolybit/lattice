# 26 · Phase 04 source-plugin opt-in verification

> **Status:** verification record · 2026-12-17 · owner-directed Candidate B slice (ADR-022; [14 · Decisions](14-decisions.md)) · base commit `a28207d` plus working changes · no commit, push, PR, or registry publication performed in this slice

This record covers the owner-directed, explicit opt-in source-plugin boundary and the one separate reference plugin. No named external service was previously recorded; the concrete reference trigger is the local Markdown wiki-folder source in `plugins/local-wiki/`, offline with no live service or network dependency. All plugin boundaries remain opt-in and unsandboxed.

## Scope verified

- Core runner `crates/lattice-ontology/src/ingest/plugin.rs` beside `ingest.rs`: protocol v1 `--describe` and JSON Lines ingestion, explicit path resolution (no `PATH` search), confirmation and per-run consent flag, direct argument-array spawn without a shell, `LATTICE_*` environment stripping, bounded stdout/stderr/timeout with child kill/wait, and atomic publish only after successful exit plus full document validation. No new dependencies; `Cargo.toml` and `Cargo.lock` unchanged.
- CLI: `lattice ingest <input> --plugin <PATH>` with `--plugin-timeout <SECONDS>` (default `60`, zero rejected) and `--consent-plugin`; `--plugin` cannot be combined with `--as`, `--git`, or `--rev`. Without `--plugin`, existing ingest behavior is unchanged. No PATH scan, auto-install, background sync, saved consent/config, bindings API, or MCP exposure.
- Consent and warning: confirmation prints resolved executable path, `--describe` name/description, and the unsandboxed/no-sandbox warning; interactive `[y/N]` requires `y`/`yes`, refusal or EOF exits 2 without starting the ingestion run, and non-interactive runs without `--consent-plugin` refuse. Consent is never persisted.
- Protocol v1: `--describe` prints one JSON object (`protocol: 1`, non-empty `name`, non-empty `description`, optional `capabilities` limited to `"documents"`); a normal run receives one request line with only `protocol` and `input` and emits existing-format documents (`id`, `source`, optional `time`, `text`, metadata string object). Unknown/missing/wrong-type fields, non-UTF-8/invalid JSON, duplicate IDs, version mismatch, empty output, and non-zero exit fail clearly.
- Limits and process handling: 64 KiB description, 1 MiB per output line, 4 MiB total document output, 64 KiB stderr forwarding plus truncation notice, per-invocation timeout default 60 s. Timeout and cancellation kill and wait for the child; nonzero exit, missing executable, early exit, closed stdin, and truncated stdout are deterministic failures. Failures leave the previous `.lattice/ingest/documents.jsonl` byte-identical; no partial publish.
- Environment and secrets: every `LATTICE_*` variable (including `LATTICE_API_KEY`) is removed from the child while other user variables remain; no secret is written into the request, argv, project files, forwarded stderr, or ingest output. The child sees only request fields `protocol` and `input`.
- Separate reference package `plugins/local-wiki/`: own `README.md`, `LICENSE`, `pyproject.toml` version metadata (not published), Python 3.10+ standard-library `local_wiki.py`, fictional Markdown fixture wiki, and offline `tests/test_local_wiki.py`. It imports no Lattice crate/module, is absent from the core crate/workspace/lockfile, makes no network call, and works unchanged as an external process.
- MCP six-tool inventory is unchanged (`list_schema`, `show_schema`, `check_schema`, `query_records`, `export_schema`, `draft_proposals`), accepts no plugin path/consent argument, and exposes no plugin entry; an integration test asserts the inventory and scans tool definitions for plugin surfaces. Drafting consumes the plugin-produced document format unchanged.

## Checks run

All commands ran on Windows with Cargo `1.95.0` / Rust `1.95.0` and Python `3.14.6`. The checkout had no network access and made no network call.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked -p lattice-ontology --all-targets -- -D warnings` | Passed |
| `cargo test --locked -p lattice-ontology` | Passed (123 library unit tests including 4 plugin unit tests for describe/document validation, explicit missing path, and cancellation killing/preserving ingest; 7 new `ingest_plugin` integration tests; all existing integration suites including MCP 7 tests and feature-off SQLite tests passed; 0 failed; existing ignored tests remained ignored) |
| `python -m unittest discover -s plugins/local-wiki/tests -v` | Passed (7 offline tests) |
| `python scripts/test_local.py` | Passed locally (core tests, CLI build and smoke checks, competency questions, updated reference-plugin offline test section, and all six golden exports) |
| `git diff --check` | Passed (no whitespace errors) |
| `git diff -- Cargo.toml Cargo.lock crates/lattice-ontology/Cargo.toml crates/lattice-ontology/Cargo.lock` | Empty (core manifest, lockfile, and dependencies unchanged) |

## Limits and follow-ups

- Only Windows was run locally. Linux/macOS builds and paths (including `python3` selection and Unix signal handling) were not executed; CI remains Windows-only.
- The OS console-interrupt handler is installed during plugin runs and cancellation is unit-tested through the runner's cancellation flag plus a timeout kill/no-orphan integration test; an automated real Ctrl-C console event test is not included.
- The reference plugin uses `.py` invocation through `python`/`python3` on the host PATH (the plugin path itself is explicit and never PATH-searched); a separately compiled non-Python executable fixture was not built. The same argument-array spawn path is used for other executable paths.
- No live issue-tracker/wiki service adapter, background sync, sandbox, saved consent, binding API, MCP plugin surface, or registry publication is implemented or approved. Plugin package publication and any expansion beyond the one local-wiki reference package need a separate owner decision.
