"""Lattice for Python: read, check, query, change, and export an ontology design written in plain YAML.

The library is a thin layer over the Rust core, so each call gives what the ``lattice`` command gives. Use
``Project.open`` to read a folder or a file and check it, and ``Project.from_text`` to check text that is
already in memory.
"""

from ._lattice import ExportError, LatticeError, Project, ValidationError, __version__

__all__ = ["ExportError", "LatticeError", "Project", "ValidationError", "__version__"]
