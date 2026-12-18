// The runner embeds the probe and production shader sources before launch.
const { command, pixel } = new WebAssembly.Instance(new WebAssembly.Module(
    Uint8Array.from(atob(WASM), c => c.charCodeAt(0)))).exports;
const width = 160, height = 96;
function canvas() {
    const c = document.createElement("canvas");
    c.width = width;
    c.height = height;
    document.body.append(c);
    return c;
}
const cpu = canvas().getContext("2d");
const image = cpu.createImageData(width, height);
for (let i = 0; i < width * height; i++) {
    const p = pixel(i % width, Math.floor(i / width));
    image.data.set([p >> 16, p >> 8 & 255, p & 255, 255], i * 4);
}
cpu.putImageData(image, 0, 0);
function check(data, flip) {
    for (let i = 0; i < data.length; i++) {
        const j = flip ? (height - 1 - Math.floor(i / 640)) * 640 + i % 640 : i;
        if (data[i] !== image.data[j]) throw Error("channel mismatch: " + i);
    }
}
check(cpu.getImageData(0, 0, width, height).data, false);
document.title = "canvas-ok";
const gl = canvas().getContext("webgl2", {antialias:false, preserveDrawingBuffer:true});
if (!gl) throw Error("WebGL2 unavailable");
const program = gl.createProgram();
for (const [type, source] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, FRAG]]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(shader));
    gl.attachShader(program, shader);
}
gl.linkProgram(program);
if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(program));
gl.useProgram(program);
gl.disable(gl.DITHER);
gl.uniform2f(gl.getUniformLocation(program, "viewport"), width, height);
for (let i = 0; i < 3; i++) {
    const box = [0,1,2,3].map(j => command(i,j));
    const p = command(i,4);
    for (const loc of [0,1]) gl.vertexAttrib4fv(loc, box);
    for (const loc of [2,3]) gl.vertexAttrib4f(loc,(p>>16)/255,(p>>8&255)/255,(p&255)/255,1);
    gl.vertexAttrib4f(4,0,0,1,0);
    gl.vertexAttrib4f(7,0,1,0,0);
    gl.drawArrays(gl.TRIANGLE_STRIP,0,4);
}
const data = new Uint8Array(image.data.length);
gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,data);
if (gl.getError() !== gl.NO_ERROR) throw Error("WebGL draw failed");
check(data,true);
const ext = gl.getExtension("WEBGL_debug_renderer_info");
document.title += " webgl2-ok 15360 pixels " + gl.getParameter(ext ? ext.UNMASKED_RENDERER_WEBGL : gl.RENDERER);
