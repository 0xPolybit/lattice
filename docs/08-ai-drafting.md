# 08 · AI drafting

> **Status:** draft v1 (2026-12-05) · local and export ingestion, Git/PDF sources, heuristic drafting, Ollama, OpenAI-compatible models, and evidence-backed proposal review are implemented · decisions: ADR-006, ADR-007

Drafting helps someone who has a folder of documents but no ontology yet. It reads the documents and proposes a first design. **The tool proposes; a person decides.** Nothing is accepted automatically unless the user asks for it.

Drafting is optional and off by default. Manual design works without any model, key, or network connection.

## The flow

```bash
lattice ingest ./policies --as documents
lattice draft --provider none                  # creates draft/ from ingested documents
lattice review draft/                          # accept or reject proposals, then confirm the update
lattice check                                  # check the design after review
```

To use a local Ollama server, run `lattice draft --provider ollama --model <model>`. For a remote OpenAI-compatible service, set `LATTICE_API_KEY` if it requires a key, then run `lattice draft --provider openai-compatible --model <model>` and approve the per-run prompt. The prompt shows the endpoint that will receive the text. In scripts, pass `--consent-hosted` for that run.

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
| `ollama` | Ollama's local chat API | No for a local endpoint; a remote endpoint needs consent | Implemented. Recommended for private documents. |
| `openai-compatible` | A server with the OpenAI-style chat completions API, such as OpenAI, LM Studio, vLLM, or llama.cpp | Yes for a remote endpoint; local endpoints do not need consent | Implemented |

The OpenAI API key comes from the `LATTICE_API_KEY` environment variable. It never goes into a project file and is sent to remote endpoints only over HTTPS. Other compatible servers may not need a key. Custom endpoints must use `http://` or `https://` URLs without user information, queries, or fragments. The OpenAI-compatible provider uses chat completions with JSON response mode, `max_tokens`, and temperature 0; servers must support those request fields. Lattice does not follow provider redirects, so configure the final request endpoint directly.

## What happens inside

1. **Split** each document into chunks of at most 4,800 UTF-8 bytes, ending at whitespace where possible. This is roughly 1,200 tokens, but the estimate varies by language and model.
2. **Ask** the model, for each chunk, with a fixed and versioned prompt. The model returns JSON. It lists candidate classes, attributes, and relations. Each one comes with an exact quote from one physical source line that includes the proposed name.
3. **Validate** the response against the proposal format. If it is invalid, retry once. If it is still invalid, skip the chunk and note its source and line in the report, or in the error when no class candidate is found.
4. **Ground** every proposal. Each quote must appear exactly in the original source document. A proposal with no verified quote is rejected and written to `rejected.jsonl`.
5. **Merge** proposals across chunks and documents by normalized class and member names.
6. **Score by support.** Support is the number of distinct documents that back a proposal. Items below `--min-support` are dropped. The default is 2 when there are five or more documents, and 1 otherwise.
7. **Write** the draft folder. Only verified evidence contributes to the support count.

### Heuristic mode

With `--provider none`, there is no model. Candidate classes are capitalized phrases, including multiword names and acronyms; common leading words such as “the” are removed without regard to capitalization. Attributes come from simple “has”, “includes”, “contains”, or “requires” phrases and use `string` as a clearly reported default type. Relations come from a small list of explicit verbs between class candidates. Reserved attribute names, member name collisions, and relation verbs that point at multiple classes are rejected. Every proposal is retained only when its exact evidence quote appears in the source, and attributes or relations are rejected if their class candidates do not meet the support threshold. Tables are read as structure rather than prose. Each `.csv` or `.json` file (a JSON array of flat objects) becomes a class named for its file, singular and CamelCase: `orders.csv` gives `Order`. Its columns, or the keys of its first object, become attributes whose type is the most specific one every non-empty value fits: `integer`, `decimal`, `boolean`, `date`, `datetime`, or `string`. A column named `<class>_id` becomes a relation when another table gives that class, so `orders.customer_id` with `customers.csv` gives `Order` a `customer` relation to `Customer`. The `id` column is never an attribute or relation, because it is the record's own identifier. Each table is one document, so its class and members do not need `--min-support` more documents. Their evidence quote is the CSV header line, or the JSON key as written, and table cells are not scanned for class names. A `_id` column that only nearly matches a table's class, such as `custumer_id` for `Customer`, is kept as a relation, and `draft/questions.jsonl` asks whether it is a reference. `review` shows the question and its recommended answer, accept, on that relation's card, and rejecting the card leaves it out. Synonyms such as `pending` and `awaiting_payment` need a judgement that string matching cannot make, so they are left to model-based drafting.

