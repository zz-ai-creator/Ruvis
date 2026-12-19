# Ruvis 集成契约 v1

[文档导航](README.zh-CN.md)

[English](integration.md) · [性能测量](measurements.zh-CN.md) · [Rust 接口](../crates/ruvis/src/ui/contract.rs)

[原生样式能力](style-capabilities.zh-CN.md)

启用 `ui` 后检查 `CONTRACT_VERSION` 和 `CAPABILITIES` 中所需能力的名称及 `u16` 版本。版本描述当前源码的 Rust 接口，句柄仅在所属场景有效，不承诺稳定的二进制 ABI。默认构建只提供几何能力。

| 能力 | 版本 | 输入与默认值 | 读取与事件 |
|---|---:|---|---|
| text-metrics | 1 | `text_metrics(h, width)` | 逻辑像素下的首行基线、宽度和高度 |
| multiline | 1 | `text_area`、`Edit::Up/Down`、`place_caret_at` | 折行、选区、组合输入与历史 |
| scroll-xy | 1 | `scroll_axes`、`scroll_xy`、`wheel_xy`、`reveal` | `horizontal_range`、`scrollbars` |
| keyed-list | 1 | `keyed_list`、`update_keyed` | `keyed_row` 查询已挂载行 |
| overlay-stack | 1 | `overlay(owner, w, h, visual, modal, side)` | `active_popup`、`dismiss` |
| gestures | 1 | `on_gesture`、`gesture`、`dispatch_at` | 从目标向祖先冒泡 |
| canvas | 1 | `Canvas`、`resources::PathBuilder`、`set_clip_radius` | 共享位图与子树圆角裁剪 |
| image-cache | 1 | `Image::decode_async`、`ImageCache`、`set_image_fit` | 工作线程返回结果与位图字节数 |
| image-layout | 1 | `Image::intrinsic_size`、`set_image_position`、`set_image_background`、`set_image_alt` | 逻辑尺寸、像素与非交互图像语义 |
| easing | 1 | `transition_eased` | 各属性独立时钟 |
| semantics | 1 | `semantic_parent`、`Role` | 按作用域生成语义层级 |
| windows | 1 | `desktop::run_windows`、`WindowSpec`、`Wake::command` | 需要 desktop |
| composition | 1 | `ui` 支持分组透明度、双端点线性渐变、仿射变换和时钟过渡。 | `local_point`、`Stats::composition_bytes`，详见[合成规则](style-api.zh-CN.md)。 |
| stacking | 1 | `ui` 提供 `Scene::set_z_index(handle, i32)`，默认值为零。 | 绘制顺序、命中与 Tab 顺序按显示列表更新。 |
| frame-hook | 1 | `desktop::run_with_frame(title, scene, activate, before_render, on_present)` 需要 `desktop`。 | 参见[同帧更新示例](../crates/ruvis/examples/frame.rs)。 |
| native-style | 1 | `ui` 提供隐藏、裁剪、自动滚动、面板、文本、状态和外观。系统外观跟踪需要 `desktop`。 | [调用方式和限制](style-api.zh-CN.md) |
| scene | 1 | `Scene::new` 接受物理宽高和缩放，初始白底、空根节点 | 句柄、挂载与销毁 |
| layout | 1 | 替换 Taffy `Style`，默认 Flex，逻辑像素 | `properties`、物理边界与裁剪区域 |
| paint | 1 | Empty、Panel、Text、Picture，默认强调色 RGB 16655D | 属性、像素、帧失效区域 |
| batch | 1 | `apply` 先检查句柄和视觉参数，再按顺序写入 | 布局与视觉写入、强调色变化，拒绝的批次不产生写入 |
| input | 1 | `control` 注册名称和角色，`dispatch` 接收指针、焦点和键盘命令 | 焦点、捕获、激活句柄 |
| editor | 1 | `text_field` 初始化，`Edit` 按字素簇编辑 | SetText 表示初始化，Edited 表示已提交内容变化 |
| scroll | 1 | 垂直滚动和定高列表，初始偏移为零 | 当前范围和主动滚动事件 |
| popup | 1 | 模态弹层，初始关闭 | 弹层句柄、焦点与销毁 |
| clock | 1 | 非零时间间隔，初始无任务 | 下一截止时间、推进和取消 |
| trace | 1 | `trace(limit)` 开启有界队列，默认关闭 | 借阅、取走记录和读取快照 |
| desktop | 1 | 仅 `desktop`，等待式窗口、唤醒、模拟输入、调整尺寸和关闭 | 呈现回调提供场景、统计和代理 |

先挂载和注册控件，再调用 `render`。`snapshot` 包含可见几何、语义、滚动、焦点和已提交文本，应按应用数据处理。通过 `properties` 读取布局与视觉属性，通过 `pixels` 单独复制像素。输入返回的激活句柄只处理一次。程序调用 `edit` 与键盘走相同编辑路径，重置字段及其历史用 `text_field`。

