import { connect } from "./webgl.js";
let canvas = document.querySelector("canvas");
const input = document.querySelector("textarea");
const output = document.querySelector("output");
const options = new URLSearchParams(location.search);
const encoder = new TextEncoder(),
  decoder = new TextDecoder();
let api,
  gpu,
  composing = false,
  echo = null,
  reason = "";
function replaceCanvas() {
  const next = canvas.cloneNode();
  canvas.replaceWith(next);
  canvas = next;
}
if (options.has("gpu")) {
  try {
    gpu = await connect(canvas, () => api.memory);
  } catch (error) {
    reason = String(error);
    replaceCanvas();
  }
}
const binary = await (
  await fetch(gpu ? "webgl2.wasm" : "ui.wasm")
).arrayBuffer();
api = (await WebAssembly.instantiate(binary, { env: gpu?.env ?? {} })).instance
  .exports;
const font = new Uint8Array(
  await (await fetch("InterVariable.ttf")).arrayBuffer(),
);
function transfer(bytes) {
  const ptr = api.reserve(bytes.length);
  new Uint8Array(api.memory.buffer, ptr, bytes.length).set(bytes);
}
function read(k) {
  const len = api.query(k);
  return decoder.decode(
    new Uint8Array(api.memory.buffer, api.reserve(len), len),
  );
}
function software() {
  const { width: w, height: h } = canvas;
  const ctx = canvas.getContext("2d");
  const image = ctx.createImageData(w, h);
  const pixels = new Uint32Array(api.memory.buffer, api.pixels(), w * h);
  for (let i = 0; i < pixels.length; i++) {
    const p = pixels[i];
    image.data[4 * i] = (p >> 16) & 255;
    image.data[4 * i + 1] = (p >> 8) & 255;
    image.data[4 * i + 2] = p & 255;
    image.data[4 * i + 3] = 255;
  }
  ctx.putImageData(image, 0, 0);
}
function fallback(error) {
  if (!gpu) return;
  reason = String(error);
  gpu = null;
  replaceCanvas();
  bind();
  send(11);
}
function send(k = 1, x = 0, y = 0, d = 0) {
  let changed;
  try {
    changed = api.frame(performance.now(), k, x, y, d);
    if (changed < 0) throw Error("Unsupported GPU frame");
    if (changed && gpu) {
      gpu.present();
      gpu.check();
    }
  } catch (error) {
    if (!gpu) throw error;
    return fallback(error);
  }
  if (!changed && !k) return;
  if (changed && !gpu) software();
  output.value = gpu ? "WebGL2 · " + gpu.renderer : "Software " + reason;
  if (api.query(0)) {
    positionIME();
    if (k === 2 || k === 5) input.focus({ preventScroll: true });
  } else if (k === 2 || k === 5) canvas.focus({ preventScroll: true });
}
// caret_area uses backing pixels. DOM fixed positions already use viewport
// CSS pixels, including page zoom. Never multiply by devicePixelRatio again.
function positionIME() {
  const height = api.query(3);
  if (!height) return;
  const b = canvas.getBoundingClientRect();
  const line = Math.max(1, (height * b.height) / canvas.height);
  input.style.left = b.left + (api.query(1) * b.width) / canvas.width + "px";
  input.style.top = b.top + (api.query(2) * b.height) / canvas.height + "px";
  input.style.height = input.style.lineHeight = line + "px";
  input.style.fontSize = line * 0.8 + "px";
}
window.addEventListener("scroll", positionIME, true);
window.visualViewport?.addEventListener("resize", positionIME);
window.visualViewport?.addEventListener("scroll", positionIME);
input.addEventListener("selectionchange", () => {
  if (composing && input.value) edit(2, input.value, false, input.selectionEnd);
});
function edit(code, text = "", extend = false, caret = text.length) {
  transfer(encoder.encode(text));
  api.edit(code, extend, caret);
  send();
}
function cancel() {
  if (composing) edit(3);
  composing = false;
  input.value = "";
  echo = null;
}
function bind() {
  canvas.addEventListener("webglcontextlost", (e) => {
    e.preventDefault();
    fallback("Context lost");
  });
  for (const [event, k] of Object.entries({
    pointerdown: 2,
    pointerup: 3,
    pointercancel: 7,
    pointermove: 8,
    wheel: 4,
  })) {
    canvas.addEventListener(
      event,
      (e) => {
        e.preventDefault();
        if (k === 2) {
          cancel();
          canvas.setPointerCapture(e.pointerId);
        }
        const b = canvas.getBoundingClientRect();
        send(
          k,
          ((e.clientX - b.left) * canvas.width) / b.width,
          ((e.clientY - b.top) * canvas.height) / b.height,
          k === 8 ? e.buttons & 1 : e.deltaY || 0,
        );
      },
      { passive: false },
    );
  }
  canvas.onkeydown = key;
}
function key(e) {
  if (composing || e.isComposing || e.keyCode === 229) return;
  echo = null;
  const field = api.query(0),
    shortcut = e.ctrlKey || e.metaKey;
  if (e.key === "Tab") {
    e.preventDefault();
    send(5, 0, 0, +e.shiftKey);
    return;
  }
  if (!field) {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      send(6);
    }
    return;
  }
  const code = shortcut
    ? { a: 10, z: e.shiftKey ? 14 : 13, y: 14 }[e.key.toLowerCase()]
    : {
        ArrowLeft: 4,
        ArrowRight: 5,
        ArrowUp: 6,
        ArrowDown: 7,
        Home: 8,
        End: 9,
        Backspace: 11,
        Delete: 12,
      }[e.key];
  if (typeof code === "number") {
    e.preventDefault();
    edit(code, "", e.shiftKey);
  }
  if (e.key === "Enter") {
    e.preventDefault();
    if (field === 2) edit(1, "\n");
  }
}
input.onkeydown = key;
input.addEventListener("compositionstart", () => {
  composing = true;
  echo = null;
});
input.addEventListener("compositionupdate", (e) => {
  if (composing) edit(2, e.data);
});
input.addEventListener("compositionend", (e) => {
  if (!composing) return;
  composing = false;
  echo = e.data;
  edit(e.data ? 1 : 3, e.data);
  input.value = "";
  setTimeout(() => (echo = null), 0);
});
input.onbeforeinput = (e) => {
  if (composing || e.isComposing) return;
  const code = {
    deleteContentBackward: 11,
    deleteContentForward: 12,
    historyUndo: 13,
    historyRedo: 14,
  }[e.inputType];
  if (typeof code === "number" && e.cancelable) {
    e.preventDefault();
    edit(code);
  }
};
input.oninput = (e) => {
  if (composing) {
    edit(2, input.value || e.data || "", false, input.selectionEnd);
    return;
  }
  const value = e.data ?? input.value;
  input.value = "";
  if (value && value !== echo) edit(0, value);
  echo = null;
};
input.onblur = cancel;
input.oncopy = input.oncut = (e) => {
  if (composing || !e.clipboardData) return;
  const selected = read(4);
  e.preventDefault();
  if (selected) {
    e.clipboardData.setData("text/plain", selected);
    if (e.type === "cut") edit(16);
  }
};
input.onpaste = (e) => {
  e.preventDefault();
  if (!composing && e.clipboardData)
    edit(15, e.clipboardData.getData("text/plain"));
};
function start(family = "", extra = new Uint8Array()) {
  const name = encoder.encode(family);
  const data = new Uint8Array(font.length + name.length + extra.length);
  data.set(font);
  data.set(name, font.length);
  data.set(extra, font.length + name.length);
  transfer(data);
  api.start(canvas.width, canvas.height, !!gpu, font.length, name.length);
  send();
}
document.querySelector("#reload").onclick = async () => {
  const file = document.querySelector("#font").files[0];
  const name = document.querySelector("#family").value.trim();
  if (file && name) {
    start(name, new Uint8Array(await file.arrayBuffer()));
    document.querySelector("#reload").dataset.ready = "true";
  }
};
bind();
start();
function resize() {
  const width = Math.max(720, Math.round(canvas.getBoundingClientRect().width));
  const height = Math.max(566, Math.round((width * 566) / 880));
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
    gpu?.resize();
    send(10, width, height);
  } else send();
}
window.addEventListener("resize", resize);
if (!options.has("test")) resize();
if (options.has("test"))
  window.probe = {
    startupMs: performance.now(),
    api,
    send,
    read,
    resize,
    get stats() {
      return gpu?.stats;
    },
  };
requestAnimationFrame(function loop() {
  send(0);
  if (document.activeElement === input) positionIME();
  requestAnimationFrame(loop);
});
