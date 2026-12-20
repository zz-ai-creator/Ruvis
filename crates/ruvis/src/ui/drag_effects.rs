use super::*;

/// One negotiated source operation. None denotes rejection at the API boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragEffect {
    /// Duplicate the data.
    Copy,
    /// The source may finish a move after successful delivery.
    Move,
    /// Create a reference.
    Link,
}
/// Operations allowed by a source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DragEffects {
    /// Allow duplication.
    pub copy: bool,
    /// Allow a move.
    pub move_: bool,
    /// Allow a reference.
    pub link: bool,
}
impl DragEffects {
    /// No operations.
    pub const NONE: Self = Self {
        copy: false,
        move_: false,
        link: false,
    };
    /// All operations.
    pub const ALL: Self = Self {
        copy: true,
        move_: true,
        link: true,
    };
    /// Check one operation.
    pub fn allows(self, effect: DragEffect) -> bool {
        match effect {
            DragEffect::Copy => self.copy,
            DragEffect::Move => self.move_,
            DragEffect::Link => self.link,
        }
    }
    /// Portable suggestion. The target can choose any allowed operation.
    pub fn suggest(self, m: ActivationModifiers) -> Option<DragEffect> {
        use DragEffect::*;
        let choice = if m.alt || (m.ctrl && m.shift) {
            Link
        } else if m.ctrl {
            Copy
        } else if m.shift {
            Move
        } else {
            return [Copy, Move, Link].into_iter().find(|&e| self.allows(e));
        };
        self.allows(choice).then_some(choice)
    }
}

/// Read-only view scoped to one receiver callback.
pub struct DragView<'a> {
    /// Source policy.
    pub allowed: DragEffects,
    /// Modifier state at this sample.
    pub modifiers: ActivationModifiers,
    /// Recommended operation, or the negotiated operation during Drop.
    pub suggested: Option<DragEffect>,
    pub(super) offer: &'a DragOffer,
    pub(super) readable: bool,
}
impl DragView<'_> {
    /// Ordered format names, including the primary payload.
    pub fn types(&self) -> impl Iterator<Item = &str> {
        self.offer.formats().map(Transfer::format)
    }
    /// Inspect a format only during Drop.
    pub fn get(&self, format: &str) -> Option<&Transfer> {
        if !self.readable {
            return None;
        }
        self.offer
            .formats()
            .find(|v| v.format().eq_ignore_ascii_case(format))
    }
}
impl DragOffer {
    fn formats(&self) -> impl Iterator<Item = &Transfer> {
        core::iter::once(self.data.as_ref()).chain(self.extra.iter().flat_map(|v| v.iter()))
    }
    /// Replace additional formats. At most 32 unique formats and 16 MiB total
    /// payload and format names, excluding the optional preview.
    pub fn with_formats(mut self, extra: Vec<Transfer>) -> Result<Self, Error> {
        if extra.len() >= 32 {
            return Err(Error::Invalid);
        }
        self.extra = Some(extra.into());
        let mut left = 16usize << 20;
        for (i, value) in self.formats().enumerate() {
            value.validate()?;
            let name = value.format();
            if self
                .formats()
                .take(i)
                .any(|v| v.format().eq_ignore_ascii_case(name))
            {
                return Err(Error::Invalid);
            }
            let bytes = match value {
                Transfer::Text(s) => s.len(),
                Transfer::Custom(_, b) | Transfer::Image(_, _, b) => b.len(),
                Transfer::Files(paths) => paths
                    .iter()
                    .fold(0usize, |n, p| n.saturating_add(p.as_os_str().len())),
            };
            left = left
                .checked_sub(bytes.saturating_add(name.len()))
                .ok_or(Error::Invalid)?;
        }
        Ok(self)
    }
    /// Set the allowed operations. New offers default to all.
    pub fn with_allowed(mut self, allowed: DragEffects) -> Self {
        self.allowed = allowed;
        self
    }
}
