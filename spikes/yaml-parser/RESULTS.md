# YAML parser spike: results

**Date:** 2026-11-28
**Decision:** use **saphyr**. The reader uses the event parser from the saphyr project, the crate `saphyr-parser` 0.4.1. yaml-rust2 0.13.2 is not chosen. The owner settled the licence question on 2026-11-28 by adding Unicode-3.0 to ADR-013's list, as recommended, so the decision is final (see "Licences" below).
**Status:** complete on the final run (run 4). An independent review by a second model (GPT 6 Luna) is summarised at the end of this page, with the response to each finding. Its verdict was that the decision does not stand under the licence list as it was then. I agreed. The owner has since added Unicode-3.0 to the list, so the decision is final (see the update at the end of this page).

saphyr passes every required check. yaml-rust2 fails one: a NUL byte makes it silently drop the rest of a file. Under the rule in [README.md](README.md), that makes yaml-rust2 ineligible. See "How the decision was made".

## Environment and versions

- Windows 11. Rust 1.95.0 (stable, MSVC toolchain).
- saphyr 0.4.1 and saphyr-parser 0.4.1: MIT OR Apache-2.0. Last crates.io update 2026-11-25.
- yaml-rust2 0.13.2: MIT OR Apache-2.0. Last crates.io update 2026-11-21.
- Final output: [results/run-4.md](results/run-4.md). Earlier outputs: [results/run-2.md](results/run-2.md), [results/run-3.md](results/run-3.md), and [results/run-3-before-e6c-fix.md](results/run-3-before-e6c-fix.md), which failed for a reason described below.

## Required checks (final run, run 4; the statuses match run 3)

| Check | saphyr | yaml-rust2 | What it shows |
|---|---|---|---|
| E1 shop values | PASS | PASS | All 14 expected values read correctly: text, booleans, integers, and the `#` in a URL. |
| E2 CRLF = LF | PASS | PASS | 103 positions are identical between the LF and CRLF versions. |
| E3 misspelled value position | PASS | PASS | `Custmer` is reported at 30:22, the exact position. |
| E3b key positions | PASS | PASS | The key `version` is at 2:1 (column 1), and `customer` is exact. |
| E4 broken indentation | PASS | PASS | The error is reported on line 7, the line with the broken indentation. |
| E5 duplicate key | PASS | PASS | Reported at 8:7, the position of the second `name`. |
| E6 nesting, flow (`[[[`) | PASS | PASS | 64 levels accepted. 65 rejected at 1:65. 100,000 levels rejected with no crash. |
| E6b nesting, block sequences (`- - -`) | PASS | PASS | 64 accepted. 65 and 100,000 rejected by the reader's limit, with no crash. |
| E6c nesting, block mappings (indentation) | PASS | PASS | 64 accepted. 65 rejected by the reader's limit, and 2,000 levels too, with no crash. |
| E7 anchors and aliases | PASS | PASS | An anchor with no alias is rejected. So are an anchor followed by an alias, and the 531,441-leaf bomb, which is rejected without expanding. |
| E8 byte-order mark | PASS | PASS | After the BOM is removed, all values are correct. |
| E10 positions after multi-byte text | PASS | PASS | `bb` is at 1:13 and `b` at 3:1. Characters are counted, not bytes. |
| E11 NUL byte in the middle of a file | PASS | **FAIL** | saphyr rejects the file. yaml-rust2 accepts it and silently loses `version`. |

## Other results (information only)

| Check | saphyr | yaml-rust2 |
|---|---|---|
| E9 event parser, flow nesting of 100,000, no limit of ours | Stops at 1:256, "recursion limit exceeded" | Same |
| L1 library loader, duplicate keys | Rejects (8:7) | Rejects (8:27) |
| L2 library loader, alias bomb (6 levels, 531,441 leaves) | Rejects after 22 ms: alias budget of 100,000 nodes exceeded | **Expands to 672,604 nodes in 131 ms, no limit** |
| L3 library loader, flow nesting at 1,000, 10,000 and 100,000 | Error "recursion limit exceeded" at each, no crash | Same |
| L4 typing of `true`, `no`, `on`, `null`, `1.10`, `0.1.0` | Booleans, `no` and `on` as text, `null`, **`1.10` becomes the number 1.1** | Booleans, `no` and `on` as text, `null`, `1.10` kept as text |
| L5 tab used for indentation | Rejected, "tabs disallowed within this context" | Rejected, same message |
| L6 library loader, 1,000 nested block sequences | Returns | Returns |
| L6 library loader, 10,000 nested block sequences | **CRASH: stack overflow** (exit code 0xc00000fd) | **CRASH: stack overflow** |

## How the decision was made

The rule is in [README.md](README.md). Its required checks decide eligibility, and the tie-break rules apply only if both candidates are eligible.

1. A candidate is eligible only if every required check passes for it.
2. saphyr passes every required check, so it is eligible.
3. yaml-rust2 fails E11, so it is not eligible.
4. Only one candidate is eligible, so the tie-break rules were not needed. Before E11 was added, rule 2 (the loader safety count) would also have chosen saphyr, by 3 of 3 against 2 of 3.

