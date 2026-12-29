// Bare Wasm platform check. The settings probe exercises Skia itself.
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
for (let i = 0; i < 3; i++) {
    const [l,t,r,b,p] = [0,1,2,3,4].map(j => command(i,j));
    cpu.fillStyle = "#" + p.toString(16).padStart(6, "0");
    cpu.fillRect(l, t, r - l, b - t);
}
function check(data) {
    if (data.length !== width * height * 4) throw Error("readback size");
    const words = new DataView(data.buffer, data.byteOffset, data.byteLength);
    for (let y = 0; y < height; y++) {
        const line = y * width;
        for (let x = 0; x < width; x++) {
            const expected = pixel(x, y) * 256 + 255;
            if (words.getUint32((line + x) * 4) !== expected)
                throw Error("pixel mismatch at " + x + "," + y);
        }
    }
}
check(cpu.getImageData(0, 0, width, height).data);
document.title = "canvas-ok 15360 pixels";
