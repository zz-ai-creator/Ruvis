"""Isolate browser text strike coverage from path filling. Requires fonttools and Playwright."""
import base64
import json
import os
import sys
from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from playwright.sync_api import sync_playwright


def outlines(path):
    with TTFont(path) as font:
        for size in (14, 18, 24, 32):
            glyphs = font.getGlyphSet(location={"opsz": size})
            scale = size / font["head"].unitsPerEm
            for letter in "RHoi":
                pen = SVGPathPen(glyphs)
                glyphs[font.getBestCmap()[ord(letter)]].draw(
                    TransformPen(pen, (scale, 0, 0, -scale, 6, 40))
                )
                yield size, letter, pen.getCommands()


PROBE = """async ([font, paths]) => {
  document.fonts.add(await new FontFace('Inter', 'url(data:font/ttf;base64,'+font+')').load());
  const rows = [];
  // Compare the same strike across paints without assuming a path rasterizer.
  const paints = ['#000000','#ffffff','#808080','#ff0000','#00ff00','#0000ff','#a75432'];
  const signatures = new Set();
  const phases = [];
  for (const [size, letter, d] of paths) {
    for (const op of ['fill','stroke']) {
      const sample = (read, text, paint = paints[0], x = 6, y = 40) => {
        const c = new OffscreenCanvas(64,56).getContext('2d',{willReadFrequently:read});
        c.fillStyle = c.strokeStyle = paint;
        c.font = size+'px Inter';
        if (text) c[op+'Text'](letter,x,y);
        else c[op](new Path2D(d));
        return c.getImageData(0,0,64,56).data.filter((_,i)=>i%4===3);
      };
      const ref = sample(false,true);
      // Hold the outline fixed and locate phase transitions within one pixel.
      if (letter === 'H') {
        for (const axis of ['x','y']) {
          const steps = [];
          let previous = ref;
          for (let i = 1; i <= 32; ++i) {
            const next = sample(false,true,paints[0],
              6 + (axis === 'x' ? i/32 : 0), 40 + (axis === 'y' ? i/32 : 0));
            if (next.some((v,j) => v !== previous[j])) steps.push(i);
            previous = next;
          }
          phases.push({size,letter,op,axis,steps});
        }
      }
      const masks = [ref, ...paints.slice(1).map(paint => sample(false,true,paint))];
      for (let i = 0; i < ref.length; ++i) {
        const values = masks.map(mask => mask[i]);
        if (values.some(v => v !== values[0])) signatures.add(values.join(','));
      }
      const delta = a => a.reduce((s,v,i)=>s+Math.abs(v-ref[i]),0);
      rows.push({size,letter,op,path:delta(sample(false,false)),
        readText:delta(sample(true,true)),readPath:delta(sample(true,false))});
    }
  }
  const alpha = Array.from(signatures, key => key.split(',').map(Number));
  return {rows, phases, transfer: {paints, alpha: alpha.sort((a,b) => a[0]-b[0] || a[1]-b[1])}};
}"""

site = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "canvas"
source = site / "InterVariable.ttf"
args = [base64.b64encode(source.read_bytes()).decode(), list(outlines(source))]
with sync_playwright() as pw:
    browser = pw.chromium.launch(
        executable_path=sys.argv[1],
        args=["--enable-gpu", "--use-angle=d3d11"] if sys.platform == "win32" else ["--enable-gpu"],
    )
    page = browser.new_page()
    data = page.evaluate(PROBE, args)
    report = {
        "chrome": browser.version,
        "phaseSteps32": data["phases"],
        "absoluteAlpha": data["rows"],
        "transfer": data["transfer"],
    }
    browser.close()
output = site / "glyphs.json"
output.write_text(json.dumps(report, indent=2), encoding="utf8")
print(output)

assert len(data["phases"]) == 16
for row in data["phases"]:
    expected = [4, 12, 20, 28] if row["axis"] == "x" else [16]
    assert row["steps"] == expected, row
