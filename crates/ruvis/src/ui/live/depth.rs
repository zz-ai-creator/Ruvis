//! Session-local deltas and explicitly authorized frame capture.
use super::*;

#[derive(Default)]
pub(in crate::ui) struct Depth {
    layers: Vec<Value>,
    sources: HashMap<Handle, Value>,
    pub(super) revision: u64,
    work: HashMap<Handle, [usize; 2]>,
    truncated: bool,
    pub(super) last_event: u64,
    allowed: bool,
    pub(super) pending: Option<Option<Handle>>,
    pub(super) image: Option<ImageReply>,
}

impl Depth {
    pub(super) fn disconnect(&mut self) {
        self.pending = None;
        self.image = None;
        self.layers.clear();
        self.work.clear();
        self.truncated = false;
    }
    #[cfg(feature = "gles")]
    pub(in crate::ui) fn isolation(&mut self, h: Handle, kind: &str, area: Rect) {
        if self.layers.len() < 128 {
            self.layers
                .push(json!({"node":id(h),"kind":kind,"rect":area.edges()}));
        } else {
            self.truncated = true;
        }
    }
    pub(in crate::ui) fn work(&mut self, h: Handle, measures: usize, upload: usize) {
        if self.work.len() >= 128 && !self.work.contains_key(&h) {
            self.truncated = true;
            return;
        }
        let entry = self.work.entry(h).or_default();
        entry[0] += measures;
        entry[1] += upload;
    }
}

/// One baseline per authenticated connection. All comparisons run off the UI thread.
#[derive(Default)]
pub(super) struct Baseline {
    rev: u64,
    tables: [HashMap<String, Value>; 2],
    order: [Vec<String>; 2],
}
impl Baseline {
    pub(super) fn diff(&mut self, mut data: Value, since: Option<u64>) -> Value {
        let reset = self.rev == 0 || since != Some(self.rev);
        self.rev += 1;
        let mut patch = json!({"revision":self.rev,"reset":reset});
        for (i, key) in ["nodes", "draw"].iter().copied().enumerate() {
            let mut old = std::mem::take(&mut self.tables[i]);
            let mut order = Vec::new();
            let mut put = Vec::new();
            let rows = data.as_object_mut().unwrap().remove(key).unwrap();
            for row in rows.as_array().unwrap() {
                let k = row["id"].as_str().unwrap();
                order.push(k.to_owned());
                if reset || old.remove(k).as_ref() != Some(row) {
                    put.push(row);
                }
                self.tables[i].insert(k.to_owned(), row.clone());
            }
            let mut change = json!({"put":put,"remove":if reset{Vec::new()}else{old.into_keys().collect::<Vec<_>>()}});
            if reset || self.order[i] != order {
                change["order"] = json!(order);
                self.order[i] = order;
            }
            patch[key] = change;
        }
        patch["state"] = data;
        patch
    }
}

pub(super) struct ImageReply {
    meta: Value,
    pixels: Vec<u32>,
}
impl ImageReply {
    pub(super) fn encode(mut self) -> Value {
        const HEX: &[u8] = b"0123456789abcdef";
        let mut rgb = String::with_capacity(self.pixels.len() * 6);
        for pixel in self.pixels {
            for shift in [20, 16, 12, 8, 4, 0] {
                rgb.push(HEX[((pixel >> shift) & 15) as usize] as char);
            }
        }
        self.meta["rgb"] = Value::String(rgb);
        self.meta
    }
}

