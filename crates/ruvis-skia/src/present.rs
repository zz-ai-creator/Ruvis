//! Window presentation on the same Vulkan queue as the retained Ganesh surface.

use super::Vulkan;
use ash::{khr, vk, vk::Handle};
use skia_safe::{BlendMode, ColorType, Paint, SamplingOptions, Surface, gpu};
use std::sync::Arc;
use winit::{
    raw_window_handle::{HasDisplayHandle, HasWindowHandle},
    window::Window,
};

pub(super) struct Presenter {
    vk: Arc<Vulkan>,
    window: Arc<Window>,
    surfaces: khr::surface::Instance,
    surface: vk::SurfaceKHR,
    chain: Option<Swapchain>,
}

struct Swapchain {
    vk: Arc<Vulkan>,
    loader: khr::swapchain::Device,
    handle: vk::SwapchainKHR,
    requested: vk::Extent2D,
    immediate: bool,
    acquired: vk::Fence,
    targets: Vec<Target>,
}

struct Target {
    surface: Surface,
    // Waiting for this image's next acquisition proves that presentation has
    // consumed the previous signal. A frame counter alone cannot prove that.
    ready: vk::Semaphore,
}

enum Frame {
    Presented,
    Suboptimal,
    OutOfDate,
}

impl Presenter {
    pub(super) fn new(vk: Arc<Vulkan>, window: Arc<Window>) -> Result<Self, String> {
        let display = window.display_handle().map_err(|e| e.to_string())?;
        let native = window.window_handle().map_err(|e| e.to_string())?;
        let surfaces = khr::surface::Instance::new(&vk.entry, &vk.instance);
        // SAFETY: The instance enables this display's WSI extensions. Both the
        // window and Vulkan instance are retained until after surface destruction.
        let surface = unsafe {
            ash_window::create_surface(
                &vk.entry,
                &vk.instance,
                display.as_raw(),
                native.as_raw(),
                None,
            )
        }
        .map_err(|e| format!("create Vulkan window surface: {e}"))?;
        let presenter = Self {
            vk,
            window,
            surfaces,
            surface,
            chain: None,
        };
        // SAFETY: The physical device, family and window surface belong to the
        // same live instance. The presenter also cleans up failed negotiations.
        let supported = unsafe {
            presenter.surfaces.get_physical_device_surface_support(
                presenter.vk.physical,
                presenter.vk.family,
                surface,
            )
        }
        .map_err(|e| format!("query Vulkan presentation support: {e}"))?;
        if !supported {
            return Err("Vulkan graphics queue cannot present to this window".into());
        }
        Ok(presenter)
    }

    pub(super) fn present(
        &mut self,
        context: &mut gpu::DirectContext,
        surface: &mut Surface,
        immediate: bool,
    ) -> Result<(), String> {
        // Retry a resize race once with the latest physical size. A persistent
        // failure must reach the caller so it can preserve damage or recreate.
        for _ in 0..2 {
            let size = self.window.inner_size();
            if size.width == 0 || size.height == 0 || self.window.is_minimized() == Some(true) {
                self.chain = None;
                return Ok(());
            }
            let requested = vk::Extent2D {
                width: size.width,
                height: size.height,
            };
            if self
                .chain
                .as_ref()
                .is_none_or(|chain| chain.requested != requested || chain.immediate != immediate)
            {
                self.chain = None;
                self.chain = self.create_chain(context, requested, immediate)?;
            }
            let Some(chain) = &mut self.chain else {
                // The compositor may already have minimized the native surface.
                return Ok(());
            };
            match chain.draw(context, surface, &self.window) {
                Ok(Frame::Presented) => return Ok(()),
                Ok(Frame::Suboptimal) => {
                    self.chain = None;
                    return Ok(());
                }
                Ok(Frame::OutOfDate) => self.chain = None,
                Err(error) => {
                    // An acquired image or its semaphore may still be owned by
                    // the failed frame. Never reuse either in another frame.
                    self.chain = None;
                    return Err(error);
                }
            }
        }
        Err("Vulkan window changed during both presentation attempts".into())
    }

