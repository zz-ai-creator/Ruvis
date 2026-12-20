#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
fn add(s: &mut Scene, h: Handle, [x, y, w, b]: [f32; 4]) -> Handle {
    s.append(
        h,
        Style {
            position: Position::Absolute,
            inset: Rect {
                left: length(x),
                top: length(y),
                right: auto(),
                bottom: auto(),
            },
            size: Size {
                width: length(w),
                height: length(b),
            },
            ..Default::default()
        },
        Visual::Empty,
    )
    .unwrap()
}
#[test]
fn nested_scroll_excludes_only_root() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new((200. * scale) as u32, (160. * scale) as u32, scale).unwrap();
        let r = s.root();
        let outer = add(&mut s, r, [10., 20., 100., 80.]);
        s.scroll_area(outer, 500.).unwrap();
        let inner = add(&mut s, outer, [0., 70., 80., 40.]);
        let h = add(&mut s, inner, [5., 5., 90., 50.]);
        let read = |s: &Scene| {
            s.intersection_geometry(h, Some(outer), [0., 0., 30., 0.])
                .unwrap()
                .unwrap()
        };
        s.render().unwrap();
        let a = read(&s);
        assert_eq!(a.root_rect, [10., 20., 100., 80.]);
        assert_eq!(a.root_bounds, [10., 20., 100., 110.]);
        assert_eq!(a.target_rect, [15., 95., 90., 50.]);
        assert_eq!(a.clipped_rect, Some([15., 95., 75., 35.]));
        assert_eq!(a.intersection_rect, a.clipped_rect);
        let v = s.intersection_geometry(h, None, [0.; 4]).unwrap().unwrap();
        assert_eq!(v.root_rect, [0., 0., 200., 160.]);
        assert_eq!(v.intersection_rect, Some([15., 95., 75., 5.]));
        for y in [200., 250., 300., 40.] {
            s.scroll_to(outer, y).unwrap();
            s.render().unwrap();
            let a = read(&s);
            assert_eq!(a.target_rect[1], 95. - y as f32);
            assert_eq!(a.intersection_rect.is_some(), y == 40.);
        }
        s.set_matrix(inner, Matrix::from_row(2., 0., 0., 1., 0.25, 0.5))
            .unwrap();
        s.render().unwrap();
        assert_eq!(read(&s).target_rect, [20.25, 55.5, 180., 50.]);
        assert_eq!(read(&s).intersection_rect, Some([20.25, 55.5, 89.75, 35.]));
    }
}
#[test]
fn contact_separation_and_unavailable_are_distinct() {
    let mut s = Scene::new(100, 100, 1.).unwrap();
    let r = s.root();
    let point = add(&mut s, r, [100., 100., 0., 0.]);
    let far = add(&mut s, r, [101., 100., 1., 1.]);
    let query = |s: &Scene, h| s.intersection_geometry(h, None, [0.; 4]).unwrap();
    assert!(query(&s, point).is_none());
    s.render().unwrap();
    assert_eq!(
        query(&s, point).unwrap().intersection_rect,
        Some([100., 100., 0., 0.])
    );
    assert_eq!(query(&s, far).unwrap().intersection_rect, None);
    assert!(
        s.intersection_geometry(point, Some(far), [0.; 4])
            .unwrap()
            .is_none()
    );
    assert!(s.intersection_geometry(point, None, [f32::NAN; 4]).is_err());
    assert_eq!(
        s.intersection_geometry(point, None, [-60.; 4])
            .unwrap()
            .unwrap()
            .intersection_rect,
        None
    );
    s.apply(vec![Change::Layout(
        point,
        Box::new(Style {
            display: Display::None,
            ..Default::default()
        }),
    )])
    .unwrap();
    s.render().unwrap();
    assert!(query(&s, point).is_none());
    s.remove(point).unwrap();
    assert!(s.intersection_geometry(point, None, [0.; 4]).is_err());
}
