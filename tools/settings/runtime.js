// Keep the example and its matching Emscripten runtime on the same thread.
export async function loadExample(canvas) {
  const {default: create} = await import("./ui.mjs");
  const mod = await create({
    canvas,
    locateFile: name => new URL(name.endsWith(".wasm") ? "ui.wasm" : name, import.meta.url).href,
  });
  // Memory growth invalidates typed arrays. Resolve the heap after each call.
  const api = {get memory() {return mod.HEAPU8;}};
  for (const [name, fn] of Object.entries(mod)) {
    if (name.startsWith("_") && typeof fn === "function") api[name.slice(1)] = fn;
  }
  return api;
}

// Opaque Ruvis scene frames are XRGB words. Check the complete transfer,
// including the alpha byte that the Canvas2D host supplies for presentation.
export function checkFrame(ctx, api, ptr) {
  if (!ptr) throw Error("Empty scene frame");
  const {width, height} = ctx.canvas;
  const words = new Uint32Array(api.memory.buffer, ptr, width * height);
  const image = ctx.createImageData(width, height);
  for (let i = 0; i < words.length; i++) {
    const p = words[i];
    image.data[4*i] = (p >> 16) & 255;
    image.data[4*i+1] = (p >> 8) & 255;
    image.data[4*i+2] = p & 255;
    image.data[4*i+3] = 255;
  }
  ctx.putImageData(image, 0, 0);
  const actual = ctx.getImageData(0, 0, width, height).data;
  let different = 0;
  for (let i = 0; i < words.length; i++) {
    const value = (actual[4*i] << 16) | (actual[4*i+1] << 8) | actual[4*i+2];
    if ((words[i] & 0xffffff) !== value || actual[4*i+3] !== 255) different++;
  }
  return different;
}
