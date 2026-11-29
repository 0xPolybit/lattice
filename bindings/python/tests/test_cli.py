"""Tests for the lattice command, run the way the installed package runs it. The export output is checked against
the golden file that the Rust tests read, so the command line agrees in Rust and in Python."""

import contextlib
import io
import os
import subprocess
import sys
import sysconfig
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import lattice_ontology

REPO = Path(__file__).resolve().parents[3]
SHOP = REPO / "examples" / "shop"
GOLDEN = REPO / "crates" / "lattice-ontology" / "tests" / "golden" / "export"

SMALL = """name: shop
version: 0.1.0
description: A test design.
classes:
  Customer:
    description: A buyer.
    attributes:
      name: {type: string, required: true}
      email: {type: string}
"""

SMALL_WITHOUT_EMAIL = """name: shop
version: 0.1.0
description: A test design.
classes:
  Customer:
    description: A buyer.
    attributes:
      name: {type: string, required: true}
"""

BROKEN = """name: shop
version: 0.1.0
description: A test design.
classes:
  Order:
    description: An order.
    relations:
      customer: {to: Custmer, required: true}
"""

# A valid design whose layout is not the canonical one: fmt removes the quotes around the version.
UNFORMATTED = """name: shop
version: "0.1.0"
description: A test design.
classes:
  Customer:
    description: A buyer.
    attributes:
      name: {type: string, required: true}
"""


