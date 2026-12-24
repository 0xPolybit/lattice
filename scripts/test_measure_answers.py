"""Checks how measure_answers.py marks an answer. Needs no model."""

import tempfile
import unittest
from pathlib import Path

from measure_answers import is_right, make_shop


class MarkingTest(unittest.TestCase):
    def test_answers_are_marked_by_value(self) -> None:
        self.assertTrue(is_right("1,234.50 EUR", "1234.5"))
        self.assertTrue(is_right("**29**", 29))
        self.assertFalse(is_right("28", 29))
        self.assertFalse(is_right("not computed", 29))
        self.assertTrue(is_right("`Order/ord-2`, ord-1", ["ord-1", "ord-2"]))
        self.assertFalse(is_right("ord-1", ["ord-1", "ord-2"]))
        self.assertTrue(is_right("none", []))
        self.assertTrue(is_right("Ada@example.test.", "ada@example.test"))

    def test_the_shop_is_the_same_each_time(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            first = make_shop(Path(folder) / "a", 400)
            self.assertEqual(first, make_shop(Path(folder) / "b", 400))
            self.assertEqual(len(first), 12)


if __name__ == "__main__":
    unittest.main()
