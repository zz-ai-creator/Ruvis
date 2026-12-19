import { connect } from "./webgl.js";

onmessage = async ({data: {canvas, gpu, cases}}) => {
  try {
    let api;
    const driver = gpu ? await connect(canvas, () => api.memory) : null;
    const ctx = gpu ? null : canvas.getContext("2d");
    const bytes = await (await fetch(gpu ? "webgl2.wasm" : "ui.wasm")).arrayBuffer();
    api = (await WebAssembly.instantiate(bytes, {env: driver?.env ?? {}})).instance.exports;
    const font = new Uint8Array(await (await fetch("InterVariable.ttf")).arrayBuffer());
    const ptr = api.font_buffer(font.byteLength);
    new Uint8Array(api.memory.buffer, ptr, font.byteLength).set(font);
    api.start();
    for (const [name, commands] of Object.entries(cases)) {
      api.command(0);
      for (const command of commands) api.command(...command);
      const before = driver?.stats.bytes ?? 0;
      const result = api.frame();
      let pixels;
      if (driver) {
        driver.present();
        pixels = await driver.readback();
      } else {
        pixels = new Uint8ClampedArray(api.memory.buffer, result, canvas.width * canvas.height * 4).slice();
        for (let i = 0; i < pixels.length; i += 4) {
          [pixels[i], pixels[i+2]] = [pixels[i+2], pixels[i]];
          pixels[i+3] = 255;
        }
        ctx.putImageData(new ImageData(pixels, canvas.width, canvas.height), 0, 0);
      }
      postMessage({name, pixels, paths: gpu ? result : 0,
        uploaded: (driver?.stats.bytes ?? 0) - before}, [pixels.buffer]);
    }
    postMessage({renderer: driver?.renderer ?? "Software"});
  } catch (e) {
    postMessage({error: String(e.stack || e)});
  }
};
