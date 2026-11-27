# 15 · References and verification log

> **Status:** draft v0.2 (2026-11-28). Every licence, version, star count, and registry result below was checked on that date. Re-check before any release, since these change.

This file lists the sources behind the blueprint, the third-party technologies it names, the registry names it considered, and the verification method. Claims in other documents cite the source tags used here.

## 15.1 Sources (S1–S10)

| Tag | Title | URL | Date | Licence | How it was reviewed |
|---|---|---|---|---|---|
| S1 | NVIDIA Auto Ontology | github.com/NVIDIA/auto-ontology | updated 2026-11-27 | Apache-2.0 | Complete README. Code not run. |
| S2 | Ontexus | github.com/jingw2/ontexus | updated 2026-11-27 | PolyForm Noncommercial 1.0.0 (the LICENSE file; GitHub shows "Other") | Complete README and the LICENSE file. Code not run. |
| S3 | Helix Foundry | github.com/HelixDB/helix-foundry | updated 2026-11-27 | Apache-2.0 | Complete README, and a read of its `AGENTS.md` through the GitHub API. Code not run. |
| S4 | *Fortunate Recall*, arXiv:2609.10413v1 | arxiv.org/html/2609.10413v1 | 2026-09-09 | arXiv perpetual non-exclusive licence | Full HTML text, checked against specific claims |
| S5 | *APEX-MEM*, arXiv:2604.14362v1 | arxiv.org/html/2604.14362v1 | 2026-04-15 | CC BY-NC-SA 4.0 | Full HTML text, checked against specific claims |
| S6 | *Ontology-Grounded Project Memory for Coding Agents* (MOOSEDev), arXiv:2608.13662v1 | arxiv.org/html/2608.13662v1 | 2026-08-13 | arXiv perpetual non-exclusive licence | Full HTML text, checked against specific claims |
| S7 | *Selective Forgetting*, arXiv:2608.28978v1 | arxiv.org/html/2608.28978v1 | 2026-08-29 | CC BY 4.0 | Full HTML text, checked against specific claims |
| S8 | *A Grounded Memory System For Smart Personal Assistants*, arXiv:2505.06328v1 | arxiv.org/html/2505.06328v1 | 2025-05-09 | CC BY 4.0 | Full HTML text, checked against specific claims |
| S9 | *MemOS*, arXiv:2507.03724 (v4) | arxiv.org/html/2507.03724 | 2025-07-04 | CC BY 4.0 | Full HTML text, checked against specific claims |
| S10 | *MeMo: Memory as a Model*, arXiv:2605.15156 (v2) | arxiv.org/html/2605.15156 | 2026-05-14 | CC BY 4.0 | Full HTML text, checked against specific claims |

**Repository artefacts** referenced by the sources, checked through the GitHub API on 2026-11-28:

