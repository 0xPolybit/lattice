# Record performance on Windows x64

Measured on 22 December 2026 against main at 9477429 with release binaries.
Each row uses three runs per build, alternating builds. Times are median wall
seconds including startup. Memory is the largest peak process working set in
MiB. The file cache was left warm. Both binaries returned the same output.
These figures describe one machine. Background load affected absolute times.

| Case | Main seconds | Branch seconds | Main MiB | Branch MiB |
| --- | ---: | ---: | ---: | ---: |
| Validate 1M items | 5.753 | 2.056 | 1696.8 | 669.9 |
| Indexed bucket lookup, 1M items | 0.488 | 0.373 | 151.4 | 164.9 |
| Validate shop | 4.026 | 0.644 | 261.8 | 128.3 |
| Shop customer by email | 0.967 | 0.430 | 261.1 | 136.8 |
| Check 3,000 classes | 0.125 | 0.098 | 41.8 | 45.8 |
| Export those classes to OWL | 0.257 | 0.190 | 42.0 | 48.1 |

The item fixture has an integer bucket and a string label. The query used
`bucket=42` and a prebuilt records-index.bin. The shop fixture used the
example schema with 20,000 customers, 5,000 products and 50,000 orders,
each linked to a customer and up to three products. The wide schema has
200 enums, three local attributes and one relation per class.

A separate three-run sweep checked 25 cases including writes, seven export
formats and the nonzero formatting check. Exit codes, stdout, stderr and
written logs matched after removing log timestamps from the comparison.
Importing 200,000 CSV rows into 200,000 existing items went from 3.537 to
2.129 seconds and 1198.2 to 478.6 MiB. Those runs were taken in separate
sessions, so the timing is less reliable than the paired runs above.

## Repeating the comparisons

Build each revision with `cargo build --release --locked --bin lattice`.
Keep the binaries separate. For the standard record suite run
`python scripts/benchmark_records.py --records 1000000 --runs 3 --binary PATH`.
The scaled shop and wide fixtures were local experiments outside that suite.

For the cross-tool test, install rdflib==7.6.0 and pyoxigraph==0.5.14 in a
Python environment and run `python scripts/benchmark_lookup.py PATH` with
each release binary. The recorded run used Python 3.14.6.

| Fresh process, load and filter | Median seconds | Peak MiB |
| --- | ---: | ---: |
| Lattice performance branch | 0.036 | 17.3 |
| [PyOxigraph](https://pyoxigraph.readthedocs.io/en/stable/store.html) | 0.322 | 37.3 |
| [RDFLib](https://rdflib.readthedocs.io/en/stable/intro_to_sparql/) | 1.405 | 69.8 |

All three returned the same 100 IDs from 10,000 typed items. Lattice reads
JSONL plus YAML and emits full records. The Python processes import the
libraries, load 20,000 N-Triples statements into memory and run SPARQL for
IDs. Startup, formats and indexing differ. This measures a one-shot workflow
only. It says nothing about steady-state SPARQL, inference or SHACL validation.

## Remaining costs and constraints

- The CLI allocator and parallel parsing help large replays. Indexed reads
  and schema exports use more memory in these samples. Profile allocator
  retention separately before changing the index format.
- Import still stages encoded bytes until publication. Measure large rows
  before considering a temporary file. Preserve rollback and row diagnostics.
- MCP reopens the project for each tool call. Explorer refresh loads a new
  snapshot. Measure repeated requests and reload peaks before caching, since
  stale answers after external edits would change behavior.
- Ingestion reads complete text documents and some archive entries. Profile
  peak memory on long documents before changing chunking. Preserve source
  locations and evidence used by drafting.
- Python and Node share the Rust record code. The CLI allocator is specific
  to the executable. Binding runtime, browser rendering, remote models and
  optional SQLite performance were outside the timing comparison.
