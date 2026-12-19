"""Compare identical scenes in Chromium. Pass the browser executable as argv[1]."""
import io
import json
import os
import sys
import threading
from pathlib import Path
from http.server import ThreadingHTTPServer, SimpleHTTPRequestHandler
from PIL import Image, ImageChops
from playwright.sync_api import sync_playwright

site = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve() / "path-frames"


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(site), **kwargs)

    def log_message(self, *args):
        pass


server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
reference = {}
results = {}
with sync_playwright() as pw:
    browser = pw.chromium.launch(
        executable_path=sys.argv[1], headless=True,
        args=["--enable-gpu", "--use-angle=d3d11"] if sys.platform == "win32" else ["--enable-gpu"],
    )
    for mode in ("drawing", "canvas"):
        for backend in ("software", "gpu"):
            page = browser.new_page(viewport={"width": 720, "height": 460})
            page.on("pageerror", lambda e: print(e, flush=True))
            page.goto(f"http://127.0.0.1:{server.server_port}/?test&{mode}&{backend}")
            page.wait_for_function("!!window.run", timeout=15000)
            result = page.evaluate("run()")
            results[mode + "-" + backend] = result
            print(mode, backend, result, flush=True)
            if backend == "gpu":
                assert result["calls"] > 0
            for i in (210, 238, 302):
                page.evaluate("i => sample(i)", i)
                img = Image.open(io.BytesIO(page.locator("canvas").screenshot())).convert("RGB")
                img.save(site / f"{mode}-{backend}-{i}.png")
                assert img.getpixel((16 + i * 7 % 604, 40)) == (218, 62, 35)
                diff = ImageChops.difference(reference.setdefault(i, img), img)
                print(i, diff.getbbox(), diff.getextrema(), flush=True)
                assert diff.getbbox() is None
            page.close()
    browser.close()
server.shutdown()
if len(sys.argv) > 2:
    Path(sys.argv[2]).write_text(json.dumps(results, indent=2))
