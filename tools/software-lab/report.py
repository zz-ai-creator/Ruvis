"""Generate paired results and an offline screenshot comparison in the measurement folder."""
import math,statistics as st,json,hashlib,base64
from pathlib import Path
import numpy as np
from PIL import Image
from matrix import CASES
def errors(left,right):
    def read(name): return np.asarray(Image.open(name+'.png').convert('RGB'),dtype=np.int16)
    a,b=read(left),read(right)
    assert a.shape==b.shape
    d=np.abs(a-b)
    return dict(a=left,b=right,changed=int(np.any(d>0,axis=2).sum()),peak=int(d.max()),mae=round(float(d.mean()),4),over8=round(float(np.any(d>8,axis=2).mean())*100,2))
names={'rulist':'Ruvue + Rufluent + Ruvis','list':'Ruvis','slintlist':'Slint','pure':'Ruvis','fluent':'Ruvue + Rufluent + Ruvis','slint':'Slint'}
modes={'edit':'单行编辑','batch':'批量编辑','scroll':'滚动一行'}
data=[];pairs=[]
for case in CASES:
    name,mode=case.split(':')
    paths=[f'{tag}-{name}-{mode}' for tag in ('fwd','rev')]
    rows=[json.loads(Path(p+'.json').read_text()) for p in paths]
    assert all(x['sha']==hashlib.sha256(Path(name+'.exe').read_bytes()).hexdigest() for x in rows)
    times=sorted(t for row in rows for t in row['times'])
    assert len(times)==240
    result=dict(case=case,scene=modes[mode] if name.endswith('list') else '复杂面板',app=names[name],mean=st.mean(times),p50=st.median(times),p95=times[math.ceil(.95*len(times))-1],p99=times[math.ceil(.99*len(times))-1],peak=max(times))
    for key in ('cpu_pct','cpu_ms','ready','ws','private','hz'):
        result[key]=st.mean(row[key] for row in rows)
    result['exe']=rows[0]['size']/2**20
    if all('confirmed_memory' in r for r in rows):
        result['confirmed_ws']=st.mean(r['confirmed_memory']['private_ws'] for r in rows)
    result['repeat']=errors(*paths)
    print(case,*(round(result[k],3) for k in ('mean','p99','cpu_pct','cpu_ms','ws','private','exe')),result['repeat']['changed'])
    result["rect"]=[r.get("rect") for r in rows]
    data.append(result)
for mode in ('edit','batch','scroll'):
    for a,b in [('list','slintlist'),('rulist','slintlist'),('list','rulist')]:
        pairs.append(errors('fwd-'+a+'-'+mode,'fwd-'+b+'-'+mode))
for a,b in [('pure','slint'),('fluent','slint'),('pure','fluent')]:
    pairs.append(errors('fwd-'+a+'-batch','fwd-'+b+'-batch'))
for pair in pairs:print(pair)
Path('summary.json').write_text(json.dumps(dict(performance=data,images=pairs),indent=2,ensure_ascii=False),encoding='utf8')
cols=['场景','方案','均值 ms','P99 ms','CPU %','CPU ms/次','工作集 MiB','私有提交 MiB','EXE MiB']
def cells(r):return [r['scene'],r['app']]+[f'{r[k]:.3f}' for k in ('mean','p99','cpu_pct','cpu_ms','ws','private','exe')]
table=[cols]+[cells(r) for r in data]
md=['# Ruvis 与 Slint 交互实测','', '| '+' | '.join(cols)+' |','|'+'---|'*len(cols)]+['| '+' | '.join(row)+' |' for row in table[1:]]
note='Windows x64，125% 缩放。每项预热 10 次，正反序各 120 次。均值和 P99 合并两轮。时延从鼠标按下到客户区状态色变化，包含 4 ms 按住时间、事件处理和采样。总工作集与私有提交是采样均值。启动检测受窗口置前与轮询影响，未参与排名。包体为实际单个 EXE，Slint 使用 Skia 软件后端，已移除可选的 FemtoVG / wgpu 特性。'
Path('summary.md').write_text('\n'.join(md+['',note]),encoding='utf8')
def img(name):return 'data:image/png;base64,'+base64.b64encode(Path(name+'.png').read_bytes()).decode()
def more():
    if not Path('memory.json').exists():return ''
    objects=json.loads(Path('memory.json').read_text())
    phases=['open','idle','after','rest','minimized','restored']
    values=[]
    metrics=[]
    for case in objects:
        n=case['app']
        label=('列表 · ' if n.endswith('list') else '面板 · ')+names[n]
        cells=[f"{case[x]['private_ws']:.2f}" if x in case else '—' for x in phases]
        sample=next((row for row in data if row['case']==n+':batch'),{})
        cells[2]=f"{sample['confirmed_ws']:.2f}" if 'confirmed_ws' in sample else '—'
        values.append([label]+cells)
        group='slint' if n.startswith('slint') else 'fluent' if n in ('rulist','fluent') else 'pure'
        f=Path('..')/('build-'+group+'.json')
        if not f.exists():continue
        r={x['kind']:x for x in json.loads(f.read_text()) if x['name']==n}
        main=r.get('library',r.get('cold',r.get('shared')))
        assert main['sha']==hashlib.sha256(Path(n+'.exe').read_bytes()).hexdigest()
        metrics.append([label,'共享依赖' if 'shared' in r else '已有缓存重编' if 'library' in r else '空目标目录',str(main['sec']),str(r['warm']['sec']),str(r['app']['sec']),f"{main['bytes']/2**20:.2f}"])
    def grid(caption,head,rows,note):
        if not rows:return ''
        return '<h2>'+caption+'</h2><div style="overflow:auto"><table>'+''.join('<tr>'+''.join('<td>'+v+'</td>' for v in row)+'</tr>' for row in [head]+rows)+'</table></div><p>'+note+'</p>'
    return grid('私有工作集 · MiB',['窗口','显示后','空闲','交互后','静置','最小化','恢复'],values,'两轮进程快照均值。交互后取真实指针批量更新并核对画面后的独立进程。其余列取窗口生命周期探针，后台消息不保证触发操作。最小化约半秒，与主动释放缓存的测试分开。')+grid('构建与体积',['窗口','首次构建条件','首次 s','无变更 s','仅应用 s','EXE MiB'],metrics,'各项按表中构建条件区分。列表复用面板的依赖，已有缓存重编只计本轮重新编译的库及应用。部分构建期间有并行开发任务，编译时间仅供参考。')
