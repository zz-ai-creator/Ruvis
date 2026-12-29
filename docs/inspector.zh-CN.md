# Inspector 与统一诊断接口

[English](inspector.md) · [文档导航](README.zh-CN.md)

## 设计和实施顺序

1. 隔离采集。可选的 `inspector` 只依赖 `ui-core` 和 JSON 编码器。复用 Scene、Taffy、显示列表和现有有界 trace。关闭时没有额外节点字段、采样线程或渲染回调。
2. 定义只读快照。由宿主在同一帧结束后提供 Stats 和使用中的 ImageCache。场景有待布局或待绘损伤时拒绝采样。以场景编号和带代次的节点编号组成字符串 ID，避免 JavaScript 整数截断。遍历实际挂载树，包括弹层、隐藏节点和已挂载虚拟行，不实例化离屏数据。
3. 分离布局与绘制。逻辑盒、内外边距和滚动值用于布局诊断。显示列表顺序、矩形裁剪和损伤使用客户区物理像素。拾取复用原生指针几何与作用域检查。快照工具的矩形探查不能还原圆角和遮挡。
4. 汇总事件和开销。复用有界事件、焦点、捕获、帧计时、渲染器及回退记录、资源预算统计。只保留结构信息，不读取像素、输入值、标签、剪贴板或资源路径。
5. 提供本地交互工具和验证。用示例生成可离线打开的报告，支持树与画面联动、逐帧查看和导入。测试脏帧、隐藏、代次、缩放、输入顺序、脱敏、统计和默认特性隔离。

## 接入

在当前源码根目录运行以下命令。0.2.5 的发布包尚未包含此特性。

```sh
cargo run --locked -p ruvis --features inspector --example inspector
```

打开 `target/inspector/index.html`。示例依次渲染初始、按下、松开三帧。左侧选择节点，中间悬停或点击矩形，勾选 Damage 查看局部重绘。右侧切换 Node、Frame、Events、Paint。Open JSON 可以读取单帧对象或非空帧数组。示例同时输出 `target/inspector/frames.json`。查看器无服务器、网络连接和脚本扩展。请只加载可信且大小可控的文件。

应用启用 `ruvis/inspector` 后，可以检查 `ui::CAPABILITIES` 的 `("inspector", 1)`。在 UI 线程按需采集。以下示例使用软件帧，桌面应用应从同一窗口的呈现回调传入该帧统计，不能混用不同帧或场景的数据。

```rust
scene.trace(128);
scene.set_render_timing(true);
// 在此派发应用输入。
let frame = scene.render()?;
if let Some(report) = scene.inspect(&frame, None) {
    println!("{report}");
}
if let Some(hit) = scene.inspect_pick(40, 30) {
    let node_id = scene.inspect_id(hit)?;
    println!("{node_id}");
}
```

## 快照 v1

- `size` 为物理宽高，`scale` 为每逻辑像素对应的物理像素数。节点按广度优先输出，`parent` 表示布局父级。ID 只在本进程场景内关联。移除后查询原句柄会返回 Stale。
- `nodes[].box` 缺失用 null 表示。size 是逻辑边框盒，content 为从内边距边缘起算的 x、y、宽、高，deviceContent 为吸附后的物理内容宽高。四侧值按左、上、右、下排列。scrollY 为垂直偏移和上限。visible 描述显示与可见性资格，不能证明节点实际贡献了像素。role 是面向人的概览。
- `draw` 按绘制顺序记录 bounds 和 clip。与 damage 和 regions 一样均为物理左、上、右、下，右下不包含。离线图只画矩形。应用内实时拾取请使用 inspect_pick，空值也可能表示未完成帧。
- `events` 是现有 trace 的非消费式快照，跨帧可能重复。按同一追踪会话的 seq 去重。trace(0) 关闭并清空，重设容量也会重置序列。capture 为主捕获，pointerCaptures 为显式指针 ID 与节点的配对。无完整宿主传播路径和原始按键内容。
- `frame` 以纳秒计时。collect 包含在布局内，文字计时也有嵌套，不可直接相加。浏览器关闭原生计时。presentNs 仅在有桌面呈现统计时提供，不代表显示器扫描完成。GPU 字段存在也不能证明硬件加速。以实际 renderer 和回退记录为准。
- `resources` 来自 resource_usage。pixelBytes 包含软件临时缓冲，textEntries 为缓存条目数。图像缓存未传入时 imageBytes 为 null。此处不统计整个进程内存。notices 标记追踪前缀缺失、过渡帧、GPU 整帧或效果回退和回读，不泄露错误原文。
- 快照分配与挂载规模、绘制项及保留事件数相关。查询布局与可见性还需遍历祖先。只在需要时生成，限制保留帧数。分享前审查事件坐标、角色、设备描述及布局信息。

## 回归

运行 `cargo test --locked -p ruvis --features inspector --test inspector`。追加 `skia-gpu` 特性可验证 GPU 诊断字段的模拟输入。运行上述示例后，安装 Playwright 并执行 `python tools/test_inspector.py <Chrome可执行文件>`。真实硬件性能和扫描输出需独立测量。
