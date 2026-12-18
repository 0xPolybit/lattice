#!/usr/bin/env python3
"""Rehearse local installation of the default Lattice distribution."""

import argparse
import hashlib
import json
import shutil
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True
from test_local import ROOT, SHOP, capture, run


NODE = ROOT / "bindings" / "node"
WINDOWS = sys.platform == "win32"
EXECUTABLE = "lattice.exe" if WINDOWS else "lattice"
NPM = "npm.cmd" if WINDOWS else "npm"
PARTS = {
    "win32-x64": "win32-x64-msvc",
    "darwin-x64": "darwin-x64",
    "darwin-arm64": "darwin-arm64",
    "linux-x64": "linux-x64-gnu",
    "linux-arm64": "linux-arm64-gnu",
}


def check_cli(command: list[str], version: str, project: Path) -> None:
    actual = capture([*command, "--version"], cwd=project).strip()
    if actual != f"lattice {version}":
        raise SystemExit(f"Expected lattice {version}, got {actual!r}")
    run([*command, "check"], cwd=project)
    run([*command, "check-data"], cwd=project)


def check_rust(stage: Path, project: Path, version: str) -> Path:
    prefix = stage / "rust"
    package = ["--manifest-path", "crates/lattice-ontology/Cargo.toml"]
    files = capture(["cargo", "package", "--locked", "--list", *package]).splitlines()
    if "LICENSE" not in files or (ROOT / "crates/lattice-ontology/LICENSE").read_bytes() != (ROOT / "LICENSE").read_bytes():
        raise SystemExit("The Rust source package must carry the repository LICENSE")
    run(["cargo", "install", "--locked", "--path", "crates/lattice-ontology", "--root", str(prefix)])
    binary = prefix / "bin" / EXECUTABLE
    check_cli([str(binary)], version, project)
    return binary


def check_python(stage: Path, project: Path, version: str, wheel_dir: Path | None) -> Path:
    if wheel_dir is None:
        run([sys.executable, "-m", "pip", "wheel", "--no-deps", "--wheel-dir", str(stage), "./bindings/python"])
        wheel_dir = stage
    wheels = list(wheel_dir.glob("lattice_ontology-*.whl"))
    if len(wheels) != 1:
        raise SystemExit(f"Expected one Lattice wheel in {wheel_dir}, found {len(wheels)}")
    wheel = wheels[0].resolve()
    with zipfile.ZipFile(wheel) as archive:
        (licence,) = (name for name in archive.namelist() if name.endswith(".dist-info/licenses/LICENSE"))
        if archive.read(licence) != (ROOT / "LICENSE").read_bytes():
            raise SystemExit("The wheel LICENSE differs from the repository LICENSE")
    environment = stage / "python"
    run([sys.executable, "-m", "venv", str(environment)])
    bin_dir = environment / ("Scripts" if WINDOWS else "bin")
    python = str(bin_dir / ("python.exe" if WINDOWS else "python"))
    run([python, "-m", "pip", "install", "--no-index", "--no-deps", str(wheel)])
    check_cli([str(bin_dir / EXECUTABLE)], version, project)
    run([python, "-c", "from lattice_ontology import Project; p = Project.open('.'); "
         "assert p.is_valid() and 'Order' in p.classes()"], cwd=project)
    return wheel


