"""Exercise locale staging without building or starting an application."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from locale_packs import stage_locales


TOOLS = Path(__file__).resolve().parent


class LocalePacks(unittest.TestCase):
    def setUp(self):
        target = TOOLS.parent / "target"
        target.mkdir(exist_ok=True)
        temp = tempfile.TemporaryDirectory(dir=target)
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.source = self.root / "translations"
        self.source.mkdir()
        self.dest = self.root / "app" / "locales"

    def write(self, tag, messages):
        path = self.source / f"{tag}.json"
        path.write_text(json.dumps(messages, ensure_ascii=False), encoding="utf-8")
        return path

    def test_chromium_v5_utf8_sorted_ids_no_aliases(self):
        self.write("zh-Hant-TW", {"65535": "第{n}", "2": "", "10": "é", "1": "é"})
        [pack] = stage_locales(self.source, self.dest)
        self.assertEqual(pack, self.dest / "zh-Hant-TW.pak")
        self.assertEqual(pack.read_bytes(), bytes.fromhex(
            "05000000 01000000 0400 0000"
            "0100 2a000000 0200 2c000000 0a00 2c000000 ffff 2e000000"
            "0000 34000000"
        ) + "éé第{n}".encode())

    def test_independent_add_and_update_keep_other_files(self):
        self.write("en-US", {"1": "Grid"})
        self.write("es-419", {"2": "Registros"})
        (self.source / "notes.txt").touch()
        en, es = stage_locales(self.source, self.dest)
        self.assertEqual([en.name, es.name], ["en-US.pak", "es-419.pak"])
        previous = es.read_bytes()
        (self.dest / "other.txt").write_bytes(b"keep")
        (self.source / "es-419.json").write_bytes(b"unselected")
        self.write("en-US", {"1": "Virtual grid"})
        self.write("ja", {"4": "行 {n}"})
        ja = self.dest / "ja.pak"
        self.assertEqual(stage_locales(self.source, self.dest, ["ja", "en-US"]), [ja, en])
        self.assertTrue(en.read_bytes().endswith(b"Virtual grid"))
        self.assertTrue(ja.read_bytes().endswith("行 {n}".encode()))
        self.assertEqual(es.read_bytes(), previous)
        self.assertEqual((self.dest / "other.txt").read_bytes(), b"keep")
        self.assertEqual(set(self.dest.iterdir()), {en, es, ja, self.dest / "other.txt"})

    def test_reject_bad_messages_before_updating_existing_pack(self):
        self.write("en", {"1": "New"})
        self.dest.mkdir(parents=True)
        original = self.dest / "en.pak"
        original.write_bytes(b"previous")
        for raw in (
            '[]', 'null', '{"1": 1}', '{"1": {"2":"a"}}', '{"1":"a","1":"b"}',
            '{"1":"a","01":"b"}', '{"0":"x"}', '{"65536":"x"}', '{"-1":"x"}',
            '{"١":"x"}', '{"a":"x"}', r'{"1":"\ud800"}', '{',
        ):
            with self.subTest(raw=raw):
                (self.source / "ja.json").write_text(raw, encoding="utf-8")
                with self.assertRaises(ValueError):
                    stage_locales(self.source, self.dest)
                self.assertEqual(original.read_bytes(), b"previous")
                self.assertEqual(list(self.dest.iterdir()), [original])

    def test_reject_invalid_missing_and_duplicate_selections(self):
        self.write("en-US", {"1": "Grid"})
        for tag in ("", "..", "../es", r"..\es", "a", "en_US", "en-us", "EN-US",
                    "en-12", "zh-Hant-foo", "en-US-x-t", "nul", "aux", "con", "prn", "ja", "en-US"):
            with self.subTest(tag=tag), self.assertRaises((OSError, ValueError)):
                stage_locales(self.source, self.dest, ["en-US", tag])
        self.assertFalse(self.dest.exists())

    def test_reject_ambiguous_filenames(self):
        path = self.write("EN-us", {"1": "Grid"})
        with self.assertRaises(ValueError):
            stage_locales(self.source, self.dest)
        path.rename(self.source / "en-US.json")
        self.dest.mkdir(parents=True)
        old = self.dest / "en-us.pak"
        old.write_bytes(b"keep")
        with self.assertRaises(ValueError):
            stage_locales(self.source, self.dest)
        self.assertEqual(old.read_bytes(), b"keep")

    def test_output_link_cannot_overwrite_external_file(self):
        self.write("ja", {"1": "列"})
        self.dest.mkdir(parents=True)
        external = self.root / "keep"
        external.write_bytes(b"untouched")
        (self.dest / "ja.pak").hardlink_to(external)
        stage_locales(self.source, self.dest)
        self.assertEqual(external.read_bytes(), b"untouched")

    def test_cli_exact_selection(self):
        for tag in ("zh-CN", "zh-TW", "en-US", "fr"):
            self.write(tag, {"1": tag})
        command = [sys.executable, "-B", TOOLS / "locale_packs.py", "--source",
                   self.source, "--dest", self.dest, "--locales", "zh-CN,zh-TW,en-US"]
        subprocess.run(command, check=True, capture_output=True)
        self.assertEqual({p.name for p in self.dest.iterdir()}, {"zh-CN.pak", "zh-TW.pak", "en-US.pak"})


if __name__ == "__main__":
    unittest.main()
