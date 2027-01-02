use super::*;

/// Resolve fixed web box sizes on the CSS layout grid before Taffy applies
/// box sizing, constraints or transforms. Leave auto and relative lengths
/// for the containing block. Native styles retain their original precision.
pub fn resolve_web_box_sizes(style: &mut Style) {
    fn resolve<T: Copy + Into<taffy::Dimension> + taffy::style_helpers::FromLength>(
        size: &mut taffy::Size<T>,
    ) {
        for axis in [&mut size.width, &mut size.height] {
            let value = (*axis).into();
            if value.tag() == taffy::Dimension::length(0.).tag() {
                let units = value.value() * 64.;
                if units.is_finite() {
                    *axis = taffy::style_helpers::length(units.trunc() / 64.);
                }
            }
        }
    }
    resolve(&mut style.size);
    resolve(&mut style.min_size);
    resolve(&mut style.max_size);
}

// Reserve the outside stroke and its clear gap in the ancestor clip.
pub(super) const FOCUS_WIDTH: f32 = 2.;
pub(super) const FOCUS_EXTENT: f32 = FOCUS_WIDTH + 1.;

impl Node {
    pub(super) fn fractional_face(&self, border: taffy::Rect<f32>) -> bool {
        let rounded = match &self.visual {
            Visual::Panel(_, radius) if *radius > 0. => true,
            Visual::Panel(..) | Visual::Text(..) | Visual::Empty => {
                self.decoration.radii.iter().any(|&r| r > 0.)
            }
            _ => false,
        };
        let widths = paint::widths(border, 1.);
        if !rounded || widths.iter().filter(|w| **w > 0.).count() == 1 {
            // A page-grid box is snapped in CSS space. Its projected
            // straight edges can still cover a fraction of a device pixel.
            if !self.inset_shadows.is_empty() || !self.shadows().is_empty() {
                return false;
            }
            let fill = match self.visual {
                Visual::Panel(ink, _) => Some(ink),
                Visual::Text(..) => self.text_background,
                Visual::Empty => None,
                _ => return false,
            };
            let painted = fill.is_some_and(|ink| paint::alpha(ink) != 0);
            if widths == [0.; 4] {
                return painted;
            }
            return !painted && widths.iter().filter(|w| **w > 0.).count() == 1;
        }
        if paint::widths(border, 1.) != [border.top; 4] {
            return false;
        }
        if border.top > 0. {
            self.inset_shadows.iter().all(|layer| layer.blur == 0.)
                && self
                    .border_colors
                    .or_else(|| self.decoration.border.map(|ink| [ink; 4]))
                    .is_some_and(|colors| colors.iter().all(|&ink| paint::alpha(ink) == 255))
        } else {
            (matches!(self.visual, Visual::Panel(..)) || self.text_background.is_some())
                && self.inset_shadows.iter().all(|layer| layer.blur == 0.)
        }
    }

    pub(super) fn rounded_fill(&self) -> bool {
        !self.native
            && (self.text_background.is_some() || matches!(self.visual, Visual::Panel(..)))
            && (self.decoration.radii[0] > 0. || matches!(self.visual, Visual::Panel(_,r) if r>0.))
            && self.decoration.radii == [self.decoration.radii[0]; 4]
            && self.gradient.is_none()
            && self.decoration.border.is_none()
            && self.border_colors.is_none()
    }

    #[cfg(windows)]
    pub(super) fn text_border(&self) -> bool {
        matches!(self.visual, Visual::Text(..))
            && (self.text_background.is_some()
                || self.border_colors.is_some()
                || self.decoration.border.is_some())
    }
}

/// Shaping overrides for Scene text, shared by measurement and painting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typography {
    /// Additional advance in logical pixels.
    pub letter_spacing: f32,
    /// OpenType feature tags and numeric values.
    pub features: Vec<([u8; 4], u16)>,
    /// Variable font axis tags and design-space coordinates.
    pub variations: Vec<([u8; 4], f32)>,
}

/// Tab interval for preserved tabs on ordinary text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabSize {
    /// Multiples of the base font space advance.
    Spaces(f32),
    /// Logical pixels.
    Length(f32),
}

/// Rules for break opportunities within a word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WordBreak {
    /// Follow the language's word boundaries.
    #[default]
    Normal,
    /// Allow breaks inside words.
    BreakAll,
    /// Keep adjacent CJK characters together.
    KeepAll,
}

/// Strictness of soft line breaking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineBreak {
    /// Relax punctuation restrictions.
    Loose,
    /// Use ordinary language-specific restrictions.
    Normal,
    /// Use the strongest punctuation restrictions.
    #[default]
    Strict,
    /// Allow a soft break between graphemes, even under [WordBreak::KeepAll].
    Anywhere,
}

/// Emergency wrapping when a word cannot fit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverflowWrap {
    /// Use only regular break opportunities.
    #[default]
    Normal,
    /// Allow additional breaks, including when measuring minimum content.
    Anywhere,
    /// Allow additional breaks without changing minimum content width.
    BreakWord,
}

/// Canonical language, optional script and optional region passed to the text engine.
/// The largest stored tag has three letters, a four-letter script and a numeric region.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Language {
    tag: [u8; Self::MAX_LEN],
    len: u8,
}

/// A malformed language tag supplied for shaping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseLanguageError {
    /// Missing or malformed primary language.
    InvalidLanguage,
    /// Malformed or misplaced script.
    InvalidScript,
    /// Malformed or misplaced region.
    InvalidRegion,
    /// Invalid variant or incomplete extension.
    InvalidSubtag,
}

impl std::fmt::Display for ParseLanguageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidLanguage => "invalid primary language subtag",
            Self::InvalidScript => "invalid script subtag",
            Self::InvalidRegion => "invalid region subtag",
            Self::InvalidSubtag => "invalid language subtag sequence",
        })
    }
}
impl std::error::Error for ParseLanguageError {}

