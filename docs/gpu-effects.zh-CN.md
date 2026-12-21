# GPU 原生效果与合成

[English](gpu-effects.md) · [软件与混合路径](effects.zh-CN.md)

在使用 GLES 或 WebGL2 的 Scene 上调用 `scene.set_gpu_effects(true)`。能力标记为 `gpu-effects = 1`。默认关闭，切换会使整帧失效。软件后端继续执行原有像素算法。应用需配套更新 WebGL 宿主、着色器与 ruvis-gles，不能只替换 WASM。

## 架构和实施顺序

Scene 维护绘制顺序与损伤。GPU 后端把当前帧缓冲用作工作面，先保存目标区域，再清空并绘制子树。每次滤镜读取独立纹理，禁止同时采样当前写入目标。各步使用预乘 RGBA8 中间结果。桌面按需升级当前上下文的四边形程序，浏览器通过相同的实例布局与着色器执行。

| 阶段 | 实现与验证 |
| --- | --- |
| P3-1 | 小半径高斯直接二维卷积，其余分轴。子树外采透明，背景模糊延续边缘，仅在本地盒与裁区交集内更新。标准差超过 16 物理像素时使用三轮盒滤波近似。 |
| P3-2 | 从内边缘生成偏移、扩张与模糊遮罩，逆序应用内阴影。外投影逐次读取前一步输出的 alpha，再将原内容盖回。 |
| P3-3 | 分段提交线性、径向、圆锥渐变和透明遮罩。精密圆锥角度使用物理轴比，传统字段保持 UV 坐标。颜色按物理像素有序抖动。 |
| P3-4 | 背景位于子树下方，按声明顺序执行滤镜。颜色矩阵在直通颜色上计算，再预乘。完成遮罩后与目标合成，组透明度作用于整体。 |
| P3-5 | 按嵌套深度复用快照纹理，采样受有效矩形约束。WebGL 池上限 3200 万像素，桌面按预算检查。未失效区域直接保留，未引入跨帧全图哈希。 |
| P3-6 | 对旧、新效果范围取并集，递归扩展与损伤相交的依赖区域。布局改变时保守重绘。两个相离的 64×64 组修改左侧时，测试断言仅重绘 [14,14,90,90)。 |
| P3-7 | 透明目标保留预乘 alpha。Windows 同适配器共享纹理先复制至私有 GPU 纹理，再经过同一子树滤镜。 |
| P3-8 | 先验证像素、实际设备、回退与传输量，再对同一动态场景计时。 |

## 能力边界

`Stats::gpu_effect_passes` 记录原生效果工作，`gpu_effect_fallback_pixels` 记录软件解析的效果区域，需同时检查 `gpu_fallback` 与上传、读回字节。变换组、圆角裁剪、独立径向遮罩、非 SourceOver 混合、虚线或点线轮廓等组合仍可能需要不透明目标软件回放。无法安全回放的透明或外部纹理组合及预算不足可返回错误。文字与图片仍可使用原有图集。验收范围不覆盖全部滤镜参数与浏览器 CSS 的逐像素等价性。

## 复测方法

在 Windows x64 上将配套 ANGLE DLL 放在 Release 程序旁，传入本次开机枚举到的十进制 DXGI LUID。浏览器测试使用启用硬件加速的 Chrome、Playwright 和 Pillow，标准输出保存为 UTF-8。可执行程序和浏览器脚本不带模式参数时保留含虚线描边的混合路径。原生性能对比的四条路径统一去掉虚线描边，透明画布用独立的 `--transparent` 运行验证。

前 12 帧与对应软件后端逐像素对照 RGB，只有随后 40 帧计时。每帧改变子节点透明度。提交时间不含诊断用 `finish`，含同步列为调用返回时的主机耗时，不能视为显卡时间戳或屏幕显示延迟。浏览器存在命令缓冲与计时精度限制。即使像素上传和回读均为零，仍有 GPU 内部快照复制。

```powershell
python -B tools/verify.py L3
cargo build --locked -p ruvis --release --features desktop,gles --example effect_matrix
& "$env:CARGO_TARGET_DIR/release/examples/effect_matrix.exe" $intelLuid > intel.log
& "$env:CARGO_TARGET_DIR/release/examples/effect_matrix.exe" $nvidiaLuid > nvidia.log
cargo build --locked -p ruvis --release --target wasm32-unknown-unknown --features webgl2 --example effect_matrix
python -B tools/effect_matrix.py $chrome --native > web.log
python -B tools/effect_matrix.py $chrome --transparent
python -B tools/effect_report.py intel.log nvidia.log web.log
```

## Windows x64 Release 实测

Chrome 159.0.8154.108 使用 Intel ANGLE D3D11。表内为中位数 / P90，单位 ms。192×128 场景包含圆锥渐变、内阴影、背景模糊、前景高斯和子树投影。三个 GPU 路径各 12/12 验证帧与对应软件 RGB 零差，像素上传量和计时段读回量均为零。浏览器 finish 仅代表主机调用时间，不据此给显卡排名。未计冷启动编译与首帧读回。两张显卡分别通过外部 D3D11 纹理滤镜对照、硬边遮罩和颜色矩阵通道交换。WebGL2 另验预乘颜色和画布透明度。

| 后端 | 同轮软件 | 提交 | 含 finish |
| --- | ---: | ---: | ---: |
| Intel UHD · ANGLE D3D11 | 14.250 / 18.127 | 0.171 / 0.264 | 2.496 / 2.751 |
| NVIDIA RTX 3060 Laptop · ANGLE D3D11 | 13.871 / 14.219 | 0.109 / 0.142 | 0.461 / 0.530 |
| WebGL2 · Intel UHD | 13.5 / 13.7 | 0.1 / 0.1 | 0.1 / 0.2 |

本轮首次启用原生效果时，含着色器初始化和验证读回，Intel 用时 5.341 秒，NVIDIA 用时 5.181 秒。首次使用可能阻塞交互帧。对启动延迟敏感的窗口应单独测试冷启动与热启动。

[启动与恢复](gpu-start.zh-CN.md)
