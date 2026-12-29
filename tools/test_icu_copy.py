"""Regression checks for Windows executable staging without running a probe."""
from contextlib import chdir
import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

import icu_build
from icu_copy import copy_icu

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS / "platform"))
import artifact


class IcuSelection(unittest.TestCase):
    def test_default_and_named_presets(self):
        self.assertEqual(icu_build.selection({}), {"RUVIS_ICU_PROFILE": "zh-en"})
        for profile in ("full", "multilingual", "minimal", "zh-en", "cjk"):
            with self.subTest(profile=profile):
                self.assertEqual(
                    icu_build.selection({"profile": profile, "delivery": "external"}),
                    {"RUVIS_ICU_PROFILE": profile},
                )

    def test_command_line_replaces_manifest_selection(self):
        languages = ["en", "zh-Hant-TW", "ja"]
        expected = {"RUVIS_ICU_PROFILE": "custom", "RUVIS_ICU_LANGUAGES": "en,zh-Hant-TW,ja"}
        self.assertEqual(icu_build.selection({"languages": languages}), expected)
        self.assertEqual(icu_build.selection({"profile": "custom", "languages": languages}), expected)
        self.assertEqual(icu_build.selection({"profile": "full"}, languages=languages), expected)
        self.assertEqual(
            icu_build.selection({"languages": languages}, profile="minimal"),
            {"RUVIS_ICU_PROFILE": "minimal"},
        )

    def test_invalid_configuration(self):
        for settings in (
            [], {"unknown": True}, {"delivery": "embedded"}, {"profile": "other"},
            {"profile": "custom"}, {"profile": "full", "languages": ["th"]},
            {"languages": "en"}, {"languages": []}, {"languages": ["en", " "]},
            {"languages": ["en,ja"]}, {"languages": [1]},
        ):
            with self.subTest(settings=settings), self.assertRaises(ValueError):
                icu_build.selection(settings)


