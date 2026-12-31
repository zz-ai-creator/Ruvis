use crate::ui::*;
use taffy::{
    Display,
    style_helpers::{length, percent},
};

fn viewport(style: Display) -> Style {
    Style {
        display: style,
        size: Size {
            width: percent(1.),
            height: percent(1.),
        },
        ..Default::default()
    }
}

fn disposable_branch(s: &mut Scene) -> Handle {
    let branch = s.append(s.root(), Style::default(), Visual::Empty).unwrap();
    for _ in 0..1024 {
        s.append(branch, Style::default(), Visual::Empty).unwrap();
    }
    branch
}

#[test]
fn scene_keys_survive_projection_reparenting_and_repeated_compaction() {
    for display in [Display::Flex, Display::Grid, Display::Block] {
        let mut s = Scene::new(192, 96, 1.25).unwrap();
        let root = s.root();
        let branch = disposable_branch(&mut s);
        let panel = s.append(root, viewport(display), Visual::Empty).unwrap();
        let wrapper = s.append(panel, Style::default(), Visual::Empty).unwrap();
        let text = s
            .append(
                wrapper,
                Style::default(),
                Visual::Text("Content".into(), 13., 400, Ink::Rgb(0x102030)),
            )
            .unwrap();
        let hidden = s
            .append(panel, viewport(Display::None), Visual::Empty)
            .unwrap();
        s.set_size_containment(panel, SizeContainment::Both)
            .unwrap();
        s.set_display_contents(wrapper, true).unwrap();
        s.remove(branch).unwrap();
        // Obtain and retire a new generation of an already used slot.
        let retired = s.append(root, Style::default(), Visual::Empty).unwrap();
        s.remove(retired).unwrap();
        let high = s.layout.highest;
        s.render().unwrap();
        assert!(s.layout.keys.is_some());
        assert_eq!(s.layout.peak, s.nodes.len());
        assert_eq!(s.node_parent(panel), Some(root));
        assert_eq!(s.node_parent(text), Some(wrapper));
        assert!(s.bounds(text).unwrap().is_some());
        assert_eq!(s.bounds(hidden).unwrap(), None);
        let first = s.append(hidden, Style::default(), Visual::Empty).unwrap();
        assert!(u64::from(first.1) > high);
        s.remove(first).unwrap();
        let replacement = s.append(hidden, Style::default(), Visual::Empty).unwrap();
        assert_ne!(replacement, first);
        s.set_display_contents(wrapper, false).unwrap();
        s.reparent(text, hidden).unwrap();
        s.reorder_children(hidden, &[text, replacement]).unwrap();
        s.reorder_children(panel, &[hidden, wrapper]).unwrap();
        s.apply(vec![Change::Layout(
            hidden,
            Box::new(viewport(Display::Flex)),
        )])
        .unwrap();
        let temporary = disposable_branch(&mut s);
        s.remove(temporary).unwrap();
        s.render().unwrap();
        let keys = s.layout.keys.as_ref().unwrap();
        assert_eq!(keys.local.len(), s.nodes.len());
        assert_eq!(keys.scene.len(), s.nodes.len());
        assert_eq!(s.layout.peak, s.nodes.len());
        assert_eq!(s.node_parent(text), Some(hidden));
        assert!(s.bounds(text).unwrap().is_some());
        assert_eq!(
            s.child_order(hidden).unwrap().collect::<Vec<_>>(),
            [text, replacement]
        );
        assert_eq!(
            s.child_order(panel).unwrap().collect::<Vec<_>>(),
            [hidden, wrapper]
        );
        for stale in [branch, retired, temporary, first] {
            assert_eq!(s.bounds(stale), Err(Error::Stale));
            assert_eq!(s.node_parent(stale), None);
        }
        let next = s.append(panel, Style::default(), Visual::Empty).unwrap();
        assert!(u64::from(next.1) > u64::from(temporary.1));
    }
}

#[test]
fn key_exhaustion_does_not_wrap_or_insert_a_node() {
    let mut s = Scene::new(16, 16, 1.).unwrap();
    let branch = disposable_branch(&mut s);
    s.remove(branch).unwrap();
    s.render().unwrap();
    s.layout.highest = u64::MAX - 1;
    let last = s.append(s.root(), Style::default(), Visual::Empty).unwrap();
    assert_eq!(u64::from(last.1), u64::MAX);
    s.remove(last).unwrap();
    assert_eq!(
        s.append(s.root(), Style::default(), Visual::Empty),
        Err(Error::Invalid)
    );
    assert_eq!(s.layout.total_node_count(), 1);
    assert_eq!(s.bounds(last), Err(Error::Stale));
}

