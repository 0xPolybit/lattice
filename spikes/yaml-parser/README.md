# YAML parser spike (ADR-011)

**Status:** throwaway experiment. Not part of the product. Its result is recorded in [ADR-011](../../docs/14-decisions.md) and in [RESULTS.md](RESULTS.md).

**Question.** Which YAML crate should the Lattice schema reader use: `saphyr` 0.4.1 or `yaml-rust2` 0.13.2? Both are MIT OR Apache-2.0.

## How to run

```bash
cd spikes/yaml-parser
cargo run --release          # runs every check, prints one table
```

Each check runs in its own child process, so a stack overflow or a hang is recorded as `CRASH` or `TIMEOUT` and does not stop the run.

## What the reader needs

The schema reader will not use a library's built-in loader for its core logic. It will read the library's **event stream** (the low-level parse steps, each with a position) and build its own tree. That gives one behaviour for every candidate, and the checks below test that path. The library's built-in loader is also tested, as information only, because someone might use it later.

## Checks

Checks marked **required** decide the outcome. Checks marked **info** are recorded and never change the outcome.

| ID | Required | What it tests |
|---|---|---|
| E1 | yes | The shop example from [docs/04](../../docs/04-schema-language.md) reads into the right values: text stays text, `true` is a boolean, `min: 0` is an integer, and the `#` in a URL is not a comment. |
| E2 | yes | The same file with CRLF line endings (Windows) gives the same values at the same positions. |
| E3 | yes | The position of a misspelled value (`Custmer`) is reported exactly: line and column. |
| E3b | yes | The keys `version` (line 2, column 1) and `customer` are reported at their exact positions. Added after run 1; see below. |
| E4 | yes | A broken indentation is reported at the line that is wrong. |
| E5 | yes | A duplicate key is reported, at the position of the second key. |
| E6 | yes | Nesting 64 levels deep is accepted. 65 levels are rejected at column 65. 100,000 levels are rejected with a position and no crash. The last part was revised after run 1; see below. (Flow nesting only, `[[[`.) |
| E6b | yes | Block sequences nested 64 deep (`- - - x`) are accepted. 65, and 100,000, are rejected by the reader's limit, with no crash. Added after the research pass; see below. |
| E6c | yes | Block mappings nested 64 deep (by indentation) are accepted. 65 are rejected by the reader's limit, and 2,000 with no crash. Added after the research pass; see below. |
| E7 | yes | Anchors and aliases (`&x`, `*x`) are rejected, including a 531,441-leaf alias bomb. The reader stops at the first anchor and never expands anything. |
| E8 | yes | A byte-order mark (BOM, which Windows editors add) is removed before parsing, and the values are then correct. |
| E10 | yes | Positions after multi-byte characters count characters, not bytes: a key after `é` in a flow value, and a key after a block scalar containing `é`. Added after the research pass. |
| E11 | yes | A NUL byte in the middle of a file is an error. The reader must not keep the part before it. Added after the research pass. |
| E9 | info | How deep the event parser itself can go with no limit (100,000 levels). |
| L1 | info | What the library's own loader does with duplicate keys. |
| L2 | info | What the library's own loader does with the alias bomb. |
| L3 | info | What the library's own loader does at 1,000, 10,000 and 100,000 levels of nesting. |
| L4 | info | How the library's own loader types `true`, `no`, `on`, `null`, `1.10` and `0.1.0`. |
| L5 | info | What the library's own loader and our reader do with a tab used for indentation. |
| L6 | info | What the library's own loader does with nested block sequences of 1,000 and 10,000 levels. Added after the research pass. |

## Decision rule (fixed before the results were produced)

1. A candidate is **eligible** only if every required check passes for it. As written before run 1, that was E1 to E8. It was amended after run 2 to include E6b, E6c, E10 and E11. See "Changes made after run 2".
2. If both are eligible, the one with **more passes on L1 to L3**, counting the library's own safety behaviour (rejecting duplicate keys, stopping alias bombs, surviving deep nesting), is chosen. L4 is typing information, and it is not scored. See "Changes made after the independent review".
3. If still tied, the one with the **more recent crates.io release** is chosen (the registry shows 2026-11-25 for saphyr and 2026-11-21 for yaml-rust2 on 2026-11-28).
4. If still tied, the one with **fewer crates in its dependency tree** is chosen.
5. If still tied, `saphyr` is chosen.
6. If **neither** is eligible, the result is "neither", and the decision goes back to the project owner.

An info check never disqualifies a candidate.

## Changes made after run 1

The first run was kept, and its results are summarised in [RESULTS.md](RESULTS.md). These changes were made after it, and every one is listed here:

1. **Column convention (a bug in our adapter, not in the library).** For yaml-rust2 the adapter used the column as reported. Its source starts the column count at 0 (`src/scanner.rs` lines 429 and 479), and its own display adds one (line 136). The adapter now adds one. This changed the run 1 rows for E3, E5, and the 65-level part of E6 for yaml-rust2.
2. **E6, 100,000 levels (a wrong expectation).** Run 1 expected the reader's own limit to fire at column 65. Both libraries stopped earlier, at column 256, with their own "recursion limit exceeded" error. Nothing crashed. The check now tests what the requirement needs: a clean rejection with a position, and no crash.
3. **E3b added.** E2 compares the LF and CRLF versions with each other. A position error present in both would pass E2, so E3b checks two keys directly, one of them at column 1.
4. **How rule 2 counts L1 to L3.** The info checks have no PASS status, so the rule was applied as follows, after run 2 had been read: L1 counts when the loader rejects duplicate keys; L2 counts when the loader stops the alias bomb; L3 counts when every depth returns an error without a crash.

