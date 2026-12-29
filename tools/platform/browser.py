"""Run the WebAssembly fixture in Canvas2D without a server."""
import base64
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

chrome, wasm = sys.argv[1:]
out = Path(wasm).resolve().parent
page = out / "probe.html"
wasm_data = base64.b64encode(Path(wasm).read_bytes()).decode()
page.write_text("<title>failed</title><body><script>window.onerror=m=>document.title+=' '+m;" +
                f"const WASM={json.dumps(wasm_data)};" +
                Path(__file__).with_suffix(".js").read_text() + "</script>")
with tempfile.TemporaryDirectory(dir=out, ignore_cleanup_errors=True) as profile:
    run = subprocess.run([chrome, "--headless", "--no-first-run", "--disable-background-networking",
                          "--user-data-dir=" + profile, "--disable-gpu", "--dump-dom",
                          page.as_uri()], stdout=subprocess.PIPE, timeout=90, check=True)
    title = re.search(b"<title>(.*?)</title>", run.stdout).group(1).decode()
    print(title)
    if title != "canvas-ok 15360 pixels":
        raise SystemExit(1)