#[test]
fn retiring_a_focused_node_cancels_callbacks_and_keeps_stale_queries_safe() {
    let mut s = Scene::new(48, 48, 1.).unwrap();
    let root = s.root();
    let h = s
        .append(root, viewport(Display::Flex), Visual::Empty)
        .unwrap();
    s.control(h, "Action", Role::Button).unwrap();
    s.render().unwrap();
    s.focus_preserving_modality(h).unwrap();
    let branch = disposable_branch(&mut s);
    s.remove(branch).unwrap();
    s.render().unwrap();
    assert!(s.layout.keys.is_some());
    assert_eq!(s.focused(), Some(h));
    s.request_frame(root, move |scene, _| scene.remove(h).unwrap())
        .unwrap();
    s.request_frame(h, |_, _| std::panic!("retired callback was delivered"))
        .unwrap();
    s.request_frame(root, move |scene, _| {
        assert_eq!(scene.focused(), None);
        assert_eq!(scene.node_parent(h), None);
        assert!(matches!(scene.child_order(h), Err(Error::Stale)));
        assert!(scene.accessibility_hidden(h));
        assert!(!scene.focus_eligible(h));
        assert!(scene.semantics(h).is_none());
        assert_eq!(scene.layout.parent(h.1), None);
        assert!(scene.layout.children(h.1).is_err());
        assert!(scene.layout.style(h.1).is_err());
        assert!(scene.layout.layout(h.1).is_err());
    })
    .unwrap();
    s.render().unwrap();
    assert!(!s.frame_pending());
}

fn grid(reserve: usize) -> (Scene, Handle) {
    let mut scene = Scene::with_capacity(640, 480, 1., reserve).unwrap();
    let h = scene
        .append(scene.root(), viewport(Display::Flex), Visual::Empty)
        .unwrap();
    let mut grid = VirtualGrid::new(1_000_000, 64, 12., 40.).unwrap();
    grid.frozen = [1, 1];
    scene
        .virtual_grid(h, "Table", grid, |[r, c]| format!("{r}/{c}"))
        .unwrap();
    scene.render().unwrap();
    assert!(scene.layout.keys.is_none());
    (scene, h)
}

#[test]
fn compaction_releases_excess_text_entries() {
    let (mut scene, table) = grid(0);
    assert!(scene.text_entries() > 2);
    scene.remove(table).unwrap();
    scene.render().unwrap();
    assert!(scene.layout.keys.is_some());
    assert!(scene.text_entries() <= 2);
}

