# 15 · References and verification

> **Status:** draft v1.1 (2026-12-05). Dates appear in the relevant rows. The research inventory was checked on 2026-11-28; implementation dependency versions and licences reflect the current lockfiles and Cargo metadata. Re-check before any release, since these change.

The enterprise-era references are kept in [later/enterprise-v0.2/15-references.md](later/enterprise-v0.2/15-references.md).

## Tools compared in the landscape

| Tool | Repository | Licence (verified) | Stars | Last update (verified) | Note |
|---|---|---|---|---|---|
| LinkML | `linkml/linkml` | Apache-2.0 | 709 | 2026-11-27 | About thirty generator modules in its source tree, including OWL, SHACL, ShEx, Python, Java, Go, GraphQL, Protocol Buffers, SQL, OpenAPI, documentation, JSON-LD, RDF, and SPARQL |
| Protégé | `protegeproject/protege` | BSD-style licence, Stanford (from `license.txt`) | 1,661 | 2026-11-27 | Java desktop editor |
| rdflib | `RDFLib/rdflib` | BSD-3-Clause | 2,569 | 2026-11-26 | Python RDF library |
| pySHACL | `RDFLib/pySHACL` | Apache-2.0 | 376 | 2026-11-25 | Python SHACL validator, for testing our exports |
| owlready2 | `pwin/owlready2` | LGPL-3.0 | 222 | 2026-11-27 | Not used, because of the licence |
| NVIDIA Auto Ontology [S1] | `NVIDIA/auto-ontology` | Apache-2.0 | 15,413 | 2026-11-27 | See [02](02-landscape.md) |
| HelixDB Foundry [S3] | `HelixDB/helix-foundry` | Apache-2.0 | 2,202 | 2026-11-27 | See [02](02-landscape.md) |
| Ontexus [S2] | `jingw2/ontexus` | PolyForm Noncommercial 1.0.0 (from the LICENSE file; GitHub shows "Other") | 606 | 2026-11-27 | No code reused |
| Open Ontologies | `fabio-rovai/open-ontologies` | MIT (verified from LICENSE) | not rechecked | source checked 2026-12-10, version 2.1.0 | Rust RDF/OWL engine; possible external reasoner. See [17](17-ontology-research-and-product-direction.md) |
| Palantir Foundry + AIP | [Official Ontology docs](https://www.palantir.com/docs/foundry/ontology/overview/) | Proprietary platform | n/a | docs checked 2026-12-10 | Operational ontology, AIP, OSDK and SuperRepo; see [17](17-ontology-research-and-product-direction.md) |

## Libraries and parsers (crates.io)

| Crate | Version | Licence (verified) | Status | Use in Lattice |
|---|---|---|---|---|
| `serde_yaml` | 0.9.34+deprecated | not reviewed | Deprecated. Last update 2024-03-25. Repository archived. | Not used |
| `serde_yml` | 0.0.13 | not reviewed | Pre-1.0 fork, last update 2026-05-27 | Not used |
| `saphyr` | 0.4.1 | MIT OR Apache-2.0 | Updated 2026-11-25 | Parser project. The reader uses its event parser, below ([14](14-decisions.md), ADR-011) |
| `saphyr-parser` | 0.4.1 | MIT OR Apache-2.0 | Updated 2026-11-25 | Event parser used by the schema reader (ADR-011) |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | Transitive, compile-time only (through `thiserror` in `saphyr-parser`) | Unicode-3.0 added to ADR-013's list on 2026-11-28 (ADR-011) |
| `regex` | 1.13.2 | MIT OR Apache-2.0 | Maintained | Checks `pattern` values and version strings (docs/04) |
| `yaml-rust2` | 0.13.2 | MIT OR Apache-2.0 | Updated 2026-11-21 | Not chosen. Fails a required check: a NUL byte silently truncates the file (ADR-011) |
| `clap` | 4.6.10 | MIT OR Apache-2.0 | Maintained | Command line |
| `rusqlite` | 0.37.0 with bundled `libsqlite3-sys` 0.35.0 (SQLite) | MIT | Maintained; verified in the offline build cache | Optional, off-by-default Cargo feature `sqlite` dependency for the derived query accelerator only (ADR-021); not compiled by default or in bindings; JSONL stays authoritative |
| `oxttl` | 0.2.5 | MIT OR Apache-2.0 | Maintained | Reads the OWL export back in the tests. The writer is hand-written, because the serializer cannot write RDF lists. |
| `oxrdf` | 0.3.5 | MIT OR Apache-2.0 | Maintained | Terms and triples for the OWL export tests; also the RDF model used by Oxigraph 0.5.13 in the optional `sparql` feature |
| `oxigraph` | 0.5.13 | MIT OR Apache-2.0 | Maintained; pinned for compatibility with the existing `oxrdf` 0.3.5 tree | Optional, off-by-default Cargo feature `sparql` dependency with `default-features = false` (no RocksDB, no HTTP client) for local in-memory read-only `SELECT`/`ASK` over the OWL/Turtle export projection only (ADR-023); not compiled by default or in bindings |
| `spargebra` | 0.4.8 | MIT OR Apache-2.0 | Maintained; the parser crate Oxigraph 0.5.13 uses | Optional direct dependency of the `sparql` feature for pre-execution AST refusal of update/network/custom-function forms; already in Oxigraph's transitive tree (ADR-023). All 34 added lockfile crates were audited as permissive in ADR-023 and [27](27-phase04-sparql-verification.md). |
| `ureq` | 2.12.1 | MIT OR Apache-2.0 | Locked 2026-12-05 | Blocking model-provider requests |
| `webpki-roots` | 0.26.11 and 1.0.12 | [CDLA-Permissive-2.0](https://cdla.dev/permissive-2-0/) | Locked 2026-12-05 | HTTPS certificate roots used by `ureq`; 1.0.12 is a dependency of 0.26.11 |
| `url` | 2.5.9 | MIT OR Apache-2.0 | Locked 2026-12-05 | Safely parses model-provider endpoints |
| `zip` | 9.9.0 | MIT | Locked 2026-12-05 | Reads ChatGPT and Slack JSON exports without extracting archive entries |
| `blake3` | 1.8.9 | Apache-2.0 option available | Locked 2026-12-05 | Content-addresses local model-response cache entries |

## Bindings and tools

| Project | Repository | Licence (verified) | Stars | Use |
|---|---|---|---|---|
| PyO3 | `PyO3/pyo3` | Apache-2.0 | 16,391 | Python binding |
| maturin | `PyO3/maturin` | Apache-2.0 | 5,934 | Python packaging |
| napi-rs | `napi-rs/napi-rs` | MIT (from the LICENSE file; GitHub shows no recognized licence) | 8,072 | Node binding |
| Oxigraph | `oxigraph/oxigraph` | Apache-2.0 or MIT | 2,069 | Optional off-by-default `sparql` feature dependency (`oxigraph` 0.5.13, `default-features = false`) for the local read-only query over the OWL export projection only (ADR-023); not a default dependency ([18](18-development-plan.md)) |
| cargo-deny | `EmbarkStudios/cargo-deny` | Apache-2.0 | 2,511 | Licence and RustSec advisory checks in the Release readiness workflow |

## Names (checked 2026-11-28)

A 404 means no package with that name existed at the check. It does not reserve the name. The owner has decided to use `lattice-ontology`, and the name is reserved by publishing the first release.

| Name | crates.io | PyPI | npm |
|---|---|---|---|
| `lattice` | taken | taken | taken |
| `lattice-core` | taken (0.1.0) | not checked | `@lattice/core` reported taken, not checked independently |
| `lattice-ontology` | free | free | free |
| `latticedb` | free | taken | free |

## Research sources (S1–S10)

The research sources are summarized in [02](02-landscape.md). The memory papers were checked in their full HTML text, and several specific claims were confirmed in that text:

- S4's statement that human validation had not been run, and its "retraction is not deletion" argument.
- S6's per-task figures and its three baselines.
- S7's persistent-graph numbers, and its explanation based on interference.
- S8's use of PageRank for expansion.
- S9's inconsistent list of lifecycle states.
- S10's synthesis stages and its 33% compute saving.
- S5's Table 10 figure of 81,604 tokens per query. A figure of about 30,000 tokens, cited in one draft, could not be confirmed, and it is not used.

Where a claim rested only on a summary from a page-reading tool, the blueprint does not rely on it.

## Method

- **Repositories and licences:** the GitHub API, through the GitHub CLI, and the repository's own licence file where detection failed.
- **Crates:** the crates.io API for versions, update dates, and licence fields.
- **Names:** the public PyPI and npm endpoints, and the crates.io API.
- **Papers:** full HTML text, searched for the exact claims the blueprint uses. Quotations are verbatim.
- **Code:** nothing from any listed repository was run, and nothing was benchmarked.
