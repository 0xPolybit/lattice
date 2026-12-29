# A public benchmark: BIRD Mini-Dev

Can an assistant answer hard questions about real databases with only the Lattice tools, on an
ontology that nobody edited? Measured on 29 December 2026 at 244a874 with `scripts/benchmark_bird.py`,
using Claude Haiku 5.5 through Claude Code on one Windows x64 machine.

[BIRD Mini-Dev](https://huggingface.co/datasets/birdsql/bird_mini_dev) has 500 questions about 11
SQLite databases, written and answered by others. We asked 240 of them, once each.

| | SQL | Lattice |
| --- | ---: | ---: |
| Right answers | 187 | 194 |
| Tokens per question, median | 26,817 | 72,897 |
| Seconds per question, median | 7.3 | 16.9 |
| Cost of all 240, USD | 0.67 | 1.44 |

**Both give about as many right answers, and SQL is faster and cheaper.** Lattice is 7 ahead here and was 2
behind the day before, which is within what chance gives. We have also learned from these questions, so
they are no longer new to Lattice. A model that writes SQL needs fewer steps: 3 turns to Lattice's 10.
Lattice does not run the model's own SQL, and every number comes from a definition that a person can read,
but this benchmark does not measure what that is worth.

## What the benchmark changed

The same questions, asked of five builds:

| Right answers of Lattice | 1076c81 | f6e60ed | 937f0a9 | cc3f533 | 244a874 |
| --- | ---: | ---: | ---: | ---: | ---: |
| The first 120 | 65 | 92 | 94 | 95 | 95 |
| All 240 | | | | 188 | 194 |

- **f6e60ed** keeps links between tables that `lattice draft` lost: those that lead to another unique
  column than the primary key, those in a column named `ID`, and those beside a column of the same name.
- **937f0a9** counts different values, as in `distinct:customer.id`. Of the 8 questions that seemed to
  need this, 5 were then right. Others went wrong that had been right, so the total moved little.
- **cc3f533** keeps the groups whose total matches with `--having`, and counts them with
  `--count-groups`. This did not measurably change the number of right answers.

- **244a874** picks the latest record of each with `--latest` and `--for-each`. The model used it for 8
  questions, and 7 were right. Four of those, 174, 185, 188, and 193, had been wrong.

Only the first step is larger than chance in the total: from cc3f533 to 244a874, 18 answers became right and
12 wrong. In the last run the model used `distinct:` for 102 of the 240 questions, `count_groups` for 20,
and `having` for 11.

## What Lattice still gets wrong

- **Different things cannot be averaged in one step**, such as the age of the users who wrote some
  comments. A user with ten comments counts ten times.
- **Numbers kept as text** are compared as text.

Lattice gave up on 3 of the 240 questions, and SQL on 1. Most of the other mistakes are readings of the
question that differ from the reference answer. On 27 questions both were wrong.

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
- Each question was asked once. SQL did not change between the last two runs of these 240 questions, but 15
  answers became right and 18 wrong. A difference of a few answers can be chance.
- Questions 40 and 229 were asked just after the others. Their reference SQL is slow, and the script had
  left them out on a busy machine. It now waits longer.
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
