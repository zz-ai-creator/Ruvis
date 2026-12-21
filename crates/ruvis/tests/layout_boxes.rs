#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};

#[test]
fn layout_boxes_follow_completed_layout_without_draw_records() {
    let mut s = Scene::new(500, 250, 1.25).unwrap();
    let parent = Style {
        size: Size {
            width: length(360.),
            height: length(80.),
        },
        ..Default::default()
    };
    let area = s.append(s.root(), parent.clone(), Visual::Empty).unwrap();
    s.scroll_area(area, 600.).unwrap();
    let style = Style {
        position: Position::Absolute,
        inset: Rect {
            left: length(0.),
            top: length(0.),
            right: auto(),
            bottom: auto(),
        },
        size: Size {
            width: length(320.),
            height: length(41.),
        },
        padding: Rect {
            left: length(8.),
            right: length(8.),
            top: length(2.),
            bottom: length(1.),
        },
        border: Rect {
            left: length(2.),
            right: length(2.),
            top: length(1.),
            bottom: length(1.),
        },
        ..Default::default()
    };
    let h = s.append(area, style.clone(), Visual::Empty).unwrap();
    assert_eq!(s.layout_boxes(h).unwrap(), None);
    s.render().unwrap();
    let expected = LayoutBoxes {
        border_size: [320., 41.],
        content_rect: [8., 2., 300., 36.],
        device_content_size: [375, 45],
    };
    assert_eq!(s.layout_boxes(h).unwrap(), Some(expected));
    s.scroll_to(area, 300.).unwrap();
    s.render().unwrap();
    assert!(s.layout_bounds(h).unwrap().is_none());
    assert_eq!(s.layout_boxes(h).unwrap(), Some(expected));
    s.apply(vec![Change::Layout(
        area,
        Box::new(Style {
            display: Display::None,
            ..parent.clone()
        }),
    )])
    .unwrap();
    assert_eq!(s.layout_boxes(h).unwrap(), Some(expected));
    s.render().unwrap();
    assert_eq!(s.layout_boxes(h).unwrap(), None);
    s.apply(vec![Change::Layout(area, Box::new(parent))])
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_boxes(h).unwrap(), Some(expected));
    s.remove(h).unwrap();
    assert!(s.layout_boxes(h).is_err());
}

#[test]
fn content_edges_snap_separately_and_ignore_transforms() {
    let mut s = Scene::new(500, 250, 1.25).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                position: Position::Absolute,
                inset: Rect {
                    left: length(1.),
                    top: length(0.),
                    right: auto(),
                    bottom: auto(),
                },
                size: Size {
                    width: length(1.),
                    height: length(0.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    s.set_matrix(h, Matrix::from_scale(3., 3.)).unwrap();
    s.render().unwrap();
    let snapshot = s.layout_boxes(h).unwrap().unwrap();
    assert_eq!(snapshot.device_content_size, [2, 0]);
    s.resize(500, 250, 1.).unwrap();
    assert_eq!(s.layout_boxes(h).unwrap(), Some(snapshot));
    s.render().unwrap();
    assert_eq!(
        s.layout_boxes(h).unwrap().unwrap().device_content_size,
        [1, 0]
    );
}