class IcuCopy(unittest.TestCase):
    def setUp(self):
        target = TOOLS.parent / "target"
        target.mkdir(exist_ok=True)
        temp = tempfile.TemporaryDirectory(dir=target)
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.source = self.root / "build"
        self.source.mkdir()
        self.data = self.source / "icudtl.dat"

    def build_output(self, profile="cjk"):
        data = b"dictionary"
        self.data.write_bytes(data)
        digest = list(hashlib.sha256(data).digest())
        (self.source / "icu.rs").write_text(
            f'pub const PROFILE: &str = "{profile}";\n'
            f"pub const LENGTH: u64 = {len(data)};\n"
            f"pub const HASH: [u8;32] = {digest};\n",
            encoding="utf-8",
        )
        app = self.root / "grid.exe"
        app.write_bytes(b"application")
        return [
            {"reason": "build-script-executed", "package_id": "ruvis-id", "out_dir": str(self.source)},
            {"reason": "compiler-artifact", "package_id": "ruvis-id", "target": {"name": "ruvis"},
             "features": ["ui-core"], "executable": None},
            {"reason": "compiler-artifact", "package_id": "app-id", "target": {"name": "grid"},
             "features": [], "executable": str(app)},
        ]

    def stage(self, messages, options=None, **kwargs):
        # Cargo messages and fixture files are the only inputs. Never launch a build.
        if options is None:
            options = icu_build.selection({}, profile="cjk")
        with patch.object(icu_build.subprocess, "run") as cargo:
            cargo.return_value.stdout = b"\n".join(json.dumps(m).encode() for m in messages)
            receipt = icu_build.stage(
                self.root / "Cargo.toml", self.root / "app", "grid", True,
                options, ["--features", "desktop"], **kwargs,
            )
            cargo.assert_called_once()
            return receipt, cargo.call_args.kwargs["env"]

    def test_stage_uses_matching_cargo_output_and_clears_inherited_selection(self):
        messages = self.build_output()
        messages.append({"reason": "build-script-executed", "package_id": "other",
                         "out_dir": str(self.root / "stale")})
        inherited = {"RUVIS_ICU_PROFILE": "custom", "RUVIS_ICU_LANGUAGES": "lo,km"}
        with patch.dict(os.environ, inherited):
            receipt, env = self.stage(messages)
        self.assertEqual(env["RUVIS_ICU_PROFILE"], "cjk")
        self.assertNotIn("RUVIS_ICU_LANGUAGES", env)
        self.assertEqual(receipt["configuration"], {"RUVIS_ICU_PROFILE": "cjk"})
        expected = {"grid.exe": b"application", "icudtl.dat": b"dictionary"}
        self.assertEqual(set(receipt["files"]), set(expected))
        for filename, data in expected.items():
            self.assertEqual((self.root / "app" / filename).read_bytes(), data)
            self.assertEqual(receipt["files"][filename], {
                "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest(),
            })
        self.assertEqual(self.stage(messages)[0], receipt)

    def test_example_language_packs_are_selected_separately_from_icu(self):
        messages = self.build_output()
        source = self.root / "examples/grid/locales"
        source.mkdir(parents=True)
        for tag in ("en-US", "zh-CN", "zh-TW"):
            (source / f"{tag}.json").write_text(json.dumps({"1": tag}), encoding="utf-8")
        receipt, _ = self.stage(messages, locales=["zh-TW"])
        self.assertEqual(set(receipt["files"]), {"grid.exe", "icudtl.dat", "locales/zh-TW.pak"})
        self.assertEqual(receipt["configuration"], {"RUVIS_ICU_PROFILE": "cjk"})
        path = self.root / "app/locales/zh-TW.pak"
        original = path.read_bytes()
        self.assertEqual(receipt["files"]["locales/zh-TW.pak"]["sha256"],
                         hashlib.sha256(original).hexdigest())
        receipt, _ = self.stage(messages)
        self.assertEqual(len(receipt["files"]), 5)
        self.assertEqual(path.read_bytes(), original)

    def test_custom_language_selection_matches_trimmed_build_tags(self):
        messages = self.build_output(profile="custom")
        options = icu_build.selection({}, languages=["en", " zh-Hant-TW ", "th"])
        (self.source / "icu.languages").write_text("en,zh-Hant-TW,th", encoding="utf-8")
        receipt, env = self.stage(messages, options)
        self.assertEqual(env["RUVIS_ICU_LANGUAGES"], "en,zh-Hant-TW,th")
        self.assertEqual(receipt["configuration"], options)
        self.assertEqual(set(receipt["files"]), {"grid.exe", "icudtl.dat"})
        self.assertFalse((self.root / "app" / "icu.languages").exists())

    def test_custom_rejects_missing_or_stale_language_selection(self):
        messages = self.build_output(profile="custom")
        options = icu_build.selection({"languages": ["en", "zh-Hant", "th"]})
        with self.assertRaises((FileNotFoundError, ValueError)):
            self.stage(messages, options)
        for tags in ("", "en,zh-Hant", "en,zh-Hans,th", "th,zh-Hant,en"):
            with self.subTest(tags=tags):
                (self.source / "icu.languages").write_text(tags, encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "custom ICU language"):
                    self.stage(messages, options)
        self.assertFalse((self.root / "app").exists())

    def test_multiple_output_directories_for_one_package_are_ambiguous(self):
        messages = self.build_output()
        stale = dict(messages[0], out_dir=str(self.root / "other"))
        # A last-write-wins map would silently accept the first ordering.
        for rows in ([stale, *messages], [*messages, stale]):
            with self.subTest(rows=rows), self.assertRaisesRegex(ValueError, "one Ruvis ICU package"):
                self.stage(rows)
        self.assertFalse((self.root / "app").exists())
        # Repeated notifications for the same directory are unambiguous.
        receipt, _ = self.stage([messages[0], *messages])
        self.assertEqual(set(receipt["files"]), {"grid.exe", "icudtl.dat"})

    def test_source_disappearing_after_validation_keeps_the_old_application(self):
        messages = self.build_output()
        dest = self.root / "app"
        dest.mkdir()
        (dest / "grid.exe").write_bytes(b"old app")
        (dest / self.data.name).write_bytes(b"old data")

        def remove_before_copy(source, destination):
            self.data.unlink()
            copy_icu(source, destination)

        with patch.object(icu_build, "copy_icu", side_effect=remove_before_copy):
            with self.assertRaisesRegex(ValueError, "staged ICU data"):
                self.stage(messages)
        self.assertEqual((dest / "grid.exe").read_bytes(), b"old app")
        self.assertEqual((dest / self.data.name).read_bytes(), b"old data")

    def test_reject_missing_ambiguous_or_embedded_cargo_output(self):
        messages = self.build_output()
        second = [dict(messages[0], package_id="second", out_dir=str(self.root / "other")),
                  dict(messages[1], package_id="second")]
        for invalid in (messages[1:], messages[:-1], messages + second,
                        [messages[0], dict(messages[1], features=[]), messages[2]]):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                self.stage(invalid)
        for crate in ("skia_safe", "skia_bindings"):
            dependency = dict(messages[1], target={"name": crate}, features=["embed-icudtl"])
            with self.subTest(crate=crate), self.assertRaisesRegex(ValueError, "embed-icudtl"):
                self.stage(messages + [dependency])
        self.assertFalse((self.root / "app").exists())

    def test_reject_wrong_profile_incomplete_contract_or_corrupt_data(self):
        with self.assertRaises(ValueError):
            self.stage(self.build_output(profile="minimal"))
        messages = self.build_output()
        for data in (b"dictionary!", b"dictionarY"):
            with self.subTest(data=data), self.assertRaises(ValueError):
                self.data.write_bytes(data)
                self.stage(messages)
        self.data.unlink()
        with self.assertRaises((FileNotFoundError, ValueError)):
            self.stage(messages)
        self.data.write_bytes(b"dictionary")
        (self.source / "icu.rs").write_text('pub const PROFILE: &str = "cjk";\n')
        with self.assertRaises(ValueError):
            self.stage(messages)
        self.assertFalse((self.root / "app").exists())

    def test_conflict_keeps_previous_application_and_data(self):
        dest = self.root / "app"
        dest.mkdir()
        (dest / "grid.exe").write_bytes(b"old app")
        (dest / self.data.name).write_bytes(b"old data")
        with self.assertRaisesRegex(ValueError, "Conflicting ICU"):
            self.stage(self.build_output())
        self.assertEqual((dest / "grid.exe").read_bytes(), b"old app")
        self.assertEqual((dest / self.data.name).read_bytes(), b"old data")

    def test_failed_copy_does_not_leave_partial_data(self):
        def interrupted(source, output):
            output.write(source.read(1))
            raise OSError("interrupted")

        self.data.write_bytes(b"dictionary")
        with patch("icu_copy.shutil.copyfileobj", side_effect=interrupted):
            with self.assertRaisesRegex(OSError, "interrupted"):
                copy_icu(self.source, self.root)
        self.assertFalse((self.root / self.data.name).exists())
        copy_icu(self.source, self.root)
        self.assertEqual((self.root / self.data.name).read_bytes(), b"dictionary")

    def test_shared_benchmark_directory(self):
        dest = self.root / "apps"
        dest.mkdir()
        staged = dest / self.data.name
        copy_icu(self.source, dest)
        self.assertFalse(staged.exists())
        self.data.write_bytes(b"first")
        copy_icu(self.source, dest)
        copy_icu(self.source, dest)
        self.data.write_bytes(b"other")
        with self.assertRaisesRegex(ValueError, "Conflicting ICU"):
            copy_icu(self.source, dest)
        self.assertEqual(staged.read_bytes(), b"first")

    def test_probe_checksum_and_legacy_build(self):
        with chdir(self.root):
            Path("LICENSE").write_text("license")
            Path("renderer.log").write_text("probe")
            (self.source / "platform_probe.exe").write_bytes(b"exe")
            meta = {"target": "x86_64-pc-windows-msvc"}
            legacy = artifact.archive(self.source, False, meta, self.root)
            self.assertFalse((legacy / self.data.name).exists())
            self.data.write_bytes(b"data")
            archive = artifact.archive(self.source, False, meta, self.root)
            self.assertEqual((archive / self.data.name).read_bytes(), b"data")
            digest = hashlib.sha256(b"data").hexdigest()
            self.assertIn(f"{digest}  icudtl.dat", (archive / "SHA256SUMS").read_text().splitlines())
            (self.source / "platform_probe.wasm").write_bytes(b"wasm")
            (self.source / "probe.html").write_text("web")
            web = artifact.archive(self.source, True, {}, self.root)
            self.assertFalse((web / self.data.name).exists())


if __name__ == "__main__":
    unittest.main()
