# 原生样式与文字排版

[架构](architecture.zh-CN.md) · [English](style-typography.md)

宿主负责解析选择器、继承关系、相对单位和字体设置。Ruvis 接收逻辑长度、有类型的 OpenType 标签和最终颜色。场景契约提供 `outline-offset`、`tab-boundary`、`typography` 三项能力，版本均为 1。

在 Windows 上，文字片段和段落都未声明语言时，Ruvis 将用户首选的界面语言交给 Skia 选择回退字体。每个进程读取一次该偏好。显式语言标签和指定的字体顺序优先。文字横向位置保留到栅格化阶段，吸附到物理像素的弹层按自身逻辑网格确定行顶。吸附前能容纳弹层的视口轴在取整后仍能容纳它。

启用 `device-pixel-grid=1` 的宿主可使用 `Scene::with_device_grid`，按物理像素取整视口边界和标签绘制度量。`Scene::new` 保留逻辑像素网格。两者的逻辑文字测量与编辑框度量相同。

## 外描边几何与键盘导航

`set_outer_outline` 保存描边宽度和颜色，`set_outline_offset` 独立保存有符号间距。移除样式时应把间距重置为零。默认紧贴边框。偏移为宽度的负值时，整条描边位于框内。向内间距最多为短边的一半。外轮廓按间距与宽度之和扩展，保留直角并归一化圆角半径。软件和 Skia Vulkan 使用相同的轮廓、祖先裁剪和变换后损伤边界。改变间距会重绘新旧范围，布局与命中区域保持不变。

`set_tab_boundary` 选择遍历策略。`Cycle` 循环，`Stop` 停在端点，`Exit` 清除焦点。分派 Tab 后读取 `take_tab_exit()`，由宿主接管焦点。`Some(true)` 表示 Shift+Tab。失焦后再次按 Tab 将从对应端点进入。模态作用域始终回绕。此策略本身不会移动操作系统焦点。

## 字体族解析

Ruvis 保持字体栈的声明顺序。宿主应提供可用的字体，浏览器宿主需要注册字体数据。

Skia 的 `FontMgr` 参与字体族、字重和样式匹配。Skia Paragraph 使用匹配到的字面及后备字体排版。实际字面与前进宽度取决于平台和已安装字体，可能与浏览器不同。

## 文字整形与绘制

```rust
scene.set_typography(label, Typography {
    letter_spacing: 0.5,
    features: vec![(*b"kern", 1)],
    variations: vec![(*b"wght", 575.0)],
})?;
```

使用四字节可打印标签和有限数值。`Typography::default()` 恢复默认设置。排版设置作用于整个文字节点及其中的样式片段。调用者独立指定字体。字体没有提供的轴无法合成。显式光学字号优先于自动设置。逻辑字距在绘制时按设备比例缩放。Skia Paragraph 以相同的排版参数处理测量、断行、省略和可见字形。度量和整形缓存区分全部设置。修改时使布局、浮动绕排和字形位置缓存失效。编辑器共享排版参数，光标和历史由编辑器维护。详见[行内布局与高级文字排版](inline.zh-CN.md)。

文字节点使用布局边框宽度和 `Decoration.border` 或 `set_border_colors`。两个后端都先在透明内部区域周围绘制边框，再绘制字形。默认按钮外观使用 `set_button_theme`。`set_native_appearance` 处理复选框、单选框和进度指示器。仿射平移影响绘制和逆变换命中，逻辑布局框保持原位。

平移文字时，在 Skia CPU 与 Vulkan 上分别核对同一场景的边框和字形位置。桌面窗口可以回退软件。离屏 `SkiaGpuRenderer` 失败时返回错误。

## 实施与验证计划

| 阶段 | 独立验证 |
| --- | --- |
| P0-1 | 在 1× 和 2× 下验证正负偏移、旧区域重绘、非对称圆角、裁剪与清除。 |
| P0-2 | 验证正反向遍历、单个停留点、两个控件和模态焦点限制。 |
| P0-3 | 在软件和 Skia Vulkan 上验证外描边，保留 Chrome 原始样例。 |
| P1-1 | 在多档缩放下比较正负字距、固有宽度和重置。 |
| P1-2 | 使用同一 Inter Variable 字串切换字偶距并比较前进宽度。 |
| P1-3 | 修改字重轴，验证实际字体实例和前进宽度均发生变化。 |
| P1-4 | 验证四边颜色、圆角、默认按钮状态和动态清除。 |
| P1-5 | 对文字进行分数平移，核查绘制边缘、局部坐标和命中目标。 |

执行 `cargo test --locked -p ruvis --features ui --lib --test composition`。Windows 下按 [Vulkan 要求](skia-gpu.zh-CN.md)启用 `skia-gpu`，单独运行忽略的 `outer_outline_skia_gpu`、`label_box_skia_gpu` 和 `fraction_shift_skia_gpu` 测试。回退不算硬件通过。

Ruvue 的 `tools/css-compat/DIFFERENCES.md` 提供独立宿主复现。在 320 × 160 视口中居中放置 160 × 40 按钮。1× 下，2px 描边和 2px 间距应在 x = 110 处绘制第 56–57 行，留空第 58–59 行。原 38 帧曾暴露五帧偏移和一帧边界差异。连续两次 Tab 与点击空白失焦分开验收。保留原阈值，单独报告整图像素差异。