html="""<!DOCTYPE html><html lang=zh-CN><meta charset=utf-8><title>Ruvis × Slint · 绘制与交互</title>
<style>body{margin:4vw auto;max-width:1450px;width:94%;color:#142841;font:16px/1.6 "Segoe UI","Microsoft YaHei",sans-serif}h1{letter-spacing:-1px} table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums}td{padding:10px 8px;border-bottom:1px solid #dde4eb;text-align:right}td:first-child,td:nth-child(2){text-align:left}tr:first-child{background:#183452;color:white}tr:nth-child(even){background:#f2f6fa}p{color:#49617b}select{padding:8px} input{width:36%;vertical-align:middle}#frame{position:relative;box-shadow:0 1px 15px #18425822}img{width:100%;display:block}#top{position:absolute;inset:0}#split{position:absolute;top:0;bottom:0;width:2px;background:#06877a}small{color:#007c73;letter-spacing:2px}</style>
<small>RUVIS · SKIA CPU / WINDOWS</small><h1>界面交互与画面对照</h1><div style="overflow:auto"><table>"""
html+=''.join('<tr>'+''.join('<td>'+v+'</td>' for v in row)+'</tr>' for row in table)+'</table></div><p>'+note+'</p>'
html+=more()
html+='<h2>实机窗口截图</h2><select id="case">'+''.join(f'<option value="{i}">{v}</option>' for i,v in enumerate([('复杂面板' if j>=9 else modes[v['a'].split('-')[2]])+' · '+names[v['a'].split('-')[1]]+' 与 '+names[v['b'].split('-')[1]] for j,v in enumerate(pairs)]) )+'</select>　拖动查看两侧 <input type=range min=0 max=100 value=50 id="range"><p id=caption></p><div id=frame><img id=under><img id=top><div id=split></div></div><p>画面差异含两套组件的默认样式、字形、对齐和阴影。按 8 位 RGB 统计，任一通道差值大于 8 即计入比例。可分别将滑块移到两端检查完整截图。</p>'
html+='<script>const pairs='+json.dumps(pairs)+',names='+json.dumps(names)+',pics='+json.dumps({x:img(x) for p in pairs for x in [p['a'],p['b']]})+""";
const el=id=>document.getElementById(id);function change(){const p=pairs[el('case').value];el('top').src=pics[p.a];el('under').src=pics[p.b];el('caption').textContent='左侧 '+names[p.a.split('-')[1]]+'　/　右侧 '+names[p.b.split('-')[1]]+'　 ·　平均绝对差 '+p.mae+'　 ·　最大差值 '+p.peak+'　 ·　差值超过 8 的像素 '+p.over8+'%'}function drag(){let x=el('range').value;el('top').style.clipPath='inset(0 '+(100-x)+'% 0 0)';el('split').style.left=x+'%'}el('range').oninput=drag;el('case').onchange=change;change();drag()</script></html>"""
html=html.replace("</html>","""<h2>如何解读结果</h2><p>普通 UI Lab 共 240 行，显示 12 行，滚动用逐行切换模拟。复杂面板有 16 张卡片、384 根静态条、16 个阴影和 16 处背景模糊。每次刷新位置、透明度文字、计数及标记。持续变化的背景需要重新生成底图，这组数据不代表全画面动画。</p><p>三套复杂面板的画面都可重复，正反序最终截图分别逐像素相同。不同框架的字间距、垂直对齐、按钮和阴影不同。滑块左端显示右侧方案，右端显示左侧方案。</p><p>启动探针从约 85 ms 开始，可能触发窗口置前重试。未将其作为启动时间基准。CPU 占用基于连续点击，单次 CPU 时间更适合跨不同操作吞吐量比较。内存和文件大小以 MiB 计。</p></html>""" if all(x['repeat']['changed']==0 for x in data) else '</html>')
Path("comparison.html").write_text(html,encoding="utf8")


# Per-frame paint and swap are available only in direct Ruvis harnesses.
items=[]
for case in ['list-edit','list-batch','list-scroll','pure-batch']:
 frames=[];initial=[]
 for tag in ['fwd','rev']:
    text=Path(tag+'-'+case+'.log').read_text()
    f=[list(map(int,row.split()[1:])) for row in text.splitlines() if row.startswith('F ')]
    assert [row[0] for row in f]==list(range(131))
    assert all(' true ' not in s for s in text.splitlines() if s.startswith('R '))
    initial.append(f[0]);frames+=f[11:]
 keys=['present','paint','swap']
 result={'case':case}
 for i,key in enumerate(keys,1):
    v=sorted(row[i]/1e6 for row in frames)
    result[key]={'mean':st.mean(v),'p99':v[math.ceil(.99*len(v))-1]}
 result['counters']=dict(initial=initial[0][4:],last=frames[-1][4:])
 print(result)
 items.append(result)
Path('paint.json').write_text(json.dumps(items,indent=2))
