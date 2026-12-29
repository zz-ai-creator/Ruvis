"""Compare effect frames in Chrome. Build a matched module unless a path is provided."""
import functools
import io
from PIL import Image, ImageChops
import http.server
import os
import sys
import threading
from pathlib import Path

from playwright.sync_api import sync_playwright

target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
site = target / "effect-matrix"
site.mkdir(exist_ok=True, parents=True)
from browser_build import build, install_module
if "--wasm" in sys.argv:
    install_module(site, Path(sys.argv[sys.argv.index("--wasm") + 1]))
else:
    build(site, "effect_matrix")
(site / "index.html").write_text("<canvas width=192 height=128></canvas>")
handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(site))
with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server, sync_playwright() as pw:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    browser = pw.chromium.launch(executable_path=sys.argv[1])
    page = browser.new_page()
    page.goto(f"http://127.0.0.1:{server.server_port}/")
    print(browser.version)
    print(page.evaluate("""async () => {
        const {loadExample,checkFrame}=await import("./runtime.js");
        const canvas=new OffscreenCanvas(192,128);
        const api=await loadExample(canvas);
        const ctx=canvas.getContext("2d");
        const ptr=api.blur_reference();
        window.reference=Array.from(new Uint32Array(api.memory.buffer,ptr,400*160));
        const samples={};
        for(const [scene, count] of [["effect_frame",12],["native_frame",52]]) {
            samples[scene]=[];
            for(let i=0;i<count;i++){
                const t=performance.now();
                const ptr=api[scene](i);
                samples[scene].push(performance.now()-t);
                const diff=checkFrame(ctx,api,ptr);
                if(diff) throw Error(scene+" frame "+i+" pixels "+diff);
            }
        }
        window.maskCases=[];
        for(let i=0;i<6;i++){
            const ptr=api.mask_reference(i);
            if(checkFrame(ctx,api,ptr)) throw Error("mask readback "+i);
            const words=new Uint32Array(api.memory.buffer,ptr,192*128);
            if(i<4)window.maskCases.push(Array.from(words));
            else {
                const row=Array.from({length:42},(_,x)=>(words[192*6+x+10]>>16)&255);
                if(!row.includes(255) || !row.some(v=>v<128)) throw Error("outline "+i);
            }
        }
        return {renderer:"Skia CPU",samples};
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
    page.set_viewport_size({"width":192,"height":128})
    for i, op in enumerate(("add","subtract","intersect","exclude")):
        page.set_content("""<style>
        body{margin:0;display:flex;flex-wrap:wrap}
        div{width:96px;height:96px}
        #m{background:red;mask-image:linear-gradient(black 50%,transparent 50%),
          linear-gradient(to right,black 50%,transparent 50%);mask-composite:"""+op+"""}
        #b{background:linear-gradient(to right,white 50%,blue 50%)}
        #s{width:192px;height:32px;background:red;box-shadow:inset 4px 0 0 2px black;
           filter:invert(1) url(#removeGreen)}
        </style><div id=m></div><div id=b></div><div id=s></div>
        <svg width="0" height="0" style="position:absolute"><filter id="removeGreen"
        color-interpolation-filters="sRGB"><feComponentTransfer><feFuncG type="linear"
        slope="0"/></feComponentTransfer></filter></svg>""")
        image=Image.open(io.BytesIO(page.screenshot())).convert("RGB")
        values=page.evaluate("i=>window.maskCases[i]",i)
        reference = Image.new("RGB", (192, 128))
        if len(values) != reference.width * reference.height:
            raise AssertionError("incorrect software frame length")
        reference.putdata([((v >> 16) & 255, (v >> 8) & 255, v & 255) for v in values])
        delta = ImageChops.difference(image, reference)
        differences = sum(rgb != (0, 0, 0) for rgb in delta.getdata())
        print("Chrome mask, hard stops, shadow and filters", op, differences, file=sys.stderr)
        image.save(site / f"{op}-chrome.png")
        reference.save(site / f"{op}-software.png")
        delta.save(site / f"{op}-diff.png")
        if differences:
            raise AssertionError((op, differences, delta.getbbox(), delta.getextrema()))
    browser.close()
    server.shutdown()
