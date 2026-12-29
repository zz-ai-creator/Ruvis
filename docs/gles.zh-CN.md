# Windows GLES 与 ANGLE D3D11

[文档导航](README.zh-CN.md) · [English](gles.md)

> **历史记录**　以下命令、部署依赖和测量值仅适用于原后端。当前桌面后端请参阅 [Skia GPU](skia-gpu.zh-CN.md) 和[迁移核验记录](skia-migration.zh-CN.md)。

## 启用窗口

使用 `cargo build --locked -p ruvis --features gles --example gles` 构建。选择可信、架构匹配且支持 D3D11 与 GLES 3 的 [ANGLE](https://github.com/google/angle) 构建，将配套的 `libEGL.dll` 和 `libGLESv2.dll` 放到可执行文件旁，并提供该构建所需的运行库。再分发时保留其许可证和第三方声明。crate 不携带 ANGLE 二进制文件。程序目录仅应放置受应用控制的可信二进制文件。

```rust
#[cfg(all(feature = "gles", windows))]
fn configure(scene: &mut ruvis::ui::Scene, adapter: Option<u64>) {
    scene.set_angle_adapter(adapter);
    scene.prefer_angle(true);
}
```

示例假定应用将自己的 `gles` 特性转发给 `ruvis/gles`。该特性同时启用桌面支持。每个场景可独立选择，默认软件渲染。显卡参数为当前 DXGI LUID 的高低 32 位合成的 64 位值。传入 `None` 使用 ANGLE 默认选择，重启后重新枚举。指定 LUID 需要 [EGL_ANGLE_platform_angle_d3d_luid](https://github.com/google/angle/blob/main/include/EGL/eglext_angle.h)。通过 `Stats::gpu_renderer` 和 `gpu_fallback` 核对实际路径。Linux 和 macOS 分别可选实验性的 Vulkan 和 Metal 路径。几何核心不依赖驱动。

## 帧与资源所有权

UI 线程准备布局和损伤，在同步提交期间借用绘制命令。`ruvis-gles` 的桌面驱动模块隔离原生图形调用。每个窗口独立拥有上下文、图集和可复用的快照纹理。事件线程按显卡共享显示连接。调整大小时重建窗口表面，挂起时释放资源。

### 保留颜色缓冲与提交

当 EGL 声明支持 [EGL_NV_post_sub_buffer](https://registry.khronos.org/EGL/extensions/NV/EGL_NV_post_sub_buffer.txt) 时，宿主在创建表面时请求扩展，并查询实际支持情况。支持的表面会保留颜色缓冲。渲染器直接在缓冲中清除并重绘各个不相交的损伤区域，将其外接矩形从左上角坐标转换到 EGL 的左下角坐标后一次提交。整窗更新也使用同一接口，确保后续局部更新能继续使用已有像素。窗口重新露出且无损伤时提交完整保留图像。交换间隔保持不变。

其他表面使用独立的 RGBA8 帧缓冲，在交换前完整复制到默认目标。该路径在 4K 下需要约 31.6 MiB 的额外颜色纹理。局部提交省去应用端的整画布复制，驱动和桌面合成器仍可能复制像素或等待前序工作。通过 `Stats::gpu_partial` 核对当前路径。

### 填充与透明组

无装饰的不透明根面板直接提供清屏颜色。无边框、无圆角且达到 131,072 个物理像素的矩形使用精简着色器。顶点阶段计算角点在渐变轴上的投影，片元阶段对插值后的因子限幅，再混合预乘色。其余图元共享通用着色器。管线切换、快照、图集回绕或累计 4,096 个实例时提交批次。

对带组透明度的普通矩形面板，先求损伤范围内可见后代及阴影的外接矩形。外围最多拆为四块互不重叠的矩形，保留原渐变坐标并直接应用透明度。仅内部区域需要保存背景。内部填充和后代绘制完成后，再将背景混回一次。没有可见后代时直接混合。圆角裁剪、焦点环、滚动条和装饰继续使用通用快照路径。每个活动嵌套深度使用一张临时纹理，每上下文快照池总计最多 3,200 万像素。

### 图集增长

仅有纯色图形的场景使用单像素占位纹理。首个字形或光栅资源触发分配方形 RGBA8 图集，起始边长至少 512 像素（1 MiB）。逐行分配空间不足时先提交待绘实例，清除旧位置缓存，将边长翻倍，最大 2,048 像素（16 MiB）。达到上限后回绕复用。字形键包含字体、字号、亚像素位置和颜色。图像与编辑器使用保留句柄，重新光栅化后再上传。`Stats::gpu_atlas_bytes` 记录当前像素容量。软件缓存预算不含 GPU 资源、呈现缓冲和驱动分配。

## 边界与恢复

- Windows 路径使用不透明画布。不支持的仿射变换会使普通场景使用软件渲染，共享 D3D11 纹理需要硬件路径。移除变换后可在下一个符合条件的帧恢复 GLES。
- 单项图集资源任一边不能超过 2,048 像素。快照需求过大、资源分配失败或提交错误可能触发重试和软件回退。初始化失败或连续失败后保持软件模式。如需重试，先关闭 GPU 偏好呈现一帧，再重新启用。
- 查看 `Stats::gpu_batches`、`gpu_uploads` 和 `composition_bytes`。最后一项记录活动快照像素开销。`Scene::render()` 保持软件绘制语义。常规 GPU 帧不会同步更新 `pixels()` 或 PNG 输出。仅在同步诊断时打开 `set_angle_readback(true)`。
- 显存用量、物理拔卡、呈现期间驱动重置和跨屏迁移需专项硬件验证。提交耗时可能包含驱动等待，不含后续屏幕扫描。

## 复测

Windows 下运行构建好的示例并传入 `--verify`，可添加 `--luid=<十进制数值>`。示例对照 CPU 和 GPU 的 RGB 数值，强制绘制变换帧再恢复。在不放置运行库 DLL 的独立目录中传入 `--expect-software`。通过 `cargo test --workspace --all-features --locked` 验证无窗口行为。运行 `cargo test -p ruvis --lib --features gles --locked --no-run` 找到单元测试可执行文件，将其放在两份 DLL 旁，传入 `--ignored swap_failure_replays_then_falls_back`。该测试还覆盖同一显示连接上的双上下文、窗口关闭和字形复用。错误在交换缓冲前注入，未模拟物理拔卡。

## ANGLE 离屏渲染

Windows 启用 `gles` 后，`scene.render_angle() -> Result<Stats, String>` 会创建无窗口的 D3D11 上下文，绘制完整一帧并同步读回 `scene.pixels()`。通过 `Stats::gpu_renderer` 查看实际适配器。两份 ANGLE DLL 需放在可执行文件旁。活动窗口和离屏截图共用同一事件线程。设备不可用、其他线程正在使用设备或场景不受支持时，接口返回错误。诊断调用后下一帧会完整重绘。`scene.render()` 仍使用软件渲染。

Skia Ganesh 负责 GPU 光栅化。Ruvis 将边框的分色几何、圆角裁剪和图层组合提交给 Skia，ANGLE 提供图形上下文和呈现。

[平台后端与运行检查](platforms.zh-CN.md) · [共享纹理与同步](textures.zh-CN.md)
