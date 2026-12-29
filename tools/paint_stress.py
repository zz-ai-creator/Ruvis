"""Run the paint_stress example in Chromium with an isolated site and profile."""
import argparse
import json
import os
import tempfile
import threading
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from playwright.sync_api import sync_playwright

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("browser")
parser.add_argument("--cases", nargs="+", type=int, choices=range(6), default=list(range(6)))
parser.add_argument("--frames", type=int, default=32)
parser.add_argument("--width", type=int, choices=(1920,3840), default=1920)
parser.add_argument("--wasm", type=Path)
args = parser.parse_args()
if args.frames < 2:
    parser.error("at least two frames required")
target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
target.mkdir(exist_ok=True,parents=True)
site = Path(tempfile.mkdtemp(prefix="stress-",dir=target))
print(site,flush=True)
from browser_build import build, install_module
if args.wasm:
    install_module(site, args.wasm)
else:
    build(site, "paint_stress")
(site/"index.html").write_text('<canvas></canvas>',encoding="utf8")
class Handler(SimpleHTTPRequestHandler):
    def __init__(self,*a,**kw):
        super().__init__(*a,directory=str(site),**kw)

    def log_message(self,*a):
        pass

server=ThreadingHTTPServer(("127.0.0.1",0),Handler)
threading.Thread(target=server.serve_forever,daemon=True).start()
run="""async ([w,count,which])=>{
    const canvas=document.querySelector("canvas");
    canvas.width=w;canvas.height=w*9/16;
    const {loadExample}=await import("./runtime.js");
    const api=await loadExample(canvas);
    api.start(which,w);
    const times=[];
    let ptr;
    for(let i=0;i<count+4;i++){
        const t=performance.now();
        ptr=api.frame(i);
        if(!ptr)throw Error('Empty frame');
        if(i>=4)times.push(performance.now()-t);
        if(i%8===7)await new Promise(r=>setTimeout(r,0));
    }
    times.sort((a,b)=>a-b);
    const rgba=new Uint8Array(api.memory.buffer,ptr,4*w*canvas.height);
    const hash=Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",rgba)),x=>x.toString(16).padStart(2,"0")).join("");
    return {mode:"ui",which,w,count,p50:times[Math.floor((count-1)/2)],p95:times[Math.ceil(.95*count)-1],renderer:"Skia CPU",memory:api.memory.buffer.byteLength,hash};
}"""
results=[]
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=args.browser,headless=True,args=["--disable-gpu"])
    for case in args.cases:
        page=browser.new_page()
        page.goto(f"http://127.0.0.1:{server.server_port}/")
        try:
            result=page.evaluate(run,[args.width,args.frames,case])
        except Exception as error:
            result=dict(mode="ui",which=case,error=str(error))
        results.append(result)
        print(result,flush=True)
        (site/"results.json").write_text(json.dumps(results,indent=2),encoding="utf8")
        page.close()
    browser.close()
server.shutdown()
if any("error" in row for row in results):
    raise SystemExit(1)
