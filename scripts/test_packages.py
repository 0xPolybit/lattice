#!/usr/bin/env python3
"""Verify offline package sharing for the checked-in package-share fixtures.

This runner needs only the Python standard library, a local Python with pip, npm,
git, and a built `lattice` binary. It builds a deterministic pure-data wheel and
an npm tarball from the checked-in fixture sources, installs them into isolated
temporary environments with local files only (`--no-index` for pip and
`--offline --ignore-scripts` for npm), and verifies a consumer project and a
three-clone local Git simulation. No registry, global install, or network
access is used; temporary directories are removed on exit.
"""

from __future__ import annotations

import argparse
import base64
import gzip
import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:  # Python 3.10
    tomllib = None


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "examples" / "package-share"
PYTHON_PACKAGE = FIXTURE / "python-package"
NPM_PACKAGE = FIXTURE / "npm-package"
CONSUMER = FIXTURE / "consumer"

PYTHON_PACKAGE_NAME = "acme-people-ontology"
PYTHON_PACKAGE_VERSION = "1.2.0"
NPM_PACKAGE_NAME = "acme-workforce-ontology"
NPM_PACKAGE_VERSION = "0.4.0"


def isolated_env(venv_python: Path | None = None) -> dict[str, str]:
    """Environment that cannot see ambient Python packages or use a network index."""
    env = os.environ.copy()
    for name in ("PYTHONPATH", "PYTHONHOME", "PYTHONUSERBASE"):
        env.pop(name, None)
    env["PYTHONNOUSERSITE"] = "1"
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["PIP_NO_INDEX"] = "1"
    env["PIP_NO_INPUT"] = "1"
    env["PIP_DISABLE_PIP_VERSION_CHECK"] = "1"
    env["PIP_NO_CACHE_DIR"] = "1"
    env["npm_config_offline"] = "true"
    env["npm_config_ignore_scripts"] = "true"
    env["npm_config_audit"] = "false"
    env["npm_config_fund"] = "false"
    env["npm_config_update_notifier"] = "false"
    env["npm_config_global"] = "false"
    if venv_python is not None:
        env["LATTICE_PYTHON"] = str(venv_python)
    return env


def invoke(
    command: list[str], *, cwd: Path, env: dict[str, str] | None = None
) -> subprocess.CompletedProcess[str]:
    try:
        return subprocess.run(
            command,
            cwd=cwd,
            env=env,
            text=True,
            encoding="utf-8",
            errors="replace",
            capture_output=True,
        )
    except FileNotFoundError as error:
        raise SystemExit(f"Required command is unavailable: {command[0]}. {error}") from error


def report_failure(label: str, command: list[str], result: subprocess.CompletedProcess[str]) -> None:
    print(f"Command failed for {label}: {subprocess.list2cmdline(command)}", file=sys.stderr)
    if result.stdout:
        print(result.stdout, end="", file=sys.stderr)
    if result.stderr:
        print(result.stderr, end="", file=sys.stderr)


