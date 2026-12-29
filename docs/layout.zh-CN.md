# 布局、尺寸与溢出

[文档导航](README.zh-CN.md) · [English](layout.md)

使用 `ruvis::ui::taffy` 重新导出的 Taffy 类型。宿主负责解析选择器、变量和层叠，将最终的 `Style` 应用到节点。

## 布局轴与网格定位

通过 `CAPABILITIES` 检查 `("layout-axes", 1)`。将 Taffy 0.16.1 样式直接传给 `Scene::append` 或 `Change::Layout`。

- `box_sizing` 支持内容盒与边框盒。用 `border` 分别设置左、上、右、下宽度。软件与 Skia Vulkan 共用内缩规则。宽度不等时，内圆角半径减去相邻两边较大的宽度。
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

普通布局框在逻辑坐标中对齐边缘，再映射到设备像素。等宽弹性项目边界落在半像素时仍能保留 9 个逻辑单位的间距。变换、细线和视口保留向外覆盖规则。字形前进宽度保留浮点精度。每行先在逻辑像素中对上升和下降高度取整，再将剩余行距的一半向下取整后加到上升高度，最后将绝对基线对齐到设备像素。标签与多行文本在测量、软件绘制和 Skia Vulkan 中共用此规则。插入符和选区使用完整行框。

[滚动与虚拟列表](lists.zh-CN.md) · [文字排版与字形绘制](text.zh-CN.md) · [绘制、裁剪与效果](style-api.zh-CN.md)
