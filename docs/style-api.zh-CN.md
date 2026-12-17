# 原生样式接口

[English 与完整 Rust 签名](style-api.md) · [行为测试](../crates/ruvis/tests/style.rs)

启用 `ui`，从 `ruvis::ui` 导入类型，检查 `CAPABILITIES.contains(&("native-style", 1))`。先批量设置布局与视觉内容，再分别调用样式方法，最后执行 `render`。样式方法独立生效。尺寸使用逻辑像素，指针坐标使用物理像素。

## 布局和输入

- 显式选择 `Position::Relative` 或 `Absolute` 以启用有符号偏移。静态项忽略偏移。通过 `Change::Layout` 设置 `Display::None` 隐藏子树，恢复原样式即可重新显示。句柄保持有效。渲染后读取几何、焦点和语义。
- 子节点始终受祖先矩形裁剪。自动垂直滚动使用 `Style.overflow.y = taffy::Overflow::Scroll` 和 `scene.set_scroll_y(h, true)?`，滚动条宽度设为零。允许内容超出时要防止弹性收缩。仅支持向下溢出，与手动滚动区、虚拟列表互斥。用 `scroll_range` 查询，`wheel` 在边界向父级传递，传入 `false` 关闭自动滚动。

## 绘制

- `Ink::Rgba` 使用 `0xRRGGBBAA`。面板用 `Visual::Panel(ink, 0.)` 和 `set_decoration`。四角从左上顺时针排列，最大为短边一半。统一实线宽度只在 `Style.border` 设置一次。单个外阴影采用平滑距离衰减，面板完全裁掉后不绘制阴影。透明度只作用于自身绘制。
- 组合内容使用独立的文本子节点。对 `Visual::Text` 调用 `set_text_style`，选择首个可用的精确字体名或通用族 `sans-serif`、`serif`、`monospace`，缺失字形由系统回退。默认行高为字号的 1.4 倍。支持左、中、右对齐。折行时长词按字形断开。单行省略按字素簇切分，容不下省略号时留空。折行和省略同时启用会返回 `Error::Invalid`。单行编辑器有独立的度量规则。

## 状态与外观

用 `control` 注册控件，`pointer_move`、`pointer_leave` 和 `dispatch` 注入输入。`control_state` 返回悬停、按下、键盘焦点指示和禁用状态。`set_disabled` 保留语义并阻止激活。无窗口时外观默认为浅色，使用 `set_appearance` 注入。启用 `desktop` 后自动读取并跟踪窗口主题。客户端在帧回调读取 `appearance()`，自行应用配色和局部覆盖。
