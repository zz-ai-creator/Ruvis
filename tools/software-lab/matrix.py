"""Run from the directory with list/rulist/pure/fluent/slintlist/slint in Windows at 125%."""
import os, json, sys, time, hashlib, subprocess
from pathlib import Path
from compare import sample
from PIL import Image
import numpy as np
import psutil
CASES="list:edit rulist:edit slintlist:edit list:batch rulist:batch slintlist:batch list:scroll rulist:scroll slintlist:scroll pure:batch slint:batch fluent:batch".split()
def run(tag):
    assert tag in ('fwd','rev')
    assert not any(k in os.environ for k in ('LAB_UNCACHED','LAB_COUNT'))
    for case in (CASES if tag=='fwd' else CASES[::-1]):
        name,mode=case.split(':')
        busy=[p.pid for p in psutil.process_iter(['name']) if (p.info['name'] or '').lower() in ('cargo.exe','rustc.exe','link.exe')]
        if busy: raise RuntimeError(f"build in progress {busy}")
        sample(name,mode,tag,120)
def verify():
    out=[]
    for name,mode in [('list','edit'),('list','batch'),('list','scroll'),('rulist','edit'),('rulist','batch'),('rulist','scroll'),('pure','batch'),('fluent','batch')]:
        def capture(flag):
            env=os.environ.copy()
            is_fluent=name in ('fluent','rulist')
            if flag:env['LAB_UNCACHED']='1'
            else:env.pop('LAB_UNCACHED',None)
            if is_fluent: env['LAB_COUNT']='8'
            raw=Path('last.raw' if is_fluent else 'last.bgrx')
            prior=raw.stat().st_mtime_ns if raw.exists() else None
            log=subprocess.run([str(Path(name+'.exe').resolve()),mode,'8'],capture_output=True,timeout=50,env=env,check=True).stderr
            Path(f'check-{name}-{mode}-{flag}.log').write_bytes(log)
            assert raw.stat().st_mtime_ns!=prior
            assert b"R 8 false " in log and b" true " not in log and b"F 8 " in log
            data=raw.read_bytes()
            assert len(data)==(1050*800 if name in ('list','rulist') else 1400*1000)*4
            return data
        a,b=capture(0),capture(1)
        diff=np.abs(np.frombuffer(a,dtype=np.uint8).reshape(-1,4).astype(np.int16)-np.frombuffer(b,dtype=np.uint8).reshape(-1,4))
        result=dict(exe=name,mode=mode,changed=int(np.any(diff,axis=1).sum()),peak=int(diff.max()),sha=hashlib.sha256(a).hexdigest())
        print(result,flush=True)
        out.append(result)
        Path("full-paint.json").write_text(json.dumps(out,indent=2))
    assert all(not row['changed'] for row in out)
if __name__=="__main__":
    for arg in sys.argv[1:]:
        if arg=='verify': verify()
        else: run(arg)
