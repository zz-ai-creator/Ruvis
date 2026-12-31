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
| raw-input | 1 | `on_raw_input`、`clear_raw_input`、`listen_scroll_end` | 桌面预派发输入法未接管的按键、鼠标、触点和滚轮。嵌入宿主在默认动作前调用 `preview_pointer` 或 `preview_wheel`，主键释放被拦截时调用 `cancel_pointer_action`。捕获只影响逻辑路由。鼠标 ID 为 `u64::MAX`，主、次、中键位分别为 1、2、4。通过 deadline 和 tick 驱动 120 ms 滚动静默检测。 |
| drag-empty | 1 | `DragOffer::empty`, `DragOffer::effect_allowed`, `DragView::effect_allowed` | 空载荷不声明格式，跳过旧接收器。用 primary() 安全读取可选数据。None 表示尚未设置，实际权限与显式 ALL 相同。 |
| drag-effects | 1 | `listen_drop_effect`, `on_drag_end_effect`, `set_drag_modifiers` | 同进程拖放使用 `with_formats`，最多 32 种有序格式、总计 16 MiB，预览除外。`DragView::types` 全程可读，`get` 仅在 Drop 可读。Ctrl 建议复制，Shift 移动，Alt 或 Ctrl+Shift 链接。无指定操作时依次选择允许的复制、移动、链接。接收者可协商其他允许的操作。Drop 必须返回释放复核选定的操作，不一致或取消时源端收到 None。旧接收者仍可读取主载荷，仅接受复制。新旧结束回调共用一个槽。离屏宿主在移动和释放前设置拖放修饰键。 |
| drag-events | 1 | `on_drag_start`, `on_drag_move`, `on_drag_end` | 从命中叶向上取最近注册源，无角色要求，遵守隐藏、禁用和输入作用域限制。任一轴移动达到四个逻辑像素时启动，回调使用源客户区物理坐标。启动返回 true 时取消且不触发点击或结束。替换载荷仅影响本次会话。后续探测含释放前均通知移动。结束仅一次，报告 Drop 实际返回值，取消或源销毁为 false。移除接收者后仍可换目标。跨窗口无法读取窗口原点时保留最近的源坐标。 |
| popup-events | 1 | `on_popup_cancel_request`, `on_popup_closed` | 仅未被消费的 Input::Cancel 对栈顶弹层发起请求，返回 true 可阻止关闭。每个弹层处置后仅通知一次失效的根句柄和 PopupCloseReason，依赖子层先于所属父层。主动关闭与卸载不触发请求。直接派发 Cancel 的宿主应先处理输入法组合。提示层使用独立回调。 |
| aria-busy | 1 | `set_busy`, `busy` | View.busy 保留未指定、true 和 false 三态。AccessKit 仅传递有效布尔标志。仅在状态变化时记录语义事件。 |
| focus-eligibility | 1 | `focus_eligible` | 布局前查询当前程序化焦点资格。失效或跨场景句柄返回 false，不检查 Tab 顺序和几何。提交时由 `focus_preserving_modality` 重新校验。 |
| element-behavior | 1 | `set_focusable`, `set_keyboard_activation` | 焦点资格与键盘默认激活独立。已注册的 Group 可单独获得焦点，使用 set_tab_stop 控制顺序导航。禁止按钮聚焦后仍保留指针和辅助技术激活。 |
| node-parent | 1 | `node_parent` | 查询直接布局父级，保留匿名及无障碍隐藏节点。根节点、已失效或其他场景的句柄返回 None。 |
| selection-events | 1 | `on_selection_change`, `editor_selection`, `text_selection` | 快照只含有向 UTF-8 字节端点及组合状态。选区变更后、编辑结果回调前通知。折叠仍保留光标，清空普通选区或卸载编辑器发送 None。注册与首次挂载不重放。 |
| clipboard-preview | 1 | `on_clipboard_preview`, `dispatch_clipboard` | 仅粘贴成功读取后提供文本。Cancel 消费动作，Write 将复制或剪切替换为单独写入，并取消粘贴。适配器失败返回 Err 并通知 on_clipboard_error。密码框禁止复制和剪切，只读框禁止剪切和粘贴，均在读写前检查。适用于可信菜单命令及桌面快捷键。直接调用 Edit 或 Clipboard 会绕过该钩子。 |
| activation-preview | 1 | `on_activation_preview`, `clear_activation_preview` | 确认有效释放、键盘激活或显式点击后，回调返回 true 会阻止激活记录和业务回调。此前的按压和聚焦效果保留。修饰键从回调参数读取。 |
| composition-focus-transfer | 1 | `on_composition_focus_transfer` | 显式转焦时在原焦点提交预编辑，密码、指针默认动作和失焦除外。 |
| composition-before-focus | 1 | `finish_composition_before_focus` | 仅完成有效转焦前的预编辑提交，不移动焦点。回调后重新检查目标。 |
| composing-key-route | 1 | `on_composing_key_route` | 启用组合按键预览时，每个按键边沿仅接管一次。返回 true 阻止默认动作。 |
| drag-move-preview | 1 | `on_drag_move_preview` | 移动或释放时返回 true，在探测放置目标前取消拖动。 |
| relative-mask | 1 | `set_relative_mask` | 按局部边框盒解析圆形透明度遮罩，保持布局与命中不变。 |
| composition-start | 1 | `on_composition_start`, `clear_composition_start` | 首次非空、可编辑预编先于 edit-preview 触发。返回 true 跳过该轮预编和提交的 edit-preview，结果为 Prevented。空预编后仍拦截紧接的提交，再次非空则新起一轮。取消或失焦结束拦截。未预编的直接提交沿用原钩子。系统候选窗由平台控制。 |
| edit-preview | 1 | `on_edit_preview`、`on_edit_result` | 受信宿主在 `Scene::edit` 前后接收通知。预编辑和取消不可阻止。Changed 对应受控模型协调前的已提交文字变化。不得记录密码和剪贴板载荷。阻止剪贴板访问须在按键阶段完成。 |
| motion-translate3d-zero | 1 | 有序变换列表内的 `MotionTransform::Translate3d([MotionLength; 2])` 仅表示零深度。独立平移仍使用 `MotionProperty::Translate`。 | 平面几何与命中同 `Translate`。采样保留来源，包括零偏移。Windows 上带滤镜的文字层可按自身栅格边界裁剪直边。显式合成提示沿用原有策略。 |
| motion-finish | 1 | `Scene::finish_motion` | 将单个有限时钟保持在终点，保留填充规则和取消能力。无限循环或无法表示的终点返回 `Error::Invalid`，不改变时钟。 |
| motion-events | 1 | `on_motion_event`、`clear_motion_event` | 安装时可在返回 ID 前同步通知。比较相邻样本还原跨过的迭代边界。After 表示阶段，可能重复。取消、完全替换和卸载分别报告时刻。 |
| click-settings | 1 | `double_click_settings`、`set_double_click_settings` | Windows 桌面读取系统双击时间和双击矩形各轴半径。其他宿主默认 450 毫秒、每轴 4 个物理像素。传入 `None` 恢复默认。 |
| activation-modifiers | 1 | `activation_modifiers`、`dispatch_with_modifiers` | 在激活回调入口复制 Shift、Ctrl、Alt、Meta。桌面鼠标释放和键盘激活使用触发时的状态，普通分派和辅助功能激活均不携带修饰键。 |
| physical-key-listener | 1 | `on_physical_key`、`listen_physical_key` | 与逻辑键监听共用一个槽位，提供可选物理键码，保留输入法与作用域规则。 |
| pointer-events | 1 | `set_pointer_events` | 逐节点应用计算值。排除新的指针命中，保留焦点、捕获和无障碍语义。 |
| system-environment | 1 | `system_environment`, `on_system_environment` | Windows 窗口构建读取高对比度、系统色和指针设备。其他宿主可注入快照。未知与未启用分别表示。 |
| text-effects | 1 | `set_tab_size`, `set_underline_offset`, `set_text_shadows` | 仅普通文字。自定义制表位调整已分行的字距。文字阴影使用文字栅格盒内的缓存图层。 |
| slider | 1 | `set_slider`, `on_slider_request` | 宿主提供范围，处理步长、键盘、捕获及绘制。辅助技术请求不自动更改值。 |
| file-picker | 1 | `desktop::Wake::pick_files` | 仅 Windows 桌面。受信宿主验证用户激活、将 MIME 转成扩展名并隔离路径。返回 true 仅表示入队，回调可能在工作线程执行。 |
| drag-source-modifiers | 1 | `on_drag_start_with_modifiers`, `on_drag_move_with_modifiers`, `on_drag_end_with_modifiers` | 各回调与旧接口共用槽位。最终源端探测与结束使用收到释放事件的窗口修饰键快照。取消保留最近源端采样。 |
| event-coordinates | 1 | Scene::padding_point, Scene::event_screen_origin | 目标内坐标不夹取，桌面输入期间可查询客户区屏幕原点。 |
| layer-effects | 1 | `set_inset_shadow_layers`, `set_precise_layers`, `set_outline_pattern`, `set_layer_style` | [图层效果](effects.zh-CN.md) |
| automatic-outline | 1 | `set_automatic_outline` 指定前景色，传入 `None` 清除外轮廓。 | 按已解析样式绘制，不依赖键盘焦点，支持 `set_outline_offset`。 |
| gpu-effects | 1 | `Scene::set_gpu_effects` | `Stats::gpu_effect_passes` 统计逻辑步骤，Ganesh 可以合并或拆分执行。 |
| gpu-startup | 2 | `SkiaGpuRenderer::prewarm`、`trim_effects` 与 Windows 设备预备 | 检查 `gpu_open_time`、`gpu_display_reused`、`gpu_retries` 及 `provisional`。 |
| skia-gpu | 1 | `Scene::prefer_skia_gpu`、`SkiaGpuRenderer` | [Vulkan 呈现和读回](skia-gpu.zh-CN.md) |
| top-layer | 1 | `set_top_layer`, `top_layers` | [图层效果](effects.zh-CN.md) |
| inline-context | 1 | `set_inline_context, set_inline_baseline, font_strut, inline_lines` | [水平行内格式化与基线](inline.zh-CN.md) |
| inline-text-box | 1 | `set_inline_text_box` | [行内文字盒与行距](inline.zh-CN.md) |
| display-contents | 1 | `set_display_contents` | [透明布局包装盒](inline.zh-CN.md) |
| size-containment | 1 | `set_size_containment` | [隔离固有尺寸](inline.zh-CN.md) |
| paragraph-style | 1 | `set_paragraph_style, clear_paragraph_style` | [词距与换行策略](inline.zh-CN.md) |
| run-styles | 1 | `set_run_styles` | [分段字体、背景和装饰](inline.zh-CN.md) |
| editor-typography | 1 | `set_typography, set_editor_colors` | [编辑器排版与选区颜色](inline.zh-CN.md) |
| text-background | 1 | `set_text_background` | 文字盒底色与字形溢出独立。 |
| visibility | 1 | `set_visibility` | None 继承，显式 true 恢复后代可见性。 |
| scroll-chain-axes | 1 | `set_scroll_chain_axes` | 按横纵轴配置滚轮传递和可选边缘反馈。 |
| element-blur | 1 | `blur_if_focused` | 隐藏前调用。仅当前焦点持有者返回 true，失效句柄报错。保留悬停、捕获与浮层，模态焦点限制仍然有效。 |
| intersection-geometry | 1 | `intersection_geometry`, `IntersectionGeometry` | 布局完成后读取客户区逻辑坐标 x、y、宽、高。传入已解析的上右下左边距，百分比可先传零读取原根宽度。中间裁剪排除根。零面积 Some 包括边界相触。不检测遮罩、兄弟遮挡和圆角。 |
| layout-boxes | 1 | `layout_boxes`, `LayoutBoxes` | 查询最近一次布局，包含离屏盒。首次布局前及 display:none 子树返回 None。内容偏移不含边框，设备尺寸按未滚动、变换前的内容两端分别吸附后相减。仅能查询已挂载节点。 |
| clip-bounds | 1 | `clip_bounds` | 按句柄读取最近的物理绘制裁剪框，不触发布局，不计算像素遮罩或兄弟节点遮挡。 |
| empty-clip | 1 | `Scene::set_empty_clip` | 隐藏整棵子树的绘制并阻止指针命中，保留布局、键盘焦点和无障碍语义。可用凸多边形替换裁剪，或用 `set_clip_polygon(handle, None)` 清除裁剪。 |
| scroll-height | 1 | `Scene::scroll_height` | 按逻辑像素读取最近一次布局的纵向滚动区域高度，包含内边距，扣除边框和水平滚动条。不触发布局，无布局盒时返回 `None`。 |
| pointer-group-gestures | 1 | `set_pointer_click`、`listen_gesture` | 启用指针点击的组在第二次按下时收到 Double，右键按下时收到 Context。坐标为客户区物理像素，组不获得键盘焦点。 |
| pointer-group-drag | 1 | `set_pointer_click` 与 `listen_gesture` | 启用指针点击的组可在不获得键盘焦点时接管 Drag，随后收到 Drop 或 Cancel。接管拖动后释放不触发点击。 |
| overlay-physical-placement | 1 | `OverlayPlacement` | LeftStart 优先向左展开，BottomLeft 和 BottomRight 在下方分别对齐物理左边和右边。三者均忽略局部文字方向，保留视口碰撞处理。BottomStart 仍跟随锚点方向。 |
| overlay-candidates | 1 | `Scene::set_overlay_candidates`、`Scene::selected_overlay_candidate` | 非模态浮层和提示层在平移和像素对齐前按顺序尝试物理方向与对齐方式。优先取首个可容纳位置。若只有主轴能容纳，选交叉轴首边有符号溢出最小者。否则选三边正溢出总和最小者，同分保留原序。CrossAxis 只沿边移动，Tethered 允许重叠且保持锚定，Free 限制双轴。查询返回上次可见布局的零起始索引和候选。更换列表或策略清除结果，空列表恢复原单位置逻辑。视口尺寸上限不变。 |
| web-svg | 1 | `Image::svg_for_web` | SVG 功能启用时按网页规则绘制受支持的小型凸轮廓，其余使用原始 Skia 图片。 |
| overlay-geometry | 1 | `Scene::overlay_geometry` | 单位置和有序候选均可读取有效锚点、实际物理侧及移位后、设备像素吸附前的浮层框。坐标来自最近一次可见布局，以视口逻辑单位表示。查询不触发布局。 |
| overlay-point | 1 | `set_overlay_point` | 独立尺寸弹层和提示可按客户区逻辑点定位。传入 None 恢复锚点定位，保留所属节点生命周期、焦点、翻转与视口限制。 |
| scroll-events | 1 | `listen_scroll`、`unlisten` | 布局后绘制前合并两个轴的逻辑偏移变化。仅范围变化不通知，移除滚动范围后偏移归零。 |
| frame-callbacks | 1 | `request_frame`、`cancel_frame`、`frame_pending` | 布局前执行一次，同批共享时间戳。嵌套请求延至下一次渲染，移除所属节点时取消。桌面可见窗口自动调度，自定义宿主需主动驱动。回调不保证已呈现。 |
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
| frame-pixels | 1 | `request_frame_pixels()` 需要 `window`。 | CPU 窗口默认直接呈现。绘制前请求单次快照，或用 `set_direct_present(false)` 持续读取 CPU 像素。 |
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
| viewport-background | 1 | `Scene::set_viewport_background(light, dark)` 设置根节点背后的浅色和深色 RGB 底色，`viewport_background()` 读取当前值 | 两者默认白色。生效颜色变化才触发整窗重绘，不要求重新布局 |
| scene-capacity | 1 | `Scene::with_capacity(width, height, scale, nodes)` 同时为布局树和节点表预留空间，节点数包含根节点，零表示使用默认容量 | 预留数超过 32,768 时返回 `Error::Invalid`。创建后可超出预留数继续追加节点 |
| layout | 1 | 替换 Taffy `Style`，默认 Flex，逻辑像素 | `properties`、物理边界与裁剪区域 |
| paint | 1 | Empty、Panel、Text、Picture，默认强调色 RGB 16655D | 属性、像素、帧失效区域 |
| batch | 1 | `apply` 先检查句柄和视觉参数，再按顺序写入 | 布局与视觉写入、强调色变化，拒绝的批次不产生写入 |
| input-devices | 1 | 触点捕获、光标继承、快捷键和小数滚轮位移 | [输入设备、选区与数据传递](devices.zh-CN.md) |
| drag-transfer | 1 | 剪贴板适配器、拖动源、接收区与跨窗口交接 | [输入设备、选区与数据传递](devices.zh-CN.md) |
| system-clipboard | 1 | `clipboard` 启用系统文本剪贴板 | [输入设备、选区与数据传递](devices.zh-CN.md) |
| text-selection | 1 | 普通文字与编辑器字素范围 | [输入设备、选区与数据传递](devices.zh-CN.md) |
| auto-scroll | 1 | 时钟驱动的边缘滚动 | [输入设备、选区与数据传递](devices.zh-CN.md) |
| accessible-ranges | 2 | 虚拟单元格查询、主动播报和编辑器选区动作。桌面 SetValue 整体替换文本，可一次撤销，保留焦点。值变化时通过 Edit::Commit 触发可取消的编辑预览及结果回调。密码、只读、禁用、隐藏及输入法组字中的编辑器拒绝写入。 | [输入设备、选区与数据传递](devices.zh-CN.md) |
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

