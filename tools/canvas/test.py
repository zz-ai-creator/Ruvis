"""Compare identical scenes in Chromium. Pass the browser executable as argv[1]."""
import base64
import json
import os
import sys
import threading
from pathlib import Path
from http.server import ThreadingHTTPServer, SimpleHTTPRequestHandler
from PIL import Image, ImageChops
from playwright.sync_api import sync_playwright

site = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve() / "canvas"


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(site), **kwargs)

    def log_message(self, *args):
        pass


server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
extended = "--extended" in sys.argv[2:]
strikes = "--strikes" in sys.argv[2:]
query = "&".join(flag for flag in ("extended", "strikes", "drawing") if "--" + flag in sys.argv[2:])
with sync_playwright() as pw:
    browser = pw.chromium.launch(
        executable_path=sys.argv[1], headless=True,
        args=["--enable-gpu", "--use-angle=d3d11"] if sys.platform == "win32" else ["--enable-gpu"],
    )
    if "--rgba" in sys.argv[2:] or "--random" in sys.argv[2:]:
        from rgba import compare
        try:
            ok = compare(browser, site, server.server_port, "--random" in sys.argv[2:] and "--rgba" not in sys.argv[2:])
        finally:
            browser.close()
            server.shutdown()
        sys.exit(0 if ok else 1)
    page = browser.new_page()
    page.on("pageerror", lambda e: print(e, flush=True))
    page.goto(f"http://127.0.0.1:{server.server_port}/" + ("?" + query if query else ""))
    data = page.evaluate("window.results")
    version = browser.version
    browser.close()
server.shutdown()

out = site / (query.replace("&", "-") + "-results" if query else "results")
out.mkdir(exist_ok=True)
report = {"chrome": version, "renderer": data["gpu"]["renderer"], "frames": {}}
report["textWidth"] = data["textWidth"]
print(version, report["renderer"])


def image(pixels):
    return Image.frombytes("RGBA", (96, 64), base64.b64decode(pixels)).convert("RGB")


if "excluded" in data:
    report["excluded"] = data["excluded"]
    report["drawingRenderer"] = data["drawingGpu"]["renderer"]
    assert report["drawingRenderer"] == report["renderer"]
    expected = data["web"].keys() - data["excluded"].keys()
    assert expected == data["drawingGpu"]["frames"].keys() == data["drawingSoftware"]["frames"].keys()
    assert expected and "swiftshader" not in report["renderer"].lower()

for name, ref in data["web"].items():
    web = image(ref)
    web.save(out / (name + "-chrome.png"))
    row = report["frames"][name] = {}
    modes = ["software", "gpu"]
    if "excluded" in data and name not in data["excluded"]:
        modes.extend(["drawingSoftware", "drawingGpu"])
    for mode in modes:
        sample = data[mode]["frames"][name]
        actual = image(sample.pop("pixels"))
        delta = ImageChops.difference(web, actual)
        actual.save(out / (name + "-" + mode + ".png"))
        delta.save(out / (name + "-" + mode + "-diff.png"))
        if name in ("text", "text-masks"):
            sample["widthDelta"] = sample["width"] - report["textWidth"]
            for region, top in (("fill", 0), ("stroke", 32)):
                band = delta.crop((0, top, delta.width, top + 32))
                sample[region] = dict(
                    different=sum(n for n, rgb in band.getcolors(band.width * band.height) if any(rgb)),
                    absoluteRGB=sum(band.tobytes()),
                    peak=[m for _, m in band.getextrema()],
                )
        if name.startswith("strike-"):
            sample["absoluteRGB"] = sum(delta.tobytes())
        count = sum(n for n, color in delta.getcolors(96 * 64) if color != (0, 0, 0))
        row[mode] = dict(sample, different=count, peak=[m for _, m in delta.getextrema()])
if "excluded" in data:
    if extended and strikes:
        assert len(report["frames"]) == 197 and len(expected) == 197
    groups = {"gpuPaths": [], "compositedLayers": []}
    for name in sorted(expected):
        row = report["frames"][name]
        groups["gpuPaths" if row["drawingGpu"]["paths"] else "compositedLayers"].append(name)
    gpu_rows = {k: report["frames"][k]["drawingGpu"] for k in sorted(expected)}
    groups["imageSampling"] = [k for k, row in gpu_rows.items() if row["imageOps"]]
    groups["vectorText"] = [k for k, row in gpu_rows.items() if row["glyphRuns"]]
    groups["noBitmapSource"] = [k for k, row in gpu_rows.items() if row["paths"] and not row["imageOps"]]
    report["drawingSubmission"] = groups
    report["common"] = {}
    for mode in ("software", "gpu", "drawingSoftware", "drawingGpu"):
        samples = [report["frames"][k][mode] for k in expected]
        report["common"][mode] = dict(
            cases=len(samples), exact=sum(s["different"] == 0 for s in samples),
            different=sum(s["different"] for s in samples), peak=max(max(s["peak"]) for s in samples),
        )
(out / "report.json").write_text(json.dumps(report, indent=2))
for mode in ("software", "gpu"):
    assert Image.open(out / f"text-{mode}.png").getextrema()[0][0] < 255
for name, row in report["frames"].items():
    assert bool(row["gpu"]["paths"]) == (name != "pixel"), name
if strikes:
    names = [k for k in report["frames"] if k.startswith("strike-")]
    assert len(names) == 112
    for name in names:
        assert Image.open(out / f"{name}-software.png").tobytes() == Image.open(
            out / f"{name}-gpu.png"
        ).tobytes(), name
print("GPU submissions", sum(bool(r["gpu"]["paths"]) for r in report["frames"].values()))
if extended:
    # This case uploads CPU glyph masks for GPU composition.
    assert Image.open(out / "text-masks-software.png").tobytes() == Image.open(
        out / "text-masks-gpu.png"
    ).tobytes()
    assert report["frames"]["text-masks"]["gpu"]["uploaded"] > 0
    # Independently rendered contours and cached masks share the same
    # per-glyph transfer and compositing order in this opaque text scene.
    for backend in ("software", "gpu"):
        assert Image.open(out / f"text-{backend}.png").tobytes() == Image.open(
            out / f"text-masks-{backend}.png"
        ).tobytes(), backend
if "excluded" in data:
    print("Drawing GPU path submissions", sum(bool(report["frames"][k]["drawingGpu"]["paths"]) for k in expected), "/", len(expected))
    assert groups["gpuPaths"]
    assert not any(row["bitmapTiles"] for row in gpu_rows.values())
    assert gpu_rows["text"]["glyphRuns"] == 2 and gpu_rows["text"]["imageOps"] == 0
    assert gpu_rows["text"]["widthDelta"] == 0
    if extended:
        assert gpu_rows["text-masks"]["imageOps"] == 2
        assert gpu_rows["text-masks"]["widthDelta"] == 0
    if strikes:
        assert all(gpu_rows[name]["imageOps"] == 1 for name in names)
    if extended and strikes:
        assert len(groups["gpuPaths"]) == 197
for mode in sorted({m for row in report["frames"].values() for m in row}):
    failed = [k for k, v in report["frames"].items() if mode in v and v[mode]["different"]]
    print(mode, len(failed), "strict failures", failed)
if any(r[m]["different"] for r in report["frames"].values() for m in r):
    sys.exit(1)
