# 滚动与虚拟列表

[文档导航](README.zh-CN.md) · [English](lists.md)

- `scroll_area` 接受逻辑内容高度，子节点在视口内移动并裁剪。到边界后滚轮事件交给上层滚动容器。注册 `Role::ScrollArea` 可启用键盘滚动。
- `virtual_list` 管理固定视口中的子节点，按逻辑索引生成视觉内容。节点数上限为视口高度除以行高向上取整再加一。句柄代表复用槽位，数据记录由索引标识。排序后使用 `update_rows`。这一接口适用于固定行高的纵向列表。

## 变高列表

在空视口上使用 `keyed_list`，不要预先安装其他滚动提供者。每项包含唯一的 `u64` 键和 1 到 1,000,000 之间的逻辑行高，包含两端。挂载回调接收场景、行根节点和键。将子控件添加到行根节点。离开活动范围的行可能被释放，需要保留的状态应存入模型。

`update_keyed` 替换序列。顶部行的键仍存在时，根据行起点变化修正滚动偏移。例如在它之前插入高度为 32 的行，偏移先增加 32，再按可滚动范围限制。用 `keyed_row` 查询已挂载的行。普通兄弟节点的完整重排使用 `reorder_children`。

## 滚动一行

视口容纳三行，每行高 32 个逻辑单位。滚动 32 个单位后，第一条灰色行取代顶部白色行。提供函数接收逻辑索引。

```rust
use ruvis::ui::{taffy::prelude::*, Ink, Scene, Visual};

fn main() {
    let mut scene = Scene::new(200, 96, 1.).unwrap();
    let viewport = scene.append(scene.root(), Style {
        size: Size { width: length(200.), height: length(96.) },
        ..Default::default()
    }, Visual::Empty).unwrap();
    scene.virtual_list(viewport, 100_000, 32., |index| {
        let rgb = if index % 2 == 0 { 0xffffff } else { 0xeeeeee };
        Visual::Panel(Ink::Rgb(rgb), 0.)
    }).unwrap();
    scene.render().unwrap();
    assert!(scene.scroll_to(viewport, 32.).unwrap());
    scene.render().unwrap();
    assert_eq!(scene.pixels()[0] & 0xffffff, 0xeeeeee);
}
```

[布局、尺寸与溢出](layout.zh-CN.md) · [指针、键盘与焦点](input.zh-CN.md)