## 圆角面板的小数坐标

旋转面板默认先对齐局部尺寸，再进行变换。在软件绘制中，可在渲染前调用 `Scene::set_panel_subpixel(h, true)`，让自身带有 `Affine` 旋转的纯色圆角 `Visual::Panel` 保留小数边界与旋转中心。损伤范围使用包住轮廓的整数框，指针按轮廓命中。装饰、阴影、渐变、图像、原生控件和编辑器沿用原有绘制方式。关闭此选项后恢复像素对齐。

## 选择 Cargo 特性

无特性时仅支持几何和损伤追踪。`ui` 预设包含 `ui-core`、`text-input` 和四种静态图像格式。`desktop` 在此基础上加入原生窗口、系统无障碍及全部剪贴板格式。需要精简时直接选取单项特性。

| 特性 | 包含能力 | 未启用时 |
| --- | --- | --- |
| `ui-core` | 布局、输入、文字、语义状态、Drawing、Canvas2D 和原始 RGBA | 所有 UI 特性均依赖此项 |
| `text-input` | 单行、密码、多行、选区、输入法及历史记录 | 静态文字仍可选择和复制，编辑控件 API 不参与编译 |
| `large-editor` | `text-input`、行索引、断行缓存及 `set_editor_window` | 多行输入保留完整排版 |
| `window` | 桌面软件渲染窗口及 `ui-core` | 仍可用 `ui-core` 离屏绘制 |
| `skia-gpu` | `desktop` 和 `ruvis-skia` 原生驱动 | `desktop` 仍可使用软件窗口 |
| `texture` | 独立的槽位所有权协议，调用方提供 `SyncBackend` | UI 特性仍可使用位图表面 |
| `svg` | SVG 解析与光栅化 | SVG 解码返回 `Error::Image` |
| `png` | PNG 解码、导出及截图 | 包括 `Scene::save` 在内的 PNG 操作返回 `Error::Image` |
| `jpeg`、`webp` | 分别启用对应编解码器 | 已关闭的格式返回 `Error::Image` |
| `animation` | `webp`、`ui-core`、Skia GIF 与动画 WebP 解码，以及 `Image::decode` 读取 GIF 首帧 | 不提供 `ui::media` 模块 |
| `apng` | `animation`、`png` 和 APNG 解码 | `Animation::decode` 拒绝 PNG 输入 |
| `avif` | `animation` 和静态 AVIF 解码 | `Animation::decode` 拒绝 AVIF 输入 |
| `media` | `ui`、`apng` 和 `avif` | 按需选择各格式 |
| `clipboard` | 窗口及系统剪贴板，编辑快捷键另需 `text-input` | 不提供 `desktop::SystemClipboard` |
| `clipboard-files`、`clipboard-image` | 各自包含 `clipboard` 和相应传输格式 | 已关闭的传输格式返回错误 |
| `accessibility` | 窗口及原生 AccessKit 适配器 | 保留 Scene 语义，但辅助技术无法通过原生适配器查询 |

