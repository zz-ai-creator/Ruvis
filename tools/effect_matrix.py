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
    print(page.evaluate("""async native => {
        const {connect}=await import("./webgl.js");
        const bytes=await (await fetch("effect_matrix.wasm")).arrayBuffer();
        async function create(){
            let api;
            const canvas=new OffscreenCanvas(192,128);
            let d=await connect(canvas,()=>api.memory,{alpha:native===2});
            const env=Object.fromEntries(Object.keys(d.env).map(k=>[k,(...args)=>d.env[k](...args)]));
            api=(await WebAssembly.instantiate(bytes,{env})).instance.exports;
            const ctx=canvas.getContext("webgl2");
            async function restore(){
                const ext=ctx.getExtension("WEBGL_lose_context");
                if(!ext) throw Error("Missing loss probe");
                await new Promise((resolve,reject)=>{
                    const timeout=setTimeout(()=>reject(Error("restore timed out")),10000);
                    canvas.addEventListener("webglcontextlost",e=>{
                        e.preventDefault();
                        setTimeout(()=>ext.restoreContext(),50);
                    },{once:true});
                    canvas.addEventListener("webglcontextrestored",()=>{
                        clearTimeout(timeout);
                        resolve();
                    },{once:true});
                    ext.loseContext();
                });
                d=await connect(canvas,()=>api.memory,{alpha:native===2});
                api.rebuild();
            }
            return {get d(){return d},api,ctx,restore};
        }
        const cpu=await create(), gpu=await create(), samples=[];
        if(native)await gpu.d.prewarm();
        const ptr=cpu.api.blur_reference();
        window.reference=Array.from(new Uint32Array(cpu.api.memory.buffer,ptr,400*160));
        const draw=(api,i,gl)=>native?api.native_frame(i,gl,native===2):api.effect_frame(i,gl);
        let fresh;
        for(let i=0;i<(native?52:12);i++){
            let t=performance.now();
            const ptr=draw(cpu.api,i,false);
            const sw=performance.now()-t;
            const p=new Uint32Array(cpu.api.memory.buffer,ptr,192*128);
            t=performance.now();
            const uploaded=draw(gpu.api,i,true);
            gpu.d.present();
            const gl=performance.now()-t;
            if(native && uploaded) throw Error("unexpected upload");
            if(i>=12){
                gpu.ctx.finish();
                samples.push([sw,gl,uploaded,performance.now()-t]);continue
            }
            if(native===2){
                const ctx=gpu.ctx, pixels=new Uint8Array(192*128*4);
                if(!ctx.getContextAttributes().alpha) throw Error("canvas lacks alpha");
                ctx.bindFramebuffer(ctx.READ_FRAMEBUFFER,null);
                ctx.readPixels(0,0,192,128,ctx.RGBA,ctx.UNSIGNED_BYTE,pixels);
                ctx.bindFramebuffer(ctx.READ_FRAMEBUFFER,ctx.getParameter(ctx.DRAW_FRAMEBUFFER_BINDING));
                if(pixels[3]!==255 || pixels[pixels.length-1]!==0) throw Error("canvas opacity");
            }
            const q=await gpu.d.readback();
            if(i===0)fresh=q;
            if(native===2){
                if(q[3]!==255 || q[q.length-1]!==0) throw Error("opaque/transparent boundaries");
                let soft=false;
                for(let j=0;j<q.length;j+=4){
                    const a=q[j+3];
                    if(Math.max(q[j],q[j+1],q[j+2])>a) throw Error("invalid premultiplication");
                    soft ||= a>0 && a<255;
                }
                if(!soft) throw Error("missing filtered alpha");
                continue;
            }
            let diff=0;
            for(let j=0;j<p.length;j++){
                if((p[j]&0xffffff)!==((q[j*4]<<16)|(q[j*4+1]<<8)|q[j*4+2])) diff++;
            }
            if(diff) throw Error(i+" pixels "+diff);
            samples.push([sw,gl,uploaded]);
        }
        if(native){
            gpu.d.trim();
            if(gpu.d.env.scratch_bytes()!==0)throw Error("scratch not released");
            await gpu.restore();
            draw(gpu.api,0,true);
            gpu.d.present();
            const restored=await gpu.d.readback();
            if(fresh.length!==restored.length || restored.some((v,i)=>v!==fresh[i]))
                throw Error("restored RGBA mismatch");
        }
        return [gpu.d.renderer,samples];
    }""", 2 if "--transparent" in sys.argv else int("--native" in sys.argv)))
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