The check that decided this, E11, was added after run 2, from the research pass, before its first run. The other additions (E6b, E6c, E10 and L6) passed or gave information for both candidates. Their reasons are in "Changes made after run 2". E11 is a requirement of the reader itself: a file cut short without an error would pass the checker unnoticed.

The reader never calls the library loader. It reads events, and it rejects anchors and aliases itself. The loader results (L1 to L3, L6) therefore describe the libraries' own safety, which matters to anyone else who uses them.

## What the reader must do (taken from the runs)

1. **Read the event stream and build its own tree. Never use a library loader on input files.** Both loaders overflow the stack at 10,000 levels of nested block sequences (L6).
2. **Reject anchors and aliases.** Both libraries accept them.
3. **Limit nesting to 64 levels, for block and flow nesting alike.** The libraries cap flow nesting at 255 levels, with "recursion limit exceeded". They do not cap block nesting. According to the research pass, saphyr's fix for this is an open pull request (#157). The reader's own limit is therefore the protection that counts. Tested: E6b and E6c stop both shapes at 65 levels with no crash, and E6b reached 100,000 levels.
4. **Reject duplicate keys**, with the position of the second key. Both loaders reject them by default too.
5. **Reject a NUL byte.** yaml-rust2 silently drops the rest of the file (E11).
6. **Remove a leading byte-order mark** before parsing. yaml-rust2 keeps it in the first key (E8).
7. **Report positions as 1-based lines and 1-based character columns.** Both libraries count columns from 0 internally. yaml-rust2's documentation says 1-based, which is wrong. Positions after multi-byte characters are correct for both (E10).
8. **Reject a tab used for indentation.** Both libraries do this (L5).
9. **Keep raw text and type conservatively.** The reader types only `true`, `false` and decimal integers, and everything else is text. YAML 1.2 would also read `Null`, `NULL`, `True`, `0x1F` and `1e3` as typed values. The reader treats them as text. This is a Phase 0 decision for the checker, which should report such spellings as hints.
10. **Enforce a file size limit, and accept one document per file.** Neither is tested here. Both are reader policies, and Phase 0 must build and test them.

## Changes made after run 1

Run 1 was made before these fixes. Its rows that changed are listed here.

| Check | Run 1 | Cause | Later |
|---|---|---|---|
| E3, yaml-rust2 | FAIL: reported 30:21, expected 30:22 | Column bug in our adapter (see item 1 in README) | PASS |
| E5, yaml-rust2 | FAIL: reported 8:6, expected 8:7 | Same column bug | PASS |
| E6, yaml-rust2, 65 levels | FAIL: column reported one lower | Same column bug | PASS |
| E6, both, 100,000 levels | FAIL: expected column 65 | Wrong expectation. The library's own limit fires first, at column 256. Nothing crashed. | PASS (requirement revised; see item 2 in README) |
| E3b | not run | Added after run 1 (see item 3 in README) | PASS for both |

Status changes are as listed above. Position details also changed by one column in other rows for yaml-rust2 (E4, the 65-level part of E6, E7, E9, L1 and L5), from the same fix. The run 1 output was not saved as a file. The mechanism is reproduced by reverting the fix, which is mutation M5 in the review below.

## Changes made after run 2

A separate source audit of both crates (a research pass, run in parallel) raised points that the earlier checks did not cover. Each is now tested. No check was removed.

