# Security and privacy

Lattice runs on your machine. It needs no server or account and sends no usage data.

## When data leaves your machine

| Action | Where data can go |
|---|---|
| `draft` with a remote model | Your documents go to that endpoint, only after you consent on that run |
| `lock` with a Git import | Fetches from the repository you named |
| `ingest --plugin` | Anywhere the plugin chooses: plugins are not sandboxed |
| `mcp` | The assistant reads your project and may send what it reads to its model |

Everything else works offline.

## What Lattice will not do

- Execute anything found in your ontology, records, documents, or model replies.
- Install packages, run their code, or search your machine for plugins.
- Write an API key into a project file, log, or cache.
- Let an AI assistant change your project over MCP.

## Looking after your data

Records about people are personal data. Lattice **does not encrypt them**; use disk encryption and folder permissions, and keep private records out of shared repositories.

- `lattice forget` removes one record's lines and the SQLite cache. Older copies remain in Git history until you rewrite it.
- `.lattice/` holds indexes, ingested text, and cached model replies. Git ignores it in projects made with `lattice init`, and it is safe to delete.
- The [explorer](explorer.md) address contains a token; anyone who has it while it runs can read your records.
- Lattice does not remove personal data from ingested documents.

Releases carry SHA-256 checksums, which the install script verifies. They are not signed yet.

## Licence

Lattice is MIT licensed. Ontology packages you import keep their own licences.

## Report a vulnerability

Contact the repository owner privately rather than opening a public issue.
