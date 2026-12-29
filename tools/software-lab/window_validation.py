"""Check actual Windows presentation, independent of the frame readback probes."""
from pathlib import Path
import ctypes as c, ctypes.wintypes as w
import hashlib, json, os, subprocess, time
from compare import u, g, window
from PIL import ImageGrab
import numpy as np

def wait_for(fn,timeout=6):
    start=time.monotonic()
    while time.monotonic()-start<timeout:
        value=fn()
        if value:return value
        time.sleep(.025)
    raise RuntimeError("Window state timed out")

def check(name,owned):
    env=dict(os.environ)
    if owned:env["LAB_OWNED"]="1"
    else:env.pop("LAB_OWNED",None)
    small=name.endswith("list")
    dims=(1050,800) if small else (1400,1000)
    p=subprocess.Popen([str(Path(name+'.exe').resolve())],env=env,stderr=subprocess.DEVNULL)
    h=None
    try:
        h=wait_for(lambda:window(p.pid))
        def size():
            area=w.RECT()
            assert u.GetClientRect(h,c.byref(area))
            return area.right,area.bottom
        def marker():
            dc=u.GetDC(h)
            try:return g.GetPixel(dc,dims[0]-55,40)
            finally:u.ReleaseDC(h,dc)
        assert u.SetWindowPos(h,c.c_void_p(-1),32,32,0,0,1)
        wait_for(lambda:size()==dims and marker()==0xcc6511)
        time.sleep(.35)
        rect=w.RECT()
        assert u.GetWindowRect(h,c.byref(rect))
        sw,sh=rect.right-rect.left,rect.bottom-rect.top
        def grab():
            time.sleep(.35)
            im=ImageGrab.grab(window=h).convert("RGB")
            assert im.size==dims
            return np.array(im,dtype=np.int16)
        def change(a,b):
            assert u.SetWindowPos(h,None,0,0,sw-a,sh-b,6)
            time.sleep(.2)
        before=grab()
        u.ShowWindow(h,6)
        wait_for(lambda:u.IsIconic(h))
        time.sleep(.4)
        u.ShowWindow(h,9)
        wait_for(lambda:not u.IsIconic(h) and marker()==0xcc6511)
        restored=grab()
        change(85,45)
        reduced=size()
        change(0,0)
        wait_for(lambda:size()==dims and marker()==0xcc6511)
        resized=grab()
        return before,restored,resized,reduced
    finally:
        if h:u.PostMessageW(h,16,0,0)
        try:p.wait(timeout=4)
        except subprocess.TimeoutExpired:p.kill();p.wait()

def diff(x,y):
    d=np.abs(x-y)
    return [int(np.any(d>0,axis=2).sum()),int(d.max())]

if __name__=='__main__':
    results=[]
    for name in ['list','rulist','pure','fluent']:
        direct,restored,resized,down=check(name,False)
        control,_,_,_=check(name,True)
        r=dict(app=name,owned=diff(direct,control),restore=diff(direct,restored),
               resized=diff(direct,resized),reduced=down,hash=hashlib.sha256(direct.tobytes()).hexdigest())
        print(r,flush=True)
        results.append(r)
        Path("window-check.json").write_text(json.dumps(results,indent=2))
    assert all(x[k][0]==0 for k in ("owned","restore","resized") for x in results)
