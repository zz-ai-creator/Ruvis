//! Contexts and surfaces stay on the owning thread. Libraries outlive their function pointers.
#[cfg(unix)]
use libloading::Library;
#[cfg(windows)]
use libloading::os::windows::Library;
#[cfg(windows)]
const PLATFORM: i32 = 0x3208; // D3D11
#[cfg(target_os = "linux")]
const PLATFORM: i32 = 0x3450; // Vulkan
#[cfg(target_os = "macos")]
const PLATFORM: i32 = 0x3489; // Metal

use std::{
    cell::RefCell,
    ffi::{CString, c_void},
    ptr::null_mut,
    rc::{Rc, Weak},
    sync::{Arc, Mutex},
};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
type Handle = *mut c_void;
type Bool = u32;
const END: i32 = 0x3038;

type Post = unsafe extern "system" fn(Handle, Handle, i32, i32, i32, i32) -> Bool;
struct Display {
    post: Option<Post>,
    raw: Handle,
    config: Handle,
    egl: Library,
    gles: Library,
    _owner: Arc<EventThread>,
}

// EGL displays may be shared across threads by ANGLE. Keep their lifetimes
// on a single event thread, including surfaceless captures and adapter changes.
struct EventThread;
static EVENT_THREAD: Mutex<std::sync::Weak<EventThread>> = Mutex::new(std::sync::Weak::new());
thread_local! {
    static OWNER: RefCell<std::sync::Weak<EventThread>>=const {RefCell::new(std::sync::Weak::new())};
    static DISPLAY: RefCell<std::collections::BTreeMap<Option<u64>,Weak<Display>>> = const { RefCell::new(std::collections::BTreeMap::new()) };
}

// SAFETY: symbol names and system ABI signatures follow EGL 1.5 and ANGLE's
// platform extension. All callers hold a live Display on this thread.
macro_rules! proc {
    ($lib:expr,$name:literal,($($arg:ty),*) -> $ret:ty) => {
        *$lib.get::<unsafe extern "system" fn($($arg),*)->$ret>($name).map_err(|e|e.to_string())?
    };
}
fn check(v: Bool, what: &str) -> Result<(), String> {
    if v == 0 {
        Err(format!("ANGLE: {what} failed"))
    } else {
        Ok(())
    }
}

