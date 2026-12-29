//! Validation-only Windows presenter. Only this process owns the device,
//! HWND and shared handles; none of the application API needs raw pointers.
use super::*;
use std::time::Instant;
use windows::{
    Win32::{
        Foundation::{CloseHandle, GENERIC_ALL, RECT},
        Graphics::{Direct3D::D3D_DRIVER_TYPE_UNKNOWN, Direct3D11::*, Dxgi::Common::*},
        UI::WindowsAndMessaging::*,
    },
    core::{Interface, PCWSTR, w},
};

const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
const SAMPLE: DXGI_SAMPLE_DESC = DXGI_SAMPLE_DESC {
    Count: 1,
    Quality: 0,
};

fn render(
    scene: &mut Scene,
    gpu: &mut gpu::DirectContext,
    resource: ID3D12Resource,
    size: (i32, i32),
    wait: bool,
) {
    let backend = gpu::backend_render_targets::make_d3d(
        size,
        &gpu::d3d::TextureResourceInfo {
            resource,
            alloc: None,
            resource_state: D3D12_RESOURCE_STATE_COMMON,
            format: FORMAT,
            sample_count: 1,
            level_count: 0,
            sample_quality_pattern: DXGI_STANDARD_MULTISAMPLE_QUALITY_PATTERN,
            protected: gpu::Protected::No,
        },
    );
    let mut surface = gpu::surfaces::wrap_backend_render_target(
        gpu,
        &backend,
        gpu::SurfaceOrigin::TopLeft,
        sk::ColorType::RGBA8888,
        None,
        None,
    )
    .unwrap();
    let tick = Instant::now();
    let stats = scene.render_skia_surface(&mut surface).unwrap();
    assert!(!stats.skia_fallback && stats.skia_draws[1] > 0);
    let record = tick.elapsed().as_micros();
    let _ = gpu
        .flush_surface_with_access(
            &mut surface,
            sk::surfaces::BackendSurfaceAccess::Present,
            &gpu::FlushInfo::default(),
        )
        .unwrap();
    assert!(gpu.submit(if wait {
        gpu::SyncCpu::Yes
    } else {
        gpu::SyncCpu::No
    }));
    println!(
        "target {}x{} fallback_px=0 record_us={record} submit_us={} sync={wait}",
        size.0,
        size.1,
        tick.elapsed().as_micros() - record
    );
}
fn memory(ctx: &gpu::d3d::BackendContext, gpu: &gpu::DirectContext, stage: &str) {
    let mut usage = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    // SAFETY: adapter is the renderer adapter and output lives through the call.
    unsafe {
        ctx.adapter
            .cast::<IDXGIAdapter3>()
            .unwrap()
            .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut usage)
            .unwrap();
    }
    println!(
        "{stage} local_bytes={} skia_bytes={}",
        usage.CurrentUsage,
        gpu.resource_cache_usage().resource_bytes
    );
}

pub(super) fn present(
    ctx: &gpu::d3d::BackendContext,
    gpu: &mut gpu::DirectContext,
    scene: &mut Scene,
    frame: ruvis::ui::Handle,
) {
    // SAFETY: standard window class on this thread. Release all swap-chain
    // references before destroying the HWND. Both back buffers use the same queue.
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE,
            w!("STATIC"),
            w!("Ruvis Skia DX12"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            60,
            60,
            430,
            340,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect).unwrap();
        let (w, h) = (rect.right, rect.bottom);
        scene.resize(w as u32, h as u32, 1.).unwrap();
        let factory: IDXGIFactory4 = CreateDXGIFactory1().unwrap();
        let chain: IDXGISwapChain3 = factory
            .CreateSwapChainForHwnd(
                &ctx.queue,
                hwnd,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: w as _,
                    Height: h as _,
                    Format: FORMAT,
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    SampleDesc: SAMPLE,
                    ..Default::default()
                },
                None,
                None,
            )
            .unwrap()
            .cast()
            .unwrap();
        for i in 0..12 {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            let color = if i % 2 == 0 {
                [225, 64, 32, 255]
            } else {
                [54, 229, 132, 255]
            };
            scene
                .set_surface_bitmap(
                    frame,
                    Some(SurfaceBitmap::rgba8(64, 64, color.repeat(4096)).unwrap()),
                )
                .unwrap();
            let data = chain.GetBuffer(chain.GetCurrentBackBufferIndex()).unwrap();
            render(scene, gpu, data, (w, h), i == 11);
            let now = Instant::now();
            chain.Present(1, DXGI_PRESENT::default()).ok().unwrap();
            println!(
                "present {i} us={} input_rgba_bytes=16384",
                now.elapsed().as_micros()
            );
        }
        memory(ctx, gpu, "swapchain");
        drop(chain);
        DestroyWindow(hwnd).unwrap();
    }
}
pub(super) fn shared(
    ctx: &gpu::d3d::BackendContext,
    gpu: &mut gpu::DirectContext,
    scene: &mut Scene,
) -> Vec<u8> {
    scene.resize(320, 200, 1.).unwrap();
    // SAFETY: producer and consumer use the same adapter. SyncCpu waits for
    // the entire production queue, then only the D3D11 consumer reads it.
    unsafe {
        let mut resource: Option<ID3D12Resource> = None;
        ctx.device
            .CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_DEFAULT,
                    CreationNodeMask: 1,
                    VisibleNodeMask: 1,
                    ..Default::default()
                },
                D3D12_HEAP_FLAG_SHARED,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Width: 320,
                    Height: 200,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: FORMAT,
                    SampleDesc: SAMPLE,
                    Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                    ..Default::default()
                },
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut resource,
            )
            .unwrap();
        let tex = resource.unwrap();
        let (mut dev, mut immediate) = (None, None);
        D3D11CreateDevice(
            &ctx.adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            Default::default(),
            D3D11_CREATE_DEVICE_FLAG(0),
            None,
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            Some(&mut immediate),
        )
        .unwrap();
        let dev = dev.unwrap().cast::<ID3D11Device1>().unwrap();
        let immediate = immediate.unwrap();
        let handle = ctx
            .device
            .CreateSharedHandle(&tex, None, GENERIC_ALL.0, PCWSTR::null())
            .unwrap();
        let consumer = dev.OpenSharedResource1::<ID3D11Texture2D>(handle);
        CloseHandle(handle).unwrap();
        let consumer = consumer.unwrap();
        render(scene, gpu, tex, (320, 200), true);
        let mut staging = None;
        dev.CreateTexture2D(
            &D3D11_TEXTURE2D_DESC {
                Width: 320,
                Height: 200,
                MipLevels: 1,
                ArraySize: 1,
                Format: FORMAT,
                SampleDesc: SAMPLE,
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            },
            None,
            Some(&mut staging),
        )
        .unwrap();
        let staging = staging.unwrap();
        let now = Instant::now();
        immediate.CopyResource(&staging, &consumer);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        immediate
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .unwrap();
        assert!(mapped.RowPitch >= 1280 && !mapped.pData.is_null());
        let mut rgba = Vec::with_capacity(256000);
        for y in 0..200 {
            rgba.extend_from_slice(std::slice::from_raw_parts(
                mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize),
                1280,
            ));
        }
        immediate.Unmap(&staging, 0);
        let p = (320 * 50 + 80) * 4;
        assert_eq!(rgba[p..p + 4], [54, 229, 132, 255]);
        println!(
            "shared dx12_to_11 bytes={} diagnostic_map_copy_us={}",
            rgba.len(),
            now.elapsed().as_micros()
        );
        memory(ctx, gpu, "shared");
        rgba
    }
}
