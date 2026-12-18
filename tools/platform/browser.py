"""Run the same WebAssembly fixture in Canvas and WebGL2 without a server."""
import base64
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

chrome, wasm = sys.argv[1:]
out = Path(wasm).resolve().parent
shaders = Path("crates/ruvis-gles/src")
page = out / "probe.html"
sources = dict(WASM=base64.b64encode(Path(wasm).read_bytes()).decode(),
               VERT=(shaders / "fill.vert").read_text(),
               FRAG=(shaders / "fill.frag").read_text())
page.write_text("<title>failed</title><body><script>window.onerror=m=>document.title+=' '+m;" +
                "".join(f"const {k}={json.dumps(v)};" for k,v in sources.items()) +
                Path(__file__).with_suffix(".js").read_text() + "</script>")
with tempfile.TemporaryDirectory(dir=out, ignore_cleanup_errors=True) as profile:
    run = subprocess.run([chrome, "--headless", "--no-first-run", "--disable-background-networking",
                          "--user-data-dir=" + profile, "--enable-unsafe-swiftshader", "--dump-dom",
                          page.as_uri()], stdout=subprocess.PIPE, timeout=90, check=True)
    title = re.search(b"<title>(.*?)</title>", run.stdout).group(1).decode()
    print(title)
    if not title.startswith("canvas-ok webgl2-ok "):
        raise SystemExit(1)
