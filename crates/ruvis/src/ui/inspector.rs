use super::*;
use serde_json::{Value, json};
use std::format;
use taffy::TraversePartialTree;

pub(super) fn id(h: Handle) -> String {
    format!("{}:{}", h.0, u64::from(h.1))
}

pub(super) fn record(r: &Record) -> Value {
    use Event::*;
    let (kind, node, detail) = match r.event {
        Mount(h) => ("mount", Some(h), Value::Null),
        Dispose(h) => ("dispose", Some(h), Value::Null),
        Layout(h) => ("layout", Some(h), Value::Null),
        Visual(h) => ("visual", Some(h), Value::Null),
        Accent(_) => ("accent", None, Value::Null),
        Semantics(h) => ("semantics", Some(h), Value::Null),
        SetText(h) => ("setText", Some(h), Value::Null),
        Edited(h) => ("edited", Some(h), Value::Null),
        Scroll(h, y) => ("scroll", Some(h), json!(y)),
        Focus(h) => ("focus", h, Value::Null),
        Activate(h) => ("activate", Some(h), Value::Null),
        Frame(rect) => ("frame", None, json!(rect.edges())),
        Input(input) => match input {
            super::Input::Down(x, y) => ("down", None, json!([x, y])),
            super::Input::Up(x, y) => ("up", None, json!([x, y])),
            super::Input::Tab(back) => ("tab", None, json!(back)),
            super::Input::Activate => ("invoke", None, Value::Null),
            super::Input::Focus(h) => ("focusRequest", Some(h), Value::Null),
            super::Input::Click(h) => ("click", Some(h), Value::Null),
            super::Input::Cancel => ("cancel", None, Value::Null),
            super::Input::Blur => ("blur", None, Value::Null),
        },
    };
    json!({"seq":r.sequence,"kind":kind,"node":node.map(id),"detail":detail})
}

impl Scene {
    /// Pick the frontmost raw pointer target in physical client pixels, including
    /// non-controls. Returns None for pending frames or a miss. Never dispatches.
    pub fn inspect_pick(&self, x: i32, y: i32) -> Option<Handle> {
        if self.dirty || self.damage.pending().is_some() {
            return None;
        }
        self.raw_hit([x.into(), y.into()])
    }

    /// Stable string identity for matching a live handle to an inspector report.
    pub fn inspect_id(&self, h: Handle) -> Result<String, Error> {
        self.check(h)?;
        Ok(id(h))
    }

