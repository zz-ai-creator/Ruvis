export async function connect(c, memory, { alpha = false } = {}) {
  const g = c.getContext("webgl2", {
    alpha,
    antialias: false,
    depth: false,
    stencil: false,
  });
  if (!g) throw Error("WebGL2 unavailable");
  const ext = g.getExtension("WEBGL_debug_renderer_info");
  const renderer = ext
    ? g.getParameter(ext.UNMASKED_RENDERER_WEBGL)
    : g.getParameter(g.RENDERER);
  const sources = await Promise.all(["quad.vert", "quad.frag"].map(async file =>
    (await fetch(file)).text()));
  const parallel = g.getExtension("KHR_parallel_shader_compile");
  function link(defines, pending = false) {
    const p = g.createProgram();
    for (const [i, type] of [g.VERTEX_SHADER, g.FRAGMENT_SHADER].entries()) {
      const shader = g.createShader(type);
      g.shaderSource(shader, sources[i].replace("#version 300 es",
        "#version 300 es\n#define RUVIS_WEBGL\n" + defines));
      g.compileShader(shader);
      if (!pending && !g.getShaderParameter(shader, g.COMPILE_STATUS))
        throw Error(g.getShaderInfoLog(shader));
      g.attachShader(p, shader);
      g.deleteShader(shader);
    }
    g.linkProgram(p);
    if (!pending && !g.getProgramParameter(p, g.LINK_STATUS))
      throw Error(g.getProgramInfoLog(p));
    return p;
  }
  const p = link("");
  let canvasProgram, effectsProgram, pathsProgram, detailProgram, warming;
  async function prewarm() {
    if (effectsProgram) return;
    if (warming) return warming;
    warming = (async () => {
      const program = link("#define RUVIS_EFFECTS\n", true);
      try {
        while (parallel && !g.getProgramParameter(program, parallel.COMPLETION_STATUS_KHR)) {
          if (g.isContextLost()) throw Error("Context lost");
          await new Promise(resolve => setTimeout(resolve, 4));
        }
        if (!g.getProgramParameter(program, g.LINK_STATUS))
          throw Error(g.getProgramInfoLog(program));
        if (!effectsProgram) effectsProgram = program;
      } finally {
        if (effectsProgram !== program) g.deleteProgram(program);
      }
    })();
    try { await warming; } finally { warming = undefined; }
  }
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
  const pool = [];
  let cached, limit=32000000, idle=0;
  function evict() {
    if (cached) g.deleteTexture(cached.tex);
    cached=undefined;
  }
  function trim() {
    evict();
    for (const slot of pool.splice(stack.length)) g.deleteTexture(slot.tex);
    idle=0;
  }
  const stats = { calls: 0, instances: 0, uploads: 0, bytes: 0 };
  function draw(ptr, n, tex) {
    const isolated = n === 1 && new Float32Array(memory().buffer, ptr + 112, 1)[0] === 9;
    if (isolated) {
      canvasProgram ??= link("#define RUVIS_CANVAS\n");
      g.useProgram(canvasProgram);
      g.uniform2f(g.getUniformLocation(canvasProgram, "viewport"), w, -h);
    }
    bind(tex);
    g.bufferData(
      g.ARRAY_BUFFER,
      new Uint8Array(memory().buffer, ptr, n * 144),
      g.STREAM_DRAW,
    );
    const op = new Float32Array(memory().buffer, ptr + 112, 1)[0];
    if (op === 8) {
      pathsProgram ??= link("#define RUVIS_PATHS\n");
      g.useProgram(pathsProgram);
      g.uniform2f(g.getUniformLocation(pathsProgram, "viewport"), w, -h);
    }
    if (op === 24 || op === 26) {
      detailProgram ??= link("#define RUVIS_DETAIL\n");
      g.useProgram(detailProgram);
      g.uniform2f(g.getUniformLocation(detailProgram, "viewport"), w, -h);
    } else if (op >= 10) {
      effectsProgram ??= link("#define RUVIS_EFFECTS\n");
      g.useProgram(effectsProgram);
      g.uniform2f(g.getUniformLocation(effectsProgram, "viewport"), w, -h);
    }
    if (op === 20) {
      g.blendColor(0,0,0,new Float32Array(memory().buffer, ptr+116, 1)[0]);
      g.blendFunc(g.ONE_MINUS_CONSTANT_ALPHA, g.CONSTANT_ALPHA);
    }
    if (op === 19) g.blendFunc(g.ONE, g.ZERO);
    if (op === 25) g.blendFunc(g.ONE,g.ONE_MINUS_SRC_COLOR);
    if (op === 10) g.blendFunc(g.ONE_MINUS_DST_ALPHA, g.ONE);
    if (op === 14) {
      const composite = new Float32Array(memory().buffer, ptr+104, 1)[0];
      if (composite === 1) g.blendFunc(g.ONE, g.ONE_MINUS_SRC_ALPHA);
      else if (composite === 2) g.blendFunc(g.ONE_MINUS_DST_ALPHA, g.ZERO);
      else if (composite === 3) g.blendFunc(g.ONE_MINUS_DST_ALPHA, g.ONE_MINUS_SRC_ALPHA);
      else g.blendFunc(g.ZERO, g.SRC_ALPHA);
    }
    if (op === 23) g.blendFunc(g.DST_ALPHA, g.ZERO);
    g.drawArraysInstanced(g.TRIANGLE_STRIP, 0, 4, n);
    if (op === 25 || op === 23 || op === 20 || op === 19 || op === 10 || op === 14) g.blendFunc(g.ONE, g.ONE_MINUS_SRC_ALPHA);
    if (isolated || op === 8 || op >= 10) g.useProgram(p);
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
    scratch_bytes() {
      return 4*pool.reduce((n,p)=>n+p.w*p.h,cached?cached.w*cached.h:0);
    },
    scratch_limit(bytes) {
      limit=Math.min(32000000, Math.floor((bytes>>>0)/4));
      stack.length=0;
      if (++idle>=120 || env.scratch_bytes()>limit*4) trim();
    },
    retain_box(l,t,r,b) {
      evict();
      env.save_box(l,t,r,b);
      stack.pop();
      cached=pool.splice(stack.length,1)[0];
    },
    reuse_box(ptr) {
      if (!cached) return false;
      draw(ptr,1,cached.tex);
      return true;
    },
    save_box(l, t, r, b) {
      idle=0;
      const w=r-l,h=b-t,i=stack.length;
      let slot=pool[i];
      if (!slot || slot.w<w || slot.h<h) {
        const used=pool.slice(0,i).reduce((n,p)=>n+p.w*p.h,w*h);
        if (cached && used+cached.w*cached.h>limit) evict();
        if (used>limit)
          throw Error("Backdrop budget exceeded");
        for (const p of pool.splice(i)) g.deleteTexture(p.tex);
        pool.push(slot={tex:texture(w,h),w,h});
      }
      bind(slot.tex);
      stack.push(slot.tex);
      g.copyTexSubImage2D(T, 0, 0, 0, l, t, r - l, b - t);
    },
    restore_box(ptr) {
      const t = stack.pop();
      draw(ptr, 1, t);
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
  // Explicit diagnostic/export path. Never read the default framebuffer.
  async function readback() {
    const buffer = g.createBuffer();
    const pixels = new Uint8Array(w * h * 4);
    let fence;
    try {
      g.bindBuffer(g.PIXEL_PACK_BUFFER, buffer);
      g.bufferData(g.PIXEL_PACK_BUFFER, pixels.length, g.STREAM_READ);
      g.readPixels(0, 0, w, h, g.RGBA, g.UNSIGNED_BYTE, 0);
      g.bindBuffer(g.PIXEL_PACK_BUFFER, null);
      fence = g.fenceSync(g.SYNC_GPU_COMMANDS_COMPLETE, 0);
      g.flush();
      for (;;) {
        await new Promise(resolve => setTimeout(resolve, 1));
        const status = g.clientWaitSync(fence, 0, 0);
        if (status === g.WAIT_FAILED || g.isContextLost()) throw Error("Readback failed");
        if (status !== g.TIMEOUT_EXPIRED) break;
      }
      g.bindBuffer(g.PIXEL_PACK_BUFFER, buffer);
      g.getBufferSubData(g.PIXEL_PACK_BUFFER, 0, pixels);
      check();
      return pixels;
    } finally {
      g.bindBuffer(g.PIXEL_PACK_BUFFER, null);
      if (fence) g.deleteSync(fence);
      g.deleteBuffer(buffer);
    }
  }
  return { env, renderer, present, resize, stats, check, readback, trim, prewarm };
}