impl Display {
    fn acquire(adapter: Option<u64>) -> Result<Rc<Self>, String> {
        let mut trace = super::StartupTrace::start();
        if let Some(d) = DISPLAY.with(|v| v.borrow().get(&adapter).and_then(Weak::upgrade)) {
            trace.mark("reuse");
            return Ok(d);
        }
        let owner = OWNER.with(|slot| -> Result<_, String> {
            if let Some(existing) = slot.borrow().upgrade() {
                return Ok(existing);
            }
            // Keep the reservation alive across a context-free worker handoff.
            let mut active = EVENT_THREAD.lock().unwrap_or_else(|e| e.into_inner());
            if active.upgrade().is_some() {
                return Err("ANGLE is active on another event thread".into());
            }
            let owner = Arc::new(EventThread);
            *active = Arc::downgrade(&owner);
            *slot.borrow_mut() = active.clone();
            Ok(owner)
        })?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        // Only load the application-provided pair. Search dependencies in the
        // DLL directory and System32, never the process working directory.
        unsafe {
            #[cfg(windows)]
            let load = |name: &str| {
                Library::load_with_flags(exe.with_file_name(name), 0x100 | 0x800)
                    .map_err(|e| format!("Cannot load {name} from the executable directory: {e}"))
            };
            #[cfg(windows)]
            let (gles, egl) = (load("libGLESv2.dll")?, load("libEGL.dll")?);
            #[cfg(unix)]
            let (gles, egl) = {
                if adapter.is_some() {
                    return Err("DXGI adapter selection requires Windows".into());
                }
                let load =
                    |name: &str| {
                        Library::new(exe.with_file_name(format!(
                            "lib{name}.{}",
                            std::env::consts::DLL_EXTENSION
                        )))
                        .map_err(|e| e.to_string())
                    };
                (load("GLESv2")?, load("EGL")?)
            };
            trace.mark("libraries");
            let get = proc!(egl,b"eglGetProcAddress",(*const u8)->Handle);
            let p = get(c"eglGetPlatformDisplayEXT".as_ptr().cast());
            if p.is_null() {
                return Err("Missing EGL platform extension".into());
            }
            let platform: unsafe extern "system" fn(u32, Handle, *const i32) -> Handle =
                std::mem::transmute(p);
            let mut attrs = vec![0x3203, PLATFORM];
            if let Some(luid) = adapter {
                let extensions = proc!(egl,b"eglQueryString",(Handle,i32)->*const std::ffi::c_char)(
                    null_mut(),
                    0x3055,
                );
                if extensions.is_null()
                    || !std::ffi::CStr::from_ptr(extensions)
                        .to_bytes()
                        .split(|b| *b == b' ')
                        .any(|s| s == b"EGL_ANGLE_platform_angle_d3d_luid")
                {
                    return Err("ANGLE adapter selection unavailable".into());
                }
                let (high, low) = ((luid >> 32) as i32, luid as i32);
                attrs.extend([0x34a0, high, 0x34a1, low]);
                // ANGLE selects D3D11 by LUID but some versions key the EGL
                // display map by the generic device ID instead. Supply both.
                if std::ffi::CStr::from_ptr(extensions)
                    .to_bytes()
                    .split(|b| *b == b' ')
                    .any(|s| s == b"EGL_ANGLE_platform_angle_device_id")
                {
                    attrs.extend([0x34d6, high, 0x34d7, low]);
                }
            }
            attrs.push(END);
            let raw = platform(0x3202, null_mut(), attrs.as_ptr());
            if raw.is_null()
                || DISPLAY.with(|map| {
                    map.borrow()
                        .values()
                        .filter_map(Weak::upgrade)
                        .any(|d| d.raw == raw)
                })
            {
                // Never initialize or terminate a display owned by another adapter.
                return Err("ANGLE display identity collision".into());
            }
            trace.mark("platform");
            check(
                proc!(egl,b"eglInitialize",(Handle,*mut i32,*mut i32)->Bool)(
                    raw,
                    null_mut(),
                    null_mut(),
                ),
                "initialize ANGLE",
            )?;
            trace.mark("initialize");
            let extensions =
                proc!(egl,b"eglQueryString",(Handle,i32)->*const std::ffi::c_char)(raw, 0x3055);
            let post = if !extensions.is_null()
                && std::ffi::CStr::from_ptr(extensions)
                    .to_bytes()
                    .split(|b| *b == b' ')
                    .any(|s| s == b"EGL_NV_post_sub_buffer")
            {
                let address = get(c"eglPostSubBufferNV".as_ptr().cast());
                (!address.is_null()).then(|| std::mem::transmute::<Handle, Post>(address))
            } else {
                None
            };
            let mut d = Self {
                post,
                raw,
                config: null_mut(),
                egl,
                gles,
                _owner: owner,
            };
            let mut n = 0;
            let attrs = [
                0x3033, 4, 0x3040, 64, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3021, 8, 0x3031, 0, END,
            ];
            check(
                proc!(d.egl,b"eglChooseConfig",(Handle,*const i32,*mut Handle,i32,*mut i32)->Bool)(
                    raw,
                    attrs.as_ptr(),
                    &mut d.config,
                    1,
                    &mut n,
                ),
                "choose config",
            )?;
            if n == 0 {
                return Err("No GLES 3 window config".into());
            }
            trace.mark("config");
            let d = Rc::new(d);
            DISPLAY.with(|v| v.borrow_mut().insert(adapter, Rc::downgrade(&d)));
            Ok(d)
        }
    }
}
impl Drop for Display {
    fn drop(&mut self) {
        unsafe {
            if let Ok(f) = self
                .egl
                .get::<unsafe extern "system" fn(Handle) -> Bool>(b"eglTerminate")
            {
                f(self.raw);
            }
        }
    }
}
/// A Windows ANGLE display with no contexts or surfaces, ready for one handoff.
#[cfg(windows)]
pub struct PreparedDisplay(Option<u64>, Display);

// SAFETY: only prepare_display constructs this after destroying the sole
// context and releasing the worker EGL thread state. EGLDisplay and EGLConfig
// are display-wide handles. The global reservation travels with the libraries.
// No EGLSurface, EGLContext, Rc, GL function table or window crosses threads.
#[cfg(windows)]
unsafe impl Send for PreparedDisplay {}

/// Keep alive on the event thread until the first matching renderer opens.
#[cfg(windows)]
pub struct DisplayLease {
    _display: Rc<Display>,
}