impl Scene {
    /// Associate a mounted node with an application-defined logical source identifier,
    /// component and one-based line/column. Use None to remove. Never supply secrets.
    pub fn set_inspector_source(
        &mut self,
        h: Handle,
        source: Option<(&str, &str, u32, u32)>,
    ) -> Result<(), Error> {
        self.check(h)?;
        let l = self.live.as_mut().ok_or(Error::Invalid)?;
        if let Some((file, component, line, column)) = source {
            if file.is_empty()
                || file.len() > 256
                || component.len() > 128
                || line == 0
                || column == 0
                || file.split('/').any(|part| matches!(part, "" | "." | ".."))
                || file.contains([':', char::from(92)])
                || file.chars().chain(component.chars()).any(char::is_control)
            {
                return Err(Error::Invalid);
            }
            l.depth.sources.insert(
                h,
                json!({"file":file,"component":component,"line":line,"column":column}),
            );
        } else {
            l.depth.sources.remove(&h);
        }
        l.depth.revision += 1;
        Ok(())
    }
    pub(in crate::ui) fn inspect_forget(&mut self, h: Handle) {
        if let Some(l) = self.live.as_mut() {
            l.depth.sources.remove(&h);
            l.providers.forget(h);
            l.patch.forget(h);
            if l.selected == Some(h) {
                l.selected = None;
            }
        }
    }
    pub(super) fn inspect_locate(&self, req: &Value) -> Value {
        let mut ids: Vec<_> = self
            .live
            .as_ref()
            .unwrap()
            .depth
            .sources
            .iter()
            .filter(|(_, s)| {
                ["file", "line", "column", "component"]
                    .iter()
                    .all(|&k| req.get(k).is_none_or(|v| v == &s[k]))
            })
            .map(|(&h, _)| id(h))
            .collect();
        ids.sort();
        json!(ids)
    }
    pub(super) fn inspect_enrich(&self, data: &mut Value) {
        let l = self.live.as_ref().unwrap();
        let sources: HashMap<_, _> = l.depth.sources.iter().map(|(&h, s)| (id(h), s)).collect();
        for n in data["nodes"].as_array_mut().unwrap() {
            if let Some(s) = sources.get(n["id"].as_str().unwrap()) {
                n["source"] = (*s).clone();
            }
        }
        let mut covers = VecDeque::new();
        let flags = data["diagnostics"].as_array_mut().unwrap();
        for d in self.list.iter().rev() {
            let h = d.node;
            let n = &self.nodes[&h.1];
            let Some(area) = d.clip.intersection(d.bounds) else {
                continue;
            };
            if self.semantics(h).is_some_and(|(_, r)| r.interactive()) {
                if n.opacity == 0. {
                    flags.push(json!({"node":id(h),"code":"transparentControl"}));
                }
                if let Some((other, _)) =
                    covers.iter().find(|(candidate, rect): &&(Handle, Rect)| {
                        rect.intersection(area) == Some(area)
                            && self.node_parent(h) == self.node_parent(*candidate)
                    })
                {
                    flags.push(json!({"node":id(h),"code":"coveredCandidate","by":id(*other),"rect":area.edges()}));
                }
            }
            if n.opacity == 1.
                && !n.transformed
                && matches!(n.visual, Visual::Panel(Ink::Rgb(_), 0.))
            {
                if covers.len() == 64 {
                    covers.pop_front();
                }
                covers.push_back((h, area));
            }
        }
    }

    /// Permit diagnostic pixel export for the current listener. Off by default.
    /// Revoking drops outstanding requests and stored pixels immediately.
    pub fn set_inspector_capture(&mut self, allow: bool) -> Result<(), Error> {
        let l = self.live.as_mut().ok_or(Error::Invalid)?;
        l.depth.allowed = allow;
        if !allow {
            l.depth.pending = None;
            l.depth.image = None;
        }
        Ok(())
    }
    pub(super) fn capture_allowed(&self) -> bool {
        self.live
            .as_ref()
            .is_some_and(|l| l.active && l.depth.allowed)
            && !self.nodes.values().any(|n| n.editor_password())
            && u64::from(self.width) * u64::from(self.height) <= 16_777_216
    }
    #[cfg(any(feature = "gles", feature = "webgl2"))]
    pub(in crate::ui) fn inspect_capture_pending(&self) -> bool {
        self.live
            .as_ref()
            .is_some_and(|l| l.depth.pending.is_some())
            && self.capture_allowed()
    }
    pub(super) fn inspect_arm(&mut self, req: &Value) -> (Value, bool) {
        let error = |reason: &str| (json!({"version":1,"error":reason}), false);
        if !self.capture_allowed() {
            return error("captureDenied");
        }
        let node = if let Some(key) = req.get("node") {
            let Some(h) = self
                .list
                .iter()
                .map(|d| d.node)
                .find(|h| Some(id(*h).as_str()) == key.as_str())
            else {
                return error("notDrawn");
            };
            Some(h)
        } else {
            None
        };
        let l = self.live.as_mut().unwrap();
        if l.depth.pending.is_some() {
            return error("busy");
        }
        l.depth.image = None;
        l.depth.pending = Some(node);
        self.damage
            .reset(Rect::new(0, 0, self.width as i32, self.height as i32).unwrap());
        (json!({"version":1,"result":"armed"}), true)
    }
    fn capture_frame(&self, node: Option<Handle>, serial: u64) -> Option<ImageReply> {
        if !self.capture_allowed() {
            return None;
        }
        let rect = if let Some(h) = node {
            self.bounds(h)
                .ok()??
                .intersection(self.clip_bounds(h).ok()??)?
                .edges()
        } else {
            [0, 0, self.width as i32, self.height as i32]
        };
        let [x, y, r, b] = rect;
        let mut pixels = Vec::new();
        for row in y..b {
            let offset = row as usize * self.width as usize;
            pixels.extend_from_slice(self.pixels.get(offset + x as usize..offset + r as usize)?);
        }
        Some(ImageReply {
            meta: json!({"serial":serial,"rect":rect,"scale":self.scale,"node":node.map(id)}),
            pixels,
        })
    }

