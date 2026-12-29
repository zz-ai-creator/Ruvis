# Serial Windows software presentation benchmark. Run from the binary directory.
import json,sys,time,subprocess,statistics as st,math,os,hashlib
from pathlib import Path
import psutil
from PIL import Image
import numpy as np

modes=['edit','batch','scroll','cards']
variants=['baseline','hybrid','full']
def busy():
 return any(p.info['name'] in ['cargo.exe','rustc.exe','link.exe','lld-link.exe'] for p in psutil.process_iter(['name']))
def run(name,mode,n,tag):
 exe=Path(name+'.exe').resolve()
 out=Path(f'{tag}-{mode}-{name}')
 raw=Path('last.bgrx')
 assert not raw.exists()
 started=time.perf_counter()
 samples=[];first_update=None
 interference=0
 with out.with_suffix('.log').open('wb') as log:
  p=subprocess.Popen([str(exe),mode,str(n)],stderr=log)
  proc=psutil.Process(p.pid)
  try:
   while p.poll() is None and time.perf_counter()-started<90:
    mem=proc.memory_info()
    if not first_update and b'update 1' in out.with_suffix('.log').read_bytes():first_update=time.perf_counter()-started
    samples.append([time.perf_counter()-started,sum(proc.cpu_times()[:2]),mem.rss,mem.private])
    if busy():interference+=1
    time.sleep(.05)
  except psutil.NoSuchProcess:pass
  if p.poll() is None and time.perf_counter()-started>=90:
   p.terminate()
  assert p.wait(3)==0
 lines=out.with_suffix('.log').read_text().splitlines()
 f=[list(map(int,x.split()[1:])) for x in lines if x.startswith('F ')]
 assert [r[0] for r in f]==list(range(n+1)),(name,mode,len(f),lines[-3:])
 assert all(r[8:10]==[1050,800] for r in f)
 if name!='baseline':assert f[0][4]>0,f[0]
 if name=='full':assert f[0][5]>0,f[0]
 raw.replace(out.with_suffix('.bgrx'))
 warm=min(30,n//4)
 steady=f[1+warm:]
 samp=[r for r in samples if r[0]>1.12][:-1] or samples
 if len(samp)<2:samp=samples
 cpu=(samp[-1][1]-samp[0][1])/(samp[-1][0]-samp[0][0])*100/os.cpu_count()
 result=dict(name=name,mode=mode,n=n,tag=tag,overlap=interference,bytes=exe.stat().st_size,sha=hashlib.sha256(exe.read_bytes()).hexdigest(),rate=(n-1)/(samples[-1][0]-first_update) if n>30 else 0,cpu=cpu,ws=st.mean(r[2] for r in samp)/2**20,private=st.mean(r[3] for r in samp)/2**20,first=f[0],steady=steady,samples=samples)
 out.with_suffix('.json').write_text(json.dumps(result))
 print(out,'draws',f[0][4:8],f[0][-1],'ms',round(st.mean(r[1] for r in steady)/1e6,3),'concurrent samples',interference,flush=True)
 return interference
def report():
 print('backend mode MiB CPU% WS private approxHz first_ms avg_ms P99_ms paint_ms post_ms SkPanels SkLabels SkShadows')
 for mode in modes:
  for name in variants:
   rows=[json.loads(p.read_text()) for p in Path().glob(f'run*-{mode}-{name}.json')]
   assert len(rows)>=2 and not any(r['overlap'] for r in rows)
   vals=[v for r in rows for v in r['steady']]
   v=sorted(r[1]/1e6 for r in vals)
   print(name,mode,*[round(x,3) for x in [rows[0]['bytes']/2**20,*[st.mean(r[k] for r in rows) for k in ['cpu','ws','private','rate']],st.mean(r['first'][1] for r in rows)/1e6,st.mean(v),v[math.ceil(.99*len(v))-1],*[st.mean(r[i] for r in vals)/1e6 for i in [2,3]],*[st.mean(r[i] for r in vals) for i in [4,5,10]]]])
  imgs=[]
  for name in variants:
   a,b=[Path(f'run{i}-{mode}-{name}.bgrx').read_bytes() for i in [1,2]]
   assert len(a)==1050*800*4
   im=Image.frombytes('RGB',(1050,800),a,'raw','BGRX')
   im.save(f'{mode}-{name}.png')
   imgs.append(np.array(im,dtype=np.int16))
   print('repeat',mode,name,a==b)
  for i,j in [(0,1),(0,2),(1,2)]:
   d=abs(imgs[i]-imgs[j])
   print('diff',mode,variants[i],variants[j],round(d.mean(),4),d.max(),round((d.max(axis=2)>8).mean()*100,3))
if __name__=='__main__':
 if sys.argv[1]=='report': report()
 elif sys.argv[1]=='check':
  for name in variants:
   for mode in ['batch','cards']:run(name,mode,10,'check')
 else:
  i=int(sys.argv[1])
  for mode in modes:
   for name in variants[::1 if i==1 else -1]:
    for attempt in range(6):
     while busy():time.sleep(1)
     tag=f'run{i}'
     if not run(name,mode,240,tag):break
     for path in Path().glob(f'{tag}-{mode}-{name}.*'):path.rename(f'conflict{attempt}-'+path.name)
    else:raise RuntimeError('concurrent build')
