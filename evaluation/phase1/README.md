# Phase 1 drafting evaluation fixtures

These fixed, synthetic source sets exercise Lattice's offline heuristic draft on three ordinary record domains. They contain no real people or private records. Each domain has an AI-authored reference design in `reference.json`; it is an evaluation aid, not a human-authored gold standard.

Run from the repository root after building the release CLI:

```bash
cargo build --release --locked -p lattice-ontology --bin lattice
python scripts/evaluate_drafting.py
```

To save the machine-readable run and source hashes, pass `--output evaluation/phase1/results.json`.

The runner creates temporary projects, ingests each source set, runs `lattice draft --provider none --min-support 2`, checks each proposal, and compares extracted classes, attributes, and relations with the reference. It reports exact source-line grounding and schema-field agreement. The run does not call a model provider. Reference overlap is a reproducible proxy metric; it is not an independent review or a human usability study.
