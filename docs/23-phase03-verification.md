# 23 · Phase 03 verification record

> **Status:** verification record · 2026-12-16 · PR [#4](https://github.com/0xPolybit/lattice/pull/4) at commit `f680466` · [GitHub Actions run 49846639557](https://github.com/0xPolybit/lattice/actions/runs/49846639557)

## Remote CI

The GitHub Actions CI run for [PR #4](https://github.com/0xPolybit/lattice/pull/4) at head commit `f680466` completed with all 17 checks passing on Linux, macOS, and Windows:

- `core` on Linux, macOS, and Windows, running `python scripts/test_local.py --ci-core` including the offline package-sharing checks.
- Python binding matrix on Linux, macOS, and Windows with Python 3.10 and 3.14.
- Node binding matrix on Linux, macOS, and Windows with Node 20.17 and 24.
- Website build.
- GitGuardian.

Two macOS jobs needed reruns because of runner capacity before passing; no code failure remained.

This run records the workflow state at commit `f680466`. The current CI workflow gate runs on Windows only (`windows-latest`); Linux and macOS CI checks are deferred to be added later.

## Local verification across slices

Local checks run across the Phase 03 slices included:

- `python scripts/test_local.py` — the Rust test suite, shop CLI and golden exports, and example competency questions.
- `python scripts/test_local.py --ci-core` — the full core mode, including ignored interoperability tests, the version guard, Clippy, formatting, a clean Cargo install, and `scripts/test_packages.py`.
- `python scripts/test_packages.py` — the standalone offline package-sharing runner for the Python and npm fixture packages, their package-to-package dependency, changed installed ontology and mappings detection, a clean CI-style clone, and the three-clone Git-sharing simulation. It installs local snapshots only into temporary isolated environments and requires no network or registry access.
- The Rust commands invoked by those modes: `cargo test --locked -p lattice-ontology`, `cargo clippy --locked -p lattice-ontology --all-targets -- -D warnings`, and `cargo fmt -p lattice-ontology -- --check`.

The MCP read-only tests and the package import, lock, and CLI tests are part of the Rust test suite; see [20](20-mcp-server.md) and [21](21-packages.md).

## Boundaries and intentional exclusions

- The three-clone package-sharing check is an **automated local simulation** of three team members sharing a package through Git. It is not a human team study, and it is not registry publication.
- Registry publication remains owner-gated, and packages remain unpublished. Registry install checks are not claimed.
- External reasoner execution is not implemented. The manual OWL export workflow is documented only in [22](22-external-reasoner.md), with no embedded reasoner, reasoner subprocess, new dependency, or claimed reasoner run.
- Declarative metrics and actions remain untriggered and unimplemented, with no syntax or runtime (ADR-020 in [14](14-decisions.md)).
- Plugins, SPARQL, SQLite, and the `lattice graph` command remain untriggered or out of scope; no code was introduced for them in Phase 03.
- This record changes no runtime code, tests, dependencies, or workflow files.
