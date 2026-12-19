# 原生样式接口

[文档导航](README.zh-CN.md)

[English 与完整 Rust 签名](style-api.md) · [行为测试](../crates/ruvis/tests/style.rs)

启用 `ui`，从 `ruvis::ui` 导入类型，检查 `CAPABILITIES.contains(&("native-style", 1))`。先批量设置布局与视觉内容，再分别调用样式方法，最后执行 `render`。样式方法独立生效。尺寸使用逻辑像素，指针坐标使用物理像素。

## 布局和输入

- 显式选择 `Position::Relative` 或 `Absolute` 以启用有符号偏移。静态项忽略偏移。通过 `Change::Layout` 设置 `Display::None` 隐藏子树，恢复原样式即可重新显示。句柄保持有效。渲染后读取几何、焦点和语义。
- 子节点默认受祖先矩形裁剪。自动垂直滚动使用 `Style.overflow.y = taffy::Overflow::Scroll` 和 `scene.set_scroll_y(h, true)?`，滚动条宽度设为零。允许内容超出时要防止弹性收缩。该便捷接口只开启纵向滚动，与手动滚动区、虚拟列表互斥。用 `scroll_range` 查询，`wheel` 在边界向父级传递，传入 `false` 关闭自动滚动。

## 绘制

- `Ink::Rgba` 使用 `0xRRGGBBAA`。面板用 `Visual::Panel(ink, 0.)` 和 `set_decoration`。四角从左上顺时针排列，最大为短边一半。四边默认共用颜色，各边实线宽度只在 `Style.border` 设置一次。单个外阴影采用平滑距离衰减，面板完全裁掉后不绘制阴影。透明度只作用于自身绘制。
- 组合内容使用独立的文本子节点。对 `Visual::Text` 调用 `set_text_style`，选择首个可用的精确字体名或通用族 `sans-serif`、`serif`、`monospace`，缺失字形由系统回退。默认行高按实际字体度量计算。简体中文 Windows 未指定字体时优先使用微软雅黑。支持左、中、右对齐。折行时长词按字形断开。单行省略按字素簇切分，容不下省略号时留空。折行和省略同时启用会返回 `Error::Invalid`。编辑器有独立的度量规则。

## 状态与外观

用 `control` 注册控件，`pointer_move`、`pointer_leave` 和 `dispatch` 注入输入。`control_state` 返回悬停、按下、键盘焦点指示和禁用状态。`set_disabled` 保留语义并阻止激活。无窗口时外观默认为浅色，使用 `set_appearance` 注入。启用 `desktop` 后自动读取并跟踪窗口主题。客户端在帧回调读取 `appearance()`，自行应用配色和局部覆盖。

## 帧回调与同级堆叠

`desktop::run_with_frame` 在窗口尺寸同步之后、布局和绘制之前执行 `before_render: impl FnMut(&mut Scene) + 'static`。回调可以读取输入和外观并更新当前帧。此时几何来自上次布局。回调本身不请求下一帧。成功提交后才调用 `on_present`。运行 `cargo run --features desktop --example frame` 验证鼠标与键盘之间的焦点指示切换。

`scene.set_z_index(h, level)?` 接受有符号 32 位整数。仅比较同一父级的子节点，较大值靠前显示，同值按插入顺序绘制。整个子树一起移动，父节点背景始终在子节点下方。活动弹窗始终置顶，根节点拒绝设置。堆叠不改变布局。命中逆序查询显示列表，Tab 沿显示列表遍历。默认路径无需排序，有非零层级时为对应父节点临时排序子节点列表，无需新增像素表面。

## 合成与动画

