# 10 · Install and distribution

> **Status:** Phase 0 source-build paths are implemented; registry packages and prebuilt releases are not published. Distribution and release details below are plans. Decisions: ADR-005, ADR-013, ADR-015.

The goal is one command for each way people already install software. The checkout builds the Rust command and the Python and Node bindings from source. Registry installation and prebuilt artifacts remain release work.

## Current build coverage

The CI workflow currently builds from source on Windows only (`windows-latest`). It covers Python 3.10 and 3.14, and Node 20.17 and 24. Linux and macOS CI checks are deferred to be added later; source support remains cross-platform. The workflow does not install packages from registries or publish release artifacts. See the [roadmap status](13-roadmap-and-decisions.md#current-phase-0-status) for the outstanding CI and manual checks.

## Install routes

| Route | Registry install (after release) | What it needs | Phase 0 status |
|---|---|---|---|
| Python | `pip install lattice-ontology` · `uv tool install lattice-ontology` · `pipx install lattice-ontology` | Python 3.10 or later | Not published; source build is available |
| npm | `npm install -g lattice-ontology` · `npx lattice-ontology --help` | Node 20.17 or later | Not published; source build is available |
| Cargo | `cargo install lattice-ontology` | A current stable Rust toolchain | Crate is marked `publish = false`; install from source for now |
| Source | The commands in the next section | Rust, and Python or Node for the bindings | Available from a clone |
| Container | Planned for later | Docker | Not planned for version 1 |

Each route installs the same command, `lattice`. The Python and Node packages also install a library for code. The same command also runs the read-only stdio MCP server with `lattice mcp` in a project folder; no separate server, package, port, or account is installed. Host configuration is in [20](20-mcp-server.md).

The library packages are named:

- `lattice_ontology` in Python, installed as `lattice-ontology`;
- `lattice-ontology` in Node;
- `lattice-ontology` in Rust, from crates.io.

## Windows x64 release installer

Once the matching GitHub release is public, run this in PowerShell to install the CLI for your user account.

```powershell
& ([scriptblock]::Create((Invoke-RestMethod 'https://raw.githubusercontent.com/0xPolybit/lattice/v0.1.0/scripts/install-windows.ps1'))) -Version v0.1.0
```

The versioned command downloads the ZIP and its SHA-256 checksum from the same release. It verifies the archive and CLI version before copying the executable into your local app data and adding its directory to your user PATH. You can inspect the [installer source](../scripts/install-windows.ps1) or download and verify the ZIP manually from [GitHub Releases](https://github.com/0xPolybit/lattice/releases). Until the first release is public, use the source build below.

A matching version tag builds and tests the archive, then creates a draft GitHub release with the changelog. The owner can review the draft and publish it after the launch gates are met. See the [release workflow](../.github/workflows/windows-cli-release.yml).

## Building from source

```bash
git clone https://github.com/0xPolybit/lattice.git
cd lattice

# the command line
cargo install --path crates/lattice-ontology --locked

# the Python library and command
python -m pip install ./bindings/python

# build the Node library and command
cd bindings/node
npm ci
npm run build
```

The Python and Node builds compile the Rust core, so they need a Rust toolchain. To use the Node binding in another project, install the local package from that project's directory with `npm install /path/to/lattice/bindings/node`. Building from source takes several minutes the first time.

## Planned release artifacts and platforms

No registry artifacts are published yet. The Node release plan lists five prebuilt targets in [its release guide](../bindings/node/RELEASING.md): Windows x64 (MSVC), macOS x64 and arm64, and Linux x64 and arm64 (glibc). It does not include musl Linux such as Alpine. The release guide records the remaining build and publishing steps.

The Python CI job validates source builds on Windows with Python 3.10 and 3.14; Linux and macOS Python CI checks are deferred to be added later. A published Python wheel matrix and release artifacts have not been produced yet. Node's loader and platform package manifests are in the repository, but real native artifacts for all five targets have not been built and published.

## Versions

The same version number is used on PyPI, npm, and crates.io. A release is one event, not three separate ones. Breaking changes follow the rules in [06](06-packages-and-networks.md).

## Release pipeline

On Windows x64 with MSVC Rust, Python, and Node installed, run `python scripts/test_release.py` from the repository root. It installs a Rust CLI, a freshly built Python wheel, and two local npm tarballs in temporary consumers. It checks licence files and runs the installed commands and bindings against the shop example. The Node check uses a real Windows module and the platform release guard. The root release guard still requires all five native artifacts.

The **Release readiness** workflow runs on pull requests that change package metadata, lockfiles, or release checks. It can also run on demand. Its dependency job uses `cargo deny` to check RustSec advisories and licences across the three manifests with all features enabled. Both jobs use Windows. See the [Phase 05 plan](28-release-readiness.md) for the scope and the [changelog](../CHANGELOG.md) for user-visible changes.

1. Run the on-demand [five-target artifact rehearsal](28-release-readiness.md#cross-platform-artifact-rehearsal) and verify the build and install results for the intended release commit.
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

ADR-015 calls for the command and all three packages to use one version. CI runs [the version check](../scripts/check_versions.py) against the Cargo, Python, Node, lockfile, and Node platform-package manifests. Registry upgrades will be available after publication.

## Known constraints

- The first source build takes several minutes, because the Rust compiler is slow.
- Windows source builds need the Microsoft C++ build tools.
- The planned Node binaries cover five targets; musl Linux and other unlisted platforms need a source build, if supported by the toolchain.
- The Python package bundles the command line, so `pip uninstall` removes both.
