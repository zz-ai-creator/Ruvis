"""Compare two complete, measured desktop suites without substituting old results."""
import json
from html import escape
from pathlib import Path
import base64, hashlib, sys
import numpy as np
from PIL import Image

root = Path(sys.argv[1]).resolve()
def collect(label):
    d = root/label
    def read(f):
        return json.loads((d/f).read_text(encoding='utf-8'))
    p = read('apps/summary.json')['performance']
    mem = {x['app']:x for x in read('apps/memory.json')}
    expected = {name + ':batch' for name in ('pure','fluent','slint')}
    expected.update(name + ':' + operation
                    for name in ('list','rulist','slintlist')
                    for operation in ('edit','batch','scroll'))
    if len(p) != len(expected) or {item['case'] for item in p} != expected or set(mem) != {case.split(':')[0] for case in expected}:
        raise ValueError(f'{label}: incomplete comparison')
    for app in mem:
        digest = hashlib.sha256((d/'apps'/(app+'.exe')).read_bytes()).hexdigest()
        for case in [k['case'] for k in p if k['case'].split(':')[0] == app]:
            for direction in ('fwd','rev'):
                receipt=read('apps/'+direction+'-'+case.replace(':','-')+'.json')
                if receipt['sha'] != digest or len(receipt['times']) != 120:
                    raise ValueError(f'{label}: stale or incomplete samples for {app}')
        if 'sha' in mem[app] and mem[app]['sha'] != digest:
            raise ValueError(f'{label}: stale memory samples for {app}')
        mem[app]['executable_sha256']=digest
    builds = [row for g in ('pure','fluent','slint') for row in read('build-'+g+'.json')]
    if any(r['kind']=='library' for r in builds):
        for name in ('pure','fluent','list','rulist'):
            matches=[r for r in builds if r['kind'] in ('library','shared') and r['name']==name]
            if len(matches)!=1 or matches[0]['sha']!=mem[name]['executable_sha256']:
                raise ValueError(f'{label}: benchmark build receipt mismatch for {name}')
    return {r['case']:{**r,'mem':mem[r['case'].split(':')[0]]} for r in p}, builds
def differences(a,b):
    def rgb(p):return np.asarray(Image.open(p).convert('RGB'),dtype=np.int16)
    left, right = rgb(a), rgb(b)
    if left.shape != right.shape:
        raise ValueError(f'{a.name}: mismatched physical screenshot sizes')
    delta=np.abs(left-right)
    return dict(changed=int(np.any(delta,axis=2).sum()),peak=int(delta.max()),mae=round(float(delta.mean()),5),over8=round(float(np.any(delta>8,axis=2).mean())*100,3))

old,base_build=collect('before')
new,cand_build=collect('after')
if old.keys()!=new.keys():
    raise ValueError("mismatched cases")
for k in old:
    if k.startswith('slint') and old[k]['mem']['executable_sha256']!=new[k]['mem']['executable_sha256']:
        raise ValueError("Slint control binary changed")
def shot(group,key): return root/group/'apps'/('fwd-'+key.replace(':','-')+'.png')
rows=[]
pictures=[]
for key,a in old.items():
    b=new[key]
    before=shot('before',key)
    after=shot('after',key)
    diff=differences(before,after)
    pictures.append(dict(case=key,**diff))
    def pair(k,n=2):return f"{a[k]:.{n}f} → {b[k]:.{n}f}"
    def mem(k):return f"{a['mem'][k]['private_ws']:.2f} → {b['mem'][k]['private_ws']:.2f}"
    rows.append([a['scene'],a['app'],pair('mean'),pair('p99'),pair('cpu_ms'),pair('cpu_pct'),mem('idle'),pair('confirmed_ws'),pair('exe'),str(diff['changed']),str(diff['peak']),str(diff['mae'])])
headers=['操作','实现','均值 ms','P99 ms','CPU ms/次','CPU %','空闲私有工作集 MiB','操作后私有工作集 MiB','EXE MiB','变化像素','最大色差','RGB MAE']
def table(head,items):
    return ['| '+' | '.join(head)+' |','|'+'---|'*len(head)]+['| '+' | '.join(row)+' |' for row in items]
build_rows=[]
for first in base_build:
    if first['kind']=='library':
        continue
    second=next(r for r in cand_build if (r['name'],r['kind'])==(first['name'],first['kind']))
    kind={'app':'单独重编应用','cold':'新目标目录','shared':'共享依赖','warm':'再次构建'}[first['kind']]
    if first['kind']=='cold' and second.get('sample'):
        kind+=('（均为此前构建）' if first.get('sample') else '（候选为此前构建）')
    build_rows.append([first['name'],kind,str(first['sec']),str(second['sec'])])
