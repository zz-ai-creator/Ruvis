//! D3D11 shared slots and ANGLE-private texture storage.
use ruvis::{
    desktop::run_with_frame_at_scale,
    texture::{Frame, Outcome},
    ui::{taffy::prelude::*, *},
};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};
use windows::Win32::Foundation::RECT;
use windows::{
    Win32::{
        Foundation::{HMODULE, LUID},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{Interface, PCWSTR},
};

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
/// Shared GPU producer used for both transports.
pub struct Src {
    ctx: ID3D11DeviceContext,
    tex: ID3D11Texture2D,
    mutex: IDXGIKeyedMutex,
    handle: OwnedHandle,
    size: [u32; 2],
}
impl Src {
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
}
impl Src {
    fn produce(&mut self, step: usize, rt: &ID3D11RenderTargetView, ctx: &ID3D11DeviceContext1) {
        assert!(acquire(&self.mutex, 0).unwrap());
        let [w, h] = self.size.map(|v| v as i32);
        unsafe {
            let rect = [RECT {
                left: 0,
                top: 0,
                right: w / 2,
                bottom: h / 2,
            }];
            self.ctx.ClearRenderTargetView(rt, &[0., 1., 0., 1.]);
            ctx.ClearView(rt, &[1., 0., (step % 2) as f32, 1.], Some(&rect));
            self.ctx.Flush();
            self.mutex.ReleaseSync(1).unwrap();
        }
    }
    fn read(&self, st: &ID3D11Texture2D) -> Vec<u8> {
        assert!(acquire(&self.mutex, 1).unwrap());
        unsafe {
            self.ctx.CopyResource(st, &self.tex);
            let mut data = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx
                .Map(st, 0, D3D11_MAP_READ, 0, Some(&mut data))
                .unwrap();
            let [w, h] = self.size;
            let mut v = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                v.extend_from_slice(std::slice::from_raw_parts(
                    (data.pData as *const u8).add((y * data.RowPitch) as usize),
                    w as usize * 4,
                ));
            }
            self.ctx.Unmap(st, 0);
            self.mutex.ReleaseSync(0).unwrap();
            v
        }
    }
}
fn counters(dev: u64) -> (u64, i64) {
    use windows::{
        Wdk::Graphics::Direct3D::*,
        Win32::Foundation::FILETIME,
        Win32::System::Threading::{GetCurrentProcess, GetProcessTimes},
    };
    unsafe {
        let h = GetCurrentProcess();
        let mut q = D3DKMT_QUERYSTATISTICS {
            Type: D3DKMT_QUERYSTATISTICS_ADAPTER,
            AdapterLuid: LUID {
                LowPart: dev as u32,
                HighPart: (dev >> 32) as i32,
            },
            ..Default::default()
        };
        assert_eq!(D3DKMTQueryStatistics(&raw mut q).0, 0);
        let count = q.QueryResult.AdapterInformation.NodeCount;
        let mut gpu = 0;
        for id in 0..count {
            q.Type = D3DKMT_QUERYSTATISTICS_PROCESS_NODE;
            q.hProcess = h;
            q.Anonymous.QueryProcessNode = D3DKMT_QUERYSTATISTICS_QUERY_NODE { NodeId: id };
            assert_eq!(D3DKMTQueryStatistics(&raw mut q).0, 0);
            gpu += q.QueryResult.ProcessNodeInformation.RunningTime;
        }
        let mut c = FILETIME::default();
        let mut e = c;
        let mut k = c;
        let mut u = c;
        GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u).unwrap();
        let time = |v: FILETIME| (v.dwHighDateTime as u64) << 32 | v.dwLowDateTime as u64;
        (time(k) + time(u), gpu)
    }
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert!(
        args.len() == 5
            && matches!(args[2].as_str(), "1920" | "3840")
            && matches!(args[3].as_str(), "1" | "2"),
        "paired <decimal LUID> <1920|3840> <1|2> <samples or 0 to verify>"
    );
    let dev = args[1].parse::<u64>().unwrap();
    let w = args[2].parse::<u32>().unwrap();
    let size = [w, w * 9 / 16];
    let gpu = args[3] == "2";
    let samples = args[4].parse::<usize>().unwrap();
    let check = samples == 0;
    let mut src = Src::new(dev, size).unwrap();
    let ctx = src.ctx.cast::<ID3D11DeviceContext1>().unwrap();
    let mut rt = None;
    let device = unsafe { ctx.GetDevice().unwrap() };
    unsafe {
        device
            .CreateRenderTargetView(&src.tex, None, Some(&mut rt))
            .unwrap();
    }
    let rt = rt.unwrap();
    let mut d = desc(size).unwrap();
    d.BindFlags = 0;
    d.MiscFlags = 0;
    d.Usage = D3D11_USAGE_STAGING;
    d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    let st = if gpu {
        None
    } else {
        Some(create(&device, &d).unwrap())
    };
    let mut scene = Scene::new(960, 540, 1.).unwrap();
    scene.prefer_angle(true);
    scene.set_angle_adapter(Some(dev));
    scene.set_angle_readback(check);
    let node = scene
        .append(
            scene.root(),
            Style {
                size: Size {
                    width: length(960.),
                    height: length(540.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    scene.set_image_fit(node, ImageFit::Stretch).unwrap();
    let t = Arc::new(Mutex::new((Instant::now(), 0usize)));
    let end = t.clone();
    let handle = src.shared_handle().unwrap();
    if gpu {
        let f = t.clone();
        let mut epoch = 0;
        scene
            .set_surface_texture(
                node,
                Some(TextureSurface::new(move |c| {
                    assert_eq!(c.device(), dev);
                    if epoch == 0 {
                        epoch = c.generation();
                        c.register(0, handle.try_clone().unwrap(), size).unwrap();
                    }
                    assert_eq!(epoch, c.generation());
                    let seq = f.lock().unwrap().1 as u64;
                    c.accept(
                        Frame {
                            generation: epoch,
                            slot: 0,
                            sequence: seq,
                        },
                        true,
                    )
                    .unwrap();
                    let mut ok = false;
                    assert!(!c.poll(|_, o| {
                        assert_eq!(o, Outcome::Copied);
                        ok = true;
                    }));
                    assert!(ok);
                })),
            )
            .unwrap();
    }
    let mut returns = 0usize;
    let start = Instant::now();
    let mut last = -1;
    let mut before = (0, 0);
    let mut first = Instant::now();
    let mut times = vec![];
    let produce = move |s: &mut Scene| {
        let mut data = t.lock().unwrap();
        data.1 += 1;
        src.produce(data.1, &rt, &ctx);
        data.0 = Instant::now();
        if !gpu {
            s.set_surface_bitmap(
                node,
                Some(
                    SurfaceBitmap::rgba8(size[0], size[1], src.read(st.as_ref().unwrap())).unwrap(),
                ),
            )
            .unwrap();
        }
    };
    let present = |s: &Scene, stats: &Stats, wake: &ruvis::desktop::Wake| {
        let (stamp, i) = *end.lock().unwrap();
        returns += 1;
        assert_eq!(returns, i);
        let dt = stamp.elapsed().as_secs_f64() * 1000.;
        let elapsed = start.elapsed().as_secs_f64();
        assert_eq!(s.physical_size(), [960, 540]);
        assert!(stats.gpu_fallback.is_none());
        let name = stats.gpu_renderer.as_ref().unwrap();
        if i == 1 {
            println!(
                "start pid={} gpu={} source={size:?} renderer={name}",
                std::process::id(),
                gpu
            );
            assert!(name.contains("Direct3D11"));
        }
        if check {
            assert_eq!(
                s.pixels()[960 * 100 + 100],
                if i % 2 == 1 { 0xff00ff } else { 0xff0000 }
            );
            assert_eq!(s.pixels()[960 * 400 + 800], 0xff00);
            let bytes: Vec<_> = s.pixels().iter().flat_map(|v| v.to_le_bytes()).collect();
            std::fs::write(format!("{}-{}-{}-{}.raw", dev, w, gpu, i), bytes).unwrap();
        }
        if i == 20 {
            before = counters(dev);
            first = Instant::now();
        }
        if i > 20 {
            times.push(dt);
        }
        if elapsed as i32 / 30 != last {
            last = elapsed as i32 / 30;
            println!("elapsed={elapsed} count={i}");
        }
        if (check && i >= 2) || (!check && i >= samples + 20) {
            if !check {
                let sec = first.elapsed().as_secs_f64();
                let after = counters(dev);
                let n = times.len();
                let bytes = size[0] as u64 * size[1] as u64 * 4;
                let submitted = i - 20;
                let returned = returns - 20;
                let dropped = submitted - returned;
                println!(
                    "samples={n} submitted={submitted} returned={returned} dropped={dropped} duration={sec} cpu100ns={} gpu100ns={} frameBytes={bytes} readback={} upload={} private={}",
                    after.0 - before.0,
                    after.1 - before.1,
                    if gpu { 0 } else { bytes },
                    if gpu { 0 } else { 960 * 540 * 4 },
                    if gpu { bytes } else { 0 }
                );
                println!("raw={times:?}");
            }
            let total = first.elapsed().as_secs_f64();
            times.sort_by(f64::total_cmp);
            if !check {
                println!(
                    "END n={} fps={} p50={} p95={} elapsed={elapsed}",
                    times.len(),
                    times.len() as f64 / total,
                    times[times.len() / 2],
                    times[times.len() * 95 / 100]
                );
            }
            wake.close();
        } else {
            wake.request_redraw();
        }
    };
    run_with_frame_at_scale("Texture benchmark", scene, 1., |_, _| {}, produce, present).unwrap();
}
