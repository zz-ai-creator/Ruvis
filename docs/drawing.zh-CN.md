# 带空间索引的绘图与编辑器视口

[文档目录](README.zh-CN.md) · [English](drawing.md) · [交互示例](../crates/ruvis/examples/drawing.rs)

单个需要独立布局的图形可使用[矢量节点](vectors.zh-CN.md)。大量对象共享独立世界坐标时可使用 `Drawing`。它持有几何数据、空间索引以及一个可选的分块视口。应用负责工具、文档历史、持久化和选择策略。对象 ID 应在编辑期间保持稳定。图块句柄由绘图层管理，每个对象没有独立的焦点或无障碍节点。

## 接入顺序

1. 启用 `ui`，准备一个有明确逻辑尺寸的空容器，不设边框和内边距，不混用其他子节点提供器。
2. 在应用状态中保存 `Camera` 和 `Drawing`。用一个或多个不可变矢量部件构造 `Graphic`，通过 `set` 注册唯一的 u64 键。复用相同键会替换原对象。
3. 将输入投影到世界坐标。点选调用 `hit`，框选调用 `intersecting`，只需候选对象时调用 `query_bounds`。使用 `replace_part`、`set` 和 `remove` 编辑几何。
4. 编辑、缩放、平移、调整视口、改变显示比例或强调色后，在场景渲染前调用 `sync`。改挂其他容器之前先调用 `detach`。
5. 按世界区域独立导出。通过局部更新和完整重建的画面对照，验证裁剪、高 DPI 和滤镜边界。

```rust
use ruvis::ui::{Camera, Drawing, Graphic, Ink, Scene, Vector};

let mut scene = Scene::new(640, 400, 1.).unwrap();
let root = scene.root();
let mut drawing = Drawing::new();
let line = Vector::line([30., 25.], [200., 25.], 4., Ink::Accent).unwrap();
drawing.set(42, Graphic::new(line)).unwrap();
let mut camera = Camera::default();
camera.zoom_at([120., 25.], 2.).unwrap();
assert_eq!(drawing.hit(camera.unproject([120., 25.])), Some(42));
drawing.sync(&mut scene, root, [640, 400], camera).unwrap();
scene.render().unwrap();
let image = drawing.export([20., 15., 200., 30.], 3., 0x008080).unwrap();
assert_eq!(image.size(), [600, 90]);
```

## 坐标与命中

`Matrix::from_row(a, b, c, d, tx, ty)` 将点映射到 `(a*x + c*y + tx, b*x + d*y + ty)`。`Scene::set_matrix` 以节点左上角为原点，覆盖已有的中心变换。`set_transform` 可切回中心变换。两者都不改变布局尺寸。矩阵必须有限且可逆。`local_to_world` 与 `world_to_local` 使用最近一次收集的场景几何，单位为逻辑像素，坐标换算本身不检查裁剪。

图元变换先于相机。放大倍率范围为 1/1024 至 1024。平移使用视口单位。以鼠标位置为锚点时，将视口点和绝对倍率传给 `zoom_at`。从物理输入出发，先调用 `scene.local_point`，除以显示比例，再调用 `camera.unproject`。继续调用 `graphic.local_point` 可进入对象自身的坐标系。

空间索引按世界包围盒选择以 2 的幂递增的网格尺寸。每个对象最多占用四个索引格，大型背景对象使用较粗的层级。查询遍历已占用的行列，按对象键去重，再按深度和 ID 排序。覆盖全文档的查询仍可能返回全部对象。坐标采用 f32，离原点很远时会失去亚像素精度，宜将待编辑几何保留在局部原点附近。

点选在图元局部空间检查实际轮廓以及每一层裁剪。框选在矩形边缘和遮罩边界切分线段，以识别孔洞和局部相交。大量相交的裁剪边会增加精细选择成本。`Vector::distance` 计算到绘制区域的局部距离，包含描边宽度。填充内部为零，没有可见几何时为无穷。曲线边界采用细分线段。全透明对象不参与命中，滤镜和投影不扩展交互范围。

## 损伤、图层与滤镜

视口按照 128 逻辑像素分块，共享边缘使用同一取整方式。编辑使新旧范围及滤镜影响区失效。`replace_part` 复用未变路径并重新计算对象包围盒。下一次同步只更新脏块，固定尺寸的内容替换保留布局。`DrawingFrame::tiles` 记录重建图块数。`submissions` 统计逐块提交的图元，同一对象横跨多块时会重复计数。相机变化使整个视口失效。没有变化时同步不会生成新图块。