事件记录不保存文本内容，覆盖路由和写入，不包含全部平台原始消息。序号从 1 开始，队列溢出时旧记录丢失，发现断号应重新获取快照。桌面呈现回调可通过 `records` 和已读序号跟踪增量。后台调用 `Wake::update` 返回成功仅代表入队。过期句柄导致整批拒绝，代理关闭后应停止发送。

运行 `cargo run --locked --features ui --example trace` 可观察 Down → Focus → Up → Activate → Semantics → Accent → Frame。[集成测试](../crates/ruvis/tests/contract.rs) 验证顺序、溢出、过期批次、物理边界和不依赖字体的像素快照。[桌面测量示例](../crates/ruvis/examples/settings/measure.rs) 验证延迟输入和关闭后拒绝更新。

## 图像

`Image::decode` 支持 PNG、UTF-8 SVG、JPEG 和静态 WebP。宿主提供字节并安排任务，解码器不读取外部文件或网络资源。图像和缓存均实现 Send 与 Sync，工作线程可通过 `Arc<Mutex<ImageCache>>` 共享缓存。键必须标识不可变的内容版本。LRU 预算覆盖解码后的位图像素，通过弱引用共享仍在使用的 SVG 树。最多保留 1,024 个条目，超过 4,096 字节的键不进缓存。预算不包含使用中的图像、解码临时内存及渲染图层。

`Visual::Picture` 按逻辑像素测量。只确定一个内容尺寸时等比推导另一轴，同时指定两轴时按给定尺寸布局。图像适配范围为扣除边框和内边距后的内容区。Stretch、Contain、Cover、Natural、ScaleDown 分别对应 fill、contain、cover、none、scale-down。定位按剩余空间比例计算，裁剪时剩余空间可为负值，默认居中 [0.5, 0.5]。自然尺寸跟随显示缩放。

同一节点可通过 `set_image_background`、布局边框宽度及 `set_decoration` 设置背景和边框。使用 `set_clip_radius` 指定固定半径，或通过 `set_clip_radius_ratio` 指定相对短边的比例。正方形设为 0.5 时呈圆形。透明度应用到整组。`set_image_alt` 提供不参与 Tab 顺序的 Role::Image，空白或缺省文本会移除图像角色。软件与 GLES 共用栅格图层。

## 文字与表单控件

下列能力的版本均为 1。宿主负责导航目标、表单提交、校验、分组和绑定值。渲染器直接接收角色与样式。

| 能力 | Scene 接口 | 行为 |
| --- | --- | --- |
| `document-roles` | `control`、`button_key` | `Heading(1..=6)` 和 `Form` 描述文档结构，不进入 Tab 顺序。`Link` 在 Enter 按下时激活，空格两沿均消费且不激活。 |
| `text-runs` | `set_text_runs` | 设置文字叶节点的视觉对象后传入 `TextRun` 列表。各段依次拼接。传空列表恢复统一样式并保留当前文字。 |
| `editor-resize` | `text_area`、`set_resize`、`resized_size` | 多行编辑器默认 `ResizeMode::Both`，另可选 `None`、`Horizontal`、`Vertical`。布局后可读逻辑边框盒尺寸，后续布局变更保留用户调整过的轴。 |
| `password` | `text_field`、`set_password` | 首帧前启用。按字素遮罩，覆盖输入法预编辑。受保护字段禁止剪贴板导出，不在快照与无障碍值中提供原文。 |
| `form-indicators` | `set_native_appearance`、`set_select_indicator`、`set_progress` | 先注册角色。复选、混合复选、单选和进度指示可在空视觉或面板上显式启用。选择器箭头可指定颜色或移除。 |

段落共享字体族、对齐、换行和行高。每段文字可指定内容、字号、字重、颜色、斜体和下划线。各段共享塑形、断行、浮动绕排、命中目标与焦点。独立交互区域应使用单独的节点。斜体效果受字体可用性影响。Windows RGB 文字保留字形的小数起点。下划线避墨和可见字形溢出已在 Windows LCD 与 ANGLE 路径验证。

按键先交给 `route_key`，未处理时交给 `button_key`。仅在返回 `Some(true)` 时派发 `Input::Activate`。复选和单选控件在空格释放时激活，通过 `control` 回写选中状态。宿主可组合 `Select(expanded)`、`Option(selected)`、`set_controls` 和锚定弹层，负责活动选项和跳过禁用项。选择器向无障碍树公开列表弹层。进度最大值必须是有限正数，有限进度值限制在有效范围内，传入 `None` 启用不确定进度动画。

拖拽柄位于右下角，拖动时保留焦点。当前不切换系统光标，也不随书写方向镜像。固定尺寸使用 `ResizeMode::None`。Windows 上使用布局内边距的不透明 RGB 面板可通过 `set_editor_subpixel` 请求 LCD 渲染。密码遮罩自动请求，其他不适用的表面保留灰度渲染。展示内容使用 `Editor::display_text`。应用访问器和撤销历史仍保留明文，应避免导出编辑器原始状态或把内容写入日志。

