"""Lattice for Python: read, check, query, change, and export an ontology design written in plain YAML.

The library is a thin layer over the Rust core, so each call gives what the ``lattice`` command gives. Use
``Project.open`` to read a folder or a file and check it, and ``Project.from_text`` to check text that is
already in memory. The package also installs the ``lattice`` command, and ``run_cli`` runs it in this process.
"""

import sys

from ._lattice import (
    ExportError,
    LatticeError,
    Project,
    ValidationError,
    __version__,
    run_cli,
)

__all__ = [
    "ExportError",
    "LatticeError",
    "Project",
    "ValidationError",
    "__version__",
    "main",
    "run_cli",
]


def main():
    """The ``lattice`` command. It runs with the command-line arguments and exits with its exit code."""
    raise SystemExit(run_cli(sys.argv[1:]))
