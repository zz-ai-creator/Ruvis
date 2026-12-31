use super::*;

#[derive(Clone, Copy)]
enum TabOrigin {
    End,
    Before(Handle),
    After(Handle),
    Disabled(Handle),
}

/// Completion behavior advertised by an editable combo box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AriaAutoComplete {
    /// Explicitly no completion.
    None,
    /// Suggestions appear inline.
    Inline,
    /// Suggestions appear in a separate list.
    List,
    /// Both inline and list suggestions.
    Both,
}

/// Explicit ARIA checked state, independent of selection and activation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AriaChecked {
    /// Unchecked.
    False,
    /// Checked.
    True,
    /// Partially checked.
    Mixed,
}

type TreePosition = (Option<usize>, Option<usize>, Option<i32>);

/// Explicit sorting metadata on a row or column header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AriaSort {
    /// Explicitly unsorted. An omitted attribute is represented by Option::None.
    None,
    /// Increasing order.
    Ascending,
    /// Decreasing order.
    Descending,
    /// An ordering other than ascending or descending.
    Other,
}

/// Semantics for a scene node. Applications own the checked state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Role {
    /// Keyboard-scrollable viewport.
    ScrollArea,
    /// Static table with logical [row count, column count].
    Table([usize; 2]),
    /// Interactive grid with logical [row count, column count].
    Grid([usize; 2]),
    /// Zero-based logical row.
    Row(usize),
    /// Data cell.
    Cell(GridCell),
    /// Native button with grid cell coordinates and author-managed selection.
    GridCellButton(GridCell),
    /// Semantic grouping of rows within a grid.
    RowGroup,
    /// Grid cell without button activation or an implied selection state.
    GridCell(GridRange),
    /// Column header in a grid without an implied selection state.
    GridColumnHeader(GridRange),
    /// Row header.
    RowHeader(GridCell),
    /// Column header.
    ColumnHeader(GridCell),
    /// Editable text field or area.
    TextInput,
    /// Single-line search editor. Search commands are handled by the host.
    SearchBox,
    /// A single-line editor with an application-managed popup.
    EditableComboBox,
    /// A single-line numeric editor with application-defined stepping.
    SpinButton,
    /// A focusable range with host-controlled value and presentation.
    Slider,
    /// A document heading with a level from one through six.
    Heading(u8),
    /// A navigation action. The host owns the destination.
    Link,
    /// A navigation landmark with an optional name.
    Navigation,
    /// A non-interactive list with an optional name.
    List,
    /// Selection container with author-managed focus and input.
    ListBox,
    /// Hierarchical collection with author-managed navigation.
    Tree,
    /// Structural item in a tree. Enable focus and pointer handling explicitly.
    TreeItem,
    /// A list entry that may contain interactive descendants.
    ListItem,
    /// A named form landmark.
    Form,
    /// An assertive, non-interactive message named by its visible text.
    Alert,
    /// Non-interactive contextual description.
    Tooltip,
    /// Dialog container. Focus belongs to its controls.
    Dialog,
    /// Urgent dialog requiring a response. Its controls own focus.
    AlertDialog,
    /// A momentary action.
    Button,
    /// An on/off setting.
    Switch(bool),
    /// One selectable option.
    Radio(bool),
    /// A checkbox with checked state.
    Checkbox(bool),
    /// Partially checked checkbox.
    CheckboxMixed,
    /// A tab with its selected state.
    Tab(bool),
    /// A tab whose selection state is omitted by the host.
    TabUnspecified,
    /// A non-focusable group of tools. Keyboard navigation belongs to the host.
    Toolbar,
    /// Ancillary content with no implicit focus or activation.
    Note,
    /// Semantic group of tabs.
    TabList,
    /// Tab content. Focus is opt-in and never implies activation.
    TabPanel,
    /// A named section of the document.
    Region,
    /// Semantic group of radio buttons.
    RadioGroup,
    /// Read-only progress indicator.
    ProgressBar,
    /// Container for menu commands.
    Menu,
    /// A command in a menu.
    MenuItem,
    /// A toggle command in a menu.
    MenuItemCheckbox(bool),
    /// An exclusive choice in a menu.
    MenuItemRadio(bool),
    /// Non-interactive divider.
    Separator,
    /// A selector with expanded state.
    Select(bool),
    /// A selectable option with selected state.
    Option(bool),
    /// Option without an explicit selection state.
    OptionUnspecified,
    /// Optionally named semantic container excluded from tab order.
    Group,
    /// Unnamed structural owner without a landmark or group role.
    Generic,
    /// Static text excluded from tab order.
    Label,
    /// A non-interactive image with alternative text.
    Image,
}
impl Role {
    pub(crate) fn interactive(&self) -> bool {
        !matches!(
            self,
            Self::Table(_)
                | Self::Row(_)
                | Self::RowGroup
                | Self::GridCell(_)
                | Self::GridColumnHeader(_)
                | Self::Cell(_)
                | Self::RowHeader(_)
                | Self::ColumnHeader(_)
                | Self::Group
                | Self::Generic
                | Self::Heading(_)
                | Self::Navigation
                | Self::TabPanel
                | Self::Region
                | Self::List
                | Self::Tree
                | Self::TreeItem
                | Self::ListBox
                | Self::ListItem
                | Self::Form
                | Self::Alert
                | Self::Tooltip
                | Self::Dialog
                | Self::AlertDialog
                | Self::Label
                | Self::Image
                | Self::Toolbar
                | Self::Note
                | Self::TabList
                | Self::RadioGroup
                | Self::ProgressBar
                | Self::Menu
                | Self::Separator
        )
    }
}
/// The current item in a related set, independent of selection and focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AriaCurrent {
    /// Current page.
    Page,
    /// Current step in a sequence.
    Step,
    /// Current location in a context.
    Location,
    /// Current date.
    Date,
    /// Current time.
    Time,
    /// Current item without a more specific kind.
    True,
    /// Explicitly not current.
    False,
}

/// Host-provided range semantics. Values must be finite and ordered.
#[derive(Clone, Debug, PartialEq)]
pub struct SliderValue {
    /// Inclusive minimum.
    pub min: f64,
    /// Inclusive maximum.
    pub max: f64,
    /// Current value.
    pub now: f64,
    /// True for a vertical track.
    pub vertical: bool,
    /// Optional localized value. Empty uses numeric semantics.
    pub value_text: Option<String>,
}
/// Accessibility adjustment request. The host applies step and commits changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SliderRequest {
    /// Increase by one application-defined step.
    Increment,
    /// Decrease by one application-defined step.
    Decrement,
    /// Set a numeric value within the advertised range.
    SetValue(f64),
}
#[derive(Default)]
struct Slider {
    value: Option<SliderValue>,
    request: Option<Box<dyn FnMut(SliderRequest)>>,
}
/// Optional numeric semantics, separate from the editable text buffer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpinValue {
    /// Inclusive lower limit, if specified.
    pub min: Option<f64>,
    /// Inclusive upper limit, if specified.
    pub max: Option<f64>,
    /// Current numeric value, if available.
    pub now: Option<f64>,
    /// Author-supplied range text, kept separately from the editor's accessible value.
    pub value_text: Option<String>,
}

/// Most recent navigation source, independent of focus visibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputModality {
    /// A primary pointer press.
    Pointer,
    /// Keyboard navigation or activation.
    Keyboard,
}

/// Input in physical client coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    /// Press the primary pointer.
    Down(i32, i32),
    /// Release the captured pointer. Outside releases cancel.
    Up(i32, i32),
    /// Move to the next control, or previous when true.
    Tab(bool),
    /// Activate keyboard focus.
    Activate,
    /// Set focus from an accessibility request.
    Focus(Handle),
    /// Invoke a specific control.
    Click(Handle),
    /// Cancel a gesture.
    Cancel,
    /// Clear focus and capture.
    Blur,
}
/// Sequential focus behavior at a non-modal scene boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabBoundary {
    /// Wrap to the opposite end of the scene.
    #[default]
    Cycle,
    /// Keep focus at the boundary.
    Stop,
    /// Clear focus and notify the embedding host.
    Exit,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum ActivationKeys {
    Button,
    Link,
}

#[derive(Default)]
pub(super) struct Interaction {
    boundary: TabBoundary,
    tab_exit: Option<bool>,
    tab_origin: Option<TabOrigin>,
    pointer_tab_origin: bool,
    disabled_blur: bool,
    pointer: Option<(i32, i32)>,
    pub(super) retain_hover: bool,
    eligibility_hover: Option<(Handle, Option<Handle>)>,
    pub(super) frozen_hover: Option<(Handle, Option<Handle>)>,
    translating: Vec<Handle>,
    previous_hit: Option<Handle>,
    pub(super) native_hover: Option<Handle>,
    pub(super) native_controls: std::collections::HashSet<Handle>,
    pressed_node: Option<Handle>,
    #[cfg(feature = "text-input")]
    pub(super) pending_caret: Option<(Handle, usize, [usize; 2])>,
    pub(super) preview_press: Option<(u64, Handle)>,
    keyboard: bool,
    activation: ActivationModifiers,
    modality: Option<InputModality>,
    space: Option<Handle>,
    required: std::collections::HashSet<Handle>,
    descriptions: HashMap<Handle, String>,
    values: HashMap<Handle, String>,
    spin: HashMap<Handle, SpinValue>,
    sliders: HashMap<Handle, Slider>,
    labels: HashMap<Handle, Handle>,
    aria_autocomplete: HashMap<Handle, AriaAutoComplete>,
    aria_sort: HashMap<Handle, AriaSort>,
    accessible_disabled: HashMap<Handle, bool>,
    active_descendants: HashMap<Handle, Handle>,
    tree_positions: HashMap<Handle, TreePosition>,
    aria_checked: HashMap<Handle, AriaChecked>,
    aria_selected: HashMap<Handle, bool>,
    aria_multiselectable: HashMap<Handle, bool>,
    busy: HashMap<Handle, bool>,
    expanded: HashMap<Handle, bool>,
    vertical: HashMap<Handle, bool>,
    aria_modal: HashMap<Handle, bool>,
    backdrops: HashMap<Handle, bool>,
    pub(super) unfocused_modal: Option<Handle>,
    aria_pressed: HashMap<Handle, bool>,
    current: HashMap<Handle, AriaCurrent>,
    owned: HashMap<Handle, Vec<Handle>>,
    relations: HashMap<Handle, Vec<Handle>>,
    role_descriptions: HashMap<Handle, String>,
    menus: std::collections::HashSet<Handle>,
    focusable_disabled: std::collections::HashSet<Handle>,
    focus_override: HashMap<Handle, bool>,
    activation_keys: HashMap<Handle, ActivationKeys>,
    no_keyboard_activation: std::collections::HashSet<Handle>,
    inert: std::collections::HashSet<Handle>,
    skip_tab: std::collections::HashSet<Handle>,
    pointer_click: std::collections::HashSet<Handle>,
    pub(super) controls: HashMap<Handle, (String, Role)>,
    focus: Option<Handle>,
    capture: Option<Handle>,
}
impl Handle {
    #[cfg(feature = "accessibility")]
    pub(crate) fn access_id(self) -> accesskit::NodeId {
        accesskit::NodeId(self.1.into())
    }
}
impl Scene {
    fn inside_option(&self, h: Handle) -> bool {
        std::iter::successors(self.layout.parent(h.1), |id| self.layout.parent(*id)).any(|id| {
            matches!(
                self.input.controls.get(&Handle(self.id, id)),
                Some((_, Role::Option(_) | Role::OptionUnspecified))
            )
        })
    }