常规 `ui`、`desktop` 和 `skia-gpu` 内置 PNG、JPEG、SVG 和 WebP。`media` 增加 GIF、APNG、动画 WebP 和静态 AVIF。`window` 与 `vulkan` 可用于不含上述图像格式的精简窗口。

使用本地源码时，可在应用清单中按需选择。

```toml
[dependencies.ruvis]
path = "../Ruvis/crates/ruvis"
default-features = false
features = ["window", "svg", "png", "clipboard-files", "accessibility"]
```

通过 `ui::CAPABILITIES` 查询 `image-svg`、`image-png`、`image-jpeg`、`image-webp`、`animation`、`apng`、`avif`、`system-clipboard`、`clipboard-files`、`clipboard-image` 和 `native-accessibility`。`media` 表示启用了完整预设。这些标识表示编译时支持，运行时打开系统剪贴板仍可能失败。

Cargo 会合并各依赖请求的特性。用 `cargo tree -e features -i ruvis` 核对。`skia-gpu` 会启用 `desktop`，而 `complex-scripts`、`media` 和 `authoring` 会启用 `ui`。Skia 录制和回放 SVG，处理 PNG 与 JPEG。Windows 剪贴板通过 clipboard-win 和 Skia 交换图像，其他平台的图片剪贴板可能引入 image 库。关闭公开格式不保证移除所有间接依赖，体积应按相同构建配置比较最终可执行文件。

