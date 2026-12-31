use super::*;
use std::collections::VecDeque;
/// Integration protocol revision, independent of the Cargo package version.
pub const CONTRACT_VERSION: u16 = 1;
/// Available capabilities and their individual schema revisions.
pub const CAPABILITIES: &[(&str, u16)] = &[
    ("scene", 1),
    ("scene-capacity", 1),
    ("viewport-background", 1),
    ("device-pixel-grid", 1),
    ("page-pixel-grid", 1),
    #[cfg(feature = "skia-renderer")]
    ("skia-renderer", 3),
    #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
    ("inspector-live", 1),
    #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
    ("inspector-depth", 1),
    #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
    ("inspector-provider", 1),
    #[cfg(feature = "inspector")]
    ("inspector", 1),
    #[cfg(feature = "authoring")]
    ("authoring", 1),
    #[cfg(feature = "animation")]
    ("animation", 1),
    #[cfg(feature = "apng")]
    ("apng", 1),
    #[cfg(feature = "avif")]
    ("avif", 1),
    #[cfg(feature = "media")]
    ("media", 1),
    ("scroll-motion", 1),
    ("touch-arena", 1),
    ("timeline", 1),
    ("layer-style", 1),
    ("virtual-cells", 1),
    ("text-boxes", 1),
    #[cfg(feature = "window")]
    ("dynamic-windows", 1),
    #[cfg(feature = "window")]
    ("desktop-events", 1),
    #[cfg(feature = "clipboard")]
    ("system-clipboard", 1),
    #[cfg(feature = "clipboard-files")]
    ("clipboard-files", 1),
    #[cfg(feature = "clipboard-image")]
    ("clipboard-image", 1),
    #[cfg(feature = "accessibility")]
    ("native-accessibility", 1),
    #[cfg(feature = "svg")]
    ("image-svg", 1),
    #[cfg(feature = "svg")]
    ("web-svg", 1),
    #[cfg(feature = "png")]
    ("image-png", 1),
    #[cfg(feature = "jpeg")]
    ("image-jpeg", 1),
    #[cfg(feature = "webp")]
    ("image-webp", 1),
    ("input-devices", 1),
    ("listener-lifecycle", 1),
    ("drag-transfer", 1),
    ("text-selection", 1),
    ("auto-scroll", 1),
    ("accessible-ranges", 2),
    ("vector", 2),
    ("drawing", 4),
    ("canvas2d", 6),
    ("canvas-rect-runs", 1),
    ("canvas-affine-array", 1),
    ("path-submission", 2),
    ("affine-matrix", 1),
    ("region-export", 1),
    ("virtual-grid", 1),
    ("surface-layout", 1),
    ("surface-bitmap", 1),
    ("surface-diagnostics", 1),
    #[cfg(all(windows, feature = "window"))]
    ("surface-hwnd", 1),
    ("anchored-overlay", 1),
    ("nested-overlays", 1),
    ("field-description", 1),
    ("accessibility-hidden", 1),
    ("menu-roles", 1),
    ("disclosure", 1),
    ("height-transition", 1),
    ("motion-tracks", 1),
    ("motion-translate3d-zero", 1),
    ("motion-finish", 1),
    ("box-shadows", 1),
    ("text-metrics", 1),
    ("fractional-advances", 1),
    ("tab-stop", 1),
    ("tab-boundary", 1),
    ("outline-offset", 1),
    ("typography", 1),
    ("composite-roles", 1),
    ("multiline", 1),
    #[cfg(feature = "text-input")]
    ("editor-resize", 1),
    ("password", 1),
    ("text-runs", 1),
    ("form-indicators", 1),
    ("document-roles", 1),
    ("scroll-xy", 1),
    ("scene-collection", 1),
    ("layout-axes", 1),
    ("label-target", 1),
    ("visible-overflow", 1),
    ("border-colors", 1),
    ("text-baselines", 1),
    ("block-flow", 1),
    ("float-text", 1),
    ("flex-balance", 1),
    ("keyed-list", 1),
    ("list-navigation", 1),
    ("keyed-patches", 1),
    ("resource-budgets", 2),
    ("row-transactions", 1),
    ("lazy-rows", 1),
    ("raw-input", 1),
    ("activation-preview", 1),
    ("clipboard-preview", 1),
    ("node-parent", 1),
    ("element-behavior", 1),
    ("popup-events", 1),
    ("drag-events", 1),
    ("drag-effects", 1),
    ("drag-empty", 1),
    ("selection-events", 1),
    ("document-text", 1),
    #[cfg(feature = "text-input")]
    ("edit-preview", 1),
    ("motion-events", 1),
    ("click-settings", 1),
    ("activation-modifiers", 1),
    ("physical-key-listener", 1),
    ("clip-bounds", 1),
    ("empty-clip", 1),
    ("clip-inset", 1),
    ("background-color-clip", 1),
    ("scroll-height", 1),
    ("layout-boxes", 1),
    ("web-box-sizes", 1),
    ("intersection-geometry", 1),
    ("element-blur", 1),
    ("scroll-chain-axes", 1),
    ("visibility", 1),
    ("inline-context", 1),
    ("inline-text-box", 1),
    ("inline-middle", 1),
    ("gpu-effects", 1),
    ("gpu-startup", 2),
    #[cfg(all(
        feature = "vulkan",
        any(windows, target_os = "linux", target_os = "macos")
    ))]
    ("skia-gpu", 1),
    ("skia-paragraph", 1),
    ("layer-effects", 1),
    ("top-layer", 1),
    ("display-contents", 1),
    ("size-containment", 1),
    ("paragraph-style", 1),
    ("run-styles", 1),
    #[cfg(feature = "text-input")]
    ("editor-typography", 1),
    ("text-background", 1),
    ("event-coordinates", 1),
    ("drag-source-modifiers", 1),
    ("file-picker", 1),
    ("slider", 1),
    ("text-effects", 1),
    ("system-environment", 1),
    ("pointer-events", 1),
    ("pointer-group-gestures", 1),
    ("pointer-group-drag", 1),
    ("overlay-point", 1),
    ("overlay-physical-placement", 1),
    ("overlay-candidates", 1),
    ("overlay-geometry", 1),
    ("scroll-events", 1),
    ("frame-callbacks", 1),
    ("overlay-stack", 1),
    ("gestures", 1),
    ("canvas", 1),
    ("image-cache", 1),
    ("image-cache-lookup", 1),
    ("image-layout", 1),
    ("easing", 1),
    ("semantics", 1),
    ("native-style", 1),
    ("stacking", 1),
    ("positioned-stacking", 1),
    ("navigation-order", 1),
    ("web-focus-ring", 1),
    ("automatic-outline", 1),
    ("composition", 1),
    #[cfg(feature = "window")]
    ("frame-hook", 1),
    #[cfg(feature = "window")]
    ("frame-pixels", 1),
    ("layout", 1),
    ("paint", 1),
    ("batch", 1),
    ("input", 1),
    #[cfg(feature = "text-input")]
    ("editor", 1),
    #[cfg(feature = "text-input")]
    ("text-input", 1),
    #[cfg(feature = "text-input")]
    ("editor-selectable", 1),
    #[cfg(feature = "large-editor")]
    ("editor-window", 1),
    ("field-state", 1),
    ("scroll", 1),
    ("popup", 1),
    ("clock", 1),
    ("trace", 1),
    #[cfg(feature = "window")]
    ("desktop", 1),
    #[cfg(feature = "window")]
    ("windows", 1),
];
/// Successful writes and routed events. No text contents are recorded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A new handle became live.
    Mount(Handle),
    /// A handle was retired.
    Dispose(Handle),
    /// The caller wrote the layout slot.
    Layout(Handle),
    /// The caller wrote the visual slot.
    Visual(Handle),
    /// A new RGB accent took effect.
    Accent(u32),
    /// Control metadata was registered or replaced.
    Semantics(Handle),
    /// A field was initialized by the caller.
    SetText(Handle),
    /// An editing command changed the committed value.
    Edited(Handle),
    /// A vertical viewport moved to a logical offset.
    Scroll(Handle, f64),
    /// An input entered the router.
    Input(Input),
    /// Focus changed, including focus recovery after disposal.
    Focus(Option<Handle>),
    /// The router emitted an activation.
    Activate(Handle),
    /// A render completed with physical damage.
    Frame(Rect),
}
/// Ordered event record. A sequence gap indicates dropped records.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Record {
    /// Monotonic within a trace session, starting at one.
    pub sequence: u64,
    /// Routed event or write.
    pub event: Event,
}
#[derive(Default)]
pub(super) struct Trace {
    capacity: usize,
    seq: u64,
    records: VecDeque<Record>,
}
/// Read-only state of a visible node, in paint order.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// Geometry in physical pixels.
    pub draw: Draw,
    /// Control name and role if registered.
    pub control: Option<(String, Role)>,
    /// Active descendant of a composite widget.
    pub active_descendant: Option<Handle>,
    /// Explicit aria-multiselectable state, including false.
    pub aria_multiselectable: Option<bool>,
    /// Author-facing tree level, position and sibling count.
    pub tree_position: (Option<usize>, Option<usize>, Option<i32>),
    /// Explicit tree item checked state.
    pub aria_checked: Option<AriaChecked>,
    /// Explicit row, grid cell or tree item selection.
    pub aria_selected: Option<bool>,
    /// Explicit busy state, if supplied.
    pub busy: Option<bool>,
    /// Completion mode of an editable combo box.
    pub aria_autocomplete: Option<AriaAutoComplete>,
    /// Sorting metadata for a row or column header.
    pub aria_sort: Option<AriaSort>,
    /// Expanded state, when applicable.
    pub expanded: Option<bool>,
    /// Current-item state, if specified.
    pub aria_current: Option<super::AriaCurrent>,
    /// Explicit dialog modality.
    pub aria_modal: Option<bool>,
    /// Controlled node in the same scene.
    pub controls: Option<Handle>,
    /// Indicates a menu trigger.
    pub has_popup: bool,
    /// Whether the field requires a value.
    pub required: bool,
    /// Supplementary help text.
    pub description: Option<String>,
    /// Accessible value or committed editor text, excluding composition.
    pub value: Option<String>,
    /// Optional numeric metadata of a spin button.
    pub spin_value: Option<super::SpinValue>,
    /// Hint text, independent of the accessible value.
    pub placeholder: Option<String>,
    /// Text is selectable but user edits are blocked.
    pub read_only: bool,
    /// Host-supplied validation state.
    pub invalid: bool,
    /// Logical scroll offset and maximum.
    pub scroll: Option<(f64, f64)>,
}
/// Owned snapshot of a flushed scene. Includes field values.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    /// Schema revision.
    pub version: u16,
    /// Physical width and height.
    pub size: [u32; 2],
    /// Physical pixels per logical pixel.
    pub scale: f32,
    /// Theme accent.
    pub accent: u32,
    /// Keyboard focus.
    pub focus: Option<Handle>,
    /// Pointer capture.
    pub capture: Option<Handle>,
    /// Active modal overlay.
    pub popup: Option<Handle>,
    /// Visible primitives.
    pub views: Vec<View>,
}
impl Scene {
    /// Reset the trace and keep at most the newest limit records. Zero disables tracing.
    pub fn trace(&mut self, limit: usize) {
        self.trace = Trace {
            capacity: limit,
            ..Default::default()
        };
    }
    /// Iterate retained events without consuming them.
    pub fn records(&self) -> impl Iterator<Item = &Record> {
        self.trace.records.iter()
    }
    /// Consume all retained events without resetting the sequence.
    pub fn drain_records(&mut self) -> impl Iterator<Item = Record> + '_ {
        self.trace.records.drain(..)
    }
    pub(super) fn record(&mut self, event: Event) {
        #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
        self.live_event(|seq| {
            super::inspector::record(&Record {
                sequence: seq,
                event,
            })
        });
        let t = &mut self.trace;
        if t.capacity == 0 {
            return;
        }
        if t.records.len() == t.capacity {
            t.records.pop_front();
        }
        t.seq += 1;
        t.records.push_back(Record {
            sequence: t.seq,
            event,
        });
    }
    #[cfg(feature = "text-input")]
    pub(super) fn tracing(&self) -> bool {
        #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
        if self.live_active() {
            return true;
        }
        self.trace.capacity != 0
    }
    // A paint-only change (e.g. selection within a focused grid) can leave
    // layout, hover and capture unchanged but still require a window redraw.
    pub(crate) fn redraw_pending(&self) -> bool {
        self.dirty.pending() || self.damage.pending().is_some()
    }

    /// Read visible state after render. Returns None while geometry or paint is pending.
    pub fn snapshot(&self) -> Option<Snapshot> {
        if self.redraw_pending() {
            return None;
        }
        Some(Snapshot {
            version: CONTRACT_VERSION,
            size: [self.width, self.height],
            scale: self.scale,
            accent: self.accent,
            focus: self.focused(),
            capture: self.captured(),
            popup: self.active_popup(),
            views: self
                .list
                .iter()
                .map(|&draw| View {
                    draw,
                    control: self
                        .semantics(draw.node)
                        .map(|(n, r)| (n.to_owned(), r.clone())),
                    active_descendant: self.active_descendant(draw.node),
                    tree_position: self.tree_position(draw.node),
                    aria_checked: self.aria_checked(draw.node),
                    aria_selected: self.aria_selected(draw.node),
                    aria_multiselectable: self.aria_multiselectable(draw.node),
                    busy: self.busy(draw.node),
                    aria_autocomplete: self.aria_autocomplete(draw.node),
                    aria_sort: self.aria_sort(draw.node),
                    expanded: self.expanded(draw.node),
                    aria_current: self.aria_current(draw.node),
                    aria_modal: self.aria_modal(draw.node),
                    controls: self.controls(draw.node),
                    has_popup: self.has_popup(draw.node),
                    required: self.required(draw.node),
                    description: self.accessible_description(draw.node).map(str::to_owned),
                    value: self.accessible_value(draw.node).map(str::to_owned),
                    spin_value: self.spin_value(draw.node).cloned(),
                    #[cfg(feature = "text-input")]
                    placeholder: self
                        .editor(draw.node)
                        .and_then(Editor::placeholder)
                        .map(str::to_owned),
                    #[cfg(feature = "text-input")]
                    read_only: self.editor(draw.node).is_some_and(Editor::is_read_only),
                    #[cfg(not(feature = "text-input"))]
                    placeholder: None,
                    #[cfg(not(feature = "text-input"))]
                    read_only: false,
                    invalid: self.is_invalid(draw.node),
                    scroll: self.scroll_range(draw.node),
                })
                .collect(),
        })
    }
}
