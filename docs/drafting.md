# Draft from documents

If you have documents or tables but no ontology yet, Lattice can propose a first one. It only proposes: you accept or reject each item, with the source quote in front of you.

## The steps

```sh
lattice init notes
cd notes
mkdir docs
```

Put your files in `docs/`. For this example, `docs/library.md`:

```text
A Member has a name and an email.
A Member borrows a Book.
A Book has a title.
```

and `docs/books.csv`:

```text
id,title,year
b1,Emma,1815
```

```sh
lattice ingest ./docs --as documents
lattice draft --provider none
lattice review draft/
lattice check
```

1. `ingest` reads the files into `.lattice/ingest/documents.jsonl`. See [sources](sources.md) for chat exports, Git, and PDF.
2. `draft` writes a new `draft/` folder. It never touches `ontology.yaml`.
3. `review` shows each proposal and applies the ones you accept.

A review card looks like this:

```text
class Book — supported by 2 document(s)
  books.csv:1  "id,title,year"
  library.md:2  "Book"
Choose [a]ccept, [r]eject, or [q]uit:
```

`a` accepts, `r` rejects and remembers it, `q` stops. At the end Lattice shows every change and asks before writing. Accepted additions never replace your project's name, version, or namespace.

## What is in `draft/`

| File | Contents |
|---|---|
| `ontology.yaml` | The proposed design |
| `evidence.jsonl` | Every quote, with file and line |
| `rejected.jsonl` | Dropped proposals, and why |
| `report.md` | Counts, provider, model, and time taken |
| `questions.jsonl` | Doubts to settle during review |

`draft/` must be new or empty. Move or remove it before drafting again.

## Without a model

`--provider none` (the default) works offline with simple rules:

- Capitalised phrases become class candidates.
- Phrases such as "has" or "contains" suggest attributes.
- Each CSV, JSON, or JSON Lines table becomes a class: `orders.csv` gives `Order`, its columns become typed attributes, and a `customer_id` column becomes a relation when there is a `customers` table.

It does not recognise synonyms. Expect to reject some proposals.

## With a model

```sh
# A local Ollama server: documents stay on your machine
lattice draft --provider ollama --model llama3.1

# Any OpenAI-compatible service
LATTICE_API_KEY=... lattice draft --provider openai-compatible --model <model> --base-url <url>
```

A remote endpoint receives your text, so Lattice lists the files and asks for consent **every time**. In scripts, pass `--consent-hosted`. The key is read from `LATTICE_API_KEY` and is never written to a file.

`--max-tokens` limits the reply for each chunk. Replies are cached in `.lattice/cache/model-responses/`; that folder can contain quotes from your documents.

## Support threshold

A proposal needs an exact quote from a source file. Its **support** is the number of documents that back it. With five or more documents it needs two; otherwise one. Change it with `--min-support`:

```sh
lattice draft --min-support 3
lattice review draft/ --accept-all
```

`--accept-all` accepts everything that qualifies but still asks before writing. A quote proves the words are in your documents, not that the proposal is right.

## Next

[Read more kinds of documents](sources.md), then [check your records](records.md).