    pub(super) fn inspect_depth_sample(&mut self, f: &Stats, sample: &mut Value) {
        let l = self.live.as_mut().unwrap();
        let serial = l.seq + 1;
        let pending = l.depth.pending.take();
        let from = l.depth.last_event;
        let mutations: Vec<_> = l
            .events
            .iter()
            .filter(|e| {
                e["seq"].as_u64().unwrap() > from
                    && matches!(
                        e["kind"].as_str(),
                        Some(
                            "layout"
                                | "visual"
                                | "mount"
                                | "dispose"
                                | "setText"
                                | "edited"
                                | "scroll"
                                | "accent"
                                | "focus"
                                | "activate"
                                | "invalidateStyle"
                                | "invalidatePaint"
                        )
                    )
            })
            .take(32)
            .collect();
        let work:Vec<_>=l.depth.work.drain().map(|(h,[measure,upload])|json!({"node":id(h),"measures":measure,"uploadBytes":upload})).collect();
        sample["causes"] = json!({"events":mutations,"fromExclusive":from,"through":l.event_seq,
            "incomplete":l.event_seq-from>l.events.len() as u64 || mutations.len()==32 || l.depth.truncated,
            "work":work,"damage":f.damage.map(|r|r.edges()),"measurements":f.measurements,"painted":f.painted,"rasterized":f.rasterized,"capture":pending.is_some()});
        l.depth.last_event = l.event_seq;
        l.depth.truncated = false;
        sample["isolations"] = Value::Array(std::mem::take(&mut l.depth.layers));
        sample["serial"] = json!(serial);
        sample["phases"] = json!({"textLayout":f.text_layout_time.as_micros(),"collect":f.collect_time.as_micros(),
            "textPaint":f.text_paint_time.as_micros(),"queue":f.queue_time.map(|t|t.as_micros())});
        sample["cache"] = json!({"hits":f.metric_hits,"misses":f.metric_misses,"evictions":f.metric_evictions,"bypasses":f.metric_bypasses});
        sample["effects"] = json!({"gradientHits":f.gradient_hits,"gradientBuilds":f.gradient_builds,"backdropHits":f.backdrop_hits});
        sample["lifecycle"] = json!(self.lifecycle_counts());
        sample["scratchBytes"] = json!(self.render_cache_bytes());
        #[cfg(any(feature = "gles", feature = "webgl2"))]
        if f.gpu_renderer.is_some() {
            sample["atlas"] = json!({"replacements":f.gpu_atlas_replacements,"resets":f.gpu_atlas_resets,"uploads":f.gpu_uploads,"geometryHits":f.gpu_geometry_hits});
        }
        if let Some(node) = pending {
            let image = self.capture_frame(node, serial);
            self.live.as_mut().unwrap().depth.image = image;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn later_sibling_coverage_and_transparency_are_separate() {
        use taffy::prelude::*;
        let mut s = Scene::new(100, 100, 1.).unwrap();
        let style = Style {
            position: Position::Absolute,
            size: Size {
                width: length(60.),
                height: length(60.),
            },
            ..Default::default()
        };
        let a = s
            .append(s.root(), style.clone(), Visual::Panel(Ink::Rgb(0), 0.))
            .unwrap();
        s.control(a, "a", Role::Button).unwrap();
        let b = s
            .append(s.root(), style, Visual::Panel(Ink::Rgb(0xffffff), 0.))
            .unwrap();
        s.start_inspector().unwrap();
        let flags = |scene: &mut Scene| {
            let stats = scene.render().unwrap();
            let mut report = scene.inspect(&stats, None).unwrap();
            report["diagnostics"] = json!([]);
            scene.inspect_enrich(&mut report);
            report["diagnostics"].take()
        };
        assert_eq!(flags(&mut s)[0]["by"], id(b));
        s.remove(b).unwrap();
        assert_eq!(flags(&mut s), json!([]));
        s.set_opacity(a, 0.).unwrap();
        assert_eq!(flags(&mut s)[0]["code"], "transparentControl");
        s.live_request(&json!({"version":1,"op":"hello"}));
        s.set_opacity(a, 0.5).unwrap();
        let stats = s.render().unwrap();
        let mut sample = json!({});
        s.inspect_depth_sample(&stats, &mut sample);
        assert_eq!(sample["causes"]["events"][0]["kind"], "invalidatePaint");
        assert_eq!(sample["causes"]["events"][0]["node"], id(a));
    }
    #[test]
    fn delta_reorders_removes_and_recovers_from_stale_revisions() {
        let mut b = Baseline::default();
        let snapshot = |ids: &[&str]| json!({"nodes":ids.iter().map(|k|json!({"id":k})).collect::<Vec<_>>(),"draw":[]});
        let first = b.diff(snapshot(&["a", "b", "c"]), None);
        assert_eq!(first["reset"], true);
        let mut next = snapshot(&["c", "a", "d"]);
        next["nodes"][1]["new"] = json!(42);
        let patch = b.diff(next.clone(), Some(1));
        assert_eq!(patch["nodes"]["remove"], json!(["b"]));
        assert_eq!(patch["nodes"]["order"], json!(["c", "a", "d"]));
        assert_eq!(patch["nodes"]["put"].as_array().unwrap().len(), 2);
        let unchanged = b.diff(next.clone(), Some(2));
        assert!(unchanged["nodes"].get("order").is_none());
        assert_eq!(unchanged["nodes"]["put"], json!([]));
        assert_eq!(b.diff(next, Some(1))["reset"], true);
    }
    #[test]
    fn sources_follow_lifetime_and_capture_requires_separate_authorization() {
        let mut s = Scene::new(100, 100, 1.).unwrap();
        let h = s
            .append(s.root(), Default::default(), Visual::Empty)
            .unwrap();
        s.start_inspector().unwrap();
        s.live_request(&json!({"version":1,"op":"hello"}));
        assert_eq!(s.inspect_arm(&json!({})).0["error"], "captureDenied");
        s.set_inspector_capture(true).unwrap();
        assert!(s.inspect_arm(&json!({})).1);
        s.set_inspector_capture(false).unwrap();
        assert!(s.live.as_ref().unwrap().depth.pending.is_none());
        assert!(
            s.set_inspector_source(h, Some(("../secret", "A", 1, 1)))
                .is_err()
        );
        s.set_inspector_source(h, Some(("sample.rv", "A", 3, 1)))
            .unwrap();
        assert_eq!(s.inspect_locate(&json!({"line":3})), json!([id(h)]));
        s.remove(h).unwrap();
        assert_eq!(s.inspect_locate(&json!({})), json!([]));
        assert!(s.set_inspector_source(h, None).is_err());
        #[cfg(feature = "text-input")]
        {
            let field = s
                .append(s.root(), Default::default(), Visual::Panel(Ink::Rgb(0), 0.))
                .unwrap();
            s.text_field(field, "user", "private").unwrap();
            s.set_inspector_capture(true).unwrap();
            assert!(s.inspect_arm(&json!({})).1);
            s.set_password(field, true).unwrap();
            assert!(s.capture_frame(None, 1).is_none());
            assert_eq!(s.inspect_arm(&json!({})).0["error"], "captureDenied");
        }
    }
}
