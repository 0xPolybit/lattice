# A public benchmark: BIRD Mini-Dev

Can an assistant answer hard questions about real databases with only the Lattice tools, on an
ontology that nobody edited? Measured on 28 December 2026 at f6e60ed with `scripts/benchmark_bird.py`,
using Claude Haiku 5.5 through Claude Code on one Windows x64 machine.

[BIRD Mini-Dev](https://huggingface.co/datasets/birdsql/bird_mini_dev) has 500 questions about 11
SQLite databases, written and answered by others. We asked 120 of them, once each.

| | SQL | Lattice before | Lattice |
| --- | ---: | ---: | ---: |
| Right answers, first 60 questions | 50 | 35 | 46 |
| Right answers, 60 more questions | 48 | 30 | 46 |
| Right answers, all 120 | 98 | 65 | 92 |
| Tokens per question, median | 25,876 | 83,885 | 73,686 |
| Seconds per question, median | 8.2 | 17.4 | 16.6 |
| Cost of all 120, USD | 0.28 | 1.13 | 0.94 |

"Lattice before" is 1076c81. Reading its mistakes on the first 60 questions showed that `lattice draft`
lost links between tables: those that lead to another unique column than the primary key, those in a
column named `ID`, and those beside a column of the same name. The last column is after that was
fixed. The other 60 questions had no part in choosing the fixes, so they are the fairer comparison.

**SQL is still slightly ahead, and faster and cheaper.** On these questions, a model that writes SQL needs
fewer steps. Lattice does not run the model's own SQL, and every number comes from a definition that a
person can read, but this benchmark does not measure what that is worth.

## What Lattice still gets wrong

- **Different things cannot be counted or averaged in one step**, such as the players among many
  ratings, or the average age of the users who wrote some comments. The model must group and count
  the rows itself, or gives up.
- **The latest row of each**, such as every player's newest rating, needs a query for each one.
- **Numbers kept as text** are compared as text.

Lattice gave up on 8 of the 120 questions, and SQL on 1. The other mistakes are mostly readings of the
question that differ from the reference answer, and SQL makes many of the same ones.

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
- Each question was asked once. The same build got 32 and then 35 of the first 60 right, so a
  difference of a few answers can be chance.
- It covers one small model, and the databases have few tables and mostly declare their links.

## Repeating it

The questions, and what the tools answer, are sent to the model's provider, so the script asks you to
agree with `--yes`. It downloads 350 MB, and needs 2 GB.

```sh
cargo build --release --locked -p lattice-ontology --features sqlite --bin lattice
python scripts/benchmark_bird.py --data ../bird --yes --sample 120
```

`--sample 500` asks every question that has a short answer. The benchmark is by the BIRD team, under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/):

> Jinyang Li et al. *Can LLM Already Serve as a Database Interface? A BIg Bench for Large-Scale
> Database Grounded Text-to-SQLs.* Advances in Neural Information Processing Systems 36, 2024.
