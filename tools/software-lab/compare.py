"""Run serialized Windows end-to-end tests from the directory holding the executables."""
from pathlib import Path
import ctypes as c, ctypes.wintypes as w
import hashlib,json,time,sys,statistics as st,math,os,subprocess
from time import perf_counter as now
import psutil
from PIL import ImageGrab
u=c.windll.user32
u.SetProcessDpiAwarenessContext(c.c_void_p(-4))
g=c.windll.gdi32
u.GetDC.restype=w.HDC
g.GetPixel.argtypes=[w.HDC,c.c_int,c.c_int]
u.ReleaseDC.argtypes=[w.HWND,w.HDC]
def window(pid):
 found=[]
 @c.WINFUNCTYPE(w.BOOL,w.HWND,w.LPARAM)
 def cb(h,_):
  p=w.DWORD();u.GetWindowThreadProcessId(h,c.byref(p))
  if p.value==pid and u.IsWindowVisible(h) and u.GetWindowTextLengthW(h)>3:found.append(h)
  return True
 u.EnumWindows(cb,0)
 return found[0] if found else None
def sample(name,mode,tag,n):
 exe=Path(name+'.exe').resolve()
 label=f'{tag}-{name}-{mode}'
 small=name in ('list','slintlist','rulist')
 size=(1050,800) if small else (1400,1000)
 xclick={'edit':100,'batch':220,'scroll':365}[mode]
 prev=w.POINT();u.GetCursorPos(c.byref(prev))
 h=dc=None
 with open(label+'.log','w') as log:
  t=now()
  p=subprocess.Popen([str(exe)],stderr=log)
  q=psutil.Process(p.pid)
  try:
   time.sleep(.085)
   raised=t-.18
   while now()-t<6:
    h=window(p.pid)
    if h:
     if now()-raised>.18:
      u.ShowWindow(h,9)
      if not u.SetWindowPos(h,c.c_void_p(-1),200,35,0,0,1):raise c.WinError()
      raised=now()
      u.SetForegroundWindow(h)
      if raised-t>.8:u.RedrawWindow(h,None,None,0x101)
     dc=u.GetDC(h)
     def color():return g.GetPixel(dc,995 if small else 1345,40)
     if color()==0xcc6511:break
     u.ReleaseDC(h,dc);dc=None
    if p.poll()!=None:raise RuntimeError("exited")
    time.sleep(.01)
   else: raise RuntimeError("no marker")
   ready=(now()-t)*1000
   rc=w.RECT();u.GetClientRect(h,c.byref(rc))
   assert (rc.right,rc.bottom)==size,(rc.right,rc.bottom)
   # Prevent desktop window cascading from clipping the last rows.
   sw,sh=u.GetSystemMetrics(0),u.GetSystemMetrics(1)
   frame=w.RECT();origin=w.POINT(0,0)
   assert u.GetWindowRect(h,c.byref(frame)) and u.ClientToScreen(h,c.byref(origin))
   left=(sw-rc.right)//2
   top=(sh-rc.bottom)//2
   assert min(top,left)>=0
   if not u.SetWindowPos(h,c.c_void_p(-1),left+frame.left-origin.x,top+frame.top-origin.y,0,0,1):raise c.WinError()
   def bounds():
    o=w.POINT(0,0)
    assert u.ClientToScreen(h,c.byref(o))
    assert 0<=o.x<=sw-rc.right and 0<=o.y<=sh-rc.bottom,(o.x,o.y,sw,sh)
    return [o.x,o.y,rc.right,rc.bottom]
   start_rect=bounds()
   pt=w.POINT(xclick,115);u.ClientToScreen(h,c.byref(pt))
   u.SetForegroundWindow(h)
   u.SetCursorPos(pt.x-60,pt.y);time.sleep(.22);u.SetCursorPos(pt.x,pt.y);time.sleep(.65)
   def click(i):
    current=w.POINT();u.GetCursorPos(c.byref(current))
    if abs(current.x-pt.x)>25 or abs(current.y-pt.y)>12 or u.WindowFromPoint(current)!=h:raise RuntimeError(('pointer moved or demo obscured',current.x,current.y,pt.x,pt.y,u.WindowFromPoint(current),h))
    t=now();u.mouse_event(2,0,0,0,0);time.sleep(.004);u.mouse_event(4,0,0,0,0)
    while color()!=(0x78b814 if i%2==0 else 0xcc6511):
     if now()-t>5:raise RuntimeError('click timeout '+str(i))
     time.sleep(.001)
    return (now()-t)*1000
   for i in range(10):click(i)
   times=[];mem=[];start=now();cpu=sum(q.cpu_times()[:2])
   for i in range(n):
    times.append(click(i))
    m=q.memory_info();mem.append((m.rss/2**20,m.private/2**20))
    if now()-start>160:raise RuntimeError('time limit')
   dt=now()-start
   cpu=(sum(q.cpu_times()[:2])-cpu)
   report=dict(exe=name,mode=mode,ready=ready,times=times,cpu_pct=cpu/dt*100/os.cpu_count(),cpu_ms=cpu*1000/n,hz=n/dt,ws=st.mean(x[0] for x in mem),private=st.mean(x[1] for x in mem),size=exe.stat().st_size,sha=hashlib.sha256(exe.read_bytes()).hexdigest())
   print(label,*[round(x,3) for x in (ready,st.mean(times),sorted(times)[math.ceil(n*.99)-1],report["hz"],report["cpu_pct"],report["ws"],report["private"])],flush=True)
   time.sleep(.35)
   report["rect"]=bounds()
   assert report["rect"]==start_rect
   image=ImageGrab.grab(window=h)
   assert image.size==size
   image.save(label+'.png')
   # After confirmed client updates and outside the timed region.
   from memory import snapshot
   report["confirmed_memory"]=snapshot(p,True)
   Path(label+'.json').write_text(json.dumps(report))
  finally:
   if dc:u.ReleaseDC(h,dc)
   if h:u.PostMessageW(h,16,0,0)
   u.SetCursorPos(prev.x,prev.y)
   try:p.wait(10)
   except subprocess.TimeoutExpired:p.kill();p.wait()
if __name__=='__main__':
 for case in sys.argv[3:]:
  name,mode=case.split(':')
  sample(name,mode,sys.argv[1],int(sys.argv[2]))