    /// Register or update a focusable control. Order follows the display list.
    pub fn control(
        &mut self,
        h: Handle,
        label: impl Into<String>,
        role: Role,
    ) -> Result<(), Error> {
        self.check(h)?;
        let label = label.into();
        if h == self.root()
            || (label.trim().is_empty()
                && !(matches!(role, Role::Checkbox(_) | Role::CheckboxMixed)
                    && self.inside_option(h))
                && !matches!(
                    role,
                    Role::Table(_)
                        | Role::Grid(_)
                        | Role::Row(_)
                        | Role::RowGroup
                        | Role::GridCell(_)
                        | Role::GridColumnHeader(_)
                        | Role::Cell(_)
                        | Role::ColumnHeader(_)
                        | Role::RowHeader(_)
                        | Role::Group
                        | Role::Generic
                        | Role::Toolbar
                        | Role::Note
                        | Role::Separator
                        | Role::Dialog
                        | Role::AlertDialog
                        | Role::Navigation
                        | Role::TabPanel
                        | Role::Region
                        | Role::List
                        | Role::Tree
                        | Role::TreeItem
                        | Role::ListBox
                        | Role::Menu
                        | Role::ListItem
                ))
            || matches!(role, Role::Heading(0 | 7..))
            || matches!(&role,Role::GridCellButton(GridCell {range,..}) | Role::GridCell(range) | Role::GridColumnHeader(range) if (0..2).any(|axis| range.start[axis]>=range.end[axis]))
        {
            return Err(Error::Invalid);
        }
        if matches!(
            role,
            Role::SpinButton | Role::SearchBox | Role::EditableComboBox
        ) {
            #[cfg(not(feature = "text-input"))]
            return Err(Error::Invalid);
            #[cfg(feature = "text-input")]
            {
                if !self
                    .editor(h)
                    .is_some_and(|e| !e.is_multiline() && !e.is_password())
                {
                    return Err(Error::Invalid);
                }
            }
        }
        if role == Role::SpinButton {
            self.input.spin.entry(h).or_default();
        } else {
            self.input.spin.remove(&h);
        }
        if role == Role::Slider {
            self.input.sliders.entry(h).or_default();
        } else {
            self.input.sliders.remove(&h);
        }
        #[cfg(feature = "text-input")]
        if !matches!(
            role,
            Role::TextInput | Role::SearchBox | Role::EditableComboBox | Role::SpinButton
        ) && self.has_editor(h)
        {
            self.set_input_columns(h, None)?;
            self.nodes.get_mut(&h.1).unwrap().editor = None;
            self.refresh_field(h);
        }
        self.record(Event::Semantics(h));
        if role != Role::Label {
            self.input.labels.remove(&h);
        }
        if self.nodes[&h.1].native && self.semantics(h).is_none_or(|(_, old)| *old != role) {
            self.invalidate_control(Some(h));
            if !role.has_native_paint() && self.nodes[&h.1].native_indicator.is_none() {
                self.set_native_appearance(h, false)?;
            }
        }
        if role != Role::ProgressBar && self.nodes[&h.1].progress.is_some() {
            self.sync_progress_clock(h)?;
            self.nodes.get_mut(&h.1).unwrap().progress = None;
        }
        if self
            .input
            .controls
            .get(&h)
            .is_some_and(|(_, previous)| previous != &role)
        {
            if matches!(self.input.controls.get(&h), Some((_, Role::TreeItem))) {
                self.input.tree_positions.remove(&h);
                self.input.aria_checked.remove(&h);
                self.input.expanded.remove(&h);
            }
            if self.input.aria_selected.contains_key(&h)
                && !matches!(
                    (self.input.controls.get(&h), &role),
                    (Some((_, Role::Row(_))), Role::Row(_))
                        | (Some((_, Role::GridCell(_))), Role::GridCell(_))
                )
            {
                self.set_aria_selected(h, None)?;
            }
            if self.input.pointer_click.remove(&h) && self.captured() == Some(h) {
                self.capture_control(None);
            }
            if matches!(
                self.input.controls.get(&h),
                Some((_, Role::ListBox | Role::Tree))
            ) {
                self.set_aria_multiselectable(h, None)?;
            }
            self.input.vertical.remove(&h);
            self.input.aria_pressed.remove(&h);
            // Changing dialog urgency preserves explicit modality.
            if !matches!(role, Role::Dialog | Role::AlertDialog) {
                self.input.aria_modal.remove(&h);
            }
            self.input.backdrops.remove(&h);
        }
        if !matches!(
            role,
            Role::RowHeader(_) | Role::ColumnHeader(_) | Role::GridColumnHeader(_)
        ) {
            self.input.aria_sort.remove(&h);
        }
        if role != Role::EditableComboBox {
            self.input.aria_autocomplete.remove(&h);
        }
        self.input.controls.insert(h, (label, role));
        Ok(())
    }
    /// Assign alternative text. Missing or blank text makes the image decorative.
    pub fn set_image_alt(&mut self, h: Handle, alt: Option<String>) -> Result<(), Error> {
        self.check(h)?;
        if let Some(label) = alt.filter(|s| !s.trim().is_empty()) {
            if self.semantics(h) == Some((label.as_str(), &Role::Image)) {
                return Ok(());
            }
            self.control(h, label, Role::Image)?;
            self.dirty.invalidate();
        } else if matches!(self.semantics(h), Some((_, Role::Image))) {
            self.input.controls.remove(&h);
            self.record(Event::Semantics(h));
            self.dirty.invalidate();
        }
        Ok(())
    }
    /// Forward a label's pointer actions without adding it to the focus order.
    /// Register the label first. The target can be registered later.
    pub fn set_label_target(&mut self, label: Handle, target: Option<Handle>) -> Result<(), Error> {
        self.check(label)?;
        // Registration survives display changes; visibility gates input routing.
        if !matches!(self.input.controls.get(&label), Some((_, Role::Label))) {
            return Err(Error::Invalid);
        }
        if let Some(target) = target {
            self.check(target)?;
            if target == label {
                return Err(Error::Invalid);
            }
            self.input.labels.insert(label, target);
        } else {
            self.input.labels.remove(&label);
        }
        Ok(())
    }
    /// Expose a validation error without disabling interaction or changing paint.
    pub fn set_invalid(&mut self, h: Handle, invalid: bool) -> Result<(), Error> {
        self.check(h)?;
        self.nodes.get_mut(&h.1).unwrap().invalid = invalid;
        Ok(())
    }
    /// Whether the host has marked this node invalid.
    pub fn is_invalid(&self, h: Handle) -> bool {
        self.check(h).is_ok() && self.nodes[&h.1].invalid
    }
    /// Exclude a subtree from assistive technology without changing paint,
    /// keyboard navigation, pointer routing or the retained scene snapshot.
    pub fn set_accessibility_hidden(&mut self, h: Handle, hidden: bool) -> Result<(), Error> {
        self.check(h)?;
        let node = self.nodes.get_mut(&h.1).unwrap();
        if node.accessibility_hidden != hidden {
            node.accessibility_hidden = hidden;
            self.record(Event::Semantics(h));
        }
        Ok(())
    }
    /// Exclude this layout subtree from user input and accessibility without
    /// changing its layout, paint, or registered roles. Clearing a local flag
    /// cannot override an inert ancestor and does not restore previous focus.
    pub fn set_inert(&mut self, h: Handle, inert: bool) -> Result<(), Error> {
        self.check(h)?;
        let changed = if inert {
            self.input.inert.insert(h)
        } else {
            self.input.inert.remove(&h)
        };
        if !changed {
            return Ok(());
        }
        self.input.reset_hover();
        if inert {
            if self.focused().is_some_and(|v| self.inert_subtree(v)) {
                self.focus_control(None);
            }
            if [self.captured(), self.input.pressed_node]
                .into_iter()
                .flatten()
                .any(|v| self.inert_subtree(v))
            {
                self.cancel_pointer_press();
            }
            self.release_inert_captures();
            self.reconcile_devices();
        }
        self.sync_native_hover();
        self.record(Event::Semantics(h));
        Ok(())
    }
    pub(super) fn inert_subtree(&self, h: Handle) -> bool {
        if self.input.inert.is_empty() {
            return false;
        }
        if self.check(h).is_err() {
            return true;
        }
        let mut node = Some(h.1);
        while let Some(k) = node {
            if self.input.inert.contains(&Handle(self.id, k)) {
                return true;
            }
            node = self.layout.parent(k);
        }
        false
    }
    /// True for invalid handles and nodes hidden by their own or an ancestor's flag.
    pub fn accessibility_hidden(&self, h: Handle) -> bool {
        if self.hidden(h) {
            return true;
        }
        let mut id = Some(h.1);
        while let Some(k) = id {
            if self.nodes[&k].accessibility_hidden || self.input.inert.contains(&Handle(self.id, k))
            {
                return true;
            }
            id = self.layout.parent(k);
        }
        false
    }
    /// Set a semantic value independently of the accessible name. None clears it.
    /// Editors use their own values. Protected fields discard overrides.
    pub fn set_accessible_value(&mut self, h: Handle, value: Option<String>) -> Result<(), Error> {
        self.check(h)?;
        if let Some(value) = value.filter(|_| !self.nodes[&h.1].editor_password()) {
            self.input.values.insert(h, value);
        } else {
            self.input.values.remove(&h);
        }
        Ok(())
    }
    /// Expose a required field without enforcing application validation.
    pub fn set_required(&mut self, h: Handle, value: bool) -> Result<(), Error> {
        self.check(h)?;
        if value {
            self.input.required.insert(h);
        } else {
            self.input.required.remove(&h);
        }
        Ok(())
    }
    /// Whether the field must be filled.
    pub fn required(&self, h: Handle) -> bool {
        self.input.required.contains(&h)
    }
    /// Set supplementary text independently of the name and value.
    pub fn set_accessible_description(
        &mut self,
        h: Handle,
        value: Option<String>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if let Some(text) = value {
            self.input.descriptions.insert(h, text);
        } else {
            self.input.descriptions.remove(&h);
        }
        Ok(())
    }
    /// Supplementary accessible description.
    pub fn accessible_description(&self, h: Handle) -> Option<&str> {
        self.input.descriptions.get(&h).map(String::as_str)
    }
    /// Publish range semantics for a registered slider.
    pub fn set_slider(&mut self, h: Handle, mut value: SliderValue) -> Result<(), Error> {
        self.check(h)?;
        if ![value.min, value.now, value.max]
            .into_iter()
            .all(f64::is_finite)
            || !(value.min..=value.max).contains(&value.now)
        {
            return Err(Error::Invalid);
        }
        value.value_text = value.value_text.filter(|v| !v.is_empty());
        let slot = self.input.sliders.get_mut(&h).ok_or(Error::Invalid)?;
        if slot.value.as_ref() != Some(&value) {
            slot.value = Some(value);
            self.record(Event::Semantics(h));
        }
        Ok(())
    }
    /// Read slider semantics even while clipped.
    pub fn slider(&self, h: Handle) -> Option<&SliderValue> {
        self.input.sliders.get(&h)?.value.as_ref()
    }
    /// Replace the accessibility request handler.
    pub fn on_slider_request(
        &mut self,
        h: Handle,
        f: impl FnMut(SliderRequest) + 'static,
    ) -> Result<(), Error> {
        self.check(h)?;
        self.input
            .sliders
            .get_mut(&h)
            .ok_or(Error::Invalid)?
            .request = Some(Box::new(f));
        Ok(())
    }
    /// Stop accepting accessibility changes.
    pub fn clear_slider_request(&mut self, h: Handle) -> Result<(), Error> {
        self.check(h)?;
        self.input
            .sliders
            .get_mut(&h)
            .ok_or(Error::Invalid)?
            .request = None;
        Ok(())
    }
    /// Whether the slider has an adjustment handler.
    pub fn has_slider_request(&self, h: Handle) -> bool {
        self.input
            .sliders
            .get(&h)
            .is_some_and(|s| s.request.is_some() && s.value.is_some())
    }
    /// Deliver a range request without changing the controlled value.
    pub fn request_slider(&mut self, h: Handle, request: SliderRequest) -> bool {
        if !self.has_slider_request(h)
            || self.accessibility_hidden(h)
            || !self.input_scope(h)
            || self.hidden(h)
            || self.nodes[&h.1].disabled
        {
            return false;
        }
        let slot = self.input.sliders.get_mut(&h).unwrap();
        let v = slot.value.as_ref().unwrap();
        if let SliderRequest::SetValue(x) = request
            && !(v.min..=v.max).contains(&x)
        {
            return false;
        }
        (slot.request.as_mut().unwrap())(request);
        true
    }
    /// Replace spin button semantics without editing, parsing or clamping text.
    /// Register a single-line field, then assign Role::SpinButton before calling.
    pub fn set_spin_value(
        &mut self,
        h: Handle,
        min: Option<f64>,
        max: Option<f64>,
        now: Option<f64>,
        value_text: Option<String>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if [min, max, now]
            .into_iter()
            .flatten()
            .any(|v| !v.is_finite())
            || min.zip(max).is_some_and(|(a, b)| a > b)
        {
            return Err(Error::Invalid);
        }
        let slot = self.input.spin.get_mut(&h).ok_or(Error::Invalid)?;
        let next = SpinValue {
            min,
            max,
            now,
            value_text,
        };
        if *slot != next {
            *slot = next;
            self.record(Event::Semantics(h));
        }
        Ok(())
    }
    /// Numeric metadata of a registered spin button, independent of visibility.
    pub fn spin_value(&self, h: Handle) -> Option<&SpinValue> {
        self.input.spin.get(&h)
    }
    /// Editors expose committed text, even when a spin button has separate range text.
    /// Protected editors expose no value. Other controls use their semantic value.
    pub fn accessible_value(&self, h: Handle) -> Option<&str> {
        #[cfg(feature = "text-input")]
        if let Some(e) = self.editor(h) {
            return (!e.is_password()).then(|| e.text());
        }
        self.input.values.get(&h).map(String::as_str)
    }
    /// Current name and role for a control.
    pub fn semantics(&self, h: Handle) -> Option<(&str, &Role)> {
        if self.hidden(h) {
            return None;
        }
        self.input.controls.get(&h).map(|(n, r)| (n.as_str(), r))
    }
    // Only the desktop accessibility adapter synthesizes static text. The
    // caller already checked visibility, modal scope and explicit semantics.
    #[cfg(feature = "accessibility")]
    pub(crate) fn static_text_leaf(&self, h: Handle) -> Option<&str> {
        use taffy::TraversePartialTree;
        let node = self.nodes.get(&h.1)?;
        let Visual::Text(text, ..) = &node.visual else {
            return None;
        };
        if text.trim().is_empty() || node.has_editor() || self.layout.child_count(h.1) != 0 {
            return None;
        }
        // A structural wrapper must not obscure an owning control farther up.
        let mut id = self.layout.parent(h.1);
        while let Some(key) = id {
            let parent = Handle(self.id, key);
            if !self.in_scope(parent) {
                break;
            }
            if let Some((name, role)) = self.input.controls.get(&parent)
                && (!matches!(
                    role,
                    Role::Group
                        | Role::Dialog
                        | Role::AlertDialog
                        | Role::Navigation
                        | Role::TabPanel
                        | Role::Region
                        | Role::List
                        | Role::Tree
                        | Role::TreeItem
                        | Role::ListBox
                        | Role::ListItem
                        | Role::Form
                        | Role::ScrollArea
                        | Role::RadioGroup
                        | Role::Toolbar
                        | Role::Note
                        | Role::TabList
                        | Role::Menu
                ) || name.trim() == text.trim())
            {
                return None;
            }
            id = self.layout.parent(key);
        }
        Some(text)
    }

