"""Aggregate private working-set snapshots separately from the interaction tests."""
import json, statistics as st
from pathlib import Path
names=['list','rulist','slintlist','pure','fluent','slint']
stages=['open','idle','after','rest','minimized','restored']
out=[]
for name in names:
    samples=[json.loads(Path(f'{tag}-{name}.json').read_text()) for tag in ('first','second')]
    assert all(s['size']==([1050,800] if name.endswith('list') else [1400,1000]) for s in samples)
    if name in ('list','pure','slint','slintlist'):
        print(name,'updates',*[s['updates'] for s in samples])
    info={'app':name,'size':samples[0]['size']}
    if any('sha' in s for s in samples):
        if not all('sha' in s and s['sha']==samples[0]['sha'] for s in samples):
            raise ValueError(f'inconsistent memory samples: {name}')
        info['sha']=samples[0]['sha']
    for stage in stages:
        if not all(stage in s for s in samples):continue
        info[stage]={field:round(st.mean(row[stage][field] for row in samples),4) for field in ('private_ws','private','ws','peak_ws')}
    print(name,*(f'{info[x]["private_ws"]:.2f}' for x in stages if x in info),info['idle']['ws'],info['idle']['private'])
    out.append(info)
Path('memory.json').write_text(json.dumps(out,indent=2))