运行 `python tools/feature_matrix.py` 分别验证各组合的依赖和行为。使用 `cargo run --locked -p ruvis --release --example frame --features window` 验证原生窗口，示例会自行关闭。再将特性换成 `desktop` 验证完整预设。

`ui-core` 需要 Skia `textlayout` 和内嵌 ICU 数据。`complex-scripts` 只启用 `ui`，不增加独立的排版引擎。参见[文字排版](text.zh-CN.md)。

## 同级节点顺序

通过 `Scene::child_order(parent)` 读取直接子节点的顺序。调用 `Scene::reorder_children(parent, &order)` 时传入所有直接子节点，每个句柄恰好出现一次。此操作保留句柄和节点生命周期。新增、移除或跨父节点移动需要单独处理。

[场景所有权与帧生命周期](architecture.zh-CN.md) · [外部窗口与位图表面](surfaces.zh-CN.md) · [纹理槽位所有权与同步](textures.zh-CN.md)

## 手势监听器生命周期

拖动期间应保持监听器稳定。即使节点句柄不变，再次调用 `on_gesture` 或 `listen_gesture` 也会替换监听器。已接管拖动的旧监听器会收到 `Cancel` 并释放捕获。普通绘制和布局不会替换监听器。同一数据项可原地更新回调读取的共享数据，复用节点切换数据项时应解绑。`Drag` 传递相对按下点的物理像素位移，`Drop` 传递客户区物理像素坐标。

