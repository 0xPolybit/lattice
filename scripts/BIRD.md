# A public benchmark: BIRD Mini-Dev

Can an assistant answer hard questions about real databases with only the Lattice tools, on an
ontology that nobody edited? Measured on 28 December 2026 at 937f0a9 with `scripts/benchmark_bird.py`,
using Claude Haiku 5.5 through Claude Code on one Windows x64 machine.

[BIRD Mini-Dev](https://huggingface.co/datasets/birdsql/bird_mini_dev) has 500 questions about 11
SQLite databases, written and answered by others. We asked 180 of them, once each.

| | SQL | Lattice |
| --- | ---: | ---: |
| Right answers, 120 questions we had learned from | 98 | 94 |
| Right answers, 60 new questions | 45 | 49 |
| Right answers, all 180 | 143 | 143 |
| Tokens per question, median | 25,146 | 71,158 |
| Seconds per question, median | 7.9 | 17.1 |
| Cost of all 180, USD | 0.38 | 1.85 |

**Both give as many right answers, and SQL is faster and cheaper.** The 60 new questions had no part in
any change to Lattice, so they are the fairer comparison, but a lead of 4 there can be chance. A model
that writes SQL needs fewer steps: 3 turns to Lattice's 10. Lattice does not run the model's own SQL,
and every number comes from a definition that a person can read, but this benchmark does not measure
what that is worth.

Three Lattice questions made up 0.89 of the 1.85 dollars. In those the model read hundreds of rows to
work out what no single query gives.

## What the benchmark changed

The same 120 questions, asked of three builds:

| | 1076c81 | f6e60ed | 937f0a9 |
| --- | ---: | ---: | ---: |
| Right answers of Lattice | 65 | 92 | 94 |

- **f6e60ed** keeps links between tables that `lattice draft` lost: those that lead to another unique
  column than the primary key, those in a column named `ID`, and those beside a column of the same name.
- **937f0a9** counts different values, as in `distinct:customer.id`. Of the 8 questions that seemed to
  need this, 5 are now right. Others went wrong that had been right, so the total moved little.

## What Lattice still gets wrong

- **The latest row of each**, such as every player's newest rating, needs a query for each one.
- **Different things cannot be averaged in one step**, such as the age of the users who wrote some
  comments. A user with ten comments counts ten times.
- **Groups could not be filtered by their total**, such as the customers who used less than 30,000.
  Since this test, `--having` does that. Counting the groups that are left still needs a second step, and
  an assistant gets all of them: 25,023 customers for that question.
- **Numbers kept as text** are compared as text.

Lattice gave up on 6 of the 180 questions, and SQL on 2. Most of the other mistakes are readings of the
question that differ from the reference answer. On 21 questions both were wrong.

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
- Each question was asked once. SQL did not change between two runs of the same 120 questions and got 98
  right both times, but 9 answers became right and 9 wrong. A difference of a few answers can be chance.
- It covers one small model, and the databases have few tables and mostly declare their links.

## Repeating it

The questions, and what the tools answer, are sent to the model's provider, so the script asks you to
agree with `--yes`. It downloads 350 MB, and needs 2 GB.

```sh
cargo build --release --locked -p lattice-ontology --features sqlite --bin lattice
python scripts/benchmark_bird.py --data ../bird --yes --sample 180
```

`--sample 500` asks every question that has a short answer. The benchmark is by the BIRD team, under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/):

> Jinyang Li et al. *Can LLM Already Serve as a Database Interface? A BIg Bench for Large-Scale
> Database Grounded Text-to-SQLs.* Advances in Neural Information Processing Systems 36, 2024.
