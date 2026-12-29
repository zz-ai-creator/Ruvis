from pathlib import Path
import sys, time, subprocess
sys.path.insert(0,"../../tools/software-lab")
from compare import window,u,ImageGrab
with open("editor.log","w") as log:
 p = subprocess.Popen([str(Path('editor.exe').resolve())],stderr=log)
 h=None
 try:
    for _ in range(120):
        h=window(p.pid)
        if h or p.poll()!=None:break
        time.sleep(.1)
    assert h,p.poll()
    time.sleep(1)
    import numpy as np, json
    def snap(name,x=0,y=0):
        if x:
            pos=x+(y<<16)
            u.PostMessageW(h,512,0,pos)
            time.sleep(.03)
            u.PostMessageW(h,513,1,pos)
            time.sleep(.06)
            u.PostMessageW(h,514,0,pos)
        time.sleep(.5)
        img=ImageGrab.grab(window=h).convert("RGB")
        img.save(name+".png")
        return np.array(img)[80:840,240:1073]
    a=snap("editor")
    m=snap("move",1295,377)
    bigger=snap("larger",1292,590)
    saved=snap("saved",1285,41)
    off=snap("hidden",1230,225)
    reloaded=snap("reload",1148,35)
    overlay=snap("no-label",1292,866)
    on=snap("label",1292,866)
    hidden=snap("unmounted",1013,40)
    remount=snap("remount",1013,40)
    def diff(x,y):return int(np.any(x!=y,axis=2).sum())
    result=dict(move=diff(a,m),scale=diff(m,bigger),hide=diff(off,saved),reload=diff(reloaded,saved),label=diff(overlay,reloaded),restore=diff(on,reloaded),unmount=diff(hidden,on),remount=diff(remount,on))
    print(result)
    Path("editor-results.json").write_text(json.dumps(result))
    assert all(result[key]>0 for key in ('move','scale','hide','label','unmount'))
    assert all(result[key]==0 for key in ('restore','reload','remount'))
 finally:
    if h:u.PostMessageW(h,16,0,0)
    try:print('exit',p.wait(6))
    except subprocess.TimeoutExpired:p.kill();p.wait();raise
assert p.returncode==0
log=Path('editor.log').read_text(errors='replace')
assert 'fallback false' in log and 'fallback true' not in log
