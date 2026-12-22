# Explore in a browser

`lattice explore` opens your ontology and records in a browser on your own machine. It is read-only, needs no account or internet connection, and runs until you press Ctrl+C. Until the next release it needs a [source build](install.md#build-from-source).

```sh
cd shop
lattice explore
```

The command prints an address and opens it. Use `--no-open` to only print it, and `--port 4320` to choose the port.

## Pages

| Page | What it shows |
|---|---|
| Explorer | Records as a graph or a table |
| Ontology | Classes and their relations, with types, required and unique fields, allowed values, and descriptions |
| Questions | Each [competency question](testing.md) as pass or fail, with expected and actual rows |
| Checks | What `lattice check` and `lattice check-data` find, with links to the records named |

On the Explorer page you can:

- untick a class to hide it
- search ids and values
- pick a date to see the records as they were then
- select a record to see its attributes, what it links to, and what links to it

Press **Refresh** after changing files. The graph starts with up to 60 records; select one and choose **Show links in graph** to see more. A record lists up to 50 linked records for each relation and counts the rest.

## Privacy

Only your machine can reach the page, and it writes nothing. The address holds a token made for that run: anyone who has it while the command runs can read your records, so do not share it.

The command keeps the whole project in memory, about as much as `lattice check-data` uses.

## Next

[Save a question](testing.md) so that it shows on the Questions page.