def check_node(stage: Path, project: Path, version: str, part: str) -> tuple[Path, Path, Path]:
    shutil.copyfile(ROOT / "LICENSE", stage / "LICENSE")
    # Mirror the binding layout so the real platform prepack guard can run.
    package = stage / "bindings" / "node"
    platform = package / "npm" / part
    platform.mkdir(parents=True)
    for name in ("LICENSE", "README.md", "package.json", "index.js", "index.d.ts"):
        shutil.copyfile(NODE / name, package / name)
    for name in ("bin", "scripts"):
        shutil.copytree(NODE / name, package / name)
    for name in ("LICENSE", "README.md", "package.json"):
        shutil.copyfile(NODE / "npm" / part / name, platform / name)

    run([NPM, "ci"], cwd=NODE)
    # Keep generated files out of the checkout. The fixed relative destination
    # also keeps workspace paths out of npm's Windows command line.
    run([NPM, "run", "build", "--", "--output-dir", "target/release-rehearsal"], cwd=NODE)
    built = NODE / "target" / "release-rehearsal"
    module = built / f"lattice-ontology.{part}.node"
    shutil.copyfile(module, platform / module.name)
    for name in ("index.js", "index.d.ts"):
        shutil.copyfile(built / name, package / name)
    run(["node", "../../scripts/release-guard.js", "platform"], cwd=platform)
    (platform_pack,) = json.loads(capture([NPM, "pack", "--json", "--ignore-scripts"], cwd=platform))
    manifest_path = package / "package.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    manifest["optionalDependencies"] = {
        f"lattice-ontology-{folder.name}": version for folder in sorted((NODE / "npm").iterdir()) if folder.is_dir()
    }
    manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
    # The release root guard requires all five real binaries. Check its host
    # tarball shape separately and keep that publication guard intact.
    (root_pack,) = json.loads(capture([NPM, "pack", "--json", "--ignore-scripts"], cwd=package))
    if {file["path"] for file in root_pack["files"]} != {
        "LICENSE", "README.md", "package.json", "index.js", "index.d.ts", "bin/lattice.js"
    }:
        raise SystemExit("Unexpected files in the root npm tarball")
    root_tarball = package / root_pack["filename"]
    platform_tarball = platform / platform_pack["filename"]
    shutil.copyfile(root_tarball, project / "root.tgz")
    shutil.copyfile(platform_tarball, project / "platform.tgz")
    (project / "package.json").write_text('{"private":true}', encoding="utf-8")
    run([NPM, "install", "--offline", "--ignore-scripts", "--no-audit", "./root.tgz", "./platform.tgz"], cwd=project)
    shim = "lattice.cmd" if WINDOWS else "lattice"
    check_cli([str(project / "node_modules" / ".bin" / shim)], version, project)
    run(["node", "-e", "const p = require('lattice-ontology').Project.open('.'); "
         "if (!p.isValid() || !p.classes().includes('Order')) process.exit(1)"], cwd=project)
    return module, platform_tarball, root_tarball


def save_artifacts(folder: Path, binary: Path, packages: tuple[Path, ...], part: str, version: str) -> None:
    folder.mkdir(parents=True, exist_ok=False)
    with tarfile.open(folder / f"lattice-{version}-{part}.tar.gz", "w:gz") as archive:
        for path in (binary, ROOT / "LICENSE", ROOT / "CHANGELOG.md"):
            archive.add(path, arcname=path.name)
    for path in packages:
        shutil.copyfile(path, folder / path.name)
    revision = capture(["git", "rev-parse", "HEAD"]).strip()
    (folder / "COMMIT").write_text(revision + "\n", encoding="utf-8")
    checksums = []
    for path in sorted(folder.iterdir()):
        with path.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        checksums.append(f"{digest}  {path.name}\n")
    (folder / "SHA256SUMS").write_text("".join(checksums), encoding="utf-8", newline="\n")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wheel-dir", type=Path, help="use the prebuilt wheel in this directory")
    parser.add_argument("--artifacts", type=Path, help="save verified artifacts in a new directory")
    args = parser.parse_args()
    node_platform = capture(["node", "-p", "process.platform + '-' + process.arch"]).strip()
    part = PARTS.get(node_platform)
    if part is None:
        parser.error(f"Unsupported release platform: {node_platform}")
    run([sys.executable, "scripts/check_versions.py"])
    version = json.loads((NODE / "package.json").read_text(encoding="utf-8"))["version"]
    with tempfile.TemporaryDirectory(prefix="lattice-release-") as temporary:
        stage = Path(temporary)
        project = stage / "shop"
        shutil.copytree(SHOP, project, ignore=shutil.ignore_patterns(".lattice"))
        binary = check_rust(stage, project, version)
        wheel = check_python(stage, project, version, args.wheel_dir)
        packages = check_node(stage, project, version, part)
        if args.artifacts:
            save_artifacts(args.artifacts, binary, (wheel, *packages), part, version)
    print(f"Release rehearsal passed for Lattice {version} on {part}")


if __name__ == "__main__":
    main()