## 绝对定位的弹性布局尺寸

绝对定位的弹性容器在宽度为自动、左右至少一侧未指定时，先按内容测量可增长且基准长度为零的子项，再分配可用宽度。计算以包含块的内边距框为准，扣除滚动条占位、已解析的左右偏移与外边距。指定宽度或左右均受约束时沿用原有布局。

## 软件文字与呈现

桌面 Skia CPU 默认直接绘入窗口缓冲区。上一帧内容有效时可以只重绘损伤区域。尺寸改变、缓冲区失效或切换目标后，首帧完整重绘。直接呈现后 `Scene::pixels()` 为空，使用 `save()` 前需要请求截图。

- 单次截图时，在绘制前调用 `request_frame_pixels()` 并请求重绘。在下一次成功呈现的回调中读取或保存像素。后续直接绘制会释放快照。GPU 截图会触发同步读回。下一个无需读回的 GPU 窗口帧会释放快照。
- 需要持续检查 CPU 帧时，首帧前调用 `set_direct_present(false)`。传入 `true` 恢复直接呈现。离屏调用 `Scene::render()` 时按需分配自有画布。
- 大型虚拟视图在布局后卸载至少一半节点时，Ruvis 收缩节点表和相关列表。当布局树峰值达到 1,024 个节点，且存活数与显式预留数均不超过峰值的三分之一时，下次布局会重建 Taffy 槽位，保留对外句柄与子节点顺序。此后通过映射查询内部槽位。重建时，若场景的文字缓存条目数超过存活节点数的两倍，会清除派生文字缓存并保持原有预算。已释放的堆内存可能仍驻留在进程中。

