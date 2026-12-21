pub const SIDE: i32 = 2048;
pub type Instance = [[f32; 4]; 9];
#[link(wasm_import_module = "env")]
unsafe extern "C" {
    fn clear_box(l: i32, t: i32, r: i32, b: i32, c: *const f32);
    fn batch(p: *const Instance, n: usize);
    fn resize_atlas(n: i32);
    fn upload_box(x: i32, y: i32, w: i32, h: i32, p: *const u8);
    fn save_box(l: i32, t: i32, r: i32, b: i32);
    fn restore_box(q: *const Instance);
    fn retain_box(l: i32, t: i32, r: i32, b: i32);
    fn reuse_box(q: *const Instance) -> bool;
    fn scratch_limit(bytes: usize);
    fn scratch_bytes() -> usize;
}
pub struct Driver {
    pending: Vec<Instance>,
    pub calls: usize,
}
impl Driver {
    pub fn offscreen(_: Option<u64>) -> Result<Self, String> {
        Ok(Self {
            pending: vec![],
            calls: 0,
        })
    }
    pub fn begin(&mut self, _: [i32; 2]) -> Result<(), String> {
        self.calls = 0;
        Ok(())
    }
    pub fn clear(&mut self, [l, t, r, b]: [i32; 4], c: [f32; 4]) {
        self.flush();
        unsafe { clear_box(l, t, r, b, c.as_ptr()) }
    }
    pub fn add(&mut self, q: Instance) {
        if self.pending.first().is_some_and(|first| {
            matches!(q[7][0], 24. | 26.) != matches!(first[7][0], 24. | 26.)
                || (q[7][0] >= 10.) != (first[7][0] >= 10.)
                || (q[7][0] == 8.) != (first[7][0] == 8.)
        }) {
            self.flush();
        }
        if q[7][0] == 14. || self.pending.first().is_some_and(|q| q[7][0] == 14.) {
            self.flush();
        }
        self.pending.push(q)
    }
    pub fn flush(&mut self) {
        if !self.pending.is_empty() {
            unsafe { batch(self.pending.as_ptr(), self.pending.len()) };
            self.calls += 1;
            self.pending.clear()
        }
    }
    pub fn reset_atlas(&mut self, n: i32) {
        self.flush();
        unsafe { resize_atlas(n) }
    }
    pub fn upload(&mut self, [x, y]: [i32; 2], [w, h]: [i32; 2], p: &[u8]) -> Result<(), String> {
        if w <= 0
            || h <= 0
            || (w as usize)
                .checked_mul(h as usize)
                .and_then(|v| v.checked_mul(4))
                != Some(p.len())
        {
            return Err("Invalid upload".into());
        }
        unsafe { upload_box(x, y, w, h, p.as_ptr()) };
        Ok(())
    }
    pub fn remember_box(&mut self, [l, t, r, b]: [i32; 4]) -> Result<(), String> {
        self.flush();
        unsafe { retain_box(l, t, r, b) };
        Ok(())
    }
    pub fn reuse_box(&mut self, q: Instance) -> bool {
        self.flush();
        unsafe { reuse_box(&q) }
    }
    pub fn scratch_limit(&mut self, bytes: usize) {
        unsafe { scratch_limit(bytes) }
    }
    pub fn scratch_bytes(&self) -> usize {
        unsafe { scratch_bytes() }
    }
    pub fn save(&mut self, [l, t, r, b]: [i32; 4]) -> Result<(), String> {
        self.flush();
        unsafe { save_box(l, t, r, b) };
        Ok(())
    }
    pub fn restore(&mut self, q: Instance) {
        self.flush();
        unsafe { restore_box(&q) }
    }
}

impl Driver {
    pub fn canvas(&mut self, q: Instance) -> Result<(), String> {
        self.flush();
        self.add(q);
        self.flush();
        Ok(())
    }
}
