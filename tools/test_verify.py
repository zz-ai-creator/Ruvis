"""Regression checks for the verification planner and cache identity."""
import tempfile
from unittest.mock import patch
import unittest
from pathlib import Path

import verify as v
import gpu_probe
import browser_build
import backend_contract


class Planner(unittest.TestCase):
    def test_locked_manifests_and_consumer_locks(self):
        backend_contract.check_locked(v.ROOT)

    def test_retired_backend_even_when_optional_or_aliased(self):
        for manifest in (
            {"features": {"gles": []}}, {"features": {"webgl2": []}},
            {"features": {"texture-d3d11": []}},
            {"dependencies": {"backend": {"package": "ruvis-gles", "optional": True}}},
            {"dependencies": {"raster": {"package": "tiny-skia", "optional": True}}},
            {"target": {"cfg(windows)": {"dependencies": {"usvg": "0.49"}}}},
            {"dependencies": {"skia-safe": {"features": ["gl"]}}},
            {"dependencies": {"raster": {"package": "skia-safe"}},
             "features": {"opt": ["raster?/gl"]}},
            {"target": {"cfg(windows)": {"dependencies": {
                "windows": {"features": ["Win32_Graphics_Direct3D11"]}}}}},
        ):
            with self.subTest(manifest=manifest), self.assertRaises(RuntimeError):
                backend_contract.check_manifest({"package": {"name": "ruvis"}, **manifest}, "fixture")
        for name in ("ruvis-gles", "khronos-egl", "glutin", "glow", "mozangle"):
            with self.subTest(name=name), self.assertRaises(RuntimeError):
                backend_contract.check_lock({"package": [{"name": name}]}, "fixture")

    def test_resolved_dependencies_cannot_hide_a_retired_backend(self):
        base = "skia-safe v0.157.0|binary-cache,textlayout\n"
        for row in ("skia-safe v0.157.0|embed-icudtl", "skia-bindings v0.157.0|embed-icudtl",
                    "skia-safe v0.157.0|gl", "skia-bindings v0.157.0|gl",
                    "ruvis-gles v0.1.0|default", "ruvis v0.2.0|webgl2",
                    "windows v0.62.2|Win32_Graphics_Direct3D11",
                    "windows-sys v0.59.0|Win32_Graphics_Direct3D11\nwindows-sys v0.61.2|Win32_Foundation"):
            with self.subTest(row=row), self.assertRaises(RuntimeError):
                v.matrix.check_tree("ui-core", set(), row + "\n" + base)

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
        self.assertEqual(len(v.matrix.PROFILES), 23)
        self.assertEqual([value for key,value in full.items() if key.startswith("profile-")],
                         list(v.matrix.PROFILES))
        self.assertEqual(len(full.values()), len(set(full.values())))
        self.assertTrue(full.items() <= v.plan(4,set()).items())
        suites = set()
        for group in v.GROUPS:
            cmd = v.plan(1,{group})["focused"]
            suites.update(cmd.split("--test ")[i].strip() for i in range(1,cmd.count("--test ")+1))
        self.assertTrue(suites <= {p.stem for p in (v.ROOT/"crates/ruvis/tests").glob("*.rs")})

    def test_ui_requires_skia_text_and_rejects_retired_renderers(self):
        skia = "skia-safe v0.157.0|binary-cache,textlayout (*)\n"
        v.matrix.check_tree("ui-core", set(), skia)
        with self.assertRaises(RuntimeError):
            v.matrix.check_tree("ui-core", set(), "skia-safe v0.157.0|binary-cache")
        for crate in ("ruvis-dwrite", "parley", "fontique", "swash", "resvg",
                      "tiny-skia", "tiny-skia-path", "usvg", "svgtypes", "i_overlay"):
            with self.assertRaises(RuntimeError):
                v.matrix.check_tree("ui-core", set(), skia + crate + " v0.1.0|default")
        groups = v.impact(["crates/ruvis/src/ui/skia_cpu/strikes.rs"])
        self.assertTrue({"text", "backend"} <= groups)

    def test_native_codecs_do_not_enable_optional_media(self):
        groups = v.impact(["crates/ruvis/src/ui/svg_image.rs", "crates/ruvis/tests/svg.rs"])
        self.assertEqual(groups, {"drawing"})
        jobs = v.plan(2, groups)
        self.assertIn("--test svg", jobs["focused"])
        self.assertIn("ui", jobs.values())
        for profile in ("ui", "svg", "png", "jpeg", "webp"):
            expected = v.matrix.PROFILES[profile]
            tree = f"ruvis v0.2.6|{profile}\nskia-safe v0.157.0|textlayout,jpeg"
            if profile == "ui":
                tree = tree.replace("|ui\n", "|ui,webp\n")
            if profile in {"ui", "webp"}:
                tree += ",webp,webp-decode,webp-encode"
            if profile in {"ui", "svg"}:
                tree += ",svg\nroxmltree v0.21.3|std"
            v.matrix.check_tree(profile, expected, tree)
            for crate in ("image", "image-webp", "moxcms", "zune-jpeg", "usvg", "tiny-skia"):
                with self.subTest(profile=profile, crate=crate), self.assertRaises(RuntimeError):
                    v.matrix.check_tree(profile, expected, tree + f"\n{crate} v1.0|default")
            bad = [tree.replace("textlayout", "textlayout,webp-decode")] if profile not in {"ui", "webp"} else [
                tree.replace(",webp-encode", ""), tree.replace("|webp", "|ui").replace("|ui,webp", "|ui")]
            if profile in {"ui", "svg"}:
                bad.extend([tree.replace(",svg", ""), tree.replace("roxmltree", "missing"),
                            tree.replace("|std", "|positions,std")])
            if profile in {"ui", "jpeg"}:
                bad.append(tree.replace(",jpeg", ""))
            for invalid in bad:
                with self.subTest(profile=profile, tree=invalid), self.assertRaises(RuntimeError):
                    v.matrix.check_tree(profile, expected, invalid)

    def test_optional_media_is_isolated(self):
        self.assertEqual(v.impact(["crates/ruvis/src/ui/media.rs"]), {"backend"})
        for profile, flags in (
            ("animation", "animation,webp"),
            ("apng", "animation,webp,apng,png"),
            ("avif", "animation,webp,avif"),
            ("apng,avif", "animation,webp,apng,png,avif"),
            ("media", "animation,webp,apng,png,avif,media,ui,svg,jpeg"),
        ):
            expected = v.matrix.PROFILES[profile]
            tree = f"ruvis v0.2.6|{flags}\nskia-safe v0.157.0|textlayout,jpeg,webp,webp-decode,webp-encode"
            if profile == "media":
                tree += ",svg\nroxmltree v0.21.3|std"
            if profile in {"apng", "apng,avif", "media"}:
                tree += "\nimage v0.25.10|png\npng v0.18|default"
            if profile in {"avif", "apng,avif", "media"}:
                tree += "\navif-rust v0.3|default"
            v.matrix.check_tree(profile, expected, tree)
            bad = [tree.replace("animation,", ""), tree.replace(",webp-decode", "")]
            if profile == "apng,avif":
                bad.extend([tree.replace("|animation", "|ui,animation"), tree.replace("|animation", "|media,animation")])
            for crate in ("image", "avif-rust"):
                bad.append(tree.replace(f"\n{crate} ", "\nmissing ") if crate in expected
                           else tree + f"\n{crate} v1.0|png")
            if "image" in expected:
                bad.append(tree.replace("|png\n", "|png,jpeg\n"))
            for invalid in bad:
                with self.subTest(profile=profile, tree=invalid), self.assertRaises(RuntimeError):
                    v.matrix.check_tree(profile, expected, invalid)

    def test_window_uses_winit_backends_without_raw_drm(self):
        tree = ("ruvis v0.2.6|window\nskia-safe v0.157.0|textlayout,jpeg\n"
                "winit v0.30.13|x11,wayland,wayland-dlopen\n"
                "softbuffer v0.4.8|x11,x11-dlopen,wayland,wayland-dlopen")
        expected = v.matrix.PROFILES["window"]
        v.matrix.check_tree("window", expected, tree)
        for bad in [tree + ",kms,drm", tree.replace(",x11-dlopen", ""),
                    tree.removesuffix(",wayland-dlopen")]:
            with self.assertRaises(RuntimeError):
                v.matrix.check_tree("window", expected, bad)

    def test_windows_clipboard_and_desktop_exclude_arboard_and_image(self):
        for windows in (True, False):
            profiles = v.matrix.profiles(windows)
            clipboard = "clipboard-win" if windows else "arboard"
            other = "arboard" if windows else "clipboard-win"
            for profile in ("clipboard", "clipboard-files", "clipboard-image", "desktop"):
                expected = profiles[profile]
                names = {"winit", clipboard}
                skia = "textlayout,jpeg"
                if profile == "desktop":
                    names.update({"accesskit", "roxmltree"})
                    skia += ",svg,webp,webp-encode,webp-decode"
                if not windows and profile in {"clipboard-image", "desktop"}:
                    names.add("image")
                self.assertEqual(expected, names)
                enabled = "desktop,webp" if profile == "desktop" else profile
                tree = f"ruvis v0.2.6|{enabled}\nskia-safe v0.157.0|{skia}\n" + "".join(
                    f"{name} v1.0|default\n" for name in names)
                v.matrix.check_tree(profile, expected, tree)
                for dependency in {other, "image", "tiny-skia", "i_overlay"} - expected:
                    with self.subTest(windows=windows, profile=profile, dependency=dependency), self.assertRaises(RuntimeError):
                        v.matrix.check_tree(profile, expected, tree + dependency + " v1.0|default")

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

    def test_texture_protocol_is_standalone(self):
        tree = "ruvis v0.1.0|texture\n"
        v.matrix.check_tree("texture", set(), tree)
        for dependency in ("skia-safe", "winit", "ash", "ruvis-skia"):
            with self.assertRaises(RuntimeError):
                v.matrix.check_tree("texture", set(), tree + dependency + " v0.1.0|default")

    def test_native_backend_is_opt_in(self):
        groups = v.impact(["crates/ruvis-skia/src/native.rs"])
        self.assertEqual(groups, {"backend", "input", "drawing"})
        jobs = v.plan(2, groups)
        base = "skia-safe v0.157.0|binary-cache,textlayout"
        with self.assertRaises(RuntimeError):
            v.matrix.check_tree("ui-core", set(), base + ",vulkan")
        for feature in ("vulkan", "skia-gpu"):
            self.assertIn(feature, jobs.values())
            required = v.matrix.PROFILES[feature]
            ruvis = "vulkan" if feature == "vulkan" else "skia-gpu,desktop,vulkan,webp"
            codecs = "" if feature == "vulkan" else ",jpeg,svg,webp,webp-encode,webp-decode"
            tree = (f"ruvis v0.2.6|{ruvis}\n{base}{codecs},ganesh,vulkan\nruvis-skia v0.1.0|native\n"
                    + "".join(f"{crate} v0.1.0|default\n" for crate in required - {"ruvis-skia"}))
            v.matrix.check_tree(feature, required, tree)
            for invalid in (tree.replace(",vulkan", ""), tree.replace("ash-window ", "missing "),
                            tree.replace(",vulkan", ",vulkan,gl"), tree.replace("native", "browser"),
                            tree.replace(",ganesh", ""), tree.replace(",ganesh", ",ganesh,d3d"),
                            tree.replace(",ganesh", ",ganesh,webp") if feature == "vulkan" else tree.replace(",webp-encode", ""),
                            tree + "tiny-skia v0.11.4|default",
                            tree.replace(ruvis + "\n", "desktop\n")):
                with self.subTest(feature=feature, tree=invalid), self.assertRaises(RuntimeError):
                    v.matrix.check_tree(feature, required, invalid)
        self.assertEqual(v.matrix.PROFILES["vulkan"], {"winit", "ash", "ash-window", "ruvis-skia"})

    def test_gpu_platform_needs_two_verified_presentations_on_the_requested_device(self):
        expected = "verified 15360 RGB pixels\n"
        gpu = "Skia Vulkan (A)"
        software = "Skia Vulkan (llvmpipe, software)"
        log = f"renderer={gpu}\n{expected}window renderer={gpu}\n{expected}"
        self.assertEqual(gpu_probe.check_platform(log, "default"), gpu)
        cpu = log.replace(gpu, software)
        self.assertEqual(gpu_probe.check_platform(cpu, "lavapipe"), software)
        window = f"window renderer={gpu}\n"
        repeated = log + window + expected
        self.assertEqual(gpu_probe.check_platform(repeated, "default"), gpu)
        for bad in (log + window, log + expected, log + window + "verified 15359 RGB pixels\n",
                    log + log, log + window.replace(gpu, "Skia Vulkan (B)") + expected,
                    repeated.replace(expected, "", 1) + expected):
            with self.assertRaises(ValueError):
                gpu_probe.check_platform(bad, "default")
        for bad in (cpu, log.replace(gpu, "Ruvis software"), log.replace(gpu, "Skia Vulkan (B)", 1),
                    log.replace(expected, "", 1), log.replace("window ", "")):
            with self.assertRaises(ValueError):
                gpu_probe.check_platform(bad, "default")
        with self.assertRaises(ValueError):
            gpu_probe.check_platform(log, "lavapipe")

    def test_prepared_device_reuses_only_the_device(self):
        initial = "skia_gpu initialize 42 us\nskia_gpu create-context 3 us\n"
        retained = "skia_gpu reuse 1 us\nskia_gpu create-context 2 us\n"
        gpu_probe.check_contexts(initial + retained, [False, True])
        for bad in (initial, initial + initial, retained + initial, initial + retained + retained):
            with self.assertRaises(ValueError):
                gpu_probe.check_contexts(bad, [False, True])

    def test_browser_cleanup_is_local_and_only_after_success(self):
        with tempfile.TemporaryDirectory(dir=v.ROOT/"target") as root:
            target = Path(root)
            site = target / "settings"
            other = target / "saved" / "settings"
            retired = ("webgl2.wasm", "webgl2.mjs", "webgl.js")
            keep = ("webgl2.wasm.log", "custom.js", "receipt.json")
            for folder in (site, other):
                folder.mkdir(parents=True)
                for name in retired + keep:
                    (folder / name).write_bytes(b"keep")
            src = target / "web_settings"
            src.with_suffix(".js").write_text("export default 1")
            with patch.dict(v.os.environ, CARGO_TARGET_DIR=root):
                with self.assertRaises(FileNotFoundError):
                    browser_build.install_module(site, src)
                self.assertTrue(all((site / name).exists() for name in retired))
                src.with_suffix(".wasm").write_bytes(b"wasm")
                browser_build.install_module(other, src)
                browser_build.install_module(site, src)
            self.assertFalse(any((site / name).exists() for name in retired))
            for folder, names in ((site, keep), (other, retired + keep)):
                for name in names:
                    self.assertEqual((folder / name).read_bytes(), b"keep")

    def test_browser_uses_one_cpu_module(self):
        with tempfile.TemporaryDirectory(dir=v.ROOT/"target") as root:
            target = Path(root)
            site = target / "site"
            folder = target / browser_build.TARGET / "release" / "examples"
            folder.mkdir(parents=True)
            (folder / "web_settings.js").write_text("export default 1")
            (folder / "web_settings.wasm").write_bytes(b"wasm")
            with patch.dict(v.os.environ, CARGO_TARGET_DIR=root), patch.object(v.subprocess, "run") as run:
                browser_build.build(site, "web_settings")
            args = run.call_args.args[0]
            self.assertEqual(args[args.index("--features") + 1], "ui,skia-safe/textlayout,skia-webp")
            self.assertIn("--features ui,skia-safe/textlayout,skia-webp ", v.plan(4, set())["web-doc"])
            self.assertIn("-Clink-arg=-sEXPORTED_RUNTIME_METHODS=HEAPU8", args)
            self.assertIn("-Clink-arg=-sGL_ENABLE_GET_PROC_ADDRESS=0", args)
            self.assertEqual({p.name for p in site.iterdir()}, {"ui.mjs", "ui.wasm", "runtime.js"})
            self.assertEqual((site / "ui.wasm").read_bytes(), b"wasm")


if __name__ == "__main__":
    (v.ROOT/"target").mkdir(exist_ok=True)
    unittest.main()