宽高均为明确长度的绝对定位普通叶标签，在字号和字重相同的情况下，可以直接重绘更新后的文字。使用 `Scene::set_paint_only_updates(false)` 可以对照完整布局。字形与位置仍由实际字体排版决定。

批量更改短标签时，Ruvis 可从上一帧借用相同文字的 Skia 字形。仅适用于默认样式、无换行宽度约束的简单标签，字号、字重、缩放、亚像素偏移和抗锯齿模式均需匹配。位置、颜色、裁剪和损伤区仍按当前节点计算。单次更新结束即释放临时索引。

`Scene::set_label_reuse_budget(bytes)` 限制每个场景的位置化字形缓存，默认 512 KiB。设为零会关闭该缓存和跨标签复用。`recycled_label_bytes()` 估算字形和键的载荷。绘制列表仍可能引用被缓存淘汰的不可变字形对象。`set_render_cache_budget(bytes)` 单独控制保留的命令、背景图像和渐变记录。`render_cache_bytes()` 估算其成本，可能重复计算共享引用。这两项计数都不包含进程级 Skia 缓存、全部原生分配开销和所有应用资源。`trim_window_caches()` 会清除派生数据并保留预算配置。

桌面软件帧的 `Stats::copy_time` 包含损伤区准备与缓冲复制，`post_time` 计量系统呈现调用直到返回，两者之和为 `swap_time`。这些时间不含应用侧更新处理，也不代表显示器扫描出画时间。

