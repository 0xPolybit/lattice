# Answers with and without Lattice

Does an assistant answer better with Lattice than with the same data in plain tables? Measured on
24 December 2026 at a2c4904 with `scripts/measure_answers.py`, using Claude Haiku 5.5 through Claude
Code on one Windows x64 machine. Each of 12 questions was asked three times.

| | 400 orders: tables | 400 orders: Lattice | 5,000 orders: tables | 5,000 orders: Lattice |
| --- | ---: | ---: | ---: | ---: |
| Right answers | 35 of 36 | 36 of 36 | 33 of 36 | 36 of 36 |
| Tokens per question, median | 36,685 | 29,761 | 48,260 | 40,412 |
| Seconds per question, median | 10.0 | 7.4 | 15.1 | 8.7 |
| Cost of all 36, USD | 0.21 | 0.07 | 0.63 | 0.08 |

With tables, every wrong answer was a sum of prices over many orders. The model got lookups,
counts, and filters right both ways. The clearest difference is cost: without Lattice the model
reads the rows and works through them itself. Most tokens in both columns are instructions and tool
descriptions that the model reads again on each turn, which are cheap, so the token counts differ
less than the cost does.

## How it works

- The data is a generated shop with 60 customers, 40 products, and the orders. The right answers are
  computed from the generated values, not by Lattice.
- "Tables" is one CSV file for each class, with current values only, which the model can list, read,
  and search. "Lattice" is the read-only MCP server. Both get the same questions and rules, and
  nothing from the user's own Claude Code settings.
- Tokens count everything the model read and wrote on all turns, cached or not.

## What it does not show

- Neither side could run code. A model that writes and runs a program over the CSV files can add up
  prices exactly, so do not read this as a comparison with such an agent.
- The questions were written for this test, by the authors of Lattice, on tidy generated data. With
  36 answers a side, a difference of one to three answers can be chance.
- It covers one model. Larger models make fewer mistakes with the tables, and cost more.
- A trial run before these measurements had 11 of 12 right on both sides. Lattice missed the question
  about one order because a query could not filter by id. That was fixed first, and these figures are
  from after the fix.

## Repeating it

The records are sent to the model's provider, so the script asks you to agree with `--yes`.

```sh
cargo build --release --locked -p lattice-ontology --bin lattice
python scripts/measure_answers.py --yes --runs 3
python scripts/measure_answers.py --yes --runs 3 --orders 5000
```

To measure your own project, write questions whose answers you know:

```json
[
  {"question": "How many orders are still pending?", "answer": 12},
  {"question": "Which customers have never ordered? Give the ids.", "answer": ["cust-007", "cust-019"]}
]
```

```sh
python scripts/measure_answers.py --yes --project ./my-project --questions questions.json
```
