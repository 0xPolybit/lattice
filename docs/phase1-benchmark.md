# Phase 1 · JSONL query benchmark

- **Run date:** 2026-12-03 UTC
- **Lattice:** `0.1.0`, commit `140d1e31af9e9322d9a2fc92dfb3395eddc16a41`
- **Result:** one million JSONL operations; median selective-query time `4.094 s`.

## Hardware

- HP EliteBook 845 G11
- AMD Ryzen 7 8840HS with Radeon 780M Graphics; 8 cores / 16 logical CPUs
- 31.3 GiB RAM
- Samsung NVMe SSD, 512 GB
- Windows 11 Home Single Language, build `10.0.26300`

## Method

The benchmark creates one class log with one million `put` operations, each containing an integer `bucket` and string `label`. The log is `117,790,000` bytes (`112.3 MiB`). Every event uses the same RFC 3339 timestamp. The selective query is `Item where bucket=42`; it returns 1,000 records.

Each run starts a new release CLI process and measures the complete `query --format json` command: process startup, JSONL replay, filtering, and output serialization. No query index is used in this version. The data is generated in a temporary project and removed when the script exits. The script does not flush the operating system's file cache between runs.

| Run | Time |
|---|---:|
| 1 | 4.072 s |
| 2 | 4.094 s |
| 3 | 5.005 s |
| **Median** | **4.094 s** |

The median corresponds to about 244,000 replayed operations per second for this query path. This is an observed result on the listed machine, not a general performance guarantee. The roadmap requires a recorded million-operation benchmark but does not set a pass/fail latency threshold; the data provides a baseline for later indexing or storage decisions.

## Reproduce

From the repository root:

```sh
cargo build --release --locked -p lattice-ontology --bin lattice
python scripts/benchmark_records.py
```

The script reports the dataset size, hardware, tool version and commit, result count, and each query time. `--records` and `--runs` can be changed for local experiments.