- `Trivyn/moosedev` (S6's artefact): Apache-2.0, Rust. Its MOOSE engine is proprietary.
- `MemTensor/MemOS` (S9's artefact): Apache-2.0, primary language TypeScript.
- `skhanzad/Selective-Amnesia` (S7's code): no licence.

**What the checks confirmed**, in brief:

- S4's statement that human validation has not yet been run, and its "retraction is not deletion" argument, both appear verbatim in the paper.
- S6's per-task breakdown matches the paper's table. Its baselines are mem0 and a flat document search. mem0 held 553 memories built from the same material, against 835 typed records.
- S7's persistent-graph numbers (F1 0.292 to 0.293; judged accuracy 0.300 to 0.284) agree with its abstract, and its interference explanation appears in the paper.
- S8 uses PageRank for expansion, as the blueprint states.
- S9 lists five lifecycle states in one section and four in another.
- S10's synthesis has five stages, and its merge result is a 33% compute saving, with accuracy losses of 11.0 and 19.1 points.
- S5's Table 10 gives a mean of 81,604 tokens per query. The figure of about 30,000 tokens cited in one draft could not be found in the text reviewed, and it is not used.

**Access limits.** Parts of several papers were read only as summaries, through a page-reading tool. A claim that rests only on a summary is marked unverified in the blueprint. The source-analysis drafts reported this for S4, S5, S7, S9, and S10, and it is recorded here so that it is not hidden.

## 15.2 Technologies named in the blueprint

Each row records the licence and maturity signal that was verified. "Risk" notes what must be checked before adoption.

| Component | Role | Project, and verified signal | Licence (verified) | Risk or note |
|---|---|---|---|---|
| SQLite (`rusqlite`) | Embedded ledger | `rusqlite/rusqlite`: 4.5k stars; crate 0.43.0 | MIT (repository). Bundled SQLite is public domain. | None beyond normal review |
| PostgreSQL (`sqlx`) | Server ledger | `launchbadge/sqlx`: 17.8k stars; crate 0.9.1 | Apache-2.0 | None beyond normal review |
| redb | Evaluated embedded alternative | `cberner/redb`: 5.0k stars | Apache-2.0 | Phase 0 candidate only |
| Oxigraph | SPARQL projection | `oxigraph/oxigraph`: 2.1k stars; crate 0.5.13. The README documents SPARQL 1.1 Protocol and Graph Store Protocol. | Apache-2.0 or MIT | The README does not describe RDF-star, RDF 1.2, SHACL, or OWL reasoning. |
| oxrdf, oxttl, oxrdfio | RDF model and parsers | Oxigraph crates: 0.3.5, 0.2.5, 0.2.7 | Dual, as the Oxigraph repository | None |
| rudof | SHACL and ShEx in Rust | `rudof-project/rudof`: 141 stars; crate 0.1.12 | MIT or Apache-2.0 (crate) | Early stage. Test it against Lattice's shapes before pinning. |
| OWL 2 RL | Deterministic entailment | No mature Rust engine identified. Built on the finite W3C RL rule set, or taken from `ascent`. | n/a | Phase 0 spike |
| `ascent` | Datalog engine for RL materialization | Crate 0.8.1; source `github.com/s-arash/ascent` | MIT (crate) | Confirm fit with the RL rule set in the spike |
| Cedar (`cedar-policy`) | Authorization | `cedar-policy/cedar`: 1.9k stars; crate 4.15.0 | Apache-2.0 | None beyond normal review |
| Tantivy | Full-text index | `quickwit-oss/tantivy`: 16.5k stars | MIT | None |
| usearch | Approximate vector index, if needed | `unum-cloud/usearch`: 4.4k stars; crate 2.26.6 | Apache-2.0 | Maintenance to be verified before use |
| hnsw_rs | Approximate vector index, alternative | Crate 0.3.5 | MIT or Apache-2.0 | Benchmark before pinning |
| pgvector | Vector search on PostgreSQL | `pgvector/pgvector`: 23.8k stars | PostgreSQL License (from the LICENSE file) | Server profile only |
| LanceDB | Vector option, to evaluate | `lancedb/lancedb`: 12.0k stars | Apache-2.0 | Evaluate against usearch |
| pdfium-render | PDF text and layout | `ajrcarey/pdfium-render`: 732 stars; crate 0.9.6 | MIT or Apache-2.0 (crate) | **The PDFium native library's licence and binary distribution are to be checked before release.** The repository's own licence file is shown as "Other" on GitHub. |
| Tesseract | OCR sidecar | `tesseract-ocr/tesseract`: 77.7k stars; C++ | Apache-2.0 | Native dependency. Runs in a sandboxed worker. |
| Apache Tika | Optional parsing sidecar | `apache/tika`: 4.2k stars; Java | Apache-2.0 | Needs a JVM. Never in the default build. |
| calamine | Spreadsheets | `tafia/calamine`: 2.5k stars; crate 0.38.0 | MIT | None |
| pulldown-cmark | Markdown | `pulldown-cmark/pulldown-cmark`: 2.8k stars; crate 0.13.6 | MIT | None |
| html5ever, scraper | HTML | Not checked through a tool | To confirm | Confirm before adoption |
| quick-xml | DOCX and PPTX XML | Not checked through a tool | To confirm | Confirm before adoption |
| gitoxide (`gix`) | Git history | `GitoxideLabs/gitoxide`: 12.2k stars; crate 0.91.0 | Apache-2.0 | None |
| tree-sitter | Code structure | `tree-sitter/tree-sitter`: 27.6k stars | MIT | One grammar per language |
| ort | ONNX Runtime bindings, for local models and PII | Crate exists; version not confirmed | To confirm | Confirm before adoption |
| oci-client | OCI registry client | Crate 0.18.0 | To confirm | Confirm licence and maintenance |
| PyO3 | Python bindings | `PyO3/pyo3`: 16.4k stars | Apache-2.0 | None |
| maturin | Python packaging | `PyO3/maturin`: 5.9k stars | Apache-2.0 | None |
| napi-rs | Node native addon | `napi-rs/napi-rs`: 8.1k stars | MIT (the LICENSE file; GitHub shows no recognized licence) | Check the file at each adoption |
| wasm-bindgen | Browser bindings | `rustwasm/wasm-bindgen`: 9.2k stars | Apache-2.0 | Reduced browser build only |
| axum | HTTP server | `tokio-rs/axum`: 28.0k stars | MIT | None |
| tonic | gRPC server | `hyperium/tonic`: 12.6k stars | MIT | None |
| clap | CLI | `clap-rs/clap`: 16.9k stars | Apache-2.0 | None |
| rmcp | MCP server | Crate 3.12.0 | Apache-2.0 (crate) | The official repository is mid-transition from MIT to Apache-2.0. Check the manifest at adoption. |
| cargo-deny | Licence and advisory gate | `EmbarkStudios/cargo-deny`: 2.5k stars | Apache-2.0 | Used in CI |
| cargo-audit, cargo-vet | Supply-chain checks | Not checked through a tool | To confirm | Used in CI |
| horned-owl | OWL model in Rust | `phillord/horned-owl`: 113 stars | LGPL-3.0 | **Excluded from the core** ([ADR-013](14-decision-records.md)) |
| Openllet | Full-DL reasoner, optional sidecar | `Galigator/openllet`; Java | Its LICENSE.txt refers to AGPL-3.0 terms | **Never bundled** ([ADR-008](14-decision-records.md)) |
| HermiT | Full-DL reasoner, alternative | Not checked | Not checked | Check before naming it in any release |
| sophia_rs | RDF toolkit, alternative | `pchampin/sophia_rs`: 334 stars | Apache-2.0 | Candidate alternative to Oxigraph's RDF model |
| HelixDB core | Possible future backend | `HelixDB/helix-db`: 6.3k stars; Rust; described as an OLTP graph database with native vector and full-text search, built on object storage | Apache-2.0 | Evaluate under the same conformance suite. Not a dependency. |

## 15.3 Registry names

A 404 means no package with that name existed at the check. It does not reserve the name.

| Name | crates.io | PyPI | npm | Note |
|---|---|---|---|---|
| `lattice` | taken | taken | taken | Unavailable on all three |
| `lattice-core` | taken (0.1.0) | not checked | `@lattice/core` taken (reported in one draft; not checked independently) | Unavailable on crates.io |
| `lattice-model`, `lattice-api`, `lattice-store`, `lattice-cli` | free | not applicable | not applicable | Free on crates.io |
| `lattice-ontology` | free | free | free | Free on all three. Candidate for the distributed packages. |
| `latticedb` | free | taken | free | Mixed |

Reserving a name means publishing under it. That is an outward-facing action, and it waits for the naming decision ([13](13-roadmap-risks-and-open-questions.md), section 13.7).

## 15.4 Method

- **Repositories.** Metadata came from the GitHub API through the GitHub CLI. Licence files were read directly, where GitHub's detection failed or was ambiguous.
- **Papers.** Full HTML text was read through a page-reading tool, and then searched with exact-phrase queries for each claim the blueprint uses. Quotations are verbatim. Numbers are copied from the source and tagged as reported, because they were not reproduced.
- **Crates.** The public crates.io API gave the versions and the licence fields.
- **Registries.** The public PyPI and npm endpoints gave name availability.
- **Code.** No code from any listed repository was run. Nothing was benchmarked.
