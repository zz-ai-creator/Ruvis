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
reference = {}
with sync_playwright() as pw:
    browser = pw.chromium.launch(
        executable_path=sys.argv[1], headless=True,
        args=["--enable-gpu", "--use-angle=d3d11"] if sys.platform == "win32" else ["--enable-gpu"],
    )
    page = browser.new_page()
    page.on("pageerror", lambda e: print(e, flush=True))
    page.goto(f"http://127.0.0.1:{server.server_port}/")
    data = page.evaluate("window.results")
    version = browser.version
    browser.close()
server.shutdown()

out = site / "results"
out.mkdir(exist_ok=True)
report = {"chrome": version, "renderer": data["gpu"]["renderer"], "frames": {}}
print(version, report["renderer"])


def image(pixels):
    return Image.frombytes("RGBA", (96, 64), base64.b64decode(pixels)).convert("RGB")


for name, ref in data["web"].items():
    web = image(ref)
    web.save(out / (name + "-chrome.png"))
    row = report["frames"][name] = {}
    for mode in ("software", "gpu"):
        sample = data[mode]["frames"][name]
        actual = image(sample.pop("pixels"))
        delta = ImageChops.difference(web, actual)
        actual.save(out / (name + "-" + mode + ".png"))
        delta.save(out / (name + "-" + mode + "-diff.png"))
        count = sum(n for n, color in delta.getcolors(96 * 64) if color != (0, 0, 0))
        row[mode] = dict(sample, different=count, peak=[m for _, m in delta.getextrema()])
(out / "report.json").write_text(json.dumps(report, indent=2))
for mode in ("software", "gpu"):
    assert Image.open(out / f"text-{mode}.png").getextrema()[0][0] < 255
for name, row in report["frames"].items():
    assert bool(row["gpu"]["paths"]) == (name != "pixel"), name
print("direct", sum(bool(r["gpu"]["paths"]) for r in report["frames"].values()))
for mode in ("software", "gpu"):
    failed = [k for k, v in report["frames"].items() if v[mode]["different"]]
    print(mode, len(failed), "strict failures", failed)
if any(r[m]["different"] for r in report["frames"].values() for m in ("software", "gpu")):
    sys.exit(1)
