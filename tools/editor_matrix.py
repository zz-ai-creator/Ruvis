"""Compare editor frames in Chrome. Build a matched module unless a path is provided."""
import functools
import http.server
import json
import os
from pathlib import Path
import sys
import threading
from playwright.sync_api import sync_playwright

target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
site = target / "editor-matrix"
site.mkdir(exist_ok=True, parents=True)
from browser_build import build, install_module
if len(sys.argv) > 2:
    install_module(site, Path(sys.argv[2]))
else:
    build(site, "editor_matrix", extra=["large-editor"])
(site/"index.html").write_text("<!doctype html><title>Editor matrix</title>")
handler = functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(site))
with http.server.ThreadingHTTPServer(("127.0.0.1",0),handler) as server,sync_playwright() as pw:
    threading.Thread(target=server.serve_forever,daemon=True).start()
    browser=pw.chromium.launch(executable_path=sys.argv[1])
    page=browser.new_page()
    page.goto(f"http://127.0.0.1:{server.server_port}/")
    result=page.evaluate("""async ([rows,win]) => {
        const {loadExample,checkFrame}=await import('./runtime.js');
        const canvas=new OffscreenCanvas(640,320);
        const api=await loadExample(canvas);
        const ctx=canvas.getContext("2d");
        api.editor_setup(rows,win);
        const cpu=[],diff=[];
        for(let i=0;i<114;i++){
            const t=performance.now();
            const ptr=api.editor_frame(i===113?135:i);
            const elapsed=performance.now()-t;
            if(i>=10&&i<110)cpu.push(elapsed);
            if(i>=110)diff.push(checkFrame(ctx,api,ptr));
        }
        function summary(a){a.sort((x,y)=>x-y);return [a[49],a[89]];}
        return {renderer:"Skia CPU",cpu_ms:summary(cpu),diff};
    }""", [int(os.getenv("RUVIS_MATRIX_ROWS","12")),os.getenv("RUVIS_MATRIX_WINDOW")=="1"])
    print(browser.version,json.dumps(result))
    assert result["diff"]==[0,0,0,0]
    browser.close()
    server.shutdown()
