#!/usr/bin/env python3
"""Build and install the default Lattice distribution on Windows x64."""

import json
import shutil
import struct
import sys
import tempfile
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True
from test_local import ROOT, SHOP, capture, run


NODE = ROOT / "bindings" / "node"
PART = "win32-x64-msvc"
MODULE = f"lattice-ontology.{PART}.node"


def check_cli(command: list[str], version: str, project: Path) -> None:
    actual = capture([*command, "--version"], cwd=project).strip()
    if actual != f"lattice {version}":
        raise SystemExit(f"Expected lattice {version}, got {actual!r}")
    run([*command, "check"], cwd=project)
    run([*command, "check-data"], cwd=project)


def check_rust(stage: Path, project: Path, version: str) -> None:
    prefix = stage / "rust"
    package = ["--manifest-path", "crates/lattice-ontology/Cargo.toml"]
    files = capture(["cargo", "package", "--locked", "--list", *package]).splitlines()
    if "LICENSE" not in files or (ROOT / "crates/lattice-ontology/LICENSE").read_bytes() != (ROOT / "LICENSE").read_bytes():
        raise SystemExit("The Rust source package must carry the repository LICENSE")
    run(["cargo", "install", "--locked", "--path", "crates/lattice-ontology", "--root", str(prefix)])
    check_cli([str(prefix / "bin" / "lattice.exe")], version, project)


def check_python(stage: Path, project: Path, version: str) -> None:
    run([sys.executable, "-m", "pip", "wheel", "--no-deps", "--wheel-dir", str(stage), "./bindings/python"])
    (wheel,) = stage.glob("lattice_ontology-*.whl")
    with zipfile.ZipFile(wheel) as archive:
        (licence,) = (name for name in archive.namelist() if name.endswith(".dist-info/licenses/LICENSE"))
        if archive.read(licence) != (ROOT / "LICENSE").read_bytes():
            raise SystemExit("The wheel LICENSE differs from the repository LICENSE")
    environment = stage / "python"
    run([sys.executable, "-m", "venv", str(environment)])
    python = str(environment / "Scripts" / "python.exe")
    run([python, "-m", "pip", "install", "--no-index", "--no-deps", str(wheel)])
    check_cli([str(environment / "Scripts" / "lattice.exe")], version, project)
    run([python, "-c", "from lattice_ontology import Project; p = Project.open('.'); "
         "assert p.is_valid() and 'Order' in p.classes()"], cwd=project)


def check_node(stage: Path, project: Path, version: str) -> None:
    shutil.copyfile(ROOT / "LICENSE", stage / "LICENSE")
    # Mirror the binding layout so the real platform prepack guard can run.
    package = stage / "bindings" / "node"
    platform = package / "npm" / PART
    platform.mkdir(parents=True)
    for name in ("LICENSE", "README.md", "package.json", "index.js", "index.d.ts"):
        shutil.copyfile(NODE / name, package / name)
    for name in ("bin", "scripts"):
        shutil.copytree(NODE / name, package / name)
    for name in ("LICENSE", "README.md", "package.json"):
        shutil.copyfile(NODE / "npm" / PART / name, platform / name)

    run(["npm.cmd", "ci"], cwd=NODE)
    # Keep generated files out of the checkout. The fixed relative destination
    # also keeps workspace paths out of npm's Windows command line.
    run(["npm.cmd", "run", "build", "--", "--output-dir", "target/release-rehearsal"], cwd=NODE)
    built = NODE / "target" / "release-rehearsal"
    shutil.copyfile(built / MODULE, platform / MODULE)
    for name in ("index.js", "index.d.ts"):
        shutil.copyfile(built / name, package / name)
    run(["node", "../../scripts/release-guard.js", "platform"], cwd=platform)
    (platform_pack,) = json.loads(capture(["npm.cmd", "pack", "--json", "--ignore-scripts"], cwd=platform))
    manifest_path = package / "package.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    manifest["optionalDependencies"] = {
        f"lattice-ontology-{folder.name}": version for folder in sorted((NODE / "npm").iterdir()) if folder.is_dir()
    }
    manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
    # The release root guard requires all five real binaries. Check its host
    # tarball shape separately and keep that publication guard intact.
    (root_pack,) = json.loads(capture(["npm.cmd", "pack", "--json", "--ignore-scripts"], cwd=package))
    if {file["path"] for file in root_pack["files"]} != {
        "LICENSE", "README.md", "package.json", "index.js", "index.d.ts", "bin/lattice.js"
    }:
        raise SystemExit("Unexpected files in the root npm tarball")
    shutil.copyfile(package / root_pack["filename"], project / "root.tgz")
    shutil.copyfile(platform / platform_pack["filename"], project / "platform.tgz")
    (project / "package.json").write_text('{"private":true}', encoding="utf-8")
    run(["npm.cmd", "install", "--offline", "--ignore-scripts", "--no-audit", "./root.tgz", "./platform.tgz"], cwd=project)
    check_cli([str(project / "node_modules" / ".bin" / "lattice.cmd")], version, project)
    run(["node", "-e", "const p = require('lattice-ontology').Project.open('.'); "
         "if (!p.isValid() || !p.classes().includes('Order')) process.exit(1)"], cwd=project)


if __name__ == "__main__":
    if sys.platform != "win32" or struct.calcsize("P") != 8 or capture(["node", "-p", "process.arch"]).strip() != "x64":
        raise SystemExit("Run this rehearsal with x64 Python, x64 Node and MSVC Rust on Windows x64")
    run([sys.executable, "scripts/check_versions.py"])
    version = json.loads((NODE / "package.json").read_text(encoding="utf-8"))["version"]
    with tempfile.TemporaryDirectory(prefix="lattice-release-") as temporary:
        stage = Path(temporary)
        project = stage / "shop"
        shutil.copytree(SHOP, project, ignore=shutil.ignore_patterns(".lattice"))
        check_rust(stage, project, version)
        check_python(stage, project, version)
        check_node(stage, project, version)
    print(f"Windows release rehearsal passed for Lattice {version}")
