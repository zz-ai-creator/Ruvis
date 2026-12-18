//! D3D11 shared slots and ANGLE-private texture storage.
use super::{Driver, HasContext, Instance, Texture, gl};
use std::{
    ffi::c_void,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::null_mut,
};
use windows::{
    Win32::{
        Foundation::{HANDLE, HMODULE, LUID},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{Interface, PCWSTR},
};
type Ptr = *mut c_void;
const FLAGS: u32 =
    D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0 as u32 | D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX.0 as u32;
fn luid(l: LUID) -> u64 {
    ((l.HighPart as u64) << 32) | l.LowPart as u64
}
fn err(e: windows::core::Error) -> String {
    e.to_string()
}
fn desc([w, h]: [u32; 2]) -> Result<D3D11_TEXTURE2D_DESC, String> {
    if w == 0 || h == 0 || w > 16384 || h > 16384 || w * h > 32_000_000 {
        return Err("Invalid texture extent".into());
    }
    Ok(D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: FLAGS,
    })
}
fn create(dev: &ID3D11Device, d: &D3D11_TEXTURE2D_DESC) -> Result<ID3D11Texture2D, String> {
    let mut t = None;
    // SAFETY: the descriptor and output live through the call.
    unsafe {
        dev.CreateTexture2D(d, None, Some(&mut t)).map_err(err)?;
    }
    t.ok_or_else(|| "D3D11 texture unavailable".into())
}
fn acquire(m: &IDXGIKeyedMutex, key: u64) -> Result<bool, String> {
    // SAFETY: use the raw HRESULT because WAIT_TIMEOUT and WAIT_ABANDONED are positive.
    match unsafe { (m.vtable().AcquireSync)(m.as_raw(), key, 0) }.0 {
        0 => Ok(true),
        258 => Ok(false),
        hr => Err(format!("AcquireSync failed: {hr:#x}")),
    }
}
/// Upload helper for tightly packed straight RGBA8 frames on a separate device.
pub struct D3d11Producer {
    ctx: ID3D11DeviceContext,
    tex: ID3D11Texture2D,
    mutex: IDXGIKeyedMutex,
    handle: OwnedHandle,
    size: [u32; 2],
}
impl D3d11Producer {
    /// Create a hardware producer on the adapter selected by the host.
    pub fn new(device: u64, size: [u32; 2]) -> Result<Self, String> {
        let d = desc(size)?;
        // SAFETY: all COM objects remain live and the NT handle has a single owner.
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().map_err(err)?;
            let mut i = 0;
            let ad = loop {
                let a = factory.EnumAdapters1(i).map_err(err)?;
                let info = a.GetDesc1().map_err(err)?;
                if luid(info.AdapterLuid) == device
                    && info.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0
                {
                    break a;
                }
                i += 1;
            };
            let mut dev = None;
            D3D11CreateDevice(
                &ad.cast::<IDXGIAdapter>().map_err(err)?,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                None,
            )
            .map_err(err)?;
            let dev = dev.ok_or("D3D11 unavailable")?;
            let ctx = dev.GetImmediateContext().map_err(err)?;
            let tex = create(&dev, &d)?;
            let raw = tex
                .cast::<IDXGIResource1>()
                .map_err(err)?
                .CreateSharedHandle(
                    None,
                    DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0,
                    PCWSTR::null(),
                )
                .map_err(err)?;
            let handle = OwnedHandle::from_raw_handle(raw.0);
            Ok(Self {
                ctx,
                mutex: tex.cast().map_err(err)?,
                tex,
                handle,
                size,
            })
        }
    }
    /// Duplicate the owned NT handle for a consumer.
    pub fn shared_handle(&self) -> Result<OwnedHandle, String> {
        self.handle.try_clone().map_err(|e| e.to_string())
    }
    /// Try key zero, upload the entire frame and publish key one.
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let [w, h] = self.size;
        if bytes.len() != (w * h * 4) as usize {
            return Err("Invalid RGBA8 length".into());
        }
        if !acquire(&self.mutex, 0)? {
            return Err("Producer busy".into());
        }
        // SAFETY: validated pitch and byte count cover the entire registered texture.
        unsafe {
            self.ctx
                .UpdateSubresource(&self.tex, 0, None, bytes.as_ptr().cast(), w * 4, 0);
            self.ctx.Flush();
            self.mutex.ReleaseSync(1).map_err(err)
        }
    }
    /// Recover a published frame only when the host rejected its lease.
    pub fn reclaim(&mut self) -> Result<(), String> {
        if !acquire(&self.mutex, 1)? {
            return Err("Frame unavailable".into());
        }
        // SAFETY: the producer just acquired ownership.
        unsafe { self.mutex.ReleaseSync(0).map_err(err) }
    }
}
struct Shared {
    tex: ID3D11Texture2D,
    mutex: IDXGIKeyedMutex,
}
struct Private {
    tex: ID3D11Texture2D,
    gl: Texture,
    size: [u32; 2],
}
pub(super) struct Stream {
    device: Device,
    generation: u64,
    slots: [Option<Shared>; 3],
    private: Option<Private>,
    ready: bool,
}
#[derive(Clone)]
struct Device {
    dev: ID3D11Device1,
    ctx: ID3D11DeviceContext,
    luid: u64,
}
impl Driver {
    fn d3d(&self) -> Result<Device, String> {
        // SAFETY: the current ANGLE display owns its device; QueryInterface retains
        // a separate COM reference. Extension signatures follow EGL_EXT_device_query.
        unsafe {
            let extensions: unsafe extern "system" fn(Ptr, i32) -> *const i8 =
                std::mem::transmute(self.egl.entry(c"eglQueryString")?);
            let ext = extensions(self.egl.display(), 0x3055);
            if ext.is_null()
                || !std::ffi::CStr::from_ptr(ext)
                    .to_bytes()
                    .split(|v| *v == b' ')
                    .any(|s| s == b"EGL_ANGLE_image_d3d11_texture")
            {
                return Err("Missing EGL_ANGLE_image_d3d11_texture".into());
            }
            let display: unsafe extern "system" fn(Ptr, i32, *mut isize) -> u32 =
                std::mem::transmute(self.egl.entry(c"eglQueryDisplayAttribEXT")?);
            let query: unsafe extern "system" fn(Ptr, i32, *mut isize) -> u32 =
                std::mem::transmute(self.egl.entry(c"eglQueryDeviceAttribEXT")?);
            let (mut device, mut raw) = (0, 0);
            if display(self.egl.display(), 0x322c, &mut device) == 0
                || device == 0
                || query(device as Ptr, 0x33a1, &mut raw) == 0
                || raw == 0
            {
                return Err("ANGLE D3D11 device unavailable".into());
            }
            let ptr = raw as Ptr;
            let dev: ID3D11Device1 = ID3D11Device::from_raw_borrowed(&ptr)
                .ok_or("Invalid device")?
                .cast()
                .map_err(err)?;
            let info = dev
                .cast::<IDXGIDevice>()
                .map_err(err)?
                .GetAdapter()
                .map_err(err)?
                .cast::<IDXGIAdapter1>()
                .map_err(err)?
                .GetDesc1()
                .map_err(err)?;
            if info.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                return Err("Software adapter rejected".into());
            }
            Ok(Device {
                ctx: dev.GetImmediateContext().map_err(err)?,
                dev,
                luid: luid(info.AdapterLuid),
            })
        }
    }
    fn private(&self, device: &Device, size: [u32; 2]) -> Result<Private, String> {
        let mut d = desc(size)?;
        d.MiscFlags = 0;
        let tex = create(&device.dev, &d)?;
        // SAFETY: create the EGLImage on this display with its own D3D11 texture.
        // The GL sibling retains the storage after eglDestroyImageKHR.
        unsafe {
            let create: unsafe extern "system" fn(Ptr, Ptr, u32, Ptr, *const i32) -> Ptr =
                std::mem::transmute(self.egl.entry(c"eglCreateImageKHR")?);
            let destroy: unsafe extern "system" fn(Ptr, Ptr) -> u32 =
                std::mem::transmute(self.egl.entry(c"eglDestroyImageKHR")?);
            let bind: unsafe extern "system" fn(u32, Ptr) =
                std::mem::transmute(self.egl.entry(c"glEGLImageTargetTexture2DOES")?);
            let g = &self.gl;
            let name = g.create_texture()?;
            let image = create(
                self.egl.display(),
                null_mut(),
                0x3484,
                tex.as_raw(),
                std::ptr::null(),
            );
            if image.is_null() {
                g.delete_texture(name);
                return Err("ANGLE D3D11 image creation failed".into());
            }
            g.bind_texture(gl::TEXTURE_2D, Some(name));
            for p in [gl::TEXTURE_MIN_FILTER, gl::TEXTURE_MAG_FILTER] {
                g.tex_parameter_i32(gl::TEXTURE_2D, p, gl::NEAREST as i32);
            }
            bind(gl::TEXTURE_2D, image);
            if destroy(self.egl.display(), image) == 0 || g.get_error() != gl::NO_ERROR {
                g.delete_texture(name);
                return Err("ANGLE image binding failed".into());
            }
            Ok(Private {
                tex,
                gl: name,
                size,
            })
        }
    }
}

