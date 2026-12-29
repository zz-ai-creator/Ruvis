# Skia 的几何、色彩和文字能力评估

[创作工具](authoring.zh-CN.md) · [渲染规范](rendering-policy.zh-CN.md) · [迁移核验](skia-migration.zh-CN.md) · [依赖及体积实测](skia-dependency-results.zh-CN.md)

以下结论针对 `skia-safe 0.157.0` 的安全 Rust 接口。复现项目列出验收范围，运行结果另见迁移核验记录。所有改动均在可选的 UI 或创作特性内，默认几何核心不需要 Skia。

## 区域运算改用 Skia PathOps

[Region](../crates/ruvis/src/ui/authoring/geometry.rs) 先按奇偶规则调用 `simplify` 消解相交和重复轮廓，再调用 `as_winding` 使孔洞和外圈反向。并、交、差、反向差、异或交给 `Path::op`。只取任意一侧时直接复制已归一化的区域。

偏移使用 `fill_path_with_paint` 生成宽度为偏移绝对值两倍的闭合描边，采用原 `i_overlay 9.3` 默认的斜切连接。正偏移取区域与描边的并集，负偏移减去描边。内外边缘同时参与运算，完全侵蚀或孔洞消失均为合法结果。不经过像素化。新实现不要求 `i_overlay` 及其 `i_float`、`i_shape`、`i_tree`、`i_key_sort` 依赖。浮点运算不保证与原实现的坐标量化、起点、轮廓顺序或 SVG 字节一致。

调用方应从 `ruvis::ui::authoring` 导入同名的七个 `OverlayRule` 变体，改用 `let ring = shell.combine(&hole, OverlayRule::Difference)?;`。求解失败、非有限路径或不符合线性轮廓契约的输出返回 `Err(Error::Invalid)`。空集为 `Ok(region)` 且 `region.path().is_none()`。

复现见 [authoring 测试](../crates/ruvis/tests/authoring.rs) 的 `polygon_algebra_and_offsets`、`region_normalizes_crossings_duplicates_and_holes_for_both_fills`、`bevel_offsets_merge_neighbours_and_erase_collapsed_interiors` 和 `curves_holes_and_degenerate_inputs`。另由单测 `pathops_failure_and_empty_geometry_are_distinct` 检查求解失败与空集的区别。

## 截断斜接

Skia 的 `PaintJoin` 只提供斜接、圆角和斜切。示例中心线依次经过 `(-10,20)`、`(0,0)`、`(10,20)`，线宽 4、斜接限制 1.5。标准斜接超过限制后直接退到斜切，点 `(0,-2.5)` 落在轮廓外。`MiterClip` 应保留此点，并在 `y=-3` 截止。

[补充几何](../crates/ruvis/src/ui/graphics/clipped.rs) 使用 Skia 虚线化后的中心线，在每个超限接点沿外侧切线延伸到垂直于角平分线的截面。空距离边不产生新方向，曲线取端点到首个不同控制点的切线。每个闭合轮廓单独接回首边。Skia PathOps 将同绕向补片并入原有描边，保留端帽、孔洞和虚线断点。若限制小到截面已落在斜切边以内，仍保留原斜切边。无法合并时返回 `None`。

没有新增库。仅截断斜接额外遍历一次中心线，有补片时增加一次路径并集和绕向归一化。模块内单测覆盖正反向、未超限、折返、重复端点、闭合边、曲线和断开的子路径。待 Skia 直接提供等价的截断斜接且绘制和命中验证通过，即可移除此补充步骤。

## ICC 保留 moxcms

[输出接口](../crates/ruvis/src/ui/authoring/output.rs) 公开可编辑的 `ColorProfile`，需要读取和编码 ICC 文件，并对非预乘浮点 RGB 做显式转换。Skia 的 `ColorSpace::new_icc` 可从受支持的 ICC 构造绘制色彩空间，`ColorSpace::serialize` 提供 Skia 自身的序列化。该接口只公开一组传递函数。组合 Surface 的色彩转换也无法提供 ICC 标签编辑和独立通道曲线的文件往返。

复现 `icc_keeps_independent_channel_curves_and_validates_samples_first` 将 sRGB 的红通道改为线性，清除统一的 CICP 声明，编码再读取。输入三个相等的中灰分量时，转回 sRGB 后红分量应更大。无穷值应在写入前报错。`icc_roundtrip_and_linear_blend` 另验 Display P3 往返和线性合成，保持原阈值。

`authoring` 保留 `moxcms 0.8.2`，锁文件中的直接依赖是 `num-traits` 和 `pxfm`。当前转换还需一份输入副本。待安全接口能编辑并编码 ICC、处理各通道曲线及等价的浮点转换，且上述用例通过后，再替换此依赖。

## Unicode 边界与排版分工

[文档排版](../crates/ruvis/src/ui/authoring/document.rs) 只用 `get_base_direction` 查找首段隔离区外的首个强方向字符。无强方向时沿用从左到右。Skia Paragraph 负责实际塑形、行布局、字形和命中信息，避免为获取初始方向先构造整段双向级别表。