- `scene.set_gradient(h, Some(LinearGradient { start: [0., 0.], end: [1., 0.], from: Ink::Accent, to: Ink::Rgb(0) }))?` 用两个端点定义面板渐变。坐标相对本地边框盒，方向不可为零。采用预乘透明度插值，端点外延用最近颜色。传入 `None` 恢复原有纯色。
- `scene.set_opacity(h, 0.5)?` 对整棵子树及其阴影只混合一次。取值为 0 至 1，透明节点仍可命中。仅保存受损区域的背景，每像素 4 字节。嵌套快照总量上限为 128,000,000 字节，超限返回 `Error::Surface`。`Stats::composition_bytes` 报告峰值快照数据量。
- `scene.set_transform(h, Affine { scale: [1., 1.], degrees: 15., translate: [8., 0.] })?` 绕节点中心先缩放再顺时针旋转，最后平移逻辑像素。子树继承变换，布局不变。负缩放可镜像。不可逆变换使子树退出绘制与命中。`bounds` 返回物理轴对齐包围盒，精确命中使用 `local_point(h, x, y)`，返回局部物理坐标。变换图层使用双线性采样。放大标签在表面预算内最多按 4 倍密度栅格化。旋转面板边缘采用覆盖率抗锯齿。
- `scene.transition(h, Transition::Opacity(0.), duration)?` 返回可用 `stop` 中断的时钟句柄。支持 `Opacity`、`Transform` 和纯色面板的 `Color`。重新定向会替换同一属性的旧时钟。默认线性插值，使用 `transition_eased` 可指定缓动曲线。角度按给定数值变化，最后一帧使用精确目标。桌面宿主负责调度，无窗口时调用 `tick` 后渲染。删除节点自动注销时钟。
- 客户端使用 `scene.logical_size()` 处理宽度断点。调整尺寸时，历史损伤先与当前画布求交，再合并与提交。

## 布局轴与网格定位

通过 `CAPABILITIES` 检查 `("layout-axes", 1)`。将 Taffy 0.16.1 样式直接传给 `Scene::append` 或 `Change::Layout`。

- `box_sizing` 支持内容盒与边框盒。用 `border` 分别设置左、上、右、下宽度。软件与 GLES 共用内缩规则。宽度不等时，内圆角半径减去相邻两边较大的宽度。
- `grid_auto_rows`、`grid_auto_columns` 定义隐式轨道，两种密集排列均由 Taffy 定位。`grid_template_areas` 的起止线从 1 开始，终点为排他边界。`grid_template_column_names`、`grid_template_row_names` 按线排列。裸区域名或线名使用 `GridPlacement::NamedLine(name, 0)`，正序号显式指定第几条同名线。
- `Display::Block`、`contain` 和基线对齐遵循 Taffy 布局语义。非空文本叶节点提供排版后的首末行基线，其余叶节点使用布局引擎的回退值。绘制包含不会额外创建合成层。
- 按轴设置 `overflow`。`Overflow::Scroll` 按 `scrollbar_width` 预留逻辑宽度，子节点裁剪排除预留区。可见溢出需同时在场景和布局中启用。使用 `scene.set_scroll_axes(h, horizontal, vertical, bars)?` 自动计算范围，双轴关闭会移除自动滚动区。覆盖式指示条与预留空间相互独立。手动滚动区和虚拟列表保留各自的滚动策略。

可运行示例见[布局回归测试](../crates/ruvis/tests/style.rs)。

## 块级流与平衡换行

`ui` 启用 Taffy 的块级布局、浮动布局和平衡换行。创建和通过 `Change::Layout` 更新时使用同一个 `Style` 类型。可在 `CAPABILITIES` 中检查 `("block-flow", 1)` 和 `("flex-balance", 1)`。

- 在 `Display::Block` 容器内，将子项的 `float` 设为 `Float::Left`、`Right` 或 `None`。后续块通过 `Clear::Left`、`Right` 或 `Both` 避让对应侧浮动，`Clear::None` 恢复默认。要让文字绕排前面的浮动元素，请使用启用换行的块级标签。
- 容器的 `taffy::TextAlign` 控制子块位置。`Auto` 跟随书写方向，`LegacyLeft`、`LegacyRight` 与 `LegacyCenter` 按物理方向对齐，在 RTL 下也保持一致。字形对齐由独立的文字样式控制。
- 使用 `FlexWrap::Balance` 或 `BalanceReverse` 时，`flex_line_count` 指定期望的最少行数。四个宽 40 的子项在宽 120 的容器内会从普通换行的 3+1 变为 2+2。容器缩至宽 60 时，即使最少行数为 2，也会分成 4 行。反向换行翻转交叉轴。普通换行只在交叉轴测量时使用行数，`NoWrap` 保持单行。
- 行数为正 `u16`，默认为 1。`append` 和 `apply` 遇到零值时在写入前返回 `Error::Invalid`，整批修改均不会生效。

精确几何和动态更新用例见[块级与弹性布局回归测试](../crates/ruvis/tests/block_flow.rs)。

## 溢出、边框与文字