    /// Nearest visible semantic ancestor in the active modal scope.
    pub fn semantic_parent(&self, h: Handle) -> Option<Handle> {
        if self.accessibility_hidden(h) {
            return None;
        }
        let mut id = self.layout.parent(h.1);
        while let Some(k) = id {
            let parent = Handle(self.id, k);
            if self.semantic_bounds(parent).ok().flatten().is_some()
                && self.in_scope(parent)
                && self.semantics(parent).is_some()
            {
                return Some(parent);
            }
            id = self.layout.parent(k)
        }
        None
    }
    /// Focused control.
    pub fn focused(&self) -> Option<Handle> {
        self.input.focus
    }
    /// Clear focus only if this live handle still owns it. Returns whether focus changed.
    /// Cancels preedit and pending Space activation without simulating window blur.
    /// Call before hiding or removing the node. Modal focus confinement still applies.
    pub fn blur_if_focused(&mut self, h: Handle) -> Result<bool, Error> {
        self.check(h)?;
        if self.focused() != Some(h) {
            return Ok(false);
        }
        self.focus_control(None);
        Ok(true)
    }
    /// Primary pointer capture, if active.
    pub fn captured(&self) -> Option<Handle> {
        self.input.capture
    }
    /// Set explicit dialog modality without changing the interaction scope.
    pub fn set_aria_modal(&mut self, h: Handle, value: Option<bool>) -> Result<(), Error> {
        self.check(h)?;
        if value.is_some()
            && !matches!(
                self.input.controls.get(&h),
                Some((_, Role::Dialog | Role::AlertDialog))
            )
        {
            return Err(Error::Invalid);
        }
        let old = match value {
            Some(v) => self.input.aria_modal.insert(h, v),
            None => self.input.aria_modal.remove(&h),
        };
        if old != value {
            self.record(Event::Semantics(h));
        }
        Ok(())
    }

    /// Explicit modal state of a dialog, if supplied.
    pub fn aria_modal(&self, h: Handle) -> Option<bool> {
        self.input.aria_modal.get(&h).copied()
    }
    /// Mark a pointer group as a backdrop. A completed click clears return focus
    /// when the outermost modal layer is dismissed before the next input.
    pub fn set_modal_backdrop(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.configure_backdrop(h, enabled, false)
    }
    /// Like set_modal_backdrop, but a backdrop click also clears focus when
    /// another modal remains. Its input scope stays active until dismissed.
    /// A primary press on this nonfocusable backdrop also allows the top
    /// viewport modal to remain unfocused even if the host keeps it open.
    /// Passing false removes either backdrop policy.
    pub fn set_modal_backdrop_within(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.configure_backdrop(h, enabled, true)
    }
    fn configure_backdrop(&mut self, h: Handle, enabled: bool, within: bool) -> Result<(), Error> {
        self.check(h)?;
        if enabled {
            if !matches!(self.input.controls.get(&h), Some((_, Role::Group))) {
                return Err(Error::Invalid);
            }
            self.input.backdrops.insert(h, within);
        } else {
            self.input.backdrops.remove(&h);
        }
        Ok(())
    }
    /// Set the host-owned toggle state of a button. None restores ordinary
    /// button semantics. Pointer and keyboard presses never change this value.
    pub fn set_aria_pressed(&mut self, h: Handle, value: Option<bool>) -> Result<(), Error> {
        self.check(h)?;
        if value.is_some() && !matches!(self.input.controls.get(&h), Some((_, Role::Button))) {
            return Err(Error::Invalid);
        }
        let old = match value {
            Some(v) => self.input.aria_pressed.insert(h, v),
            None => self.input.aria_pressed.remove(&h),
        };
        if old != value {
            self.record(Event::Semantics(h));
        }
        Ok(())
    }

    /// The persistent button state, independent of the transient pressed style.
    pub fn aria_pressed(&self, h: Handle) -> Option<bool> {
        self.input.aria_pressed.get(&h).copied()
    }

    /// Set the current-item state. None omits the attribute entirely.
    pub fn set_aria_current(&mut self, h: Handle, value: Option<AriaCurrent>) -> Result<(), Error> {
        self.check(h)?;
        let old = match value {
            Some(v) => self.input.current.insert(h, v),
            None => self.input.current.remove(&h),
        };
        if old != value {
            self.record(Event::Semantics(h));
        }
        Ok(())
    }
    /// Current-item state, preserving an explicit false value.
    pub fn aria_current(&self, h: Handle) -> Option<AriaCurrent> {
        self.input.current.get(&h).copied()
    }

    /// Set the accessibility orientation after registering a separator, toolbar, tab list
    /// or radio group. This does not affect layout or keyboard navigation.
    pub fn set_orientation_vertical(&mut self, h: Handle, vertical: bool) -> Result<(), Error> {
        self.check(h)?;
        if !matches!(
            self.input.controls.get(&h),
            Some((
                _,
                Role::Separator | Role::Toolbar | Role::TabList | Role::RadioGroup
            ))
        ) {
            return Err(Error::Invalid);
        }
        if self.input.vertical.insert(h, vertical) != Some(vertical) {
            self.record(Event::Semantics(h));
        }
        Ok(())
    }

    /// Separators and toolbars default to horizontal. Other groups return None without an explicit axis.
    pub fn orientation_vertical(&self, h: Handle) -> Option<bool> {
        match self.semantics(h)?.1 {
            Role::Separator | Role::Toolbar => {
                Some(self.input.vertical.get(&h).copied().unwrap_or(false))
            }
            Role::TabList | Role::RadioGroup => self.input.vertical.get(&h).copied(),
            _ => None,
        }
    }

    /// Describe the ordering of a registered header without reordering the data.
    /// Pass None to remove the attribute, or Some(AriaSort::None) for explicit none.
    pub fn set_aria_sort(&mut self, h: Handle, value: Option<AriaSort>) -> Result<(), Error> {
        self.check(h)?;
        let previous = match value {
            Some(v) => {
                if !matches!(
                    self.input.controls.get(&h),
                    Some((
                        _,
                        Role::RowHeader(_) | Role::ColumnHeader(_) | Role::GridColumnHeader(_)
                    ))
                ) {
                    return Err(Error::Invalid);
                }
                self.input.aria_sort.insert(h, v)
            }
            None => self.input.aria_sort.remove(&h),
        };
        if previous != value {
            self.record(Event::Semantics(h));
        }
        Ok(())
    }

    /// Explicit sort attribute, including an explicitly unsorted header.
    pub fn aria_sort(&self, h: Handle) -> Option<AriaSort> {
        self.input.aria_sort.get(&h).copied()
    }

    /// Set completion metadata without modifying the editor or its selection.
    pub fn set_aria_autocomplete(
        &mut self,
        h: Handle,
        value: Option<AriaAutoComplete>,
    ) -> Result<(), Error> {
        self.check(h)?;
        let previous = if let Some(mode) = value {
            if !matches!(
                self.input.controls.get(&h),
                Some((_, Role::EditableComboBox))
            ) {
                return Err(Error::Invalid);
            }
            self.input.aria_autocomplete.insert(h, mode)
        } else {
            self.input.aria_autocomplete.remove(&h)
        };
        if previous != value {
            self.record(Event::Semantics(h));
        }
        Ok(())
    }
    /// Authored completion mode, distinct from an omitted attribute.
    pub fn aria_autocomplete(&self, h: Handle) -> Option<AriaAutoComplete> {
        self.input.aria_autocomplete.get(&h).copied()
    }

