# 未实现与未验证能力

[文档导航](README.zh-CN.md) · [English](limitations.md)

本文说明当前源码的能力边界。使用已发布的包时，请核对启用的 Cargo 特性和[集成契约](integration.zh-CN.md)。原生接口和宿主映射可能在不同时间提供。定位差异时，先检查宿主的计算值和实际调用。

## 平台限制

| 范围 | 当前限制 | 应用接入建议 |
| --- | --- | --- |
| 原生 Skia GPU | 需要 Vulkan 1.1 和兼容驱动。窗口还需支持呈现的图形队列，以及 RGBA8 或 BGRA8 UNORM 交换链。 | 核查[平台表面](platforms.zh-CN.md)和两种探针模式。Linux 的 X11 与 Wayland 分别验证。 |
| 嵌入窗口与纹理 | 原生子窗口仅支持 Windows。`texture` 仅管理所有权，Ruvis 不提供共享纹理导入。 | 通过位图表面提供非预乘 RGBA8 并计入 CPU 复制成本。 |
| 浏览器 | 仅支持 Skia CPU。 | 使用带 Canvas 2D 的[浏览器宿主](web-settings.zh-CN.md)。 |
| 文件选择（CSS-48） | `Wake::pick_files` 在 Windows 打开系统选择器，其他平台报告失败。 | 按请求 ID 匹配结果，区分取消和失败，由宿主管理文件授权。 |
| 文件剪贴板 | `Transfer::Files` 传递路径，不携带系统剪切或移动意图。 | 检查平台错误。Linux 需保持剪贴板实例存活。不能凭复制的路径推断用户已授权删除源文件。 |
| 系统环境（CSS-28、CSS-30） | Windows 桌面提供可选的强制颜色、系统调色板、指针精度及悬停能力。主设备信息可能未知。 | 通过 `Scene::system_environment()` 读取，使用 `on_system_environment` 订阅变化。保留未知状态，不能用最近一次输入推断设备能力。 |
| 系统光标（CSS-22） | `Cursor` 缺少内置的等待、帮助和后台忙碌形状。 | 自定义光标图像上限为 256 × 256 像素。 |

详见[平台后端](platforms.zh-CN.md)、[渲染表面](surfaces.zh-CN.md)、[纹理协议](textures.zh-CN.md)和[输入设备](devices.zh-CN.md)。

## 文字、布局与无障碍

- [文字排版与编辑器](text-editor.zh-CN.md) 行内方向需显式设置。竖排、混合层级与浮动组合仍需验证。
- 逐段轴值需字体实际支持。
- CSS-22 · 普通文字用 `set_selectable`，编辑器用 `set_editor_selectable`。
- AccessKit 按行报告范围。部分裁剪行的逐字几何与真实读屏器仍需验证。

详见[行内布局](inline.zh-CN.md)、[编辑器](editor.zh-CN.md)和[无障碍](accessibility.zh-CN.md)。

## 绘制与性能

| 范围 | 未解决的问题 | 核查方法 |
| --- | --- | --- |
| 高斯模糊（历史 ANGLE） | Intel ANGLE 在 320 × 224 独立场景中使用 σ = 12 时，两帧分别与软件相差 572 和 592 个像素。两种滤镜实现都出现该差异。 | 用相同输入和边缘模式对照软件渲染。逐像素断言与计时分开执行。 |
| Vulkan 呈现 | 保留的 GPU 图像完整绘制到取得的交换链图像中。`gpu_partial` 为假。开启原生同步读回会让 CPU 等待 GPU。 | 记录 `gpu_renderer`、`gpu_fallback`、`gpu_readback_bytes` 和 `vk_present_time`。常规呈现计时应关闭诊断读回。 |
| GPU 合成 | Ganesh 可能合并或拆分逻辑效果步骤，不同后端对同一操作仍可能有画面差异。 | 同时检查 `gpu_effect_passes`、`gpu_effect_fallback_pixels` 和实际像素。同一后端对照局部更新与全量重绘。 |
| 设备启动（历史 ANGLE） | 磁盘缓存初始化仍未通过 30 ms 门禁。Intel 实测 46.35 ms，NVIDIA 实测 249.76 ms。配对测试中 NVIDIA 稳态 P90 从 0.426 升至 0.473 ms。 | 分别记录设备初始化、首次 GPU 绘制完成和首个可见帧。过渡软件帧不能计入 GPU 首绘验收。 |

旧版 ANGLE 测试条件见[设备实测](device-runtime.zh-CN.md)与 [GPU 效果](gpu-effects.zh-CN.md)。[Skia Vulkan](skia-gpu.zh-CN.md) 的启动、内存与像素需重新测量。[Canvas2D](canvas.zh-CN.md) 样例通过的结论不能直接用于 [Drawing](drawing.zh-CN.md)、其他驱动或未测几何图形。

## 宿主集成核查

Ruvis 负责布局、字体测量、绘制和输入。宿主负责 CSS 求值、HTML 默认行为、表单验证和应用操作。下列编号属于 Ruvis，核查项用于区分集成责任，尚未全部归因为引擎缺陷。

- **布局与绘制。** 对照宿主计算值与[原生样式接口](style-api.zh-CN.md)、[行内盒](inline.zh-CN.md)和[图层效果](effects.zh-CN.md)。即使整帧评分达标，行内按钮组也需局部检查换行与基线。列表内按钮（CSS-34）应先比较有无文字标签的结果，再分别检查原生外观、边框和字体度量。
- **控件。** 分别验证确定进度填充、未定进度动画和强制颜色（CSS-36）。滑块（CSS-49）通过 `Role::Slider`、`set_slider` 和 `on_slider_request` 提供范围语义及辅助技术请求。步长、按键、指针捕获和外观由宿主处理。
- **视觉一致性。** 保留原始样式表、标签和阈值。提取独立复现，分别核对原生调用、局部像素和整帧。导入成功、样式生效和像素一致需分别报告。详见[视觉一致性规范](architecture.zh-CN.md#与-chrome-实现视觉对齐)。

## 需要真实环境验证的项目

- 在预编辑、滚动和换行时检查系统输入法候选窗位置。[浏览器输入](web-settings.zh-CN.md)的合成事件无法验证系统候选窗。
- 验证 UI Automation 后接入订阅、运行中切换显示器与 DPI、设备插拔及真实驱动重置后的恢复。
- 记录适配器、驱动、后端和缩放比例。软件 Vulkan、虚拟 Metal 和浏览器 Skia CPU 结果与桌面硬件验证分开报告。
- 将[帧跟踪](profiling.zh-CN.md)与实际呈现的客户区对照。仅凭裁剪矩形无法判定意外溢出。核实采集进程的 DPI 上下文，区分离屏输出和实窗截图。

本地和托管环境的检查范围见[验证分级（英文）](verification.md)。