## 原生 Skia GPU 接入

在 Windows、Linux 或 macOS 启用 `skia-gpu` 特性。打开桌面窗口前调用 `scene.prefer_skia_gpu(true)` 请求 Vulkan 1.1。每次呈现后检查 `Stats::gpu_renderer` 和 `gpu_fallback`。Windows 设备准备期间可能先呈现一帧软件画面。能力修订说明接口版本，实际运行仍需适用的驱动和窗口表面。

单次诊断可调用 `Scene::render_skia_gpu()` 创建离屏上下文并读回。持续绘制时在创建线程上保留 `SkiaGpuRenderer::new(None)` 的结果。执行 `render(&mut scene, false)` 后，`scene.pixels()` 仍是上一次 CPU 可见的图像。传入 `true` 可同步读回，也可用 `request_readback()` 请求异步读回，再调用 `poll_readback()` 轮询结果。同一时间只能有一个未完成请求。离屏失败会返回错误。设备丢失后调用 `recreate` 并重绘。

桌面默认关闭读回。调用 `set_skia_gpu_readback(true)` 可同步保留的图像供检查。`Stats::vk_present_time` 是宿主侧呈现耗时，已包含在 `swap_time` 内。开启渲染计时后，`device_ns` 可能给出较早帧的队列样本，也可能为空。两项都与显示器扫描出画时间分开记录。

### 外部内容

非预乘 RGBA8 输入使用[位图表面](surfaces.zh-CN.md)。在 Windows 上，外部渲染器可使用原生子窗口独立呈现。[`texture` 协议](textures.zh-CN.md)独立管理所有权，Ruvis 不提供共享纹理导入。

[浏览器界面](web-settings.zh-CN.md)通过 Emscripten 使用 Skia CPU。示例构建脚本启用 `ui,skia-safe/textlayout,skia-webp` 并设置匹配的链接参数。
