# Skia 桌面 GPU

[文档](README.zh-CN.md) · [English](skia-gpu.md) · [依赖及体积实测](skia-dependency-results.zh-CN.md)

桌面窗口默认用 Skia CPU。应用启用 `ruvis/skia-gpu` 后，可在创建窗口前调用 `scene.prefer_skia_gpu(true)`。桌面 GPU 由 Skia Ganesh 在 Vulkan 1.1 上绘制。平台库 `ruvis-skia` 使用 ash 与 ash-window 管理设备、窗口交换链和跨接口同步。应用不需要随附图形驱动 DLL。

```sh
cargo run --locked -p ruvis --features skia-gpu --example grid -- --skia-gpu
cargo run --locked -p ruvis --features skia-gpu --example skia_gpu -- --verify
```

第二个示例用于 Windows 读回对照。Windows 从系统目录载入 Vulkan。Linux 需要 Vulkan 加载器、图形驱动与匹配的 X11 或 Wayland 窗口扩展。macOS 需要 Vulkan 加载器与 MoltenVK。窗口使用支持呈现的图形队列、RGBA8 或 BGRA8 UNORM 和非线性 sRGB 色彩空间。仅 sRGB 附件、单独呈现队列或不支持的合成模式会触发明确的错误。未实测的平台以平台验证记录为准。

## 接入与诊断

外部 RGBA8 像素可通过[位图表面](surfaces.zh-CN.md)提交。[`texture` 协议](textures.zh-CN.md)独立管理槽位租约，Ruvis 不提供共享纹理导入。

- 使用 `Scene::set_skia_gpu_adapter(Some(luid))` 选择当前 Windows 硬件。请在启动时重新枚举 LUID。未指定时优先独显。默认排除 CPU 设备，软件 Vulkan 测试需显式设置 `RUVIS_ALLOW_SOFTWARE_VULKAN=1`，结果单独记录。
- `SkiaGpuRenderer::new(adapter)` 用于严格离屏绘制。桌面可自动回退 CPU，检查 `Stats::gpu_renderer` 和 `gpu_fallback`。测试可在子进程设置 `RUVIS_DISABLE_VULKAN=1` 模拟初始化失败。
- Windows 上同一事件线程可按适配器保留设备，各窗口独立创建 Ganesh 上下文。设备预热只移交无窗口、无上下文的设备。设置 `RUVIS_SKIA_GPU_TRACE=1` 查看创建和复用，`gpu_display_reused` 记录是否复用。设备失效后可调用 `request_skia_gpu_reset()` 并安排重绘。
- 保留离屏图像，窗口每次提交覆盖整个交换链图像。窗口缩放、即时呈现模式切换或交换链过期会重建交换链。最小化或窗口为空时释放交换链。
- 只有显式读回会更新 CPU 图像。异步读回每个渲染器最多一个请求，返回提交时的尺寸和自顶向下的 RGBA8。设备计时最多四组在途，结果是队列两个时间戳之间的间隔，可能包含等待宿主提交的时间。`vk_present_time` 包含取得窗口图像、绘制和入队的主机时间。
- 旧版应用图集和程序二进制缓存已移除。对应专属计数为零，不能用来估算 Ganesh 内部上传、内存或缓存命中。当前不提供 Vulkan 局部呈现。[浏览器宿主](web-settings.zh-CN.md)仅使用 Skia CPU。

## 接口变化

桌面特性为 `skia-gpu`，离屏使用 `SkiaGpuRenderer`，主机呈现时间见 `vk_present_time`。历史 ANGLE 与浏览器 GPU 数据仅适用于原测量版本。详见[迁移记录](skia-migration.zh-CN.md)。
