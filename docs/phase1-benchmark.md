# Phase 1 · JSONL query benchmark

## Indexed query result

- **Run date:** 2026-12-12 UTC
- **Lattice:** `0.1.0`, commit `c0a8cc81e8452955059741d8eab784044d543f1a`
- **Target:** median under one second for a repeated selective equality query over one million operations
- **Result:** warm median `0.446 s` across four runs; target met
- **First query after a data change:** `6.723 s`, including index construction

### Hardware and data

- HP EliteBook 845 G11
- AMD Ryzen 7 8840HS with Radeon 780M Graphics; 8 cores / 16 logical CPUs
- 31.3 GiB RAM
- Windows 11 Home Single Language, build `10.0.26300`
- One class log with 1,000,000 `put` operations; `117,790,000` bytes (`112.3 MiB`)
- Selective query: `Item where bucket=42`; 1,000 records returned
- Rebuildable query index: `61,741,230` bytes (`58.9 MiB`)

### Method and results

The benchmark creates a temporary project and invokes a new release CLI process for each query. The first query builds `.lattice/records-index.bin`; the next four validate the index against the schema and JSONL log, then use it. Timings include process startup, source-file fingerprinting, query execution, and output serialization. The script does not clear the operating system file cache. The temporary project is removed after the run.

| Run | Mode | Time |
|---|---|---:|
| 1 | Build index and query | 6.723 s |
| 2 | Warm index | 0.418 s |
| 3 | Warm index | 0.475 s |
| 4 | Warm index | 0.414 s |
| 5 | Warm index | 0.487 s |
| **Warm median** | | **0.446 s** |

The index file is about 52% of the source log size. When schema or record logs change, Lattice rebuilds it on the next eligible current-state equality query. JSONL remains authoritative; the index is derived and can be deleted safely.

The under-one-second target applies to repeated selective queries while the index is current. The first query after a data change takes longer than the unindexed baseline because it constructs the index. The measurement is specific to this machine and dataset, not a general performance guarantee.

## Historical unindexed baseline

- **Run date:** 2026-12-03 UTC
- **Lattice:** `0.1.0`, commit `20dd98c23f64fcc4d95e71405f500378b6c271c6`
- **Data and query:** same one-million-operation setup; 1,000 matching records
- **Median:** `3.945 s` across three runs
- **Method:** full JSONL replay for each query; no query index

This baseline motivated the rebuildable index. Its result is retained so later versions can compare both warm latency and first-build cost.

## v0.1.1 command benchmark

- **Run date:** 2026-12-21 UTC
- **Lattice:** `0.1.0`, release build (v0.1.1 work in progress)
- **Hardware:** same AMD Ryzen 7 8840HS, 31.3 GiB RAM, Windows 11 machine as above
- **Generated project:** 200,000 `Item` records, 27,958,000-byte JSONL log, three required attributes including one unique string
- **Import input:** 200,000 rows, 12,358,021-byte CSV; 1,000 rows for the shop example
- **Shop example:** 7 records
- **Method:** one warm-up run per command, then three timed runs; a new release CLI process for each command; median wall time and highest peak working set.

| Command (200,000 records) | Before | After |
|---|---|---|
| `check` | 0.012 s · 7 MB | 0.013 s · 7 MB |
| `check-data` | 0.939 s · 362 MB | 1.031 s · 362 MB |
| `import` | 4.283 s · 1409 MB | 4.203 s · 1185 MB |
| `query` (`code=...`, replay) | 0.797 s · 358 MB | 0.835 s · 358 MB |
| `test` | 3.203 s · 363 MB | 1.315 s · 388 MB |
| `show-record` | 1.025 s · 561 MB | 0.075 s · 36 MB |
| Impact report | 11.271 s · 18 MB | 5.911 s · 18 MB |
| MCP `run_questions` | 3.137 s · 362 MB | 1.177 s · 364 MB |

The shop example stayed at 0.25 s or less for every command after the pass (impact report 0.246 s; `import` with 1,000 rows 0.145 s; other commands at most 0.019 s), with peak working set at most 18 MB.

The gains come from reading records once per question suite instead of once per question (MCP `run_questions` and `test`), looking up one record through an existing query index in `show-record` without building one, consuming imported rows instead of cloning each event, and reading drafted documents line by line. `check-data` and the replay path for `query` still read the whole JSONL log once, as before.

## Explorer

`lattice explore`, release build, on a generated project of one million `Item` records, each linked to one of 1,000 `Group` records (2 million log operations). One run on 2026-12-22, Windows 11, on the development machine.

| Request | Time |
|---|---|
| First load, which reads every log | 4.5 s |
| Project summary after that | 0.08 s |
| Graph sample of 60 records | 0.04 s |
| Table page of 50 records | 0.08 s |
| Search for one ID | 0.47 s |
| One record with its links | 0.01 s |
| Checks | 1.5 s |

Peak memory was 3,548 MB; `lattice check-data` on the same project peaked at 3,482 MB.

## Reproduce

From the repository root:

```bash
cargo build --release --locked -p lattice-ontology --bin lattice
python scripts/benchmark_records.py --runs 5
python scripts/benchmark_records.py --suite commands
```

The default suite reports the hardware, data size, tool version and commit, first-query latency, warm latencies, warm median, result count, and index size. `--suite commands` reports the command table above for the shop example and a generated 200,000-record project, including peak working set and `--time-limit` for the local check guard. `--records` and `--runs` can be changed for local experiments.