static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
/// Access during a single render pass.
pub struct Access<'a> {
    acquired: Option<u8>,
    driver: &'a mut Driver,
    id: u64,
    device: Device,
}
impl Driver {
    /// Delete disconnected streams while the owner's context is current.
    pub fn retain_streams(&mut self, mut live: impl FnMut(u64) -> bool) {
        self.streams.retain(|id, s| {
            if live(*id) {
                return true;
            }
            if let Some(p) = s.private.take() {
                // SAFETY: all stream textures were created by this driver.
                unsafe { self.gl.delete_texture(p.gl) }
            }
            false
        });
    }
    /// Open or reuse a stream on the active hardware device.
    pub fn stream(&mut self, id: u64) -> Result<Access<'_>, String> {
        let device = match self.streams.get(&id) {
            Some(stream) => stream.device.clone(),
            None => self.d3d()?,
        };
        self.streams.entry(id).or_insert_with(|| Stream {
            device: device.clone(),
            slots: Default::default(),
            private: None,
            ready: false,
            generation: GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        });
        Ok(Access {
            acquired: None,
            driver: self,
            id,
            device,
        })
    }
    /// Composite a private image without occupying atlas space.
    pub fn draw_stream(&mut self, id: u64, q: Instance) {
        if let Some(tex) = self
            .streams
            .get(&id)
            .filter(|s| s.ready)
            .and_then(|s| s.private.as_ref())
            .map(|p| p.gl)
        {
            self.flush();
            self.add(q);
            self.flush_with(tex);
        }
    }
}
impl Access<'_> {
    pub fn device(&self) -> u64 {
        self.device.luid
    }
    pub fn generation(&self) -> u64 {
        self.driver.streams[&self.id].generation
    }
    pub fn register(
        &mut self,
        index: u8,
        handle: OwnedHandle,
        size: [u32; 2],
    ) -> Result<(), String> {
        let s = &self.driver.streams[&self.id];
        let i = index as usize;
        if i >= 3 || s.slots[i].is_some() {
            return Err("Invalid or occupied slot".into());
        }
        let expected = desc(size)?;
        let count = s.slots.iter().flatten().count() as u64 + 1;
        if count * u64::from(size[0]) * u64::from(size[1]) * 4 > (256 << 20) {
            return Err("Shared slot budget exceeded".into());
        }
        if s.private.as_ref().is_some_and(|p| p.size != size) {
            return Err("Texture dimensions changed within generation".into());
        }
        // SAFETY: OpenSharedResource1 imports the owned NT handle on the ANGLE
        // device. Validate the actual descriptor before sharing any copy path.
        let tex: ID3D11Texture2D = unsafe {
            let factory: IDXGIFactory2 = CreateDXGIFactory1().map_err(err)?;
            let owner = factory
                .GetSharedResourceAdapterLuid(HANDLE(handle.as_raw_handle()))
                .map_err(err)?;
            if luid(owner) != self.device.luid {
                return Err("Shared texture adapter mismatch".into());
            }
            self.device
                .dev
                .OpenSharedResource1(HANDLE(handle.as_raw_handle()))
                .map_err(err)?
        };
        let mut d = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: output is a live descriptor.
        unsafe { tex.GetDesc(&mut d) };
        if d.Width != expected.Width
            || d.Height != expected.Height
            || d.Format != expected.Format
            || d.MipLevels != 1
            || d.ArraySize != 1
            || d.SampleDesc.Count != 1
            || d.SampleDesc.Quality != 0
            || d.MiscFlags != FLAGS
            || d.CPUAccessFlags != 0
            || d.Usage != D3D11_USAGE_DEFAULT
        {
            return Err("Incompatible D3D11 texture descriptor".into());
        }
        let shared = Shared {
            mutex: tex.cast().map_err(err)?,
            tex,
        };
        if s.private.is_none() {
            let p = self.driver.private(&self.device, size)?;
            self.driver.streams.get_mut(&self.id).unwrap().private = Some(p);
        }
        self.driver.streams.get_mut(&self.id).unwrap().slots[i] = Some(shared);
        Ok(())
    }
    pub fn registered(&self, i: u8) -> bool {
        self.driver.streams[&self.id]
            .slots
            .get(i as usize)
            .is_some_and(Option::is_some)
    }
    fn slot(&self, i: u8) -> &Shared {
        self.driver.streams[&self.id].slots[i as usize]
            .as_ref()
            .unwrap()
    }
    pub fn try_acquire(&mut self, i: u8) -> Result<bool, String> {
        if self.acquired.is_some() || !self.registered(i) {
            return Err("Invalid texture acquisition".into());
        }
        let ok = acquire(&self.slot(i).mutex, 1)?;
        if ok {
            self.acquired = Some(i);
        }
        Ok(ok)
    }
    pub fn copy(&mut self, i: u8) -> bool {
        if self.acquired != Some(i) {
            return false;
        }
        let p = self.driver.streams[&self.id].private.as_ref().unwrap();
        // SAFETY: private and acquired textures have matching descriptors and
        // the immediate context is used only on its event thread.
        unsafe {
            self.device.ctx.CopyResource(&p.tex, &self.slot(i).tex);
            self.device.ctx.Flush();
            self.device.dev.GetDeviceRemovedReason().is_ok()
        }
    }
    pub fn release(&mut self, i: u8, copied: bool) -> bool {
        if self.acquired != Some(i) {
            return false;
        }
        self.acquired = None;
        // SAFETY: called only after successful key 1 acquisition.
        let ok = unsafe { self.slot(i).mutex.ReleaseSync(0).is_ok() };
        if copied {
            self.driver.streams.get_mut(&self.id).unwrap().ready = ok;
        }
        ok
    }
}
