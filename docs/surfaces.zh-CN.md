# 外部窗口与位图表面

[文档导航](README.zh-CN.md) · [English](surfaces.md)

外部渲染器需要独立呈现表面时使用原生子窗口。需要参与场景裁剪、层叠和透明度合成时使用位图。位图输入为非预乘 RGBA8 数据。

## 外部呈现

启用 `ui` 后可通过 `surface-layout` 第 1 版查询几何能力。Windows 上启用 `desktop` 后还提供 `surface-hwnd` 第 1 版。离屏渲染只计算布局，不创建系统窗口，也不触发呈现回调。

使用尺寸确定的叶节点，或提供有限且为正的固有尺寸。每个注册对象只能移交给一个节点。呈现线程可以保留目标的克隆。

```rust
use ruvis::ui::{Error, Handle, ImageFit, Scene, Surface, SurfaceTarget};

fn bind(scene: &mut Scene, node: Handle,
        present: impl FnMut(Option<SurfaceTarget>) + Send + 'static) -> Result<(), Error> {
    scene.set_surface_intrinsic(node, Some([640., 360.]))?;
    scene.set_image_fit(node, ImageFit::Contain)?;
    scene.set_image_position(node, [0.5, 0.5])?;
    scene.set_surface(node, Some(Surface::new(present)))
}
```

桌面端首次可见时，UI 线程在实际宿主下创建子窗口。专用工作线程调用回调并传入 `Some(target)`。启动呈现器后应立即返回。在后续帧中读取 `target.layout()` 获取滚动、缩放和尺寸变化。隐藏节点保留窗口身份。子窗口不接收指针操作，由场景处理输入。

替换、显式调用 `set_surface(node, None)`、移除节点或正常关闭宿主时，子窗口先隐藏，目标变为失效状态。同一工作线程收到 `None`。回调返回前应停止呈现并释放所有依赖该窗口的资源。释放期间宿主继续处理消息。若回调始终不返回，窗口无法正常结束。不得销毁借用的窗口或更改其父级。保留目标的克隆不会延长窗口寿命。解绑后若不再需要固有尺寸，请另行清空。

矩形依次表示左、上、宽、高。逻辑内容区扣除内边距、边框和预留滚动条。适配区域包含裁剪掉的像素。可见区域为适配区域、内容区与祖先裁剪区域的交集。`pixels()` 返回完整目标在宿主客户区中的物理矩形。`local_clip()` 返回相对子窗口的物理裁剪矩形。将客户区物理坐标除以 `scale` 后再传给 `host_to_source`。双向转换在可见范围外均返回 `None`。支持 Stretch、Contain、Cover、Natural 和 ScaleDown，定位比例作用于剩余空间，包括负值。

子窗口使用独立原生平面。应使用矩形、不透明且无变换的宿主。部分透明或变换会隐藏子窗口。暂不支持圆角遮罩、场景浮层覆盖子窗口或把外部呈现像素纳入场景截图。

运行 `cargo test -p ruvis --features ui --test surfaces` 验证几何。在 Windows 上运行 `cargo test -p ruvis-surface-win` 验证窗口归属和裁剪。在交互桌面运行 `cargo test -p ruvis --features desktop --lib window_mount_resize_visibility_and_release -- --ignored` 验证挂载、调整尺寸、替换和释放。

## 场景内位图合成

工作线程可使用 `SurfaceBitmap::rgba8(width, height, bytes)` 接管缓冲区，或用 `SurfaceBitmap::from_rgba8(width, height, &bytes)` 复制切片。输入为从上到下紧排的非预乘 RGBA8，最多 3,200 万像素。克隆共享预乘后的数据。每个生产者只保留一帧待呈现数据，槽位从空变为有帧时调用 `Wake::request_redraw()`，在绘制前的帧回调中取帧。离线场景可直接设置帧并渲染。

在空节点或面板节点调用 `scene.set_surface_bitmap(node, Some(frame))` 会替换窗口绑定，帧参与场景裁剪、透明合成和层叠。圆角裁剪使用 `set_clip_radius` 或 `set_clip_radius_ratio`。绑定新窗口会清除位图。位图接口传入 `None` 恢复底层视觉。显式固有尺寸优先用于布局、适配与源坐标，单独清除后恢复使用帧尺寸。同尺寸更新只触发重绘。

布局后读取 `surface_layout` 和 `surface_diagnostics`。变换后的矩形为宿主坐标中的外接框，逆向映射需保留完整布局快照。坐标转换检查矩形裁剪、局部适配框与内容框，不逐像素检查透明度和圆角遮罩。可见性在遮挡判断前计算。重叠表示可能相交，仅当一个后绘制的不透明矩形面板完全覆盖可见区域时才报告完全遮挡。诊断不判断其他系统窗口的遮挡。

运行 `cargo test -p ruvis --features ui --test surface_bitmap` 验证软件路径。Windows 上具备 Vulkan 1.1 硬件驱动时，运行 `cargo test -p ruvis --features skia-gpu --test surface_bitmap -- --ignored --test-threads=1` 验证 [Skia GPU](skia-gpu.zh-CN.md) 路径。交互桌面使用 `cargo test -p ruvis --features desktop --lib bitmap_worker_redraw -- --ignored` 验证工作线程唤醒。

[纹理槽位所有权协议](textures.zh-CN.md) · [图像与资源加载](images.zh-CN.md)
