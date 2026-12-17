# Phase 1 drafting evaluation fixtures

These fixed, synthetic source sets exercise Lattice's offline heuristic draft on three ordinary record domains. They contain no real people or private records. Each domain has an AI-authored reference design in `reference.json`; it is an evaluation aid, not a human-authored gold standard.

Run from the repository root after building the release CLI:

```bash
cargo build --release --locked -p lattice-ontology --bin lattice
python scripts/evaluate_drafting.py
```

To save the machine-readable run and source hashes, pass `--output evaluation/phase1/results.json`.

The runner creates temporary projects, ingests each source set, checks each draft, and compares extracted classes, attributes, and relations with the reference. It reports schema-field agreement, exact source-line grounding, proposals without a matching quote, and draft generation time. The default run is offline. Reference overlap is a proxy metric and human review is recorded separately.

To compare the baseline and a configured local provider on the same fixtures, pin the model revision and run:

```sh
python scripts/evaluate_drafting.py --provider ollama --model MODEL --review-dir review-bundles --output comparison.json
```

The runner includes both conditions when a provider is supplied. `--provider openai-compatible --base-url URL` can target another configured server. Hosted providers require explicit `--consent-hosted`. Record the model revision and provider configuration alongside the report. The optional review directory must be new and holds copies of reviewable projects for both conditions.

For each project, a reviewer runs `lattice review draft` from its copied directory and starts a timer before looking at proposals. Record the numbers accepted, edited, and rejected, traceable evidence failures, review minutes, and whether `lattice check` and `lattice check-data` pass after approval. Keep the source set and support threshold identical across conditions. Vary condition order across reviewers to reduce practice effects. Report each domain separately, and identify any AI-authored reference or simulated review explicitly.
