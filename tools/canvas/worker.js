import { connect } from "./webgl.js";

onmessage = async ({data: {canvas, gpu, cases, drawing, width, height, scale, rgba}}) => {
  try {
    let api;
    const driver = gpu ? await connect(canvas, () => api.memory) : null;
    const ctx = rgba ? new OffscreenCanvas(canvas.width,canvas.height).getContext("2d")
      : gpu ? null : canvas.getContext("2d");
    const bytes = await (await fetch(gpu ? "webgl2.wasm" : "ui.wasm")).arrayBuffer();
    api = (await WebAssembly.instantiate(bytes, {env: driver?.env ?? {}})).instance.exports;
    const font = new Uint8Array(await (await fetch("InterVariable.ttf")).arrayBuffer());
    const ptr = api.font_buffer(font.byteLength);
    new Uint8Array(api.memory.buffer, ptr, font.byteLength).set(font);
    api.configure(width,height,scale,rgba);
    for (const [name, commands] of Object.entries(cases)) {
      api.command(drawing ? 24 : 0);
      for (const command of commands) api.command(...command);
      const before = driver?.stats.bytes ?? 0;
      const result = api.frame();
      let pixels;
      if (driver) {
        if (!rgba) driver.present();
        pixels = await driver.readback();
      } else {
        pixels = new Uint8ClampedArray(api.memory.buffer, result, canvas.width * canvas.height * 4).slice();
        if (!rgba) for (let i = 0; i < pixels.length; i += 4) {
          [pixels[i], pixels[i+2]] = [pixels[i+2], pixels[i]];
          pixels[i+3] = 255;
        }
        if (!rgba) ctx.putImageData(new ImageData(pixels, canvas.width, canvas.height), 0, 0);
      }
      if (rgba) {
        // Both offscreen backends supply premultiplied RGBA8. Preserve alpha
        // and use one conversion to straight channels for getImageData.
        const raw=pixels;
        const straight=new Uint8ClampedArray(raw);
        for(let i=0;i<raw.length;i+=4) {
          const a=raw[i+3];
          if(a && a!==255) for(let j=i;j<i+3;j++) straight[j]=Math.round(raw[j]*255/a);
        }
        // Use the same browser RGBA8 readback convention as the reference.
        // No drawing, scaling or blending. Reject any loss of source bytes.
        ctx.putImageData(new ImageData(straight,canvas.width,canvas.height),0,0);
        pixels=ctx.getImageData(0,0,canvas.width,canvas.height).data;
        for(let i=0;i<raw.length;i+=4){
          const a=pixels[i+3];
          if(a!==raw[i+3]) throw Error("Alpha conversion changed "+name);
          for(let j=i;j<i+3;j++) if(Math.round(pixels[j]*a/255)!==raw[j])
            throw Error("Non-reversible RGBA conversion "+name+" byte "+j);
        }
      }
      const width = name.startsWith("text") ? api.text_width() : undefined;
      const sources = drawing && gpu ? {
        imageOps: api.source_count(0), glyphRuns: api.source_count(1), bitmapTiles: api.source_count(2), tiles: api.source_count(3)
      } : {};
      postMessage({name, pixels, width, ...sources, paths: gpu ? result : 0,
        uploaded: (driver?.stats.bytes ?? 0) - before}, [pixels.buffer]);
    }
    postMessage({renderer: driver?.renderer ?? "Software"});
  } catch (e) {
    postMessage({error: String(e.stack || e)});
  }
};
