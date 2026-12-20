# 宿主集成与能力查询

[文档导航](README.zh-CN.md) · [English](integration.md)

宿主创建场景、持有应用状态并提交更新。Ruvis 提供 Rust 接口，各项能力有独立的版本号。使用可选操作前先查询当前构建的能力清单。下表列出常用能力。

[CONTRACT_VERSION / CAPABILITIES](../crates/ruvis/src/ui/contract.rs)

启用 `ui` 后检查 `CONTRACT_VERSION` 和 `CAPABILITIES` 中所需能力的名称及 `u16` 版本。版本描述当前源码的 Rust 接口，句柄仅在所属场景有效，不承诺稳定的二进制 ABI。默认构建只提供几何能力。

| 能力 | 版本 | 输入与默认值 | 读取与事件 |
|---|---:|---|---|
| desktop-events | 1 | [原生状态与关闭决策](desktop.zh-CN.md#原生状态与关闭决策)，需 `window` 特性 | 独立窗口快照、显示器枚举与延迟关闭确认。 |
| listener-lifecycle | 1 | [监听器生命周期](input.zh-CN.md#监听器生命周期) | `unlisten(id)` 仅卸载指定的有效注册。 |
| text-metrics | 1 | `text_metrics(h, width)` | 逻辑像素下的首行基线、宽度和高度 |
| multiline | 1 | `text_area`、`Edit::Up/Down`、`place_caret_at` | 折行、选区、组合输入与历史 |
| scene-collection | 1 | `set_paint_only_updates`、`set_collection_pruning`，默认均开启 | 纯绘制变更可跳过布局，硬裁剪持续为空时可跳过后代收集。保留句柄与布局。开启计时后可查看 `Stats::collected`、`Stats::culled_roots`。 |
| scroll-xy | 1 | `scroll_axes`、`scroll_xy`、`wheel_xy`、`reveal` | `horizontal_range`、`scrollbars` |
| list-navigation | 1 | [按索引或键直接定位](lists.zh-CN.md#直接定位) | 使用最近测得的视口高度，无正高度时延后定位。 |
| keyed-list | 1 | `keyed_list`、`update_keyed` | `keyed_row` 查询已挂载行 |
| overlay-stack | 1 | `overlay(owner, w, h, visual, modal, side)` | `active_popup`、`dismiss` |
| gestures | 1 | `on_gesture`、`gesture`、`dispatch_at` | 从目标向祖先冒泡 |
| canvas | 1 | `Canvas`、`resources::PathBuilder`、`set_clip_radius` | 共享位图与子树圆角裁剪 |
| image-cache | 1 | `Image::decode_async`、`ImageCache`、`set_image_fit` | 工作线程返回结果与位图字节数 |
| image-layout | 1 | `Image::intrinsic_size`、`set_image_position`、`set_image_background`、`set_image_alt` | 逻辑尺寸、像素与非交互图像语义 |
| easing | 1 | `transition_eased` | 各属性独立时钟 |
| semantics | 1 | `semantic_parent`、`Role` | 按作用域生成语义层级 |
| windows | 1 | `desktop::run_windows`、`WindowSpec`、`Wake::command` | 需要 `window` |
| composition | 1 | `ui` 支持分组透明度、双端点线性渐变、仿射变换和时钟过渡。 | `local_point`、`Stats::composition_bytes`，详见[合成规则](style-api.zh-CN.md)。 |
| stacking | 1 | `ui` 提供 `Scene::set_z_index(handle, i32)`，默认值为零。 | 绘制顺序、命中与 Tab 顺序按显示列表更新。 |
| frame-hook | 1 | `desktop::run_with_frame(title, scene, activate, before_render, on_present)` 需要 `window`。 | 参见[同帧更新示例](../crates/ruvis/examples/frame.rs)。 |
| native-style | 1 | `ui` 提供隐藏、裁剪、自动滚动、面板、文本、状态和外观。系统外观跟踪需要 `window`。 | [调用方式和限制](style-api.zh-CN.md) |
| vector | 2 | [Visual::Vector](vectors.zh-CN.md) | 几何、绘制、变换与路径命中 |
| path-submission | 2 | [绘制模式和渲染后端](path-submission.zh-CN.md) | 直接路径、有序分段与整瓦片回退 |
| canvas2d | 6 | [Canvas2D 即时绘图](canvas.zh-CN.md) | 路径、文字、图片、合成和像素访问 |
| drawing | 4 | [带空间索引的绘图与编辑器视口](drawing.zh-CN.md) | 保留图元、相机、选择、滤镜和图块更新 |
| affine-matrix | 1 | [带空间索引的绘图与编辑器视口](drawing.zh-CN.md) | 可继承的逻辑矩阵与双向坐标换算 |
| region-export | 1 | [带空间索引的绘图与编辑器视口](drawing.zh-CN.md) | 透明世界区域、RGBA8 与 PNG |
| virtual-grid | 1 | [Scene::virtual_grid](grid.zh-CN.md) | 可见槽位、合并范围、选区与表格语义 |
| scene | 1 | `Scene::new` 接受物理宽高和缩放，初始白底、空根节点 | 句柄、挂载与销毁 |
| layout | 1 | 替换 Taffy `Style`，默认 Flex，逻辑像素 | `properties`、物理边界与裁剪区域 |
| paint | 1 | Empty、Panel、Text、Picture，默认强调色 RGB 16655D | 属性、像素、帧失效区域 |
| batch | 1 | `apply` 先检查句柄和视觉参数，再按顺序写入 | 布局与视觉写入、强调色变化，拒绝的批次不产生写入 |
| input-devices | 1 | 触点捕获、光标继承、快捷键和小数滚轮位移 | [输入设备、选区与数据传递](devices.zh-CN.md) |
| drag-transfer | 1 | 剪贴板适配器、拖动源、接收区与跨窗口交接 | [输入设备、选区与数据传递](devices.zh-CN.md) |
| system-clipboard | 1 | `clipboard` 启用系统文本剪贴板 | [输入设备、选区与数据传递](devices.zh-CN.md) |
| text-selection | 1 | 普通文字与编辑器字素范围 | [输入设备、选区与数据传递](devices.zh-CN.md) |
| auto-scroll | 1 | 时钟驱动的边缘滚动 | [输入设备、选区与数据传递](devices.zh-CN.md) |
| accessible-ranges | 1 | 虚拟单元格查询、主动播报和编辑器选区动作 | [输入设备、选区与数据传递](devices.zh-CN.md) |
| input | 1 | `control` 注册名称和角色，`dispatch` 接收指针、焦点和键盘命令 | 焦点、捕获、激活句柄 |
| editor | 1 | `text_field` 初始化，`Edit` 按字素簇编辑 | SetText 表示初始化，Edited 表示已提交内容变化 |
| scroll | 1 | 垂直滚动和定高列表，初始偏移为零 | 当前范围和主动滚动事件 |
| popup | 1 | 模态弹层，初始关闭 | 弹层句柄、焦点与销毁 |
| clock | 1 | 非零时间间隔，初始无定时器 | 下一截止时间、推进和取消 |
| trace | 1 | `trace(limit)` 开启有界队列，默认关闭 | 借阅、取走记录和读取快照 |
| desktop | 1 | 启用 `window`，等待式窗口、唤醒、模拟输入、调整尺寸和关闭 | 呈现回调提供场景、统计和代理 |

先挂载和注册控件，再调用 `render`。`snapshot` 包含可见几何、语义、滚动、焦点和已提交文本，应按应用数据处理。通过 `properties` 读取布局与视觉属性，通过 `pixels` 单独复制像素。输入返回的激活句柄只处理一次。程序调用 `edit` 与键盘走相同编辑路径，重置字段及其历史用 `text_field`。

事件记录不保存文本内容，覆盖路由和写入，不包含全部平台原始消息。序号从 1 开始，队列溢出时旧记录丢失，发现断号应重新获取快照。桌面呈现回调可通过 `records` 和已读序号跟踪增量。后台调用 `Wake::update` 返回成功仅代表入队。过期句柄导致整批拒绝，代理关闭后应停止发送。

运行 `cargo run --locked --features ui --example trace` 可观察 Down → Focus → Up → Activate → Semantics → Accent → Frame。[集成测试](../crates/ruvis/tests/contract.rs) 验证顺序、溢出、过期批次、物理边界和不依赖字体的像素快照。[桌面测量示例](../crates/ruvis/examples/settings/measure.rs) 验证延迟输入和关闭后拒绝更新。

## 选择 Cargo 特性

无特性时仅支持几何和损伤追踪。`ui` 预设包含 `ui-core` 和四种静态图像格式。`desktop` 在此基础上加入原生窗口、系统无障碍及全部剪贴板格式。需要精简时直接选取单项特性。

| 特性 | 包含能力 | 未启用时 |
| --- | --- | --- |
| `ui-core` | 布局、输入、文字、语义状态、Drawing、Canvas2D 和原始 RGBA | 所有 UI 特性均依赖此项 |
| `window` | 桌面软件渲染窗口及 `ui-core` | 仍可用 `ui-core` 离屏绘制 |
| `svg` | SVG 解析与光栅化 | SVG 解码返回 `Error::Image` |
| `png` | PNG 解码、导出及截图 | 包括 `Scene::save` 在内的 PNG 操作返回 `Error::Image` |
| `jpeg`、`webp` | 分别启用对应编解码器 | 已关闭的格式返回 `Error::Image` |
| `clipboard` | 窗口、编辑器文本快捷键及系统剪贴板 | 不提供 `desktop::SystemClipboard` |
| `clipboard-files`、`clipboard-image` | 各自包含 `clipboard` 和相应传输格式 | 已关闭的传输格式返回错误 |
| `accessibility` | 窗口及原生 AccessKit 适配器 | 保留 Scene 语义，但辅助技术无法通过原生适配器查询 |

使用本地源码时，可在应用清单中按需选择。

```toml
[dependencies.ruvis]
path = "../Ruvis/crates/ruvis"
default-features = false
features = ["window", "svg", "png", "clipboard-files", "accessibility"]
```

通过 `ui::CAPABILITIES` 查询 `image-svg`、`image-png`、`image-jpeg`、`image-webp`、`system-clipboard`、`clipboard-files`、`clipboard-image` 和 `native-accessibility`。这些标识表示编译时支持，运行时打开系统剪贴板仍可能失败。

Cargo 会合并各依赖请求的特性。用 `cargo tree -e features -i ruvis` 核对。`gles` 会启用 `desktop`，而 `webgl2`、`complex-scripts`、`media` 和 `authoring` 会启用 `ui`。SVG 可能通过 resvg 间接引入 PNG，图片剪贴板也可能引入 image 库。关闭公开格式不保证移除所有间接依赖，体积应按相同构建配置比较最终可执行文件。

运行 `python tools/feature_matrix.py` 分别验证各组合的依赖和行为。使用 `cargo run --locked -p ruvis --release --example frame --features window` 验证原生窗口，示例会自行关闭。再将特性换成 `desktop` 验证完整预设。

文字仍属于 UI 核心。Parley 与 Swash 共享字体表读取库。

## 同级节点顺序

通过 `Scene::child_order(parent)` 读取直接子节点的顺序。调用 `Scene::reorder_children(parent, &order)` 时传入所有直接子节点，每个句柄恰好出现一次。此操作保留句柄和节点生命周期。新增、移除或跨父节点移动需要单独处理。

[场景所有权与帧生命周期](architecture.zh-CN.md) · [外部窗口与位图表面](surfaces.zh-CN.md) · [共享纹理与同步](textures.zh-CN.md)
