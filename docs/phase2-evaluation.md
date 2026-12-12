# Phase 1 · Drafting proxy evaluation

> **Status:** proxy run completed 2026-12-12 · no human or model-provider evaluation is claimed

This evaluation checks the offline heuristic draft against small, fixed, synthetic examples in product catalog, clinic appointment scheduling, and library lending. The source documents and reference designs were authored by AI for this run. The references are not independent expert gold standards. Results are useful as a reproducible smoke check and as a prompt for the next evaluation; they do not establish real-world drafting quality.

## Method

The runner is `scripts/evaluate_drafting.py`. It creates a temporary project for each domain, runs `lattice ingest`, then `lattice draft --provider none --min-support 2`, and checks the resulting proposal. It compares classes, attributes, and relations with the domain's AI-authored `reference.json`. It also checks whether each saved evidence quote appears on its recorded source line. `evaluation/phase1/results.json` records the source/reference hashes (SHA-256 after line-ending normalization) and machine-readable scores.

No local or hosted model provider was called. The run did not measure human acceptance, edits, rejection decisions, or review time. It is not an independent AI evaluation: the same AI assistant that prepared the fixtures and references ran and interpreted the result.

## Results

| Domain | Source files | Classes (P/R/F1) | Attributes (P/R/F1) | Relations (P/R/F1) | Attribute fields fully correct | Relations fully correct | Exact evidence lines |
|---|---:|---:|---:|---:|---:|---:|---:|
| Product catalog | 3 | 1.00/1.00/1.00 (2 TP) | 1.00/1.00/1.00 (4 TP) | 1.00/1.00/1.00 (1 TP) | 0/4 | 1/1 | 23/23 |
| Clinic scheduling | 3 | 1.00/1.00/1.00 (3 TP) | 1.00/1.00/1.00 (5 TP) | 1.00/1.00/1.00 (2 TP) | 0/5 | 0/2 | 33/33 |
| Library lending | 3 | 1.00/1.00/1.00 (3 TP) | 1.00/1.00/1.00 (6 TP) | 1.00/1.00/1.00 (2 TP) | 0/6 | 0/2 | 36/36 |
| **Total** | **9** | **1.00/1.00/1.00 (8 TP)** | **1.00/1.00/1.00 (15 TP)** | **1.00/1.00/1.00 (5 TP)** | **0/15** | **1/5** | **92/92** |

Construct precision, recall, and F1 are all 1.00 for these fixtures: 28 expected names and relationships matched, with no extra or missing constructs. The heuristic also produced 92 evidence quotes, each found on its recorded source line. No proposals were rejected by the minimum-support threshold.

Field accuracy is much weaker. None of the 15 matched attributes had the full expected type and constraints; the heuristic emitted simple string attributes and did not infer required, unique, enum, or numeric-bound rules. Only one of five relations had the expected target and cardinality. The product-supplier relation was optional and single-valued, which matched the heuristic's default. The clinic and library references require stronger cardinalities than the heuristic supplies.

## Interpretation and limits

- The perfect name scores reflect short controlled examples written to exercise the supported heuristic patterns. They should not be generalized to business documents, varied writing, or larger ontologies.
- Exact quote presence checks textual grounding only. It does not show that a quote supports a design decision or that the design is semantically correct.
- AI-authored sources and references can share assumptions with the extraction patterns. A blinded domain expert and an independent evaluator would provide stronger evidence.
- The missing schema constraints are visible in the results and reinforce that generated drafts need review. The heuristic does not infer enough information to make these examples ready for production use.
- This run has no model-assisted condition. A model comparison requires a separately pinned provider/model and an approved source-sharing decision for hosted endpoints.
- Review-time and usability fields are **not measured**. The four AI judgments accepted by the owner for the earlier first-use task remain separately described in [phase1-ai-usability.md](phase1-ai-usability.md); they are not human study data.

## Reproduce

From the repository root:

```bash
cargo build --release --locked -p lattice-ontology --bin lattice
python scripts/evaluate_drafting.py --output evaluation/phase1/results.json
```

The default output is JSON on standard output. The checked-in result includes the source hashes and the Lattice engine commit used for this run. Synthetic inputs and references are in [`evaluation/phase1/`](../evaluation/phase1/).