#[test]
fn shrunk_grid_matches_a_reserved_tree_through_scroll_and_reuse() {
    let (mut s, h) = grid(0);
    let (mut reference, other) = grid(2048);
    let pinned = s.grid_cell(h, [0, 0]).unwrap();
    let discarded = s.grid_cell(h, [39, 15]).unwrap();
    for (w, height, scale) in [(200, 120, 1.25), (640, 480, 1.), (240, 160, 2.)] {
        for scene in [&mut s, &mut reference] {
            scene.resize(w, height, scale).unwrap();
        }
        for offset in [0., 73.5, 0.] {
            s.scroll_xy(h, offset, offset).unwrap();
            reference.scroll_xy(other, offset, offset).unwrap();
            s.render().unwrap();
            let mut pixels = vec![0; w as usize * height as usize];
            reference.render_into_xrgb(&mut pixels, false).unwrap();
            assert!(s.pixels() == pixels);
            assert!(s.layout.keys.is_some());
            assert!(reference.layout.keys.is_none());
            assert_eq!(s.grid_cell(h, [0, 0]), Some(pinned));
            assert_eq!(s.bounds(discarded), Err(Error::Stale));
            assert_eq!(s.grid_hit(h, 110, 96), reference.grid_hit(other, 110, 96));
            let boxes = |s: &Scene, h| {
                s.grid_cells(h)
                    .unwrap()
                    .map(|(addr, cell)| (addr, s.bounds(cell).unwrap()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(boxes(&s, h), boxes(&reference, other));
        }
    }
    s.remove(h).unwrap();
    let mut style = viewport(Display::Block);
    style.size.height = length(40.);
    let list = s.append(s.root(), style, Visual::Empty).unwrap();
    s.virtual_list(list, 1000, 10., |_| Visual::Panel(Ink::Accent, 0.))
        .unwrap();
    s.render().unwrap();
    assert!(s.scroll_to_index(list, 128, ListAlign::Start).unwrap());
    s.render().unwrap();
    let (first, slots) = s.virtual_rows(list).unwrap();
    assert_eq!(first, 128);
    assert!(slots.iter().all(|&slot| s.node_parent(slot) == Some(list)));
}

#[test]
fn fixed_clip_solves_real_resizes_locally_and_cancels_on_mutation() {
    use taffy::{Overflow, Position, Size, Style};
    let make = |prune| {
        let mut s = Scene::with_page_grid(360, 180, 1.25).unwrap();
        s.set_collection_pruning(prune);
        s.set_render_timing(true);
        let p = s
            .append(
                s.root(),
                Style {
                    position: Position::Absolute,
                    size: Size {
                        width: length(160.),
                        height: length(60.),
                    },
                    overflow: taffy::Point {
                        x: Overflow::Clip,
                        y: Overflow::Clip,
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        let a = s
            .append(p, Style::default(), Visual::Panel(Ink::Rgb(0xff0000), 0.))
            .unwrap();
        let b = s
            .append(
                p,
                Style {
                    flex_grow: 1.,
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0xff), 0.),
            )
            .unwrap();
        let other = s.append(s.root(), Style::default(), Visual::Empty).unwrap();
        s.render().unwrap();
        (s, p, a, b, other)
    };
    let (mut s, p, a, b, other) = make(true);
    let (mut reference, rp, ra, rb, rother) = make(false);
    for (i, w) in [32., 115., 17., 44., 0., 35., 88., 71., 42., 64., 52.]
        .into_iter()
        .enumerate()
    {
        for (scene, h, o) in [(&mut s, a, other), (&mut reference, ra, rother)] {
            if i == 10 {
                let mut style = scene.layout.style(scene.root).unwrap().clone();
                style.position = Position::Relative;
                style.inset.left = length(10.);
                scene
                    .apply(vec![Change::Layout(scene.root(), Box::new(style))])
                    .unwrap();
                scene.render().unwrap();
            }
            let mut style = Style::default();
            style.size.width = length(w);
            scene
                .apply(vec![Change::Layout(h, Box::new(style))])
                .unwrap();
            if i == 3 {
                scene.append(o, Style::default(), Visual::Empty).unwrap();
            }
            if i == 6 {
                scene.set_visibility(o, Some(false)).unwrap();
            }
            if i == 7 {
                scene
                    .apply(vec![Change::Visual(
                        o,
                        Visual::Panel(Ink::Rgb(0x111111), 0.),
                    )])
                    .unwrap();
            }
            if i == 8 {
                scene.set_visibility(o, None).unwrap();
            }
            if i == 9 {
                scene
                    .set_border_colors(o, Some([Ink::Rgb(0x333333); 4]))
                    .unwrap();
            }
            let stats = scene.render().unwrap();
            if scene.prune_clipped && i >= 4 && i != 10 {
                assert!(stats.collected > 3);
            }
            if scene.prune_clipped && (i == 1 || i == 2) {
                assert_eq!(stats.collected, 3);
            }
        }
        assert_eq!(
            s.scroll_width(p).unwrap(),
            reference.scroll_width(rp).unwrap()
        );
        assert_eq!(
            s.scroll_height(p).unwrap(),
            reference.scroll_height(rp).unwrap()
        );
        assert_eq!(
            s.layout_bounds(a).unwrap(),
            reference.layout_bounds(ra).unwrap()
        );
        assert_eq!(
            s.layout_bounds(b).unwrap(),
            reference.layout_bounds(rb).unwrap()
        );
        if w > 0. {
            assert_eq!(s.layout_bounds(a).unwrap().unwrap()[2], w);
        }
        for x in [2, 33, 77, 150] {
            assert_eq!(
                s.hit_test(x, 12) == Some(a),
                reference.hit_test(x, 12) == Some(ra)
            );
        }
        assert_eq!(
            s.navigation.iter().position(|h| *h == b),
            reference.navigation.iter().position(|h| *h == rb)
        );
        assert!(s.pixels() == reference.pixels());
        assert_eq!(
            s.layout.dirty(s.root).unwrap(),
            i != 3,
            "scope {i} {:?}",
            s.layout.layout(p.1)
        );
    }
}

#[test]
fn clipped_rows_keep_navigation_across_reorder_remove_and_reentry() {
    use taffy::{FlexDirection, Overflow};
    fn run(prune: bool) -> Vec<(Vec<u32>, Vec<usize>, Option<usize>)> {
        let mut s = Scene::with_page_grid(240, 120, 1.25).unwrap();
        s.set_render_timing(true);
        s.set_collection_pruning(prune);
        s.set_scroll_navigation(true);
        let r = s.root();
        s.set_scroll_y(r, true).unwrap();
        let mut col = Style {
            flex_direction: FlexDirection::Column,
            ..Default::default()
        };
        col.overflow.y = Overflow::Hidden;
        s.apply(vec![Change::Layout(r, Box::new(col))]).unwrap();
        let mut rows = vec![];
        let mut labels = vec![];
        for i in 0..100 {
            let mut style = Style {
                flex_shrink: 0.,
                ..Default::default()
            };
            style.size.height = length(24.);
            let h = s.append(r, style, Visual::Empty).unwrap();
            let text = s
                .append(
                    h,
                    Style::default(),
                    Visual::Text(format!("Item {i}"), 14., 400, Ink::Accent),
                )
                .unwrap();
            s.control(text, format!("Item {i}"), Role::Button).unwrap();
            rows.push(h);
            labels.push(text);
        }
        s.render().unwrap();
        let mut frames = vec![];
        for step in 0..9 {
            match step {
                0 | 5 => {
                    rows.reverse();
                    s.reorder_children(r, &rows).unwrap();
                }
                1 => {
                    s.remove(rows.remove(23)).unwrap();
                }
                2 => {
                    s.dispatch(Input::Focus(labels[25]));
                    s.reveal(r, labels[25]).unwrap();
                }
                3 => {
                    s.dispatch(Input::Tab(false));
                }
                6 => {
                    s.scroll_to(r, 96.).unwrap();
                }
                7 => {
                    s.scroll_to(r, 192.).unwrap();
                }
                8 => {
                    s.dispatch(Input::Tab(true));
                }
                _ => {
                    s.scroll_to(r, 0.).unwrap();
                }
            }
            let stats = s.render().unwrap();
            if step == 0 && prune {
                assert!(stats.culled_roots > 80, "{}", stats.collected);
            }
            let index = |h: &Handle| labels.iter().position(|id| id == h);
            let order = s.navigation.iter().filter_map(index).collect::<Vec<_>>();
            assert_eq!(order.len(), rows.len());
            frames.push((
                s.pixels().to_vec(),
                order,
                s.focused().as_ref().and_then(index),
            ));
        }
        frames
    }
    assert!(run(true) == run(false));
}

#[test]
fn wrapped_intrinsic_reuses_only_equal_constraints_and_exact_baselines() {
    let mut s = Scene::with_page_grid(800, 120, 1.25).unwrap();
    let text = |v: &str| Visual::Text(v.into(), 16., 400, Ink::Rgb(0));
    let h = s
        .append(s.root(), viewport(Display::Block), text("Row 00001"))
        .unwrap();
    let style = TextStyle {
        wrap: true,
        ..Default::default()
    };
    s.set_text_style(h, style.clone()).unwrap();
    s.set_paragraph_direction(h, Some(taffy::Direction::Ltr))
        .unwrap();
    s.render().unwrap();
    assert!(s.nodes[&h.1].simple_wrap());
    let mut slot = Intrinsic::Empty;
    let m = paint::LeafMetrics {
        size: taffy::Size {
            width: 79.40625,
            height: 21.,
        },
        first: Some(17.),
        last: Some(17.),
    };
    slot.remember(Some(800.), m);
    assert_eq!(slot.line(Some(800.)).unwrap().size, m.size);
    assert!(slot.line(Some(799.)).is_none());
    assert!(slot.line(None).is_none());
    for first in [17.25, 256.] {
        let mut other = Intrinsic::Empty;
        other.remember(
            Some(800.),
            paint::LeafMetrics {
                first: Some(first),
                last: Some(first),
                ..m
            },
        );
        assert!(other.line(Some(800.)).is_none());
    }
    slot.remember(
        Some(400.),
        paint::LeafMetrics {
            last: Some(35.),
            ..m
        },
    );
    assert!(slot.line(Some(400.)).is_none());
    s.nodes.get_mut(&h.1).unwrap().intrinsic = slot;
    s.apply(vec![Change::Visual(h, text("New 00001"))]).unwrap();
    assert!(s.nodes[&h.1].intrinsic.line(Some(800.)).is_none());
    s.nodes.get_mut(&h.1).unwrap().intrinsic = slot;
    s.set_paragraph_direction(h, Some(taffy::Direction::Rtl))
        .unwrap();
    assert!(s.nodes[&h.1].intrinsic.line(Some(800.)).is_none());
    s.nodes.get_mut(&h.1).unwrap().intrinsic = slot;
    s.set_text_style(h, TextStyle::default()).unwrap();
    assert!(s.nodes[&h.1].intrinsic.line(Some(800.)).is_none());
}