A `.jsonl` file is a table too, read like a JSON array with one object per line. A local `.vtt` WebVTT transcript is converted to one line per turn, such as `[00:01:02] Ada: Customer has an email.`, so the speaker and time stay with the words that are quoted. Parquet is not read: it needs a large dependency, so export it as CSV or JSON Lines first.
Each input file is read completely into memory before drafting, so very large tables or transcripts need the same care as large imports; see the import limits in [05](05-data-and-storage.md#import-size-and-speed).

The report labels this output as heuristic. It is the baseline that model-based drafting must beat.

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

Rejected proposals are remembered in `.lattice/review-rejections.jsonl` and later drafts leave them out. To reconsider them, delete that file and run `draft` again. Classes already in `ontology.yaml` are reused without another class prompt. Review can only show proposals present in `DRAFT/ontology.yaml`; if `lattice draft` dropped a proposal, lower the draft command's `--min-support` and create a new draft. Review's own `--min-support` only filters proposals already in that file; its default is 1. Review adds classes and members to the existing ontology without replacing its name, version, description, or namespace. When the review ends, Lattice shows the full proposed changes, checks each accepted change, and asks before writing `ontology.yaml`. `--accept-all` accepts eligible proposals without individual prompts, but still requires the final confirmation. For example, `lattice review draft/ --accept-all --min-support 3` accepts proposals backed by at least three distinct documents, then asks before writing. Review currently applies classes, simple attributes, and relations; it refuses enums and extra proposal metadata rather than dropping them.

## Quality rules

- **Grounding is mandatory.** No quote, no proposal.
- **No confidence number is shown as a probability.** The report shows support counts instead.
- **Every report names the model, the provider, the prompt version, and the counts,** so a result can be reproduced.
- **Nothing is accepted automatically** unless the user asks for it on the command line.

## Exit check coverage

The automated Phase 2 exit checks in [13](13-roadmap-and-decisions.md) are covered by these tests:

| Exit check | Tests | What they verify |
|---|---|---|
| A proposal needs verified source evidence | `heuristic_draft_emits_valid_schema_and_verbatim_evidence` and `model_draft_counts_only_grounded_support_and_caches_responses` in `tests/draft_cli.rs`; `model_evidence_quotes_must_be_single_line_and_name_anchored` in `src/draft.rs`; `review_refuses_evidence_with_a_wrong_source_line` in `tests/review_cli.rs` | Heuristic quotes are copied from source text; model quotes must be one line, include the proposed name, and occur in the source to count toward support; review checks that the quote matches its recorded source line. |
| A hosted call requires consent on that run | `declined_hosted_draft_sends_no_request_and_shows_the_endpoint` in `tests/draft_cli.rs`; `hosted_drafting_stops_when_the_run_is_not_approved` and `cached_hosted_responses_still_require_consent` in `src/draft.rs` | A declined or missing response stops before model collection, and cached responses do not bypass the per-run consent check. |

Here, “verified source evidence” means a single-line quote that exactly appears in the ingested document; review also confirms its recorded source line. This checks textual grounding, not whether the quoted claim is semantically true.

## Cost and limits

- Before any hosted call, Lattice lists the source files and sizes and prints a rough input-token estimate.
- `--max-tokens` caps generated tokens for each chunk. If the model returns invalid output, Lattice retries once, then skips that chunk and reports it.
- Each valid response is cached under `.lattice/cache/model-responses/`, keyed by provider, endpoint, model, prompt version, output limit, and chunk. Re-running unchanged chunks with the same settings reuses the cached response. The cache can contain quoted source text; remove that folder to clear it.

## Privacy

- Remote model endpoints need consent on every run, including when responses are already cached. Before the run, Lattice lists the endpoint, files, and file sizes and asks for consent. In a script, pass `--consent-hosted` for that invocation. Consent is never saved.
- OpenAI-compatible endpoint failures return exit code 3 and include a short response detail when the server provides one. Lattice does not retry with a different request format; use a server that supports the documented chat-completions request.
- Model response cache files are local and may contain source quotes. They are stored under `.lattice/`, which is ignored by Git.
- For private documents, use a local provider.
- Automatic redaction of personal data is not part of version 1.

## How we will know it works

The current synthetic, offline heuristic evaluation and its limits are in [phase2-evaluation.md](phase2-evaluation.md). Its reference designs are AI-authored, and its results are proxies rather than independent expert or human findings. No model-provider condition or human review time has been measured.

## Known risks

| Risk | What it looks like | Mitigation |
|---|---|---|
| Over-generation | Too many classes, many of them duplicates | Support threshold; review |
| Wrong structure | A concept modelled as a class when it is an attribute | Review; guidance in the report |
| Bias in the documents | The draft mirrors one team's view | The report says the draft reflects the documents |
| Data leaving the machine | Private documents sent to a remote model | The per-run consent prompt lists source files; use a local provider for private documents |
| Drift over time | Results change when the model changes | Versions recorded in the report; the cache keeps results |
