"""Regression checks for the verification planner and cache identity."""
import tempfile
from unittest.mock import patch
import unittest
from pathlib import Path

import verify as v


class Planner(unittest.TestCase):
    def test_unknown_or_mixed_is_full(self):
        for paths in ([], ["Cargo.lock"], ["crates/ruvis/src/ui/edit.rs", "new.rs"]):
            self.assertEqual(v.plan(2, v.impact(paths)), v.plan(3, set()))

    def test_untracked_only_and_missing_base(self):
        with patch.object(v, "git", side_effect=["", "crates/ruvis/src/ui/rows.rs"]):
            self.assertEqual(v.impact(v.changed("HEAD")), {"layout"})
        with patch.object(v, "git", side_effect=v.subprocess.CalledProcessError(1, "git")):
            self.assertFalse(v.changed("missing"))

    def test_overlap_and_profiles(self):
        groups = v.impact(["crates/ruvis/src/ui/edit.rs"])
        self.assertEqual(groups, {"input","text"})
        jobs = v.plan(2, groups)
        self.assertEqual(jobs["focused"].count("--test edit"), 1)
        self.assertIn("accessibility", jobs.values())
        self.assertIn("text-input", jobs.values())
        self.assertIn("large-editor", jobs.values())
        self.assertIn("clipboard-files", jobs.values())
        self.assertNotIn("jpeg", jobs.values())
        self.assertNotIn("focused", v.plan(0, groups))

    def test_profiles_and_suites(self):
        full = v.plan(3,set())
        self.assertEqual(len(v.matrix.PROFILES), 14)
        self.assertEqual([value for key,value in full.items() if key.startswith("profile-")],
                         list(v.matrix.PROFILES))
        self.assertEqual(len(full.values()), len(set(full.values())))
        self.assertTrue(full.items() <= v.plan(4,set()).items())
        suites = set()
        for group in v.GROUPS:
            cmd = v.plan(1,{group})["focused"]
            suites.update(cmd.split("--test ")[i].strip() for i in range(1,cmd.count("--test ")+1))
        self.assertTrue(suites <= {p.stem for p in (v.ROOT/"crates/ruvis/tests").glob("*.rs")})

    def test_invalidation(self):
        with tempfile.TemporaryDirectory(dir=v.ROOT/"target") as root:
            path = Path(root)/"Cargo.lock"
            def key(job="ui", env="a"):
                return v.fingerprint({"test":job}, [str(path)], {"rust":env})
            missing = key()
            path.write_text("one")
            before = key()
            self.assertNotEqual(missing,before)
            self.assertEqual(before,key())
            self.assertNotEqual(before,key("desktop"))
            self.assertNotEqual(before,key(env="b"))
            path.write_text("two")
            self.assertNotEqual(before,key())


if __name__ == "__main__":
    (v.ROOT/"target").mkdir(exist_ok=True)
    unittest.main()
