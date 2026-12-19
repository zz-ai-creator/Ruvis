# Ruvis 文档

[项目概览](../README.zh-CN.md) · [English](README.md)

| 目标 | 文档 |
| --- | --- |
| 打开原生窗口或离屏运行 | [设置示例与 trace](../README.zh-CN.md) |
| 在浏览器中运行和测试输入 | [WebAssembly 设置示例](web-settings.zh-CN.md) |
| 接入场景、输入和外部帧 | [集成契约](integration.zh-CN.md) |
| 查找布局、文字和绘制能力 | [样式接口](style-api.zh-CN.md) · [能力矩阵](style-capabilities.zh-CN.md) |
| 检查实际渲染器和运行库 | [平台验证](platforms.zh-CN.md) · [Windows ANGLE](gles.zh-CN.md) |
| 测量渲染及呈现开销 | [基准工况](baseline.zh-CN.md) · [测量方法](measurements.zh-CN.md) · [纹理对比](../tools/texture-bench/README.md) |
| 修改引擎 | [贡献指南](../CONTRIBUTING.md) · [Agent 指南](../AGENTS.md) |

## 一帧如何到达屏幕

宿主通过 [Scene](../crates/ruvis/src/ui.rs) 更新保留的节点。布局阶段计算逻辑边界。渲染阶段将变化映射为物理像素损伤，准备字形和图像，重绘受影响的区域。最后由桌面窗口或浏览器画布呈现。[能力清单](../crates/ruvis/src/ui/contract.rs)描述编译进场景的接口，设备可用性需要在运行时另行确认。

## 设计沿革

[M9 基础架构](m9.zh-CN.md) · [M9 性能优化](performance.zh-CN.md) · [M10 桌面能力](m10.zh-CN.md)

里程碑文档保留各阶段的设计背景。当前功能与部署方式以上面的使用指南为准。
