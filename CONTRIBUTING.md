# Contributing to Lattice

Lattice is a Rust project for designing and using ontologies. Contributions to code, documentation, examples, and issue reports are welcome.

## Get started

Install a current stable Rust toolchain and Python 3, then clone the repository and run `python scripts/test_local.py` from the root. This checks the Rust workspace and examples. See [installation and distribution](docs/10-install-and-distribution.md) for the Python and Node bindings.

Pick an open issue or describe the change in a new issue. Keep changes focused, follow the existing style, and update documentation when behavior changes. For a bug, include a regression test where practical.

Before opening a pull request, run `cargo fmt --all -- --check` and the checks relevant to your changes. Describe the problem, your approach, and how you verified it. The CI workflow runs on Windows. Contributions are licensed under the [MIT license](LICENSE).

For security issues, use GitHub's private vulnerability reporting if enabled. Do not post credentials or an exploit in a public issue.
