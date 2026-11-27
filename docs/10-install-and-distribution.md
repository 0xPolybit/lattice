# 10 · Install and distribution

> **Status:** draft v1 (2026-11-28) · blueprint only · decisions: ADR-005, ADR-013, ADR-015

The goal is one command for each way people already install software. Everything here is a plan, to be built and tested in Phase 0.

## Install routes

| Route | Command | What it needs | Phase |
|---|---|---|---|
| Python | `pip install lattice-ontology` · `uv tool install lattice-ontology` · `pipx install lattice-ontology` | Python 3.10 or later | 0 |
| npm | `npm install -g lattice-ontology` · `npx lattice-ontology --help` | Node 20 or later | 0 |
| Cargo | `cargo install lattice-ontology` | A current stable Rust toolchain | 0 |
| Source | The commands in the next section | Rust, and Python or Node for the bindings | 0 |
| Container | Planned for later | Docker | not in version 1 |

Each route installs the same command, `lattice`. The Python and Node packages also install a library for code.

The library packages are named:

- `lattice_ontology` in Python, installed as `lattice-ontology`;
- `lattice-ontology` in Node;
- `lattice-ontology` in Rust, from crates.io.

## Building from source

```bash
git clone https://github.com/<owner>/lattice.git
cd lattice

# the command line
cargo install --path crates/lattice-ontology

# the Python library and command
pip install ./bindings/python

# the Node library and command
npm install ./bindings/node
```

The Python and Node builds compile the Rust core, so they need a Rust toolchain. Building from source takes several minutes the first time.

## Platforms

| Platform | Python wheels | Node binaries | Source build |
|---|---|---|---|
| Linux x86_64 (glibc) | yes | yes | yes |
| Linux x86_64 (musl, e.g. Alpine) | yes | yes | yes |
| Linux aarch64 | yes | yes | yes |
| macOS, Apple Silicon and Intel | yes (universal) | yes | yes |
| Windows x64 | yes | yes | yes, with the MSVC build tools |

Python gets one compiled package per platform that works with every Python version from 3.10 upward. Node gets a small loader package, plus one prebuilt binary package per platform. The loader installs the right one automatically. A source build is needed only where no prebuilt binary exists.

## Versions

The same version number is used on PyPI, npm, and crates.io. A release is one event, not three separate ones. Breaking changes follow the rules in [06](06-packages-and-networks.md).

## Release pipeline

1. Continuous integration builds every platform and runs the tests on each.
2. The cross-language example tests run in Rust, Python, and Node, and their outputs must match.
3. Packages are published with trusted publishing on PyPI, provenance on npm, and a scoped token on crates.io.
4. Each release attaches checksums and signatures, which users can verify.
5. The changelog lists every user-visible change.

## Names

These were checked on 2026-11-28 ([15](15-references.md)). The owner has decided on the project name and the package names ([14](14-decisions.md), ADR-014). A name is reserved by publishing the first release, not before. A trademark search for "Lattice" comes before launch ([13](13-roadmap-and-decisions.md), section 4).

| Registry | `lattice` | `lattice-ontology` |
|---|---|---|
| PyPI | taken | free |
| npm | taken | free |
| crates.io | taken | free |

The project is Lattice. The packages are `lattice-ontology` and the Python import is `lattice_ontology`. The bare name `lattice` is taken on all three registries, so it cannot be used for any package.

## Upgrading

| Route | Command |
|---|---|
| Python | `pip install -U lattice-ontology` |
| npm | `npm update -g lattice-ontology` |
| Cargo | `cargo install lattice-ontology --force` |

After an upgrade, `lattice doctor` checks that the command and the libraries agree on their version.

## Known constraints

- The first source build takes several minutes, because the Rust compiler is slow.
- Windows source builds need the Microsoft C++ build tools.
- Node's prebuilt binaries are the most likely point of failure on unusual platforms. The fallback is a source build.
- The Python package bundles the command line, so `pip uninstall` removes both.
