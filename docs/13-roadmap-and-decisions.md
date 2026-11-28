# 13 · Roadmap and decisions

> **Status:** draft v1.1 (2026-11-28) · owner decisions applied · blueprint only

## 1 · Decisions made

On 2026-11-28 the project owner agreed with the recommendation on each of the five open questions. These decisions are now part of the blueprint.

| Question | Decision | What it changes |
|---|---|---|
| Name and packages | The project is **Lattice**. The packages are `lattice-ontology` on PyPI, npm, and crates.io. The Python import is `lattice_ontology`, and the command is `lattice`. | Package names throughout ([10](10-install-and-distribution.md)). Names are reserved by publishing the first release. A trademark search is a launch step (section 4). |
| Schema language | Lattice has its own simple YAML language ([04](04-schema-language.md)). A LinkML export is planned for Phase 4. | No LinkML dependency in version 1. The export is a later feature. |
| First audience | **1. App developers**, including people who publish packages for them. **2. Domain experts.** **3. Small teams.** Enterprise is deferred. | The order of work in section 3, and the examples in [12](12-examples.md). |
| Licence | Keep **MIT**, as in the repository's `LICENSE` file. Dependencies stay permissive: MIT, Apache-2.0, BSD, ISC, or Unicode-3.0. | [11](11-security-and-privacy.md) and ADR-013 |
| AI drafting | **Off by default.** Local models come first, and Ollama is the recommended option. A hosted model needs consent on every run. | [08](08-ai-drafting.md) and ADR-006 |

## 2 · Who it is for, phase by phase

| Phase | Main audience | What they can do |
|---|---|---|
| 0 | App developers | Install, check, and export a model. Use it from Python or Node. |
| 1 | App developers | Store, import, and query records. |
| 2 | Domain experts, with developers' help | Draft from documents, and review the draft. |
| 3 | Small teams | Share models as packages, and check them in continuous integration. |
| 4 | Everyone | Plugins, an SQLite option, and the LinkML export. |

Enterprise features remain deferred ([later/](later/README.md)).

## 3 · Phases

Each phase ends when its exit criteria pass, not when a date arrives. Numbers are targets to test, not promises.

### Phase 0 · Language and command line

**Audience:** app developers.

**Build.** The schema reader, with a parser chosen by a spike ([14](14-decisions.md), ADR-011). The checker, with error codes and hints. The `init` templates. The commands `check`, `show`, `fmt`, `add`, `diff`, and `export`, covering OWL, SHACL, JSON Schema, Python, TypeScript, and Markdown. The Rust library. The Python and Node libraries, with `check`, `add`, and a basic `query`. Installation through PyPI, npm, and cargo.

**Exit criteria.**

- The shop example checks and exports the same way in Rust, Python, and Node, confirmed by golden files.
- `pip install`, `npm install`, and `cargo install` work on Linux, macOS, and Windows, in continuous integration.
- The SHACL export passes pySHACL on the sample models, and the OWL export opens in Protégé.
- Tests with known YAML bomb files pass.
- At least 90% of the error cases in the test set carry a hint.
- Two developers who have not read the documentation each complete the shop tutorial in under ten minutes. This is a target to test.

### Phase 1 · Records

**Audience:** app developers.

**Build.** The JSON Lines store, with add, link, unlink, and delete. `check-data`. `import` from CSV and JSON. `query`, with filters, `--follow`, and `--as-of`. `forget`. The query functions in the libraries.

**Exit criteria.**

- Round-trip tests pass for import, query, and export.
- A benchmark of one million operations is recorded, with its hardware and data size.
- Five short sessions with new users are run, and the time to a first valid ontology is measured.

### Phase 2 · Drafting and review

**Audience:** domain experts, with developers' help.

**Build.** `ingest` for folders, ChatGPT and Slack exports, git repositories, and PDF text through `pdftotext`. `draft` with the `ollama` and `openai-compatible` providers, and the heuristic baseline. `review`. Grounding and caching. Consent on every hosted run.

**Exit criteria.**

- Drafts are evaluated on three domains, against the heuristic baseline and against a first design written by a person. The results are published.
- A test confirms that no proposal is accepted without a verified quote.
- A test confirms that no hosted call is made without consent on that run.
- Two people who are not programmers complete a draft review, using only the guide. This is measured.

### Phase 3 · Packages and teams

**Audience:** small teams.

**Build.** `pkg add`, `pkg check`, and `pkg update`. Discovery for PyPI and npm packages. `imports`, `mappings.yaml`, `graph`, and the lock file.

**Exit criteria.**

- Two example packages, one on PyPI and one on npm, depend on each other. A third project uses both after a clean install.
- `pkg check` detects a package that has changed.
- `diff --fail-on breaking` is tested on twenty change cases.
- A team of three shares a package through git, and runs `pkg check` in continuous integration.

### Phase 4 · Extensions

**Audience:** everyone.

**Build.** The plugin protocol, with one issue-tracker plugin and one wiki plugin, each as a separate package. The SQLite store. Optional SPARQL, behind a feature flag. The LinkML export. The landing page in `web/`.

**Exit criteria.** A plugin written by someone outside the project works without any change to Lattice. The LinkML export of the shop example loads in LinkML's own tools.

## 4 · Launch checklist

Before the first public release:

- [ ] Publish `lattice-ontology` on PyPI, npm, and crates.io. Publishing reserves the names.
- [ ] Run a trademark search for "Lattice" in software classes. This is a legal check for the owner or a lawyer, and it has not been done yet.
- [ ] Check that the MIT `LICENSE` file is present in every published package.
- [ ] Add a `SECURITY.md` file with a private reporting address.
- [ ] Set up trusted publishing on PyPI, provenance on npm, and a scoped token on crates.io.
- [ ] Pass the install tests on every platform listed in [10](10-install-and-distribution.md).
- [ ] Write a changelog and a short getting-started guide.

## 5 · Later, and not planned now

- **Enterprise profile:** a shared server, access control, audit, residency, and federation. The earlier design is archived in [later/](later/README.md).
- **A browser playground,** built with WebAssembly.
- **A graphical editor.** Until then, Protégé covers experts through the OWL export.
- **Spreadsheet review for domain experts,** if the Phase 2 testing shows that it is needed.
- **Language features:** relations with their own attributes, multiple inheritance, rules between values, and unit conversion.

## 6 · Risks

| Risk | What we will do |
|---|---|
| Drafting is weaker than hoped | Keep the heuristic baseline. Report results honestly. Keep review mandatory. |
| Installation fails on some platform | Continuous-integration matrix. Source build as the fallback. |
| The YAML parser has problems | Spike first. Switch to the other candidate if needed. |
| Scope creeps back toward enterprise features | The non-goals in [01](01-users-and-goals.md). A change needs a decision record. |
| Plugins are misused | Confirmation before first use. Documentation that says plugins are not sandboxed. |
| Users expect a graphical editor | The OWL export works with Protégé in version 1. A playground later, if asked for. |
| The name conflicts with an existing trademark | The trademark search in section 4, before launch. |
| Hosted-model use without consent | Consent on every run. Logs record names and hashes only. |

## 7 · Team decisions in Phase 0

These are engineering choices the team settles with tests. They are not questions for the owner.

- The YAML parser: **decided on 2026-11-28** as saphyr's event parser, `saphyr-parser`. See [ADR-011](14-decisions.md) and the [spike results](../spikes/yaml-parser/RESULTS.md).
- The wording of error messages and hints.
- The record file details, such as how `at` is filled in when it is left out.
- The SHACL export details for each constraint.