impl Language {
    /// Maximum byte count of the canonical tag.
    pub const MAX_LEN: usize = 12;
    /// Undetermined language.
    pub const UND: Self = Self {
        tag: *b"und\0\0\0\0\0\0\0\0\0",
        len: 3,
    };

    /// Validate the tag. Variants, extensions and private-use subtags do not
    /// affect the language used for shaping.
    pub fn parse(tag: &str) -> Result<Self, ParseLanguageError> {
        use ParseLanguageError::*;
        let (language, suffix) = Self::parse_prefix(tag)?;
        let mut extension = false;
        let mut private = false;
        let mut needs_value = false;
        for part in suffix.split(['-', '_']).filter(|s| !s.is_empty()) {
            if part.len() > 8 || !part.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(InvalidSubtag);
            }
            if !private && part.len() == 1 {
                if needs_value {
                    return Err(InvalidSubtag);
                }
                private = part.eq_ignore_ascii_case("x");
                extension = true;
                needs_value = true;
            } else if extension {
                needs_value = false;
            } else if part.len() < 5 && !(part.len() == 4 && part.as_bytes()[0].is_ascii_digit()) {
                return Err(match part.len() {
                    4 if part.bytes().all(|b| b.is_ascii_alphabetic()) => InvalidScript,
                    2 if part.bytes().all(|b| b.is_ascii_alphabetic()) => InvalidRegion,
                    3 if part.bytes().all(|b| b.is_ascii_digit()) => InvalidRegion,
                    _ => InvalidSubtag,
                });
            }
        }
        if needs_value {
            return Err(InvalidSubtag);
        }
        Ok(language)
    }

    /// Read the language, script and region, leaving any suffix unvalidated.
    /// Accept either hyphens or underscores between subtags.
    pub fn parse_prefix(tag: &str) -> Result<(Self, &str), ParseLanguageError> {
        use ParseLanguageError::*;
        fn split(tag: &str) -> (&str, &str) {
            let (head, tail) = tag.split_once(['-', '_']).unwrap_or((tag, ""));
            (head, tail.trim_start_matches(['-', '_']))
        }
        let (primary, mut rest) = split(tag.trim_start_matches(['-', '_']));
        if !(2..=3).contains(&primary.len()) || !primary.bytes().all(|c| c.is_ascii_alphabetic()) {
            return Err(InvalidLanguage);
        }
        let mut bytes = [0; Self::MAX_LEN];
        let mut len = primary.len();
        bytes[..len].copy_from_slice(primary.as_bytes());
        bytes[..len].make_ascii_lowercase();

        let (script, tail) = split(rest);
        if script.len() == 4 {
            if script.bytes().all(|c| c.is_ascii_alphabetic()) {
                bytes[len] = b'-';
                bytes[len + 1..len + 5].copy_from_slice(script.as_bytes());
                bytes[len + 1].make_ascii_uppercase();
                bytes[len + 2..len + 5].make_ascii_lowercase();
                len += 5;
                rest = tail;
            } else if !script.as_bytes()[0].is_ascii_digit()
                || !script.bytes().all(|c| c.is_ascii_alphanumeric())
            {
                return Err(InvalidScript);
            }
        }
        let (region, tail) = split(rest);
        if matches!(region.len(), 2 | 3) {
            let valid = if region.len() == 2 {
                region.bytes().all(|c| c.is_ascii_alphabetic())
            } else {
                region.bytes().all(|c| c.is_ascii_digit())
            };
            if !valid {
                return Err(InvalidRegion);
            }
            bytes[len] = b'-';
            let from = len + 1;
            len = from + region.len();
            bytes[from..len].copy_from_slice(region.as_bytes());
            bytes[from..len].make_ascii_uppercase();
            rest = tail;
        }
        Ok((
            Self {
                tag: bytes,
                len: len as u8,
            },
            rest,
        ))
    }

    /// Canonical tag for Skia locale and font fallback.
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.tag[..usize::from(self.len)]).expect("validated ASCII tag")
    }
    /// Lowercase primary language.
    pub fn language(&self) -> &str {
        self.as_str().split('-').next().unwrap()
    }
    /// Title-case script, if supplied.
    pub fn script(&self) -> Option<&str> {
        self.as_str()
            .split('-')
            .nth(1)
            .filter(|part| part.len() == 4)
    }
    /// Uppercase or numeric region, if supplied.
    pub fn region(&self) -> Option<&str> {
        let (_, rest) = self.as_str().split_once('-')?;
        rest.rsplit('-').next().filter(|part| part.len() < 4)
    }
}

impl std::str::FromStr for Language {
    type Err = ParseLanguageError;
    fn from_str(tag: &str) -> Result<Self, Self::Err> {
        Self::parse(tag)
    }
}
impl std::fmt::Display for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
impl std::fmt::Debug for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Language").field(&self.as_str()).finish()
    }
}

