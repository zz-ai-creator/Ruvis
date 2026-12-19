"""Run the paint_stress example in Chromium with an isolated site and profile."""
import argparse
import json
import os
import shutil
import subprocess
import tempfile
import threading
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from playwright.sync_api import sync_playwright

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("browser")
parser.add_argument("--cases", nargs="+", type=int, choices=range(6), default=list(range(6)))
parser.add_argument("--restore", action="store_true")
parser.add_argument("--mode", choices=("ui","webgl2","both"),default="both")
parser.add_argument("--frames", type=int, default=32)
parser.add_argument("--width", type=int, choices=(1920,3840), default=1920)
parser.add_argument("--wasm", type=Path, nargs=2, metavar=("UI","WEBGL2"))
args = parser.parse_args()
if args.frames < 2:
    parser.error("at least two frames required")
target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
target.mkdir(exist_ok=True,parents=True)
site = Path(tempfile.mkdtemp(prefix="stress-",dir=target))
print(site,flush=True)
for i, feature in enumerate(("ui","webgl2")):
    if args.wasm:
        wasm = args.wasm[i]
    else:
        subprocess.run(["cargo","build","--locked","--release","-p","ruvis",
                        "--target","wasm32-unknown-unknown","--features",feature,
                        "--example","paint_stress"],check=True)
        wasm=target/"wasm32-unknown-unknown/release/examples/paint_stress.wasm"
    shutil.copyfile(wasm,site/(feature+".wasm"))
for f in ("tools/settings/webgl.js","crates/ruvis-gles/src/quad.frag","crates/ruvis-gles/src/quad.vert"):
    shutil.copy(f,site)
(site/"index.html").write_text('<canvas></canvas><script type="module">window.connect=(await import("./webgl.js")).connect</script>',encoding="utf8")

class Handler(SimpleHTTPRequestHandler):
    def __init__(self,*a,**kw):
        super().__init__(*a,directory=str(site),**kw)

    def log_message(self,*a):
        pass

server=ThreadingHTTPServer(("127.0.0.1",0),Handler)
threading.Thread(target=server.serve_forever,daemon=True).start()
run="""async ([mode,w,count,which,restore])=>{
    const canvas=document.querySelector("canvas");
    canvas.width=w;canvas.height=w*9/16;
    let api;
    let gpu=mode==="webgl2"?await window.connect(canvas,()=>api.memory):null;
    const module=await (await fetch(mode+".wasm")).arrayBuffer();
    const env=gpu && restore ? Object.fromEntries(Object.keys(gpu.env).map(
        key=>[key,(...args)=>gpu.env[key](...args)])) : gpu?.env??{};
    api=(await WebAssembly.instantiate(module,{env})).instance.exports;
    api.start(which,w);
    const times=[];
    let bytes=0,ptr;
    for(let i=0;i<count+4;i++){
        const t=performance.now();
        ptr=api.frame(i);
        if(i>=4){times.push(performance.now()-t);if(gpu)bytes+=ptr;}
        if(i%8===7)await new Promise(r=>setTimeout(r,0));
    }
    gpu?.check();
    times.sort((a,b)=>a-b);
    let rgba;
    if(gpu){gpu.present();rgba=await gpu.readback();gpu.check();}
    else{rgba=new Uint8Array(api.memory.buffer,ptr,4*w*canvas.height);}
    const hash=Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",rgba)),x=>x.toString(16).padStart(2,"0")).join("");
    let restored=false;
    if(gpu && restore){
        const ext=canvas.getContext("webgl2").getExtension("WEBGL_lose_context");
        if(!ext)throw Error("Context loss simulation unavailable");
        const event=name=>new Promise((resolve,reject)=>{
            const timeout=setTimeout(()=>reject(Error("Timeout: "+name)),15000);
            canvas.addEventListener(name,e=>{e.preventDefault();clearTimeout(timeout);resolve();},{once:true});
        });
        const lost=event("webglcontextlost");
        ext.loseContext();
        await lost;
        await new Promise(r=>setTimeout(r,0));
        const ready=event("webglcontextrestored");
        ext.restoreContext();
        await ready;
        gpu=await window.connect(canvas,()=>api.memory);
        api.restored();
        gpu.present();
        const replay=await gpu.readback();
        gpu.check();
        if(replay.length!==rgba.length||replay.some((v,i)=>v!==rgba[i]))throw Error("Restored pixels differ");
        restored=true;
    }
    return {mode,which,w,count,bytes,restored,p50:times[Math.floor((count-1)/2)],p95:times[Math.ceil(.95*count)-1],renderer:gpu?.renderer??"Software",memory:api.memory.buffer.byteLength,hash};
}"""
results=[]
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=args.browser,headless=True,args=["--enable-gpu","--use-angle=d3d11"] if os.name=="nt" else ["--enable-gpu"])
    for mode in (("ui","webgl2") if args.mode=="both" else (args.mode,)):
        for case in args.cases:
            page=browser.new_page()
            page.goto(f"http://127.0.0.1:{server.server_port}/")
            page.wait_for_function("!!window.connect")
            try:
                result=page.evaluate(run,[mode,args.width,args.frames,case,args.restore])
            except Exception as error:
                result=dict(mode=mode,which=case,error=str(error))
            results.append(result)
            print(result,flush=True)
            (site/"results.json").write_text(json.dumps(results,indent=2),encoding="utf8")
            page.close()
    browser.close()
server.shutdown()
if any("error" in row for row in results):
    raise SystemExit(1)