- `scene.set_overflow_visible(h, x, y)?` 允许子节点沿指定轴越界绘制并响应指针。两个参数默认关闭。另一轴裁剪到内边距外缘，外层裁剪、视口和显式圆角蒙版仍生效。滚动需另行设置。能力标识为 `visible-overflow` 第 1 版。
- `scene.set_border_colors(h, Some([top, right, bottom, left]))?` 按上、右、下、左指定面板边框颜色，不改变宽度或布局。传入 `None` 恢复 `Decoration::border`。两个渲染器均按到交界对角线的距离混合相邻颜色。能力标识为 `border-colors` 第 1 版。
- `Visual::Text` 向布局提供排版后的首末行基线，包含顶部内边距与边框。`text_metrics` 仍相对文字内容计算。编辑器基线保持不变。能力标识为 `text-baselines` 第 1 版。基线一致时，不同字体栅格器的像素覆盖仍可能不同。
- `scene.set_label_target(label, Some(target))?` 将已注册的 `Role::Label` 指针操作转给目标，不增加 Tab 停留点。传入 `None` 解除关联。能力标识为 `label-target` 第 1 版。应另行为目标设置无障碍名称。按键监听器未处理时，`button_key` 会消费复选框、单选框与开关的 Enter 事件，在同一目标上按下并释放空格后激活。应用管理选中状态。

[合成测试](../crates/ruvis/tests/composition.rs) 覆盖裁剪、边框混色与混合字号。[输入测试](../crates/ruvis/tests/application.rs) 覆盖键盘和指针操作。[浮动用例](../crates/ruvis/tests/block_flow.rs) 检查行起点、浮动换侧、全宽占用、替换文字和移除浮动元素。

## 标签绕排与栅格化

- 使用 `float-text` 第 1 版时，将容器和文档流中的 `Visual::Text` 子节点都设为 `Display::Block`，并启用 `TextStyle.wrap`。每行使用与其相交的左右浮动外边距盒之间的可用区间。整行被占满时，文字从最近的阻挡浮动底部继续。越过浮动区域后恢复全宽。布局、软件绘制和 GLES 共用逻辑断行与行起点。
- 支持同一块内前置的同级浮动。标签仍是一个命中目标。暂不支持嵌套行内片段、跨格式化上下文继承浮动和编辑器绕排。渲染后调用 `text_metrics(h, None)` 可获取首行基线、最大行进宽度与段落高度。指定不同宽度时单独测量段落。
- Windows 的 `directwrite-masks` 第 1 版按排版后字形所选字体文件及字面索引栅格化。CPU 保留前景覆盖率，GLES 将遮罩缓存到图集，都与实际背景合成。未变换的不透明水平标签在字号不超过 48 物理像素时使用 RGB 子像素遮罩，超过时使用灰度。不可用的原生遮罩、不支持的字面、彩色字体、变换文字和半透明文字保留通用路径。编辑器使用独立绘制路径。
- 圆角面板先将覆盖率作用于预乘颜色和透明度，再进行混合。边框交界按局部边缘距离计算。不同 GPU 栅格器在共享边缘可能采用不同的覆盖率舍入方式。逐像素验收应明确后端、缩放比例和字体配置。

## ANGLE 离屏渲染

Windows 启用 `gles` 后，`scene.render_angle() -> Result<Stats, String>` 会创建无窗口的 D3D11 上下文，绘制完整一帧并同步读回 `scene.pixels()`。通过 `Stats::gpu_renderer` 查看实际适配器。两份 ANGLE DLL 需放在可执行文件旁。活动窗口和离屏截图共用同一事件线程。设备不可用、其他线程正在使用设备或场景不受支持时，接口返回错误。诊断调用后下一帧会完整重绘。`scene.render()` 仍使用软件渲染。

直角面板具有独立四边颜色、各边完全不透明且宽度为正整数、内部空间非空时，GLES 使用三角网格。先画上下横条，再为左右梯形边框从面积重心到各边插值有符号距离，并用外侧条带覆盖抗锯齿区域。圆角、半透明和退化交界继续使用解析距离。保留式帧缓冲按逻辑坐标从上向下排列，呈现时翻转。直接绘制到窗口时保留原生方向。

## 组合控件与行内测量

