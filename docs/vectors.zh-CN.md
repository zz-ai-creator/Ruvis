# 保留模式矢量绘图

> Skia 在 CPU 或桌面 Vulkan 表面绘制矢量记录。参见 [GPU 配置](skia-gpu.zh-CN.md)和[已知差异](skia-migration.zh-CN.md)。

[文档导航](README.zh-CN.md) · [English](vectors.md) · [交互示例](../crates/ruvis/examples/vectors.rs) · [带空间索引的绘图与编辑器视口](drawing.zh-CN.md)

使用 Rust 1.96 或更新版本并启用 `ui`。需要独立更新、变换或响应输入的几何图形可使用 `Visual::Vector`。多次绘制后只需要一张静态图时可继续使用 `Canvas`。宿主可在 `CAPABILITIES` 中查询 `("vector", 2)`。对 `Visual` 做穷举匹配的代码需要处理新变体。

## 绘制与编辑

[完整 Rust 片段](vectors.md#draw-and-edit)展示了如何创建直线节点，再用折线替换原有几何。明确指定布局框尺寸，坐标从左上角开始，单位为逻辑像素。调整框的大小会改变可见范围，图形不会自动拉伸。

`Vector::ellipse` 接受左边、顶边、宽度和高度。`Vector::path` 接受 `resources::PathBuilder` 构造的路径、可选填充和可选实色描边。填充支持非零环绕和奇偶规则。开放路径只在填充时隐式闭合。通过 `resources::Stroke` 设置端点、连接方式和斜接限制。虚线使用 `Stroke.dash` 和 `canvas::StrokeDash`。暂不支持渐变画笔。

## 架构与实施顺序

几何处理和命中检测共用路径。密度或变换发生变化时，在实际目标上核对边缘。

1. **几何处理**。校验输入，把描边展开为闭合轮廓，依次保留填充和描边。克隆共享不可变数据。每条输入路径最多 4096 条指令，坐标绝对值不超过 100 万。每层最多 4096 条非水平边。曲线自适应细分的控制点偏差阈值为 1/32 逻辑像素，递归深度上限为 16。非法或超限输入返回 `Error::Invalid`。
2. **场景与输入**。通过 `Change::Visual` 替换矢量几何，保留句柄、焦点和布局。按节点范围记录损伤。用 `Scene::control` 注册可交互角色和名称。命中检测将像素中心逆变换到局部空间，检查祖先裁剪和轮廓环绕数。孔洞和全透明画笔不拦截指针。`Vector::contains` 只判断局部几何。
3. **CPU 渲染**。桌面软件窗口与浏览器画布使用 Skia 光栅化保留的几何数据。
4. **GPU 渲染**。Skia Ganesh 在 Vulkan 上回放记录。复杂图表按有界区域分组可缩小重绘范围。
5. **合成与验证**。场景裁剪与透明度适用于矢量节点。对照参考图检查内部和抗锯齿边缘。离屏 `render_skia_gpu()` 失败时返回错误。

## 运行与验收

```sh
cargo run --locked --features desktop --example vectors
cargo run --locked --features skia-gpu --example vectors -- --skia-gpu
cargo test --locked --features ui --test vector
cargo test --locked --features skia-gpu --test vector -- --ignored --nocapture --test-threads=1
```

点击绿色标记切换折线与曲线。传入 `--snapshot=target/plot.png` 可离屏保存一帧。Windows 忽略项可用 `RUVIS_TEST_LUID` 指定十进制 DXGI 适配器 LUID。核对实际渲染器，将整帧差异检查与计时分开。