    /// Capture version 1 diagnostics without labels, text values or pixel data.
    /// Supply the matching frame and optional application image cache. A pending
    /// layout or paint returns None. Events require [Scene::trace] beforehand.
    /// Timing requires [Scene::set_render_timing]. No rendering is initiated.
    pub fn inspect(&self, frame: &Stats, images: Option<&ImageCache>) -> Option<Value> {
        if self.dirty || self.damage.pending().is_some() {
            return None;
        }
        let mut queue = std::collections::VecDeque::from([(self.root(), None::<Handle>, 0usize)]);
        let mut nodes = Vec::new();
        while let Some((h, parent, depth)) = queue.pop_front() {
            queue.extend(
                self.layout
                    .child_ids(h.1)
                    .map(|key| (Handle(self.id, key), Some(h), depth + 1)),
            );
            let n = &self.nodes[&h.1];
            let kind = match &n.visual {
                Visual::Empty => "empty",
                Visual::Text(..) => "text",
                Visual::Panel(..) => "panel",
                Visual::Picture(_) => "image",
                Visual::Vector(_) => "vector",
            };
            let layout = self.layout_boxes(h).ok()?.map(|b| {
                let l = self.layout.layout(h.1).unwrap();
                let sides = |s: taffy::Rect<f32>| [s.left, s.top, s.right, s.bottom];
                json!({"size":b.border_size,"content":b.content_rect,"deviceContent":b.device_content_size,
                    "padding":sides(l.padding),"border":sides(l.border),"margin":sides(l.margin)})
            });
            nodes.push(json!({"id":id(h),"parent":parent.map(id),"depth":depth,"kind":kind,
                "role":self.semantics(h).map(|(_,role)|format!("{role:?}")),
                "box":layout,"scrollX":self.horizontal_range(h),"scrollY":self.scroll_range(h),"visible":!self.hidden(h),"disabled":n.disabled,
                "pointer":!n.pointer_excluded,"z":n.z_index,"opacity":n.opacity,
                "transformed":n.transformed,"effect":self.effects.contains_key(&h),
                "clipChildren":n.clip_children,"rasterBytes":n.layer_bytes(),"measurements":n.measures}));
        }
        let usage = self.resource_usage(images.unwrap_or(&ImageCache::new(0)), frame);
        let draw: Vec<_> = self
            .list
            .iter()
            .map(|d| json!({"id":id(d.node),"bounds":d.bounds.edges(),"clip":d.clip.edges()}))
            .collect();
        let events: Vec<_> = self.records().map(record).collect();
        let times=self.render_timing.then(||json!({"layout":frame.layout_time.as_nanos(),
            "collect":frame.collect_time.as_nanos(),"paint":frame.paint_time.as_nanos(),
            "textLayout":frame.text_layout_time.as_nanos(),"textPaint":frame.text_paint_time.as_nanos()}));
        #[cfg(feature = "window")]
        let present = frame.present_time.map(|d| d.as_nanos());
        #[cfg(not(feature = "window"))]
        let present = Value::Null;
        #[cfg(any(feature = "gles", feature = "webgl2"))]
        let gpu = json!({"renderer":frame.gpu_renderer,"fallback":frame.gpu_fallback.is_some(),
            "residentBytes":usage.gpu,"atlasBytes":frame.gpu_atlas_bytes,"uploads":frame.gpu_upload_bytes,
            "readback":frame.gpu_readback_bytes,"batches":frame.gpu_batches,
            "fallbackPixels":frame.gpu_effect_fallback_pixels,"effects":frame.gpu_effect_passes});
        #[cfg(not(any(feature = "gles", feature = "webgl2")))]
        let gpu = Value::Null;
        let mut notices = Vec::new();
        if self.records().next().is_some_and(|r| r.sequence > 1) {
            notices.push("trace.prefixMissing");
        }
        if frame.provisional {
            notices.push("presentation.provisional");
        }
        #[cfg(any(feature = "gles", feature = "webgl2"))]
        {
            if frame.gpu_fallback.is_some() {
                notices.push("gpu.fallback");
            }
            if frame.gpu_effect_fallback_pixels > 0 {
                notices.push("gpu.effectFallback");
            }
            if frame.gpu_readback_bytes > 0 {
                notices.push("gpu.readback");
            }
        }
        let captures: Vec<_> = self
            .inspect_captures()
            .into_iter()
            .map(|(pointer, h)| (pointer.to_string(), id(h)))
            .collect();
        Some(
            json!({"version":1,"size":[self.width,self.height],"scale":self.scale,
                "notices":notices,"pointerCaptures":captures,"nodes":nodes,"draw":draw,"events":events,"focus":self.focused().map(id),
                "hover":self.hovered_node().map(id),"capture":self.captured().map(id),
                "popup":self.active_popup().map(id),"top":self.top_layers().iter().copied().map(id).collect::<Vec<_>>(),
                "damage":frame.damage.map(|d|d.edges()),"regions":frame.regions.iter().map(|d|d.edges()).collect::<Vec<_>>(),
                "resources":{"imageBytes":images.map(|_| usage.images),"pixelBytes":usage.pixels,
                    "scratchBytes":usage.software,"textEntries":usage.text_entries,"indexBytes":usage.indices,
                    "parkedBytes":usage.parked,"lifecycle":usage.lifecycle},
                "frame":{"timingNs":times,"presentNs":present,"gpu":gpu,"provisional":frame.provisional,
                    "painted":frame.painted,"rasterized":frame.rasterized,"collected":self.render_timing.then_some(frame.collected)}
            }),
        )
    }
}
