# 38 · Positioning plan

> **Status:** proposal (2026-12-21). Step 1 is done in the README. Nothing else here is implemented unless it says so.

## The position

**Lattice is tests for what your data means.** A team writes down what its business data means, checks every record against it, and saves the questions the business depends on with their expected answers. A change that makes an answer wrong fails before it ships.

- **Audience:** engineers and data teams who already work in Git and CI, especially teams connecting AI assistants to company data. They can adopt Lattice today without a purchase or a server.
- **Front door:** the shop demo. Every record is valid, yet "Which orders are still waiting for payment?" returns the wrong orders, and Lattice fails the change.
- **Executive story:** one paragraph that a technical champion uses to get approval. It is not the headline.
- **Wording:** the headline and tagline stay plain. The line below them and the package descriptions call Lattice an ontology toolkit and define the term with an example. This replaces the earlier rule that kept "ontology" out (changed by the owner, 2026-12-22).

## Why not an executive-first image yet

An executive cannot use Lattice today. It is a command-line tool with a Windows-only release and no published packages. Its rules cannot yet say "a paid order must have a payment date", and imports cannot yet match records by email. The roadmap rules out a hosted app and built-in connectors. An executive pitch would promise more than the product delivers. Section 4 lists what must be true before revisiting this.

## Steps

### 1. README (done)

The README leads with "Tests for what your data means," the shop example, who Lattice is for, and a one-paragraph explanation for approvers. Features are ordered with testing answers first.

### 2. Make every surface say the same thing

A visitor should see one message wherever they land.

- [ ] **Website** (`web/`): replace "Ontology design" in the hero and footer with the tagline, and put the shop demo first.
- [ ] **Package descriptions:** `crates/lattice-ontology/Cargo.toml`, `bindings/python/pyproject.toml`, and `bindings/node/package.json` describe "ontology design". Change them to the current wording above. They are user-facing once packages are published.
- [ ] **Docs index** (`docs/README.md`): its opening describes Lattice as "a small tool for designing ontologies" under a long status line. Open with the position, and move the phase history lower.
- [ ] **GitHub repository description and topics:** these need the owner's account. Suggested description: "Tests for what your data means: define your business data in YAML, check records, and catch wrong answers in CI."
- [ ] **Demo alt text:** the README GIF's alt text says "shop ontology". Describe what the GIF shows.

### 3. Make the demo easy to run

The demo is the strongest argument, so running it should take minutes on any machine.

- [ ] **One-command demo.** Today the shop quickstart ([36](36-shop-quickstart.md)) is a page of PowerShell. Add a command, for example `lattice init shop --template shop --with-checks`, or a short script, that creates the project, makes the bad change, and shows the failing question.
- [ ] **A POSIX shell version** of the quickstart, once macOS and Linux builds exist.
- [ ] **A ready-made CI check.** The impact report ([35](35-ontology-impact.md)) already runs in this repository. Package it as a reusable GitHub Actions workflow or action that another repository can add in a few lines.

### 4. Close the gaps the position exposes

Anyone trying "tests for what your data means" on real data will hit these first. They match the roadmap's suggested order ([37](37-foundry-roadmap.md)).

- [ ] **Rules between values,** such as `when: {status: paid}` with `require: [paid_at]`.
- [ ] **Keys beyond `id`,** such as `key: [email]`, so two sources update one customer.
- [ ] **A record diff in the impact report:** "3 orders changed status, 1 customer was added."

### 5. Let engineers install it anywhere

- [ ] **macOS and Linux CLI archives** on tagged releases. The manual Release readiness workflow already builds five targets. The tagged release ships only Windows.
- [ ] **PyPI and npm packages.** This needs the owner's accounts or publishing tokens.

### 6. Revisit the executive image when these are true

- Rules between values and keys beyond `id` are released.
- Lattice installs without Rust on Windows, macOS, and Linux, and from PyPI and npm.
- At least one team outside this project uses it on real data and can be described as a case study.
- There is something an approver can look at without a terminal, such as the impact report rendered in a pull request.

Until then, the executive paragraph stays in the README as the "why it matters" section.

## Order

1. Step 2 first. It is wording only, takes a day, and stops the website and packages from contradicting the README.
2. Step 3's ready-made CI check, because it turns the demo into adoption.
3. Step 4 in the roadmap's order, starting with rules between values.
4. Step 5 alongside step 4, once the owner provides publishing access.
5. Step 6 is a checkpoint, not work.

## Owner decisions needed

- The GitHub repository description and topics.
- PyPI and npm publishing accounts or tokens.
- Whether the one-command demo is a new `init` option or a separate script.
