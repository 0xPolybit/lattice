# Lattice Explorer

`lattice explore` opens your ontology and records in a browser on your own machine. It is read-only, needs no account or internet connection, and runs until you press Ctrl+C. It is on `main` and not yet in a release, so [build from source](10-install-and-distribution.md) to use it.

```sh
lattice init shop --template shop
cd shop
lattice add record Customer cust-001 --attrs '{"name":"Ada Lovelace","email":"ada@example.org"}'
lattice add record Order ord-100 --attrs '{"placed_at":"2026-01-15T10:00:00Z","status":"pending"}'
lattice link Order ord-100 customer cust-001
lattice explore
```

The command prints an address and opens it. Use `--no-open` to only print it, and `--port <PORT>` to choose the port.

## Pages

| Page | What it shows |
|---|---|
| Explorer | Records as a graph or a table. Untick a class to hide it, search IDs and values, or pick a date to see the records as they were then. Select a record to see its attributes, the records it links to, and the records that link to it. |
| Ontology | Classes and their relations, with attribute types, required and unique fields, allowed values, and descriptions. |
| Questions | Each question in `competency-questions.json` as pass or fail, with expected and actual rows. An unexpected row opens its record. |
| Checks | What `lattice check` and `lattice check-data` find, with links to the records named. |

Press Refresh after changing files. The graph starts with a sample of up to 60 records; select one and choose **Show links in graph** to see more. A record lists up to 50 linked records for each relation and counts the rest.

## Privacy

Only your machine can reach the page, and it writes nothing. The address holds a token made for that run: anyone who has it while the command runs can read your records, so do not share it. See [security and privacy](11-security-and-privacy.md#the-web-explorer) and [ADR-024](14-decisions.md#adr-024--a-read-only-web-explorer-on-this-machine-only).

## Large projects

The command keeps the whole project in memory, about as much as `lattice check-data` needs. The first page load reads every log. See the [timings for a million records](phase1-benchmark.md#explorer).
