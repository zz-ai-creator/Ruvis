# 保留模式矢量绘图

[文档导航](README.zh-CN.md) · [English](vectors.md) · [交互示例](../crates/ruvis/examples/vectors.rs) · [带空间索引的绘图与编辑器视口](drawing.zh-CN.md)

使用 Rust 1.96 或更新版本并启用 `ui`。需要独立更新、变换或响应输入的几何图形可使用 `Visual::Vector`。多次绘制后只需要一张静态图时可继续使用 `Canvas`。宿主可在 `CAPABILITIES` 中查询 `("vector", 2)`。对 `Visual` 做穷举匹配的代码需要处理新变体。

## 绘制与编辑

[完整 Rust 片段](vectors.md#draw-and-edit)展示了如何创建直线节点，再用折线替换原有几何。明确指定布局框尺寸，坐标从左上角开始，单位为逻辑像素。调整框的大小会改变可见范围，图形不会自动拉伸。

`Vector::ellipse` 接受左边、顶边、宽度和高度。`Vector::path` 接受 `resources::PathBuilder` 构造的路径、可选填充和可选实色描边。填充支持非零环绕和奇偶规则。开放路径只在填充时隐式闭合。通过 `resources::Stroke` 设置端点、连接方式和斜接限制。虚线使用 `Stroke.dash` 和 `canvas::StrokeDash`。暂不支持渐变画笔。

## 架构与实施顺序

软件端和 GPU 端对符合条件的圆、旋转矩形和单段二次曲线填充共用 Canvas2D 的解析覆盖率算法。GPU 按图形和设备变换缓存解析数据。下文的软件和 GPU 通用路径适用于其他几何。

1. **几何处理**。校验输入，把描边展开为闭合轮廓，依次保留填充和描边。克隆共享不可变数据。每条输入路径最多 4096 条指令，坐标绝对值不超过 100 万。每层最多 4096 条非水平边。曲线自适应细分的控制点偏差阈值为 1/32 逻辑像素，递归深度上限为 16。非法或超限输入返回 `Error::Invalid`。
2. **场景与输入**。通过 `Change::Visual` 替换矢量几何，保留句柄、焦点和布局。按节点范围记录损伤。用 `Scene::control` 注册可交互角色和名称。命中检测将像素中心逆变换到局部空间，检查祖先裁剪和轮廓环绕数。孔洞和全透明画笔不拦截指针。`Vector::contains` 只判断局部几何。
3. **软件渲染**。tiny-skia 将路径和描边轮廓栅格化到节点缓存。绘制内容、尺寸和密度保持不变时复用缓存。变换放大时，在图层预算内最高按四倍密度绘制。
4. **GPU 渲染**。GLES 和 WebGL2 共用实例着色器。每条有向边的四个浮点数按小端序写入四个 RGBA8 纹素，按几何标识复用图集。较长的边列表每 16 条边记录纵向区间，跳过无关交点。片元着色器逆变换 4 × 4 采样点，直接计算环绕数和覆盖率。上传内容为几何数据。成本取决于裁剪后的面积和参与计算的边数。复杂图表宜按区域分组，避免为每条线分配全窗口节点。
5. **合成与验证**。普通节点沿用场景透明度和裁剪。直接 GPU 变换支持不透明度为 1 且无蒙版、阴影、外描边和圆角裁剪的普通矢量节点。其他变换组合遵循宿主回退策略。`render_angle` 遇到不支持的场景会返回错误。软件与 GPU 的抗锯齿算法不同，曲线边缘可能有像素差异。

## 运行与验收

```sh
cargo run --locked --features desktop --example vectors
cargo run --locked --features gles --example vectors -- --angle
cargo test --locked --features ui --test vector
cargo test --locked --features gles --test vector -- --ignored --nocapture
```

点击绿色标记切换折线与曲线。传入 `--snapshot=target/plot.png` 可离屏保存一帧。ANGLE 测试需要将[平台运行库](platforms.zh-CN.md)放在测试可执行文件旁。Windows 可用 `RUVIS_TEST_LUID` 指定十进制 DXGI 适配器 LUID。测试核对共享几何上传次数、CPU 栅格化计数、孔洞、旋转及跨行图集，精确比较实色内部并报告曲线整帧差异。同步读回仅用于验收。
