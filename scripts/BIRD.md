# A public benchmark: BIRD Mini-Dev

Can an assistant answer hard questions about real databases with only the Lattice tools, on an
ontology that nobody edited? Measured on 28 December 2026 at cc3f533 with `scripts/benchmark_bird.py`,
using Claude Haiku 5.5 through Claude Code on one Windows x64 machine.

[BIRD Mini-Dev](https://huggingface.co/datasets/birdsql/bird_mini_dev) has 500 questions about 11
SQLite databases, written and answered by others. We asked 240 of them, once each.

| | SQL | Lattice |
| --- | ---: | ---: |
| Right answers, 180 questions we had learned from | 140 | 139 |
| Right answers, 60 new questions | 50 | 49 |
| Right answers, all 240 | 190 | 188 |
| Tokens per question, median | 24,675 | 64,886 |
| Seconds per question, median | 7.5 | 15.5 |
| Cost of all 240, USD | 0.50 | 1.53 |

**Both give about as many right answers, and SQL is faster and cheaper.** The 60 new questions had no
part in any change to Lattice, so they are the fairer comparison. A model that writes SQL needs fewer
steps: 3 turns to Lattice's 9. Lattice does not run the model's own SQL, and every number comes from a
definition that a person can read, but this benchmark does not measure what that is worth.

## What the benchmark changed

The same 120 questions, asked of four builds:

| | 1076c81 | f6e60ed | 937f0a9 | cc3f533 |
| --- | ---: | ---: | ---: | ---: |
| Right answers of Lattice | 65 | 92 | 94 | 95 |

- **f6e60ed** keeps links between tables that `lattice draft` lost: those that lead to another unique
  column than the primary key, those in a column named `ID`, and those beside a column of the same name.
- **937f0a9** counts different values, as in `distinct:customer.id`. Of the 8 questions that seemed to
  need this, 5 were then right. Others went wrong that had been right, so the total moved little.
- **cc3f533** keeps the groups whose total matches with `--having`, and counts them with
  `--count-groups`. This did not measurably change the number of right answers.

Only the first step is larger than chance. In the last run the model used `distinct:` for 100 of the 240
questions, `count_groups` for 15, and `having` for 11.

## What Lattice still gets wrong

- **The latest row of each**, such as every player's newest rating, needed a query for each one in these
  runs. `--latest` and `--for-each` came after them. Written by hand with those, questions 175, 185, 188,
  189, 193, and 443 give the reference answers; no model has been asked again.
- **Different things cannot be averaged in one step**, such as the age of the users who wrote some
  comments. A user with ten comments counts ten times.
- **Numbers kept as text** are compared as text.

Lattice gave up on 7 of the 240 questions, and SQL on 1. Most of the other mistakes are readings of the
question that differ from the reference answer. On 28 questions both were wrong.

## How it works

- "SQL" is one tool that runs read-only SQL, and the published description of the tables. "Lattice" is
  the read-only MCP server with `--database`. Both get the same questions, hints, and rules, may call
  their tools as often as they need, and get nothing from the user's own Claude Code settings.
- Each ontology is what `lattice draft` makes of the database without a model, with every proposal
  accepted. The published description of each column is added as if the database declared it, because
  SQLite cannot, and the SQL side gets the same text.
- The right answer is what the benchmark's own SQL gives. An answer is right when it has the same
  columns and rows, in any order. Numbers may differ by half a hundredth.

## What it does not show

- **It is not a score for the BIRD leaderboard.** Those are for all 500 questions, one answer without
  tools, and exact results. We left out the questions whose answer has more than 10 rows, as the model
  writes the rows out. The SQL side also scores above the published result for this model, probably because it
  can look at the data and try again.
- Each question was asked once. SQL did not change between two runs of the same 180 questions, but 13
  answers became right and 16 wrong. A difference of a few answers can be chance.
- It covers one small model, and the databases have few tables and mostly declare their links.

## Repeating it

The questions, and what the tools answer, are sent to the model's provider, so the script asks you to
agree with `--yes`. It downloads 350 MB, and needs 2 GB.

```sh
cargo build --release --locked -p lattice-ontology --features sqlite --bin lattice
python scripts/benchmark_bird.py --data ../bird --yes --sample 240
```

`--sample 500` asks every question that has a short answer. The benchmark is by the BIRD team, under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/):

> Jinyang Li et al. *Can LLM Already Serve as a Database Interface? A BIg Bench for Large-Scale
> Database Grounded Text-to-SQLs.* Advances in Neural Information Processing Systems 36, 2024.