/// Paragraph spacing and line break controls. TextStyle::wrap enables soft breaks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParagraphStyle {
    /// Extra logical advance at word separators.
    pub word_spacing: f32,
    /// Intra-word break opportunities.
    pub word_break: WordBreak,
    /// Emergency wrapping of overlong words.
    pub overflow_wrap: OverflowWrap,
    /// Unicode line breaking strictness.
    pub line_break: LineBreak,
}
/// Optional additions for each TextRun, in source order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunStyle {
    /// Empty inherits the label font stack.
    pub families: Vec<String>,
    /// Inline background behind the glyphs.
    pub background: Option<Ink>,
    /// Draw a line through the text.
    pub strike: bool,
    /// Draw a line above the text.
    pub overline: bool,
}
/// Optional run-level language and line break controls.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RunParagraph {
    /// Language tag or inherited language.
    pub language: Option<String>,
    /// Resolved paragraph properties or inherited properties.
    pub paragraph: Option<ParagraphStyle>,
}
impl Scene {
    /// Set language and breaking for each run, preserving empty slots.
    pub fn set_run_paragraphs(
        &mut self,
        h: Handle,
        values: Vec<RunParagraph>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if !values.is_empty() && values.len() != self.nodes[&h.1].runs.len() {
            return Err(Error::Invalid);
        }
        if values.iter().any(|v| {
            v.language
                .as_ref()
                .is_some_and(|tag| Language::parse(tag).is_err())
                || v.paragraph.is_some_and(|p| !p.word_spacing.is_finite())
        }) {
            return Err(Error::Invalid);
        }
        self.update_shaping(h, |s| s.breaks = values)
    }
    /// Set the Unicode base direction for each text paragraph, including styled
    /// runs. None restores first-strong detection. Alignment remains independent.
    pub fn set_paragraph_direction(
        &mut self,
        h: Handle,
        direction: Option<taffy::Direction>,
    ) -> Result<(), Error> {
        self.update_shaping(h, |s| s.direction = direction)
    }
    /// Supply a language tag for shaping and fallback. None restores automatic selection.
    pub fn set_text_language(&mut self, h: Handle, tag: Option<&str>) -> Result<(), Error> {
        let language = tag
            .map(Language::parse)
            .transpose()
            .map_err(|_| Error::Invalid)?;
        self.update_shaping(h, |s| s.language = language)
    }
    /// Set spacing and line breaking for a label or editor.
    pub fn set_paragraph_style(&mut self, h: Handle, value: ParagraphStyle) -> Result<(), Error> {
        if !value.word_spacing.is_finite() {
            return Err(Error::Invalid);
        }
        self.update_shaping(h, |s| s.paragraph = Some(value))
    }
    /// Restore legacy emergency wrapping and neutral word spacing.
    pub fn clear_paragraph_style(&mut self, h: Handle) -> Result<(), Error> {
        self.update_shaping(h, |s| s.paragraph = None)
    }
    /// Apply parallel run attributes. An empty vector clears all attributes.
    pub fn set_run_styles(&mut self, h: Handle, values: Vec<RunStyle>) -> Result<(), Error> {
        self.check(h)?;
        if !values.is_empty() && self.nodes[&h.1].runs.len() != values.len() {
            return Err(Error::Invalid);
        }
        self.update_shaping(h, |s| s.spans = values)
    }
}
/// Line pattern for existing text run underlines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UnderlineStyle {
    /// A single stroke.
    #[default]
    Solid,
    /// Two strokes separated by one stroke width.
    Double,
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct Shaping {
    pub direction: Option<taffy::Direction>,
    pub paragraph: Option<ParagraphStyle>,
    pub language: Option<Language>,
    pub breaks: Vec<RunParagraph>,
    pub per_run: Vec<Typography>,
    pub spans: Vec<RunStyle>,
    pub typography: Typography,
    pub tab: Option<TabSize>,
    pub underline: Option<f32>,
    pub underline_style: UnderlineStyle,
    pub underline_color: Option<Ink>,
}
impl std::ops::Deref for Shaping {
    type Target = Typography;
    fn deref(&self) -> &Typography {
        &self.typography
    }
}

/// Circular two-stop alpha gradient applied to the flattened subtree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadialMask {
    /// Anchor in fractions of the border box, measured from the top left.
    pub center: [f32; 2],
    /// Signed logical offsets added to the anchor.
    pub offset: [f32; 2],
    /// Inner and outer radii in logical pixels, strictly increasing.
    pub radii: [f32; 2],
    /// Opacity at each stop, extended constantly beyond the stops.
    pub alpha: [f32; 2],
}

impl RadialMask {
    fn valid(self) -> bool {
        self.center
            .into_iter()
            .chain(self.offset)
            .chain(self.radii)
            .all(f32::is_finite)
            && self.radii[0] >= 0.
            && self.radii[1] > self.radii[0]
            && self.alpha.into_iter().all(|a| (0. ..=1.).contains(&a))
    }
}

impl Scene {
    /// Mask the composited subtree without changing layout or hit testing.
    /// Pass None to remove the mask.
    pub fn set_radial_mask(&mut self, h: Handle, mask: Option<RadialMask>) -> Result<(), Error> {
        self.check(h)?;
        if mask.is_some_and(|m| !m.valid()) {
            return Err(Error::Invalid);
        }
        if self.nodes[&h.1].radial_mask.as_deref() != mask.as_ref() {
            self.invalidate_overflow(h);
            self.invalidate_style(h);
            replace_optional(&mut self.nodes.get_mut(&h.1).unwrap().radial_mask, mask);
        }
        Ok(())
    }
}

/// System appearance hint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    /// Light surfaces.
    #[default]
    Light,
    /// Dark surfaces.
    Dark,
}
/// Horizontal line alignment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    /// Left edge.
    #[default]
    Left,
    /// Centered.
    Center,
    /// Right edge.
    Right,
}
/// Text layout in logical pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextStyle {
    /// Ordered preferred font families.
    pub families: Vec<String>,
    /// Nonnegative line advance, or normal spacing from the shaped font metrics.
    /// Zero leaves glyphs with ink but no block advance.
    pub line_height: Option<f32>,
    /// Horizontal placement.
    pub align: TextAlign,
    /// Break lines to fit.
    pub wrap: bool,
    /// Truncate a single line at a grapheme boundary.
    pub ellipsis: bool,
}
/// Native interaction state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControlState {
    /// Topmost pointer target.
    pub hover: bool,
    /// Current pointer capture.
    pub pressed: bool,
    /// Focus via keyboard or accessibility.
    pub focus_visible: bool,
    /// Excluded from interaction.
    pub disabled: bool,
}
/// Painting area for a solid box background. Does not clip foreground or children.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackgroundClip {
    /// Extend under the border.
    #[default]
    BorderBox,
    /// Exclude the border.
    PaddingBox,
    /// Exclude border and padding.
    ContentBox,
}

