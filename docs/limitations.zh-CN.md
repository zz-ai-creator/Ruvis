# 未实现与未验证能力

[文档导航](README.zh-CN.md) · [English](limitations.md)

## 尚未实现的接口

| 范围 | 限制 | 可用方案 |
| --- | --- | --- |
| Linux ANGLE 窗口 | 未提供原生 Wayland EGL 表面 | X11 与 Vulkan，或软件渲染 |
| 原生子窗口 | `surface-hwnd` 仅支持 Windows 桌面 | 场景内位图合成 |
| 硬件共享纹理 | 直接导入要求同一适配器上的 D3D11 | 提交 CPU RGBA8 位图 |
| 辅助技术文字范围 | 折行文本的 AccessKit 范围仍使用字段边界 | [场景字素矩形与视觉行导航](application.zh-CN.md) |

## 验证范围

构建成功仅证明可编译。虚拟 Metal 设备、CPU Vulkan 或软件 WebGL 的结果仅适用于相应设备。实际 GPU 表现需在部署设备上确认。原生输入法候选窗、UI Automation 后接入订阅、跨显示器迁移和驱动重置需要系统级验证。浏览器测试模拟组合输入和剪贴板事件，无法验证系统候选窗。

[平台后端与运行检查](platforms.zh-CN.md) · [WebAssembly 与浏览器输入](web-settings.zh-CN.md)

## 样式与文字边界

参见 [原生样式与文字排版](style-typography.zh-CN.md)。独立窗口默认回绕焦点。嵌入宿主需显式选择退出策略，并负责把焦点交给外部目标。普通文字支持节点级排版设置。编辑器和逐段独立字体轴不在该接口范围内。字体必须包含请求的特性或轴。

## 定位样式表告警

六库导入检查中 101 例均可导入，含告警的案例从 91 例降至 90 例。仅凭告警无法认定渲染有缺陷。排查 Tailwind 和 daisyUI 时，应先核对计算值及原生层收到的输入。

- Ruvue 负责嵌套选择器、颜色能力条件判断、字体与颜色继承、平移单位解析。先确认预期值已传到 Scene。
- Ruvis 支持分数仿射变换。应在相同缩放下对照变换后边界、字形位置和命中。文字装饰、控件边框与字形描边需分别核对。
- Scene 的 `TextStyle` 提供字体族、行高、对齐、换行和省略。节点级 OpenType 设置通过 `Typography` 传入。需使用同一字体文件验证整形。
- 原生指示器仅适用于支持的语义角色，且视觉节点须为空或面板。按钮主题单独设置。对照绘制前先核对角色、外观开关和输入状态。

排查绘制前，先按外部样式表原文件核对诊断位置。一个 Pico 示例的文件长度为 83,319 字节，告警位置却是 83,368。Ruvue 将告警映射回外部文件时需要扣除虚拟源码基址，此问题归属编译器源码映射。

在窗口下直接使用 `<strong>Strong</strong>` 可触发宿主 RV9001。语义标签映射与默认字重继承归 Ruvue，Ruvis 接受数值字重。Pico 回归应保留原始标签。普通文字背景、宿主圆角映射、跟随文字颜色的描边、动画时序和编辑器排版需独立跟踪。

## 待定位的 CSS 展示页差异

使用 Ruvue 的 `examples/css-gallery/gallery.py` 和下表原始文件复现。整页场景与 40 帧专项视觉检查分开统计。数值为 840 × 480、1× 默认帧的 RGB 通道平均绝对误差，不作为验收阈值。

| 样例 | MAE | 观察到的差异 | Ruvue 核查 | 输入一致后由 Ruvis 核查 |
| --- | ---: | --- | --- | --- |
| Pico.rv | 13.525 | secondary、outline、contrast 和禁用按钮均呈主色 | 规则匹配、颜色计算和状态绑定 | 最终填充、描边、透明度及禁用主题绘制 |
| Bulma.rv | 8.546 | 按钮和标签内边距不足 | 内边距计算值、单位及盒模型 | 内容框、边框盒和文字内缩 |
| Tailwind.rv | 2.434 | 多按钮排列和字宽偏差 | 布局约束和字体计算值 | 文字整形、固有前进宽度和分数定位 |

