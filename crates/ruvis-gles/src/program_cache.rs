//! Program binaries are driver-private. Only use an application-owned directory.
use super::*;
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Write},
    path::PathBuf,
    sync::{LazyLock, Mutex},
};
const LIMIT: usize = 16 * 1024 * 1024;
type Entry = (u64, Arc<gl::ProgramBinary>);
static MEMORY: LazyLock<Mutex<Vec<Entry>>> = LazyLock::new(Default::default);
pub(super) fn trim() {
    if let Ok(mut entries) = MEMORY.lock() {
        entries.clear();
    }
}
fn hash(v: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}
fn remember(id: u64, bytes: Arc<gl::ProgramBinary>) {
    if let Ok(mut entries) = MEMORY.lock() {
        entries.retain(|e| e.0 != id);
        let mut used = entries.iter().map(|e| e.1.buffer.len() + 20).sum::<usize>();
        while used + bytes.buffer.len() + 20 > LIMIT && !entries.is_empty() {
            used -= entries.remove(0).1.buffer.len() + 20;
        }
        entries.push((id, bytes));
    }
}
fn decode(id: u64, bytes: &[u8]) -> Option<gl::ProgramBinary> {
    if bytes.len() <= 20
        || bytes.len() > LIMIT
        || bytes[..8] != id.to_le_bytes()
        || bytes[8..16] != hash(&bytes[16..]).to_le_bytes()
    {
        return None;
    }
    Some(gl::ProgramBinary {
        format: u32::from_le_bytes(bytes[16..20].try_into().ok()?),
        buffer: bytes[20..].to_vec(),
    })
}
fn encode(id: u64, b: &gl::ProgramBinary) -> Vec<u8> {
    let mut v = id.to_le_bytes().to_vec();
    v.extend([0; 8]);
    v.extend(b.format.to_le_bytes());
    v.extend_from_slice(&b.buffer);
    let check = hash(&v[16..]);
    v[8..16].copy_from_slice(&check.to_le_bytes());
    v
}
pub(super) struct Pending {
    program: gl::NativeProgram,
    store: Option<(u64, Option<PathBuf>)>,
}

pub(super) struct Cache {
    namespace: u64,
    dir: Option<PathBuf>,
    pub memory_hits: usize,
    pub hits: usize,
    pub links: usize,
    enabled: bool,
}
impl Cache {
    pub fn new(g: &gl::Context, renderer: &str, adapter: Option<u64>) -> Self {
        // SAFETY: the driver has made its ES3 context current.
        let (vendor, version, lang, enabled) = unsafe {
            (
                g.get_parameter_string(gl::VENDOR),
                g.get_parameter_string(gl::VERSION),
                g.get_parameter_string(gl::SHADING_LANGUAGE_VERSION),
                g.get_parameter_i32(gl::NUM_PROGRAM_BINARY_FORMATS) > 0,
            )
        };
        Self {
            namespace: hash((
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH,
                renderer,
                vendor,
                version,
                lang,
                adapter,
            )),
            dir: std::env::var_os("RUVIS_PROGRAM_CACHE")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute()),
            memory_hits: 0,
            hits: 0,
            links: 0,
            enabled,
        }
    }
    pub fn link(
        &mut self,
        g: &gl::Context,
        vert: &str,
        frag: &str,
    ) -> Result<gl::NativeProgram, String> {
        let mut trace = StartupTrace::start();
        let pending = self.begin(g, vert, frag)?;
        trace.mark("program-submit");
        self.finish(g, pending)
    }

    // Only batch startup programs whose context is discarded on any error.
    pub fn begin(&mut self, g: &gl::Context, vert: &str, frag: &str) -> Result<Pending, String> {
        let id = hash((self.namespace, vert, frag));
        let path = || {
            self.dir
                .as_ref()
                .map(|p| p.join(format!("ruvis-{id:016x}.bin")))
        };
        if self.enabled {
            let resident = MEMORY.lock().ok().and_then(|mut m| {
                let i = m.iter().rposition(|e| e.0 == id)?;
                m[i..].rotate_left(1);
                Some(m.last()?.1.clone())
            });
            let hit = resident.is_some();
            let cached = resident.or_else(|| {
                let path = path();
                let mut data = Vec::new();
                fs::File::open(path.as_ref()?)
                    .ok()?
                    .take((LIMIT + 1) as u64)
                    .read_to_end(&mut data)
                    .ok()?;
                let binary = decode(id, &data);
                if binary.is_none() {
                    let _ = fs::remove_file(path.as_ref()?);
                }
                binary.map(Arc::new)
            });
            if let Some(binary) = cached {
                // SAFETY: validated length and identity. ES checks driver compatibility.
                unsafe {
                    let p = g.create_program()?;
                    g.program_binary(p, &binary);
                    if g.get_program_link_status(p) {
                        self.hits += 1;
                        if hit {
                            self.memory_hits += 1;
                        } else {
                            remember(id, binary);
                        }
                        return Ok(Pending {
                            program: p,
                            store: None,
                        });
                    }
                    g.delete_program(p);
                    let _ = g.get_error();
                }
                // A driver rejection must not poison later contexts, even if
                // compilation fails or no replacement binary is available.
                if let Ok(mut entries) = MEMORY.lock() {
                    entries.retain(|e| e.0 != id);
                }
                if let Some(file) = path() {
                    let _ = fs::remove_file(file);
                }
            }
        }
        self.links += 1;
        let p = link_program(g, vert, frag, self.enabled)?;
        Ok(Pending {
            program: p,
            store: Some((id, path())),
        })
    }

    pub fn finish(&self, g: &gl::Context, pending: Pending) -> Result<gl::NativeProgram, String> {
        let p = pending.program;
        let Some((id, path)) = pending.store else {
            return Ok(p);
        };
        let mut trace = StartupTrace::start();
        // SAFETY: begin submitted this link on the same current context.
        unsafe {
            if !g.get_program_link_status(p) {
                let log = g.get_program_info_log(p);
                g.delete_program(p);
                return Err(log);
            }
        }
        trace.mark("program-wait");
        // SAFETY: p was linked in the current context and is still live.
        if self.enabled
            && let Some(binary) = unsafe { g.get_program_binary(p) }
            && !binary.buffer.is_empty()
            && binary.buffer.len() <= LIMIT - 20
        {
            trace.mark("program-export");
            if let Some(path) = path
                && let Some(dir) = path.parent()
                && fs::create_dir_all(dir).is_ok()
            {
                let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
                if let Ok(mut f) = fs::File::create_new(&tmp) {
                    let done = f.write_all(&encode(id, &binary)).is_ok();
                    drop(f);
                    if !done || fs::rename(&tmp, &path).is_err() {
                        let _ = fs::remove_file(tmp);
                    }
                }
            }
            remember(id, Arc::new(binary));
            trace.mark("program-store");
        }
        Ok(p)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn binary_identity_and_corruption() {
        let mut b = encode(
            2,
            &gl::ProgramBinary {
                format: 3,
                buffer: vec![4, 5],
            },
        );
        assert_eq!(decode(2, &b).unwrap().buffer, [4, 5]);
        assert!(decode(3, &b).is_none());
        for i in 0..b.len() {
            assert!(decode(2, &b[..i]).is_none())
        }
        b[20] ^= 1;
        assert!(decode(2, &b).is_none());
    }
}