## Changes made after run 2

A separate source audit of both crates (a research pass, run in parallel) raised points that the earlier checks did not cover. Each is now tested, and nothing was removed.

1. **Block nesting (E6b, E6c, L6).** Our nesting tests used flow brackets, `[[[`, which both libraries cap at 255 levels. Block nesting has no such cap. The audit reported stack overflows in the libraries' loaders at roughly 800 to 1,200 levels. Run 3 confirmed the loader crash at 10,000 levels for both (L6). It also showed that the reader's own path stays clean up to 100,000 levels of compact block sequences, and 2,000 levels of indentation.
2. **Silent truncation (E11), required.** A NUL byte is a safety case. yaml-rust2 keeps the text before it and drops the rest with no error, so a truncated schema would be accepted. This is a requirement of the reader, so the check is required. yaml-rust2 fails it, which makes it ineligible under the rule, and saphyr is chosen without needing rule 2.
3. **Positions after multi-byte text (E10), required.** The audit reported that yaml-rust2 drifts after a multi-byte block scalar. Run 3 found no drift in line or column for either candidate. The drift reported in the audit is in the byte index, which the reader does not use.
4. **E6c generator bug (corrected).** In run 3, E6c failed. Its generator produced one level too many, because the innermost `leaf:` line is a level of its own. The reader rejected the extra level correctly. The generator was fixed and the run repeated. The failing output is kept as `results/run-3-before-e6c-fix.md`.
5. **Licences, per candidate.** The product would depend on `saphyr-parser` alone. Its tree has seven crates, one outside the list (Unicode-3.0, compile-time only). yaml-rust2's tree has eleven crates, one outside the list (Zlib, shipped at runtime).

## Changes made after the independent review

A second model (GPT 6 Luna, at maximum effort) reviewed the spike. It rebuilt the harness, ran mutation tests, and checked each claim against the source. Its verdict was that the decision does not stand under the current licence list. The findings and the responses are summarised in [RESULTS.md](RESULTS.md).

1. **Anchor blind spot, fixed (E7).** Both E7 inputs contained aliases, so removing every anchor guard still passed. E7 now also checks a document with an anchor and no alias. A mutation test in a scratch copy removed all three anchor guards, and E7 then failed for both candidates.
2. **Pinned positions, fixed (E6, E6b, E6c).** The 100,000-level branches of E6 and E6b checked only that the error text began with "rejected". E6 now pins 1:256, the libraries' flow cap. E6b pins 1:129, the reader's limit. E6c pins the line 65, but not the column, because yaml-rust2 reports a mapping's start three columns further along than saphyr. By our reading, that column is the colon after the first key. We did not check that in the source. A mutation test that pinned column 255 instead of 256 failed E6 for both candidates.
3. **Rule 2 scores L1 to L3 only, fixed.** The original wording said L1 to L4. L4 is typing information, not a safety item, so it is not scored. Rule 2 was not needed for the decision in any case.
4. **E8 and the BOM, documented.** E8 shows that the reader's output is correct once the BOM is removed. saphyr removes a BOM itself, so E8 passes for saphyr even without the removal. The removal is needed for yaml-rust2, which keeps the BOM. E8 fails for yaml-rust2 without it.
5. **Run 1 disclosure, made precise.** Status changes are as listed in RESULTS. Position details also changed by one column in other rows for yaml-rust2, from the same fix.
6. **Licence condition, settled on 2026-11-28 (see below).** `saphyr-parser` 0.4.1 depends on `thiserror`, a plain dependency with no feature flag to turn it off. That brings in `unicode-ident`, which carries Unicode-3.0, outside ADR-013's list at the time of the review. The owner then added Unicode-3.0 to the list, as recommended, so the decision is final.
7. **Mutation tests after the review** (each in a scratch copy, which the repository never sees). All six behaved as expected:
   - all three anchor guards removed: E7 fails for both candidates;
   - E6's pinned column changed from 256 to 255: E6 fails for both;
   - E6b's pinned column changed from 129 to 128: E6b fails for both;
   - E6c's pinned line changed from 65 to 64: E6c fails for both;
   - E10's expected position changed to (9, 9): E10 fails for both;
   - the NUL byte removed from E11's input: E11 fails for both, because the file is accepted.

## Changes made after the owner's licence decision (2026-11-28)

1. **Unicode-3.0 added to ADR-013's list**, as recommended. The owner chose the recommendation. A `cargo tree` listing of the product crate (`crates/lattice-ontology`) gives every dependency with its licence. Each one is MIT, Apache-2.0, or both, except `unicode-ident`, which is `(MIT OR Apache-2.0) AND Unicode-3.0`. Two crates offer "Unlicense OR MIT", and the MIT option satisfies the list. Zlib, which the rejected yaml-rust2 tree needs, is still not on the list, because yaml-rust2 is not used.
2. **The spike's code and results did not change.** The evidence is the run 4 output as it was. The decision is final because the licence question is closed, not because any check was rerun.