def lattice(args, cwd):
    """Runs the command as the package's module, and returns its exit code and its output."""
    completed = subprocess.run(
        [sys.executable, "-m", "lattice_ontology", *args],
        cwd=cwd,
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    return completed.returncode, completed.stdout, completed.stderr


def design_folder(folder, text):
    """Writes the design as ontology.yaml in the folder, creating the folder if needed, and returns the folder."""
    Path(folder).mkdir(parents=True, exist_ok=True)
    Path(folder, "ontology.yaml").write_bytes(text.encode("utf-8"))
    return Path(folder)


class CommandTests(unittest.TestCase):
    def test_version_prints_the_version_and_exits_zero(self):
        code, out, err = lattice(["--version"], SHOP)
        self.assertEqual(code, 0)
        self.assertIn(lattice_ontology.__version__, out)
        self.assertEqual(err, "")

    def test_help_names_the_program_lattice_in_its_usage_line(self):
        code, out, err = lattice(["--help"], SHOP)
        self.assertEqual(code, 0)
        self.assertIn("Usage: lattice ", out)
        self.assertEqual(err, "")

    def test_check_reports_the_shop_as_valid(self):
        code, out, err = lattice(["check"], SHOP)
        self.assertEqual(code, 0, err)
        self.assertIn("0 errors", out)
        self.assertEqual(err, "")

    def test_export_markdown_writes_the_golden_file(self):
        code, out, err = lattice(["export", "markdown"], SHOP)
        self.assertEqual(code, 0, err)
        self.assertEqual(out, (GOLDEN / "shop.md").read_text(encoding="utf-8"))
        self.assertEqual(err, "")

    def test_show_of_an_unknown_class_is_a_usage_error_with_a_hint(self):
        code, out, err = lattice(["show", "Custmer"], SHOP)
        self.assertEqual(code, 2)
        self.assertEqual(out, "")
        self.assertIn("there is no class named 'Custmer'", err)
        self.assertIn("did you mean 'Customer'", err)

    def test_an_unknown_command_is_a_usage_error_on_standard_error(self):
        code, out, err = lattice(["frobnicate"], SHOP)
        self.assertEqual(code, 2)
        self.assertEqual(out, "")
        self.assertIn("frobnicate", err)

    def test_add_class_changes_the_design_file(self):
        with tempfile.TemporaryDirectory() as folder:
            path = design_folder(folder, SMALL) / "ontology.yaml"
            code, out, err = lattice(["add", "class", "Shelf"], Path(folder))
            self.assertEqual(code, 0, err)
            self.assertIn("Added class Shelf", out)
            self.assertIn("Shelf:", path.read_text(encoding="utf-8"))

    def test_a_design_with_errors_exits_one_and_each_stream_keeps_its_own_output(self):
        with tempfile.TemporaryDirectory() as folder:
            design_folder(folder, BROKEN)
            code, out, err = lattice(["check"], Path(folder))
            self.assertEqual(code, 1, err)
            self.assertIn("error", out)
            code, out, err = lattice(["export", "owl"], Path(folder))
            self.assertEqual(code, 1, out)
            self.assertEqual(out, "")
            self.assertIn("error", err)
            code, out, err = lattice(["fmt", "--check"], Path(folder))
            self.assertEqual(code, 1, err)
            self.assertIn("did not change the file", out)

    def test_fmt_check_exits_one_when_the_layout_would_change_and_writes_nothing(self):
        with tempfile.TemporaryDirectory() as folder:
            path = design_folder(folder, UNFORMATTED) / "ontology.yaml"
            code, out, err = lattice(["fmt", "--check"], Path(folder))
            self.assertEqual(code, 1, err)
            self.assertIn("would change", out)
            self.assertEqual(path.read_bytes(), UNFORMATTED.encode("utf-8"))

    def test_diff_exits_one_for_a_breaking_change_only_with_fail_on(self):
        with tempfile.TemporaryDirectory() as root:
            old = design_folder(Path(root) / "old", SMALL)
            new = design_folder(Path(root) / "new", SMALL_WITHOUT_EMAIL)
            code, out, err = lattice(["diff", str(old), str(new)], Path(root))
            self.assertEqual(code, 0, err)
            self.assertIn("breaking", out)
            code, out, err = lattice(
                ["diff", "--fail-on", "breaking", str(old), str(new)], Path(root)
            )
            self.assertEqual(code, 1, err)
            self.assertIn("breaking", out)

    def test_diff_of_a_design_with_errors_exits_one(self):
        with tempfile.TemporaryDirectory() as root:
            old = design_folder(Path(root) / "old", SMALL)
            new = design_folder(Path(root) / "new", BROKEN)
            code, out, err = lattice(["diff", str(old), str(new)], Path(root))
            self.assertEqual(code, 1, err)
            self.assertIn("error", out)


class InProcessTests(unittest.TestCase):
    def test_a_usage_error_returns_two_without_ending_the_process(self):
        # clap ends the process itself for a usage error if it is called the wrong way, which would end this test
        # run before the assertion. The call must return, and return 2.
        with contextlib.redirect_stderr(io.StringIO()) as err:
            self.assertEqual(lattice_ontology.run_cli(["frobnicate"]), 2)
        self.assertIn("frobnicate", err.getvalue())

    def test_run_cli_writes_through_the_host_streams(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = lattice_ontology.run_cli(["check", str(SHOP)])
        self.assertEqual(code, 0)
        self.assertIn("0 errors", out.getvalue())

    def test_a_stream_that_cannot_be_written_makes_the_exit_code_two(self):
        class Closed(io.TextIOBase):
            def write(self, text):
                raise BrokenPipeError("the pipe is closed")

        with contextlib.redirect_stderr(io.StringIO()) as err:
            with mock.patch("sys.stdout", Closed()):
                code = lattice_ontology.run_cli(["check", str(SHOP)])
        self.assertEqual(code, 2)
        self.assertIn("cannot write the output", err.getvalue())


class InstalledScriptTests(unittest.TestCase):
    def installed_script(self):
        """The lattice script that the installation put beside this interpreter. It must exist, so a missing script
        fails the test rather than skipping it."""
        name = "lattice.exe" if os.name == "nt" else "lattice"
        candidate = Path(sysconfig.get_path("scripts")) / name
        self.assertTrue(candidate.exists(), f"the lattice script is not installed at {candidate}")
        return candidate

    def test_the_installed_script_runs_the_command_and_exits_with_its_code(self):
        script = self.installed_script()
        completed = subprocess.run(
            [str(script), "--version"], capture_output=True, text=True, encoding="utf-8"
        )
        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertIn(lattice_ontology.__version__, completed.stdout)
        completed = subprocess.run(
            [str(script), "frobnicate"], capture_output=True, text=True, encoding="utf-8"
        )
        self.assertEqual(completed.returncode, 2)


if __name__ == "__main__":
    unittest.main()
