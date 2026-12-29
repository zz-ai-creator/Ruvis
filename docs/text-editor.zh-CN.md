# 文字排版与编辑器

执行顺序为先确定片段和段落，再生成行、选区与输入法几何，最后验证辅助技术、字形绘制和缓存。Ruvue 负责层叠和映射，按 run-typography、inline-direction、text-language、editor-selectable 能力值 1 探测。保留原性能门禁。真实候选窗、读屏器及其他驱动需单独验收。

## P0-1 逐段整形

先调用 set_text_runs，再按源顺序分别传 set_run_styles 和 set_run_typography。保留空段槽位。前者负责字体族、背景和装饰，后者传完整字距、OpenType 特性和轴值。空数组恢复继承，替换内容后重新绑定。测量和绘制共享整形参数，换行与浮动排除按 UTF-8 区间裁剪两组属性。

## P0-2 行内方向

set_inline_direction 为行内上下文指定 Auto、Ltr 或 Rtl。用 U+FFFC 表示原子盒，按 Unicode 双向级别重排各行片段，保留边距、句柄和键盘顺序。Skia Paragraph 处理片段内部。未设置时保留源顺序。单片段只取起点级别，尚不保证跨叶混合级别、显式 isolate 和 override 等同浏览器。

## P0-3 语言与断行

set_text_language 将语言标签传给 Skia Paragraph。段落用 set_paragraph_style 明确词距、单词拆分、紧急折行与标点严格度。普通文字启用 wrap，多行编辑器按可用内容宽换行。断行与字形受 Skia 使用的 Unicode 数据及平台字体影响。

## P0-4 选区与编辑

普通文字使用 set_selectable。编辑器使用 set_editor_selectable，关闭时在活动端收起范围，拒绝拖选、扩选和全选，保留插入点和编辑能力。只读单独控制写入。禁选不提供保密保证。

## P0-5 输入法

软换行边界优先下一行起点。绘制后 ime_anchor 返回经过滚动、变换和裁剪的物理客户区矩形。完全不可见时返回 None。原 caret_area 继续提供夹取后的兼容坐标。浏览器宿主负责从画布换算到视口。

## P0-6 辅助技术

editor_lines 以 UTF-8 返回已提交的视觉行，换行符归前一行。AccessKit 每行一个 TextRun，选区两端按行内扩展字素索引双向换算。只有覆盖整行时才发送完整字符几何。密码和预编辑不暴露范围。

## P0-7 字形合成

由 Skia 处理字形覆盖率与前景透明度。透明目标避免使用依赖不透明底色的 LCD 合成。实际后端与逐像素结果分别核验。

## P0-8 大文档

Document::layout_window 按可见段落和两侧预留数量保留整形缓存，返回重建下标。调用者按下标更新瓦片，滚动时另处理位置变化。cached_text 报告缓存段落数及其源字节。编辑器先按实际字形掩码裁行，再遍历像素。多行字段默认使用完整排版。按需启用[窗口化排版](editor-runtime.zh-CN.md)，超长单段的边界条件见该文档。

```sh
cargo test --locked -p ruvis --features skia-gpu,authoring --test inline --test authoring --test edit --test text_runs
cargo test --locked -p ruvis --features desktop --lib multiline_ranges_use_row_local_graphemes
cargo test --locked -p ruvis --features skia-gpu --test inline -- --ignored --test-threads=1 --nocapture
```