    fn create_chain(
        &self,
        context: &mut gpu::DirectContext,
        requested: vk::Extent2D,
        immediate: bool,
    ) -> Result<Option<Swapchain>, String> {
        let vk = &self.vk;
        // SAFETY: All queries refer to the same live device and window surface.
        let (caps, formats, modes) = unsafe {
            (
                self.surfaces
                    .get_physical_device_surface_capabilities(vk.physical, self.surface)
                    .map_err(|e| format!("query Vulkan surface capabilities: {e}"))?,
                self.surfaces
                    .get_physical_device_surface_formats(vk.physical, self.surface)
                    .map_err(|e| format!("query Vulkan window formats: {e}"))?,
                self.surfaces
                    .get_physical_device_surface_present_modes(vk.physical, self.surface)
                    .map_err(|e| format!("query Vulkan present modes: {e}"))?,
            )
        };
        let Some(extent) = image_extent(&caps, requested) else {
            return Ok(None);
        };
        let (format, sk_format, color) = window_format(&formats)
            .ok_or("Vulkan window needs an RGBA8 or BGRA8 UNORM target in sRGB nonlinear space")?;
        let alpha = [
            vk::CompositeAlphaFlagsKHR::OPAQUE,
            vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED,
            vk::CompositeAlphaFlagsKHR::INHERIT,
        ]
        .into_iter()
        .find(|mode| caps.supported_composite_alpha.contains(*mode))
        .ok_or("Vulkan window does not support opaque or premultiplied color")?;
        let usage = caps.supported_usage_flags
            & (vk::ImageUsageFlags::COLOR_ATTACHMENT
                | vk::ImageUsageFlags::TRANSFER_SRC
                | vk::ImageUsageFlags::TRANSFER_DST);
        if !usage.contains(vk::ImageUsageFlags::COLOR_ATTACHMENT) {
            return Err("Vulkan window images cannot be used as color attachments".into());
        }
        let mut count = caps.min_image_count.saturating_add(1);
        if caps.max_image_count != 0 {
            count = count.min(caps.max_image_count);
        }
        let info = vk::SwapchainCreateInfoKHR::default()
            .surface(self.surface)
            .min_image_count(count)
            .image_format(format)
            .image_color_space(vk::ColorSpaceKHR::SRGB_NONLINEAR)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(usage)
            .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
            .pre_transform(caps.current_transform)
            .composite_alpha(alpha)
            .present_mode(present_mode(&modes, immediate))
            .clipped(true);
        let loader = khr::swapchain::Device::new(&vk.instance, &vk.device);
        // SAFETY: The previous chain was destroyed first and all parameters
        // come from the current surface capabilities.
        let handle = unsafe { loader.create_swapchain(&info, None) }
            .map_err(|e| format!("create Vulkan swapchain: {e}"))?;
        let mut chain = Swapchain {
            vk: vk.clone(),
            loader,
            handle,
            requested,
            immediate,
            acquired: vk::Fence::null(),
            targets: Vec::new(),
        };
        // SAFETY: The new chain owns all successful allocations, including on
        // partial initialization failures. Its images are borrowed by Ganesh.
        unsafe {
            chain.acquired = vk
                .device
                .create_fence(&vk::FenceCreateInfo::default(), None)
                .map_err(|e| format!("create Vulkan acquisition fence: {e}"))?;
            let images = chain
                .loader
                .get_swapchain_images(handle)
                .map_err(|e| format!("get Vulkan window images: {e}"))?;
            for image in images {
                let mut image_info = gpu::vk::ImageInfo::new(
                    image.as_raw() as _,
                    gpu::vk::Alloc::default(),
                    gpu::vk::ImageTiling::OPTIMAL,
                    gpu::vk::ImageLayout::UNDEFINED,
                    sk_format,
                    1,
                    vk.family,
                    None,
                    None,
                    None,
                );
                image_info.image_usage_flags = usage.as_raw();
                let target = gpu::backend_render_targets::make_vk(
                    (extent.width as i32, extent.height as i32),
                    &image_info,
                );
                let surface = gpu::surfaces::wrap_backend_render_target(
                    context,
                    &target,
                    gpu::SurfaceOrigin::TopLeft,
                    color,
                    None,
                    None,
                )
                .ok_or("Ganesh rejected the Vulkan window image")?;
                let ready = vk
                    .device
                    .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)
                    .map_err(|e| format!("create Vulkan presentation semaphore: {e}"))?;
                chain.targets.push(Target { surface, ready });
            }
        }
        Ok(Some(chain))
    }
}

