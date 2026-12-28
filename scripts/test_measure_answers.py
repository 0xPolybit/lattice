"""Checks how measure_answers.py and benchmark_bird.py mark an answer. Needs no model."""

import tempfile
import unittest
from pathlib import Path

import benchmark_bird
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

    def test_a_table_is_marked_by_its_rows(self) -> None:
        expected = [("Ada", 17.41), ("Alan", None)]
        said = benchmark_bird.answer_in('So:\nANSWER: [["alan", null], ["Ada", "17.41%"]]')
        self.assertTrue(benchmark_bird.is_right(said, expected))
        for wrong in ([["Ada", 17.41]], [["Ada", 17.41], ["Alan", 0]], [["Ada", 17.41, 1], ["Alan", None, 1]], [], None):
            self.assertFalse(benchmark_bird.is_right(wrong, expected), wrong)
        self.assertIsNone(benchmark_bird.answer_in("ANSWER: cannot"))

    def test_a_published_description_becomes_a_comment(self) -> None:
        schema = "CREATE TABLE `loan` (\n    `amount` INTEGER, -- the client's amount; example: [1]\n    PRIMARY KEY (`id`)\n);"
        self.assertEqual(benchmark_bird.comments(schema), "COMMENT ON COLUMN \"loan\".\"amount\" IS 'the client''s amount; example: [1]';")


if __name__ == "__main__":
    unittest.main()