- `composite-roles` 第 1 版提供 `Role::Tab(selected)`、`Role::TabList`、`Role::RadioGroup`、`Role::ProgressBar`、`Role::CheckboxMixed` 的原生无障碍映射。用 `set_accessible_value` 提供进度文字。容器及进度条不响应聚焦或激活。选项卡沿用按钮的键盘激活行为，混合态复选框在释放空格时激活。
- `tab-stop` 第 1 版提供 `scene.set_tab_stop(h, enabled)?`。交互控件默认参与顺序导航。组内只启用一个停留点，移动时更新停留点并调用 `scene.dispatch(Input::Focus(h))`。应用管理方向键策略和选中状态。跳过的成员仍可被指针和显式聚焦访问，Tab 与 Shift+Tab 从其显示位置继续。
- `fractional-advances` 第 1 版在布局过程中保留文本固有宽度的小数部分。固有宽度向上取至 1/64 逻辑像素，字形位置和 `text_metrics` 保留原始前进距离。渲染后 `scene.layout_bounds(h)?` 返回变换前的绝对逻辑边框盒 `[x, y, width, height]`，包含滚动与弹层定位。完全裁剪时返回 `None`。通过 `bounds` 获取物理绘制边界。相邻文字先累计字形前进距离，再对共享边缘取整。

## 锚点弹层与展开收起

- `anchored-overlay` 第 1 版提供 `scene.anchored_overlay(owner, width, height, gap, visual, modal, side)?`。先渲染锚点。宽高与非负间距使用逻辑像素。默认在下方打开，`side` 为真时优先右侧。空间不足时选择更宽裕的一侧并限制在视口内，窗口恢复后重新采用请求尺寸。关闭弹层时一并移除子树。用 `set_overflow_visible(panel, true, true)` 允许子节点阴影越过面板，最终仍按视口裁剪。
- `Input::Cancel` 和显式关闭在原焦点仍有效时将其恢复。Tab 关闭独立弹层并继续顺序导航。非模态弹层外部点击可将焦点移给目标控件。`focus_preserving_modality(h)?` 先完成待处理布局，再保持当前输入方式转焦。普通按键在调用监听器之前恢复键盘焦点指示。
- `menu-roles` 第 1 版新增 `Menu`、`MenuItem`、`MenuItemCheckbox(bool)`、`MenuItemRadio(bool)` 和 `Separator`。在禁用前调用 `set_focusable_disabled(h, true)?` 可保留聚焦与按键路由，禁用项不会触发激活。用 `set_tab_stop` 管理组内顺序焦点。
- `disclosure` 第 1 版提供 `set_has_popup(trigger, true)?`、`set_expanded(trigger, Some(open))?`、`set_controls(trigger, Some(panel))?`。可通过 `has_popup`、`expanded`、`controls` 和帧快照读取。目标被移除时自动清除关系，展开状态由应用更新。
- `height-transition` 第 1 版提供只布局不绘制的边框盒高度测量 `resolved_height(h)?`，以及当前高度属性采样 `sampled_height(h)`。先记录当前值，再应用目标样式，最后调用 `transition_height(h, from, duration, easing)?`。末帧恢复目标尺寸，包括自动高度。`Transition::Height(px)` 以显式高度为终点。确定性回放时用同一递增时间序列调用 `set_clock_time(Some(now))` 和 `tick(now)`。传入 `None` 恢复实时时钟。
- `box-shadows` 第 1 版提供 `set_box_shadows(h, &[front, back])?`。第一层外阴影位于最前方，空切片恢复 `Decoration::shadow`。软件与 GLES 均沿边缘法线近似计算高斯覆盖，标准差等于模糊半径的一半。圆角处可能与完整二维卷积有差异。当圆角半径一致、模糊范围较大且盒子有可拉伸的中心区域时，软件渲染会对降采样的覆盖蒙版滤波。GLES 继续使用解析近似，个别像素可能不同。
- `Easing::CubicBezier(x1, y1, x2, y2)` 先反解时间坐标，再采样输出。两个 x 坐标均须在 [0, 1] 范围内。
- `focus_preserving_modality(h)?` 按最近一次输入方式移交焦点。鼠标点击已获键盘焦点的触发器时，触发器可以保留焦点指示，新菜单按鼠标方式获得焦点。
- 绘制换行时保留内容宽度的小数部分。小型矢量图在有内存上限的临时缓冲区内进行面积采样。

## 嵌套弹层与字段语义