| 保留项 | 独立复现与原因 | 移除条件 |
|---|---|---|
| `unicode-segmentation 1.14.0` | [选区](../crates/ruvis/src/ui/selection.rs)、编辑、换行提示与无障碍需要 UTF-8 原文的字素边界。`byte_lookup_and_edits_distinguish_scalar_and_grapheme_boundaries_before_layout` 在排版前定位组合音标、ZWJ 表情、旗帜和肤色修饰符内部的字符边界，允许定位，拒绝从字素内部编辑。 | 安全接口能在没有字体和排版的情况下对原文做等价分段，并通过编辑、换行和无障碍测试。 |
| `unicode-bidi 0.3.18` | [行内布局](../crates/ruvis/src/ui/inline.rs) 还要重排独立控件，绘制也查询字符方向类。`direction_matches_first_paragraph_without_resolving_all_runs` 用空串、中性字符、隔离、分段和混合方向与原先的首段级别比较。`auto_direction_mixed_controls_preserve_logical_tab` 检查视觉顺序和逻辑焦点。 | 安全接口能在排版前给出段落方向、字符方向类与含控件的双向次序，并保留光标、选区和焦点行为。 |

两项依赖均由 `ui-core` 启用，当前锁文件中都没有传递依赖。Skia Paragraph 在排版后能按 UTF-16 偏移查询字形和字素信息。该次测量启用的 `textlayout` 和内嵌 ICU 数据没有向上述调用点提供独立的安全分段与双向分析入口。为未显示的段落先排版会破坏可视范围排版的约束。

## Slint 1.19.1 的 Windows x64 产物对照

本机历史样本使用 [Slint Skia CPU](../tools/fluent-lab/slint/Cargo.toml) 的 `renderer-skia-software`。构建指纹包含 `i-slint-renderer-skia` 和 `softbuffer`，未选择独立的 `renderer-software`。下列记录来自只读检查，未启动程序，也未重新构建。

- `target/acceptance/builds/build-slint/release/build/` 下的 `*/*/fingerprint` 文件记录 Slint 使用 `shared-parley`、Parley 0.12.0 使用 `complex-scripts`、ICU4X 2.4.0 的 `icu_normalizer` 和 `icu_segmenter` 启用 `compiled_data`。本地依赖 `i-slint-renderer-skia-1.19.1/itemrenderer.rs` 的文本绘制经过 `sharedparley::draw_text`。
- 同一构建的 `skia-safe/b89679768bc5f8e9/fingerprint/lib-skia_safe.json` 与 `skia-bindings/2e77ad5aeca836f6/fingerprint/lib-skia_bindings.json` 均有默认特性带来的 `embed-icudtl`，均未启用 `textlayout`。在 `skia-bindings 0.157.0` 中，`src/lib.rs` 的 ICU 模块和 `build_support/binaries_config.rs` 的 Windows 数据文件清单都要求 `textlayout`。仅凭 `embed-icudtl` 无法判定文件是否嵌入。该构建的 `out/skia` 目录也没有 `icudtl.dat`。

取同机 `target/release/build/skia-bindings/0296f024e63bdd2c/out/skia/icudtl.dat` 为参照，长度 10,824,576 字节，SHA-256 为 `e1ed8f674bb8449731b79cae956042da59f9ecbd37c8d3f86586a22b4836e5b2`。在文件原始字节中搜索完整连续数据，偏移均从零起算。

| 产物 | 字节数 | SHA-256 | 完整数据首次出现的文件偏移 |
|---|---:|---|---:|
| `target/acceptance/builds/build-slint/release/ui-slint-demo.exe` | 13,973,504 | `7c54dab509a5e8b48efda5f4c7cc421c7a3b69392076d7c5e2569ec0a18f1b09` | 未命中 |
| `target/desktop-skia/after/apps/slint.exe` | 13,973,504 | `c6a628c0e40a282ca48a3689d95365fbd47a9f83dbe5c4f3669c8f5eb73f04e5` | 未命中 |
| `target/desktop-skia/after/apps/pure.exe`（历史 Ruvis 对照） | 24,009,728 | `99bf2a8207a2be9027516575f13110bcb0720d5c953a96230ef5d29bb95b7e4d` | 10,755,896 |

`ui-slint-demo.exe` 在偏移 8,863,676 处含有 `i-slint-renderer-skia-1.19.1`。进一步读取本地 `icu_segmenter_data-2.4.0/data` 和 `icu_normalizer_data-2.4.0/data` 的 Rust 字节串，将转义还原后逐串查找。以下列出每个文件中命中的最长字节串，任何一行均可通过读取该区间后与对应字节串直接比较来复核。

| 来源 | 字节数 | 首次命中偏移 |
|---|---:|---:|
| `segmenter_dictionary_auto_v2.rs.data` | 2,007,110 | 9,199,547 |
| `segmenter_dictionary_extended_v2.rs.data` | 472,213 | 11,470,657 |
| `segmenter_break_grapheme_cluster_v1.rs.data` | 5,178 | 9,067,090 |
| `segmenter_break_line_v1.rs.data` | 8,750 | 9,190,214 |
| `segmenter_break_word_v1.rs.data` | 6,820 | 12,263,374 |
| `normalizer_nfc_v1.rs.data` | 5,308 | 8,781,072 |

因此该 Slint Skia 样本确有内嵌 ICU4X 数据。未发现上述同版 Skia 数据文件的完整原始字节。静态匹配不能说明每一段在运行中是否被调用，也无法排除其他压缩或外部资源。程序大小的差值包含其他模块，不能全归于 ICU。
