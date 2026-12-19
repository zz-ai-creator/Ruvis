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
