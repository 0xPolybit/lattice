# 08 · AI drafting

> **Status:** draft v1 (2026-11-28) · local ingestion, the offline heuristic baseline, and local proposal review are implemented; model providers remain planned · decisions: ADR-006, ADR-007

Drafting helps someone who has a folder of documents but no ontology yet. It reads the documents and proposes a first design. **The tool proposes; a person decides.** Nothing is accepted automatically unless the user asks for it.

Drafting is optional and off by default. Manual design works without any model, key, or network connection.

## The flow

```bash
lattice ingest ./policies --as documents
lattice draft --provider none                  # creates draft/ from ingested documents
lattice review draft/                          # accept or reject proposals, then confirm the update
lattice check                                  # check the design after review
```

Drafting writes into a new or empty `draft/` folder. It never writes to the project's `ontology.yaml`. `review` shows each eligible proposal with its support and source quotes, then applies accepted proposals only after the complete ontology passes `lattice check` and you confirm the update.

The draft folder holds up to four files. `ontology.yaml` is written when at least one class proposal meets the support threshold.

| File | Contents |
|---|---|
| `ontology.yaml` | The proposed design. Present when at least one class proposal meets the support threshold. Each item has a comment giving its support, the number of documents that mention it. |
| `evidence.jsonl` | Every quote behind a proposal, with its document path and line |
| `rejected.jsonl` | Proposals that were dropped, and why |
| `report.md` | The counts, the provider, the model, the prompt version, and the time taken |

When class proposals are found but none meets the support threshold, Lattice saves the rejected proposals and report without writing an invalid `ontology.yaml`. Lower `--min-support` and run the command again after moving or removing `draft/`. If no class candidates are found, Lattice reports an error and writes no bundle.

## Providers

| Provider | How it connects | Does data leave the machine? | Status |
|---|---|---|---|
| `none` (default) | Heuristic only | No | Implemented baseline |
| `ollama` | A local Ollama server | No | Version 1. Recommended for private documents. |
| `openai-compatible` | Any server with the OpenAI-style API, such as OpenAI, LM Studio, vLLM, or the llama.cpp server | Yes, unless the server is local | Version 1 |
| `anthropic` | The Anthropic Messages API | Yes | Phase 2 |

Keys come only from environment variables, such as `LATTICE_API_KEY`. They never go into a project file.

## What happens inside

1. **Split** each document into chunks at headings or paragraph breaks, at most about 1,200 tokens each. Model providers are planned; the current heuristic scans full document text.
2. **Ask** the model, for each chunk, with a fixed and versioned prompt. The model returns JSON. It lists candidate classes, attributes, and relations. Each one comes with evidence quotes.
3. **Validate** the response against the proposal format. If it is invalid, retry once. If it is still invalid, skip the chunk and note that in the report.
4. **Ground** every proposal. Each quote must appear in the source chunk, with whitespace and capitalization normalized. A proposal with no verified quote is rejected and written to `rejected.jsonl`.
5. **Merge** proposals across chunks and documents, by normalized name and synonyms.
6. **Score by support.** Support is the number of distinct documents that back a proposal. Items below `--min-support` are dropped. The default is 2 when there are five or more documents, and 1 otherwise.
7. **Write** the draft folder.

### Heuristic mode

With `--provider none`, there is no model. Candidate classes are capitalized phrases, including multiword names and acronyms; common leading words such as “the” are removed without regard to capitalization. Attributes come from simple “has”, “includes”, “contains”, or “requires” phrases and use `string` as a clearly reported default type. Relations come from a small list of explicit verbs between class candidates. Reserved attribute names, member name collisions, and relation verbs that point at multiple classes are rejected. Every proposal is retained only when its exact evidence quote appears in the source, and attributes or relations are rejected if their class candidates do not meet the support threshold. The report labels this output as heuristic. It is the baseline that model-based drafting must beat.

## Review

```bash
lattice review draft/
```

The review walks through each proposal and shows up to three source quotes. The keys are:

| Key | Action |
|---|---|
| `a` | Accept |
| `r` | Reject |
| `q` | Quit, keeping decisions so far |

Rejected proposals are not saved as decisions; run `review` again to reconsider them. Classes already in `ontology.yaml` are reused without another class prompt. Review can only show proposals present in `DRAFT/ontology.yaml`; if `lattice draft` dropped a proposal, lower the draft command's `--min-support` and create a new draft. Review's own `--min-support` only filters proposals already in that file; its default is 1. Review adds classes and members to the existing ontology without replacing its name, version, description, or namespace. When the review ends, Lattice shows the full proposed changes, checks each accepted change, and asks before writing `ontology.yaml`. `--accept-all` accepts eligible proposals without individual prompts, but still requires the final confirmation. For example, `lattice review draft/ --accept-all --min-support 3` accepts proposals backed by at least three distinct documents, then asks before writing. Review currently applies classes, simple attributes, and relations; it refuses enums and extra proposal metadata rather than dropping them.

## Quality rules

- **Grounding is mandatory.** No quote, no proposal.
- **No confidence number is shown as a probability.** The report shows support counts instead.
- **Every report names the model, the provider, the prompt version, and the counts,** so a result can be reproduced.
- **Nothing is accepted automatically** unless the user asks for it on the command line.

## Cost and limits

- Before any hosted call, Lattice prints an estimate of the tokens it will send.
- `--max-tokens` sets a cap. When the cap is reached, the run stops and keeps the finished work.
- Each chunk's response is cached under `.lattice/cache/`, keyed by provider, model, prompt version, and chunk. Re-running a draft costs nothing for unchanged chunks.

## Privacy

- Hosted providers need consent on every run. Before a hosted run, Lattice lists the files and their sizes and asks for consent. In a script, the run must include `--consent-hosted`. Consent is never saved in a file, so each run asks again.
- `.lattice/logs/` records file names, sizes, hashes, and times. It never records document text.
- For private documents, use a local provider.
- Automatic redaction of personal data is not part of version 1.

## How we will know it works

Phase 2 includes an evaluation with three sample domains. For each, a person writes a gold ontology by hand first.

- Measure precision and recall for classes, attributes, and relations.
- Measure the review time per accepted item.
- Compare three results: the heuristic baseline, the model-based draft, and a first design written by a person.

Numbers are published only after they have been measured.

## Known risks

| Risk | What it looks like | Mitigation |
|---|---|---|
| Over-generation | Too many classes, many of them duplicates | Support threshold; review |
| Wrong structure | A concept modelled as a class when it is an attribute | Review; guidance in the report |
| Bias in the documents | The draft mirrors one team's view | The report says the draft reflects the documents |
| Data leaving the machine | Private documents sent to a hosted model | Consent; the local option; logs of what was sent |
| Drift over time | Results change when the model changes | Versions recorded in the report; the cache keeps results |