- `nested-overlays` 第 1 版依据锚点的布局祖先识别父层。用 `anchored_overlay(owner, width, height, gap, visual, false, true)?` 创建非模态侧向菜单。优先向右，空间不足时可向左翻转，并限制在视口内。
- `popup_parent()` 返回顶层锚点所在的弹层。`dismiss()` 和 `Input::Cancel` 退出一层。`dismiss_chain()` 返回关闭的层数，遇到无关弹层或非独立尺寸的父层时停止。删除祖先先销毁子层。
- 指针按下可退回父菜单项或离开整条菜单链。Tab 和 Shift+Tab 退出菜单链后从恢复的焦点继续遍历，在窗口内回绕。宿主维护展开状态，并通过 `set_controls` 将各触发器关联到对应的已挂载目标。移除目标会清空关联。
- `field-description` 第 1 版提供 `set_required(h, bool)?`、`required(h)`、`set_accessible_description(h, Option<String>)?` 和 `accessible_description(h)`。快照和 AccessKit 分开提供描述、名称与值。宿主负责解析描述引用并执行校验。

参见[软件渲染基准](baseline.zh-CN.md)。

## 径向透明度遮罩

`Scene::set_radial_mask(handle, Some(mask))` 在边框盒内对整个绘制子树应用遮罩。传入 `None` 可清除遮罩。布局和命中测试保持不变。软件和 GLES 合成器将遮罩与圆角裁剪覆盖率、组透明度相乘。原生子窗口不参与合成。

`RadialMask` 的 `center` 以边框盒左上角为原点，按宽高比例定位，再加上带符号的逻辑像素偏移 `offset`。`radii` 是两个非负且严格递增的逻辑像素半径。`alpha` 的两个值均在 [0, 1] 内。透明度在两个停点之间线性变化，范围外保持端点值。要从右下角向内定位透明圆心，可用 `center: [1., 1.]`、负偏移和 `alpha: [0., 1.]`。

## 宽度过渡

应用新目标样式前先读取当前宽度。两端均为百分比时，用 `sampled_width_percent(h)` 取得当前比例，应用目标后调用 `transition_width_percent(h, from, duration, ease)`。比例 0.25 表示 25%。每一帧都按当前包含块计算，父级改变尺寸时会同步调整。

其他单位先调用 `resolved_width(h)` 更新布局，无需绘制，再用 `sampled_width(h)` 读取符合盒模型的起始值。应用目标样式后调用 `transition_width(h, from, duration, ease)`。动画期间使用测量时的终点宽度，最后一帧恢复原目标单位。两种接口都会替换当前宽度时钟，保留高度动画。若只取消过渡，请先调用 `stop(clock)`，再应用新样式。

## 子内容圆角裁剪

调用 `Scene::set_clip_children(h, true)`，将后代绘制与指针命中限制在父级内边距盒的两个轴内。滚动期间裁剪区保持固定。父级单独绘制背景、边框和滚动条。传入 `false` 恢复原有溢出策略。

四角依次使用 `Decoration::radii` 的左上、右上、右下、左下半径，未指定时使用面板半径。内角半径扣除相邻两边中较大的边框宽度。边框宽度不相等时仍使用圆形内角。软件与 GLES 对单个实色填充先合并覆盖率再量化，对复杂内容整组合成。变换与原生子窗口仍受已有能力限制。

## 背景渐变与循环动画

`Scene::set_background_gradient(h, Some(BackgroundGradient { start, end, stops }))` 在当前面板底色上绘制三停点线性渐变。端点相对于边框盒，停点位置须在 [0, 1] 内严格递增。颜色按预乘透明度插值，透明停点透出面板底色。两种渐变接口共享同一填充位置，传入 `None` 恢复纯色。

`loop_translate_x(h, from, to, duration, ease)` 按自身当前宽度的比例平移。`loop_opacity(h, [start, middle, end], duration, ease)` 分别对前后半周期应用缓动。时钟按经过时间对周期取模，跳帧后仍保持时间相位。确定性播放时用 `set_clock_time(Some(start))` 设置起点，按绝对时间调用 `tick`。调用 `stop(id)` 保留最后一次采样，再用 `set_translate_x_fraction` 和 `set_opacity` 恢复静态值。

`ui::prefers_reduced_motion()` 读取 Windows 桌面的客户区动画设置。其他构建或读取失败时返回 false。宿主决定如何替换或停止动画。

## 内阴影

`Scene::set_inset_shadow(h, Some((spread, ink)))` 从内边距盒的圆角外缘向内绘制单层、无偏移、零模糊的阴影。扩展距离为非负逻辑长度，布局和命中区域保持不变。子内容、内描边和键盘焦点指示绘制在阴影上方。使用 `None` 或零扩展距离可单独清除内阴影，外阴影与描边保持不变。