impl Swapchain {
    fn draw(
        &mut self,
        context: &mut gpu::DirectContext,
        source: &mut Surface,
        window: &Window,
    ) -> Result<Frame, String> {
        // SAFETY: One acquisition at a time. A finite acquire timeout prevents
        // blocking the event loop indefinitely on a non-progressing surface.
        let (index, suboptimal) = unsafe {
            match self.loader.acquire_next_image(
                self.handle,
                250_000_000,
                vk::Semaphore::null(),
                self.acquired,
            ) {
                Ok(result) => result,
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => return Ok(Frame::OutOfDate),
                Err(e) => return Err(format!("acquire Vulkan window image: {e}")),
            }
        };
        // SAFETY: Wait for WSI to release this specific image before either
        // writing to it or reusing its render-finished semaphore.
        unsafe {
            self.vk
                .device
                .wait_for_fences(&[self.acquired], true, u64::MAX)
                .map_err(|e| format!("wait for Vulkan window image: {e}"))?;
            self.vk
                .device
                .reset_fences(&[self.acquired])
                .map_err(|e| format!("reset Vulkan acquisition fence: {e}"))?;
        }
        let target = &mut self.targets[index as usize];
        let destination = &mut target.surface;
        let mut paint = Paint::default();
        paint.set_blend_mode(BlendMode::Src);
        // A resize can arrive between drawing the retained surface and
        // acquisition. Fill the entire image even for this transitional frame.
        let scale = (
            destination.width() as f32 / source.width() as f32,
            destination.height() as f32 / source.height() as f32,
        );
        let canvas = destination.canvas();
        canvas.save();
        canvas.scale(scale);
        source.draw(canvas, (0.0, 0.0), SamplingOptions::default(), Some(&paint));
        canvas.restore();

        let state = gpu::vk::mutable_texture_states::new_vulkan(
            gpu::vk::ImageLayout::PRESENT_SRC_KHR,
            self.vk.family,
        );
        let mut flush = gpu::FlushInfo::default();
        // SAFETY: The local array lives through flush, and the underlying
        // semaphore survives GPU submission and the presentation wait.
        let mut signal = [unsafe { gpu::backend_semaphores::make_vk(target.ready.as_raw() as _) }];
        unsafe { flush.set_signal_semaphores(&mut signal) };
        let result = context.flush_surface_with_texture_state(destination, &flush, Some(&state));
        // Even failed flushes may have scheduled semaphore signals.
        if !context.submit(gpu::SyncCpu::No) {
            return Err("Ganesh failed to submit Vulkan presentation".into());
        }
        if result.map_err(|e| format!("flush Vulkan window image: {e}"))?
            != gpu::SemaphoresSubmitted::Yes
        {
            return Err("Ganesh did not schedule the Vulkan presentation semaphore".into());
        }
        let chains = [self.handle];
        let indices = [index];
        let ready = [target.ready];
        let present = vk::PresentInfoKHR::default()
            .swapchains(&chains)
            .image_indices(&indices)
            .wait_semaphores(&ready);
        window.pre_present_notify();
        // SAFETY: The same queue submitted the render and layout transition.
        // WSI waits for both via the per-image semaphore.
        match unsafe { self.loader.queue_present(self.vk.queue, &present) } {
            Ok(changed) if changed || suboptimal => Ok(Frame::Suboptimal),
            Ok(_) => Ok(Frame::Presented),
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => Ok(Frame::OutOfDate),
            Err(e) => Err(format!("present Vulkan window image: {e}")),
        }
    }
}

impl Drop for Swapchain {
    fn drop(&mut self) {
        // SAFETY: Window and device outlive this chain. Only retirement waits
        // for the whole queue. Release Ganesh's references before WSI images.
        unsafe {
            let _ = self.vk.device.queue_wait_idle(self.vk.queue);
            if let Some(mut context) = self
                .targets
                .first()
                .and_then(|t| t.surface.direct_context())
            {
                context.check_async_work_completion();
            }
            for target in self.targets.drain(..) {
                drop(target.surface);
                self.vk.device.destroy_semaphore(target.ready, None);
            }
            self.vk.device.destroy_fence(self.acquired, None);
            self.loader.destroy_swapchain(self.handle, None);
        }
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        self.chain = None;
        // SAFETY: The surface has no remaining swapchains and its instance and
        // native window are still alive.
        unsafe { self.surfaces.destroy_surface(self.surface, None) };
    }
}

