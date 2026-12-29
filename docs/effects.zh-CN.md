# 图层效果与持久浮层

> Skia 负责滤镜、蒙版和组透明度合成。参见[已知差异](skia-migration.zh-CN.md)。

[Vulkan 配置](skia-gpu.zh-CN.md) · [历史 GPU 效果记录](gpu-effects.zh-CN.md)

通过 `layer-effects = 1` 和 `top-layer = 1` 分别探测绘制与布局能力。Ruvue 负责 CSS 解析、计算值、状态切换和关闭策略。Ruvis 接收逻辑像素、颜色、独立图层顺序和节点句柄。旧版接口仍可单独使用。

## 实施顺序与数据流

1. 盒内几何。用 `set_inset_shadow_layers` 传入 `Shadow` 数组。按从前到后声明，逆序绘制。沿边框内缘截取圆角遮罩，平移并按有符号 spread 收缩内部空洞，再取高斯模糊后的反相覆盖率。标准差为 blur 的一半。空数组清除，旧接口仍只接受非负扩张。
2. 渐变和遮罩。用 `set_precise_layers` 独立附加 `PreciseLayers`。普通背景之上、内容之下从底到顶叠加。直通 sRGB 和 alpha 各为 0 到 1，插值前预乘，合成背景后按设备位置有序量化 RGB，alpha 单独取整。2 至 256 个非递减色标支持同位置硬切，可按两端色标间距重复。圆锥按局部物理宽高计算，正 X 起顺时针，以圈为单位。旧 `LayerFill` 仍按归一化坐标计算。浮点遮罩与原遮罩相乘，传 None 单独清除。
3. 使用 `Effect::GaussianBlur(sigma)` 指定高斯滤镜。背景模糊从盒外采样，只更新盒内背景。
4. 按 `LayerStyle.filters` 的顺序将每一步输出作为下一步输入，包括颜色矩阵、逐通道线性变换和基于前一步 alpha 的阴影。阴影参数为两倍标准差。采样边界累计模糊半径与位移，受祖先与视口约束。最多 16 个滤镜、4 层递归，首层至多 8388608 像素，深层按深度收紧，单个模糊内阴影至多 16777216 像素。超限返回错误。
5. 外描边。用 `set_outline_pattern` 选择 Solid、Dotted 或 Dashed。复用原有颜色、宽度与偏移，在圆角中心线上描画，不扩大命中范围。系统色由宿主解析。
6. 持久浮层。用 `set_top_layer(h,true)` 临时投影为视口内绝对定位盒，布局后还原逻辑树。绘制、命中及几何查询跳过原祖先裁剪和变换。多个浮层按提升顺序排列，在临时弹窗下方。传 false 恢复原布局，删除时自动注销。应用决定 Escape、外部点击、焦点和取消，不自动销毁。根、无盒包装和已有弹窗根不可提升。
7. 在 Skia CPU 和桌面 Vulkan 上对照同一场景。显式 GPU 读回和提交计时分开。

## 验证

按[浏览器构建说明](web-settings.zh-CN.md)准备 Emscripten，核对 Skia CPU 输出。Windows 原生示例不传参数时使用 CPU，指定十进制 DXGI LUID 时使用 [Vulkan](skia-gpu.zh-CN.md)。

```sh
cargo test -p ruvis --features skia-gpu --test effects2
cargo run -p ruvis --release --features skia-gpu --example effect_matrix
python -B tools/effect_matrix.py <chrome>
```

> **历史测量。** 下列数据仅适用于原构建。当前验证请查看[桌面 Skia CPU 与 Vulkan](skia-gpu.zh-CN.md)和[浏览器 Skia CPU](web-settings.zh-CN.md)。

浏览器脚本依赖 Python、Playwright 和 Pillow。Chrome 159.0.8154.108、Windows x64、Intel UHD ANGLE D3D11 上，普通模糊、背景模糊及无效果三个 96×96 区域分别与浏览器 CSS 截图逐像素一致。复测保留完整区域，覆盖透明边界与背景边缘延续的区别。

192×128 Release 动态示例中，桌面与浏览器各 12 帧均与同平台软件 RGB 一致。去掉首帧后 11 帧中位数，桌面软件 14.642 ms、ANGLE 含同步验证读回 15.420 ms，浏览器软件 14.1 ms、WebGL2 提交 14.4 ms（不计异步验证读回）。首次上传 67728 B，后续中位 2900 B。样本仅说明混合路径的成本，未证明 GPU 提速或所有 CSS 效果与浏览器等价。桌面使用默认适配器，浏览器报告的设备信息不代表桌面独立枚举结果。
