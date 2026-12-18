# Local drafting comparison

The offline heuristic and Qwen2.5 1.5B Instruct Q4_K_M ran on the same three synthetic domains with a minimum of two supporting documents per proposal. The paired run checked every emitted draft with Lattice. The reference designs are AI-authored, and the reported times cover draft generation on this Windows machine. Human review time and acceptance were outside this run.

| Domain | Expected constructs | Heuristic recovered | Local model recovered | Heuristic / model time |
| --- | ---: | ---: | ---: | --- |
| Clinic appointments | 10 | 10 | 3 classes | 0.050 s / 24.056 s |
| Library lending | 11 | 11 | 3 classes | 0.039 s / 87.747 s |
| Product catalog | 7 | 7 | 1 class | 0.037 s / 74.675 s |

The heuristic matched all reference construct names but matched the full field specification for zero of 15 attributes and one of five relations. The model draft contained seven of eight reference classes and no attributes or relations. Its 19 rejected proposals in the library and catalog are separate from the emitted schema. Across accepted and rejected proposals, all 67 model quotes and all 92 heuristic quotes matched their recorded source lines. That metric checks traceability of quotes. It does not show that the quotes establish the proposed semantics or supply all required constraints.

For these fixtures, keep the heuristic as the quicker starting point and review its field constraints. This single small model and fixed synthetic corpus do not establish how other models or real documents perform.

## Reproduce the run

- Runtime: [llama.cpp b13435](https://github.com/ggml-org/llama.cpp/releases/tag/b13435), Windows x64 CPU, eight threads, 4,096 context tokens, and one slot.
- Model: [Qwen2.5 1.5B Instruct GGUF](https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/tree/91cad51170dc346986eccefdc2dd33a9da36ead9), revision `91cad51170dc346986eccefdc2dd33a9da36ead9`, file `qwen2.5-1.5b-instruct-q4_k_m.gguf`. SHA-256 `6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e`.

```sh
llama-server -m qwen2.5-1.5b-instruct-q4_k_m.gguf --alias qwen2.5-1.5b-instruct-q4_k_m --host 127.0.0.1 --port 18765 -t 8 -c 4096 -np 1 -ngl 0
python -B scripts/evaluate_drafting.py --provider openai-compatible --model qwen2.5-1.5b-instruct-q4_k_m --base-url http://127.0.0.1:18765/v1 --output comparison.json
```

The model server listened on loopback. The [machine-readable report](../evaluation/phase1/local-qwen-comparison.json) includes the measured outputs and source and reference hashes. Use the [evaluation guide](../evaluation/phase1/README.md) to save bundles for a later review study.
