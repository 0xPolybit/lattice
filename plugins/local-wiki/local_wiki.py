#!/usr/bin/env python3
"""Local Markdown wiki-folder source plugin for Lattice protocol v1.

This is a separate package: it uses only the Python standard library, imports
no Lattice code, makes no network call, and reads only the folder named in the
request. It is unsandboxed, like every Lattice source plugin.
"""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path
from typing import Sequence

PROTOCOL = 1
NAME = "local-wiki"
DESCRIPTION = (
    "Reads Markdown notes from a local wiki folder as Lattice documents. "
    "Offline, no network, read-only, and unsandboxed."
)
MAX_REQUEST_BYTES = 64 * 1024


def diagnostic(message: str) -> None:
    print(f"local-wiki: {message}", file=sys.stderr, flush=True)


def describe() -> int:
    print(
        json.dumps(
            {
                "protocol": PROTOCOL,
                "name": NAME,
                "description": DESCRIPTION,
                "capabilities": ["documents"],
            },
            ensure_ascii=False,
        ),
        flush=True,
    )
    return 0


def read_request() -> dict[str, object] | None:
    raw = sys.stdin.buffer.readline(MAX_REQUEST_BYTES + 1)
    if not raw:
        diagnostic("expected one JSON request line on standard input")
        return None
    if len(raw) > MAX_REQUEST_BYTES:
        diagnostic("request line is too large")
        return None
    try:
        value = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        diagnostic(f"request is not valid UTF-8 JSON: {error}")
        return None
    if not isinstance(value, dict):
        diagnostic("request must be one JSON object")
        return None
    allowed = {"protocol", "input"}
    unknown = sorted(set(value) - allowed)
    if unknown:
        diagnostic(f"unknown request field '{unknown[0]}'")
        return None
    if "protocol" not in value:
        diagnostic("request is missing required field 'protocol'")
        return None
    if value["protocol"] != PROTOCOL or isinstance(value["protocol"], bool):
        diagnostic(
            f"unsupported protocol {value['protocol']!r}; expected protocol {PROTOCOL}"
        )
        return None
    if "input" not in value:
        diagnostic("request is missing required field 'input'")
        return None
    if not isinstance(value["input"], str) or not value["input"]:
        diagnostic("request field 'input' must be a non-empty folder path string")
        return None
    return value


def wiki_files(root: Path) -> list[Path]:
    files: list[Path] = []
    for directory, dirnames, filenames in os.walk(root, followlinks=False):
        current = Path(directory)
        dirnames[:] = sorted(
            name
            for name in dirnames
            if not name.startswith(".") and not (current / name).is_symlink()
        )
        for filename in sorted(filenames):
            if filename.startswith(".") or not filename.lower().endswith(".md"):
                continue
            path = current / filename
            if path.is_symlink():
                continue
            files.append(path)
    files.sort(key=lambda path: path.relative_to(root).as_posix())
    return files


def emit_documents(root: Path) -> int:
    if not root.is_dir():
        diagnostic(f"input folder '{root}' does not exist or is not a folder")
        return 1
    files = wiki_files(root)
    if not files:
        diagnostic("no Markdown (.md) files were found in the wiki folder")
        return 1
    for path in files:
        relative = path.relative_to(root).as_posix()
        try:
            text = path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError) as error:
            diagnostic(f"cannot read '{relative}' as UTF-8: {error}")
            return 1
        document = {
            "id": f"doc:wiki:{relative}",
            "source": relative,
            "text": text,
            "metadata": {"plugin": NAME, "path": relative},
        }
        print(json.dumps(document, ensure_ascii=False), flush=True)
    return 0


def main(argv: Sequence[str] | None = None) -> int:
    arguments = list(sys.argv[1:] if argv is None else argv)
    if arguments == ["--describe"]:
        return describe()
    if arguments:
        diagnostic("expected no arguments, or --describe")
        return 1
    request = read_request()
    if request is None:
        return 1
    return emit_documents(Path(request["input"]))


if __name__ == "__main__":
    raise SystemExit(main())
