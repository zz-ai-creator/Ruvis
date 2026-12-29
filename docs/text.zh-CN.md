# 文字排版与字形绘制

[文档导航](README.zh-CN.md) · [English](text.md)

标签使用 `Visual::Text`，段落参数由 `Scene::set_text_style` 设置。Skia 通过 `FontMgr` 和 `Typeface` 选择字面，由 Skia Paragraph 整形与排版。测量和绘制应使用相同的字体、字重、行高与宽度约束。Windows 上 Skia 可在内部使用系统 DirectWrite。

## 断行与字体

`ui-core` 启用 `skia-safe/textlayout`。Windows 默认使用外置的简体中文、繁体中文和英文 ICU 排版数据，同一目录程序共用一份 `icudtl.dat`。详见[语言选择与发行](icu.zh-CN.md)。断行受文本语言、Skia 使用的 Unicode 数据和可用字体影响。浏览器宿主需要注册字体数据。

`complex-scripts` 仅作为 `ui` 的特性别名保留。Ruvis 双击选词独立使用 Unicode 词边界。

## 标签绕排与栅格化

- 使用 `float-text` 第 1 版时，将容器和文档流中的 `Visual::Text` 子节点都设为 `Display::Block`，并启用 `TextStyle.wrap`。每行使用与其相交的左右浮动外边距盒之间的可用区间。整行被占满时，文字从最近的阻挡浮动底部继续。越过浮动区域后恢复全宽。布局、软件绘制和 Skia Vulkan 共用逻辑断行与行起点。
- 支持同一块内前置的同级浮动。标签仍是一个命中目标。暂不支持嵌套行内片段、跨格式化上下文继承浮动和编辑器绕排。渲染后调用 `text_metrics(h, None)` 可获取首行基线、最大行进宽度与段落高度。指定不同宽度时单独测量段落。
- 标签、编辑器和画布由 Skia 绘制。LCD 取决于最终表面的像素排列、背景不透明性和变换。透明中间层不能假设 RGB 排列。

段落共享字体族、对齐、换行和行高。每段文字可指定内容、字号、字重、颜色、斜体和下划线。各段共享塑形、断行、浮动绕排、命中目标与焦点。独立交互区域应使用单独的节点。斜体效果受字体可用性影响。字形墨迹可以越出行盒。

## 行内测量

- `fractional-advances` 第 1 版在布局过程中保留文本固有宽度的小数部分。固有宽度向上取至 1/64 逻辑像素，字形位置和 `text_metrics` 保留原始前进距离。渲染后 `scene.layout_bounds(h)?` 返回变换前的绝对逻辑边框盒 `[x, y, width, height]`，包含滚动与弹层定位。完全裁剪时返回 `None`。通过 `bounds` 获取物理绘制边界。相邻文字先累计字形前进距离，再对共享边缘取整。

[文本编辑与输入法](editor.zh-CN.md) · [布局、尺寸与溢出](layout.zh-CN.md)
