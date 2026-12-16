# lattice-plugin-local-wiki

A separate reference source plugin for Lattice protocol version 1. It reads a
local folder of Markdown (`.md`) files and emits one Lattice document per file.
It uses only the Python standard library, imports no Lattice crate or module,
is read-only, and makes no network call.

- **Package:** `lattice-plugin-local-wiki` 0.1.0 (not published)
- **Licence:** MIT (see [LICENSE](LICENSE))
- **Protocol:** Lattice plugin protocol version 1 (`--describe` plus JSON Lines)
- **Requires:** Python 3.10 or newer

## Unsandboxed warning

This plugin is a separate executable running with your user permissions.
Lattice does not sandbox its filesystem, environment, or network access and
cannot stop it from reading files or using the credentials you expose to it.
Run only plugins you trust. This plugin itself reads only the input folder and
does not use the network or credentials, but Lattice cannot enforce that.

## Usage

From a Lattice project folder, pass an explicit path to the plugin and its wiki
folder. Lattice shows the executable path, `--describe` name/description, and
the unsandboxed warning, then asks for confirmation unless `--consent-plugin`
is given for that run:

```sh
lattice ingest ./wiki --plugin /path/to/local-wiki/local_wiki.py
lattice ingest ./wiki --plugin /path/to/local-wiki/local_wiki.py --consent-plugin
```

A `.py` plugin path is run with the `python` interpreter (`python3` on Unix)
without a shell. The plugin path itself must exist; Lattice never searches
`PATH`, scans for plugins, installs one, or saves consent. Lattice validates
every emitted document and replaces `.lattice/ingest/documents.jsonl`
atomically only after the plugin exits successfully with valid output.

Each Markdown file emits:

```json
{"id":"doc:wiki:handbook/customer.md","source":"handbook/customer.md","text":"Customer has an email address. Customer places Order.","metadata":{"plugin":"local-wiki","path":"handbook/customer.md"}}
```

Files are read recursively in sorted relative-path order. Hidden files and
folders and symbolic links are skipped. Directories must be UTF-8 Markdown
files; an unreadable or non-UTF-8 file, an empty folder, or a malformed
request is a non-zero exit with a diagnostic on standard error.

## Protocol

`local_wiki.py --describe` prints one JSON object on standard output:

```json
{"protocol":1,"name":"local-wiki","description":"Reads Markdown notes from a local wiki folder as Lattice documents. Offline, no network, read-only, and unsandboxed.","capabilities":["documents"]}
```

A normal invocation receives one JSON request line on standard input:

```json
{"protocol":1,"input":"./wiki"}
```

It rejects unknown fields, a missing `protocol` or `input`, and any protocol
other than `1`. Diagnostics go only to standard error. Documents are written
as one JSON object per line on standard output with the Lattice document
fields `id`, `source`, optional `time`, `text`, and `metadata`.

The checked-in `fixtures/wiki/` folder contains fictional sample notes.

## Offline tests

From the repository root:

```sh
python -m unittest discover -s plugins/local-wiki/tests -v
```

The tests run the plugin as a subprocess against the fixtures and temporary
folders. They need no network and no Lattice installation.
