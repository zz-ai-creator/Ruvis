"""Measure the Intel UHD D3D11 triangle setup used by the visual test host.

Run with the Chrome executable and an output .rs path. Requires NumPy and
Playwright. This offline probe does not import Ruvis or use any test frames.
It measures a generic 28-bit normalized reciprocal, not pixel coverage.
"""

import base64
import itertools
import sys
from pathlib import Path

import numpy as np
from playwright.sync_api import sync_playwright

DRAW = r"""({w, h, tris}) => {
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    const gl = canvas.getContext("webgl2", {antialias: false});
    const ext = gl.getExtension("WEBGL_debug_renderer_info");
    const renderer = gl.getParameter(ext.UNMASKED_RENDERER_WEBGL);
    if (!renderer.includes("Intel") || !renderer.includes("Direct3D11") ||
        !renderer.includes("0x00009A60")) {
        throw Error("Different hardware profile: " + renderer);
    }
    const prog = gl.createProgram();
    function shader(type, source) {
        const sh = gl.createShader(type);
        gl.shaderSource(sh, source);
        gl.compileShader(sh);
        if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
            throw Error(gl.getShaderInfoLog(sh));
        }
        gl.attachShader(prog, sh);
    }
    shader(gl.VERTEX_SHADER, `#version 300 es
        layout(location=0) in vec3 v;
        uniform vec2 sz;
        out float a;
        void main() {
            gl_Position = vec4(v.xy * sz - 1., 0., 1.);
            a = v.z;
        }`);
    shader(gl.FRAGMENT_SHADER, `#version 300 es
        precision highp float;
        precision highp int;
        in float a;
        out vec4 color;
        void main() {
            uint u = floatBitsToUint(a);
            color = vec4(u & 255u, (u >> 8u) & 255u,
                         (u >> 16u) & 255u, u >> 24u) / 255.;
        }`);
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(prog));
    gl.useProgram(prog);
    gl.uniform2f(gl.getUniformLocation(prog, "sz"), 2 / w, 2 / h);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
    const data = new Float32Array(tris.flat(2));
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    gl.drawArrays(gl.TRIANGLES, 0, data.length / 3);
    const bytes = new Uint8Array(w * h * 4);
    gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, bytes);
    gl.getExtension("WEBGL_lose_context")?.loseContext();
    return bytes.toBase64();
}"""


def triangles(areas, estimates):
    # A=(0,0), B=(x,1), C=(c,n) with c=x*n-area. The B varying is
    # dot((n,-c)/area, sample). Pick slopes separating adjacent reciprocal
    # codes after the hardware rounds the plane coefficients to binary32.
    samples = []
    n = np.arange(512, 3968) / 256
    for i, area in enumerate(areas):
        x = np.ceil(area / n)
        c = x * n - area
        candidates = (estimates[i] + np.arange(-2, 3))[:, None] / 2**32
        def transitions(v):
            f = np.float32(v * candidates)
            return f[:-1] != f[1:]

        for changed in transitions(n) | transitions(c):
            ids = np.flatnonzero(changed)
            for j in ids[:2].tolist() + ids[-2:].tolist():
                samples.append((i, x[j], c[j], n[j]))
    return np.unique(samples, axis=0)


def measure(page, samples, estimates):
    errors = np.zeros((len(estimates), 5), dtype=int)
    for start in range(0, len(samples), 4096):
        i, x, c, n = samples[start:start + 4096].T
        index = i.astype(int)
        zero, one = np.zeros_like(x), np.ones_like(x)
        vertices = [(zero, zero, zero), (x, one, one), (c, n, zero)]
        tris = np.stack([np.stack(v, 1) for v in vertices], 1)
        positions = np.indices((64, 64)).reshape(2, -1).T[:len(index)] * 16
        tris[:, :, :2] += positions[:, None, :]
        payload = page.evaluate(DRAW, dict(w=1024, h=1024, tris=tris.tolist()))
        image = np.frombuffer(base64.b64decode(payload), dtype="<f4").reshape(1024, 1024)
        y, p = np.where((image > .01) & (image < .99))
        result = image[y, p]
        j = p // 16 * 64 + y // 16
        for k in range(5):
            r = (estimates[index] + k - 2) / 2**32
            predicted = np.float32(np.float32(n * r)[j] * (p % 16 + .5)
                                   - np.float32(c * r)[j] * (y % 16 + .5))
            errors[:, k] += np.bincount(index[j], weights=predicted != result,
                                         minlength=len(estimates)).astype(int)
    # Use the nearest mathematical reciprocal where slopes cannot distinguish codes.
    offset = np.array([0, -1, 1, -2, 2])
    valid = errors[:, 2 + offset] == 0
    assert valid.any(axis=1).all()
    return estimates + offset[valid.argmax(axis=1)]


def coefficients(samples):
    # The normalized reciprocal has a 16-sample periodic error envelope.
    # Minimize maximum error over each interval. A discrete minimax quadratic
    # has four alternating extrema. Solving the four equations gives the
    # lower bound for that subset. The strongest bound gives the minimizer.
    t = np.arange(-8, 8)
    basis = np.stack([np.ones(16), t, t*t], 1)
    subsets = np.array(list(itertools.combinations(range(16), 4)))
    systems = np.empty((len(subsets), 4, 4))
    systems[:, :, :3] = basis[subsets]
    systems[:, :, 3] = [1, -1, 1, -1]
    inverses = np.linalg.inv(systems)
    result = []
    for row in samples.reshape(-1, 16):
        rhs = (row - row[8])[subsets]
        solutions = np.einsum("ijk,ik->ij", inverses, rhs)
        best = solutions[np.abs(solutions[:, 3]).argmax(), :3].copy()
        best[0] += row[8]
        result.append(best)
    table = np.rint(np.array(result) * 65536).astype("int64")
    assert np.array_equal(np.rint(table @ basis.T / 65536).ravel(), samples)
    return table


def main(chrome, output):
    areas = 16 + np.arange(4096) / 256
    estimates = np.rint(2**32 / areas).astype(np.int64)
    probes = triangles(areas, estimates)
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=chrome,
                                     args=["--enable-gpu", "--use-angle=d3d11"])
        print(browser.version, len(probes), "triangles")
        measured = measure(browser.new_page(), probes, estimates)
        browser.close()
    rows = coefficients(measured)
    lines = [
        "// Generated by tools/canvas/reciprocal.py from independent WebGL2 weight planes.",
        "// Quadratic coefficients for a normalized reciprocal, Q16 in units of 2^-28.",
        "pub(super) const COEFFICIENTS: [[i64; 3]; 256] = [",
    ]
    for x, y, z in rows:
        lines.append(f"    [{x}, {y}, {z}],")
    lines.append("];")
    Path(output).write_bytes(("\n".join(lines) + "\n").encode())


if __name__ == "__main__":
    main(*sys.argv[1:])
