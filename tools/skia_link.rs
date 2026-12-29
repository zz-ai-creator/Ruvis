// The pinned Skia archive uses the Emscripten SjLj ABI for PNG/JPEG.
// SkParagraph also links C++ throwing code. Use the matching Emscripten
// exception runtime instead of rustc’s native Wasm exception mode.
use std::{
    env, fs,
    process::{Command, exit},
};
fn main() {
    let mut cc = Command::new(env::var_os("EMCC").unwrap_or_else(|| "emcc".into()));
    let mut temporaries = Vec::new();
    for arg in env::args().skip(1) {
        if let Some(rsp) = arg.strip_prefix('@') {
            let new = format!("{rsp}.sjlj");
            let contents = fs::read_to_string(rsp).expect("link response");
            fs::write(
                &new,
                contents.replace("-fwasm-exceptions", "-fexceptions"),
            )
            .unwrap();
            cc.arg(format!("@{new}"));
            temporaries.push(new);
        } else if arg != "-fwasm-exceptions" {
            cc.arg(arg);
        }
    }
    let status = cc.status().expect("emcc");
    for file in temporaries {
        let _ = fs::remove_file(file);
    }
    exit(status.code().unwrap_or(1));
}