运行 `cargo test -p ruvis --all-features --locked` 验证控件。依赖 ANGLE 的用例需要将运行库放在测试程序旁边，并使用 `--test-threads=1` 单独串行执行。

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

运行 `cargo test -p ruvis --features ui --test surface_bitmap`。Windows 上具备 ANGLE 时启用 `gles` 并追加 `-- --ignored` 验证硬件路径。交互桌面使用 `cargo test -p ruvis --features desktop --lib bitmap_worker_redraw -- --ignored` 验证工作线程唤醒。

## 纹理消费协议 v1

可选特性 `texture` 提供 `ruvis::texture`，不启用 UI、GLES 或平台导入器。调用方在交接前负责注册资源并验证生产端序号。渲染线程为每个源的每个代次建立独立的 `Consumer`。三个槽位各容纳一个已接受的使用权。拒收后由调用方负责清理。

仅对最新可见帧传入 `copy = true`。接受更新序号后，之前等待复制的帧全部转为只回收，即使新帧处于隐藏状态。被替换的帧以 `copy = false` 交接。没有新提交而可见性发生变化时调用 `supersede`。每次 `poll` 对每个待处理槽位执行一次非阻塞尝试。返回 true 时另行调度。尝试上限包含首次尝试。若宿主还限制实际等待时长，到期应关闭该代次。

成功取得同步权后必须释放，跳帧和复制失败时也一样。`Copied` 表示私有复制已提交且共享槽位已释放，`Superseded` 表示未复制就已释放。两者都要求生产者再次取得同步权才能写入。`Retired` 禁止在本代次复用该槽位。卸载或设备丢失时，在丢弃消费端前调用 `close` 结清剩余使用权。设备丢失还需要使后端资源失效，重新注册使用新代次。

运行 `cargo test -p ruvis --no-default-features --features texture --test texture` 验证模拟同步和逐帧核账。

## Windows D3D11 纹理呈现

显式启用 `texture-d3d11` 会启用消费协议和 GLES，单独启用 GLES 不包含纹理导入。Windows 上使用 `Scene::prefer_angle(true)` 选择 ANGLE，可用 `set_angle_adapter` 指定适配器 LUID。变换内容使用空白叶节点。绑定纹理后要求硬件渲染，软件渲染将返回错误。诊断接口 `render_angle` 每次调用都新建上下文并回读像素。

通过 `Scene::set_surface_texture` 绑定 `TextureSurface::new(callback)`。每次请求绘制时，即使没有脏区，回调也会收到临时的 `TextureContext`。不要在回调中阻塞或切换图形上下文。

1. `generation()` 改变时退役旧使用权，重新注册资源。`device()` 返回实际硬件 LUID。`register(slot, owned_handle, size)` 接管复制的 NT 句柄。每代最多三个同尺寸槽，总计不超过 256 MiB。单纹理每轴最多 16,384，最多 3,200 万像素。使用默认资源、单层单采样单级、RGBA8 UNORM、左上原点、非预乘透明度、NT 共享及键控互斥。注册尺寸默认用作固有尺寸，可显式覆盖。
2. 生产者取得键 0、绘制并释放到键 1，然后发布递增序号并唤醒窗口。`D3d11Producer` 提供 CPU 上传辅助接口，`write` 尝试立即取得同步权。仅在拒收后调用 `reclaim`。硬件生产者可直接共享自己的渲染目标。
3. 在渲染线程调用 `accept(frame, copy)`，拒收时由原所有者清理。调用 `poll` 处理已接受帧，若仍有待处理项则另行唤醒。每槽最多尝试四次。隐藏时也需要同步回收。复制帧只需一次 GPU 私有复制，之后采样和重绘不再占用共享槽位。
4. 使用 `set_surface_texture(node, None)` 解绑。回调销毁或代次变化时，宿主需退役剩余使用权。GPU 对象在驱动下次活跃绘制或上下文销毁时释放。切换窗口、位图或纹理会替换旧绑定。

着色器在物理内容框内采样，并在双三次过滤前预乘颜色。分数缩放时浮点计算可能与 CPU 相差一个通道级别。旋转时 GPU 直接反向采样，位图路径再次过滤中间栅格。暂不支持任意控件子树变换。完成复制不代表已显示。

独立的 [Windows 基准](../tools/texture-bench/README.md) 在同一生产者上比较共享纹理和暂存回读。硬件验证时将 `RUVIS_TEST_LUID` 和 `RUVIS_OTHER_LUID` 设为两个不同的十进制硬件 LUID，提供 ANGLE 库，运行 `cargo test -p ruvis --features texture-d3d11 --test texture_d3d11 -- --ignored --nocapture --test-threads=1`。交换适配器后再运行一次。原始差异统计和行为断言应分别检查。

## 同级节点顺序

通过 `Scene::child_order(parent)` 读取直接子节点的顺序。调用 `Scene::reorder_children(parent, &order)` 时传入所有直接子节点，每个句柄恰好出现一次。此操作保留句柄和节点生命周期。新增、移除或跨父节点移动需要单独处理。
