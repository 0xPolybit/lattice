# 27 · Phase 04 SPARQL opt-in verification

> **Status:** verification record · 2026-12-17 · owner-directed Candidate C slice (ADR-023; [14 · Decisions](14-decisions.md)) · base commit `3c07ff7` plus working changes · no commit, push, PR, or registry publication performed in this slice

This record covers the owner-directed optional `sparql` feature. No user had asked for a SPARQL workflow; the owner directed the work on 2026-12-17, and the checked-in shop queries are the bounded worked example. The command is documented in [07](07-commands-and-api.md).

## Scope verified

- `lattice sparql --query <FILE|->` exists only in builds with the Cargo feature `sparql`, which is off by default. Feature-off builds omit the command from help and reject it with exit code 2.
- The dataset is the parsed output of the existing OWL export, held in memory for one run. There is no second schema-to-RDF mapper. Local and package imports are flattened, and stale or missing locks are refused, as in `lattice export owl`.
- Only `SELECT` and `ASK` over the default graph run. Standard output is SPARQL 1.1 Query Results JSON on success and empty on every failure tested.
- The default `Project` API, `lattice.toml`, the Python and Node bindings, and the six MCP tools are unchanged.

## Worked example

Run from `examples/shop` with a feature-on binary. The tests compare the output byte for byte.

| Query | Expected result |
|---|---|
| [shop-classes.rq](../crates/lattice-ontology/tests/golden/sparql/shop-classes.rq) (`SELECT`) | [shop-classes.json](../crates/lattice-ontology/tests/golden/sparql/shop-classes.json) |
| [shop-ask.rq](../crates/lattice-ontology/tests/golden/sparql/shop-ask.rq) (`ASK`) | [shop-ask.json](../crates/lattice-ontology/tests/golden/sparql/shop-ask.json) |

## Limits and refusals

| Case | Result | Exit code |
|---|---|---|
| Query text over 65,536 bytes | Refused before parsing | 1 |
| 5 seconds of parsing, evaluation, and serialization | Time limit error | 1 |
| More than 1,000 rows | Row limit error; no rows written | 1 |
| JSON output over 1,048,576 bytes | Output limit error; no output written | 1 |
| Invalid syntax | Parser error | 1 |
| Update operations, including `LOAD`; `CONSTRUCT`; `DESCRIBE`; `SERVICE`, also nested and `SILENT`; `FROM`; `FROM NAMED`; `GRAPH`; extension functions | Refused before execution | 1 |
| Invalid schema, or a missing or stale lock | Same diagnostics as `lattice export owl` | 1 |
| Missing query file, missing `--query`, or an unknown option | I/O or usage error | 2 |

### Defect found and fixed

The first version parsed on the main thread and evaluated on a default-size thread. About 100 nested parentheses, or a filter adding about 100 terms, overflowed the stack and aborted the process. Parsing, validation, and evaluation now run on one worker thread with a 1 GiB reserved stack, and the deadline covers all three.

Forty-nine nested and chained query shapes, most of them about 64 KiB long, were then run on the debug build, and 29 of them on the release build. With the 1 GiB stack each one returned a result, a parse error, or a limit error. The release build needed at most 256 MiB for the 29 shapes. A unit test keeps four of the shapes.

## Dependencies, licences, and build size

- `oxigraph` `=0.5.13` with `default-features = false`, and `spargebra` `=0.4.8`, the parser version that Oxigraph release uses. Oxigraph 0.5.14 requires `oxrdf =0.3.6`, which conflicts with the pinned `oxrdf =0.3.5` in the tests.
- `Cargo.lock` gains 34 packages; no existing entry changed. Declared licences, read with `cargo tree -f "{p} | {l}"`: MIT, MIT OR Apache-2.0, and for `ryu-js` Apache-2.0 OR BSL-1.0. All fit ADR-013.
- RocksDB and Oxigraph's HTTP client are not in the feature-on tree. The default tree and both binding trees contain no `oxigraph` or `spargebra`.

| Clean release build of `lattice.exe` | Time | Size |
|---|---|---|
| Default | 55 s | 7,854,080 bytes |
| `--features sparql` | 71 s | 11,576,832 bytes (+47%) |

Each time is one run on the development machine with crates already downloaded.

## Checks run

All commands ran on Windows 11 with Cargo `1.95.0` / Rust `1.95.0`.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked -p lattice-ontology --all-targets -- -D warnings` | Passed |
| `cargo clippy --locked -p lattice-ontology --all-targets --features sparql -- -D warnings` | Passed |
| `cargo clippy --locked -p lattice-ontology --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --locked -p lattice-ontology` | Passed (123 library unit tests, the integration suites, 7 MCP tests, and 1 feature-off SPARQL test; 0 failed; 6 existing tests ignored) |
| `cargo test --locked -p lattice-ontology --features sparql` | Passed (133 library unit tests, including 10 for SPARQL, the integration suites, the same 7 MCP tests, and 9 SPARQL CLI tests; 0 failed; 6 existing tests ignored) |
| `cargo build --release --locked -p lattice-ontology --bin lattice --features sparql` | Passed |
| `cargo metadata --locked --format-version 1`, in the root and in both binding folders | Passed |
| `python scripts/test_local.py` | Passed (feature-off core tests, CLI smoke checks, competency questions, reference-plugin tests, and six golden exports) |
| `git diff --check` | Passed |

## Limits and follow-ups

- Results describe the exported schema, not full OWL semantics. The export leaves out what OWL cannot represent ([export-formats.md](export-formats.md)), there is no reasoner, and JSONL records are not queried. For example, `Employee` is not reported as a subclass of `Thing` when the link passes through `Agent`.
- Memory is not capped. An 840-byte query that doubles a string 25 times builds a 512 MiB string and succeeds in about 2 seconds. A few more doublings can exhaust memory before the deadline, and the process then aborts without output.
- No network access was checked by construction and by refusal tests: the HTTP client is not compiled, and every form that names a remote source is refused. No packet capture was made.
- In a library host, the worker thread can keep running for a while after a time limit error. The command-line process simply exits.
- Oxigraph also parses a few forms outside SPARQL 1.1, such as `LATERAL`. They are read-only and follow the same limits, but they are not tested or supported.
- Only Windows was built and tested. CI remains Windows-only and has no feature-on job. Feature-on artifacts, bindings, MCP exposure, and registry publication need a separate owner decision.
