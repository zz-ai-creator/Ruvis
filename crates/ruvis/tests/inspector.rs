#![cfg(feature = "inspector")]
use ruvis::ui::{
    CAPABILITIES, Error, ImageCache, Ink, Input, Role, Scene, Stats, Visual, taffy::prelude::*,
};
use serde_json::json;

fn style() -> Style {
    Style {
        size: Size {
            width: length(40.),
            height: length(20.),
        },
        ..Default::default()
    }
}
#[test]
fn committed_geometry_and_pick_are_observations() {
    assert!(CAPABILITIES.contains(&("inspector", 1)));
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(200, 100, scale).unwrap();
        let root = s.root();
        let a = s
            .append(root, style(), Visual::Panel(Ink::Accent, 0.))
            .unwrap();
        let child = s.append(a, style(), Visual::Empty).unwrap();
        assert!(s.inspect(&Stats::default(), None).is_none());
        let f = s.render().unwrap();
        let pixels = s.pixels().to_vec();
        let data = s.inspect(&f, None).unwrap();
        let w = (40. * scale) as i32;
        assert_eq!(s.inspect_pick(w - 1, 1), Some(child));
        assert_ne!(s.inspect_pick(w, 1), Some(child));
        assert_eq!(data["nodes"][2]["parent"], s.inspect_id(a).unwrap());
        assert_eq!(data["nodes"][2]["box"]["size"], json!([40., 20.]));
        assert_eq!(data["draw"][2]["clip"], json!([0, 0, w, w / 2]));
        assert_eq!(data["resources"]["pixelBytes"], s.pixel_bytes());
        assert!(data["resources"]["imageBytes"].is_null());
        assert!(data["frame"]["timingNs"].is_null());
        assert_eq!(pixels, s.pixels());
        assert!(s.render().unwrap().damage.is_none());
        s.set_pointer_events(child, false).unwrap();
        s.render().unwrap();
        assert_eq!(s.inspect_pick(1, 1), Some(a));
        s.set_visibility(a, Some(false)).unwrap();
        assert!(s.inspect(&f, None).is_none());
        let f = s.render().unwrap();
        let d = s.inspect(&f, None).unwrap();
        assert_eq!(d["nodes"].as_array().unwrap().len(), 3);
        assert!(
            !d["draw"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["id"] == s.inspect_id(a).unwrap())
        );
        let old = s.inspect_id(child).unwrap();
        s.remove(child).unwrap();
        assert_eq!(s.inspect_id(child), Err(Error::Stale));
        let new = s.append(a, style(), Visual::Empty).unwrap();
        assert_ne!(old, s.inspect_id(new).unwrap());
    }
}

#[test]
fn bounded_trace_does_not_consume_or_disclose_content() {
    let mut s = Scene::new(180, 80, 1.).unwrap();
    s.set_render_timing(true);
    let a = s
        .append(
            s.root(),
            style(),
            Visual::Text("SECRET text".into(), 12., 400, Ink::Accent),
        )
        .unwrap();
    s.control(a, "SECRET label", Role::Button).unwrap();
    s.render().unwrap();
    s.trace(4);
    s.dispatch(Input::Down(2, 2));
    let f = s.render().unwrap();
    let d = s.inspect(&f, Some(&ImageCache::new(100))).unwrap();
    assert_eq!(d["capture"], s.inspect_id(a).unwrap());
    assert_eq!(d["focus"], d["capture"]);
    assert_eq!(d["resources"]["imageBytes"], 0);
    assert_eq!(
        d["frame"]["timingNs"]["layout"],
        f.layout_time.as_nanos() as u64
    );
    s.dispatch(Input::Up(2, 2));
    let f = s.render().unwrap();
    let d = s.inspect(&f, None).unwrap();
    assert!(d["capture"].is_null());
    let events = d["events"].as_array().unwrap();
    assert_eq!(events.len(), 4);
    assert!(events.iter().any(|e| e["kind"] == "activate"));
    assert_eq!(s.records().count(), 4);
    assert!(!d.to_string().contains("SECRET"));
    assert_eq!(
        d["regions"],
        json!(f.regions.iter().map(|r| r.edges()).collect::<Vec<_>>())
    );
}

#[cfg(any(feature = "gles", feature = "webgl2"))]
#[test]
fn backend_notices_do_not_export_free_form_errors() {
    let mut s = Scene::new(32, 32, 1.).unwrap();
    let mut f = s.render().unwrap();
    f.gpu_fallback = Some("SECRET path".into());
    f.gpu_effect_fallback_pixels = 42;
    f.gpu_readback_bytes = 16;
    let data = s.inspect(&f, None).unwrap();
    assert_eq!(
        data["notices"],
        json!(["gpu.fallback", "gpu.effectFallback", "gpu.readback"])
    );
    assert!(!data.to_string().contains("SECRET"));
}