每个对象将部件按顺序画入独立透明层。滤镜依次使用上一次的输出。模糊采用三轮水平和垂直盒式滤波，半径取整到物理像素。投影取输入 Alpha，按最近像素偏移并模糊，再把原内容画在上面。颜色矩阵为四行五列，输入为归一化直通 RGBA 和常数。为保证外部透明，拒绝正的 Alpha 偏置。滤镜完成后取局部裁剪路径的交集，对整组应用一次透明度和混合模式。支持源覆盖、加法、正片叠底、滤色、叠加、变暗、变亮、差值、排除、强光、柔光、颜色减淡与加深、色相、饱和度、颜色和明度。

使用 `sync_paths` 仅为脏瓦片提交可复用路径。遇到需要隔离合成的对象，该瓦片使用软件位图。普通 `sync` 始终使用软件瓦片。详见[绘制模式和渲染后端](path-submission.zh-CN.md)。

## 资源限制与导出

每个对象最多 32 个裁剪路径和 32 个滤镜。模糊半径上限为 256 世界单位，各轴投影偏移上限为 4096。临时滤镜边距每侧最多 2048 物理像素，工作层上限为 800 万像素。含边距后每边不超过 512 像素的对象可在一次同步或导出中跨块复用局部栅格，临时像素缓存预算为 16 MiB。更大的对象按图块和滤镜边距绘制，曲线边缘覆盖可能受栅格范围影响。

视口与导出上限均为 3200 万物理像素。视口最多 16384 块。`export([x,y,width,height], scale, accent)` 将尺寸向上取整并按 256 物理像素分块。`pixels()` 返回从上向下排列的预乘 RGBA8。`png()` 编码直通 Alpha。`into_image()` 复用位图。导出只包含绘图对象，不包含其他场景节点及窗口装饰。

## 运行和验证

```sh
cargo run --locked -p ruvis --features desktop --example drawing
cargo run --locked -p ruvis --features desktop --example drawing -- --export=target/drawing.png
cargo test --locked -p ruvis --features ui --test drawing
```

拖动圆盘可移动对象，拖动空白处可平移。按 + 和 - 缩放，按 0 重置。Windows 的可选 `drawing_angle` 测试需要将 ANGLE 放在测试程序旁，并通过 `RUVIS_TEST_LUID` 指定十进制适配器 LUID。它对三档显示比例检查图块合成的整图 RGB，并验证直接变换矢量的内外采样点。

## 保留绘制操作

Drawing 第 4 版增加 `set_paint` 和 `get_paint`。绘制操作与普通图形共用 ID、层级顺序、选择和删除机制。使用 `set_paint` 替换完整操作。普通矢量图形仍用 `get` 和 `replace_part`。绘制状态支持 Canvas2D 的画笔、描边、滤镜、阴影和合成模式。空间参数使用世界坐标单位。局部裁剪路径放在 `Paint::clips`，其他画布的像素遮罩无法直接复用。

```rust
use ruvis::ui::{Drawing, canvas::{Brush, FillRule, Gradient, PathBuilder},
                drawing::{Paint, PaintSource}};

let mut drawing = Drawing::new();
let mut path = PathBuilder::new();
path.move_to(8., 8.);
path.line_to(88., 8.);
path.line_to(48., 56.);
path.close();
let mut ramp = Gradient::linear([8., 8.], [88., 8.]);
ramp.add_stop(0., [26, 99, 218, 255]).unwrap();
ramp.add_stop(1., [20, 180, 120, 255]).unwrap();
let mut paint = Paint::new(PaintSource::Fill(path.finish().unwrap(), FillRule::Winding));
paint.state.fill = Brush::Gradient(ramp);
drawing.set_paint(10, paint).unwrap();
```

用 `PaintSource::Image` 裁切图片，用 `Brush::Pattern` 平铺，用 `Paint::pixels` 在指定区域覆盖 RGBA 数据，用 `PaintSource::Clear` 清除。插入文字前先注册字体。`PaintSource::Text(value, anchor, stroke)` 的最后一个参数为假时填充，为真时描边。文字需要有可索引的非空轮廓。选区使用未微调轮廓。缓存遮罩由 CPU 生成、GPU 采样，矢量文字由片元着色器计算覆盖率。

`sync_paths` 按图块内的绘制顺序编译操作，与 Canvas2D 共用有容量上限的绘制程序。复制等影响源图形范围外像素的合成操作会使整个视口失效。隔离组和超过记录或着色器上限的批次可能回退到软件图块。核验时结合 `PathFrame::bitmap_tiles`、`image_ops`、`glyph_runs` 和渲染器提交统计。浏览器验证流程见 [Canvas2D 回归](canvas.zh-CN.md)。
