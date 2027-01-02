# 桌面事件循环与窗口

[文档导航](README.zh-CN.md) · [English](desktop.md)

`desktop::run_interactive` 提供激活和呈现回调。使用 `run_with_frame` 可在绘制前接收应用更新。阻塞 I/O 和解码放在后台线程，通过 `Wake::update` 发送有界批次。返回成功只代表入队，观察呈现场景才能确认结果。

`desktop::run_with_frame` 在窗口尺寸同步之后、布局和绘制之前执行 `before_render: impl FnMut(&mut Scene) + 'static`。回调可以读取输入和外观并更新当前帧。此时几何来自上次布局。回调本身不请求下一帧。成功提交后才调用 `on_present`。运行 `cargo run --features desktop --example frame` 验证鼠标与键盘之间的焦点指示切换。

## 请求 Skia GPU 呈现

启用 `skia-gpu` 特性，进入事件循环前调用 `scene.prefer_skia_gpu(true)`。默认仍用软件渲染。呈现回调中检查 `gpu_renderer`、`gpu_fallback` 和 `provisional`。调用 `set_skia_gpu_readback(true)` 可更新 CPU 可见图像用于诊断，也可能延长呈现时间。`vk_present_time` 包含获取窗口图像、提交 GPU 工作及呈现调用的宿主侧耗时，已计入 `swap_time`。参见 [Vulkan 环境要求](skia-gpu.zh-CN.md)。

Windows 可在开窗时并行准备设备。`set_skia_gpu_prewarm(false)` 会关闭这项准备。`set_skia_gpu_start_delay(n)` 将启动推迟到成功呈现 `n` 帧软件画面后，不主动安排重绘。`set_skia_gpu_retention(duration)` 可在窗口之间保留设备，最长 30 秒，默认零。调用 `request_skia_gpu_reset()` 后还需安排重绘。

## 多窗口

窗口列表在启动时确定，父窗口索引必须在子窗口之前。每个窗口有独立的唤醒目标，关闭拥有者会关闭子窗口。Windows 使用系统拥有者关系，其他平台使用宿主管理生命周期与模态输入。透明标志向系统请求透明窗口，当前软件表面仅提供 RGB，不能保证逐像素桌面透明。拖动必须在有效按压期间发起。AccessKit 提供嵌套语义、值、禁用、展开和选择状态，支持聚焦与激活操作。读屏软件的逐字符编辑操作仍需额外接入。

参见[窗口所有权示例](../crates/ruvis/examples/windows.rs)和[帧回调](../crates/ruvis/examples/frame.rs)。

## 原生状态与关闭决策

使用 `run_windows_with_events(specs, handler)` 管理一个或多个窗口。处理器在 UI 线程接收 `(&Wake, DesktopEvent)`。按 `window_index()` 保存克隆的唤醒句柄，索引在本次运行中固定且不会复用。`open_window` 动态创建的窗口拥有独立句柄。`Opened` 在首次呈现前送达，成功呈现一帧由该窗口的 `presented` 回调确认。

移动、调整大小、焦点、缩放、主题、遮挡事件或窗口命令引起的可观测状态变化通过 `Changed` 通知。命令可能异步完成。即使隐藏或最小化，也可以调用 `query_window()` 获取新的 `Snapshot`。入队成功后如果窗口已销毁，可能收不到回复。仅发生显示器热插拔时可能需要主动查询。位置是外框在桌面上的物理坐标，尺寸是客户区物理像素。最小化坐标和零尺寸不应保存为还原位置。平台未提供的可选值保留为 `None`。显示器索引仅对应一次枚举，之后可能变化。`WindowCommand::Monitor` 使用相对目标显示器物理原点的逻辑偏移。

系统关闭请求和 `request_close()` 都会触发 `CloseRequested(id)`。处理器返回 `Allow`、`Cancel` 或 `Defer`。延迟确认时，在同一窗口句柄上调用 `resolve_close(id, allow)`。等待期间合并重复请求，跨窗、重复或过期的回复无效。被模态窗口阻塞的所有者忽略关闭请求。直接调用 `close()`、原生窗口已销毁或随所有者关闭时不再拦截。所属子窗口先于所有者收到 `Closed`。独立窗口可继续运行。

执行 `cargo run -p ruvis --features desktop --example window_events` 运行[窗口生命周期检查](../crates/ruvis/examples/window_events.rs)。追加 `-- --native-close` 后关闭首个窗口一次，可验证系统关闭请求。

## 窗口最小化

桌面宿主在窗口最小化或系统报告遮挡时暂停呈现和动画刷新。应用定时器仍会运行。恢复时动画按已过时间采样，跳过中间帧。其他窗口独立调度。

连续最小化 30 秒后，宿主释放软件呈现表面。5 分钟后再清理可重建的窗口缓存，包括文字掩码和临时图层。平台发出内存警告时，最小化窗口可以提前执行这两步。单纯遮挡不启动回收计时。还原会取消待执行的回收，编辑状态和在用资源保留。清理缓存时可能释放 Vulkan 渲染器，还原时会全量重绘。软件呈现首次成功覆盖整个客户区后才恢复局部更新。

在交互式 Windows 桌面运行 `cargo run -p ruvis --features desktop --example restore`。[双窗口检查](../crates/ruvis/examples/restore.rs)覆盖定时器、暂停重绘、后台内容变化、还原和调整尺寸。验证 Vulkan 时启用 `skia-gpu`，在 `--` 后传入十进制 DXGI 适配器 LUID。省略 LUID 时示例使用软件渲染。该检查开启回读以验证像素。

[平台后端与运行检查](platforms.zh-CN.md) · [指针、键盘与焦点](input.zh-CN.md) · [损伤、缓存与呈现](rendering.zh-CN.md)

## 跨平台职责

Ruvis 向上提供统一的原生操作、能力查询和回执。平台选择、窗口系统差异、资源生命周期和系统错误归类在 Ruvis 内完成。优先复用已有窗口后端，差异部分才交给平台驱动。未适配的操作在入队前明确报告不支持，已支持但尚无观测值时保留未知状态。上层无需按操作系统分派。Web 与 Electron 标准语义由 Ruvue 维护。

## 桌面驱动能力矩阵

当前 `desktop::capabilities()` 为单一声明来源。下游构建工具从固定快照提取 popup、tray、frame、cursor、work_area，遇到未识别的声明必须停止生成。Windows 实现这五项。macOS 和 Linux 当前均未提供这五项。菜单数据构造、系统主题观测及窗口事件不由这些标志推断。逻辑父子关系和模态输入隔离跨平台，Windows 另设系统所有者和禁用状态。

后续可复用 [winit 窗口接口](https://docs.rs/winit/0.30.13/winit/window/struct.Window.html)。优先补标题和可调整大小观测，再补客户区限制与外框换算。逐窗图标、层级、任务栏和透明度需要各自的能力判定。Linux 的 X11、Wayland 及窗口管理器策略必须在实际会话判定，不能只看编译目标。新增驱动之前应先把动态探测与静态可编译范围分开。
