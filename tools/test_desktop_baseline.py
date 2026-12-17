"""Offline checks for the desktop measurement contract."""
import csv
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from desktop_baseline import PHASES, read_run, summarize


class DesktopBaseline(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.path = Path(directory.name) / "frames.csv"
        self.rows = []
        for phase, count in PHASES.items():
            for i in range(count):
                interval = "" if phase == "first" else 100_100 if phase == "recovery" else 200
                self.rows.append([len(self.rows), phase, i + 1, 1, interval,
                                  1 if phase == "focus" else ""])

    def read(self):
        with self.path.open("w", newline="", encoding="utf-8") as f:
            writer = csv.writer(f)
            writer.writerow(["step", "phase", "callback_us", "present_us", "interval_us", "queued_us"])
            writer.writerows(self.rows)
        return read_run(self.path)

    def test_counts_and_nearest_rank(self):
        rows = self.read()
        self.assertEqual(len(rows), 369)
        stats = summarize([rows])
        self.assertEqual(stats["scroll"]["callback_us"]["p95"], 158)
        self.assertNotIn("queued_us", stats["scroll"])
        self.assertNotIn("interval_us", stats["first"])

    def test_invalid_samples(self):
        for step, column, value in [(1, 0, 2), (1, 1, "edit"), (1, 2, "nan"),
                                    (1, 3, 5), (1, 4, ""), (167, 5, ""),
                                    (168, 5, 1), (368, 4, 100)]:
            with self.subTest(step=step, column=column):
                saved = self.rows[step][column]
                self.rows[step][column] = value
                with self.assertRaises(ValueError):
                    self.read()
                self.rows[step][column] = saved
        self.rows.pop()
        with self.assertRaises(ValueError):
            self.read()


if __name__ == "__main__":
    unittest.main()