    // A controlled popup can be outside the combobox's physical subtree.
    fn controlled_option(&self, owner: Handle, item: Handle) -> bool {
        if !matches!(
            self.input.controls.get(&owner),
            Some((_, Role::Select(_) | Role::EditableComboBox))
        ) {
            return false;
        }
        let targets = self.controls_list(owner);
        match self.input.controls.get(&item) {
            Some((_, Role::Option(_) | Role::OptionUnspecified)) => targets.iter().any(|&list| {
                matches!(self.input.controls.get(&list), Some((_, Role::ListBox)))
                    && self.popup_contains(list, item)
            }),
            // A group may wrap a checkbox, but a nested popup owns its own items.
            Some((_, Role::MenuItemCheckbox(_))) if !targets.is_empty() => {
                std::iter::successors(self.layout.parent(item.1), |id| self.layout.parent(*id))
                    .map(|id| Handle(self.id, id))
                    .find_map(|h| match self.input.controls.get(&h) {
                        Some((_, Role::Menu)) => Some(targets.contains(&h)),
                        Some((_, Role::ListBox)) => Some(false),
                        _ => None,
                    })
                    .unwrap_or(false)
            }
            _ => false,
        }
    }

    /// Refer to a descendant or controlled popup item without moving focus or selecting it.
    pub fn set_active_descendant(
        &mut self,
        owner: Handle,
        target: Option<Handle>,
    ) -> Result<(), Error> {
        self.check(owner)?;
        let old = if let Some(item) = target {
            self.check(item)?;
            if item == owner
                || !(self.popup_contains(owner, item) || self.controlled_option(owner, item))
            {
                return Err(Error::Invalid);
            }
            self.input.active_descendants.insert(owner, item)
        } else {
            self.input.active_descendants.remove(&owner)
        };
        if old != target {
            self.record(Event::Semantics(owner));
        }
        Ok(())
    }
    /// Resolved active item, excluding detached and accessibility-hidden nodes.
    pub fn active_descendant(&self, owner: Handle) -> Option<Handle> {
        let item = *self.input.active_descendants.get(&owner)?;
        ((self.popup_contains(owner, item) || self.controlled_option(owner, item))
            && !self.accessibility_hidden(owner)
            && !self.accessibility_hidden(item))
        .then_some(item)
    }

    /// Set one-based ARIA level and position, and sibling count (-1 means unknown).
    pub fn set_tree_position(
        &mut self,
        h: Handle,
        level: Option<usize>,
        posinset: Option<usize>,
        setsize: Option<i32>,
    ) -> Result<(), Error> {
        self.check(h)?;
        let value = (level, posinset, setsize);
        if value != (None, None, None)
            && (!matches!(self.input.controls.get(&h), Some((_, Role::TreeItem)))
                || level == Some(0)
                || posinset == Some(0)
                || setsize.is_some_and(|v| {
                    v < -1 || v == 0 || (v > 0 && posinset.is_some_and(|p| p > v as usize))
                }))
        {
            return Err(Error::Invalid);
        }
        if self.tree_position(h) != value {
            if value == (None, None, None) {
                self.input.tree_positions.remove(&h);
            } else {
                self.input.tree_positions.insert(h, value);
            }
            self.record(Event::Semantics(h));
        }
        Ok(())
    }
    /// Author-facing level, position and sibling count, preserving absence.
    pub fn tree_position(&self, h: Handle) -> (Option<usize>, Option<usize>, Option<i32>) {
        self.input
            .tree_positions
            .get(&h)
            .copied()
            .unwrap_or_default()
    }
    /// Project a tree item's checked state without adding a default action.
    pub fn set_aria_checked(&mut self, h: Handle, value: Option<AriaChecked>) -> Result<(), Error> {
        self.check(h)?;
        if value.is_some() && !matches!(self.input.controls.get(&h), Some((_, Role::TreeItem))) {
            return Err(Error::Invalid);
        }
        if self.aria_checked(h) != value {
            if let Some(v) = value {
                self.input.aria_checked.insert(h, v);
            } else {
                self.input.aria_checked.remove(&h);
            }
            self.record(Event::Semantics(h));
        }
        Ok(())
    }
    /// Explicit tree item checked state.
    pub fn aria_checked(&self, h: Handle) -> Option<AriaChecked> {
        self.input.aria_checked.get(&h).copied()
    }

    /// Set or clear the explicit aria_selected state without changing role or input behavior.
    pub fn set_aria_selected(&mut self, h: Handle, value: Option<bool>) -> Result<(), Error> {
        self.check(h)?;
        if value.is_some()
            && !matches!(
                self.input.controls.get(&h),
                Some((_, Role::Row(_) | Role::GridCell(_) | Role::TreeItem))
            )
        {
            return Err(Error::Invalid);
        }
        let old = match value {
            Some(v) => self.input.aria_selected.insert(h, v),
            None => self.input.aria_selected.remove(&h),
        };
        if old != value {
            self.record(Event::Semantics(h));
        }
        Ok(())
    }

    /// Explicit aria_selected state. An absent value is distinct from explicit false.
    pub fn aria_selected(&self, h: Handle) -> Option<bool> {
        self.input.aria_selected.get(&h).copied()
    }

    /// Selection projected to accessibility clients. Implicit selection
    /// follows focus in single-select lists and trees without changing ARIA.
    pub fn accessible_selected(&self, h: Handle) -> Option<bool> {
        let (_, role) = self.semantics(h)?;
        if let Some(value) = self.aria_selected(h) {
            return Some(value);
        }
        let container = match role {
            Role::Option(v) | Role::Tab(v) => return Some(*v),
            Role::GridCellButton(cell)
            | Role::Cell(cell)
            | Role::ColumnHeader(cell)
            | Role::RowHeader(cell) => return Some(cell.selected),
            Role::OptionUnspecified => Role::ListBox,
            Role::TreeItem if self.aria_checked(h).is_none() => Role::Tree,
            _ => return None,
        };
        let mut owner = self.semantic_parent(h);
        while let Some(parent) = owner {
            if matches!(self.semantics(parent),Some((_,r)) if *r==container) {
                return (self.aria_multiselectable(parent) != Some(true))
                    .then_some(self.focused() == Some(h));
            }
            owner = self.semantic_parent(parent);
        }
        None
    }

    /// Set or clear the explicit aria_multiselectable state without changing role or input behavior.
    pub fn set_aria_multiselectable(
        &mut self,
        h: Handle,
        value: Option<bool>,
    ) -> Result<(), Error> {
        self.check(h)?;
        let old = match value {
            Some(v) => self.input.aria_multiselectable.insert(h, v),
            None => self.input.aria_multiselectable.remove(&h),
        };
        if old != value {
            self.record(Event::Semantics(h));
        }
        Ok(())
    }

    /// Explicit aria_multiselectable state. An absent value is distinct from explicit false.
    pub fn aria_multiselectable(&self, h: Handle) -> Option<bool> {
        self.input.aria_multiselectable.get(&h).copied()
    }

    /// Set or clear the explicit busy state without changing role or input behavior.
    pub fn set_busy(&mut self, h: Handle, value: Option<bool>) -> Result<(), Error> {
        self.check(h)?;
        let old = match value {
            Some(v) => self.input.busy.insert(h, v),
            None => self.input.busy.remove(&h),
        };
        if old != value {
            self.record(Event::Semantics(h));
        }
        Ok(())
    }

    /// Explicit busy state. An absent value is distinct from explicit false.
    pub fn busy(&self, h: Handle) -> Option<bool> {
        self.input.busy.get(&h).copied()
    }

    /// Set an inherited accessibility state without suppressing native input.
    /// An explicit false stops inheritance. None removes the local declaration.
    pub fn set_accessible_disabled(&mut self, h: Handle, value: Option<bool>) -> Result<(), Error> {
        self.check(h)?;
        let old = match value {
            Some(v) => self.input.accessible_disabled.insert(h, v),
            None => self.input.accessible_disabled.remove(&h),
        };
        if old != value {
            self.record(Event::Semantics(h));
        }
        Ok(())
    }

    /// Effective accessibility state. A locally disabled control remains disabled.
    pub fn accessible_disabled(&self, h: Handle) -> bool {
        if self.check(h).is_err() {
            return false;
        }
        if self.nodes[&h.1].disabled {
            return true;
        }
        if self.input.accessible_disabled.is_empty() {
            return false;
        }
        let mut id = Some(h.1);
        while let Some(k) = id {
            if let Some(&value) = self.input.accessible_disabled.get(&Handle(self.id, k)) {
                return value;
            }
            id = self.layout.parent(k);
        }
        false
    }

