"""Compare warmed software and WebGL2 editor frames. Run after building editor_matrix."""
import functools
import http.server
import json
import os
from pathlib import Path
import shutil
import sys
import threading
from playwright.sync_api import sync_playwright

target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
site = target / "editor-matrix"
site.mkdir(exist_ok=True)
for path in ("tools/settings/webgl.js", "crates/ruvis-gles/src/quad.vert",
             "crates/ruvis-gles/src/quad.frag",
             Path(sys.argv[2]) if len(sys.argv)>2 else target / "wasm32-unknown-unknown/release/examples/editor_matrix.wasm"):
    shutil.copy(path,site)
(site/"index.html").write_text("<!doctype html><title>Editor matrix</title>")
handler = functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(site))
with http.server.ThreadingHTTPServer(("127.0.0.1",0),handler) as server,sync_playwright() as pw:
    threading.Thread(target=server.serve_forever,daemon=True).start()
    browser=pw.chromium.launch(executable_path=sys.argv[1])
    page=browser.new_page()
    page.goto(f"http://127.0.0.1:{server.server_port}/")
    result=page.evaluate("""async ([rows,win]) => {
        const {connect}=await import('./webgl.js');
        const bytes=await(await fetch('editor_matrix.wasm')).arrayBuffer();
        async function setup(){
            let api;
            const canvas=new OffscreenCanvas(640,320);
            const d=await connect(canvas,()=>api.memory,{});
            api=(await WebAssembly.instantiate(bytes,{env:d.env})).instance.exports;
            if(rows!==12||win)api.editor_setup(rows,win);
            return {api,d,gl:canvas.getContext('webgl2')};
        }
        const sw=await setup(),gpu=await setup(),gl=gpu.gl;
        const ext=gl.getExtension('WEBGL_debug_renderer_info');
        const renderer=ext?gl.getParameter(ext.UNMASKED_RENDERER_WEBGL):gl.getParameter(gl.RENDERER);
        const cpu=[],web=[],diff=[];
        let uploads=0;
        for(let i=0;i<114;i++){
            let t=performance.now();
            const ptr=sw.api.editor_frame(i===113?135:i,false);
            let elapsed=performance.now()-t;
            t=performance.now();
            const bytes=gpu.api.editor_frame(i===113?135:i,true);
            gpu.d.present();
            let time=performance.now()-t;
            if(i>=10&&i<110){cpu.push(elapsed);web.push(time);uploads+=bytes;}
            if(i>=110){
                const p=new Uint32Array(sw.api.memory.buffer,ptr,640*320);
                const q=await gpu.d.readback();
                let count=0;
                for(let j=0;j<p.length;j++)if((p[j]&0xffffff)!==((q[j*4]<<16)|(q[j*4+1]<<8)|q[j*4+2]))count++;
                diff.push(count);
            }
        }
        function summary(a){a.sort((x,y)=>x-y);return [a[49],a[89]];}
        return {renderer,cpu_ms:summary(cpu),web_ms:summary(web),uploads,diff};
    }""", [int(os.getenv("RUVIS_MATRIX_ROWS","12")),os.getenv("RUVIS_MATRIX_WINDOW")=="1"])
    print(browser.version,json.dumps(result))
    assert result["diff"]==[0,0,0,0]
    browser.close()
    server.shutdown()
