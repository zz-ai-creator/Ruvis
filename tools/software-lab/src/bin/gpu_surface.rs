//! Independent DX12 probe; only the platform host owns adapter and queue.
use ruvis::ui::{Change, Ink, LayerStyle, Scene, Style, SurfaceBitmap, Visual, taffy::prelude::*};
use skia_safe::{self as sk, gpu};
use windows::Win32::Graphics::{Direct3D::D3D_FEATURE_LEVEL_11_0, Direct3D12::*, Dxgi::*};
fn hardware() -> (gpu::d3d::BackendContext, String) {
    // SAFETY: use the same hardware adapter for the device and direct queue.
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory1().unwrap();
        for i in 0..16 {
            let Ok(adapter) = factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                i,
                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
            ) else {
                break;
            };
            let desc = adapter.GetDesc1().unwrap();
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let mut dev: Option<ID3D12Device> = None;
            if D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut dev).is_err() {
                continue;
            }
            let device = dev.unwrap();
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())
                .unwrap();
            let name = String::from_utf16_lossy(&desc.Description);
            return (
                gpu::d3d::BackendContext {
                    adapter,
                    device,
                    queue,
                    memory_allocator: None,
                    protected_context: gpu::Protected::No,
                },
                name.trim_end_matches('\0').to_owned(),
            );
        }
    }
    panic!("No hardware adapter");
}
fn style(x: f32, y: f32, w: f32, h: f32) -> Style {
    Style {
        position: Position::Absolute,
        inset: Rect {
            left: length(x),
            top: length(y),
            right: auto(),
            bottom: auto(),
        },
        size: Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    }
}
fn main() {
    let (ctx, name) = hardware();
    println!("hardware {name}");
    // SAFETY: context, device and queue outlive all surfaces.
    let mut gpu = unsafe { gpu::direct_contexts::make_d3d(&ctx, None) }.expect("Skia D3D");
    let mut scene = Scene::new(320, 200, 1.).unwrap();
    scene.set_skia_renderer(true);
    let root = scene.root();
    let panel = scene
        .append(
            root,
            style(0., 0., 320., 200.),
            Visual::Panel(Ink::Rgb(0x154578), 0.),
        )
        .unwrap();
    let frame = scene
        .append(panel, style(12., 12., 130., 94.), Visual::Empty)
        .unwrap();
    let bubble = scene
        .append(
            panel,
            style(160., 10., 135., 66.),
            Visual::Panel(Ink::Rgba(0xffffff50), 14.),
        )
        .unwrap();
    scene
        .set_layer_style(
            bubble,
            Some(LayerStyle {
                backdrop_blur: 4.,
                ..Default::default()
            }),
        )
        .unwrap();
    let label = scene
        .append(bubble, style(10., 12., 115., 30.), Visual::Empty)
        .unwrap();
    for scale in [1., 1.25, 2., 1.] {
        let (w, h) = ((320. * scale) as usize, (200. * scale) as usize);
        scene.resize(w as u32, h as u32, scale).unwrap();
        let info = sk::ImageInfo::new(
            (w as i32, h as i32),
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            None,
        );
        let mut target = gpu::surfaces::render_target(
            &mut gpu,
            gpu::Budgeted::Yes,
            &info,
            None,
            gpu::SurfaceOrigin::TopLeft,
            None,
            false,
            false,
        )
        .expect("GPU target");
        for i in 0..4 {
            let sample = if i % 2 == 0 {
                [225, 64, 32, 255]
            } else {
                [54, 229, 132, 255]
            };
            scene
                .set_surface_bitmap(
                    frame,
                    Some(SurfaceBitmap::rgba8(64, 64, sample.repeat(4096)).unwrap()),
                )
                .unwrap();
            scene
                .apply(vec![Change::Visual(
                    label,
                    Visual::Text(format!("Frame {i}"), 16., 400, Ink::Rgb(0xffffff)),
                )])
                .unwrap();
            let stats = scene
                .render_skia_surface(&mut target)
                .expect("Skia GPU commands");
            assert!(!stats.skia_fallback && stats.skia_draws[1] > 0);
            let _ = gpu.flush_and_submit().unwrap();
            let mut rgba = vec![0; w * h * 4];
            assert!(target.read_pixels(&info, &mut rgba, w * 4, (0, 0)));
            let idx = (w * (h / 4) + w / 4) * 4;
            assert_eq!(sample, rgba[idx..idx + 4]);
            let cpu = scene.render().unwrap();
            assert!(!cpu.skia_fallback);
            let mut diff = 0u64;
            let mut max = 0;
            for (p, q) in scene.pixels().iter().zip(rgba.chunks_exact(4)) {
                for (j, v) in q.iter().take(3).enumerate() {
                    let d = ((*p >> (16 - j * 8)) as u8).abs_diff(*v);
                    max = max.max(d);
                    diff += u64::from(d);
                }
            }
            println!(
                "scale {scale} frame {i} MAE {:.5} peak {max}",
                diff as f64 / (w * h * 3) as f64
            );
            assert!(diff < (w * h * 3 * 4) as u64);
        }
    }
    native::present(&ctx, &mut gpu, &mut scene, frame);
    let before = native::shared(&ctx, &mut gpu, &mut scene);
    gpu.release_resources_and_abandon();
    drop(gpu);
    drop(ctx);
    let (ctx, adapter) = hardware();
    assert_eq!(adapter, name);
    // SAFETY: the replacement device and queue outlive the rebuilt surface.
    let mut gpu = unsafe { gpu::direct_contexts::make_d3d(&ctx, None) }.unwrap();
    let after = native::shared(&ctx, &mut gpu, &mut scene);
    assert!(before == after);
    println!(
        "context_abandon_and_rebuild identical_bytes={}",
        after.len()
    );
}
#[path = "gpu_surface/native.rs"]
mod native;