    /// Set an optional expanded state independent of the control role.
    pub fn set_expanded(&mut self, h: Handle, value: Option<bool>) -> Result<(), Error> {
        self.check(h)?;
        if let Some(v) = value {
            self.input.expanded.insert(h, v);
        } else {
            self.input.expanded.remove(&h);
        }
        self.record(Event::Semantics(h));
        Ok(())
    }
    /// Explicit state takes precedence over the legacy selector state.
    pub fn expanded(&self, h: Handle) -> Option<bool> {
        self.input
            .expanded
            .get(&h)
            .copied()
            .or_else(|| match self.semantics(h)?.1 {
                Role::Select(v) => Some(*v),
                _ => None,
            })
    }
    /// Replace ordered accessible children. Layout, control relations, hit
    /// testing, event propagation and focus order continue to use the DOM.
    pub fn set_aria_owns(&mut self, owner: Handle, targets: &[Handle]) -> Result<(), Error> {
        self.check(owner)?;
        if self.aria_owns(owner) == targets {
            return Ok(());
        }
        for (i, &h) in targets.iter().enumerate() {
            self.check(h)?;
            if h == self.root()
                || targets[..i].contains(&h)
                || self
                    .input
                    .owned
                    .iter()
                    .any(|(&o, v)| o != owner && v.contains(&h))
            {
                return Err(Error::Invalid);
            }
            let mut cursor = Some(owner);
            let mut seen = std::collections::HashSet::new();
            while let Some(a) = cursor {
                if a == h || !seen.insert(a) {
                    return Err(Error::Invalid);
                }
                cursor = self
                    .input
                    .owned
                    .iter()
                    .find_map(|(&o, v)| v.contains(&a).then_some(o))
                    .or_else(|| self.layout.parent(a.1).map(|id| Handle(self.id, id)));
            }
        }
        if targets.is_empty() {
            self.input.owned.remove(&owner);
        } else {
            self.input.owned.insert(owner, targets.to_vec());
        }
        self.record(Event::Semantics(owner));
        Ok(())
    }
    /// Ordered ownership references before accessibility visibility filtering.
    pub fn aria_owns(&self, owner: Handle) -> &[Handle] {
        self.input.owned.get(&owner).map_or(&[], Vec::as_slice)
    }
    /// Override the localized role description without changing role or name.
    pub fn set_role_description(
        &mut self,
        h: Handle,
        description: Option<&str>,
    ) -> Result<(), Error> {
        self.check(h)?;
        let description = description.filter(|s| !s.trim().is_empty());
        if self.role_description(h) == description {
            return Ok(());
        }
        if let Some(value) = description {
            self.input.role_descriptions.insert(h, value.to_owned());
        } else {
            self.input.role_descriptions.remove(&h);
        }
        self.record(Event::Semantics(h));
        Ok(())
    }
    /// Author-provided accessible role description.
    pub fn role_description(&self, h: Handle) -> Option<&str> {
        self.input.role_descriptions.get(&h).map(String::as_str)
    }
    /// Associate a control with a live, distinct target in this scene.
    pub fn set_controls(&mut self, h: Handle, target: Option<Handle>) -> Result<(), Error> {
        self.set_controls_list(h, target.as_slice())
    }
    /// Replace controls in IDREF order. First occurrence wins. An invalid
    /// target leaves the previous list and active descendant intact.
    pub fn set_controls_list(&mut self, h: Handle, targets: &[Handle]) -> Result<(), Error> {
        self.check(h)?;
        if self.controls_list(h) == targets {
            return Ok(());
        }
        let mut ordered = Vec::with_capacity(targets.len());
        for &v in targets {
            self.check(v)?;
            if h == v {
                return Err(Error::Invalid);
            }
            if !ordered.contains(&v) {
                ordered.push(v);
            }
        }
        if ordered.is_empty() {
            self.input.relations.remove(&h);
        } else {
            self.input.relations.insert(h, ordered);
        }
        if self
            .input
            .active_descendants
            .get(&h)
            .is_some_and(|&item| !self.popup_contains(h, item) && !self.controlled_option(h, item))
        {
            self.input.active_descendants.remove(&h);
        }
        self.record(Event::Semantics(h));
        Ok(())
    }
    /// First target of the accessibility controls relation.
    pub fn controls(&self, h: Handle) -> Option<Handle> {
        self.controls_list(h).first().copied()
    }
    /// All mounted controls references, before accessibility filtering.
    pub fn controls_list(&self, h: Handle) -> &[Handle] {
        self.input.relations.get(&h).map_or(&[], Vec::as_slice)
    }
    /// Mark a menu trigger.
    pub fn set_has_popup(&mut self, h: Handle, value: bool) -> Result<(), Error> {
        self.check(h)?;
        if value {
            self.input.menus.insert(h);
        } else {
            self.input.menus.remove(&h);
        }
        self.record(Event::Semantics(h));
        Ok(())
    }
    /// Whether a menu can be opened by this control.
    pub fn has_popup(&self, h: Handle) -> bool {
        self.input.menus.contains(&h)
    }
    /// Allow a disabled command to participate in focus navigation, but not activation.
    pub fn set_focusable_disabled(&mut self, h: Handle, value: bool) -> Result<(), Error> {
        self.check(h)?;
        if value {
            self.input.focusable_disabled.insert(h);
        } else {
            self.input.focusable_disabled.remove(&h);
        }
        if self.focused() == Some(h) {
            self.reconcile();
        }
        Ok(())
    }
    pub(crate) fn focusable_disabled(&self, h: Handle) -> bool {
        self.input.focusable_disabled.contains(&h)
    }
    /// Enable primary pointer clicks on a separator, group, list/tree item or grid cell without granting it
    /// focus, keyboard activation or accessibility actions.
    pub fn set_pointer_click(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if enabled {
            if !matches!(
                self.input.controls.get(&h),
                Some((
                    _,
                    Role::Separator
                        | Role::Group
                        | Role::TreeItem
                        | Role::ListItem
                        | Role::GridCell(_)
                        | Role::GridColumnHeader(_)
                ))
            ) {
                return Err(Error::Invalid);
            }
            self.input.pointer_click.insert(h);
        } else if self.input.pointer_click.remove(&h) && self.captured() == Some(h) {
            self.capture_control(None);
        }
        Ok(())
    }
    pub(super) fn pointer_group(&self, h: Handle) -> bool {
        self.input.pointer_click.contains(&h)
            && self.input_scope(h)
            && !self.hidden(h)
            && self.nodes[&h.1].draw.is_some()
    }
    fn blocks_group_click(&self, h: Handle) -> bool {
        if self.input.pointer_click.is_empty()
            || !self.nodes.get(&h.1).is_some_and(|n| n.disabled)
            || !self
                .input
                .controls
                .get(&h)
                .is_some_and(|(_, role)| role.interactive())
            || !self.input_scope(h)
            || self.hidden(h)
        {
            return false;
        }
        let mut id = self.layout.parent(h.1);
        while let Some(key) = id {
            if self.input.pointer_click.contains(&Handle(self.id, key)) {
                return true;
            }
            id = self.layout.parent(key);
        }
        false
    }
    /// Override focus eligibility independently of role and activation. None restores
    /// the role default. Combine Some(true) with set_tab_stop(false) for focus by code.
    pub fn set_focusable(&mut self, h: Handle, value: Option<bool>) -> Result<(), Error> {
        self.check(h)?;
        if let Some(v) = value {
            self.input.focus_override.insert(h, v);
        } else {
            self.input.focus_override.remove(&h);
        }
        if self.focused() == Some(h) && !self.focus_role(h) {
            self.focus_control(None);
        }
        Ok(())
    }
    /// Use button keys (Enter on press, Space on release) independently of
    /// the semantic role. Disabled by default. Does not enable focus or
    /// bypass disabled state, keyboard suppression or key listeners.
    pub fn set_button_activation(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.set_activation_keys(h, ActivationKeys::Button, enabled)
    }
    /// Use link keys independently of the accessible role. Enter activates
    /// on press. Space is left to key listeners without a default click.
    /// Does not initiate navigation or bypass disabled or canceled input.
    /// Enabling this replaces a button override and vice versa.
    pub fn set_link_activation(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.set_activation_keys(h, ActivationKeys::Link, enabled)
    }
    fn set_activation_keys(
        &mut self,
        h: Handle,
        keys: ActivationKeys,
        enabled: bool,
    ) -> Result<(), Error> {
        self.check(h)?;
        let overrides = &mut self.input.activation_keys;
        let changed = if enabled {
            overrides.insert(h, keys) != Some(keys)
        } else if overrides.get(&h) == Some(&keys) {
            overrides.remove(&h);
            true
        } else {
            false
        };
        if changed && self.input.space == Some(h) {
            self.cancel_space();
        }
        Ok(())
    }
    /// Enable or suppress native keyboard activation without changing key routing,
    /// primary clicks or accessibility invocation. Enabled by default.
    pub fn set_keyboard_activation(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if enabled {
            self.input.no_keyboard_activation.remove(&h);
        } else {
            self.input.no_keyboard_activation.insert(h);
            if self.input.space == Some(h) {
                self.cancel_space();
            }
        }
        Ok(())
    }
    pub(crate) fn focus_role(&self, h: Handle) -> bool {
        self.input.controls.get(&h).is_some_and(|(_, role)| {
            self.input
                .focus_override
                .get(&h)
                .copied()
                .unwrap_or_else(|| role.interactive())
        })
    }
    fn interactive_role(&self, h: Handle) -> bool {
        self.input
            .controls
            .get(&h)
            .is_some_and(|(_, role)| match role {
                // A grid with focus on individual cells is a structural container.
                Role::Grid(_) => self.focus_role(h),
                _ => role.interactive(),
            })
    }
    fn keyboard_activation(&self, h: Handle) -> bool {
        !self.input.sliders.contains_key(&h)
            && self.interactive_role(h)
            && !self.input.no_keyboard_activation.contains(&h)
    }
    pub(super) fn activatable(&self, h: Handle) -> bool {
        (self.pointer_group(h) || (self.interactive_role(h) && self.available_control(h)))
            && !self.nodes[&h.1].disabled
    }
    /// Exclude a control from sequential navigation without disabling focus or clicks.
    pub fn set_tab_stop(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if enabled {
            self.input.skip_tab.remove(&h);
        } else {
            self.input.skip_tab.insert(h);
        }
        Ok(())
    }
    fn sequential(&self, h: Handle) -> bool {
        !self.input.skip_tab.contains(&h) && self.eligible(h)
    }
    pub(super) fn eligible(&self, h: Handle) -> bool {
        self.focus_role(h) && self.available_control(h)
    }
    /// Check programmatic focus eligibility without resolving layout or moving focus.
    /// Stale and foreign handles return false. Tab order and geometry are ignored.
    /// Use [`Self::focus_preserving_modality`] to recheck and commit after updates.
    pub fn focus_eligible(&self, h: Handle) -> bool {
        self.check(h).is_ok() && self.focus_role(h) && self.control_in_scope(h)
    }
    fn pointer_focus_target(&self, h: Handle) -> Option<Handle> {
        if self.focus_role(h) {
            return self.eligible(h).then_some(h);
        }
        let container = match self.semantics(h)?.1 {
            Role::Option(_) | Role::OptionUnspecified => Role::ListBox,
            Role::MenuItem | Role::MenuItemCheckbox(_) | Role::MenuItemRadio(_) => Role::Menu,
            _ => return None,
        };
        let parent = std::iter::successors(self.layout.parent(h.1), |id| self.layout.parent(*id))
            .map(|id| Handle(self.id, id))
            .find(|&parent| {
                self.semantics(parent)
                    .is_some_and(|(_, role)| *role == container)
            })?;
        if self.focus_role(parent) || container != Role::ListBox {
            return self.eligible(parent).then_some(parent);
        }
        // The anchor can be a field wrapper. Resolve the actual button through
        // controls, never by assuming the anchor itself is focusable.
        let layer = self
            .popup
            .iter()
            .rev()
            .find(|p| self.popup_contains(p.root, parent))?;
        if !layer.manual || layer.modal {
            return None;
        }
        let mut candidate = None;
        let mut ambiguous = false;
        for (&owner, lists) in &self.input.relations {
            if lists.contains(&parent) && self.controlled_option(owner, h) && self.eligible(owner) {
                if self.focused() == Some(owner) {
                    return Some(owner);
                }
                ambiguous |= candidate.replace(owner).is_some();
            }
        }
        candidate.filter(|_| !ambiguous)
    }
    fn available_control(&self, h: Handle) -> bool {
        self.control_in_scope(h)
            && (self.bounds(h).ok().flatten().is_some() || self.navigation.contains(&h))
    }
    fn control_in_scope(&self, h: Handle) -> bool {
        self.input_scope(h)
            && (!self.nodes[&h.1].disabled || self.focusable_disabled(h))
            && !self.hidden(h)
    }
    /// Abandon native pointer defaults after a vetoed release. This does not
    /// dismiss an overlay, cancel IME, or affect other preview pointers.
    pub fn cancel_pointer_action(&mut self) {
        self.input.pressed_node = None;
        let now = self.clock_now();
        self.device_edge(Input::Cancel, now);
        self.route_gesture(Input::Cancel, now);
        self.capture_control(None);
    }
    /// Set this node's computed pointer eligibility. Descendants remain independent.
    /// Does not revoke capture, keyboard focus or accessibility actions.
    pub fn set_pointer_events(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].pointer_excluded == enabled {
            // A newly eligible box under a stationary pointer changes raw hits
            // immediately. Keep the previous style target until new input or
            // geometry, including when several descendants become eligible.
            let track = enabled && self.input.tracks_hover();
            let old = track.then(|| self.retained_hovered_node());
            let n = self.nodes.get_mut(&h.1).unwrap();
            n.pointer_excluded = !enabled;
            if n.z_index > 0 && n.positioned_paint {
                self.dirty.invalidate();
            }
            if let Some(old) = old {
                if self.hovered_node() == Some(h) && old != Some(h) {
                    self.input.eligibility_hover = Some((h, old));
                }
            } else if self
                .input
                .eligibility_hover
                .is_none_or(|(hit, prior)| hit == h || prior == Some(h))
            {
                self.input.reset_hover();
            }
            self.sync_native_hover();
        }
        Ok(())
    }
    /// Topmost registered control under the pointer, respecting ancestor clips.
    pub fn hit_test(&self, x: i32, y: i32) -> Option<Handle> {
        let hit = self.hit_where(x, y, |h| {
            (self.focus_role(h) || self.interactive_role(h)) && self.available_control(h)
                || self.pointer_group(h)
                || self.blocks_group_click(h)
                || (self.input.labels.contains_key(&h) && self.input_scope(h) && !self.hidden(h))
        })?;
        if self.input.backdrops.contains_key(&hit) {
            let mut top = self
                .hit_where(x, y, |h| self.input_scope(h) && !self.hidden(h))?
                .1;
            while top != hit.1 {
                top = self.layout.parent(top)?;
            }
        }
        if let Some(&target) = self.input.labels.get(&hit) {
            return (!self.nodes[&hit.1].disabled
                && self.interactive_role(target)
                && self.available_control(target))
            .then_some(target);
        }
        (!self.nodes[&hit.1].disabled || self.eligible(hit)).then_some(hit)
    }
    pub(super) fn hit_where(
        &self,
        x: i32,
        y: i32,
        accept: impl Fn(Handle) -> bool,
    ) -> Option<Handle> {
        self.list
            .iter()
            .rev()
            .find(|d| {
                let [l, t, r, b] = d.clip.edges();
                (l..r).contains(&x)
                    && (t..b).contains(&y)
                    && self
                        .nodes
                        .get(&d.node.1)
                        .is_some_and(|n| !n.pointer_excluded)
                    && accept(d.node)
                    && self.contains_pixel(d.node, x, y)
            })
            .map(|d| d.node)
    }
    pub(super) fn invalidate_control(&mut self, h: Option<Handle>) {
        if let Some(node) = h.and_then(|h| self.nodes.get_mut(&h.1))
            && (node.native || node.web_focus_ring)
        {
            if let Some(clip) = node.shadow_clip {
                self.damage.invalidate(clip);
            }
            node.clear_layer();
        }
        if let Some(d) = h.and_then(|h| self.nodes.get(&h.1)?.draw) {
            self.damage.invalidate(d.clip)
        }
    }
    /// Last navigation source, or None before the first qualifying input.
    /// Hover and explicit focus do not change the source.
    pub fn last_input_modality(&self) -> Option<InputModality> {
        self.input.modality
    }

    /// Focus the first enabled sequential descendant in tree order.
    /// Returns None without changing focus when no candidate is available.
    pub fn focus_first_descendant(&mut self, root: Handle) -> Result<Option<Handle>, Error> {
        self.check(root)?;
        self.resolve_layout(&mut Stats::default())?;
        let first = self
            .navigation
            .iter()
            .copied()
            .filter(|&h| {
                let mut parent = self.layout.parent(h.1);
                while let Some(k) = parent {
                    if k == root.1 {
                        return true;
                    }
                    parent = self.layout.parent(k);
                }
                false
            })
            .find(|&h| self.sequential(h) && !self.nodes[&h.1].disabled);
        if let Some(h) = first {
            self.focus_preserving_modality(h)?;
        }
        Ok(first)
    }
    /// Focus a newly mounted control while keeping pointer or keyboard modality.
    pub fn focus_preserving_modality(&mut self, h: Handle) -> Result<(), Error> {
        self.check(h)?;
        self.resolve_layout(&mut Stats::default())?;
        if !self.eligible(h) {
            return Err(Error::Invalid);
        }
        let keyboard = self.input.modality == Some(InputModality::Keyboard);
        if self.input.keyboard != keyboard {
            self.invalidate_control(self.focused());
            self.input.keyboard = keyboard;
        }
        self.focus_control_from(Some(h), true);
        Ok(())
    }
    pub(super) fn note_pointer_source(&mut self) {
        self.input.modality = Some(InputModality::Pointer);
    }
    pub(super) fn use_keyboard(&mut self) {
        self.input.modality = Some(InputModality::Keyboard);
        if !self.input.keyboard {
            self.input.keyboard = true;
            self.invalidate_control(self.focused());
        }
    }
    pub(super) fn focus_control(&mut self, h: Option<Handle>) {
        self.focus_control_from(h, false);
    }
    // A pointer interaction on an ordinary styled control has no native
    // overlay. Keep the handle so a concurrent style update can replace the
    // existing drawing without invalidating the rest of the display list.
    // Keyboard focus, editors and platform controls still own extra paint.
    fn invalidate_pointer_visual(&mut self, h: Option<Handle>) {
        if !self.input.keyboard
            && let Some(h) = h
            && let Some(n) = self.nodes.get(&h.1)
            && !n.native
            && !n.has_editor()
            && matches!(n.visual, Visual::Panel(..) | Visual::Text(..))
            && let Some(d) = n.draw
        {
            self.damage.invalidate_visual(h, d.clip);
        } else {
            self.invalidate_control(h);
        }
    }
    fn focus_control_from(&mut self, h: Option<Handle>, _explicit: bool) {
        if self.input.focus != h {
            #[cfg(feature = "text-input")]
            {
                self.input.pending_caret = None;
            }
            #[cfg(feature = "text-input")]
            if !_explicit || !self.finish_focus_composition() {
                self.edit(Edit::Cancel);
            }
            self.invalidate_pointer_visual(self.input.focus);
            self.input.space = None;
            if h.is_some() {
                self.input.tab_origin = None;
                self.input.unfocused_modal = None;
            }
            self.input.focus = h;
            self.record(Event::Focus(h));
            #[cfg(feature = "text-input")]
            if let Some(h) = h.filter(|h| self.editor(*h).is_some()) {
                self.refresh_field(h);
            }
            self.invalidate_pointer_visual(h);
        }
    }
    pub(super) fn capture_control(&mut self, h: Option<Handle>) {
        #[cfg(feature = "text-input")]
        if self
            .input
            .pending_caret
            .is_some_and(|(owner, ..)| Some(owner) != h)
        {
            self.input.pending_caret = None;
        }
        if self.input.capture != h {
            self.invalidate_pointer_visual(self.input.capture);
            self.input.capture = h;
            #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
            self.live_event(
                |_| serde_json::json!({"kind":"capture","node":h.map(super::inspector::id)}),
            );
            self.invalidate_pointer_visual(h);
        }
    }
    pub(super) fn forget(&mut self, h: Handle) {
        self.input.reset_hover();
        if self.input.preview_press.is_some_and(|(_, node)| node == h) {
            self.input.preview_press = None;
        }
        if self.input.pressed_node == Some(h) {
            self.input.pressed_node = None;
        }
        self.input
            .labels
            .retain(|label, target| *label != h && *target != h);
        self.input.inert.remove(&h);
        self.input.required.remove(&h);
        self.input.native_controls.remove(&h);
        self.input.descriptions.remove(&h);
        self.input.controls.remove(&h);
        self.input.spin.remove(&h);
        self.input.sliders.remove(&h);
        self.input.current.remove(&h);
        self.input.focus_override.remove(&h);
        self.input.no_keyboard_activation.remove(&h);
        self.input.activation_keys.remove(&h);
        self.input.skip_tab.remove(&h);
        self.input.pointer_click.remove(&h);
        self.input.vertical.remove(&h);
        self.input.aria_pressed.remove(&h);
        self.input.aria_modal.remove(&h);
        if matches!(self.input.tab_origin,Some(TabOrigin::After(v)|TabOrigin::Before(v)|TabOrigin::Disabled(v)) if v==h)
        {
            self.input.tab_origin = None;
        }
        self.input.backdrops.remove(&h);
        if self.input.unfocused_modal == Some(h) {
            self.input.unfocused_modal = None;
        }
        self.input.aria_sort.remove(&h);
        self.input
            .active_descendants
            .retain(|&owner, item| owner != h && *item != h);
        self.input.aria_autocomplete.remove(&h);
        self.input.aria_selected.remove(&h);
        self.input.tree_positions.remove(&h);
        self.input.aria_checked.remove(&h);
        self.input.aria_multiselectable.remove(&h);
        self.input.busy.remove(&h);
        self.input.accessible_disabled.remove(&h);
        self.input.expanded.remove(&h);
        self.input.owned.retain(|o, v| {
            v.retain(|t| *t != h);
            *o != h && !v.is_empty()
        });
        self.input.relations.retain(|k, v| {
            v.retain(|t| *t != h);
            *k != h && !v.is_empty()
        });
        self.input.role_descriptions.remove(&h);
        self.input.menus.remove(&h);
        self.input.focusable_disabled.remove(&h);
        self.input.values.remove(&h);
        if self.captured() == Some(h) {
            self.capture_control(None)
        }
        if self.focused() == Some(h) {
            let next = self
                .navigation
                .iter()
                .copied()
                .cycle()
                .take(self.navigation.len() * 2)
                .skip_while(|&d| d != h)
                .take(self.navigation.len())
                .find(|&d| self.sequential(d));
            self.focus_control(next);
        }
    }
    pub(super) fn reconcile(&mut self) {
        self.sync_native_hover();
        self.reconcile_devices();
        self.input.pressed_node = self.pressed_node();
        self.input.preview_press = self
            .input
            .preview_press
            .filter(|&(_, h)| self.press_visible(h));
        if self.captured().is_some_and(|h| {
            !self.activatable(h) || (self.scroll_navigation && self.nodes[&h.1].draw.is_none())
        }) {
            self.capture_control(None)
        }
        if self.focused().is_some_and(|h| !self.eligible(h))
            || (self.focused().is_none()
                && self
                    .popup
                    .iter()
                    .rev()
                    .find(|p| p.modal)
                    .is_some_and(|p| self.input.unfocused_modal != Some(p.root)))
        {
            let first = self
                .navigation
                .iter()
                .copied()
                .find(|&d| self.sequential(d));
            self.focus_control(first);
        }
    }
    #[cfg(feature = "window")]
    pub(crate) fn interaction_flags(&self) -> (Option<Handle>, bool, Option<InputModality>) {
        (
            self.input.pointer.and_then(|(x, y)| self.hit_test(x, y)),
            self.input.keyboard,
            self.input.modality,
        )
    }
    fn update_pointer(&mut self, position: Option<(i32, i32)>) {
        self.input.reset_hover();
        if self.input.pointer != position {
            self.input.pointer = position;
            self.sync_native_hover();
        }
    }
    // Submission borrows the display list, so resolve the hit while it is available.
    pub(super) fn sync_native_hover(&mut self) {
        let before = self.input.native_hover;
        let after = if self.input.native_controls.is_empty() {
            None
        } else {
            self.hovered()
                .filter(|h| self.input.native_controls.contains(h))
        };
        if before != after {
            self.input.native_hover = after;
            self.invalidate_control(before);
            self.invalidate_control(after);
        }
    }
    pub(super) fn cancel_pointer_press(&mut self) {
        self.capture_control(None);
        self.input.pressed_node = None;
        self.route_gesture(Input::Cancel, self.clock_now());
    }
    /// Update the physical pointer position.
    pub fn pointer_move(&mut self, x: i32, y: i32) {
        self.update_pointer(Some((x, y)));
        if self.devices_move([x, y]) {
            return;
        }
        if self.grid_drag.is_some() {
            self.grid_motion(x, y);
        } else {
            self.motion(x, y);
        }
    }
    /// Hit-test the current pointer once against the live modal scope.
    /// This target is independent of pointer capture and keyboard focus.
    pub fn hovered(&self) -> Option<Handle> {
        let (x, y) = self.input.pointer?;
        self.hit_test(x, y)
    }
    /// Topmost rendered box at the pointer, including non-interactive nodes.
    /// Respects clipping, transforms and modal scope without changing action routing.
    pub fn hovered_node(&self) -> Option<Handle> {
        let (x, y) = self.input.pointer?;
        self.hit_where(x, y, |h| self.in_scope(h) && !self.hidden(h))
    }
    /// Opt in to retaining style hover across translation animation samples.
    /// Raw hit tests and pointer event routing always use current geometry.
    pub fn set_retained_hover(&mut self, enabled: bool) {
        if self.input.retain_hover != enabled {
            self.input.reset_hover();
            self.input.retain_hover = enabled;
        }
    }
    /// Style target retained across translation or newly enabled pointer hits
    /// until pointer input, scrolling or layout changes.
    pub fn retained_hovered_node(&self) -> Option<Handle> {
        if let Some((hit, old)) = self.input.eligibility_hover
            && self.hovered_node() == Some(hit)
        {
            return old;
        }
        self.input
            .frozen_hover
            .map_or_else(|| self.hovered_node(), |(_, target)| target)
    }
    pub(super) fn sample_hover(&mut self, owner: Handle) {
        if self.input.translating.is_empty() {
            self.input.previous_hit = self.hovered_node();
        }
        if !self.input.translating.contains(&owner) {
            self.input.translating.push(owner);
        }
    }
    pub(super) fn finish_hover(&mut self) {
        if self.input.translating.is_empty() {
            return;
        }
        let old = self.input.previous_hit.take();
        let new = self.hovered_node();
        if old != new {
            let affected = [old, new].into_iter().flatten().find_map(|h| {
                let mut node = Some(h.1);
                while let Some(k) = node {
                    if self.input.translating.contains(&Handle(self.id, k)) {
                        return Some(Handle(self.id, k));
                    }
                    node = self.layout.parent(k);
                }
                None
            });
            if let Some(owner) = affected {
                // A translation must inherit the style target, even when a
                // newly enabled hit was never hovered by a pointer event.
                let prior = self
                    .input
                    .eligibility_hover
                    .filter(|(hit, _)| Some(*hit) == old)
                    .map_or(old, |(_, prior)| prior);
                self.input.frozen_hover.get_or_insert((owner, prior));
            } else {
                self.input.frozen_hover = None;
            }
        }
        self.input.translating.clear();
    }
    /// Original box under the primary press, independent of hover and capture.
    pub fn pressed_node(&self) -> Option<Handle> {
        self.input.pressed_node.filter(|&h| self.press_visible(h))
    }
    fn press_visible(&self, h: Handle) -> bool {
        self.input_scope(h) && !self.hidden(h) && self.nodes[&h.1].draw.is_some()
    }
    /// Style-only press, including a primary mouse down whose default was prevented.
    /// Never use this projection for activation, focus or pointer capture.
    pub fn style_pressed_node(&self) -> Option<Handle> {
        self.input
            .preview_press
            .map(|(_, h)| h)
            .filter(|&h| self.press_visible(h))
            .or_else(|| self.pressed_node())
    }
    /// Clear hover without releasing capture.
    pub fn pointer_leave(&mut self) {
        self.update_pointer(None);
    }
    pub(super) fn cancel_space(&mut self) {
        let old = self.input.space.take();
        self.invalidate_control(old);
    }
    /// After route_key declines an event, apply button and choice defaults. None means
    /// unhandled. For Some(true) dispatch Input::Activate once. Some(false)
    /// consumes the edge without activation.
    pub fn button_key(&mut self, event: &KeyInput) -> Option<bool> {
        let h = self.focused().filter(|h| self.eligible(*h))?;
        if self.nodes[&h.1].disabled || !self.keyboard_activation(h) {
            self.cancel_space();
            return matches!(event.key.as_str(), "Enter" | "Space" | " ").then_some(false);
        }
        let keys = match self.input.activation_keys.get(&h) {
            Some(ActivationKeys::Link) => &Role::Link,
            Some(ActivationKeys::Button) => &Role::Button,
            None => self.semantics(h)?.1,
        };
        let enter = match keys {
            Role::Link => {
                return match event.key.as_str() {
                    "Enter" => Some(event.pressed),
                    " " | "Space" => Some(false),
                    _ => None,
                };
            }
            Role::Button
            | Role::GridCellButton(_)
            | Role::Tab(_)
            | Role::TabUnspecified
            | Role::MenuItem
            | Role::MenuItemCheckbox(_)
            | Role::MenuItemRadio(_) => true,
            Role::Checkbox(_) | Role::CheckboxMixed | Role::Radio(_) | Role::Switch(_) => false,
            _ => return None,
        };
        match event.key.as_str() {
            "Enter" => Some(enter && event.pressed),
            "Space" | " " if event.pressed => {
                if !event.repeat {
                    self.cancel_space();
                    self.input.space = Some(h);
                    self.invalidate_control(Some(h));
                }
                Some(false)
            }
            "Space" | " " => {
                let activate = self.input.space == Some(h);
                self.cancel_space();
                Some(activate)
            }
            _ => None,
        }
    }
    /// Enable the default keyboard focus indicator. Disable only when the
    /// host paints its own indicator. This does not change focus visibility.
    pub fn set_focus_ring(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        let node = self.nodes.get_mut(&h.1).unwrap();
        if node.focus_ring != enabled {
            node.focus_ring = enabled;
            if self.focused() == Some(h) {
                self.invalidate_control(Some(h));
            }
        }
        Ok(())
    }
    /// Opt in to a two-tone automatic web outline on keyboard focus.
    /// This preserves the [Self::set_focus_ring] switch, custom outlines,
    /// native controls, hit testing and layout.
    pub fn set_web_focus_ring(&mut self, h: Handle, enabled: bool) -> Result<(), Error> {
        self.check(h)?;
        if self.nodes[&h.1].web_focus_ring != enabled {
            self.nodes.get_mut(&h.1).unwrap().web_focus_ring = enabled;
            self.invalidate_style(h);
        }
        Ok(())
    }
    pub(super) fn draws_focus_ring(&self, h: Handle) -> bool {
        self.input.keyboard && self.focused() == Some(h) && self.nodes[&h.1].focus_ring
    }
    /// Inspect a live control's interaction flags.
    pub fn control_state(&self, h: Handle) -> Result<ControlState, Error> {
        self.check(h)?;
        Ok(ControlState {
            hover: self.hovered() == Some(h),
            pressed: self.captured() == Some(h) || self.input.space == Some(h),
            focus_visible: self.focused() == Some(h) && self.input.keyboard,
            disabled: self.nodes[&h.1].disabled,
        })
    }
    /// Modifiers of the activation returned by the most recent dispatch.
    /// Copy before dispatching another event. Plain dispatch supplies no modifiers.
    pub fn activation_modifiers(&self) -> ActivationModifiers {
        self.input.activation
    }
    /// Dispatch with the modifier snapshot of this edge. A non-activating event
    /// clears the previous activation, including cancellation and focus changes.
    pub fn dispatch_with_modifiers(
        &mut self,
        event: Input,
        modifiers: ActivationModifiers,
    ) -> Option<Handle> {
        self.dispatch_current(event, modifiers, false)
    }
    /// Apply an unconsumed keyboard Escape without moving the pointer.
    /// Pointer cancellation and window blur still use regular dispatch.
    pub fn dispatch_escape(&mut self) -> Option<Handle> {
        self.dispatch_current(Input::Cancel, Default::default(), true)
    }
    fn dispatch_current(
        &mut self,
        event: Input,
        modifiers: ActivationModifiers,
        escape: bool,
    ) -> Option<Handle> {
        #[cfg(target_arch = "wasm32")]
        let now = self.clocks.time.unwrap_or_default();
        #[cfg(not(target_arch = "wasm32"))]
        let now = clock::now();
        self.dispatch_edge(event, now, modifiers, escape)
    }
    /// Route one event against rendered geometry. Returns an activation exactly once.
    pub fn dispatch(&mut self, event: Input) -> Option<Handle> {
        self.dispatch_with_modifiers(event, Default::default())
    }
    /// Route an event at a specified time for deterministic double-click tests.
    pub fn dispatch_at(&mut self, event: Input, now: clock::Instant) -> Option<Handle> {
        self.dispatch_edge(event, now, Default::default(), false)
    }
    fn dispatch_edge(
        &mut self,
        event: Input,
        now: clock::Instant,
        modifiers: ActivationModifiers,
        escape: bool,
    ) -> Option<Handle> {
        if matches!(event, Input::Blur | Input::Down(..)) {
            self.input.tab_origin = None;
            #[cfg(feature = "text-input")]
            {
                self.input.pending_caret = None;
            }
        }
        if matches!(event, Input::Blur) {
            self.cancel_raw_pointers();
        }
        self.input.activation = ActivationModifiers::default();
        self.clear_on_dismiss = None;
        if event == Input::Cancel && self.drag_offer().is_some() {
            self.cancel_drag();
            return None;
        }
        match event {
            Input::Cancel if self.dismiss_hint() => return None,
            Input::Blur => {
                self.hint_escape = false;
                self.dismiss_hint();
            }
            _ => {}
        }
        // An unhandled key does not release an ordinary mouse press. Keep
        // routing cancellation to keyboard defaults and the editor.
        let keep_press = escape
            && self.popup.is_empty()
            && !self.focused().is_some_and(|h| self.editor_composing(h))
            && self.ordinary_press();
        // Drag and scrollbar handlers may consume either edge before routing.
        match event {
            Input::Down(x, y) => {
                self.note_pointer_source();
                self.update_pointer(Some((x, y)));
                self.input.pressed_node =
                    self.hit_where(x, y, |h| self.input_scope(h) && !self.hidden(h));
            }
            Input::Up(x, y) => {
                self.update_pointer(Some((x, y)));
                self.input.pressed_node = None;
            }
            Input::Cancel | Input::Blur | Input::Tab(_) if !keep_press => {
                self.input.preview_press = None;
                self.input.pressed_node = None;
            }
            _ => {}
        }
        if self.device_edge(event, now) || (!keep_press && self.route_gesture(event, now)) {
            return None;
        }
        let keyboard = self.input.keyboard;
        match event {
            Input::Down(x, y) if keyboard => {
                // A blank press updates the input source, but does not
                // establish pointer focus. A later restoration still uses
                // the visibility of the most recent focus transfer.
                let target = self.anchored_trigger(x, y).or_else(|| {
                    self.hit_test(x, y)
                        .and_then(|h| self.pointer_focus_target(h))
                });
                if target.is_some() && target != self.focused() {
                    self.input.keyboard = false;
                }
            }
            Input::Tab(_) | Input::Activate => {
                self.input.modality = Some(InputModality::Keyboard);
                self.input.keyboard = true;
            }
            Input::Focus(_) => self.input.keyboard = true,
            Input::Blur => self.pointer_leave(),
            Input::Cancel if !escape => self.pointer_leave(),
            _ => {}
        }
        if keyboard != self.input.keyboard {
            self.invalidate_control(self.focused());
        }
        self.record(Event::Input(event));
        let action = self.route_input(event, keep_press, modifiers).filter(|&h| {
            self.activatable(h)
                && (matches!(event, Input::Up(..)) || !self.input.pointer_click.contains(&h))
        });
        if let Some(h) = action {
            if self.veto_activation(h, event, modifiers) {
                return None;
            }
            self.input.activation = modifiers;
            if let Some(&within) = self.input.backdrops.get(&h) {
                self.clear_on_dismiss = self
                    .popup
                    .last()
                    .filter(|p| p.viewport)
                    .map(|p| (p.root, within));
            }
            self.record(Event::Activate(h));
        }
        action
    }
    /// Include mounted descendants of scroll areas (including programmatically
    /// scrollable hidden overflow boxes) in keyboard navigation
    /// when clipped, and preserve targets clipped only by an invertible transform.
    /// Hosts can reveal newly focused controls after layout.
    /// Does not change hit testing or scroll on manual viewport changes.
    pub fn set_scroll_navigation(&mut self, enabled: bool) {
        if self.scroll_navigation != enabled {
            self.scroll_navigation = enabled;
            self.dirty.invalidate();
        }
    }

    /// Set a one-shot sequential navigation origin without moving focus.
    /// With no focused control, Tab starts after this subtree and reverse Tab
    /// includes its last candidate. None clears the origin. An absent subtree
    /// falls back to the usual boundary. Focus, pointer down and blur reset it.
    pub fn set_tab_origin_after(&mut self, root: Option<Handle>) -> Result<(), Error> {
        if let Some(h) = root {
            self.check(h)?;
        }
        self.input.tab_origin = root
            .filter(|_| self.focused().is_none())
            .map(TabOrigin::After);
        Ok(())
    }

    /// Direct the next Tab in either direction to the last eligible tab stop.
    /// Resolve against the current navigation order at traversal time. This
    /// neither moves nor overrides focus. Focus, pointer down, blur and
    /// `set_tab_origin_after(None)` discard the pending origin.
    pub fn set_tab_origin_end(&mut self) {
        if self.focused().is_none() {
            self.input.tab_origin = Some(TabOrigin::End);
        }
    }

    /// Start sequential navigation just before an unfocusable node
    /// pressed by the pointer. Off by default. Does not change tab boundaries.
    pub fn set_pointer_tab_origin(&mut self, enabled: bool) {
        self.input.pointer_tab_origin = enabled;
        if !enabled && matches!(self.input.tab_origin, Some(TabOrigin::Before(_))) {
            self.input.tab_origin = None;
        }
    }

    /// When a focused control becomes disabled and loses focus eligibility,
    /// clear focus and resume sequential navigation from its position.
    /// By default the first eligible control receives focus instead.
    pub fn set_disabled_blur(&mut self, enabled: bool) {
        self.input.disabled_blur = enabled;
    }

    pub(super) fn blur_on_disable(&mut self, h: Handle) {
        if self.input.disabled_blur && self.focused() == Some(h) && !self.focusable_disabled(h) {
            self.focus_control(None);
            self.input.tab_origin = Some(TabOrigin::Disabled(h));
            self.input.unfocused_modal = self.popup.iter().rev().find(|p| p.modal).map(|p| p.root);
        }
    }

    fn take_tab_gap(&mut self, backwards: bool) -> Option<usize> {
        let root = match self.input.tab_origin.take()? {
            TabOrigin::End => return Some(self.navigation.len()),
            TabOrigin::Before(h) => return self.navigation.iter().position(|&node| node == h),
            TabOrigin::Disabled(h) => {
                return self
                    .navigation
                    .iter()
                    .position(|&node| node == h)
                    .map(|i| i + usize::from(!backwards));
            }
            TabOrigin::After(h) => h,
        };
        self.navigation
            .iter()
            .rposition(|h| {
                let mut key = Some(h.1);
                while let Some(k) = key {
                    if k == root.1 {
                        return true;
                    }
                    key = self.layout.parent(k);
                }
                false
            })
            .map(|i| i + 1)
    }

    /// Set the scene policy. Modal focus scopes always cycle.
    pub fn set_tab_boundary(&mut self, boundary: TabBoundary) {
        self.input.boundary = boundary;
    }
    /// Consume the last exit request. True means reverse traversal.
    pub fn take_tab_exit(&mut self) -> Option<bool> {
        self.input.tab_exit.take()
    }
    fn route_input(
        &mut self,
        event: Input,
        keep_press: bool,
        _modifiers: ActivationModifiers,
    ) -> Option<Handle> {
        if !self.popup.is_empty() {
            match event {
                Input::Tab(_) if self.dismiss_on_tab() => {
                    self.dismiss_chain_with(PopupCloseReason::Tab);
                }
                Input::Cancel => {
                    if !self.popup.last()?.manual {
                        self.request_popup_cancel();
                    }
                    return None;
                }
                Input::Blur => {
                    while self.popup.last().is_some_and(|p| !p.viewport && !p.manual) {
                        self.dismiss_with(PopupCloseReason::Blur);
                    }
                }
                Input::Down(x, y) if self.outside(x, y) => {
                    let mut restore_blank = self.independent_popup();
                    loop {
                        let modal = self.popup.last().unwrap().modal;
                        let parent = self.popup_parent();
                        restore_blank &= self.dismiss_outside();
                        if modal {
                            return None;
                        }
                        if parent.is_none() || self.active_popup() != parent || !self.outside(x, y)
                        {
                            break;
                        }
                    }
                    if restore_blank && self.hit_test(x, y).is_none() {
                        return None;
                    }
                }
                _ => {}
            }
        }
        if let Input::Focus(h) = event
            && self.dirty.pending()
            && self.check(h).is_ok()
        {
            self.resolve_layout(&mut Stats::default()).ok()?;
        }
        match event {
            Input::Down(x, y) => {
                let h = self.hit_test(x, y);
                if let Some(owner) = self.anchored_trigger(x, y) {
                    self.focus_control(Some(owner));
                } else {
                    #[cfg(feature = "text-input")]
                    let defer = self.focused() == h
                        && self.router.extent == 1
                        && _modifiers == ActivationModifiers::default();
                    self.focus_control(h.and_then(|v| self.pointer_focus_target(v)));
                    // A backdrop may request dismissal without closing the modal.
                    // Preserve the empty focus across layout, not a dismissal intent.
                    if self.focused().is_none()
                        && let Some(hit) = h
                        && self.input.backdrops.get(&hit) == Some(&true)
                        && let Some(layer) = self.popup.last()
                        && layer.modal
                        && layer.viewport
                        && self.popup_contains(layer.root, hit)
                    {
                        self.input.unfocused_modal = Some(layer.root);
                    }
                    // A pointer action can have a hit without a focusable owner.
                    if self.input.pointer_tab_origin
                        && self.focused().is_none()
                        && !h.is_some_and(|v| self.focus_role(v))
                    {
                        self.input.tab_origin = self.input.pressed_node.map(TabOrigin::Before);
                    }
                    #[cfg(feature = "text-input")]
                    if h.is_some() && self.focused() == h {
                        self.place_pointer_caret(x, y, false, defer);
                    }
                    #[cfg(feature = "text-input")]
                    if self.router.extent > 1
                        && let Some(target) = h
                        && self.focused() == h
                    {
                        self.expand_editor_click(target, self.router.extent == 3);
                    }
                }
                self.capture_control(h.filter(|&v| self.activatable(v)));
            }
            Input::Up(x, y) => {
                let h = self.captured();
                #[cfg(feature = "text-input")]
                if let Some(owner) = h
                    && let Some(at) = self.take_pending_caret(owner)
                {
                    let _ = self.set_editor_selection(owner, at, at);
                }
                self.capture_control(None);
                return h.filter(|h| self.hit_test(x, y) == Some(*h));
            }
            Input::Cancel => {
                self.cancel_space();
                if !keep_press {
                    self.capture_control(None);
                }
                #[cfg(feature = "text-input")]
                self.edit(Edit::Cancel);
            }
            Input::Blur => {
                self.capture_control(None);
                self.focus_control(None);
            }
            Input::Click(h) if !self.interactive_role(h) => return None,
            Input::Click(h) if self.activatable(h) && !self.eligible(h) => return Some(h),
            Input::Focus(h) | Input::Click(h) if self.eligible(h) => {
                self.focus_control_from(Some(h), matches!(event, Input::Focus(_)));
                if matches!(event, Input::Click(_)) {
                    return Some(h);
                }
            }
            Input::Tab(reverse) => {
                self.capture_control(None);
                let n = self.navigation.len();
                let current = self
                    .navigation
                    .iter()
                    .position(|&h| Some(h) == self.focused());
                // Only the search direction changes. Boundary notifications
                // still report the key direction when there are no candidates.
                let backwards = reverse
                    || (current.is_none() && matches!(self.input.tab_origin, Some(TabOrigin::End)));
                let gap = self.take_tab_gap(backwards);
                let start = current.unwrap_or_else(|| {
                    let edge = gap.unwrap_or(n);
                    if backwards {
                        edge
                    } else {
                        edge.checked_sub(1).unwrap_or_else(|| n.saturating_sub(1))
                    }
                });
                self.input.tab_exit = None;
                let scope = self.overlay_tab_scope();
                let policy = if scope.is_some() || self.popup.iter().any(|p| p.modal) {
                    TabBoundary::Cycle
                } else {
                    self.input.boundary
                };
                let count = match (current, gap, policy) {
                    (None, Some(edge), TabBoundary::Stop | TabBoundary::Exit) => {
                        if backwards {
                            edge
                        } else {
                            n - edge
                        }
                    }
                    (Some(i), _, TabBoundary::Stop | TabBoundary::Exit) => {
                        if backwards {
                            i
                        } else {
                            n - i - 1
                        }
                    }
                    _ => n,
                };
                let target = (1..=count)
                    .map(|offset| {
                        let i = if backwards {
                            (start + n - offset) % n
                        } else {
                            (start + offset) % n
                        };
                        self.navigation[i]
                    })
                    .find(|&h| {
                        scope.is_none_or(|root| self.popup_contains(root, h)) && self.sequential(h)
                    });
                if let Some(target) = target {
                    #[cfg(feature = "text-input")]
                    let entering = self.focused() != Some(target);
                    self.focus_control(Some(target));
                    #[cfg(feature = "text-input")]
                    if entering && self.editor(target).is_some_and(|e| !e.is_multiline()) {
                        self.edit(Edit::All);
                    }
                } else if policy == TabBoundary::Exit {
                    self.focus_control(None);
                    self.input.tab_exit = Some(reverse);
                }
            }
            Input::Activate => {
                return self
                    .focused()
                    .filter(|h| self.eligible(*h) && self.keyboard_activation(*h));
            }
            _ => {}
        }
        None
    }
}

/// Independent modifier flags at activation, without platform shortcut remapping.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActivationModifiers {
    /// Shift.
    pub shift: bool,
    /// Control.
    pub ctrl: bool,
    /// Alt or Option.
    pub alt: bool,
    /// Windows or Command.
    pub meta: bool,
}

impl Interaction {
    pub(super) fn release_hover_layer(&mut self, owner: Handle) {
        self.translating.retain(|h| *h != owner);
        if self.frozen_hover.is_some_and(|(h, _)| h == owner) {
            self.frozen_hover = None;
        }
    }
    pub(super) fn reset_hover(&mut self) {
        self.eligibility_hover = None;
        self.frozen_hover = None;
        self.translating.clear();
        self.previous_hit = None;
    }
    pub(super) fn tracks_hover(&self) -> bool {
        self.retain_hover && self.pointer.is_some()
    }
}