#[cfg(windows)]
impl PreparedDisplay {
    /// Attach on the destination event thread before creating its first context.
    pub fn attach(self) -> DisplayLease {
        let d = Rc::new(self.1);
        OWNER.with(|slot| *slot.borrow_mut() = Arc::downgrade(&d._owner));
        DISPLAY.with(|v| v.borrow_mut().insert(self.0, Rc::downgrade(&d)));
        DisplayLease { _display: d }
    }
}

#[cfg(windows)]
pub(super) fn prepare_display(
    adapter: Option<u64>,
    effects: bool,
) -> Result<(PreparedDisplay, [usize; 2]), String> {
    // Compile only. Window VAOs, textures and buffers belong to the event thread.
    let mut trace = super::StartupTrace::start();
    let (egl, g) = Context::open(None, adapter)?;
    trace.mark("context");
    let programs = super::Programs::load(&g, adapter, effects, &mut trace)?;
    let counts = [programs.cache.hits, programs.cache.links];
    let display = egl.d.clone();
    drop(programs);
    drop(g);
    drop(egl);
    let d = Rc::try_unwrap(display).map_err(|_| "ANGLE display still in use")?;
    // SAFETY: the private worker has destroyed its only context and surface.
    unsafe {
        check(
            proc!(d.egl,b"eglReleaseThread",()->Bool)(),
            "release preparation thread",
        )?;
    }
    Ok((PreparedDisplay(adapter, d), counts))
}

pub struct Context {
    pub reused: bool,
    pub partial: bool,
    immediate: bool,
    d: Rc<Display>,
    pub window: Option<Arc<Window>>,
    context: Handle,
    surface: Handle,
    size: [i32; 2],
}
impl Context {
    #[cfg(windows)]
    pub(super) fn lease(&self) -> DisplayLease {
        DisplayLease {
            _display: self.d.clone(),
        }
    }
    #[cfg(all(windows, feature = "texture-d3d11"))]
    pub(super) fn display(&self) -> Handle {
        self.d.raw
    }
    #[cfg(all(windows, feature = "texture-d3d11"))]
    pub(super) fn entry(&self, name: &std::ffi::CStr) -> Result<*const c_void, String> {
        // SAFETY: EGL supplies entry points scoped to the live display library.
        unsafe {
            let addr =
                proc!(self.d.egl,b"eglGetProcAddress",( *const i8 )->*const c_void)(name.as_ptr());
            if addr.is_null() {
                return Err(format!("Missing {name:?}"));
            }
            Ok(addr)
        }
    }