/// Panel paint with border thickness taken from layout.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decoration {
    /// Clockwise radii starting at top left.
    pub radii: [f32; 4],
    /// Shared ink for the four layout border widths.
    pub border: Option<Ink>,
    /// Outer shadow.
    pub shadow: Option<Shadow>,
}
/// Outer shadow in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// Horizontal offset.
    pub x: f32,
    /// Vertical offset.
    pub y: f32,
    /// Edge falloff radius.
    pub blur: f32,
    /// Signed expansion.
    pub spread: f32,
    /// Shadow ink.
    pub color: Ink,
}
impl Default for Shadow {
    fn default() -> Self {
        Self {
            x: 0.,
            y: 0.,
            blur: 0.,
            spread: 0.,
            color: Ink::Rgba(0),
        }
    }
}
impl Node {
    pub(super) fn shadows(&self) -> &[Shadow] {
        if self.shadows.is_empty() {
            self.decoration.shadow.as_slice()
        } else {
            &self.shadows
        }
    }
}
impl Shadow {
    pub(super) fn valid(self) -> bool {
        self.blur >= 0.
            && [self.x, self.y, self.blur, self.spread]
                .iter()
                .all(|v| v.is_finite())
    }
    pub(super) fn bounds(self, b: Rect, s: f32) -> Option<Rect> {
        let [l, t, r, d] = b.edges().map(|v| v as f32);
        let e = (1.5 * self.blur + self.spread) * s + 1.;
        Rect::new(
            (l + self.x * s - e).floor() as i32,
            (t + self.y * s - e).floor() as i32,
            (r + self.x * s + e).ceil() as i32,
            (d + self.y * s + e).ceil() as i32,
        )
    }
}
impl Scene {
    /// Override inherited visibility without changing layout. Visible children can opt back in.
    pub fn set_visibility(&mut self, h: Handle, value: Option<bool>) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].visibility != value {
            self.nodes.get_mut(&h.1).unwrap().visibility = value;
            self.invalidate_style(h);
        }
        Ok(())
    }
    /// Fill the text border box behind the glyphs without affecting text metrics.
    pub fn set_text_background(&mut self, h: Handle, ink: Option<Ink>) -> Result<(), Error> {
        self.check(h)?;
        let n = self.nodes.get_mut(&h.1).unwrap();
        if ink.is_some() && !matches!(n.visual, Visual::Text(..)) {
            return Err(Error::Invalid);
        }
        if n.text_background != ink {
            self.update_face(h, |n| n.text_background = ink);
        }
        Ok(())
    }
    pub(super) fn hidden(&self, h: Handle) -> bool {
        if self.check(h).is_err() {
            return true;
        }
        let mut id = Some(h.1);
        let mut visibility = None;
        while let Some(k) = id {
            visibility = visibility.or(self.nodes[&k].visibility);
            if visibility == Some(false) {
                return true;
            }
            if self.layout.style(k).unwrap().display == taffy::Display::None {
                return true;
            }
            id = self.layout.parent(k)
        }
        false
    }
    pub(super) fn invalidate_overflow(&mut self, h: Handle) {
        self.invalidate_descendants(h, false)
    }
    pub(super) fn invalidate_descendants(&mut self, h: Handle, opacity: bool) {
        let node = &self.nodes[&h.1];
        if node.visible_axes == [false; 2] {
            return;
        }
        if let Some(start) = self.list.iter().position(|d| d.node == h) {
            for d in self.list.iter().take(node.end).skip(start + 1) {
                let clip = if opacity && !self.dirty.pending() {
                    skia_cpu::ink_damage(&self.nodes[&d.node.1], *d, &mut self.fonts, self.scale)
                } else {
                    d.clip
                };
                self.damage.invalidate(clip);
                if let Some(sh) = self.nodes.get(&d.node.1).and_then(|n| n.shadow_clip) {
                    self.damage.invalidate(sh);
                }
            }
        }
    }
    pub(super) fn invalidate_style(&mut self, h: Handle) {
        #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
        self.live_event(
            |_| serde_json::json!({"kind":"invalidateStyle","node":super::inspector::id(h)}),
        );
        self.wake_branch(h.1);
        self.dirty.invalidate();
        self.invalidate_paint(h);
    }
    // Collection caches the unsnapped contour. Only changing whether that
    // contour is used needs a new collection, not a color-only repaint.
    fn update_face(&mut self, h: Handle, update: impl FnOnce(&mut Node)) {
        if self.dirty == super::Geometry::Resize {
            self.dirty.invalidate();
        }
        let n = self.nodes.get_mut(&h.1).unwrap();
        // Page-grid edges are snapped before scaling. At integral scales
        // both paint states have the same (absent) fractional frame.
        let border = (!self.device_grid
            && self.scale.fract() != 0.
            && !self.dirty.pending()
            && n.draw.is_some())
        .then(|| self.layout.layout(h.1).unwrap().border);
        let before = border.is_some_and(|b| n.fractional_face(b));
        let simple = border.is_some()
            && n.inset_shadows.is_empty()
            && n.border_colors.is_none()
            && n.decoration == Decoration::default();
        update(n);
        if before != border.is_some_and(|b| n.fractional_face(b)) {
            let old_clip = n.shadow_clip;
            if simple
                && self.paint_only_updates
                && h.1 != self.root
                && self.popup.is_empty()
                && self.hint.is_none()
                && n.refresh_face(!before, self.scale)
            {
                if let Some(r) = old_clip {
                    self.damage.invalidate(r)
                }
                self.invalidate_paint(h);
            } else {
                self.invalidate_style(h);
            }
        } else {
            self.invalidate_paint(h);
        }
    }

    // Keep any pending layout work. The node's layout inputs, clip,
    // stacking order and effect extents must all be unchanged.
    pub(super) fn invalidate_paint(&mut self, h: Handle) {
        self.invalidate_paint_area(h, false)
    }
    pub(super) fn invalidate_paint_area(&mut self, h: Handle, opacity: bool) {
        #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
        self.live_event(
            |_| serde_json::json!({"kind":"invalidatePaint","node":super::inspector::id(h)}),
        );
        let n = self.nodes.get_mut(&h.1).unwrap();
        n.clear_layer();
        let clip = n.draw.map(|d| {
            if opacity && !self.dirty.pending() {
                skia_cpu::ink_damage(n, d, &mut self.fonts, self.scale)
            } else {
                d.clip
            }
        });
        for r in [n.shadow_clip, clip].into_iter().flatten() {
            self.damage.invalidate(r)
        }
        if !self.paint_only_updates {
            self.dirty.invalidate();
        }
    }
    /// Set the local stacking level. Equal levels retain insertion order.
    /// Each subtree stays together. The active popup stays above its siblings.
    pub fn set_z_index(&mut self, h: Handle, value: i32) -> Result<(), Error> {
        self.set_positioned_z_index(h, Some(value))
    }
    /// Set a stacking level, distinguishing an automatic level from explicit zero.
    /// `Some` keeps the subtree together as in [Scene::set_z_index]. With `None`,
    /// [positioned](Scene::set_positioned_paint) subtrees paint after ordinary
    /// auto-level content in their group. Positive pointer-excluded leaf
    /// decorations may paint with the nearest enclosing stack's positive children.
    /// Set this on each passing ancestor. Clipping, transforms, opacity groups,
    /// effects, fixed tables and overlay roots retain local order. Tab and hit
    /// eligibility are unchanged. Nodes default to an independent zero level.
    pub fn set_positioned_z_index(&mut self, h: Handle, level: Option<i32>) -> Result<(), Error> {
        let value = level.unwrap_or(0);
        self.check(h)?;
        let parent = self.layout.parent(h.1).ok_or(Error::Invalid)?;
        let n = self.nodes.get_mut(&h.1).unwrap();
        let old = n.z_index;
        if old == value && n.stacking_auto == level.is_none() {
            return Ok(());
        }
        n.stacking_auto = level.is_none();
        n.z_index = value;
        for area in [n.draw.map(|d| d.clip), n.shadow_clip]
            .into_iter()
            .flatten()
        {
            self.damage.invalidate(area);
        }
        self.invalidate_overflow(h);
        let p = self.nodes.get_mut(&parent).unwrap();
        p.ordered_children = p.ordered_children - usize::from(old != 0) + usize::from(value != 0);
        self.dirty.invalidate();
        Ok(())
    }
    /// Paint a zero-offset, zero-blur inset shadow above the panel background
    /// and below descendants. The spread is in logical pixels. None or zero clears it.
    pub fn set_inset_shadow(&mut self, h: Handle, value: Option<(f32, Ink)>) -> Result<(), Error> {
        self.set_inset_shadows(h, value.as_slice())
    }
    /// Replace zero-offset, zero-blur inset shadows in CSS order (first on top).
    /// Each spread is measured from the padding edge in logical pixels.
    /// Zero spreads are skipped. An empty slice clears all layers.
    pub fn set_inset_shadows(&mut self, h: Handle, layers: &[(f32, Ink)]) -> Result<(), Error> {
        self.check(h)?;
        if layers
            .iter()
            .any(|(spread, _)| !spread.is_finite() || *spread < 0.)
        {
            return Err(Error::Invalid);
        }
        let visible = layers
            .iter()
            .filter(|(s, _)| *s > 0.)
            .map(|&(spread, color)| Shadow {
                spread,
                color,
                ..Default::default()
            });
        if self.nodes[&h.1]
            .inset_shadows
            .iter()
            .copied()
            .ne(visible.clone())
        {
            self.update_face(h, |n| n.inset_shadows = visible.collect());
        }
        Ok(())
    }
    /// Inner shadows in front-to-back order. Blur is twice the Gaussian sigma.
    pub fn set_inset_shadow_layers(&mut self, h: Handle, layers: &[Shadow]) -> Result<(), Error> {
        self.check(h)?;
        if layers.iter().any(|s| !s.valid()) {
            return Err(Error::Invalid);
        }
        let n = self.nodes.get_mut(&h.1).unwrap();
        if n.inset_shadows.as_ref() != layers {
            self.update_face(h, |n| n.inset_shadows = layers.into());
        }
        Ok(())
    }
    /// Clip a solid panel or label background to a layout box, preserving its border.
    pub fn set_background_clip(&mut self, h: Handle, value: BackgroundClip) -> Result<(), Error> {
        self.check(h)?;
        let node = self.nodes.get_mut(&h.1).unwrap();
        if node.background_clip != value {
            node.background_clip = value;
            self.invalidate_style(h);
        }
        Ok(())
    }
    /// Set the line pattern on a uniform border without modifying the outline.
    pub fn set_border_pattern(&mut self, h: Handle, pattern: OutlinePattern) -> Result<(), Error> {
        self.check(h)?;
        let node = self.nodes.get_mut(&h.1).unwrap();
        if node.border_pattern != pattern {
            node.border_pattern = pattern;
            self.invalidate_style(h);
        }
        Ok(())
    }
    /// Position a non-repeating background relative to the padding box.
    /// The tile is clipped to the outer rounded border and painted below it.
    pub fn set_background_image(
        &mut self,
        h: Handle,
        image: Option<Image>,
        fit: ImageFit,
        position: [f32; 2],
    ) -> Result<(), Error> {
        self.check(h)?;
        if !position.iter().all(|x| x.is_finite()) {
            return Err(Error::Invalid);
        }
        let node = self.nodes.get_mut(&h.1).unwrap();
        let next = image.map(|image| (image, fit, position));
        if node.background_image.as_deref() != next.as_ref() {
            node.background_image = next.map(Box::new);
            self.invalidate_style(h);
        }
        Ok(())
    }
    /// Set the pattern independently of outline width, offset and ink.
    pub fn set_outline_pattern(&mut self, h: Handle, pattern: OutlinePattern) -> Result<(), Error> {
        self.check(h)?;
        let n = self.nodes.get_mut(&h.1).unwrap();
        if n.outline_pattern != pattern {
            n.outline_pattern = pattern;
            self.invalidate_layers();
        }
        Ok(())
    }
    /// Set the signed logical gap between a border and its outer outline.
    /// Negative offsets move the stroke inside. Layout and hit areas stay fixed.
    pub fn set_outline_offset(&mut self, h: Handle, offset: f32) -> Result<(), Error> {
        self.check(h)?;
        if !offset.is_finite() {
            return Err(Error::Invalid);
        }
        let n = self.nodes.get_mut(&h.1).unwrap();
        if n.outline_offset != offset {
            n.outline_offset = offset;
            if n.outer_outline.is_some() {
                self.invalidate_style(h);
            }
        }
        Ok(())
    }
    /// Set uniform text shaping options. The default restores font defaults.
    pub fn set_typography(&mut self, h: Handle, value: Typography) -> Result<(), Error> {
        self.check(h)?;
        Self::validate_type(&value)?;
        self.update_shaping(h, |s| s.typography = value)
    }
    /// Fully resolved shaping properties per source run, including empty runs.
    /// Empty input restores paragraph defaults.
    pub fn set_run_typography(&mut self, h: Handle, values: Vec<Typography>) -> Result<(), Error> {
        self.check(h)?;
        if !values.is_empty() && self.nodes[&h.1].runs.len() != values.len() {
            return Err(Error::Invalid);
        }
        for v in &values {
            Self::validate_type(v)?;
        }
        self.update_shaping(h, |s| s.per_run = values)
    }
    fn validate_type(value: &Typography) -> Result<(), Error> {
        let valid = |tag: &[u8; 4]| tag.iter().all(|b| (32..=126).contains(b));
        if !value.letter_spacing.is_finite()
            || value.features.iter().any(|(t, _)| !valid(t))
            || value
                .variations
                .iter()
                .any(|(t, v)| !valid(t) || !v.is_finite())
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
    /// Set preserved tab stops. None restores the font engine default.
    pub fn set_tab_size(&mut self, h: Handle, value: Option<TabSize>) -> Result<(), Error> {
        if let Some(TabSize::Spaces(v) | TabSize::Length(v)) = value
            && (!v.is_finite() || v < 0.)
        {
            return Err(Error::Invalid);
        }
        self.update_shaping(h, |s| s.tab = value)
    }
    /// Style existing run underlines. None follows each run's foreground.
    pub fn set_underline_style(
        &mut self,
        h: Handle,
        style: UnderlineStyle,
        color: Option<Ink>,
    ) -> Result<(), Error> {
        self.update_shaping(h, |s| {
            s.underline_style = style;
            s.underline_color = color;
        })
    }
    /// Offset existing run underlines below the baseline in logical pixels.
    pub fn set_underline_offset(&mut self, h: Handle, value: Option<f32>) -> Result<(), Error> {
        if value.is_some_and(|v| !v.is_finite()) {
            return Err(Error::Invalid);
        }
        self.update_shaping(h, |s| s.underline = value)
    }
    /// Label shadows in front-to-back order. Spread must be zero.
    pub fn set_text_shadows(&mut self, h: Handle, shadows: &[Shadow]) -> Result<(), Error> {
        self.check(h)?;
        if shadows.iter().any(|s| !s.valid() || s.spread != 0.) {
            return Err(Error::Invalid);
        }
        if self.nodes[&h.1].text_shadows.as_deref().unwrap_or_default() != shadows {
            self.invalidate_paint(h);
            self.nodes.get_mut(&h.1).unwrap().text_shadows =
                (!shadows.is_empty()).then(|| shadows.into());
        }
        Ok(())
    }
    pub(super) fn update_shaping(
        &mut self,
        h: Handle,
        f: impl FnOnce(&mut Shaping),
    ) -> Result<(), Error> {
        self.check(h)?;
        let mut next = self.nodes[&h.1]
            .typography
            .as_deref()
            .cloned()
            .unwrap_or_default();
        f(&mut next);
        let value = (next != Shaping::default()).then(|| std::rc::Rc::new(next));
        if self.nodes[&h.1].typography != value {
            self.invalidate_style(h);
            let n = self.nodes.get_mut(&h.1).unwrap();
            n.typography = value;
            n.intrinsic = crate::ui::Intrinsic::Empty;
            n.flow = None;
            if let Some(slot) = &n.grid_box {
                slot.label.borrow_mut().take();
            }
            self.layout.mark_dirty(h.1).unwrap();
        }
        Ok(())
    }
    /// Draw a solid outline immediately outside the border box, above descendants.
    /// Replaces any automatic outline. None or zero clears it.
    /// The logical width does not affect layout or hit testing.
    pub fn set_outer_outline(&mut self, h: Handle, value: Option<(f32, Ink)>) -> Result<(), Error> {
        self.check(h)?;
        if value.is_some_and(|(w, _)| !w.is_finite() || w < 0.) {
            return Err(Error::Invalid);
        }
        self.update_outer_outline(h, value.filter(|(w, _)| *w > 0.), false);
        Ok(())
    }

    /// Set the automatic two-tone outline after style resolution, replacing
    /// any outer outline. The caller chooses when it applies and supplies the
    /// foreground ink. None clears it. Its offset is independent of focus,
    /// layout and hit testing. For keyboard-only behavior use [Self::set_web_focus_ring].
    pub fn set_automatic_outline(&mut self, h: Handle, ink: Option<Ink>) -> Result<(), Error> {
        self.check(h)?;
        self.update_outer_outline(h, ink.map(|c| (2., c)), ink.is_some());
        Ok(())
    }

    fn update_outer_outline(&mut self, h: Handle, value: Option<(f32, Ink)>, automatic: bool) {
        let n = self.nodes.get_mut(&h.1).unwrap();
        if n.outer_outline != value || n.automatic_outline != automatic {
            n.outer_outline = value;
            n.automatic_outline = automatic;
            self.invalidate_style(h);
        }
    }
    pub(super) fn native_focus(&self, h: Handle) -> bool {
        let n = &self.nodes[&h.1];
        n.native
            && n.inset_outline.is_none()
            && n.outer_outline.is_none()
            && self.draws_focus_ring(h)
            && matches!(
                self.semantics(h),
                Some((_, Role::Checkbox(_) | Role::CheckboxMixed | Role::Radio(_)))
            )
    }
    pub(super) fn outer_outline(&self, h: Handle, area: Rect) -> Option<OuterOutline> {
        let n = &self.nodes[&h.1];
        if self.native_focus(h) {
            let [l, t, r, b] = n.native_edges(self.scale);
            let pad = FOCUS_EXTENT * self.scale;
            let radius = if matches!(self.semantics(h), Some((_, Role::Radio(_)))) {
                (r - l).min(b - t) * 0.5 + pad
            } else {
                pad
            };
            // Keep a valid inner curve even if a custom size collapses
            // one of the control axes at fractional device scale.
            let edges = [l - pad, t - pad, r + pad, b + pad];
            let width = (FOCUS_WIDTH * self.scale).min(((r - l).min(b - t) * 0.5 + pad).max(0.));
            return Some(OuterOutline {
                clip: n.shadow_clip?.intersection(area)?,
                ink: Ink::Rgb(if self.appearance == Appearance::Dark {
                    0xffffff
                } else {
                    0x101010
                }),
                width,
                edges,
                radii: paint::normalize_corners(edges, [radius; 4]),
            });
        }
        let (width, ink) = n.outer_outline?;
        let clip = n.shadow_clip?.intersection(area)?;
        let w = width * self.scale;
        let inner = n.paint_edges();
        let [l, t, r, b] = inner;
        let corners = match n.visual {
            Visual::Panel(_, radius) if n.decoration.radii == [0.; 4] => [radius; 4],
            _ => n.decoration.radii,
        };
        let radii = paint::normalize_corners(inner, corners.map(|v| v * self.scale));
        let half = (r - l).min(b - t) * 0.5;
        let extent = (n.outline_offset * self.scale).max(-half) + w;
        let edges = [l - extent, t - extent, r + extent, b + extent];
        Some(OuterOutline {
            clip,
            ink,
            width: w,
            edges,
            radii: paint::normalize_corners(
                edges,
                radii.map(|v| if v > 0. { (v + extent).max(0.) } else { 0. }),
            ),
        })
    }
    /// Paint a solid outline inward from the outer edge, above descendants.
    /// Width is logical. None or zero restores the normal focus ring policy.
    pub fn set_inset_outline(&mut self, h: Handle, value: Option<(f32, Ink)>) -> Result<(), Error> {
        self.check(h)?;
        if value.is_some_and(|(w, _)| !w.is_finite() || w < 0.) {
            return Err(Error::Invalid);
        }
        let value = value.filter(|(w, _)| *w > 0.);
        let n = self.nodes.get_mut(&h.1).unwrap();
        if n.inset_outline != value {
            n.inset_outline = value;
            self.invalidate_control(Some(h));
        }
        Ok(())
    }
    pub(super) fn inset_outline(&self, h: Handle) -> Option<(f32, Ink, [f32; 4])> {
        let n = &self.nodes[&h.1];
        let (w, ink) = n.inset_outline?;
        let radii = match n.visual {
            Visual::Panel(_, radius) if n.decoration.radii == [0.; 4] => [radius; 4],
            _ => n.decoration.radii,
        };
        Some((w * self.scale, ink, radii.map(|r| r * self.scale)))
    }
    /// Allow descendants to extend outside each axis. Explicit rounded masks still clip both.
    pub fn set_overflow_visible(&mut self, h: Handle, x: bool, y: bool) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].visible_axes != [x, y] {
            self.nodes.get_mut(&h.1).unwrap().visible_axes = [x, y];
            self.invalidate_style(h);
        }
        Ok(())
    }
    /// Override the panel stroke in top, right, bottom, left order.
    pub fn set_border_colors(&mut self, h: Handle, colors: Option<[Ink; 4]>) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].border_colors != colors {
            self.update_face(h, |n| n.border_colors = colors);
        }
        Ok(())
    }
    /// Outer shadows in front-to-back order. An empty slice restores the decoration shadow.
    pub fn set_box_shadows(&mut self, h: Handle, shadows: &[Shadow]) -> Result<(), Error> {
        self.check(h)?;
        if shadows.iter().any(|s| !s.valid()) {
            return Err(Error::Invalid);
        }
        if self.nodes[&h.1].shadows.as_ref() != shadows {
            self.invalidate_style(h);
            self.nodes.get_mut(&h.1).unwrap().shadows = shadows.into();
        }
        Ok(())
    }
    /// Paint matching opaque panel borders as a separate stroke, retaining
    /// the fill's centerline coverage. Defaults to a shared silhouette.
    pub fn set_separate_border_paint(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].separate_border_paint != enabled {
            self.invalidate_paint(h);
            self.nodes.get_mut(&h.1).unwrap().separate_border_paint = enabled;
        }
        Ok(())
    }
    /// Mark a positioned paint group independently of layout positioning.
    /// On Windows, transparent foreground groups above animated transforms
    /// use grayscale text coverage. Static content defaults to false.
    pub fn set_positioned_paint(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        let n = self.nodes.get_mut(&h.1).unwrap();
        if n.positioned_paint != enabled {
            n.positioned_paint = enabled;
            if n.stacking_auto || n.z_index > 0 && n.pointer_excluded {
                self.dirty.invalidate();
            }
            self.invalidate_paint(h);
        }
        Ok(())
    }
    /// Mark this subtree as intended for independent compositing.
    /// On Windows this favors grayscale text unless the paint group can
    /// establish an opaque backing. No offscreen surface is forced.
    /// Other platforms validate the handle without changing rasterization.
    pub fn set_compositing_hint(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        #[cfg(windows)]
        {
            let changed = if enabled {
                self.compositing_hints.insert(h)
            } else {
                self.compositing_hints.remove(&h)
            };
            if changed {
                if self.nodes[&h.1].stacking_auto {
                    self.dirty.invalidate();
                }
                self.invalidate_paint(h);
            }
        }
        #[cfg(not(windows))]
        let _ = enabled;
        Ok(())
    }
    /// Change panel decoration without changing layout.
    pub fn set_decoration(&mut self, h: Handle, value: Decoration) -> Result<(), Error> {
        self.check(h)?;
        if value.radii.iter().any(|r| !r.is_finite() || *r < 0.)
            || value.shadow.is_some_and(|s| !s.valid())
        {
            return Err(Error::Invalid);
        }
        let previous = &self.nodes[&h.1].decoration;
        if previous != &value {
            if previous.shadow == value.shadow && previous.radii == value.radii {
                self.update_face(h, |n| n.decoration = value);
            } else {
                self.invalidate_style(h);
                self.nodes.get_mut(&h.1).unwrap().decoration = value;
            }
        }
        Ok(())
    }
    /// Opt a label into zero intrinsic size for the empty string. Disabled by
    /// default. Explicit box constraints, text metrics, editors, prefixes and
    /// inline formatting keep their own sizing. A single empty style run is
    /// allowed. Only opt in standalone labels, not flattened nested spans or
    /// explicit breaks. The setting survives text updates.
    pub fn set_empty_text_collapse(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].collapse_empty_text != enabled {
            self.invalidate_style(h);
            self.nodes.get_mut(&h.1).unwrap().collapse_empty_text = enabled;
            self.layout.mark_dirty(h.1).unwrap();
        }
        Ok(())
    }
    /// Set text shaping and layout inputs.
    pub fn set_text_style(&mut self, h: Handle, value: TextStyle) -> Result<(), Error> {
        self.check(h)?;
        if value.wrap && value.ellipsis
            || value.line_height.is_some_and(|v| !v.is_finite() || v < 0.)
        {
            return Err(Error::Invalid);
        }
        if self.nodes[&h.1].text_style != value {
            self.invalidate_style(h);
            let n = self.nodes.get_mut(&h.1).unwrap();
            n.intrinsic = crate::ui::Intrinsic::Empty;
            if value.wrap || n.prefix.is_some() {
                self.wrapped.insert(h.1);
            } else {
                self.wrapped.remove(&h.1);
            }
            n.flow = None;
            n.text_style = value;
            #[cfg(feature = "text-input")]
            if let Some(e) = &mut n.editor {
                e.stops.clear();
            }
            self.layout.mark_dirty(h.1).unwrap();
        }
        Ok(())
    }
    /// Toggle interaction without deleting semantics.
    pub fn set_disabled(&mut self, h: Handle, disabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].disabled != disabled {
            self.nodes.get_mut(&h.1).unwrap().disabled = disabled;
            if disabled {
                self.blur_on_disable(h);
            }
            let node = self.nodes.get_mut(&h.1).unwrap();
            if node.themed_button {
                node.clear_layer();
            }
            if node.native || node.themed_button {
                self.invalidate_control(Some(h));
            }
            self.reconcile();
        }
        Ok(())
    }
    /// Opaque RGB behind the root box for the current appearance.
    pub fn viewport_background(&self) -> u32 {
        self.viewport_background[usize::from(self.appearance == Appearance::Dark)]
    }
    /// Supply light and dark RGB clear colors. Both default to white.
    /// Pass the same color twice for an appearance-independent background.
    pub fn set_viewport_background(&mut self, light: u32, dark: u32) {
        let old = self.viewport_background();
        self.viewport_background = [light & 0xffffff, dark & 0xffffff];
        self.refresh_viewport_background(old);
    }
    fn refresh_viewport_background(&mut self, old: u32) {
        if self.viewport_background() != old {
            // Cached underlays include the previous clear color.
            self.retained = Default::default();
            self.invalidate_layers();
        }
    }
    /// Current platform hint.
    pub fn appearance(&self) -> Appearance {
        self.appearance
    }
    /// Inject a platform appearance event.
    pub fn set_appearance(&mut self, value: Appearance) {
        if self.appearance != value {
            let old = self.viewport_background();
            self.appearance = value;
            self.refresh_viewport_background(old);
            for h in self.input.native_controls.clone() {
                self.invalidate_control(Some(h));
            }
        }
    }
}

