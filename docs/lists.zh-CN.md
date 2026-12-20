# 滚动与虚拟列表

[文档导航](README.zh-CN.md) · [English](lists.md)

- `scroll_area` 接受逻辑内容高度，子节点在视口内移动并裁剪。到边界后滚轮事件交给上层滚动容器。注册 `Role::ScrollArea` 可启用键盘滚动。
- `virtual_list` 管理固定视口中的子节点，按逻辑索引生成视觉内容。节点数上限为视口高度除以行高向上取整再加一。句柄代表复用槽位，数据记录由索引标识。排序后使用 `update_rows`。这一接口适用于固定行高的纵向列表。

## 变高列表

在空视口上使用 `keyed_list`，不要预先安装其他滚动提供者。每项包含唯一的 `u64` 键和 1 到 1,000,000 之间的逻辑行高，包含两端。挂载回调接收场景、行根节点和键。将子控件添加到行根节点。离开活动范围的行可能被释放，需要保留的状态应存入模型。

`update_keyed` 替换序列。顶部行的键仍存在时，根据行起点变化修正滚动偏移。例如在它之前插入高度为 32 的行，偏移先增加 32，再按可滚动范围限制。用 `keyed_row` 查询已挂载的行。普通兄弟节点的完整重排使用 `reorder_children`。

## 直接定位

两种列表都支持 `Scene::scroll_to_index(viewport, index, align)`，索引从 0 开始，按最近一次成功更新的顺序计算。带键列表还支持 `Scene::scroll_to_key(viewport, key, align)`，按稳定的 `u64` 键定位。键索引额外占用与行数成正比的空间，平均查找时间为常数。两种方式都无需遍历或挂载中间行。

```rust
use ruvis::ui::ListAlign;

scene.scroll_to_key(viewport, key, ListAlign::Nearest)?;
scene.render()?;
let mounted = scene.keyed_row(viewport, key);
```

`Start`、`Center` 和 `End` 按最近测得的视口逻辑高度分别对齐顶部、中心和底部，滚动位置受首尾边界限制。`Nearest` 选择最短移动距离。超高行已经覆盖整个视口时保持原位。有效定位会中断当前滚动动画，键盘焦点不会主动转移。

返回类型为 `Result<bool, Error>`。偏移变化或新请求入队时返回 true，无需移动或重复提交同一待处理请求时返回 false。尚未测得正高度时，只保留最后一次定位请求，等布局可用后执行。按键定位会跟随重排，键被删除时请求失效。直接调用 `scroll_to` 会取代待处理请求。不存在的键、越界索引和不适用的视口返回 `Error::Invalid`，不打断原有滚动。过期句柄返回 `Error::Stale`。

下一帧渲染后再读取挂载行。复用池可能多保留一行，判断实际可见性时还需检查 `Draw.clip`。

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
