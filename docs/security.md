# Security and privacy

Lattice runs on your machine. It needs no server or account and sends no usage data.

## When data leaves your machine

| Action | Where data can go |
|---|---|
| `draft` with a remote model | Your documents go to that endpoint, only after you consent on that run |
| `--database env:NAME`, `ingest env:NAME` | Connects to the PostgreSQL server whose address you put in that variable |
| `lock` with a Git import | Fetches from the repository you named |
| `ingest --plugin` | Anywhere the plugin chooses: plugins are not sandboxed |
| `mcp` | The assistant reads your project, and the database you name with `--database`, and may send what it reads to its model |
| `explore` chat | The same, for the agent you choose, after you agree |

Everything else works offline.

## What Lattice will not do

- Execute anything found in your ontology, records, documents, or model replies.
- Install packages, run their code, or search your machine for plugins.
- Write an API key, or the address and password of a database, into a project file, log, or cache.
- Change a database. It reads SQLite files and PostgreSQL servers in read-only mode.
- Let an AI assistant change your project. It can suggest a change; a person applies it.

## Looking after your data

Records about people are personal data. Lattice **does not encrypt them**; use disk encryption and folder permissions, and keep private records out of shared repositories.

- `lattice forget` removes one record's lines, waiting suggestions that name it, and the SQLite cache. Older copies remain in Git history until you rewrite it.
- `.lattice/` holds indexes, ingested text, and cached model replies. Git ignores it in projects made with `lattice init`, and it is safe to delete.
- The [explorer](explorer.md) address contains a token; anyone who has it while it runs can read and change your project. `--read-only` turns off changes and chat.
- Record text can try to give an assistant orders. This is why suggestions need your review, and why each agent gets as few tools as it allows. Codex can still read other files on your computer.
- Lattice does not remove personal data from ingested documents.

Releases carry SHA-256 checksums, which the install script verifies. They are not signed yet.

## Licence

Lattice is MIT licensed. Ontology packages you import keep their own licences.

## Report a vulnerability

Contact the repository owner privately rather than opening a public issue.
