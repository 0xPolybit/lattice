# 28 · Phase 05 · Release readiness

Phase 04 delivered the optional SQLite, plugin and SPARQL extensions. Phase 05 prepares the default Lattice distribution for a first public release. The existing shop example is the shared install smoke test.

## Work and acceptance

1. Add a repeatable Windows x64 rehearsal that installs the Rust CLI into a temporary prefix, builds and installs a Python wheel into a fresh environment, and installs local npm tarballs into a separate consumer. Confirm the installed commands report the shared version and validate the shop, and both bindings can open it. Inspect package licences and use a real Windows native module in the npm tarball.
2. Add Windows CI coverage for the rehearsal and enforce dependency licence and advisory checks across the Rust core and both binding lockfiles.
3. Prepare the first release changelog and connect the install guide, rehearsal, and launch checklist. Review the existing tooling for duplication before adding release machinery.

## Public release gates

The rehearsal covers the Windows host and uses local artifacts. The first public release still needs real builds and install checks for the other planned targets, registry setup and install checks, trademark clearance, and a private security reporting contact. The owner makes the release decision. Follow the [launch checklist](13-roadmap-and-decisions.md#4--launch-checklist) and the [Node release guide](../bindings/node/RELEASING.md) for publication.

## Verification and deletion review

The Windows x64 rehearsal passed with Rust 1.95.0, Python 3.14.6, and Node 24.20.0. Phase 05 updated the yanked Serde and `pin-project-lite` pins and upgraded the JSON parser, bundled SQLite, and Oxigraph dependencies in response to RustSec findings. The local `cargo deny` run passed advisories and licences on the core, Python and Node graphs with all features enabled. Run the Release readiness workflow on the release commit to record fresh results against the current advisory database.

The existing source CI and npm publication guard still serve their documented use cases. The rehearsal reuses the version checker, the installed CLI behavior, the shop example, and the npm platform guard. The manual dependency job uses one tool for advisories and licences, replacing the previous plan for two overlapping RustSec checks.
