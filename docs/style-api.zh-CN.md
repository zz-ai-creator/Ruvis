# 原生样式接口

[English 与完整 Rust 签名](style-api.md) · [行为测试](../crates/ruvis/tests/style.rs)

启用 `ui`，从 `ruvis::ui` 导入类型，检查 `CAPABILITIES.contains(&("native-style", 1))`。先批量设置布局与视觉内容，再分别调用样式方法，最后执行 `render`。样式方法独立生效。尺寸使用逻辑像素，指针坐标使用物理像素。

## 布局和输入

- 显式选择 `Position::Relative` 或 `Absolute` 以启用有符号偏移。静态项忽略偏移。通过 `Change::Layout` 设置 `Display::None` 隐藏子树，恢复原样式即可重新显示。句柄保持有效。渲染后读取几何、焦点和语义。
- 子节点始终受祖先矩形裁剪。自动垂直滚动使用 `Style.overflow.y = taffy::Overflow::Scroll` 和 `scene.set_scroll_y(h, true)?`，滚动条宽度设为零。允许内容超出时要防止弹性收缩。仅支持向下溢出，与手动滚动区、虚拟列表互斥。用 `scroll_range` 查询，`wheel` 在边界向父级传递，传入 `false` 关闭自动滚动。

## 绘制

- `Ink::Rgba` 使用 `0xRRGGBBAA`。面板用 `Visual::Panel(ink, 0.)` 和 `set_decoration`。四角从左上顺时针排列，最大为短边一半。统一实线宽度只在 `Style.border` 设置一次。单个外阴影采用平滑距离衰减，面板完全裁掉后不绘制阴影。透明度只作用于自身绘制。
- 组合内容使用独立的文本子节点。对 `Visual::Text` 调用 `set_text_style`，选择首个可用的精确字体名或通用族 `sans-serif`、`serif`、`monospace`，缺失字形由系统回退。默认行高为字号的 1.4 倍。支持左、中、右对齐。折行时长词按字形断开。单行省略按字素簇切分，容不下省略号时留空。折行和省略同时启用会返回 `Error::Invalid`。编辑器有独立的度量规则。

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
