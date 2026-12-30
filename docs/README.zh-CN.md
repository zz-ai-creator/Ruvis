# Ruvis 技术文档

[项目首页](../README.zh-CN.md) · [English](README.md)

按应用中需要解决的问题选择章节。示例使用当前源码提供的 Rust 接口。

## 入门与集成

- [第一个场景](start.zh-CN.md)
- [场景所有权与帧生命周期](architecture.zh-CN.md)
- [渲染架构开发规范与迁移计划](rendering-policy.zh-CN.md)
- [Inspector 与统一诊断接口](inspector.zh-CN.md)
- [实时 Inspector 与统一调试协议](inspector-live.zh-CN.md)
- [Inspector 深度诊断与自动化](inspector-depth.zh-CN.md)
- [原生 Inspector 与框架调试扩展](inspector-native.zh-CN.md)
- [Inspector 开发工具与性能分析](inspector-analysis.zh-CN.md)
- [通用应用基础设施](application.zh-CN.md)
- [文档编辑与图形创作](authoring.zh-CN.md)
- [宿主集成与能力查询](integration.zh-CN.md)

## 几何与文字

- [行内布局与高级文字排版](inline.zh-CN.md)
- [文字排版与编辑器](text-editor.zh-CN.md)

- [布局、尺寸与溢出](layout.zh-CN.md)
- [保留模式矢量绘图](vectors.zh-CN.md)
- [绘制模式和渲染后端](path-submission.zh-CN.md)
- [历史 ANGLE 增量绘制方案](gpu-pipeline.zh-CN.md)
- [Canvas2D 即时绘图](canvas.zh-CN.md)
- [带空间索引的绘图与编辑器视口](drawing.zh-CN.md)
- [滚动与虚拟列表](lists.zh-CN.md)
- [二维虚拟网格](grid.zh-CN.md)
- [大规模应用的运行效率与内存](scale.zh-CN.md)
- [增量更新与虚拟化运行时](incremental.zh-CN.md)
- [按需行与资源预算](budgets.zh-CN.md)
- [历史 ANGLE 设备与呈现实测](device-runtime.zh-CN.md)
- [文字排版与字形绘制](text.zh-CN.md)

## 交互

- [指针、键盘与焦点](input.zh-CN.md)
- [输入设备、选区与数据传递](devices.zh-CN.md)
- [文本编辑与输入法](editor.zh-CN.md)
- [无障碍与辅助技术](accessibility.zh-CN.md)
- [弹层、对话框与提示](overlays.zh-CN.md)

## 图像与外部内容

- [图像与资源加载](images.zh-CN.md)
- [外部窗口与位图表面](surfaces.zh-CN.md)
- [纹理槽位所有权与同步协议](textures.zh-CN.md)

## 渲染

- [绘制、裁剪与效果](style-api.zh-CN.md)
- [过渡与动画时钟](motion.zh-CN.md)
- [损伤、缓存与呈现](rendering.zh-CN.md)

## 宿主与部署

- [桌面事件循环与窗口](desktop.zh-CN.md)
- [平台后端与运行检查](platforms.zh-CN.md)
- [Skia GPU 部署、Vulkan 呈现与诊断](skia-gpu.zh-CN.md)
- [WebAssembly 与浏览器输入](web-settings.zh-CN.md)

## 诊断与能力边界

- [性能分析与基准测试](profiling.zh-CN.md)
- [示例截图与实测数据](showcase.zh-CN.md)
- [未实现与未验证能力](limitations.zh-CN.md)
- [库依赖与 Skia 分工](dependency-audit.zh-CN.md)
- [Skia CPU 滤镜、字形、圆角与 PDF 实测](skia-effects.zh-CN.md)
- [Skia 路径验证与回退边界](skia-validation.zh-CN.md)

[贡献指南](../CONTRIBUTING.md)
