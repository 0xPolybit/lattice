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

## Reproduce

From the repository root:

```bash
cargo build --release --locked -p lattice-ontology --bin lattice
python scripts/benchmark_records.py --runs 5
```

The script reports the hardware, data size, tool version and commit, first-query latency, warm latencies, warm median, result count, and index size. `--records` and `--runs` can be changed for local experiments.
