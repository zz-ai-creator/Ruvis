//! Record immediate commands into the shared paint batch.
use super::*;
pub(in crate::ui) use primitives::batch::{Op, Program, replay};
impl Canvas2D {
    /// Record solid paths and opt into bounded GPU paint and compositing batches.
    /// Unsupported batches replay on the CPU. Check the result of sync.
    pub fn accelerated(w: u32, h: u32) -> Result<Self, Error> {
        let mut c = Self::recording(w, h)?;
        c.recording.as_mut().unwrap().advanced = true;
        Ok(c)
    }
    pub(super) fn record_advanced(
        &mut self,
        path: &Path,
        rule: FillRule,
        stroke: bool,
        boundary: Option<primitives::Boundary>,
    ) -> bool {
        let Some(r) = self.recording.as_ref() else {
            return false;
        };
        if !r.advanced || r.raster {
            return false;
        }
        let s = &self.state;
        if boundary.is_none()
            && r.ops.is_empty()
            && !primitives::effects::axis_rect(path)
                .is_some_and(|b| b.iter().any(|v| v.fract() != 0.))
            && s.clip.is_none()
            && s.filters.is_empty()
            && s.shadow.is_none()
            && s.alpha == 1.
            && s.composite == BlendMode::SourceOver
            && matches!(if stroke { &s.stroke } else { &s.fill }, Brush::Solid(_))
        {
            return false;
        }
        let mut state = s.clone();
        if stroke {
            state.fill = state.stroke.clone()
        }
        self.push_op(path, rule, state, None, boundary)
    }
    pub(super) fn record_clear(&mut self, path: &Path) -> bool {
        if !self
            .recording
            .as_ref()
            .is_some_and(|r| r.advanced && !r.raster)
        {
            return false;
        }
        let state = State {
            composite: BlendMode::DestinationOut,
            fill: Brush::Solid([0, 0, 0, 255]),
            clip: self.state.clip.clone(),
            clip_paths: self.state.clip_paths.clone(),
            ..Default::default()
        };
        self.push_op(path, FillRule::Winding, state, None, None)
    }
    pub(super) fn record_image(&mut self, path: &Path, image: &Image, m: Matrix) -> bool {
        if !self
            .recording
            .as_ref()
            .is_some_and(|r| r.advanced && !r.raster)
        {
            return false;
        }
        let mut state = self.state.clone();
        state.transform = m;
        self.push_op(path, FillRule::Winding, state, Some(image.clone()), None)
    }
    pub(super) fn draw_strike(&mut self, path: &Path, strike: coverage::StrikeRun, color: [u8; 4]) {
        let mut state = self.state.clone();
        state.fill = Brush::Solid(color);
        if self
            .recording
            .as_ref()
            .is_some_and(|r| r.advanced && !r.raster)
            && self.push_op(path, FillRule::Winding, state, None, None)
        {
            self.recording
                .as_mut()
                .unwrap()
                .ops
                .last_mut()
                .unwrap()
                .strike = Some(Arc::new(strike));
        } else {
            self.materialize();
            strike.paint(&mut self.pixels);
        }
    }
    fn push_op(
        &mut self,
        path: &Path,
        rule: FillRule,
        state: State,
        image: Option<Image>,
        boundary: Option<primitives::Boundary>,
    ) -> bool {
        let r = self.recording.as_mut().unwrap();
        if r.packet.0.len() + r.ops.len() >= 64 {
            self.resources.fallback(CanvasFallback::RecordingLimit);
            return false;
        }
        let Ok(shape) = Vector::path(path.clone(), Some((Ink::Rgb(0), rule)), None) else {
            return false;
        };
        for (v, _) in r.packet.0.drain(..) {
            let Ink::Rgba(color) = v.shapes()[0].ink else {
                unreachable!()
            };
            r.ops.push(Op {
                strike: None,
                boundary: None,
                shape: v,
                state: State {
                    fill: Brush::Solid(color.to_be_bytes()),
                    ..Default::default()
                },
                image: None,
            });
        }
        self.resources.invalidate();
        r.compiled.take();
        r.ops.push(Op {
            strike: None,
            boundary,
            shape,
            state,
            image,
        });
        true
    }
}
