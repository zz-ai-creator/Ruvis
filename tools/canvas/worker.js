import { loadExample } from "./runtime.js";

onmessage = async ({data: {canvas, cases, drawing, width, height, scale, rgba}}) => {
  try {
    const api = await loadExample(canvas);
    const ctx = canvas.getContext("2d");
    const font = new Uint8Array(await (await fetch("InterVariable.ttf")).arrayBuffer());
    const ptr = api.font_buffer(font.byteLength);
    new Uint8Array(api.memory.buffer, ptr, font.byteLength).set(font);
    api.configure(width,height,scale,rgba);
    for (const [name, commands] of Object.entries(cases)) {
      api.command(drawing ? 24 : 0);
      for (const command of commands) api.command(...command);
      const ptr = api.frame();
      if (!ptr) throw Error("Empty frame " + name);
      let pixels = new Uint8ClampedArray(api.memory.buffer, ptr, canvas.width * canvas.height * 4).slice();
      if (!rgba) {
        for (let i = 0; i < pixels.length; i += 4) {
          [pixels[i], pixels[i+2]] = [pixels[i+2], pixels[i]];
          pixels[i+3] = 255;
        }
        ctx.putImageData(new ImageData(pixels, canvas.width, canvas.height), 0, 0);
      } else {
        // Convert premultiplied RGBA8 once for browser readback.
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
      postMessage({name, pixels, width}, [pixels.buffer]);
    }
    postMessage({renderer: "Skia CPU"});
  } catch (e) {
    postMessage({error: String(e.stack || e)});
  }
};