for second in cand_build:
    if second['kind']=='library':
        measured=next((r for r in base_build if r['name']==second['name'] and r['kind']=='library'),None)
        build_rows.append([second['name'],'本次重编库和应用',str(measured['sec']) if measured else '未测',str(second['sec'])])
def diagnostics(label):
    folder=root/label/'apps'
    def read(name):
        return json.loads((folder/name).read_text(encoding='utf-8'))
    paint = read('paint.json')
    repaint = read('full-paint.json')
    windows = read('window-check.json')
    if len(repaint)!=8 or any(row['changed'] or row['peak'] for row in repaint):
        raise ValueError(f'{label}: incomplete or inconsistent repaint validation')
    if len(windows)!=4 or any(row[m]!=[0,0] for row in windows for m in ('owned','restore','resized')):
        raise ValueError(f'{label}: incomplete or inconsistent window validation')
    return dict(paint=paint,repaint=repaint,windows=windows)
checks={label:diagnostics(label) for label in ('before','after')}
memory_head=['入口','实现','初显私有 WS','空闲私有 WS','空闲总 WS','空闲私有提交','最小化私有 WS','恢复私有 WS']
memory_rows=[]
seen=set()
for key,record in old.items():
    name=key.split(':')[0]
    if name in seen:
        continue
    seen.add(name)
    def stage_pair(stage, metric='private_ws'):
        values=[r['mem'].get(stage,{}).get(metric) for r in (record,new[key])]
        return ' → '.join('未测' if v is None else f'{v:.2f}' for v in values)
    memory_rows.append(['列表' if name.endswith('list') else '复杂面板',record['app'],
        stage_pair('open'),stage_pair('idle'),stage_pair('idle','ws'),stage_pair('idle','private'),
        stage_pair('minimized'),stage_pair('restored')])
memory_note='单位 MiB。WS 为工作集。发现窗口后约 280 ms 取初显样本，再等 800 ms 取空闲样本。最小化和恢复分别等待 500 ms 后采样。分别启动两次取均值。最小化不等同于系统内存压力。'
paint_head=['纯 Ruvis','平均绘制 ms','绘制 P99 ms','平均呈现 ms','呈现 P99 ms']
paint_rows=[]
for a,b in zip(checks['before']['paint'],checks['after']['paint'],strict=True):
    assert a['case']==b['case']
    paint_rows.append([a['case']]+[f"{a[g][k]:.3f} → {b[g][k]:.3f}" for g in ('paint','present') for k in ('mean','p99')])
scope='本轮测量在后续图片裁剪、焦点、阴影顺序和表面缓存修正前完成，结果仅适用于报告记录的 EXE。复杂面板为 1400 × 1000，列表为 1050 × 800。基线已启用原有的 Skia 快速路径。前后截图按同一程序、同一操作比对。跨程序有字体和几何差异。每版 8 组缓存与全量重绘、4 个应用的窗口生命周期核验均无像素差异。'
build_note='冷构建使用全新目标目录和已下载的 Skia 二进制。基线和 Slint 使用上轮构建收据。候选构建有并发。两个组件栈应用再次构建期间发生依赖重编，不能作为无改动耗时。测试 EXE 使用最终测量文件大小，另保留早期冷构建记录。'
if any(r['kind']=='library' for r in cand_build):
    scope='复杂面板为 1400 × 1000，列表为 1050 × 800。基线已启用原有的 Skia 快速路径。固定同一程序、同一操作比对前后截图，跨程序的字体和布局存在差异。各版本 8 组局部与全量重绘、4 个应用的窗口生命周期核验均无像素差异。'
    build_note='两套候选应用从已有依赖缓存重新编译，已核对产物摘要。构建期间有并发，构建时长仅供参考。候选冷构建沿用此前迁移阶段记录，源码与本次测试文件不同。基线及 Slint 构建数据沿用历史收据。'
if all(any(r['kind']=='library' for r in builds) for builds in [base_build,cand_build]):
    build_note='基线与候选均利用依赖缓存重编 Ruvis 和应用，同一份 Ruvue 与 Rufluent 源码。仅库和应用重编、共享依赖两项对应实测文件摘要。构建时存在并发及缓存差异，时长仅供参考。新目标目录和 Slint 使用历史收据，不能据此推断当前完整冷构建差值。'
notes=root/'conditions.json'
conditions={}
if notes.exists():
    conditions=json.loads(notes.read_text(encoding='utf-8'))
    scope+=' '+conditions.get('scope','')
    build_note+=' '+conditions.get('build','')
