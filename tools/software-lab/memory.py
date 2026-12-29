from pathlib import Path
import hashlib
import os, sys, subprocess as sp, time, ctypes as C, json, statistics
from ctypes import wintypes as W
import psutil

from compare import window, u
ps=C.WinDLL("psapi",use_last_error=True)
ps.GetProcessMemoryInfo.argtypes=[W.HANDLE,C.c_void_p,W.DWORD]
ps.QueryWorkingSet.argtypes=[W.HANDLE,C.c_void_p,W.DWORD]
def snapshot(p,detail=False):
    buf=(C.c_ulonglong*12)()
    buf[0]=C.sizeof(buf)
    if not ps.GetProcessMemoryInfo(p._handle,C.byref(buf),C.sizeof(buf)):raise C.WinError()
    result={k:round(buf[i]/2**20,4) for k,i in [('ws',2),('private',9),('private_ws',10),('peak_ws',1),('peak_private',8),('shared_commit',11)]}
    if detail:
        pages=(C.c_ulonglong*80000)()
        if not ps.QueryWorkingSet(p._handle,C.byref(pages),C.sizeof(pages)): raise C.WinError()
        result['nonshareable']=sum(not (x&0x100) for x in pages[1:pages[0]+1])/256
        result['uss']=psutil.Process(p.pid).memory_full_info().uss/2**20
        result['threads']=psutil.Process(p.pid).num_threads()
    return result
def measure(name,tag='base',uncached=False):
    exe=Path(name+'.exe').resolve()
    env=dict(os.environ)
    if uncached:env['LAB_UNCACHED']='1'
    else:env.pop('LAB_UNCACHED',None)
    label=tag+'-'+name+('-off' if uncached else '')
    h=None
    log=Path(label+'.log')
    with log.open('wb') as out:
        p=sp.Popen([str(exe)],env=env,stderr=out,cwd=exe.parent)
        result=dict(name=name,cache=not uncached,tag=tag)
        try:
            start=time.monotonic()
            while not h and time.monotonic()-start<6 and p.poll() is None:
                time.sleep(.03)
                h=window(p.pid)
            assert h is not None
            area=W.RECT()
            assert u.GetClientRect(h,C.byref(area))
            result['size']=[area.right,area.bottom]
            time.sleep(.28)
            result['open']=snapshot(p)
            time.sleep(.8)
            result['idle']=snapshot(p,True)
            xy=220|(115<<16)
            for k in range(8):
                for msg,b,d in [(512,0,.015),(513,1,.018),(514,0,.095)]:
                    assert u.PostMessageW(h,msg,b,xy)
                    time.sleep(d)
            result['after']=snapshot(p,True)
            time.sleep(1.05)
            result['rest']=snapshot(p,True)
            if 'LAB_MINIMIZE' in env:
                u.ShowWindow(h,6)
                time.sleep(.5)
                result['minimized']=snapshot(p,True)
                u.ShowWindow(h,9)
                time.sleep(.5)
                assert not u.IsIconic(h)
                result['restored']=snapshot(p,True)
        finally:
            if h:u.PostMessageW(h,16,0,0)
            try:p.wait(5)
            except sp.TimeoutExpired:p.kill();p.wait()
    text=log.read_text(errors="replace")
    result['updates']=max([int(i.split()[1]) for i in text.splitlines() if i.startswith('update ')]+[0]) if name not in ('fluent','rulist') else None
    result['cache_bytes']=next((int(l.split()[-1]) for l in text.splitlines() if l.startswith('R 0 ')),None)
    result['sha']=hashlib.sha256(exe.read_bytes()).hexdigest()
    Path(label+'.json').write_text(json.dumps(result,indent=2))
    print(label,result['size'],result['updates'],result['idle'],result['rest']['private_ws'],flush=True)
if __name__=='__main__':
    for name in sys.argv[2:]:
        measure(name.split('.')[0],sys.argv[1],'.off' in name)
