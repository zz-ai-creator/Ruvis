"""Generate a local HTML comparison directly from final client frames."""
from pathlib import Path
import base64
out = '''<!doctype html><html lang="zh"><meta charset="utf-8"><title>Ruvis 软件渲染对照</title>
<style>
body{background:#101824;color:#e8f1ff;font:15px system-ui;margin:32px}
h1{font-size:24px} button{font:inherit;color:inherit;border-radius:6px;padding:9px 15px;background:#263447;border:none;cursor:pointer}
button[aria-pressed=true]{background:#1464ce}header{display:flex;align-items:center;gap:12px;flex-wrap:wrap;margin:20px 0}
section{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:12px}figure{margin:0}img{width:100%;display:block}
figcaption{padding:12px 0}#zoom{overflow:auto;background:white}#zoom img{width:1050px;image-rendering:pixelated}
small{color:#a8bad2} .tools{display:flex;gap:12px;margin:20px 0;align-items:center}
</style>
<h1>Ruvis 软件渲染对照</h1><small>同一输入的第 240 次更新 · 1050 × 800 · 125% DPI · 点击任一画面查看原始像素</small>
<header id="scene"></header><section></section><div class="tools" id="tools"></div><div id="zoom"><img alt="逐像素检查"></div>
<script>const data={'''
for mode in ['cards','batch','edit','scroll']:
    out += mode + ':['
    for name in ['baseline','hybrid','full']:
        png = Path(f'{mode}-{name}.png').read_bytes()
        out += '"data:image/png;base64,'+base64.b64encode(png).decode()+'",'
    out += '],'
out += '''};
const titles=['A · Ruvis','B · Skia 图形 + Ruvis 文字','C · Skia 图形和文字'];
let scene="cards",which=0,scale=1;
const q=s=>document.querySelector(s);
function button(target,t,active,f){const b=document.createElement("button");b.textContent=t;b.setAttribute("aria-pressed",active);b.onclick=f;q(target).append(b)}
function draw(){
 for(const id of ['#scene','section','#tools'])q(id).replaceChildren();
 Object.keys(data).forEach((k,i)=>button('#scene',['复杂图形','批量更新','单项编辑','列表轮换'][i],k===scene,()=>{scene=k;draw()}));
 titles.forEach((t,i)=>{
 let fig=document.createElement('figure');fig.innerHTML='<figcaption>'+t+'</figcaption><img alt="'+t+'">';fig.querySelector('img').src=data[scene][i];fig.onclick=()=>{which=i;draw()};q('section').append(fig);
 button('#tools','ABC'[i],which===i,()=>{which=i;draw()})});
 [1,2,4].forEach(k=>button('#tools',k+'×',scale===k,()=>{scale=k;draw()}));
 q('#zoom img').src=data[scene][which];q('#zoom img').style.width=(1050*scale)+'px'
}
draw()</script></html>'''
Path("compare.html").write_text(out,encoding="utf8")