pub(super) struct OuterOutline {
    pub clip: Rect,
    pub ink: Ink,
    pub width: f32,
    pub edges: [f32; 4],
    pub radii: [f32; 4],
}

#[cfg(test)]
mod paragraph_contract {
    use super::*;

    #[test]
    fn defaults_keep_existing_line_break_behavior() {
        let style = ParagraphStyle::default();
        assert_eq!(style.word_break, WordBreak::Normal);
        assert_eq!(style.line_break, LineBreak::Strict);
        assert_eq!(style.overflow_wrap, OverflowWrap::Normal);
    }

    #[test]
    fn locale_for_shaping_is_canonical_and_bounded() {
        let language = Language::parse("ZH_hAnt_tw-u-nu-hanidec-x-A").unwrap();
        assert_eq!(language.as_str(), "zh-Hant-TW");
        assert_eq!(language.language(), "zh");
        assert_eq!(language.script(), Some("Hant"));
        assert_eq!(language.region(), Some("TW"));
        assert_eq!(Language::parse("und").unwrap(), Language::UND);
        assert_eq!(
            Language::parse("und-Latn-419").unwrap().as_str().len(),
            Language::MAX_LEN
        );
        assert_eq!(Language::parse("es_419").unwrap().region(), Some("419"));
        assert_eq!(Language::parse("en_Latn").unwrap().region(), None);
        let (prefix, variant) = Language::parse_prefix("de-CH-1901").unwrap();
        assert_eq!(prefix.script(), None);
        assert_eq!(prefix.as_str(), "de-CH");
        assert_eq!(variant, "1901");
        assert_eq!(Language::parse("de-CH-1901").unwrap(), prefix);
    }

    #[test]
    fn reject_invalid_shaping_locales_and_incomplete_extensions() {
        for tag in [
            "",
            "a",
            "中",
            "en-L4tn",
            "en-US-GB",
            "zh-cmn",
            "en-12",
            "en-u",
            "en-x",
            "en-u-x-fr",
            "en-Latn-419-Latn",
            "en-u-ca-!",
            "en-u-123456789",
            "zh-Hans-CN-\0",
        ] {
            assert!(Language::parse(tag).is_err(), "{tag:?}");
        }
    }
}
