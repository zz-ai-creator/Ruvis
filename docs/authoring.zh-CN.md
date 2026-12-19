# 文档编辑与图形创作

[English](authoring.md) · [保留式绘图](drawing.zh-CN.md) · [文本编辑](editor.zh-CN.md)

可选特性 `authoring` 提供文档排版、矢量运算、分块图像、导出和颜色管理。`media` 可单独启用，提供动画图像和静态 AVIF 解码。两者都会启用 `ui`，按当前锁文件需要 Rust 1.88 或更高版本。默认几何构建无需这些特性。

## 实施顺序与验收

| 顺序 | 组件 | 接入与验收条件 |
| --- | --- | --- |
| 1 | Document | 跨段替换和修改选区格式，保留字素边界与内联对象 |
| 2 | 排版窗口 | 十万段文档显示十段，滚动一段时只排版新增的一段 |
| 3 | 字体排版 | 传递字体特性和变化轴，混合方向文字保留光标方向信息 |
| 4 | Region | 验证并集、交集、差集、异或及带孔轮廓的扩展与收缩 |
| 5 | 画笔 | 将压力、倾斜和经平滑处理的中心点生成共享路径 |
| 6 | Group | 嵌套裁剪相交，保留未变图形，移除退出的标识 |
| 7 | Pyramid | 只加载所选分辨率的可见块，按字节预算淘汰 |
| 8 | Animation | 验证帧切换、循环、解码限制及静态 AVIF |
| 9 | 输出 | 导出高清绘图，核对 PDF 对象表，按物理尺寸提交页面 |
| 10 | 颜色 | 验证 ICC 往返转换，线性合成保留大于一的数值 |

## 存储、排版与编辑

Document 按硬换行分段，每段独立保存字符串与格式边界。`Position(row, byte)` 的段号和 UTF-8 字节位置从零开始。替换和格式修改使用字素边界上的半开区间。插入换行符会拆段，返回值是下一次插入的位置。内联对象占用 U+FFFC，宿主通过标识管理其内容。

```rust
use ruvis::ui::authoring::{Document, Format, Position};
let mut doc = Document::new("Sample");
doc.format(Position(0, 0)..Position(0, 6), Format {
    weight: 650,
    features: "'liga' 1".into(),
    axes: "'wght' 650".into(),
    ..Format::default()
}).unwrap();
doc.object(Position(0, 6), 1, [18., 18.]).unwrap();
assert_eq!(doc.layout(0..1, 320.).unwrap(), 1);
assert_eq!(doc.layout(0..1, 320.).unwrap(), 0);
```

宿主提供可见段落范围与宽度。排版缓存以段为单位，编辑没有硬换行的长段时会重排整段。插入硬换行可能移动后续段落记录。在排版前通过 `fonts()` 注册自定义字体。特性和变化轴的实际效果取决于字体支持。

通过 `shaped` 读取行信息并从坐标创建 Parley 光标。将完整光标传给 `step` 按视觉顺序移动，编辑后重新定位。`fragments` 按视觉顺序输出单色字形轮廓与内联对象位置。轮廓可用于 Canvas2D 路径或 Drawing 图形，对象由宿主解析。纯位图字形需要单独绘制。Document 与单样式场景编辑器独立，输入法、选区交互和历史由宿主接入。

## 共用几何与图形管理

`Region::from_path` 复用保留式绘图的曲线展平算法，在输入坐标系内闭合贝塞尔轮廓。需要特定精度时应先缩放。布尔运算使用奇偶填充，轮廓偏移使用归一化后的方向。空结果没有路径。`pen_path` 接受归一化压力和以度为单位的倾斜角，倾斜幅度增大笔尖宽度，中心点向上一个采样点平滑。笔迹使用非零环绕规则填充。

Group 用稳定标识管理叶图形。`placed` 生成快照，将组内裁剪转换为叶节点局部坐标并合并变换。`include` 拒绝重复标识。子组改变后需重新生成父组快照。GroupDrawing 验证变化的叶图形后原位更新原生 Drawing，复用其空间索引、损伤区域和瓦片缓存。混合、透明度与效果属于各个 Graphic。组快照不额外创建独立合成表面。

## 图像和输出

Pyramid 接收原图坐标范围和设备缩放。第零级是原始分辨率，第 n 级的宽高除以 2ⁿ 后向上取整。加载器接收该层的 x、y、宽、高，边缘块可能小于标准块。每份缓存对应一个不可变图源。外部持有的图像引用可在缓存淘汰后继续存在。降采样数据和 I/O 调度由宿主提供。

`Animation::decode` 保存 GIF、APNG、WebP 的显示帧或一张静态 AVIF。解码后 RGBA 数据上限为 512 MiB，帧数上限为 4,096，编解码器临时内存另计。帧间隔至少一毫秒。`sample` 按调用方时间循环播放，有限次数的停止由宿主控制。不支持的 AVIF 编码配置返回错误。

`Region::svg` 输出可编辑路径。`Drawing::export` 按指定倍率光栅化，SVG 内嵌透明 PNG，PDF 在白纸上放置 RGB 图像，按目标 DPI 和每英寸 72 点换算物理尺寸。PrintTarget 接收单页 PDF 和以点为单位的页面尺寸。宿主负责选择打印机和提交打印队列。阅读器可能对页面重采样。

`convert_rgb` 在指定 ICC 配置之间转换非预乘浮点 RGB。`ColorProfile` 支持读取 ICC 数据，提供 sRGB 和 Display P3。`Linear::over` 要求输入为相同线性工作空间内的非预乘 RGBA。上述操作不改变场景帧缓冲格式，也不自动配置显示器色彩管理。

## 运行

```sh
cargo run --locked -p ruvis --features authoring --example authoring -- target/pages
cargo test --locked -p ruvis --features authoring,media --test authoring --test media
```

[示例](../crates/ruvis/examples/authoring.rs) 将排版后的标题、内联图形和压感笔迹按三倍逻辑分辨率导出。