fn image_extent(
    caps: &vk::SurfaceCapabilitiesKHR,
    requested: vk::Extent2D,
) -> Option<vk::Extent2D> {
    let mut extent = caps.current_extent;
    if extent.width == u32::MAX {
        let (min, max) = (caps.min_image_extent, caps.max_image_extent);
        if max.width < min.width || max.height < min.height {
            return None;
        }
        extent.width = requested.width.clamp(min.width, max.width);
        extent.height = requested.height.clamp(min.height, max.height);
    }
    (extent.width > 0 && extent.height > 0).then_some(extent)
}

fn present_mode(modes: &[vk::PresentModeKHR], immediate: bool) -> vk::PresentModeKHR {
    if immediate {
        for mode in [vk::PresentModeKHR::IMMEDIATE, vk::PresentModeKHR::MAILBOX] {
            if modes.contains(&mode) {
                return mode;
            }
        }
    }
    vk::PresentModeKHR::FIFO
}

fn window_format(
    formats: &[vk::SurfaceFormatKHR],
) -> Option<(vk::Format, gpu::vk::Format, ColorType)> {
    // Source colors already contain their display encoding. An sRGB attachment
    // would apply a second transfer function to untagged source pixels.
    [
        (
            vk::Format::B8G8R8A8_UNORM,
            gpu::vk::Format::B8G8R8A8_UNORM,
            ColorType::BGRA8888,
        ),
        (
            vk::Format::R8G8B8A8_UNORM,
            gpu::vk::Format::R8G8B8A8_UNORM,
            ColorType::RGBA8888,
        ),
    ]
    .into_iter()
    .find(|(format, _, _)| {
        formats.iter().any(|candidate| {
            candidate.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
                && (candidate.format == *format || candidate.format == vk::Format::UNDEFINED)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_extent_overrides_window_and_zero_defers_allocation() {
        let size = |width, height| vk::Extent2D { width, height };
        let requested = size(960, 300);
        let mut caps = vk::SurfaceCapabilitiesKHR::default()
            .current_extent(size(640, 480))
            .min_image_extent(size(32, 360))
            .max_image_extent(size(800, 600));
        assert_eq!(image_extent(&caps, requested), Some(size(640, 480)));
        caps.current_extent = size(0, 0);
        assert_eq!(image_extent(&caps, requested), None);
        caps.current_extent = size(u32::MAX, u32::MAX);
        assert_eq!(image_extent(&caps, requested), Some(size(800, 360)));
        caps.max_image_extent = size(0, 0);
        assert_eq!(image_extent(&caps, requested), None);
    }

    #[test]
    fn immediate_request_uses_only_advertised_alternatives_to_fifo() {
        use vk::PresentModeKHR as Mode;
        let modes = [Mode::FIFO, Mode::MAILBOX, Mode::IMMEDIATE];
        assert_eq!(present_mode(&modes, false), Mode::FIFO);
        assert_eq!(present_mode(&modes, true), Mode::IMMEDIATE);
        assert_eq!(present_mode(&modes[..2], true), Mode::MAILBOX);
        assert_eq!(present_mode(&modes[..1], true), Mode::FIFO);
    }

    #[test]
    fn encoded_pixels_need_matching_unorm_channel_order() {
        let format = |value| {
            vk::SurfaceFormatKHR::default()
                .format(value)
                .color_space(vk::ColorSpaceKHR::SRGB_NONLINEAR)
        };
        for (raw, skia, color) in [
            (
                vk::Format::R8G8B8A8_UNORM,
                gpu::vk::Format::R8G8B8A8_UNORM,
                ColorType::RGBA8888,
            ),
            (
                vk::Format::B8G8R8A8_UNORM,
                gpu::vk::Format::B8G8R8A8_UNORM,
                ColorType::BGRA8888,
            ),
        ] {
            assert_eq!(window_format(&[format(raw)]), Some((raw, skia, color)));
        }
        assert!(window_format(&[format(vk::Format::B8G8R8A8_SRGB)]).is_none());
        assert!(window_format(&[format(vk::Format::UNDEFINED)]).is_some());
    }
}
