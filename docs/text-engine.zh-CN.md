# 文字引擎与大规模文档编辑

Scene 管理输入、排版和绘制。可选的 authoring Document 为自定义编辑器保存富文本段落。text_area 仍用原有存储。UTF-8 偏移、字素导航、物理设备坐标和无障碍字符序号分开处理。

## 实施顺序与验收

1. **双向布局**。父级设置行内方向，原子子项用 set_inline_bidi 设置作用域。Isolate 允许 Auto，其余两种覆盖要求明确方向。仅在计算视觉顺序时处理作用域，保留原文、Tab 顺序和节点身份。单叶内部字形覆盖、独立控件间的统一选区仍有限制。
2. **断行**。set_run_paragraphs 按源段传 RunParagraph，包含空段，空数组恢复继承。非法语言或非有限词距在写入前拒绝。逐段覆盖 Skia Paragraph 语言与断行策略。软连字符仅在实际换行处显示当前字体的连字符，保留原始字节区间。尚无自动词典断字，也不按连字符宽度回溯断点。
3. **富文档**。开启 authoring，编辑前设置 set_history_limit。替换、格式化、style_paragraphs 和内嵌对象插入按段记录逆操作，保留对象身份，剥离排版缓存。上限按操作数计，零关闭，新编辑清除重做记录。
4. **大文本**。position_at_byte 与 byte_offset 按 LF 连接语义惰性建立树状数组，每 64 段一项。同段数编辑只更新受影响的和，增删段后首次查询重建。关闭历史时，均匀单样式段可就地修改。layout_window 仅保留视口及预取段的排版。单个超长段仍会整段重排。
5. **编辑交互**。双击按 Unicode 词边界选择，三击选择硬换行段，密码框全选。遵循选区开关和手势消费。宿主在移动时扩选，捕获后停在边缘按经过时间继续扩选，到边界、松手或失焦停止。
6. **输入法与辅助技术**。桌面 IME 优先使用变换和裁剪后的物理插入矩形，必要时回退到光标区域。AccessKit 为缺少几何的行尾 LF 提供零宽字符。分开验证多行范围、预编辑和受保护内容。真实系统候选窗与读屏语音仍需人工验证。
7. **绘制**。排版与编辑共享 Skia Paragraph 的度量和字形位置。由 Skia 在目标表面绘制，单独核验选区、预编辑、透明度、变换与裁剪。
8. **验收**。执行下列命令及原 L3 矩阵。各加速路径分别与同平台软件画面对照，诊断读回放在计时外。Ruvue 双 Rust 宿主验证三类方向作用域及逐段语言和断行，相邻复选框焦点环的 19 像素差异单列保留。

按[浏览器构建说明](web-settings.zh-CN.md)准备 Emscripten，核对 Skia CPU 输出。Windows 原生示例不传参数时使用 CPU，指定十进制 DXGI LUID 时使用 [Vulkan](skia-gpu.zh-CN.md)。

```sh
cargo test --release -p ruvis --features authoring --test authoring hundred_thousand -- --ignored --nocapture
cargo run --release -p ruvis --features skia-gpu,large-editor --example editor_matrix
cargo run --release -p ruvis --features skia-gpu,large-editor --example editor_matrix -- <adapter-luid>
python tools/editor_matrix.py <chrome-path>
```

## Release 实测

> **历史测量。** 下列数据仅适用于原构建。当前验证请查看[桌面 Skia CPU 与 Vulkan](skia-gpu.zh-CN.md)和[浏览器 Skia CPU](web-settings.zh-CN.md)。

Windows x64，ANGLE D3D11，Chrome 159.0.8154.108。对照 c1bb661 与 19a015e。editor_matrix 使用 640×320、12 行文字，移动折叠光标。交替顺序三轮，每轮预热 10 帧、计时 100 帧，各分位取三轮中位。计时覆盖提交，不含诊断读回与显示延迟。浏览器与桌面各用自己的字体环境。

| Backend | P0 P50 / P90 (ms) | P1 P50 / P90 (ms) |
|---|---:|---:|
| Windows CPU | 8.263 / 8.457 | 6.784 / 7.157 |
| Intel UHD D3D11 | 8.345 / 9.057 | 0.258 / 0.279 |
| RTX 3060 Laptop D3D11 | 7.974 / 8.628 | 0.409 / 0.529 |
| WebGL2 Intel D3D11 | 12.2 / 13.1 | 0.5 / 0.5 |

预热后 100 帧统计的纹理上传量，桌面每张卡从 149,160 字节、WebGL2 从 145,288 字节降至零。桌面首次图集上传 9,724 字节。三处光标和一处选区在单独读回时均与软件参考一致。选区、打字和预编辑不沿用上述提速结论。

文档对照交替六轮，十万段共一百万个 ASCII 数字，视口 40 段，在中间段连续插入 1,000 次，每次仅重排一段。各轮 P50/P90/P99 中位从 68.75/130.50/141.60 微秒变为 67.70/119.80/133.35 微秒。关闭历史，轮次间有波动，不能外推到应用端到端延迟。

[多行编辑器窗口化](editor-runtime.zh-CN.md)