根因和归属尚未确定。修改渲染前先提取不依赖组件库的最小复现，保留第三方样式、标签、样本和验收阈值。

八帧展示页复现中，Tailwind 首个按钮在 Chrome 的尺寸为 115 × 36，原生约为 123 × 36。生成代码遗漏了文档根元素的字体栈。Bulma 和 Pure 还存在 em、百分比以及含 var() 和 calc() 的字号未求值问题。先在 Ruvue 核对根样式传递和单位求值，再在 Ruvis 核查系统字体族回退。

**Windows 通用字体度量。** 简体中文 Windows 下，“Save changes” 使用 14px、字重 600 和 `ui-sans-serif, system-ui, sans-serif` 时，Ruvis 与 Chrome 159 均选中 Microsoft YaHei UI Bold。Ruvis 原始前进宽度为 94.54785px，Chrome 文字范围宽 94.5625px。布局边界和原始前进宽度需分别核验。各平台还需核对显式字体优先级及实际安装的界面和文档字体。

`system-ui` 字重 400 和 600、Arial 优先于 `system-ui` 的 600、`ui-sans-serif` 优先于 `system-ui` 的 600 四组样例与 Chrome 逐像素一致。应用 body 级联后，展示页默认态和聚焦态 MAE 为 Daisy 0.631/0.623、Tailwind 0.150/0.394、Bulma 0.149/0.150。Pure 按钮组（5.380）及 Pico 首次 Tab 聚焦 Actions（2.123）的局部差异仍待解决。

### 行内按钮组

展示页 12 帧均达到整帧 MAE 阈值。Pure 按钮组在 Chrome 中横排，原生仍纵排溢出。可用块容器内由空白分隔的多个同级行内块复现。每项边界、换行、间距和右边框绘制需独立于整帧评分断言。

Ruvue 需核查 `display: inline-block`（Pure.css 字节偏移 4012）、`word-spacing` 和 `border-right` 的映射。Ruvis 需验证原子行内盒布局、基线对齐和间距。已有 `Scene::set_border_colors` 支持四边独立颜色，判断绘制问题前需核对实际下发的右边框宽度和颜色。Ruvue 负责 html 和 body 的继承、根相对单位、独立盒布局及背景传播语义。Ruvis 负责通用布局和绘制。

### 文档根继承

初始字号为 16px，html 字号设为 125%，body 字号设为 75%，子元素尺寸设为 6rem × 2em。根字号应为 20px，body 字号应为 15px。Chrome 实测 120 × 30px，受影响的 Ruvue 版本实测 72 × 24px。交换父子规则的源码顺序，检查继承颜色不会覆盖子元素直接声明的颜色。由 Ruvue 核验计算样式，根元素与 body 的独立盒几何、背景传播另行验证。

Ruvue 已分别计算 html（`:root`）、body 和 window 的继承、字号与变量，rem 以 html 为基准。新增 6 帧文档层叠对照与 Chrome 的 MAE 均为 0。Ruvue 复测通过视觉专项 50/50、展示页 12/12、六库兼容性 101/101 和样式检查 11/11。背景传播需与盒几何单独核验，Pure 和 Pico 的局部差异仍保留。

**选择器回归（Ruvue 已修复）。** 匹配 `html > body > window > div` 时，较短前缀失败后仍需检查更长的有效路径。Ruvue 已在布局和绘制前的选择器匹配阶段加入单元测试。

**根边距折叠（CSS-20，Ruvue 已修复）**

Ruvue 隔离根格式化上下文并为文档窗口使用块流，修复了 10px 边距偏差及首个子项 12px 偏差。新增 11 帧均与 Chrome 逐像素一致。

```css
html { width: 80%; margin: 10px auto; }
html body { margin: 20px auto; padding: 4px; width: 50%; }
window { display: block; }
.target { width: 100%; height: 64px; }
```