1. **Block nesting (E6b, E6c, L6).** The earlier nesting tests used flow brackets, which both libraries cap at 255 levels. Block nesting has no cap. Run 3 confirmed that the libraries' loaders crash at 10,000 levels, and that the reader's own path stays clean.
2. **Silent truncation (E11), required.** yaml-rust2 drops everything after a NUL byte with no error (the research pass cited issue #83). Run 3 confirmed this. A truncated schema would pass the checker unnoticed, so E11 is a required check. yaml-rust2 fails it.
3. **Positions after multi-byte text (E10), required.** The research pass reported that yaml-rust2 drifts after a multi-byte block scalar (issue #84). Run 3 found no drift in line or column for either candidate. The drift is in the byte index, which the reader does not use.
4. **E6c generator bug (corrected).** In run 3, E6c failed. Its generator produced one level too many, because the innermost `leaf:` line is a level of its own. The reader rejected the extra level correctly. The generator was fixed and the run repeated. The failing output is kept as `results/run-3-before-e6c-fix.md`.

## Licences in the dependency tree

The product would depend on `saphyr-parser` alone. Its tree (normal and build dependencies) has seven crates. All are MIT OR Apache-2.0 except one:

- `unicode-ident` 1.0.27: **Unicode-3.0**. It appears only through the compile-time macro chain (`thiserror` → `thiserror-impl` → `proc-macro2` → `unicode-ident`), so it is not shipped in the binary.

yaml-rust2's tree has eleven crates, with one licence outside the list:

- `foldhash` 0.2.0: **Zlib**. It ships at runtime through `hashlink` and `hashbrown`.

The spike's combined tree has 23 packages, counting build-time helpers.

Both licences are permissive but are not on the blueprint's list (MIT, Apache-2.0, BSD, ISC), which ADR-013 says `cargo deny` will enforce. `thiserror`, which brings `unicode-ident` in, is a plain dependency of `saphyr-parser` 0.4.1. Its only feature flag is `debug_prints`, so the dependency cannot be turned off. The owner needs to decide whether to add Unicode-3.0 (for saphyr), and Zlib (only if yaml-rust2 is ever used). The spike does not change the rule. **Update, 2026-11-28:** the owner added Unicode-3.0 to ADR-013's list, as recommended. Zlib is still not on the list, and yaml-rust2 is not used, so no Zlib crate is needed.

## Not tested

- The file size limit, and performance on large files.
- Integers beyond the range of i64. The research pass reported that saphyr's loader turns them into floats (issue #85). The reader keeps such values as text, but this was not tested.
- Block nesting between 65 and 255 levels, which the reader's limit prevents anyway.
- Loader crash thresholds for other shapes of input. The research pass measured overflows at roughly 800 to 1,200 levels with its own inputs. Here the compact form passed at 1,000 and crashed at 10,000.
- saphyr's loader with positions (`MarkedYaml`). The reader does not use it.

**Research claims not tested here**, taken from the research pass as reported: the issue and pull-request numbers and their status (#157, #85, #68, #83, #84), the `Null` and `NULL` typing difference, the hexadecimal and octal typing, and the exact stack thresholds.

## Independent review

A second model (GPT 6 Luna, at maximum effort) reviewed the spike. It rebuilt the harness from a copy, ran six mutation tests, and checked twelve claims against the source. It audited the code as it stood at run 2, so the checks added after that point were not in its scope.

**Verdict:** "DECISION DOES NOT STAND: the selected saphyr-parser tree includes Unicode-3.0, outside the project's stated allowlist."

**What it confirmed.** A rebuild matched run 2, apart from timings. Five of its six mutations were detected: the flow-depth limit (E6), the duplicate-key rule (E5), the column fix for yaml-rust2 (E3, E3b, E5, E6), the BOM removal for yaml-rust2 (E8), and a wrong expected line (E4). The sixth, removing the anchor guards, did not fail E7. That is the blind spot in item 2 below. The source claims C1 to C9 and C12 were confirmed: versions and licences, duplicate keys, the alias budget, the column conventions, the flow cap, BOM handling, and the tab messages. Its check of the 3-of-3 against 2-of-3 count was correct for L1 to L3.

**What it found, and the response to each.**

1. **Licence (decisive).** Agreed. Unicode-3.0 (saphyr-parser) and Zlib (yaml-rust2) are both outside the list. I checked whether `saphyr-parser` can avoid `thiserror` by a feature flag. It cannot. The list is the owner's decision, and this review does not change it.
2. **Anchor blind spot (M3).** Agreed, and fixed. E7 now also checks a document with an anchor and no alias. In a scratch copy with all three anchor guards removed, E7 now fails for both candidates.
3. **E6 did not check its position at 100,000 levels.** Agreed, and fixed. E6 pins 1:256, and E6b pins 1:129. E6c pins the line, not the column, because yaml-rust2's column differs. In a scratch copy with the pinned column changed from 256 to 255, E6 fails for both candidates.
4. **Rule ambiguity (L4).** Agreed, and fixed. Rule 2 scores L1 to L3. L4 is typing information.
5. **Run 1 disclosure.** Agreed, and fixed as above.
6. **E8 and the BOM.** Agreed, and documented. saphyr removes a BOM itself, so E8 passes for saphyr without the removal. The removal matters only for yaml-rust2, which keeps the BOM.

**What the review did not cover.** It did not audit E6b, E6c, E10, E11 or L6, which were added after run 2. After the review I ran one mutation test on each of E6b, E6c, E10 and E11, in scratch copies. Each one failed for both candidates, so each can fail: a wrong pinned position for E6b and E6c, a wrong expected position for E10, and a NUL-free input for E11. L6 is information only. The raw run 1 output was not saved as a file, so the run 1 mechanism was checked only by reverting the fix (M5).

**What this means for the decision.** The technical result stands. saphyr passes every required check, and yaml-rust2 fails E11. The licence condition was open when the review was written. It was settled on 2026-11-28, when the owner added Unicode-3.0 to ADR-013's list, so the decision is final.

**A judgement call on E11.** A NUL check before parsing would also protect yaml-rust2. The spike does not test that. It requires the parser itself to be safe, because a parser that silently drops data would need a guard everywhere it is used. The tie-break, rule 2 (L1 to L3), would also choose saphyr.

## How to reproduce

```text
cd spikes/yaml-parser
cargo run --release
```

The output matches [results/run-4.md](results/run-4.md). `Cargo.lock` pins the versions. Build output goes to a target folder outside the repository.
