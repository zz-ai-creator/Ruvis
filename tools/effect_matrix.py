"""Run after building the webgl2 effect_matrix example. Pass Chrome as argv[1]."""
import functools
import io
from PIL import Image
import http.server
import os
import shutil
import sys
import threading
from pathlib import Path

from playwright.sync_api import sync_playwright

target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
site = target / "effect-matrix"
site.mkdir(exist_ok=True)
for path in ("tools/settings/webgl.js", "crates/ruvis-gles/src/quad.vert",
             "crates/ruvis-gles/src/quad.frag",
             target / "wasm32-unknown-unknown/release/examples/effect_matrix.wasm"):
    shutil.copy(path, site)
(site / "index.html").write_text("<canvas width=192 height=128></canvas>")
handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(site))
with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server, sync_playwright() as pw:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    browser = pw.chromium.launch(executable_path=sys.argv[1])
    page = browser.new_page()
    page.goto(f"http://127.0.0.1:{server.server_port}/")
    print(browser.version)
    print(page.evaluate("""async () => {
        const {connect}=await import("./webgl.js");
        const bytes=await (await fetch("effect_matrix.wasm")).arrayBuffer();
        async function create(){
            let api;
            const canvas=new OffscreenCanvas(192,128);
            const d=await connect(canvas,()=>api.memory);
            api=(await WebAssembly.instantiate(bytes,{env:d.env})).instance.exports;
            return {d,api};
        }
        const cpu=await create(), gpu=await create(), samples=[];
        const ptr=cpu.api.blur_reference();
        window.reference=Array.from(new Uint32Array(cpu.api.memory.buffer,ptr,400*160));
        for(let i=0;i<12;i++){
            let t=performance.now();
            const ptr=cpu.api.effect_frame(i,false);
            const sw=performance.now()-t;
            const p=new Uint32Array(cpu.api.memory.buffer,ptr,192*128);
            t=performance.now();
            const uploaded=gpu.api.effect_frame(i,true);
            gpu.d.present();
            const gl=performance.now()-t;
            const q=await gpu.d.readback();
            let diff=0;
            for(let j=0;j<p.length;j++){
                if((p[j]&0xffffff)!==((q[j*4]<<16)|(q[j*4+1]<<8)|q[j*4+2])) diff++;
            }
            if(diff) throw Error(i+" pixels "+diff);
            samples.push([sw,gl,uploaded]);
        }
        return [gpu.d.renderer,samples];
    }"""))
    reference = page.evaluate("window.reference")
    page.set_viewport_size({"width": 400, "height": 160})
    box = '<div class="box"><div class="half"></div><div class="glass"></div></div>'
    page.set_content("""<style>
        body{margin:0;display:flex;gap:8px}
        .box{position:relative;width:96px;height:96px;background:white}
        .half{width:48px;height:96px;background:black}
        .glass{position:absolute;inset:0}
        .box:first-child{filter:blur(4px)}
        .box:nth-child(2) .glass{backdrop-filter:blur(4px)}
        </style>""" + box * 3)
    chrome = Image.open(io.BytesIO(page.screenshot())).convert("RGB")
    for left in (0, 104, 208):
        diff = 0
        for y in range(96):
            for x in range(left, left + 96):
                c = reference[y * 400 + x]
                diff += chrome.getpixel((x, y)) != ((c >> 16) & 255, (c >> 8) & 255, c & 255)
        print("Chrome RGB", left, diff)
        if diff:
            raise AssertionError((left, diff))
    browser.close()
    server.shutdown()
