export async function connect(c, memory) {
  const g = c.getContext("webgl2", {
    alpha: false,
    antialias: false,
    depth: false,
    stencil: false,
  });
  if (!g) throw Error("WebGL2 unavailable");
  const ext = g.getExtension("WEBGL_debug_renderer_info");
  const renderer = ext
    ? g.getParameter(ext.UNMASKED_RENDERER_WEBGL)
    : g.getParameter(g.RENDERER);
  const p = g.createProgram();
  for (const [type, file] of [
    [g.VERTEX_SHADER, "quad.vert"],
    [g.FRAGMENT_SHADER, "quad.frag"],
  ]) {
    const s = g.createShader(type);
    g.shaderSource(
      s,
      (await (await fetch(file)).text()).replace(
        "#version 300 es",
        "#version 300 es\n#define RUVIS_WEBGL",
      ),
    );
    g.compileShader(s);
    if (!g.getShaderParameter(s, g.COMPILE_STATUS))
      throw Error(g.getShaderInfoLog(s));
    g.attachShader(p, s);
  }
  g.linkProgram(p);
  if (!g.getProgramParameter(p, g.LINK_STATUS))
    throw Error(g.getProgramInfoLog(p));
  g.useProgram(p);

  g.bindBuffer(g.ARRAY_BUFFER, g.createBuffer());
  g.bufferData(
    g.ARRAY_BUFFER,
    new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]),
    g.STATIC_DRAW,
  );
  g.enableVertexAttribArray(9);
  g.vertexAttribPointer(9, 2, g.FLOAT, false, 0, 0);
  g.bindBuffer(g.ARRAY_BUFFER, g.createBuffer());
  for (let i = 0; i < 9; i++) {
    g.enableVertexAttribArray(i);
    g.vertexAttribPointer(i, 4, g.FLOAT, false, 144, i * 16);
    g.vertexAttribDivisor(i, 1);
  }
  g.enable(g.BLEND);
  g.blendFunc(g.ONE, g.ONE_MINUS_SRC_ALPHA);
  const T = g.TEXTURE_2D,
    bind = (t) => g.bindTexture(T, t);
  function texture(x, y) {
    const t = g.createTexture();
    bind(t);
    g.texStorage2D(T, 1, g.RGBA8, x, y);
    for (const f of [g.TEXTURE_MIN_FILTER, g.TEXTURE_MAG_FILTER])
      g.texParameteri(T, f, g.NEAREST);
    return t;
  }
  const fb = g.createFramebuffer();
  let color, w, h;
  function resize() {
    w = c.width;
    h = c.height;
    g.viewport(0, 0, w, h);
    g.uniform2f(g.getUniformLocation(p, "viewport"), w, -h);
    if (color) g.deleteTexture(color);
    color = texture(w, h);
    g.bindFramebuffer(g.FRAMEBUFFER, fb);
    g.framebufferTexture2D(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0, T, color, 0);
    if (g.checkFramebufferStatus(g.FRAMEBUFFER) !== g.FRAMEBUFFER_COMPLETE)
      throw Error("Incomplete framebuffer");
  }
  resize();
  let atlas,
    stack = [];
  const stats = { calls: 0, instances: 0, uploads: 0, bytes: 0 };
  function draw(ptr, n, tex) {
    bind(tex);
    g.bufferData(
      g.ARRAY_BUFFER,
      new Uint8Array(memory().buffer, ptr, n * 144),
      g.STREAM_DRAW,
    );
    g.drawArraysInstanced(g.TRIANGLE_STRIP, 0, 4, n);
    stats.calls++;
    stats.instances += n;
  }
  const env = {
    clear_box(l, t, r, b, ptr) {
      g.enable(g.SCISSOR_TEST);
      g.scissor(l, t, r - l, b - t);
      g.clearColor(...new Float32Array(memory().buffer, ptr, 4));
      g.clear(g.COLOR_BUFFER_BIT);
      g.disable(g.SCISSOR_TEST);
    },
    batch(ptr, n) {
      draw(ptr, n, atlas);
    },
    resize_atlas(n) {
      if (atlas) g.deleteTexture(atlas);
      atlas = texture(n, n);
    },
    upload_box(x, y, w, h, ptr) {
      bind(atlas);
      g.texSubImage2D(
        T,
        0,
        x,
        y,
        w,
        h,
        g.RGBA,
        g.UNSIGNED_BYTE,
        new Uint8Array(memory().buffer, ptr, w * h * 4),
      );
      stats.uploads++;
      stats.bytes += w * h * 4;
    },
    save_box(l, t, r, b) {
      stack.push(texture(r - l, b - t));
      g.copyTexSubImage2D(T, 0, 0, 0, l, t, r - l, b - t);
    },
    restore_box(ptr) {
      const t = stack.pop();
      draw(ptr, 1, t);
      g.deleteTexture(t);
    },
  };
  env.resize_atlas(1);
  const check = () => {
    let e = g.getError();
    if (e || g.isContextLost()) throw Error("WebGL " + e);
  };
  function present() {
    g.bindFramebuffer(g.DRAW_FRAMEBUFFER, null);
    g.blitFramebuffer(0, 0, w, h, 0, h, w, 0, g.COLOR_BUFFER_BIT, g.NEAREST);
    g.bindFramebuffer(g.DRAW_FRAMEBUFFER, fb);
  }
  check();
  return { env, renderer, present, resize, stats, check };
}