def must_run(
    command: list[str],
    *,
    label: str,
    cwd: Path = ROOT,
    env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    result = invoke(command, cwd=cwd, env=env)
    if result.returncode != 0:
        report_failure(label, command, result)
        raise SystemExit(f"{label} failed with exit code {result.returncode}: {command[0]}")
    return result


def combined(result: subprocess.CompletedProcess[str]) -> str:
    return result.stdout + result.stderr


def require_tool(name: str) -> str:
    path = shutil.which(name)
    if path is None:
        raise SystemExit(
            f"Required tool '{name}' was not found on PATH. Install it locally; "
            "this runner performs no network installs."
        )
    return path


def resolve_binary(explicit: str | None) -> Path:
    if explicit:
        binary = Path(explicit).resolve()
        if not binary.is_file():
            raise SystemExit(f"--binary does not name a file: {binary}")
        return binary
    if shutil.which("cargo") is None:
        raise SystemExit(
            "Cargo was not found on PATH and --binary was not supplied. "
            "Build the CLI or pass --binary /path/to/lattice."
        )
    metadata_result = must_run(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        label="cargo metadata",
    )
    try:
        metadata = json.loads(metadata_result.stdout)
    except json.JSONDecodeError as error:
        raise SystemExit(f"cargo metadata returned invalid JSON: {error}") from error
    binary = (
        Path(metadata["target_directory"])
        / "debug"
        / ("lattice.exe" if os.name == "nt" else "lattice")
    )
    if not binary.is_file():
        print("Building the lattice CLI with Cargo...")
        must_run(
            ["cargo", "build", "--locked", "-p", "lattice-ontology", "--bin", "lattice"],
            label="cargo build",
        )
    if not binary.is_file():
        raise SystemExit(f"Cargo completed, but the lattice executable was not found: {binary}")
    return binary


def safe_relative_path(text: str, label: str) -> str:
    normalized = text.replace("\\", "/")
    if not normalized or normalized.startswith("/"):
        raise SystemExit(f"{label} must be a relative path: {text!r}")
    for part in normalized.split("/"):
        if part in ("", ".", "..") or ":" in part:
            raise SystemExit(f"{label} contains an unsupported path component: {text!r}")
    return normalized


def ontology_identity(text: str, label: str) -> tuple[str, str]:
    name_match = re.search(r"(?m)^name:\s*(\S.*?)\s*$", text)
    version_match = re.search(r"(?m)^version:\s*(\S.*?)\s*$", text)
    if name_match is None or version_match is None:
        raise SystemExit(f"{label} must declare top-level name and version")
    name = name_match.group(1).strip().strip("\"'")
    version = version_match.group(1).strip().strip("\"'")
    return name, version


def build_wheel(source: Path, out_dir: Path) -> dict[str, object]:
    pyproject = tomllib.loads((source / "pyproject.toml").read_text(encoding="utf-8"))
    project = pyproject.get("project")
    if not isinstance(project, dict):
        raise SystemExit(f"{source / 'pyproject.toml'} is missing [project] metadata")
    name = project.get("name")
    version = project.get("version")
    if not isinstance(name, str) or not isinstance(version, str):
        raise SystemExit("fixture pyproject.toml must declare string project name and version")
    entry_points = project.get("entry-points", {})
    lattice_points = entry_points.get("lattice.ontology") if isinstance(entry_points, dict) else None
    if not isinstance(lattice_points, dict) or len(lattice_points) != 1:
        raise SystemExit(
            "fixture pyproject.toml must declare exactly one [project.entry-points.\"lattice.ontology\"] entry"
        )
    entry_name, raw_entry_value = next(iter(lattice_points.items()))
    if not isinstance(raw_entry_value, str) or ":" in raw_entry_value:
        raise SystemExit(
            "the lattice.ontology entry point must be a relative file path, not a callable"
        )
    ontology_rel = safe_relative_path(raw_entry_value, "lattice.ontology entry point")
    ontology_path = source / ontology_rel
    if not ontology_path.is_file():
        raise SystemExit(f"declared ontology file is missing: {ontology_path}")

    ontology_name, ontology_version = ontology_identity(
        ontology_path.read_text(encoding="utf-8"), str(ontology_path)
    )
    if ontology_name != name or ontology_version != version:
        raise SystemExit(
            f"Python package metadata {name} {version} does not match ontology "
            f"{ontology_name} {ontology_version}"
        )
    if (name, version) != (PYTHON_PACKAGE_NAME, PYTHON_PACKAGE_VERSION):
        raise SystemExit(
            f"unexpected Python fixture metadata {name} {version}; "
            f"expected {PYTHON_PACKAGE_NAME} {PYTHON_PACKAGE_VERSION}"
        )

    package_folder = source / ontology_rel.split("/")[0]
    if not package_folder.is_dir():
        raise SystemExit(f"Python package folder is missing: {package_folder}")
    files = sorted(path for path in package_folder.rglob("*") if path.is_file())
    if not files:
        raise SystemExit(f"Python package folder has no files: {package_folder}")
    for path in files:
        if path.is_symlink():
            raise SystemExit(f"Python package file must not be a symlink: {path}")

    dist_name = re.sub(r"[-_.]+", "_", name)
    dist_info = f"{dist_name}-{version}.dist-info"
    wheel_name = f"{dist_name}-{version}-py3-none-any.whl"
    entries: dict[str, bytes] = {}
    for path in files:
        rel = path.relative_to(source).as_posix()
        if path == ontology_path:
            rel = ontology_rel
        entries[rel] = path.read_bytes()
    if ontology_rel not in entries:
        entries[ontology_rel] = ontology_path.read_bytes()

    metadata_lines = [
        "Metadata-Version: 2.1",
        f"Name: {name}",
        f"Version: {version}",
    ]
    description = project.get("description")
    if isinstance(description, str) and description:
        metadata_lines.append(f"Summary: {description}")
    requires_python = project.get("requires-python")
    if isinstance(requires_python, str) and requires_python:
        metadata_lines.append(f"Requires-Python: {requires_python}")
    entries[f"{dist_info}/METADATA"] = ("\n".join(metadata_lines) + "\n").encode("utf-8")
    entries[f"{dist_info}/WHEEL"] = (
        "Wheel-Version: 1.0\n"
        "Generator: lattice-test-packages\n"
        "Root-Is-Purelib: true\n"
        "Tag: py3-none-any\n"
    ).encode("utf-8")
    entries[f"{dist_info}/entry_points.txt"] = (
        f"[lattice.ontology]\n{entry_name} = {ontology_rel}\n"
    ).encode("utf-8")

    record_rel = f"{dist_info}/RECORD"
    record_lines = []
    for rel in sorted(entries):
        data = entries[rel]
        digest = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode("ascii")
        record_lines.append(f"{rel},sha256={digest},{len(data)}")
    record_lines.append(f"{record_rel},,")
    entries[record_rel] = ("\n".join(record_lines) + "\n").encode("utf-8")

    wheel_path = out_dir / wheel_name
    with zipfile.ZipFile(wheel_path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for rel in sorted(entries):
            info = zipfile.ZipInfo(rel, date_time=(1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = (0o644 & 0xFFFF) << 16
            archive.writestr(info, entries[rel])

    mappings_rel = str(Path(ontology_rel).with_name("mappings.yaml")).replace("\\", "/")
    mappings_path = source / mappings_rel
    return {
        "path": wheel_path,
        "name": name,
        "version": version,
        "ontology_rel": ontology_rel,
        "mappings_rel": mappings_rel,
        "has_mappings": mappings_path.is_file(),
    }


def build_npm_tarball(source: Path, out_dir: Path) -> dict[str, object]:
    package_json = json.loads((source / "package.json").read_text(encoding="utf-8"))
    if not isinstance(package_json, dict):
        raise SystemExit(f"{source / 'package.json'} must be a JSON object")
    name = package_json.get("name")
    version = package_json.get("version")
    lattice_rel_raw = package_json.get("lattice")
    if not isinstance(name, str) or not isinstance(version, str) or not isinstance(lattice_rel_raw, str):
        raise SystemExit("package.json must declare string name, version, and lattice fields")
    if not re.fullmatch(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)", version):
        raise SystemExit(f"package.json version must be exact X.Y.Z: {version!r}")
    lattice_rel = safe_relative_path(lattice_rel_raw, "package.json lattice path")
    ontology_path = source / lattice_rel
    if not ontology_path.is_file():
        raise SystemExit(f"package.json lattice ontology file is missing: {ontology_path}")
    ontology_name, ontology_version = ontology_identity(
        ontology_path.read_text(encoding="utf-8"), str(ontology_path)
    )
    if (ontology_name, ontology_version) != (name, version):
        raise SystemExit(
            f"npm package metadata {name} {version} does not match ontology "
            f"{ontology_name} {ontology_version}"
        )
    if (name, version) != (NPM_PACKAGE_NAME, NPM_PACKAGE_VERSION):
        raise SystemExit(
            f"unexpected npm fixture metadata {name} {version}; "
            f"expected {NPM_PACKAGE_NAME} {NPM_PACKAGE_VERSION}"
        )

    files = sorted(
        path
        for path in source.rglob("*")
        if path.is_file()
        and not any(part in ("node_modules", ".git", "__pycache__") for part in path.parts)
    )
    if not files:
        raise SystemExit(f"npm package folder has no files: {source}")
    for path in files:
        if path.is_symlink():
            raise SystemExit(f"npm package file must not be a symlink: {path}")

    tarball_path = out_dir / f"{name}-{version}.tgz"
    with tarball_path.open("wb") as raw:
        with gzip.GzipFile(fileobj=raw, mode="wb", mtime=0, filename="") as compressed:
            with tarfile.open(fileobj=compressed, mode="w", format=tarfile.USTAR_FORMAT) as archive:
                for path in files:
                    rel = path.relative_to(source).as_posix()
                    data = path.read_bytes()
                    info = tarfile.TarInfo(f"package/{rel}")
                    info.size = len(data)
                    info.mtime = 0
                    info.mode = 0o644
                    info.uid = 0
                    info.gid = 0
                    info.uname = ""
                    info.gname = ""
                    archive.addfile(info, io.BytesIO(data))
    return {"path": tarball_path, "name": name, "version": version, "lattice_rel": lattice_rel}


def venv_python_path(env_dir: Path) -> Path:
    return env_dir / ("Scripts" if os.name == "nt" else "bin") / (
        "python.exe" if os.name == "nt" else "python"
    )


def create_venv(host_python: Path, env_dir: Path) -> Path:
    must_run(
        [str(host_python), "-m", "venv", "--without-pip", str(env_dir)],
        label=f"create isolated venv {env_dir.name}",
        env=isolated_env(),
    )
    python = venv_python_path(env_dir)
    if not python.is_file():
        raise SystemExit(f"expected isolated interpreter was not created: {python}")
    return python


def install_wheel(host_python: Path, venv_python: Path, wheel: dict[str, object]) -> None:
    must_run(
        [
            str(host_python),
            "-m",
            "pip",
            "--python",
            str(venv_python),
            "install",
            "--no-index",
            "--no-deps",
            "--no-cache-dir",
            "--disable-pip-version-check",
            str(wheel["path"]),
        ],
        label="install local wheel with --no-index",
        env=isolated_env(),
    )


def install_npm_tarball(npm: str, tarball: dict[str, object], project_dir: Path, cache_dir: Path) -> None:
    cache_dir.mkdir(parents=True, exist_ok=True)
    env = isolated_env()
    env["npm_config_cache"] = str(cache_dir)
    must_run(
        [
            npm,
            "install",
            "--offline",
            "--ignore-scripts",
            "--no-audit",
            "--no-fund",
            "--no-save",
            "--no-package-lock",
            "--cache",
            str(cache_dir),
            str(tarball["path"]),
        ],
        label="install local npm tarball with --offline --ignore-scripts",
        cwd=project_dir,
        env=env,
    )


def install_environment(
    *,
    host_python: Path,
    npm: str,
    project_dir: Path,
    env_dir: Path,
    npm_cache_dir: Path,
    wheel: dict[str, object],
    tarball: dict[str, object],
) -> Path:
    venv_python = create_venv(host_python, env_dir)
    install_wheel(host_python, venv_python, wheel)
    install_npm_tarball(npm, tarball, project_dir, npm_cache_dir)
    return venv_python


def run_lattice(
    binary: Path,
    venv_python: Path,
    args: list[str],
    *,
    cwd: Path,
) -> subprocess.CompletedProcess[str]:
    return invoke([str(binary), *args], cwd=cwd, env=isolated_env(venv_python))


def expect_success(
    label: str,
    binary: Path,
    venv_python: Path,
    args: list[str],
    *,
    cwd: Path,
) -> subprocess.CompletedProcess[str]:
    result = run_lattice(binary, venv_python, args, cwd=cwd)
    if result.returncode != 0:
        report_failure(label, [str(binary), *args], result)
        raise SystemExit(f"{label} failed with exit code {result.returncode}")
    return result


def expect_pkg_check_failure(
    label: str,
    binary: Path,
    venv_python: Path,
    cwd: Path,
    expected_diagnostic: str,
) -> None:
    result = run_lattice(binary, venv_python, ["pkg", "check"], cwd=cwd)
    if result.returncode != 1:
        report_failure(label, [str(binary), "pkg", "check"], result)
        raise SystemExit(f"{label}: expected pkg check exit code 1, got {result.returncode}")
    output = combined(result)
    if expected_diagnostic not in output:
        raise SystemExit(
            f"{label}: pkg check output did not contain {expected_diagnostic!r}\n{output}"
        )


def purelib_path(venv_python: Path) -> Path:
    result = must_run(
        [
            str(venv_python),
            "-c",
            "import sysconfig; print(sysconfig.get_path('purelib'))",
        ],
        label="locate isolated site-packages",
        env=isolated_env(),
    )
    path = Path(result.stdout.strip())
    if not path.is_dir():
        raise SystemExit(f"isolated site-packages folder is missing: {path}")
    return path


def make_fixture_repository(source: Path, origin: Path) -> str:
    shutil.copytree(source, origin)
    must_run(["git", "init", "--quiet", "-b", "main"], label="initialize fixture git repository", cwd=origin)
    must_run(
        ["git", "-C", str(origin), "config", "user.name", "Lattice Fixture"],
        label="configure fixture git user name",
    )
    must_run(
        ["git", "-C", str(origin), "config", "user.email", "fixture@example.test"],
        label="configure fixture git user email",
    )
    # Keep committed fixture bytes exact on every platform, like the repository's .gitattributes.
    must_run(
        ["git", "-C", str(origin), "config", "core.autocrlf", "false"],
        label="disable autocrlf in fixture git repository",
    )
    must_run(["git", "-C", str(origin), "add", "-A"], label="stage fixture project")
    commit_env = isolated_env()
    commit_env["GIT_AUTHOR_DATE"] = "2026-12-16T00:00:00Z"
    commit_env["GIT_COMMITTER_DATE"] = "2026-12-16T00:00:00Z"
    must_run(
        ["git", "-C", str(origin), "commit", "--quiet", "-m", "Package-sharing fixture project"],
        label="commit fixture project",
        env=commit_env,
    )
    return must_run(
        ["git", "-C", str(origin), "rev-parse", "HEAD"], label="read fixture commit"
    ).stdout.strip()


def clone_fixture(origin: Path, destination: Path) -> None:
    must_run(
        ["git", "-c", "core.autocrlf=false", "clone", "--quiet", str(origin), str(destination)],
        label=f"clone fixture into {destination.name}",
    )


def check_consumer(*, binary: Path, venv_python: Path, clone: Path) -> str:
    pkg_check = expect_success("clean clone pkg check", binary, venv_python, ["pkg", "check"], cwd=clone)
    pkg_line = pkg_check.stdout.strip()
    if "Package check passed" not in pkg_line or PYTHON_PACKAGE_NAME not in pkg_line or NPM_PACKAGE_NAME not in pkg_line:
        raise SystemExit(f"clean clone pkg check did not resolve both packages:\n{pkg_line}")

    expect_success("clean clone check", binary, venv_python, ["check"], cwd=clone)
    expect_success("clean clone check-data", binary, venv_python, ["check-data"], cwd=clone)

    show = expect_success("clean clone show", binary, venv_python, ["show"], cwd=clone).stdout
    for term in ("Onboarding", "Employment", "Person", "Organization", "Party", "PartyKind"):
        if term not in show:
            raise SystemExit(f"clean clone show is missing imported or local term {term!r}:\n{show}")
    if f"{PYTHON_PACKAGE_NAME}:" in show or f"{NPM_PACKAGE_NAME}:" in show:
        raise SystemExit("clean clone show used a package-qualified name instead of plain names")

    markdown = expect_success(
        "clean clone export markdown", binary, venv_python, ["export", "markdown"], cwd=clone
    ).stdout
    for expected in (f"package `{PYTHON_PACKAGE_NAME}`", f"package `{NPM_PACKAGE_NAME}`", "### Employment", "### Person"):
        if expected not in markdown:
            raise SystemExit(f"clean clone markdown export is missing {expected!r}")

    diff = expect_success(
        "clean clone diff",
        binary,
        venv_python,
        ["diff", "ontology.yaml", "ontology.yaml", "--fail-on", "breaking"],
        cwd=clone,
    )
    if "No changes." not in diff.stdout:
        raise SystemExit(f"clean clone diff did not report no changes:\n{diff.stdout}")

    query = expect_success(
        "clean clone query",
        binary,
        venv_python,
        ["query", "Onboarding", "--where", "status=scheduled", "--format", "json"],
        cwd=clone,
    )
    try:
        records = json.loads(query.stdout)
    except json.JSONDecodeError as error:
        raise SystemExit(f"clean clone query returned invalid JSON: {error}") from error
    if not any(item.get("id") == "onboarding-100" for item in records if isinstance(item, dict)):
        raise SystemExit(f"clean clone query did not return onboarding-100:\n{query.stdout}")

    lock_before = (clone / "ontology.lock.json").read_bytes()
    expect_success("clean clone lock refresh", binary, venv_python, ["lock"], cwd=clone)
    if (clone / "ontology.lock.json").read_bytes() != lock_before:
        raise SystemExit("lattice lock changed the committed format 3 lock bytes")
    update = expect_success(
        "clean clone pkg update unchanged",
        binary,
        venv_python,
        ["pkg", "update", NPM_PACKAGE_NAME],
        cwd=clone,
    )
    if "is unchanged" not in update.stdout:
        raise SystemExit(f"clean clone pkg update did not report an unchanged package:\n{update.stdout}")
    if (clone / "ontology.lock.json").read_bytes() != lock_before:
        raise SystemExit("unchanged lattice pkg update changed ontology.lock.json")
    return pkg_line


def run_checks(binary: Path, host_python: Path, npm: str) -> None:
    if not (CONSUMER / "ontology.lock.json").is_file():
        raise SystemExit(f"Committed fixture lock is missing: {CONSUMER / 'ontology.lock.json'}")
    with tempfile.TemporaryDirectory(prefix="lattice-packages-") as temporary:
        temp = Path(temporary)
        build_dir = temp / "build"
        build_dir.mkdir()
        wheel = build_wheel(PYTHON_PACKAGE, build_dir)
        tarball = build_npm_tarball(NPM_PACKAGE, build_dir)
        print(f"Built wheel offline: {wheel['path'].name}")
        print(f"Built npm tarball offline: {tarball['path'].name}")
        if not wheel["has_mappings"]:
            raise SystemExit("the fixture Python package mappings.yaml is missing")

        origin = temp / "team-origin"
        commit = make_fixture_repository(CONSUMER, origin)
        clones = {
            label: temp / label for label in ("team-a", "team-b", "team-c", "ci-clean")
        }
        for clone in clones.values():
            clone_fixture(origin, clone)
            head = must_run(
                ["git", "-C", str(clone), "rev-parse", "HEAD"],
                label=f"read clone HEAD for {clone.name}",
            ).stdout.strip()
            if head != commit:
                raise SystemExit(f"{clone.name} HEAD {head} does not match fixture commit {commit}")
            status = must_run(
                ["git", "-C", str(clone), "status", "--porcelain"],
                label=f"check clean clone {clone.name}",
            ).stdout.strip()
            if status:
                raise SystemExit(f"fresh clone {clone.name} is not clean:\n{status}")

        environments: dict[str, Path] = {}
        for label, clone in clones.items():
            environments[label] = install_environment(
                host_python=host_python,
                npm=npm,
                project_dir=clone,
                env_dir=temp / f"env-{label}",
                npm_cache_dir=temp / "npm-cache" / label,
                wheel=wheel,
                tarball=tarball,
            )
        print("Installed wheel and npm tarball offline into isolated clone environments.")

        clean_line = check_consumer(
            binary=binary, venv_python=environments["ci-clean"], clone=clones["ci-clean"]
        )
        print(f"OK: clean CI clone pkg check passed: {clean_line}")
        print("OK: clean CI clone check, check-data, show, export, diff, query, lock, and unchanged pkg update passed")

        team_clone_lines: dict[str, str] = {}
        for label in ("team-a", "team-b", "team-c"):
            result = expect_success(
                f"{label} pkg check",
                binary,
                environments[label],
                ["pkg", "check"],
                cwd=clones[label],
            )
            line = result.stdout.strip()
            if "Package check passed" not in line:
                raise SystemExit(f"{label} pkg check did not report success:\n{line}")
            team_clone_lines[label] = line
            print(f"OK: {label} pkg check passed: {line}")

        mutation = clones["team-a"]
        mutation_venv = environments["team-a"]
        lock_before = (mutation / "ontology.lock.json").read_bytes()
        site_packages = purelib_path(mutation_venv)
        ontology_rel = str(wheel["ontology_rel"])
        mappings_rel = str(wheel["mappings_rel"])
        installed_ontology = site_packages / Path(ontology_rel)
        installed_mappings = site_packages / Path(mappings_rel)
        if not installed_ontology.is_file() or not installed_mappings.is_file():
            raise SystemExit(
                f"installed fixture files were not found under {site_packages}: "
                f"{installed_ontology} and {installed_mappings}"
            )

        original_ontology = installed_ontology.read_bytes()
        original_mappings = installed_mappings.read_bytes()
        changed_ontology = original_ontology.decode("utf-8").replace(
            "A person or an organization.", "A changed person or an organization."
        )
        if changed_ontology == original_ontology.decode("utf-8"):
            raise SystemExit("could not find the ontology mutation anchor in the installed fixture")
        installed_ontology.write_bytes(changed_ontology.encode("utf-8"))
        expect_pkg_check_failure(
            "team-a with changed installed ontology",
            binary,
            mutation_venv,
            mutation,
            f"content changed for package {PYTHON_PACKAGE_NAME}",
        )
        for label in ("team-b", "team-c"):
            result = expect_success(
                f"{label} pkg check after team-a ontology mutation",
                binary,
                environments[label],
                ["pkg", "check"],
                cwd=clones[label],
            )
            if result.stdout.strip() != team_clone_lines[label]:
                raise SystemExit(f"{label} pkg check changed unexpectedly after team-a mutation")
        if (mutation / "ontology.lock.json").read_bytes() != lock_before:
            raise SystemExit("failed pkg check modified ontology.lock.json in team-a")
        print(
            f"OK: changed installed ontology in team-a rejected with exit 1; team-b and team-c still pass"
        )
        installed_ontology.write_bytes(original_ontology)
        expect_success(
            "team-a pkg check after restoring ontology",
            binary,
            mutation_venv,
            ["pkg", "check"],
            cwd=mutation,
        )

        original_mappings_text = original_mappings.decode("utf-8")
        changed_mappings = original_mappings_text.replace(
            "The Acme people glossary defines every person as a party.",
            "A changed evidence note for the same people-to-party mapping.",
        )
        if changed_mappings == original_mappings_text:
            raise SystemExit("could not find the mappings mutation anchor in the installed fixture")
        installed_mappings.write_bytes(changed_mappings.encode("utf-8"))
        expect_pkg_check_failure(
            "team-a with changed installed mappings",
            binary,
            mutation_venv,
            mutation,
            f"content changed for package {PYTHON_PACKAGE_NAME}",
        )
        for label in ("team-b", "team-c"):
            expect_success(
                f"{label} pkg check after team-a mappings mutation",
                binary,
                environments[label],
                ["pkg", "check"],
                cwd=clones[label],
            )
        if (mutation / "ontology.lock.json").read_bytes() != lock_before:
            raise SystemExit("failed pkg check modified ontology.lock.json in team-a")
        print(
            "OK: changed installed mappings in team-a rejected with exit 1; team-b and team-c still pass"
        )
        installed_mappings.write_bytes(original_mappings)

        final_clean = expect_success(
            "final clean CI clone pkg check",
            binary,
            environments["ci-clean"],
            ["pkg", "check"],
            cwd=clones["ci-clean"],
        )
        if final_clean.stdout.strip() != clean_line:
            raise SystemExit("clean CI clone pkg check output changed after team mutations")
        print("OK: clean CI clone pkg check still passes unchanged")
        print("All offline package-sharing checks passed.")


def require_pip(host_python: Path) -> None:
    result = invoke([str(host_python), "-m", "pip", "--version"], cwd=ROOT, env=isolated_env())
    if result.returncode != 0:
        report_failure("pip availability check", [str(host_python), "-m", "pip", "--version"], result)
        raise SystemExit(
            "A local pip is required to install the fixture wheel with --no-index. "
            "Pass --python with an interpreter that has pip."
        )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--binary",
        help="Path to the built lattice executable (default: Cargo target/debug/lattice, built if missing)",
    )
    parser.add_argument(
        "--python",
        help="Python interpreter with pip used to create isolated venvs (default: this interpreter)",
    )
    args = parser.parse_args()

    if tomllib is None:
        raise SystemExit("scripts/test_packages.py requires Python 3.11 or newer (tomllib).")

    binary = resolve_binary(args.binary)
    host_python = Path(args.python).resolve() if args.python else Path(sys.executable).resolve()
    if not host_python.is_file():
        raise SystemExit(f"--python does not name a file: {host_python}")
    require_pip(host_python)
    npm = require_tool("npm")
    require_tool("git")

    print("== Offline package-sharing checks ==")
    run_checks(binary, host_python, npm)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