md=['# Windows 桌面对照','', '每格为基线 → 候选。Slint 是同一文件两次执行。每项预热 10 次，正反序各 120 次。空闲内存来自独立进程，操作后内存取实际指针操作并确认颜色变化后的私有工作集。交互时延含 4 ms 按住时间和客户区取样等待。CPU 单次用时为进程累计 CPU 时间除以操作次数。画面对照取同一固定状态。', '',scope,'']+table(headers,rows)+['','## 窗口内存','',memory_note,'']+table(memory_head,memory_rows)+['','## 绘制与呈现','']+table(paint_head,paint_rows)+['','## 构建秒数','',build_note,'']+table(['入口','口径','基线','候选'],build_rows)
(root/'results.json').write_text(json.dumps(dict(before=old,after=new,images=pictures,checks=checks,builds=dict(before=base_build,after=cand_build)),ensure_ascii=False,indent=2),encoding='utf-8')
(root/'results.md').write_text('\n'.join(md)+'\n',encoding='utf-8')
def tr(row):return '<tr>'+''.join('<td>'+x+'</td>' for x in row)+'</tr>'
html='''<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Ruvis · Skia 迁移验证</title><style>
body{font:15px/1.7 system-ui;background:#171b20;color:#e8ecf1;max-width:1480px;margin:32px auto;padding:0 2%}a{color:#88e2dc}table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums}td{padding:6px 8px;border-bottom:1px solid #394451}tr:first-child,h2{color:#88e2dc}td:nth-child(2){min-width:98px}section{max-width:100%;overflow:auto}img{display:block;width:100%}figure{position:relative;margin:0}figure img+img{position:absolute;inset:0;clip-path:inset(0 0 0 var(--pos,50%))}figure:after{content:"";position:absolute;top:0;bottom:0;width:2px;left:var(--pos,50%);background:#57efe6}input{width:100%;accent-color:#57efe6}
input[type=checkbox]{width:auto;margin-right:.6rem}label{cursor:pointer}label:has(input:checked)+input{visibility:hidden}label:has(input:checked)+input+figure img+img{clip-path:none;mix-blend-mode:difference}label:has(input:checked)+input+figure:after{display:none}
figure{isolation:isolate}td{white-space:nowrap}td:first-child{position:sticky;left:0;background:#171b20}h2 a{font-size:14px;font-weight:400;margin-left:1rem}
</style><h1 id="metrics">Ruvis · Skia 迁移验证</h1>'''
if (root/'regression.md').is_file() and (root/'run-order.json').is_file():
    html+='<p><a href="regression.md">回归与未通过项</a>　<a href="run-order.json">正反序统计</a>　<a href="results.md">完整数据表</a></p>'
if conditions.get('conclusion'):
    html+='<p>'+escape(conditions['conclusion'])+'</p>'
html+='<p>'+escape(md[2])+'</p><section><table>'+tr(headers+['差异超过 8 级的像素占比'])
for i,(row,delta) in enumerate(zip(rows,pictures,strict=True)):
    section_link=f'<a href="#screen-{i}">{escape(row[0])}</a>'
    html+=tr([section_link,*map(escape,row[1:]),str(delta['over8'])+'%'])
html+='</table></section>'
html+='<p>'+escape(scope)+'</p><h2>窗口内存</h2><p>'+escape(memory_note)+'</p><section><table>'+tr(memory_head)+''.join(map(tr,memory_rows))+'</table></section>'
html+='<h2>绘制与呈现</h2><section><table>'+tr(paint_head)+''.join(map(tr,paint_rows))+'</table></section>'
html+='<h2>构建秒数</h2><p>'+escape(build_note)+'</p><section><table>'+tr(['入口','口径','基线','候选'])+''.join(map(tr,build_rows))+'</table></section>'
html+='<p><a href="before/apps/comparison.html">基线三栈对照</a>　<a href="after/apps/comparison.html">候选三栈对照</a></p>'
for i,key in enumerate(old):
    record=old[key]
    delta=pictures[i]
    html+=f'<h2 id="screen-{i}">'+escape(record['app']+' · '+record['scene'])+'<a href="#metrics">返回对照表</a></h2>'
    html+=f'<p>左侧为原版，右侧为候选。变化 {delta["changed"]:,} 像素，最大通道差 {delta["peak"]}，RGB 平均绝对差 {delta["mae"]:.5f}。</p>'
    html+='<label><input type="checkbox">显示原始像素差异（黑色表示一致）</label>'
    html+='<input type="range" aria-label="对比位置" value="50" oninput="this.nextElementSibling.style.setProperty(\'--pos\',this.value+\'%\')"><figure>'
    for version in ['before','after']:
        html+='<img alt="'+version+'" src="data:image/png;base64,'+base64.b64encode(shot(version,key).read_bytes()).decode()+'">'
    html+='</figure>'
(root/'results.html').write_text(html+'</html>',encoding='utf-8')
