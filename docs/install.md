# Install

Lattice is one command, `lattice`. Install the Windows release, or build from source on any system with Rust.

## Windows x64 release

Install the v0.3.0 CLI from PowerShell without a Rust toolchain.

```powershell
& ([scriptblock]::Create((Invoke-RestMethod 'https://raw.githubusercontent.com/0xPolybit/lattice/v0.3.0/scripts/install-windows.ps1'))) -Version v0.3.0
```

The script downloads the ZIP and its SHA-256 checksum from the [release page](https://github.com/0xPolybit/lattice/releases/tag/v0.3.0), verifies them, copies `lattice.exe` into your local app data, and adds that folder to your user `PATH`. Open a new terminal afterwards.

## Build from source

You need a current stable Rust toolchain. On Windows you also need the Microsoft C++ build tools. The first build takes several minutes.

```sh
cargo install --git https://github.com/0xPolybit/lattice.git --locked
```

Or from a clone, which also gives you the example projects:

```sh
git clone https://github.com/0xPolybit/lattice.git
cd lattice
cargo install --path crates/lattice-ontology --locked
```

To replace an older copy, add `--force`.

## Check the install

```sh
lattice --version
lattice --help
```

## Common problems

| Problem | What to do |
|---|---|
| The terminal does not recognise `lattice` | Open a new terminal, so that it reads the new `PATH` |
| `linker 'link.exe' not found` while building on Windows | Install the Microsoft C++ build tools |
| `no ontology.yaml here` | Run the command inside a project folder, or make one with `lattice init <folder>` |

## Python and Node libraries

The libraries are not on PyPI or npm yet. Build them from a clone.

```sh
# Python 3.10 or later. This also installs the lattice command.
python -m pip install ./bindings/python
```

```sh
# Node 20.17 or later
cd bindings/node
npm ci
npm run build

# then, in your application folder
npm install /path/to/lattice/bindings/node
```

See [Python, Node, and Rust](libraries.md) for how to use them.

## Optional features

Two features are off when you build from source, unless you ask for them. Releases after v0.3.0 include `sqlite`.

| Feature | What it adds | Build |
|---|---|---|
| `sqlite` | [Importing from a SQLite database](import.md#sqlite), [querying one](tables.md#query-the-database), [drafting from one](sources.md#sqlite), and a SQLite cache for repeated [queries](query.md) | `cargo install --path crates/lattice-ontology --locked --features sqlite` |
| `sparql` | [SPARQL queries](export.md#sparql) over the ontology | `cargo install --path crates/lattice-ontology --locked --features sparql` |

## Uninstall

If you installed with Cargo, run `cargo uninstall lattice-ontology`. With pip, run `pip uninstall lattice-ontology`. For the Windows installer, delete `%LOCALAPPDATA%\Lattice` and remove its `bin` folder from your `PATH`.