    pub fn open(
        window: Option<Arc<Window>>,
        adapter: Option<u64>,
    ) -> Result<(Self, glow::Context), String> {
        let mut trace = super::StartupTrace::start();
        let d = Display::acquire(adapter)?;
        trace.mark("display");
        unsafe {
            let context = proc!(d.egl,b"eglCreateContext",(Handle,Handle,Handle,*const i32)->Handle)(
                d.raw,
                d.config,
                null_mut(),
                [0x3098, 3, END].as_ptr(),
            );
            if context.is_null() {
                return Err("Cannot create GLES 3 context".into());
            }
            trace.mark("create-context");
            let mut c = Self {
                reused: Rc::strong_count(&d) > 1,
                partial: false,
                immediate: false,
                d,
                window,
                context,
                surface: null_mut(),
                size: [0; 2],
            };
            let size = c.window.as_ref().map(|w| w.inner_size());
            c.bind(size.map_or([1, 1], |s| [s.width as i32, s.height as i32]))?;
            trace.mark("bind");
            let gl = glow::Context::from_loader_function(|name| {
                let name = CString::new(name).unwrap();
                c.d.gles
                    .get::<*const c_void>(name.as_bytes_with_nul())
                    .map_or(std::ptr::null(), |s| *s)
            });
            Ok((c, gl))
        }
    }
    fn release(&mut self) {
        // The surface and context belong exclusively to this instance.
        unsafe {
            let lib = &self.d.egl;
            if let Ok(f) = lib
                .get::<unsafe extern "system" fn(Handle, Handle, Handle, Handle) -> Bool>(
                    b"eglMakeCurrent",
                )
            {
                f(self.d.raw, null_mut(), null_mut(), null_mut());
            }
            if !self.surface.is_null()
                && let Ok(f) = lib
                    .get::<unsafe extern "system" fn(Handle, Handle) -> Bool>(b"eglDestroySurface")
            {
                f(self.d.raw, self.surface);
                self.surface = null_mut();
            }
        }
    }
    pub fn bind(&mut self, size: [i32; 2]) -> Result<(), String> {
        unsafe {
            if let Some(window) = &self.window.clone()
                && (self.size != size || self.surface.is_null())
            {
                self.release();
                self.immediate = false;
                let native = match window.window_handle().map_err(|e| e.to_string())?.as_raw() {
                    #[cfg(windows)]
                    RawWindowHandle::Win32(h) => h.hwnd.get() as Handle,
                    #[cfg(target_os = "linux")]
                    RawWindowHandle::Xlib(h) => h.window as Handle,
                    #[cfg(target_os = "macos")]
                    RawWindowHandle::AppKit(h) => {
                        // winit supplies a live NSView on the AppKit main thread.
                        #[link(name = "objc")]
                        unsafe extern "C" {
                            fn sel_registerName(name: *const std::ffi::c_char) -> Handle;
                            fn objc_msgSend(view: Handle, selector: Handle) -> Handle;
                        }
                        let layer =
                            objc_msgSend(h.ns_view.as_ptr(), sel_registerName(c"layer".as_ptr()));
                        if layer.is_null() {
                            return Err("ANGLE requires a layer-backed NSView".into());
                        }
                        layer
                    }
                    _ => return Err("Unsupported ANGLE native window".into()),
                };
                let create = proc!(self.d.egl,b"eglCreateWindowSurface",(Handle,Handle,Handle,*const i32)->Handle);
                self.partial = false;
                if self.d.post.is_some() {
                    self.surface =
                        create(self.d.raw, self.d.config, native, [0x30be, 1, END].as_ptr());
                    if !self.surface.is_null() {
                        let mut supported = 0;
                        let query =
                            proc!(self.d.egl,b"eglQuerySurface",(Handle,Handle,i32,*mut i32)->Bool);
                        self.partial = query(self.d.raw, self.surface, 0x30be, &mut supported) != 0
                            && supported == 1;
                    }
                }
                if self.surface.is_null() {
                    self.surface = create(self.d.raw, self.d.config, native, [END].as_ptr());
                }
                if self.surface.is_null() {
                    return Err("Cannot create EGL window surface".into());
                }
                self.size = size;
            }
            check(
                proc!(self.d.egl,b"eglMakeCurrent",(Handle,Handle,Handle,Handle)->Bool)(
                    self.d.raw,
                    self.surface,
                    self.surface,
                    self.context,
                ),
                "make current",
            )
        }
    }
    pub fn interval(&mut self, immediate: bool) -> Result<(), String> {
        if self.immediate == immediate {
            return Ok(());
        }
        if self.window.is_none() {
            return Err("No presentation surface".into());
        }
        // SAFETY: bind made this window surface current on this thread.
        unsafe {
            check(
                proc!(self.d.egl,b"eglSwapInterval",(Handle,i32)->Bool)(
                    self.d.raw,
                    i32::from(!immediate),
                ),
                "set swap interval",
            )?;
        }
        self.immediate = immediate;
        Ok(())
    }
    pub fn swap(&self, damage: Option<[i32; 4]>) -> Result<(), String> {
        let Some(window) = &self.window else {
            return Err("No presentation surface".into());
        };
        window.pre_present_notify();
        unsafe {
            if self.partial
                && let Some(post) = self.d.post
            {
                // NV_post_sub_buffer preserves the color buffer, including on
                // full posts. A plain swap would invalidate the next partial draw.
                let [l, t, r, b] = damage.unwrap_or([0, 0, self.size[0], self.size[1]]);
                return check(
                    post(self.d.raw, self.surface, l, self.size[1] - b, r - l, b - t),
                    "post sub-buffer",
                );
            }
            check(
                proc!(self.d.egl,b"eglSwapBuffers",(Handle,Handle)->Bool)(self.d.raw, self.surface),
                "swap buffers",
            )
        }
    }
}
impl Drop for Context {
    fn drop(&mut self) {
        self.release();
        unsafe {
            if let Ok(f) = self
                .d
                .egl
                .get::<unsafe extern "system" fn(Handle, Handle) -> Bool>(b"eglDestroyContext")
            {
                f(self.d.raw, self.context);
            }
        }
    }
}
