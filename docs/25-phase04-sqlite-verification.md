# 25 · Phase 04 SQLite opt-in verification

> **Status:** verification record · 2026-12-17 · owner-directed Candidate A slice (ADR-021; [14 · Decisions](14-decisions.md)) · base commit `561d5ab` plus working changes · no commit, push, PR, or registry publication performed in this slice

This record covers the owner-directed, strictly opt-in SQLite derived accelerator. The recorded Phase 1 benchmark target (`0.446 s` warm median) remains met; the feature is off by default and is not a claim that SQLite is required, faster, or approved for shipped artifacts.

## Scope verified

- Optional off-by-default Cargo feature `sqlite` with optional bundled `rusqlite` `0.37.0` / `libsqlite3-sys` `0.35.0` (both MIT); default compiled dependency graph unchanged and contains no `rusqlite` or `libsqlite3-sys`.
- Derived cache `.lattice/records-index.sqlite3` keyed by the shared schema/log BLAKE3 fingerprint, magic `LATQSQL1`, version `1`, and BLAKE3 body checksum; JSONL remains authoritative.
- Explicit CLI opt-in `lattice query ... --accelerator sqlite` only in feature-on builds; feature-off builds omit the flag from help and reject it as an unknown argument. No `lattice.toml` setting, no public `QueryOptions`/`QueryRecord` change, no new admin command, no binding exposure, no MCP exposure.
- Shared canonical equality semantics, subclass handling, filters, candidate cutoff/fallback, ordering, `follow`, and output shape with replay and the existing `.lattice/records-index.bin` index; `--as-of` and non-equality query shapes stay on full replay and do not create the SQLite cache.
- Project-lock shared/exclusive build, temporary file under `.lattice/`, sync, atomic rename, symlink/hard-link refusal for cache files and symlinked `.lattice/`, local-only SQLite with no extension loading, `journal_mode=DELETE`, fixed bound-parameter SQL, and fallback to the existing JSONL/index path for corrupt, truncated, missing, wrong magic/version/fingerprint/checksum, tampered-table, read-only, or non-file caches without wrong results or log changes.
- `forget` removes the derived SQLite cache and side files before reporting success, including in feature-off builds; forgotten ids are absent from JSONL and rebuilt cache. `add record`, `link`, `unlink`, `delete`, `import`, schema edits, and `forget` invalidate by fingerprint.
- MCP tests, when compiled with the feature on, still assert the six read-only tools, no project snapshot changes, no `.lattice/records.lock`, no `.lattice/records-index.bin`, and no `.lattice/records-index.sqlite3`.

## Checks run

All commands ran on Windows with Cargo `1.95.0` / Rust `1.95.0` unless noted; network access was unavailable, so the optional dependency tree was resolved from the local crate cache and locked.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked -p lattice-ontology --all-targets -- -D warnings` | Passed |
| `cargo test --locked -p lattice-ontology` | Passed (119 library unit tests plus integration suites; feature-off SQLite tests passed; 0 failed) |
| `cargo clippy --locked -p lattice-ontology --all-targets --features sqlite -- -D warnings` | Passed |
| `cargo test --locked -p lattice-ontology --features sqlite` | Passed (126 library unit tests including 7 SQLite parity/lifecycle/fallback/link/forget tests, plus integration suites including 3 CLI SQLite tests and unchanged MCP tests; 0 failed) |
| `cargo build --release --locked -p lattice-ontology --bin lattice --features sqlite` | Passed; bundled SQLite compiled via the local C toolchain |
| `cargo tree --offline --locked -p lattice-ontology --no-default-features -e normal` filtered for `rusqlite`/`libsqlite3-sys` | No matches; default feature-off graph has no SQLite dependency |
| `cargo metadata --offline --locked --format-version 1 --no-deps` | Confirmed `default = []` and `sqlite = ["dep:rusqlite"]` |
| `python scripts/test_local.py` | Passed locally (feature-off core tests, CLI build, shop smoke checks, ten competency questions, and all six golden exports) |
| `git diff --check` | Passed (no whitespace errors) |

The feature-on CI job was not added; current CI remains Windows-only. The feature-on release binary is a local source-build evaluation artifact only.

## Benchmark sanity (feature-on release binary)

Machine from the script report: Windows 11 build `10.0.26300`, AMD Ryzen 7 8840HS with Radeon 780M Graphics, 16 logical CPUs, 31.3 GiB RAM. Dataset: one class `Item`, 1,000,000 `put` operations, `117,790,000` bytes log, query `Item where bucket=42`, 1,000 matches. Timings include a new CLI process, source validation, and output serialization; the OS file cache was not cleared.

### Existing default equality index (no flag)

`python scripts/benchmark_records.py --runs 3` against the feature-on release binary (default path unchanged):

- First query including index build: `6.512 s`
- Warm runs: `0.446 s`, `0.436 s`; warm median `0.441 s`
- Query index size: `61,741,230` bytes
- Result count: `1,000` in every run; target still met (recorded historical median `0.446 s` in [phase1-benchmark.md](phase1-benchmark.md)).

### Opt-in SQLite accelerator

Same dataset and release binary with `query Item --where bucket=42 --format json --accelerator sqlite`, four runs on one fresh temporary project:

- First query including cache build: `9.553 s`
- Warm runs: `0.985 s`, `0.823 s`, `0.836 s`; warm median `0.836 s`
- SQLite cache size: `65,474,560` bytes
- Result count: `1,000` in every run, byte-for-byte JSON output parity is also asserted by the feature-gated tests.

The SQLite warm path in this slice validates the cache body on each process start and is slower than the existing default JSONL index in this run. It remains off by default and is recorded only as an opt-in evaluation cache; no performance advantage is claimed. The default index benchmark still meets the owner's target.

## Limits and follow-ups

- Only Windows was built and tested locally; Linux/macOS bundled-SQLite builds and OS-specific link/timestamp cases are not claimed. Feature-on CI is a separate owner decision.
- `rusqlite` `0.37.0` (bundled `libsqlite3-sys` `0.35.0`) was pinned because the offline build cache had that verified version; the plan's `0.43.x` was a candidate note.
- Feature-on artifact/wheel/native-module packaging, binding exposure, MCP exposure, persistent `lattice.toml` opt-in, and registry publication remain explicitly unapproved.
