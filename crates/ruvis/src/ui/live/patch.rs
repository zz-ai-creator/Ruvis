use super::*;
use taffy::prelude::{Dimension, LengthPercentage, length};

#[derive(Default)]
pub(super) struct Overrides {
    pub enabled: bool,
    history: Vec<(Handle, Field, Field)>,
}
#[derive(Clone, PartialEq)]
enum Field {
    Opacity(f32),
    Color(Ink),
    Width(Dimension),
    Height(Dimension),
    Padding(taffy::Rect<LengthPercentage>),
}
impl Overrides {
    pub(super) fn forget(&mut self, h: Handle) {
        self.history.retain(|v| v.0 != h);
    }
}
impl Scene {
    /// Authorize session-local style previews. Disabled by default. Revoking
    /// restores outstanding changes. Request a redraw when this returns true.
    pub fn set_inspector_edits(&mut self, allow: bool) -> Result<bool, Error> {
        self.live.as_mut().ok_or(Error::Invalid)?.patch.enabled = allow;
        Ok(!allow && self.rollback(true))
    }
    fn current(&self, h: Handle, key: &Field) -> Option<Field> {
        let (v, s) = self.properties(h).ok()?;
        let n = &self.nodes[&h.1];
        if n.editor.is_some()
            || n.surface_base.is_some()
            || n.picture_style.is_some()
            || self.motions.inspect_busy(h)
        {
            return None;
        }
        Some(match key {
            Field::Opacity(_) => Field::Opacity(n.opacity),
            Field::Color(_) => match v {
                Visual::Panel(c, _) | Visual::Text(_, _, _, c) => Field::Color(*c),
                _ => return None,
            },
            Field::Width(_) => Field::Width(s.size.width),
            Field::Height(_) => Field::Height(s.size.height),
            Field::Padding(_) => Field::Padding(s.padding),
        })
    }
    fn write_field(&mut self, h: Handle, key: Field) -> Result<(), Error> {
        let (v, s) = self.properties(h)?;
        let mut layout = s.clone();
        match key {
            Field::Opacity(v) => return self.set_opacity(h, v),
            Field::Color(c) => {
                let mut v = v.clone();
                match &mut v {
                    Visual::Panel(old, _) | Visual::Text(_, _, _, old) => *old = c,
                    _ => return Err(Error::Invalid),
                }
                return self.apply(vec![Change::Visual(h, v)]);
            }
            Field::Width(v) => layout.size.width = v,
            Field::Height(v) => layout.size.height = v,
            Field::Padding(v) => layout.padding = v,
        }
        self.apply(vec![Change::Layout(h, Box::new(layout))])
    }
    // A new animation must capture the application value rather than the preview.
    pub(in crate::ui) fn release_inspector_fields(&mut self, h: Handle) {
        let Some(l) = self.live.as_mut().filter(|l| !l.patch.history.is_empty()) else {
            return;
        };
        let history = std::mem::take(&mut l.patch.history);
        let (mine, keep): (Vec<_>, Vec<_>) =
            history.into_iter().partition(|(owner, _, _)| *owner == h);
        l.patch.history = mine;
        self.rollback(true);
        self.live.as_mut().unwrap().patch.history = keep;
    }
    pub(super) fn rollback(&mut self, all: bool) -> bool {
        let mut changed = false;
        while let Some((h, old, new)) = self.live.as_mut().and_then(|l| l.patch.history.pop()) {
            if self.current(h, &new).as_ref() == Some(&new) && self.write_field(h, old).is_ok() {
                changed = true;
            }
            if !all {
                break;
            }
        }
        changed
    }
    pub(super) fn patch_request(&mut self, r: &Value) -> (Value, bool) {
        let error = |e: &str| (json!({"version":1,"error":e}), false);
        let l = self.live.as_ref().unwrap();
        if !l.active || !l.patch.enabled {
            return error("editDenied");
        }
        let redraw = if r["op"] == "override" {
            if l.patch.history.len() >= 128 {
                return error("historyFull");
            }
            let Some(h) = self
                .nodes
                .keys()
                .map(|&n| Handle(self.id, n))
                .find(|h| r["node"] == id(*h))
            else {
                return error("node");
            };
            let Some(value) = r["value"].as_f64() else {
                return error("value");
            };
            let v = value as f32;
            let key = match r["property"].as_str() {
                Some("opacity") if (0.0..=1.).contains(&value) => Field::Opacity(v),
                Some("color") if (0.0..=16777215.).contains(&value) && value.fract() == 0. => {
                    Field::Color(Ink::Rgb(value as u32))
                }
                Some("width") if (0.0..=8192.).contains(&value) => Field::Width(length(v)),
                Some("height") if (0.0..=8192.).contains(&value) => Field::Height(length(v)),
                Some("padding") if (0.0..=512.).contains(&value) => Field::Padding(taffy::Rect {
                    left: length(v),
                    right: length(v),
                    top: length(v),
                    bottom: length(v),
                }),
                _ => return error("value"),
            };
            let Some(old) = self.current(h, &key) else {
                return error("unsupported");
            };
            if old != key {
                if self.write_field(h, key.clone()).is_err() {
                    return error("unsupported");
                }
                self.live
                    .as_mut()
                    .unwrap()
                    .patch
                    .history
                    .push((h, old, key));
                true
            } else {
                false
            }
        } else {
            self.rollback(r["op"] == "restore")
        };
        (
            json!({"version":1,"result":{"undo":self.live.as_ref().unwrap().patch.history.len()}}),
            redraw,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revocation_and_unmount() {
        let mut s = Scene::new(100, 100, 1.).unwrap();
        s.start_inspector().unwrap();
        s.live_request(&json!({"version":1,"op":"hello"}));
        let h = s.append(s.root(), Style::default(), Visual::Empty).unwrap();
        let cmd =
            json!({"op":"override","version":1,"node":id(h),"property":"opacity","value":0.2});
        s.set_inspector_edits(true).unwrap();
        assert!(s.live_request(&cmd).1);
        assert!(s.set_inspector_edits(false).unwrap());
        assert_eq!(s.nodes[&h.1].opacity, 1.);
        s.set_inspector_edits(true).unwrap();
        assert!(s.live_request(&cmd).1);
        s.release_inspector_fields(h);
        assert_eq!(s.nodes[&h.1].opacity, 1.);
        assert!(s.live_request(&cmd).1);
        s.remove(h).unwrap();
        assert!(!s.live_request(&json!({"version":1,"op":"restore"})).1);
        assert_eq!(s.live_request(&cmd).0["error"], "node");
    }
    #[test]
    fn session_restore_is_conditional() {
        let mut s = Scene::new(100, 100, 1.).unwrap();
        let h = s
            .append(s.root(), Style::default(), Visual::Panel(Ink::Rgb(42), 0.))
            .unwrap();
        s.start_inspector().unwrap();
        s.live_request(&json!({"version":1,"op":"hello"}));
        let set = |k: &str, v: f64| json!({"version":1,"op":"override","property":k,"value":v,"node":id(h)});
        assert_eq!(s.live_request(&set("width", 20.)).0["error"], "editDenied");
        s.set_inspector_edits(true).unwrap();
        for (k, v) in [
            ("width", 20.),
            ("padding", 3.),
            ("height", 24.),
            ("opacity", 0.4),
            ("color", 555.),
        ] {
            assert!(s.live_request(&set(k, v)).1);
        }
        assert_eq!(s.live_request(&set("width", -1.)).0["error"], "value");
        assert!(s.live_request(&json!({"version":1,"op":"undo"})).1);
        assert!(*s.properties(h).unwrap().0 == Visual::Panel(Ink::Rgb(42), 0.));
        s.set_opacity(h, 0.8).unwrap();
        assert!(s.detach_inspector());
        assert_eq!(s.nodes[&h.1].opacity, 0.8);
        assert_eq!(s.properties(h).unwrap().1, &Style::default());
    }
}
