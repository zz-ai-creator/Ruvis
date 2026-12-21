#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
use std::{cell::Cell, rc::Rc};
fn make(g: VirtualGrid) -> (Scene, Handle, Rc<Cell<usize>>) {
    let mut s = Scene::new(320, 200, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: percent(1.),
                    height: percent(1.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let calls = Rc::new(Cell::new(0));
    let n = calls.clone();
    s.virtual_grid(h, "Test", g, move |[r, c]| {
        let id = n.get() + 1;
        n.set(id);
        format!("{r},{c}/{id}")
    })
    .unwrap();
    s.render().unwrap();
    (s, h, calls)
}
#[test]
fn sparse_prefix() {
    let mut a = GridAxis::new(1000, 32.).unwrap();
    let mut reference = vec![32.; 1000];
    for i in 0..300 {
        let k = i * 79 % 1000;
        reference[k] = (i % 90 + 1) as f64 * 1.25;
        a.resize(k, reference[k]).unwrap();
    }
    let mut x = 0.;
    for (i, size) in reference.into_iter().enumerate() {
        assert_eq!(a.offset(i), x);
        assert_eq!(a.index(x), Some(i));
        x += size;
        assert_eq!(a.index(x - 0.01), Some(i));
    }
    assert_eq!(a.index(x), None);
    assert!(a.resize(0, f64::NAN).is_err());
    assert!(a.resize(1000, 1.).is_err());
}
#[test]
fn million_rows() {
    let mut g = VirtualGrid::new(1_000_000, 100, 20., 80.).unwrap();
    g.frozen = [1, 1];
    g.headers = [1, 1];
    let (mut s, h, n) = make(g);
    assert_eq!(s.grid_cells(h).unwrap().count(), 40);
    assert_eq!(n.get(), 40);
    assert_eq!(s.grid_hit(h, 100, 35), Some([1, 1]));
    let handle = s.grid_cell(h, [2, 2]).unwrap();
    assert!(s.wheel_xy(120, 80, 80., 20.));
    s.render().unwrap();
    assert_eq!(s.grid_cell(h, [2, 2]), Some(handle));
    assert_eq!(
        s.bounds(handle).unwrap().unwrap().edges(),
        [80, 20, 159, 39]
    );
    assert_eq!(n.get(), 53);
    assert!(s.scroll_xy(h, 1e10, 1e10).unwrap());
    s.render().unwrap();
    assert_eq!(s.grid_hit(h, 318, 198), Some([999999, 99]));
    assert_eq!(s.grid_hit(h, 20, 198), Some([999999, 0]));
    assert_eq!(s.grid_hit(h, 318, 9), Some([0, 99]));
    assert_eq!(s.grid_cells(h).unwrap().count(), 40);
    assert_eq!(
        s.semantics(s.grid_cell(h, [999999, 99]).unwrap())
            .unwrap()
            .0
            .split('/')
            .next(),
        Some("999999,99")
    );
    assert!(s.grid_cell(h, [2, 2]).is_none());
    assert!(s.append(h, Style::default(), Visual::Empty).is_err());
    let r = GridRange {
        start: [999999, 99],
        end: [1000000, 100],
    };
    let before = n.get();
    assert_eq!(s.update_grid(h, &[r, r]).unwrap(), 1);
    assert_eq!(n.get(), before + 1);
    let frame = s.render().unwrap();
    assert_eq!(frame.layout_passes, 0);
    assert!(frame.damage.unwrap().edges()[0] >= 240);
    assert!(s.render().unwrap().damage.is_none());
    s.resize(240, 100, 1.).unwrap();
    s.render().unwrap();
    assert_eq!(s.grid_cells(h).unwrap().count(), 15);
    s.remove(h).unwrap();
    s.render().unwrap();
    assert!(s.grid(h).is_none());
}
#[test]
fn merged_and_selected() {
    let mut g = VirtualGrid::new(100, 100, 20., 80.).unwrap();
    g.merges.push(GridRange {
        start: [1, 1],
        end: [4, 4],
    });
    let (mut s, h, _) = make(g);
    let cell = s.grid_cell(h, [1, 1]).unwrap();
    assert_eq!(s.grid_cell(h, [3, 3]), Some(cell));
    s.scroll_xy(h, 160., 40.).unwrap();
    s.render().unwrap();
    assert_eq!(s.grid_hit(h, 10, 8), Some([1, 1]));
    assert_eq!(s.bounds(cell).unwrap().unwrap().edges(), [0, 0, 159, 39]);
    s.dispatch(Input::Down(220, 68));
    s.pointer_move(8, 8);
    s.dispatch(Input::Up(8, 8));
    let range = GridRange {
        start: [1, 1],
        end: [6, 5],
    };
    assert_eq!(s.grid_selection(h), Some(range));
    s.render().unwrap();
    assert!(matches!(
        s.semantics(cell),
        Some((_, Role::Cell(GridCell { selected: true, .. })))
    ));
    s.dispatch(Input::Down(239, 70));
    s.pointer_move(259, 70);
    s.dispatch(Input::Up(259, 70));
    assert_eq!(s.grid(h).unwrap().axes[1].size(4), Some(100.));
    s.render().unwrap();
    s.dispatch(Input::Down(190, 79));
    s.pointer_move(190, 99);
    assert_eq!(s.grid(h).unwrap().axes[0].size(5), Some(40.));
    s.dispatch(Input::Cancel);
    assert_eq!(s.grid(h).unwrap().axes[0].size(5), Some(20.));
    s.freeze_grid(h, [2, 2]).unwrap();
    s.render().unwrap();
    assert_eq!(s.grid_hit(h, 90, 26), Some([1, 1]));
    assert_eq!(s.grid_selection(h), Some(range));
}

#[test]
fn partial_tracks_and_key_navigation() {
    let mut g = VirtualGrid::new(100, 100, 20., 80.).unwrap();
    g.frozen = [1, 1];
    let (mut s, h, _) = make(g);
    s.resize(400, 250, 1.25).unwrap();
    s.scroll_xy(h, 10., 6.).unwrap();
    s.render().unwrap();
    let cell = s.grid_cell(h, [1, 1]).unwrap();
    assert_eq!(s.bounds(cell).unwrap().unwrap().edges(), [100, 25, 186, 41]);
    assert!(s.remove(cell).is_err());
    s.dispatch(Input::Focus(h));
    let key = |s: &mut Scene, key: &str, shift| {
        assert!(s.route_key(&KeyInput {
            key: key.into(),
            pressed: true,
            shift,
            ..Default::default()
        }))
    };
    key(&mut s, "ArrowRight", false);
    key(&mut s, "ArrowRight", true);
    key(&mut s, "ArrowRight", true);
    key(&mut s, "ArrowLeft", true);
    assert_eq!(
        s.grid_selection(h),
        Some(GridRange {
            start: [0, 0],
            end: [1, 2]
        })
    );
    s.reveal_grid_cell(h, [99, 99]).unwrap();
    s.render().unwrap();
    assert!(s.grid_cell(h, [99, 99]).is_some());
    assert_eq!(s.grid_hit(h, 395, 245), Some([99, 99]));
}
#[test]
fn invalid_regions_and_viewport_limits() {
    let mut s = Scene::new(200, 200, 1.).unwrap();
    let root = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(200.),
                    height: length(200.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let mut g = VirtualGrid::new(1000, 1000, 1., 1.).unwrap();
    g.merges = vec![
        GridRange {
            start: [1, 2],
            end: [3, 8],
        },
        GridRange {
            start: [2, 4],
            end: [7, 12],
        },
    ];
    assert_eq!(
        s.virtual_grid(root, "Grid", g.clone(), |_| String::new()),
        Err(Error::Invalid)
    );
    g.merges.clear();
    s.virtual_grid(root, "Grid", g, |_| String::new()).unwrap();
    assert!(matches!(s.render(), Err(Error::Surface)));
    assert_eq!(s.grid_cells(root).unwrap().count(), 0);
}

#[test]
fn sparse_fractional_boundaries() {
    let mut a = GridAxis::new(1_000_000, 12.7).unwrap();
    for i in 0..150 {
        let k = i * 6017;
        assert_eq!(a.index(a.offset(k)), Some(k));
    }
    for i in 0..150 {
        a.resize(i * 6017, 21.3).unwrap();
    }
    for i in 0..150 {
        let k = i * 6017;
        assert_eq!(a.index(a.offset(k)), Some(k));
    }
}
#[test]
fn offscreen_merge_anchor_and_batch_validation() {
    let mut g = VirtualGrid::new(1_000_000, 100, 20., 80.).unwrap();
    let span = GridRange {
        start: [2, 3],
        end: [1_000_000, 99],
    };
    g.merges.push(span);
    let (mut s, h, n) = make(g);
    s.reveal_grid_cell(h, [999999, 99]).unwrap();
    s.render().unwrap();
    let cell = s.grid_cell(h, [999999, 98]).unwrap();
    assert_eq!(s.grid_hit(h, 12, 20), Some([2, 3]));
    assert_eq!(s.grid_cells(h).unwrap().count(), 11);
    assert!(s.apply(vec![Change::Visual(cell, Visual::Empty)]).is_err());
    let before = n.get();
    let invalid = GridRange {
        start: [4, 4],
        end: [3, 5],
    };
    assert_eq!(s.update_grid(h, &[span, invalid]), Err(Error::Invalid));
    assert_eq!(n.get(), before);
    assert_eq!(
        s.update_grid(
            h,
            &[GridRange {
                start: [4, 7],
                end: [5, 8]
            }]
        )
        .unwrap(),
        1
    );
    assert_eq!(
        s.update_grid(
            h,
            &[GridRange {
                start: [0, 0],
                end: [1, 1]
            }]
        )
        .unwrap(),
        0
    );
    s.freeze_grid(h, [20, 6]).unwrap();
    s.render().unwrap();
    assert_eq!(s.horizontal_range(h), Some((0., 0.)));
    assert_eq!(s.scroll_range(h), Some((0., 0.)));
}

#[test]
fn unchanged_tracks_are_idle_and_changed_tracks_resync() {
    let (mut s, h, calls) = make(VirtualGrid::new(1000000, 1000, 20., 80.).unwrap());
    let n = calls.get();
    let key = s.grid_cell(h, [0, 0]).unwrap();
    s.freeze_grid(h, [0, 0]).unwrap();
    s.resize_grid_track(h, 1, 0, 80.).unwrap();
    assert_eq!(s.render().unwrap().layout_passes, 0);
    assert_eq!(calls.get(), n);
    s.resize_grid_track(h, 1, 0, 160.).unwrap();
    s.render().unwrap();
    assert_eq!(s.grid_hit(h, 120, 10), Some([0, 0]));
    assert_eq!(s.grid_cell(h, [0, 0]), Some(key));
    s.freeze_grid(h, [1, 1]).unwrap();
    s.reveal_grid_cell(h, [999999, 999]).unwrap();
    s.render().unwrap();
    assert_eq!(s.grid_hit(h, 10, 10), Some([0, 0]));
    assert!(s.grid_cell(h, [999999, 999]).is_some());
}

#[test]
fn memory_pressure_does_not_remount_grid_or_change_pixels() {
    let (mut s, h, calls) = make(VirtualGrid::new(1000000, 1000, 20., 80.).unwrap());
    let pixels = s.pixels().to_vec();
    let n = calls.get();
    let counts = s.lifecycle_counts();
    for _ in 0..8 {
        s.trim_window_caches();
        assert_eq!(s.text_cache_entries(), (0, 0));
        assert_eq!(s.render_cache_bytes(), 0);
        s.select_grid(
            h,
            Some(GridRange {
                start: [0, 0],
                end: [1, 1],
            }),
        )
        .unwrap();
        s.render().unwrap();
        s.select_grid(h, None).unwrap();
        s.render().unwrap();
        assert!(s.pixels() == pixels);
        assert_eq!(calls.get(), n);
        assert_eq!(counts, s.lifecycle_counts());
    }
}

#[test]
fn indexed_batch_merges_overlapping_updates() {
    let mut g = VirtualGrid::new(100000, 10000, 20., 40.).unwrap();
    g.merges.push(GridRange {
        start: [0, 0],
        end: [2, 2],
    });
    let (mut scene, h, calls) = make(g);
    let n = calls.get();
    let mut ranges = vec![
        GridRange {
            start: [1, 1],
            end: [2, 3]
        };
        100
    ];
    ranges.push(GridRange {
        start: [1, 2],
        end: [2, 4],
    });
    ranges.push(GridRange {
        start: [200, 2],
        end: [300, 30],
    });
    assert_eq!(scene.update_grid(h, &ranges), Ok(3));
    assert_eq!(calls.get(), n + 3);
    ranges.push(GridRange {
        start: [0, 0],
        end: [1, 10001],
    });
    assert_eq!(scene.update_grid(h, &ranges), Err(Error::Invalid));
    assert_eq!(calls.get(), n + 3);
}
