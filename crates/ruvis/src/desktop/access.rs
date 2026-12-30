use crate::ui::{AriaSort, Input, Role, Scene};
use accesskit::{Action, ActionRequest, Node, Rect, TreeId, TreeInfo, TreeUpdate};
use std::prelude::rust_2021::*;
pub(super) fn tree(scene: &Scene, title: &str) -> TreeUpdate {
    let id = scene.root().access_id();
    let mut root = Node::new(accesskit::Role::Window);
    root.set_label(title);
    let mut nodes: Vec<(accesskit::NodeId, Node)> = Vec::new();
    let mut indices = std::collections::HashMap::<_, usize>::new();
    #[cfg(feature = "text-input")]
    let mut runs = Vec::new();
    let scope = scene.manual_access_scope();
    for h in scene.semantic_order() {
        if h == scene.root()
            || !scene.in_scope(h)
            || !scene.in_manual_access_scope(h, scope)
            || scene.accessibility_hidden(h)
        {
            continue;
        }
        let mut push = |mut n: Node| {
            if let Some(clip) = scene
                .clip_bounds(h)
                .ok()
                .flatten()
                .or_else(|| scene.semantic_bounds(h).ok().flatten())
            {
                let [x0, y0, x1, y1] = clip.edges().map(f64::from);
                n.set_bounds(Rect { x0, y0, x1, y1 });
            } else if let Ok(Some([x, y, w, height])) = scene.scroll_layout_bounds(h) {
                let scale = scene.scale_factor() as f64;
                n.set_bounds(Rect {
                    x0: x as f64 * scale,
                    y0: y as f64 * scale,
                    x1: (x + w) as f64 * scale,
                    y1: (y + height) as f64 * scale,
                });
            }
            let key = h.access_id();
            if let Some(i) = scene.semantic_parent(h).and_then(|p| indices.get(&p)) {
                // AccessKit stores the sibling count on the owning collection.
                if n.role() == accesskit::Role::TreeItem
                    && let Some(size) = scene.tree_position(h).2
                    && size > 0
                {
                    nodes[*i].1.set_size_of_set(size as usize);
                }
                nodes[*i].1.push_child(key)
            } else {
                root.push_child(key)
            }
            indices.insert(h, nodes.len());
            nodes.push((key, n));
        };
        let Some((label, role)) = scene.semantics(h) else {
            if let Some(text) = scene.static_text_leaf(h) {
                let mut n = Node::new(accesskit::Role::Label);
                n.set_value(text);
                push(n);
            }
            continue;
        };
        let mut n = Node::new(match role {
            Role::Menu => accesskit::Role::Menu,
            Role::MenuItem => accesskit::Role::MenuItem,
            Role::MenuItemCheckbox(_) => accesskit::Role::MenuItemCheckBox,
            Role::MenuItemRadio(_) => accesskit::Role::MenuItemRadio,
            Role::Separator => accesskit::Role::Splitter,
            Role::Tab(_) | Role::TabUnspecified => accesskit::Role::Tab,
            Role::Toolbar => accesskit::Role::Toolbar,
            Role::Note => accesskit::Role::Note,
            Role::TabList => accesskit::Role::TabList,
            Role::TabPanel => accesskit::Role::TabPanel,
            Role::Region => accesskit::Role::Region,
            Role::RadioGroup => accesskit::Role::RadioGroup,
            Role::ProgressBar => accesskit::Role::ProgressIndicator,
            Role::Checkbox(_) | Role::CheckboxMixed => accesskit::Role::CheckBox,
            Role::Select(_) => accesskit::Role::ComboBox,
            Role::Tree => accesskit::Role::Tree,
            Role::TreeItem => accesskit::Role::TreeItem,
            Role::ListBox => accesskit::Role::ListBox,
            Role::OptionUnspecified | Role::Option(_) => accesskit::Role::ListBoxOption,
            Role::Generic => accesskit::Role::GenericContainer,
            Role::Group => accesskit::Role::Group,
            Role::Label => accesskit::Role::Label,
            Role::Heading(_) => accesskit::Role::Heading,
            Role::Link => accesskit::Role::Link,
            Role::Navigation => accesskit::Role::Navigation,
            Role::List => accesskit::Role::List,
            Role::ListItem => accesskit::Role::ListItem,
            Role::Form => accesskit::Role::Form,
            Role::Dialog => accesskit::Role::Dialog,
            Role::AlertDialog => accesskit::Role::AlertDialog,
            Role::Tooltip => accesskit::Role::Tooltip,
            Role::Alert => accesskit::Role::Alert,
            Role::Image => accesskit::Role::Image,
            #[cfg(feature = "text-input")]
            Role::TextInput if scene.editor(h).is_some_and(|e| e.is_multiline()) => {
                accesskit::Role::MultilineTextInput
            }
            #[cfg(feature = "text-input")]
            Role::TextInput if scene.editor(h).is_some_and(|e| e.is_password()) => {
                accesskit::Role::PasswordInput
            }
            Role::TextInput => accesskit::Role::TextInput,
            Role::SearchBox => accesskit::Role::SearchInput,
            Role::EditableComboBox => accesskit::Role::EditableComboBox,
            Role::Slider => accesskit::Role::Slider,
            Role::SpinButton => accesskit::Role::SpinButton,
            Role::ScrollArea => accesskit::Role::ScrollView,
            Role::Grid(_) => accesskit::Role::Grid,
            Role::Table(_) => accesskit::Role::Table,
            Role::RowGroup => accesskit::Role::RowGroup,
            Role::Row(_) => accesskit::Role::Row,
            Role::Cell(_)
                if scene
                    .semantic_parent(h)
                    .and_then(|r| scene.semantic_parent(r))
                    .and_then(|p| scene.semantics(p))
                    .is_some_and(|(_, v)| matches!(v, Role::Grid(_))) =>
            {
                accesskit::Role::GridCell
            }
            Role::GridCellButton(_) | Role::GridCell(_) => accesskit::Role::GridCell,
            Role::Cell(_) => accesskit::Role::Cell,
            Role::RowHeader(_) => accesskit::Role::RowHeader,
            Role::ColumnHeader(_) | Role::GridColumnHeader(_) => accesskit::Role::ColumnHeader,
            Role::Button => accesskit::Role::Button,
            Role::Radio(_) => accesskit::Role::RadioButton,
            Role::Switch(_) => accesskit::Role::Switch,
        });
        fn cell_position(n: &mut accesskit::Node, range: &crate::ui::GridRange) {
            let [r, c] = range.start;
            n.set_row_index(r);
            n.set_column_index(c);
            n.set_row_span(range.end[0] - r);
            n.set_column_span(range.end[1] - c);
        }
        match role {
            Role::Table([rows, cols]) | Role::Grid([rows, cols]) => {
                n.set_row_count(*rows);
                n.set_column_count(*cols);
            }
            Role::Row(index) => n.set_row_index(*index),
            Role::Cell(cell)
            | Role::GridCellButton(cell)
            | Role::RowHeader(cell)
            | Role::ColumnHeader(cell) => {
                cell_position(&mut n, &cell.range);
            }
            Role::GridCell(range) | Role::GridColumnHeader(range) => cell_position(&mut n, range),
            _ => {}
        }
        if matches!(role, Role::Dialog | Role::AlertDialog) && scene.aria_modal(h) == Some(true) {
            n.set_modal();
        }
        if *role == Role::Alert {
            n.set_live(accesskit::Live::Assertive);
        }
        if let Role::Heading(level) = role {
            n.set_level((*level).into());
        }
        if let Some(v) = scene.spin_value(h) {
            if let Some(min) = v.min {
                n.set_min_numeric_value(min);
            }
            if let Some(max) = v.max {
                n.set_max_numeric_value(max);
            }
            if let Some(now) = v.now {
                n.set_numeric_value(now);
            }
        }
        if let Some(v) = scene.slider(h) {
            n.set_min_numeric_value(v.min);
            n.set_max_numeric_value(v.max);
            n.set_numeric_value(v.now);
            n.set_orientation(if v.vertical {
                accesskit::Orientation::Vertical
            } else {
                accesskit::Orientation::Horizontal
            });
            if let Some(text) = &v.value_text {
                n.set_value(text.as_str());
            }
        }
        if let Role::ProgressBar = role
            && let Some((value, max)) = scene.progress(h)
        {
            n.set_min_numeric_value(0.);
            n.set_max_numeric_value(max);
            if let Some(v) = value {
                n.set_numeric_value(v);
            }
        }
        // AccessKit expresses a toggle button as a button with a toggled state.
        if matches!(role, Role::Button)
            && let Some(value) = scene.aria_pressed(h)
        {
            n.set_toggled(value.into());
        }
        if let Role::CheckboxMixed = role {
            n.set_toggled(accesskit::Toggled::Mixed);
        }
        if matches!(
            role,
            Role::Separator | Role::Toolbar | Role::TabList | Role::RadioGroup
        ) && let Some(vertical) = scene.orientation_vertical(h)
        {
            n.set_orientation(if vertical {
                accesskit::Orientation::Vertical
            } else {
                accesskit::Orientation::Horizontal
            });
        }
        // AccessKit has no explicit unsorted value. Each update builds a fresh node.
        match scene.aria_sort(h) {
            Some(AriaSort::Ascending) => n.set_sort_direction(accesskit::SortDirection::Ascending),
            Some(AriaSort::Descending) => {
                n.set_sort_direction(accesskit::SortDirection::Descending)
            }
            Some(AriaSort::Other) => n.set_sort_direction(accesskit::SortDirection::Other),
            Some(AriaSort::None) | None => {}
        }
        if matches!(role, Role::Tree) {
            n.set_orientation(accesskit::Orientation::Vertical);
        }
        if matches!(role, Role::TreeItem) {
            use crate::ui::AriaChecked;
            let (level, position, _) = scene.tree_position(h);
            if let Some(v) = level {
                n.set_level(v - 1);
            }
            if let Some(v) = position {
                n.set_position_in_set(v - 1);
            }
            if let Some(v) = scene.aria_checked(h) {
                n.set_toggled(match v {
                    AriaChecked::Mixed => accesskit::Toggled::Mixed,
                    AriaChecked::True => true.into(),
                    AriaChecked::False => false.into(),
                });
            }
        }
        if let Some(selected) = scene.accessible_selected(h) {
            n.set_selected(selected);
        }
        if scene.aria_multiselectable(h) == Some(true) {
            n.set_multiselectable();
        }
        if scene.busy(h) == Some(true) {
            n.set_busy();
        }
        if let Some(v) = scene.expanded(h) {
            n.set_expanded(v);
        }
        if scene.required(h) {
            n.set_required();
        }
        if let Some(text) = scene.accessible_description(h) {
            n.set_description(text);
        }
        if let Some(mode) = scene.aria_autocomplete(h) {
            use crate::ui::AriaAutoComplete as Mode;
            match mode {
                Mode::None => {}
                Mode::Inline => n.set_auto_complete(accesskit::AutoComplete::Inline),
                Mode::List => n.set_auto_complete(accesskit::AutoComplete::List),
                Mode::Both => n.set_auto_complete(accesskit::AutoComplete::Both),
            }
        }
        if scene.has_popup(h) {
            n.set_has_popup(accesskit::HasPopup::Menu);
        } else if matches!(role, Role::Select(_) | Role::EditableComboBox) {
            n.set_has_popup(accesskit::HasPopup::Listbox);
        }
        if let Some(value) = scene.role_description(h) {
            n.set_role_description(value);
        }
        if let Role::Checkbox(v)
        | Role::Radio(v)
        | Role::Switch(v)
        | Role::MenuItemCheckbox(v)
        | Role::MenuItemRadio(v) = role
        {
            n.set_toggled((*v).into())
        }
        if !label.trim().is_empty() {
            n.set_label(label);
        }
        if let Some(current) = scene.aria_current(h) {
            use crate::ui::AriaCurrent;
            n.set_aria_current(match current {
                AriaCurrent::Page => accesskit::AriaCurrent::Page,
                AriaCurrent::Step => accesskit::AriaCurrent::Step,
                AriaCurrent::Location => accesskit::AriaCurrent::Location,
                AriaCurrent::Date => accesskit::AriaCurrent::Date,
                AriaCurrent::Time => accesskit::AriaCurrent::Time,
                AriaCurrent::True => accesskit::AriaCurrent::True,
                AriaCurrent::False => accesskit::AriaCurrent::False,
            });
        }
        if scene.grid(h).is_some() && !scene.control_state(h).is_ok_and(|s| s.disabled) {
            for a in [
                Action::ScrollDown,
                Action::ScrollUp,
                Action::ScrollLeft,
                Action::ScrollRight,
            ] {
                n.add_action(a)
            }
        }
        #[cfg(feature = "text-input")]
        if let Some(e) = scene.editor(h) {
            if !e.is_password()
                && !e.is_read_only()
                && !e.composing()
                && scene.control_state(h).is_ok_and(|s| !s.disabled)
                && (scene.spin_value(h).is_none() || !scene.accessible_disabled(h))
            {
                n.add_action(Action::SetValue);
            }
            if !e.is_password()
                && !e.composing()
                && let Ok(Some(clip)) = scene.clip_bounds(h)
                && let Some((children, range)) = text_runs(scene, h, e, clip.edges())
            {
                for (id, run) in children {
                    n.push_child(id);
                    runs.push((id, run));
                }
                n.set_text_selection(range);
                if !scene.control_state(h).is_ok_and(|s| s.disabled) {
                    n.add_action(Action::SetTextSelection);
                }
            }
            if let Some(hint) = e.placeholder() {
                n.set_placeholder(hint);
            }
            if e.is_read_only() {
                n.set_read_only();
            }
        }
        if scene.is_invalid(h) {
            n.set_invalid(accesskit::Invalid::True);
        }
        if let Some(value) = scene.accessible_value(h) {
            n.set_value(value);
        }
        if scene.accessible_disabled(h) {
            n.set_disabled();
        }
        if scene.control_state(h).is_ok_and(|s| s.disabled) {
            if scene.focus_role(h) && scene.focusable_disabled(h) {
                n.add_action(Action::Focus);
            }
        } else {
            if scene.focus_role(h) {
                n.add_action(Action::Focus);
            }
            if matches!(role, Role::Slider) {
                if scene.has_slider_request(h) {
                    for a in [Action::Increment, Action::Decrement, Action::SetValue] {
                        n.add_action(a);
                    }
                }
            } else if role.interactive() && !matches!(role, Role::Grid(_)) {
                n.add_action(Action::Click);
            }
        }
        push(n);
    }
    #[cfg(feature = "text-input")]
    nodes.extend(runs);
    // Reparent only projected nodes. Check cycles again because filtering
    // and DOM changes may have changed ancestry since registration.
    let mut owners: Vec<_> = indices
        .iter()
        .filter_map(|(&h, &i)| {
            let targets = scene.aria_owns(h);
            (!targets.is_empty()).then_some((i, targets))
        })
        .collect();
    if !owners.is_empty() {
        owners.sort_unstable_by_key(|o| o.0);
        let mut parents = std::collections::HashMap::new();
        for (i, (_, n)) in nodes.iter().enumerate() {
            for &child in n.children() {
                parents.insert(child, i);
            }
        }
        for (index, targets) in owners {
            for target in targets {
                if !indices.contains_key(target) {
                    continue;
                }
                let child = target.access_id();
                let mut cursor = Some(index);
                while let Some(i) = cursor {
                    if nodes[i].0 == child {
                        break;
                    }
                    cursor = parents.get(&nodes[i].0).copied();
                }
                if cursor.is_some() {
                    continue;
                }
                let old = match parents.insert(child, index) {
                    Some(i) => &mut nodes[i].1,
                    None => &mut root,
                };
                let kept: Vec<_> = old
                    .children()
                    .iter()
                    .copied()
                    .filter(|&c| c != child)
                    .collect();
                old.set_children(kept);
                nodes[index].1.push_child(child);
            }
        }
    }
    // Targets may occur later in paint order. Never emit dangling AX references.
    for (&owner, &index) in &indices {
        for target in scene.controls_list(owner) {
            if indices.contains_key(target) {
                nodes[index].1.push_controlled(target.access_id());
            }
        }
        if let Some(item) = scene.active_descendant(owner)
            && indices.contains_key(&item)
        {
            nodes[index].1.set_active_descendant(item.access_id());
        }
    }
    if let Some((message, urgent, sequence)) = scene.announcement()
        && !message.is_empty()
    {
        let aid = accesskit::NodeId(u64::MAX - (sequence & 1));
        let mut live = Node::new(accesskit::Role::Label);
        live.set_live(if urgent {
            accesskit::Live::Assertive
        } else {
            accesskit::Live::Polite
        });
        live.set_value(message);
        root.push_child(aid);
        nodes.push((aid, live));
    }
    nodes.push((id, root));
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(id)),
        tree_id: TreeId::ROOT,
        focus: scene
            .focused()
            .filter(|h| indices.contains_key(h))
            .unwrap_or(scene.root())
            .access_id(),
    }
}
#[cfg(feature = "text-input")]
fn run_id(h: crate::ui::Handle) -> accesskit::NodeId {
    accesskit::NodeId(h.access_id().0 ^ (1u64 << 63))
}
#[cfg(feature = "text-input")]
type AccessibleRuns = (Vec<(accesskit::NodeId, Node)>, accesskit::TextSelection);
#[cfg(feature = "text-input")]
fn text_runs(
    scene: &Scene,
    h: crate::ui::Handle,
    e: &crate::ui::Editor,
    edges: [i32; 4],
) -> Option<AccessibleRuns> {
    use unicode_segmentation::UnicodeSegmentation;
    let mut ranges = scene
        .editor_lines(h)
        .unwrap_or_else(|| std::iter::once(0..e.text().len()).collect());
    // The first and last accessibility runs own the unmaterialized prefix
    // and suffix. Never lose an offscreen selection anchor, or invent boxes.
    ranges.first_mut()?.start = 0;
    ranges.last_mut()?.end = e.text().len();
    let boxes = scene.accessible_text_boxes(h).unwrap_or_default();
    let mut rows = Vec::new();
    let mut rest = boxes.as_slice();
    for (i, r) in ranges.iter().enumerate() {
        let id = if i == 0 {
            run_id(h)
        } else {
            accesskit::NodeId(*e.extra_rows.get(i - 1)?)
        };
        let mut run = Node::new(accesskit::Role::TextRun);
        let part = &e.text()[r.clone()];
        run.set_value(part);
        let lengths = part
            .graphemes(true)
            .map(|g| u8::try_from(g.len()).ok())
            .collect::<Option<Vec<_>>>()?;
        let (cells, next) = rest.split_at(rest.partition_point(|c| c.0 < r.end));
        rest = next;
        let bounds = cells
            .iter()
            .map(|c| c.1.edges())
            .reduce(|a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            })
            .unwrap_or(if ranges.len() == 1 {
                edges
            } else {
                [edges[0], edges[1], edges[0], edges[1]]
            });
        let [x0, y0, x1, y1] = bounds.map(f64::from);
        run.set_bounds(Rect { x0, y0, x1, y1 });
        let newline = part.ends_with('\n') && cells.len() + 1 == lengths.len();
        if !cells.is_empty() && (cells.len() == lengths.len() || newline) {
            run.set_character_positions(
                cells
                    .iter()
                    .map(|(_, r)| (r.edges()[0] - bounds[0]) as f32)
                    .chain(newline.then_some((bounds[2] - bounds[0]) as f32))
                    .collect::<Vec<_>>(),
            );
            run.set_character_widths(
                cells
                    .iter()
                    .map(|(_, r)| (r.edges()[2] - r.edges()[0]) as f32)
                    .chain(newline.then_some(0.))
                    .collect::<Vec<_>>(),
            );
        }
        run.set_character_lengths(lengths);
        rows.push((id, run));
    }
    let [anchor, focus] = e.selection_offsets().map(|at| {
        let row = ranges.partition_point(|r| r.start <= at).saturating_sub(1);
        accesskit::TextPosition {
            node: rows[row].0,
            character_index: e.text()[ranges[row].start..at].graphemes(true).count(),
        }
    });
    Some((rows, accesskit::TextSelection { anchor, focus }))
}
pub(super) fn range_action(scene: &mut Scene, req: &ActionRequest) -> bool {
    #[cfg(feature = "text-input")]
    use unicode_segmentation::UnicodeSegmentation;
    if req.target_tree != TreeId::ROOT {
        return false;
    }
    let Some(h) = scene
        .display_list()
        .iter()
        .find(|d| d.node.access_id() == req.target_node)
        .map(|d| d.node)
    else {
        return false;
    };
    if scene.accessibility_hidden(h)
        || !scene.input_scope(h)
        || !scene.in_manual_access_scope(h, scene.manual_access_scope())
        || !scene.control_state(h).is_ok_and(|s| !s.disabled)
    {
        return false;
    }
    if scene.slider(h).is_some() {
        use crate::ui::SliderRequest;
        let request = match (req.action, &req.data) {
            (Action::Increment, _) => SliderRequest::Increment,
            (Action::Decrement, _) => SliderRequest::Decrement,
            (Action::SetValue, Some(accesskit::ActionData::NumericValue(v))) => {
                SliderRequest::SetValue(*v)
            }
            _ => return false,
        };
        return scene.request_slider(h, request);
    }
    if scene.grid(h).is_some() {
        let Some((x, _)) = scene.horizontal_range(h) else {
            return false;
        };
        let Some((y, _)) = scene.scroll_range(h) else {
            return false;
        };
        let Ok(Some([_, _, w, t])) = scene.layout_bounds(h) else {
            return false;
        };
        let (dx, dy) = match req.action {
            Action::ScrollLeft => (-w, 0.),
            Action::ScrollRight => (w, 0.),
            Action::ScrollUp => (0., -t),
            Action::ScrollDown => (0., t),
            _ => return false,
        };
        return scene.scroll_xy(h, x + dx as f64, y + dy as f64).is_ok();
    }
    #[cfg(not(feature = "text-input"))]
    {
        false
    }
    #[cfg(feature = "text-input")]
    {
        let Some(e) = scene
            .editor(h)
            .filter(|e| !e.is_password() && !e.composing())
        else {
            return false;
        };
        if req.action == Action::SetValue {
            let spin = scene.spin_value(h);
            if spin.is_some() && scene.accessible_disabled(h) {
                return false;
            }
            return match (&req.data, spin) {
                (Some(accesskit::ActionData::Value(v)), _) => {
                    scene.set_accessible_editor_value(h, v)
                }
                // RangeValue is only advertised for a present numeric value.
                // Recheck stale requests and leave model acceptance to the host.
                (Some(accesskit::ActionData::NumericValue(v)), Some(range))
                    if range.now.is_some()
                        && v.is_finite()
                        && range.min.is_none_or(|min| *v >= min)
                        && range.max.is_none_or(|max| *v <= max) =>
                {
                    scene.set_accessible_editor_value(h, &v.to_string())
                }
                _ => false,
            };
        }
        if req.action != Action::SetTextSelection {
            return false;
        }
        let Some(accesskit::ActionData::SetTextSelection(s)) = &req.data else {
            return false;
        };
        let byte = |pos: accesskit::TextPosition| {
            let row = if pos.node == run_id(h) {
                0
            } else {
                1 + e.extra_rows.iter().position(|id| *id == pos.node.0)?
            };
            let start = if row == 0 {
                0
            } else {
                *e.row_offsets.get(row)?
            };
            let end = e
                .row_offsets
                .get(row + 1)
                .copied()
                .unwrap_or(e.text().len());
            e.text()[start..end]
                .grapheme_indices(true)
                .map(|v| start + v.0)
                .chain([end])
                .nth(pos.character_index)
        };
        let (Some(a), Some(b)) = (byte(s.anchor), byte(s.focus)) else {
            return false;
        };
        scene.set_editor_selection(h, a, b).is_ok()
    }
}
pub(super) fn input(scene: &Scene, req: ActionRequest) -> Option<Input> {
    if req.target_tree != TreeId::ROOT {
        return None;
    }
    let h = scene
        .display_list()
        .iter()
        .find(|d| d.node.access_id() == req.target_node)?
        .node;
    if scene.accessibility_hidden(h)
        || !scene.input_scope(h)
        || !scene.in_manual_access_scope(h, scene.manual_access_scope())
    {
        return None;
    }
    if scene.control_state(h).ok()?.disabled
        && !(req.action == Action::Focus && scene.focusable_disabled(h))
    {
        return None;
    }
    match req.action {
        Action::Click
            if scene.semantics(h)?.1.interactive()
                && !matches!(scene.semantics(h)?.1, Role::Slider) =>
        {
            Some(Input::Click(h))
        }
        Action::Focus if scene.focus_role(h) => Some(Input::Focus(h)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Visual, taffy::prelude::*};
    #[test]
    fn manual_trap_projects_modal_dialog_only_and_restores_owner() {
        let mut s = Scene::new(320, 200, 1.).unwrap();
        let owner = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.control(owner, "Owner", Role::Button).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Focus(owner));
        let layer = s
            .anchored_overlay(owner, 120., 64., 0., Visual::Empty, false, false)
            .unwrap();
        s.set_overlay_manual(layer, true).unwrap();
        let dialog = s.append(layer, box_style(), Visual::Empty).unwrap();
        s.control(dialog, "Tips", Role::Dialog).unwrap();
        let item = s.append(dialog, box_style(), Visual::Empty).unwrap();
        s.control(item, "Try", Role::Button).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Focus(item));
        let has = |s: &Scene, h: crate::ui::Handle| {
            tree(s, "Test")
                .nodes
                .iter()
                .any(|(id, _)| *id == h.access_id())
        };
        let focus = |h: crate::ui::Handle| ActionRequest {
            action: Action::Focus,
            target_tree: TreeId::ROOT,
            target_node: h.access_id(),
            data: None,
        };
        s.set_aria_modal(dialog, Some(true)).unwrap();
        assert!(has(&s, owner));
        s.set_overlay_trap_focus(layer, true).unwrap();
        assert!(!has(&s, owner));
        assert!(has(&s, dialog) && has(&s, item));
        assert!(input(&s, focus(owner)).is_none());
        assert!(input(&s, focus(item)).is_some());
        assert!(s.semantic_order().any(|h| h == owner));
        s.set_aria_modal(dialog, Some(false)).unwrap();
        assert!(has(&s, owner));
        s.set_aria_modal(dialog, Some(true)).unwrap();
        assert!(s.dismiss());
        assert_eq!(s.focused(), Some(owner));
        assert!(has(&s, owner));
    }
    #[test]
    fn slider_requests_are_controlled_and_scoped() {
        use crate::ui::{SliderRequest, SliderValue};
        use std::{cell::RefCell, rc::Rc};
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.control(h, "Level", Role::Slider).unwrap();
        let mut value = SliderValue {
            min: -2.,
            max: 10.,
            now: 4.,
            vertical: true,
            value_text: Some("medium".into()),
        };
        s.set_slider(h, value.clone()).unwrap();
        let log = Rc::new(RefCell::new(std::vec::Vec::new()));
        let out = log.clone();
        s.on_slider_request(h, move |v| out.borrow_mut().push(v))
            .unwrap();
        s.render().unwrap();
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(h));
        assert_eq!(s.dispatch(Input::Activate), None);
        let t = tree(&s, "Test");
        let n = &t
            .nodes
            .iter()
            .find(|(id, _)| *id == h.access_id())
            .unwrap()
            .1;
        assert_eq!(n.role(), accesskit::Role::Slider);
        assert_eq!(n.orientation(), Some(accesskit::Orientation::Vertical));
        assert_eq!(n.numeric_value(), Some(4.));
        assert_eq!(n.value(), Some("medium"));
        assert!(!n.supports_action(Action::Click));
        let request = |action, x: Option<f64>| ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node: h.access_id(),
            data: x.map(accesskit::ActionData::NumericValue),
        };
        for action in [Action::Increment, Action::Decrement, Action::SetValue] {
            assert!(n.supports_action(action));
            assert!(range_action(&mut s, &request(action, Some(8.))));
        }
        assert_eq!(
            log.take(),
            [
                SliderRequest::Increment,
                SliderRequest::Decrement,
                SliderRequest::SetValue(8.)
            ]
        );
        assert_eq!(s.slider(h), Some(&value));
        let inc = request(Action::Increment, None);
        assert!(!range_action(&mut s, &request(Action::SetValue, Some(11.))));
        value.value_text = Some("".into());
        s.set_slider(h, value.clone()).unwrap();
        assert_eq!(s.slider(h).unwrap().value_text, None);
        value.now = f64::NAN;
        assert!(s.set_slider(h, value).is_err());
        s.set_disabled(h, true).unwrap();
        assert!(!range_action(&mut s, &inc));
        s.set_disabled(h, false).unwrap();
        s.clear_slider_request(h).unwrap();
        assert!(!range_action(&mut s, &inc));
        s.control(h, "Level", Role::Button).unwrap();
        assert!(s.slider(h).is_none());
    }
    fn box_style() -> Style {
        Style {
            position: Position::Absolute,
            size: Size {
                width: length(90.),
                height: length(32.),
            },
            ..Default::default()
        }
    }
    fn text(value: &str) -> Visual {
        Visual::Text(value.into(), 14., 400, crate::ui::Ink::Rgb(0))
    }

    #[test]
    #[cfg(feature = "text-input")]
    fn accessible_write_preserves_focus_and_controlled_rollback() {
        let mut s = Scene::new(180, 96, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.text_field(h, "Title", "old").unwrap();
        s.set_editor_controlled(h, true).unwrap();
        s.render().unwrap();
        let request = |v: &str| ActionRequest {
            target_tree: TreeId::ROOT,
            target_node: h.access_id(),
            action: Action::SetValue,
            data: Some(accesskit::ActionData::Value(v.into())),
        };
        s.on_edit_preview(move |_, target, cmd| {
            assert_eq!(target, h);
            matches!(cmd,crate::ui::Edit::Commit(text) if text=="blocked")
        });
        s.on_edit_result(move |_, target, cmd, result| {
            assert_eq!(target, h);
            use crate::ui::EditOutcome;
            let blocked = matches!(cmd,crate::ui::Edit::Commit(text) if text=="blocked");
            assert_eq!(
                result,
                if blocked {
                    EditOutcome::Prevented
                } else {
                    EditOutcome::Changed
                }
            );
        });
        assert!(!range_action(&mut s, &request("blocked")));
        assert_eq!(s.editor(h).unwrap().text(), "old");
        for _ in 0..2 {
            assert!(range_action(&mut s, &request("新")));
            assert_eq!(s.editor(h).unwrap().text(), "新");
            s.reconcile_editor(h, "old").unwrap();
            assert_eq!(s.editor(h).unwrap().text(), "old");
        }
        assert_eq!(s.focused(), None);
        assert!(range_action(&mut s, &request("")));
        assert_eq!(s.editor(h).unwrap().text(), "");
        s.set_editor_read_only(h, true).unwrap();
        assert!(!range_action(&mut s, &request("bad")));
        s.set_editor_read_only(h, false).unwrap();
        s.set_accessibility_hidden(h, true).unwrap();
        assert!(!range_action(&mut s, &request("bad")));
    }

    #[test]
    #[cfg(feature = "text-input")]
    fn accessible_value_is_one_edit_and_rechecks_stale_requests() {
        use crate::ui::Edit;
        let mut s = Scene::new(180, 96, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.text_field(h, "Title", "old").unwrap();
        s.render().unwrap();
        let offered = |s: &Scene| {
            tree(s, "App")
                .nodes
                .iter()
                .any(|(id, n)| *id == h.access_id() && n.supports_action(Action::SetValue))
        };
        let mut req = ActionRequest {
            target_tree: TreeId::ROOT,
            target_node: h.access_id(),
            action: Action::SetValue,
            data: None,
        };
        assert!(offered(&s));
        assert!(!range_action(&mut s, &req));
        req.data = Some(accesskit::ActionData::Value("α\r\n中".into()));
        s.dispatch(Input::Focus(h));
        assert!(range_action(&mut s, &req));
        assert!(range_action(&mut s, &req));
        assert_eq!(s.editor(h).unwrap().text(), "α中");
        s.edit(Edit::Undo);
        assert_eq!(s.editor(h).unwrap().text(), "old");
        s.edit(Edit::Redo);
        assert_eq!(s.editor(h).unwrap().text(), "α中");
        s.edit(Edit::Preedit("文".into(), None));
        assert!(!offered(&s));
        assert!(!range_action(&mut s, &req));
        s.edit(Edit::Cancel);
        s.set_disabled(h, true).unwrap();
        assert!(!offered(&s));
        assert!(!range_action(&mut s, &req));
        s.set_disabled(h, false).unwrap();
        s.set_password(h, true).unwrap();
        assert!(!offered(&s));
        assert!(!range_action(&mut s, &req));
        s.set_password(h, false).unwrap();
        s.text_area(h, "Notes", "").unwrap();
        s.render().unwrap();
        assert!(range_action(&mut s, &req));
        assert_eq!(s.editor(h).unwrap().text(), "α\n中");
    }

    #[test]
    #[cfg(feature = "large-editor")]
    fn windowed_editor_offscreen_anchor_round_trip() {
        let mut s = Scene::new(220, 160, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let text = "x\u{301}\n".repeat(200);
        s.text_area(h, "Notes", &text).unwrap();
        s.set_editor_window(h, true).unwrap();
        s.set_editor_selection(h, 0, text.len()).unwrap();
        s.render().unwrap();
        let t = tree(&s, "App");
        let n = &t
            .nodes
            .iter()
            .find(|(id, _)| *id == h.access_id())
            .unwrap()
            .1;
        let selection = n.text_selection().unwrap();
        let req = ActionRequest {
            target_tree: TreeId::ROOT,
            target_node: h.access_id(),
            action: Action::SetTextSelection,
            data: Some(accesskit::ActionData::SetTextSelection(*selection)),
        };
        assert!(range_action(&mut s, &req));
        assert_eq!(s.editor(h).unwrap().selection_offsets(), [0, text.len()]);
    }
    #[test]
    #[cfg(feature = "text-input")]
    fn multiline_ranges_use_row_local_graphemes() {
        let mut s = Scene::new(220, 160, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.text_area(h, "Notes", "a\u{301}\nbc").unwrap();
        s.render().unwrap();
        let t = tree(&s, "App");
        let ids = t
            .nodes
            .iter()
            .find(|(id, _)| *id == h.access_id())
            .unwrap()
            .1
            .children();
        assert_eq!(ids.len(), 2);
        let range = accesskit::TextSelection {
            anchor: accesskit::TextPosition {
                node: ids[1],
                character_index: 1,
            },
            focus: accesskit::TextPosition {
                node: ids[0],
                character_index: 1,
            },
        };
        let request = ActionRequest {
            target_tree: TreeId::ROOT,
            target_node: h.access_id(),
            action: Action::SetTextSelection,
            data: Some(accesskit::ActionData::SetTextSelection(range)),
        };
        assert!(range_action(&mut s, &request));
        assert_eq!(s.editor(h).unwrap().selection_offsets(), [5, 3]);
        s.render().unwrap();
        let next = tree(&s, "App");
        assert_eq!(
            next.nodes
                .iter()
                .find(|(id, _)| *id == h.access_id())
                .unwrap()
                .1
                .text_selection(),
            Some(&range)
        );
        s.set_editor_selectable(h, false).unwrap();
        assert!(!range_action(&mut s, &request));
    }
    #[test]
    #[cfg(feature = "text-input")]
    fn accessible_graphemes_actions_live_and_privacy() {
        let mut s = Scene::new(180, 96, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.text_field(h, "Title", "a\u{301}中文").unwrap();
        s.announce("Updated", true);
        s.render().unwrap();
        let t = tree(&s, "App");
        let run = t.nodes.iter().find(|v| v.0 == run_id(h)).unwrap();
        assert_eq!(run.1.character_lengths(), [3, 3, 3]);
        assert!(
            t.nodes
                .iter()
                .any(|v| v.1.live() == Some(accesskit::Live::Assertive))
        );
        let point = |character_index| accesskit::TextPosition {
            node: run_id(h),
            character_index,
        };
        let request = |i| ActionRequest {
            target_tree: TreeId::ROOT,
            target_node: h.access_id(),
            action: Action::SetTextSelection,
            data: Some(accesskit::ActionData::SetTextSelection(
                accesskit::TextSelection {
                    anchor: point(1),
                    focus: point(i),
                },
            )),
        };
        assert!(range_action(&mut s, &request(2)));
        assert_eq!(s.editor(h).unwrap().selected(), "中");
        assert!(!range_action(&mut s, &request(4)));
        s.set_password(h, true).unwrap();
        s.render().unwrap();
        assert!(!tree(&s, "App").nodes.iter().any(|v| v.0 == run_id(h)));
        assert!(!range_action(&mut s, &request(2)));
    }
    #[test]
    fn visible_grid_reports_absolute_headers_and_merged_cells() {
        use crate::ui::{GridRange, VirtualGrid};
        let mut s = Scene::new(180, 96, 1.).unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(180.),
                        height: length(96.),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        let mut g = VirtualGrid::new(1_000_000, 100, 24., 60.).unwrap();
        g.headers = [1, 1];
        g.frozen = [1, 1];
        let range = GridRange {
            start: [41, 6],
            end: [43, 8],
        };
        g.merges.push(range);
        s.virtual_grid(h, "Sales", g, |[r, c]| format!("{r} {c}"))
            .unwrap();
        s.render().unwrap();
        s.scroll_xy(h, 300., 960.).unwrap();
        s.select_grid(h, Some(range)).unwrap();
        s.render().unwrap();
        for position in [[0, 6], [41, 0]] {
            let header = s.grid_cell(h, position).unwrap();
            for (sort, expected) in [
                (
                    Some(AriaSort::Ascending),
                    Some(accesskit::SortDirection::Ascending),
                ),
                (
                    Some(AriaSort::Descending),
                    Some(accesskit::SortDirection::Descending),
                ),
                (Some(AriaSort::None), None),
                (Some(AriaSort::Other), Some(accesskit::SortDirection::Other)),
                (None, None),
            ] {
                s.set_aria_sort(header, sort).unwrap();
                let tree = tree(&s, "Grid");
                let node = &tree
                    .nodes
                    .iter()
                    .find(|v| v.0 == header.access_id())
                    .unwrap()
                    .1;
                assert_eq!(node.sort_direction(), expected);
            }
        }
        let t = tree(&s, "Grid");
        let node = |id| &t.nodes.iter().find(|v| v.0 == id).unwrap().1;
        let root = node(h.access_id());
        assert_eq!(root.role(), accesskit::Role::Grid);
        assert_eq!(
            (root.row_count(), root.column_count()),
            (Some(1_000_000), Some(100))
        );
        assert!(root.supports_action(Action::Focus));
        assert!(!root.supports_action(Action::Click));
        let cell = |p| node(s.grid_cell(h, p).unwrap().access_id());
        assert_eq!(cell([0, 6]).role(), accesskit::Role::ColumnHeader);
        assert_eq!(cell([41, 0]).role(), accesskit::Role::RowHeader);
        let merged = cell([42, 7]);
        assert_eq!(merged.role(), accesskit::Role::GridCell);
        assert_eq!(
            (merged.row_index(), merged.column_index()),
            (Some(41), Some(6))
        );
        assert_eq!(
            (merged.row_span(), merged.column_span()),
            (Some(2), Some(2))
        );
        assert_eq!(merged.is_selected(), Some(true));
        assert_eq!(merged.label(), Some("41 6"));
        assert!(merged.children().is_empty());
        let row = node(root.children()[1]);
        assert_eq!(row.role(), accesskit::Role::Row);
        assert_eq!(row.row_index(), Some(41));
    }
    #[test]
    fn scrolling_rejects_stale_accessibility_actions_and_preserves_mounted_identity() {
        for keyed in [false, true] {
            let mut s = Scene::new(120, 90, 1.).unwrap();
            let v = s.append(s.root(), box_style(), Visual::Empty).unwrap();
            if keyed {
                s.keyed_list(v, &[(1, 32.), (2, 32.)], |s, row, k| {
                    s.control(row, k.to_string(), Role::Button)
                })
                .unwrap();
            } else {
                s.scroll_area(v, 64.).unwrap();
                for i in 0..2 {
                    let mut style = box_style();
                    style.inset.top = length(i as f32 * 32.);
                    let h = s.append(v, style, Visual::Empty).unwrap();
                    s.control(h, (i + 1).to_string(), Role::Button).unwrap();
                }
            }
            s.render().unwrap();
            let first = s.hit_test(10, 10).unwrap().access_id();
            let contains = |s: &Scene| tree(s, "Test").nodes.iter().any(|(id, _)| *id == first);
            let request = |s: &Scene, target_node| {
                input(
                    s,
                    ActionRequest {
                        action: Action::Click,
                        target_tree: TreeId::ROOT,
                        target_node,
                        data: None,
                    },
                )
            };
            assert!(contains(&s) && request(&s, first).is_some());
            s.scroll_to(v, 32.).unwrap();
            s.render().unwrap();
            assert!(!contains(&s) && request(&s, first).is_none());
            s.scroll_to(v, 0.).unwrap();
            s.render().unwrap();
            let returned = s.hit_test(10, 10).unwrap();
            assert_eq!(returned.access_id() == first, !keyed);
            assert!(
                matches!(request(&s, returned.access_id()), Some(Input::Click(h)) if h == returned)
            );
            assert_eq!(contains(&s), !keyed);
            assert_eq!(request(&s, first).is_some(), !keyed);
            assert!(
                tree(&s, "Test")
                    .nodes
                    .iter()
                    .any(|(id, n)| *id == returned.access_id() && n.label() == Some("1"))
            );
        }
    }

    #[test]
    fn anonymous_pointer_groups_do_not_expose_button_actions() {
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let nav = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let group = s.append(nav, box_style(), Visual::Empty).unwrap();
        let leaf = s.append(group, box_style(), text("Message")).unwrap();
        s.control(nav, "", Role::Navigation).unwrap();
        s.control(group, "", Role::Group).unwrap();
        s.set_pointer_click(group, true).unwrap();
        s.render().unwrap();
        let t = tree(&s, "Test");
        for (h, role) in [
            (nav, accesskit::Role::Navigation),
            (group, accesskit::Role::Group),
        ] {
            let n = &t
                .nodes
                .iter()
                .find(|(id, _)| *id == h.access_id())
                .unwrap()
                .1;
            assert_eq!(n.role(), role);
            assert_eq!(n.label(), None);
            for action in [Action::Click, Action::Focus] {
                assert!(!n.supports_action(action));
                assert!(
                    input(
                        &s,
                        ActionRequest {
                            action,
                            target_node: h.access_id(),
                            target_tree: TreeId::ROOT,
                            data: None
                        }
                    )
                    .is_none()
                );
            }
        }
        assert!(
            t.nodes
                .iter()
                .any(|(id, n)| *id == leaf.access_id() && n.value() == Some("Message"))
        );
    }

    #[test]
    fn reordered_siblings_keep_access_ids_and_follow_layout_order() {
        let mut s = Scene::new(120, 80, 1.).unwrap();
        let group = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let a = s.append(group, box_style(), Visual::Empty).unwrap();
        let b = s.append(group, box_style(), Visual::Empty).unwrap();
        s.control(group, "Tools", Role::Group).unwrap();
        s.control(a, "A", Role::Button).unwrap();
        s.control(b, "B", Role::Button).unwrap();
        for order in [[a, b], [b, a]] {
            s.reorder_children(group, &order).unwrap();
            s.render().unwrap();
            let t = tree(&s, "Test");
            let (_, node) = t
                .nodes
                .iter()
                .find(|(id, _)| *id == group.access_id())
                .unwrap();
            assert_eq!(node.children(), &order.map(|h| h.access_id()));
        }
    }

    #[test]
    fn list_box_selection_is_independent_of_focus_and_keyboard_activation() {
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let list = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let item = s.append(list, box_style(), Visual::Empty).unwrap();
        s.control(list, "", Role::List).unwrap();
        s.control(item, "", Role::ListItem).unwrap();
        s.set_focusable(item, Some(true)).unwrap();
        s.set_pointer_click(item, true).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(item));
        assert_eq!(s.dispatch(Input::Activate), None);
        s.control(list, "Items", Role::ListBox).unwrap();
        s.set_keyboard_activation(item, false).unwrap();
        for value in [Some(true), Some(false), None] {
            s.control(
                item,
                "Item",
                value.map(Role::Option).unwrap_or(Role::OptionUnspecified),
            )
            .unwrap();
            s.set_aria_multiselectable(list, value).unwrap();
            s.render().unwrap();
            assert_eq!(
                s.snapshot()
                    .unwrap()
                    .views
                    .iter()
                    .find(|v| v.draw.node == list)
                    .unwrap()
                    .aria_multiselectable,
                value
            );
            let t = tree(&s, "Test");
            let find = |h: crate::ui::Handle| {
                &t.nodes
                    .iter()
                    .find(|(id, _)| *id == h.access_id())
                    .unwrap()
                    .1
            };
            assert_eq!(find(list).role(), accesskit::Role::ListBox);
            assert!(!find(list).supports_action(Action::Focus));
            assert!(!find(list).supports_action(Action::Click));
            assert_eq!(find(list).is_multiselectable(), value.unwrap_or(false));
            assert_eq!(find(item).role(), accesskit::Role::ListBoxOption);
            assert_eq!(find(item).is_selected(), value.or(Some(true)));
            assert!(find(item).supports_action(Action::Click));
            assert_eq!(s.dispatch(Input::Activate), None);
            assert_eq!(s.focused(), Some(item));
        }
    }

    #[test]
    fn option_focus_selection_is_only_an_accessibility_projection() {
        let mut s = Scene::new(600, 400, 1.).unwrap();
        let list = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let group = s.append(list, box_style(), Visual::Empty).unwrap();
        let a = s.append(group, box_style(), Visual::Empty).unwrap();
        let b = s.append(group, box_style(), Visual::Empty).unwrap();
        s.control(list, "Chosen", Role::ListBox).unwrap();
        s.control(group, "", Role::Group).unwrap();
        s.control(a, "Ben", Role::OptionUnspecified).unwrap();
        s.control(b, "Ada", Role::OptionUnspecified).unwrap();
        s.render().unwrap();
        let read = |s: &Scene| {
            let t = tree(s, "Test");
            [a, b].map(|h| {
                let selected = t
                    .nodes
                    .iter()
                    .find(|n| n.0 == h.access_id())
                    .unwrap()
                    .1
                    .is_selected();
                assert_eq!(selected, s.accessible_selected(h));
                assert_eq!(s.aria_selected(h), None);
                selected
            })
        };
        assert_eq!(read(&s), [Some(false), Some(false)]);
        s.dispatch(Input::Focus(b));
        assert_eq!(read(&s), [Some(false), Some(true)]);
        s.dispatch(Input::Focus(a));
        assert_eq!(read(&s), [Some(true), Some(false)]);
        s.set_aria_multiselectable(list, Some(true)).unwrap();
        assert_eq!(read(&s), [None, None]);
        s.set_aria_multiselectable(list, Some(false)).unwrap();
        s.control(a, "Ben", Role::Option(false)).unwrap();
        assert_eq!(read(&s), [Some(false), Some(false)]);
        s.control(list, "", Role::List).unwrap();
        assert_eq!(read(&s), [Some(false), None]);
    }

    #[test]
    fn visible_overflow_keeps_translated_semantic_parent_only() {
        use crate::ui::Affine;
        for k in [1, 2] {
            let mut s = Scene::new(90 * k, 64 * k, k as f32).unwrap();
            let strip = s.append(s.root(), box_style(), Visual::Empty).unwrap();
            s.control(strip, "Periods", Role::Group).unwrap();
            s.set_overflow_visible(strip, true, true).unwrap();
            let mut cards = Vec::new();
            for (i, label) in ["Morning", "Noon", "Evening"].iter().enumerate() {
                let mut style = box_style();
                style.inset.left = length(90. * i as f32);
                let card = s.append(strip, style, Visual::Empty).unwrap();
                s.control(card, *label, Role::TabPanel).unwrap();
                cards.push(card);
            }
            for i in [1, 2] {
                s.set_transform(
                    strip,
                    Affine {
                        translate: [-90. * i as f32, 0.],
                        ..Default::default()
                    },
                )
                .unwrap();
                s.render().unwrap();
                let card = cards[i];
                assert_eq!(s.bounds(strip).unwrap(), None);
                assert!(s.display_list().iter().all(|d| d.node != strip));
                s.pointer_move(12, 12);
                assert_eq!(s.hovered_node(), Some(card));
                assert_eq!(s.semantic_parent(card), Some(strip));
                let ax = tree(&s, "Test");
                let group = &ax
                    .nodes
                    .iter()
                    .find(|n| n.0 == strip.access_id())
                    .unwrap()
                    .1;
                assert_eq!(group.children(), [card.access_id()]);
                let b = group.bounds().unwrap();
                assert_eq!(b.x0, -90. * i as f64 * k as f64);
                assert_eq!(b.x1 - b.x0, 90. * k as f64);
                s.set_accessibility_hidden(card, true).unwrap();
                assert_eq!(s.semantic_bounds(strip).unwrap(), None);
                s.set_accessibility_hidden(card, false).unwrap();
            }
            s.set_overflow_visible(strip, false, false).unwrap();
            s.render().unwrap();
            assert_eq!(s.semantic_bounds(strip).unwrap(), None);
        }
    }

    #[test]
    fn ordered_controls_preserve_panel_roles_visibility_and_ownership() {
        let mut s = Scene::new(900, 600, 1.).unwrap();
        let region = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let tab = s.append(region, box_style(), Visual::Empty).unwrap();
        let a = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let b = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.control(region, "Schedule", Role::Region).unwrap();
        s.control(tab, "Show Morning", Role::Tab(true)).unwrap();
        s.control(a, "Morning", Role::TabPanel).unwrap();
        s.control(b, "Noon", Role::TabPanel).unwrap();
        s.set_role_description(region, Some("carousel")).unwrap();
        s.set_role_description(a, Some("slide")).unwrap();
        s.set_aria_owns(region, &[a]).unwrap();
        s.set_controls_list(tab, &[b, a, b]).unwrap();
        s.render().unwrap();
        let read = |s: &Scene, h: crate::ui::Handle| {
            tree(s, "Test")
                .nodes
                .into_iter()
                .find(|n| n.0 == h.access_id())
                .unwrap()
                .1
        };
        assert_eq!(read(&s, region).role(), accesskit::Role::Region);
        assert_eq!(read(&s, region).role_description(), Some("carousel"));
        assert_eq!(read(&s, a).role(), accesskit::Role::TabPanel);
        assert_eq!(read(&s, a).role_description(), Some("slide"));
        assert!(!read(&s, a).supports_action(Action::Focus));
        s.set_focusable(a, Some(true)).unwrap();
        s.dispatch(Input::Focus(a));
        assert_eq!(s.focused(), Some(a));
        assert!(!read(&s, a).supports_action(Action::Click));
        assert_eq!(read(&s, tab).controls(), [b.access_id(), a.access_id()]);
        assert_eq!(s.controls(tab), Some(b));
        assert!(s.set_controls_list(tab, &[a, tab]).is_err());
        assert_eq!(s.controls_list(tab), [b, a]);
        s.set_accessibility_hidden(b, true).unwrap();
        assert_eq!(read(&s, tab).controls(), [a.access_id()]);
        s.set_accessibility_hidden(b, false).unwrap();
        s.set_controls_list(tab, &[a, b]).unwrap();
        assert_eq!(read(&s, tab).controls(), [a.access_id(), b.access_id()]);
        s.set_controls(tab, Some(b)).unwrap();
        assert_eq!(s.controls_list(tab), [b]);
        s.set_controls_list(tab, &[]).unwrap();
        assert!(read(&s, tab).controls().is_empty());
        assert_eq!(s.aria_owns(region), [a]);
        assert!(read(&s, region).children().contains(&a.access_id()));
        s.set_controls_list(tab, &[b, a]).unwrap();
        s.remove(b).unwrap();
        assert_eq!(s.controls_list(tab), [a]);
        assert!(s.set_controls_list(tab, &[b]).is_err());
        assert_eq!(s.controls(tab), Some(a));
        s.set_role_description(a, None).unwrap();
        assert_eq!(read(&s, a).role_description(), None);
        s.set_controls(tab, None).unwrap();
        assert!(s.controls_list(tab).is_empty());
    }

    #[test]
    fn ownership_preserves_layout_controls_and_order() {
        let mut s = Scene::new(600, 400, 1.).unwrap();
        let owner = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let input = s.append(owner, box_style(), Visual::Empty).unwrap();
        let menu = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let list = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.control(owner, "", Role::Generic).unwrap();
        s.control(input, "People", Role::Select(true)).unwrap();
        s.control(menu, "Extra", Role::Menu).unwrap();
        s.control(list, "", Role::ListBox).unwrap();
        s.set_controls(input, Some(list)).unwrap();
        s.render().unwrap();
        let bounds = s.layout_bounds(list).unwrap();
        s.set_aria_owns(owner, &[list, menu]).unwrap();
        assert!(s.set_aria_owns(menu, &[owner]).is_err());
        assert!(s.set_aria_owns(input, &[list]).is_err());
        assert!(s.set_aria_owns(owner, &[menu, menu]).is_err());
        assert!(s.set_aria_owns(input, &[owner]).is_err());
        let children = |s: &Scene, h: crate::ui::Handle| {
            tree(s, "Test")
                .nodes
                .into_iter()
                .find(|n| n.0 == h.access_id())
                .unwrap()
                .1
                .children()
                .to_vec()
        };
        assert_eq!(
            children(&s, owner),
            [input.access_id(), list.access_id(), menu.access_id()]
        );
        assert_eq!(children(&s, s.root()), [owner.access_id()]);
        s.set_accessibility_hidden(list, true).unwrap();
        assert_eq!(children(&s, owner), [input.access_id(), menu.access_id()]);
        s.set_accessibility_hidden(list, false).unwrap();
        s.set_aria_owns(owner, &[menu, list]).unwrap();
        s.render().unwrap();
        assert_eq!(
            children(&s, owner),
            [input.access_id(), menu.access_id(), list.access_id()]
        );
        assert_eq!(s.layout_bounds(list).unwrap(), bounds);
        assert_eq!(s.controls(input), Some(list));
        s.remove(menu).unwrap();
        assert_eq!(s.aria_owns(owner), [list]);
        s.set_aria_owns(owner, &[]).unwrap();
        assert!(children(&s, s.root()).contains(&list.access_id()));
    }

    #[test]
    fn unnamed_menu_keeps_container_focus_rules_and_named_commands() {
        let mut s = Scene::new(300, 120, 1.).unwrap();
        let menu = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let item = s.append(menu, box_style(), Visual::Empty).unwrap();
        s.control(menu, "", Role::Menu).unwrap();
        for role in [
            Role::MenuItem,
            Role::MenuItemCheckbox(false),
            Role::MenuItemRadio(false),
            Role::Button,
        ] {
            assert!(s.control(item, "", role).is_err());
        }
        s.control(item, "Blue", Role::MenuItemCheckbox(false))
            .unwrap();
        s.render().unwrap();
        assert!(!s.focus_eligible(menu));
        let t = tree(&s, "Test");
        let n = &t
            .nodes
            .iter()
            .find(|(id, _)| *id == menu.access_id())
            .unwrap()
            .1;
        assert_eq!(n.role(), accesskit::Role::Menu);
        assert_eq!(n.label(), None);
        assert!(!n.supports_action(Action::Focus));
        assert!(!n.supports_action(Action::Click));
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(item));
        s.set_focusable(menu, Some(true)).unwrap();
        assert!(s.focus_eligible(menu));
        s.set_focusable(menu, None).unwrap();
        assert!(!s.focus_eligible(menu));
    }

    #[test]
    fn controlled_menu_checkbox_rejects_unrelated_and_mismatched_targets() {
        let mut s = Scene::new(400, 240, 1.).unwrap();
        let root = s.root();
        let mut add = |parent, role| {
            let h = s.append(parent, box_style(), Visual::Empty).unwrap();
            s.control(h, "Colors", role).unwrap();
            h
        };
        let owner = add(root, Role::Select(true));
        let button = add(root, Role::Button);
        let menu = add(root, Role::Menu);
        let group = add(menu, Role::Group);
        let item = add(group, Role::MenuItemCheckbox(false));
        let other = add(root, Role::Menu);
        let nested = add(menu, Role::Menu);
        let list = add(root, Role::ListBox);
        let option = add(list, Role::OptionUnspecified);
        let invalid = [
            group,
            add(other, Role::MenuItemCheckbox(true)),
            add(nested, Role::MenuItemCheckbox(true)),
            add(list, Role::MenuItemCheckbox(false)),
            add(menu, Role::MenuItem),
            add(menu, Role::MenuItemRadio(false)),
            add(menu, Role::Option(false)),
        ];
        s.render().unwrap();
        s.set_controls(button, Some(menu)).unwrap();
        assert!(s.set_active_descendant(button, Some(item)).is_err());
        for target in [None, Some(other), Some(group), Some(item), Some(list)] {
            s.set_controls(owner, target).unwrap();
            assert!(s.set_active_descendant(owner, Some(item)).is_err());
        }
        s.set_controls_list(owner, &[list, menu, list]).unwrap();
        s.set_active_descendant(owner, Some(option)).unwrap();
        s.set_active_descendant(owner, Some(item)).unwrap();
        for wrong in invalid {
            assert!(s.set_active_descendant(owner, Some(wrong)).is_err());
            assert_eq!(s.active_descendant(owner), Some(item));
        }
        assert!(s.set_controls_list(owner, &[owner]).is_err());
        assert_eq!(s.active_descendant(owner), Some(item));
        for target in [None, Some(other)] {
            s.set_controls(owner, target).unwrap();
            s.set_controls(owner, Some(menu)).unwrap();
            assert_eq!(s.active_descendant(owner), None);
            s.set_active_descendant(owner, Some(item)).unwrap();
        }
        s.remove(menu).unwrap();
        assert_eq!(s.controls(owner), None);
        assert_eq!(s.active_descendant(owner), None);
        assert!(s.set_active_descendant(owner, Some(item)).is_err());
    }

    #[cfg(feature = "text-input")]
    #[test]
    fn controlled_menu_checkbox_projects_visible_relations_without_moving_focus() {
        for role in [Role::Select(true), Role::EditableComboBox] {
            let mut s = Scene::new(400, 240, 1.).unwrap();
            let owner = s.append(s.root(), box_style(), Visual::Empty).unwrap();
            if role == Role::EditableComboBox {
                s.text_field(owner, "Colors", "Blue").unwrap();
            }
            s.control(owner, "Colors", role).unwrap();
            let menu = s.append(s.root(), box_style(), Visual::Empty).unwrap();
            let item = s.append(menu, box_style(), Visual::Empty).unwrap();
            s.control(menu, "", Role::Menu).unwrap();
            s.control(item, "Blue", Role::MenuItemCheckbox(true))
                .unwrap();
            s.set_controls(owner, Some(menu)).unwrap();
            s.render().unwrap();
            s.dispatch(Input::Focus(owner));
            s.set_active_descendant(owner, Some(item)).unwrap();
            for hidden in [false, true, false] {
                s.set_accessibility_hidden(menu, hidden).unwrap();
                let expected = (!hidden).then_some(item);
                assert_eq!(s.active_descendant(owner), expected);
                assert_eq!(s.controls(owner), Some(menu));
                assert_eq!(s.focused(), Some(owner));
                let t = tree(&s, "Test");
                let n = &t
                    .nodes
                    .iter()
                    .find(|(id, _)| *id == owner.access_id())
                    .unwrap()
                    .1;
                assert_eq!(n.active_descendant(), expected.map(|h| h.access_id()));
                assert_eq!(
                    n.controls(),
                    (!hidden).then_some(menu.access_id()).as_slice()
                );
            }
            s.set_accessibility_hidden(item, true).unwrap();
            assert_eq!(s.active_descendant(owner), None);
            s.set_accessibility_hidden(item, false).unwrap();
            assert_eq!(s.active_descendant(owner), Some(item));
            s.control(item, "Blue", Role::MenuItemRadio(true)).unwrap();
            assert_eq!(s.active_descendant(owner), None);
        }
    }

    #[test]
    fn manual_listbox_routes_to_controlling_combo() {
        let mut s = Scene::new(400, 240, 1.).unwrap();
        let field = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let owner = s.append(field, box_style(), Visual::Empty).unwrap();
        s.control(owner, "Colors", Role::Select(true)).unwrap();
        s.set_accessible_value(owner, Some("Choose a color".into()))
            .unwrap();
        s.render().unwrap();
        let layer = s
            .anchored_overlay_with(
                field,
                Visual::Empty,
                crate::ui::OverlayOptions {
                    width: Some(180.),
                    height: Some(48.),
                    ..Default::default()
                },
            )
            .unwrap();
        s.set_overlay_manual(layer, true).unwrap();
        let list = s.append(layer, box_style(), Visual::Empty).unwrap();
        let group = s.append(list, box_style(), Visual::Empty).unwrap();
        let item = s.append(group, box_style(), Visual::Empty).unwrap();
        s.control(list, "", Role::ListBox).unwrap();
        s.control(group, "Palette", Role::Group).unwrap();
        s.control(item, "Blue", Role::Option(false)).unwrap();
        s.set_focusable(item, Some(false)).unwrap();
        s.render().unwrap();
        for target in [None, Some(group)] {
            s.set_controls(owner, target).unwrap();
            assert!(s.set_active_descendant(owner, Some(item)).is_err());
        }
        s.set_controls(owner, Some(list)).unwrap();
        assert!(s.set_active_descendant(owner, Some(group)).is_err());
        s.set_active_descendant(owner, Some(item)).unwrap();
        let t = tree(&s, "Test");
        let n = &t
            .nodes
            .iter()
            .find(|(id, _)| *id == owner.access_id())
            .unwrap()
            .1;
        assert_eq!(n.role(), accesskit::Role::ComboBox);
        assert_eq!(n.label(), Some("Colors"));
        assert_eq!(n.value(), Some("Choose a color"));
        assert_eq!(n.controls(), &[list.access_id()]);
        assert_eq!(n.active_descendant(), Some(item.access_id()));
        assert_eq!(n.is_expanded(), Some(true));
        let [x, y, _, _] = s.bounds(item).unwrap().unwrap().edges();
        for disabled in [false, true] {
            s.set_accessible_disabled(item, Some(disabled)).unwrap();
            s.dispatch(Input::Down(x + 2, y + 2));
            assert_eq!(s.focused(), Some(owner));
            assert_eq!(s.dispatch(Input::Up(x + 2, y + 2)), Some(item));
            assert_eq!(s.focused(), Some(owner));
        }
        s.set_accessibility_hidden(list, true).unwrap();
        assert_eq!(s.active_descendant(owner), None);
        s.set_accessibility_hidden(list, false).unwrap();
        assert_eq!(s.active_descendant(owner), Some(item));
        for target in [None, Some(group)] {
            s.set_controls(owner, target).unwrap();
            s.set_controls(owner, Some(list)).unwrap();
            assert_eq!(s.active_descendant(owner), None);
            s.set_active_descendant(owner, Some(item)).unwrap();
        }
        s.dismiss();
        assert_eq!(s.controls(owner), None);
        assert_eq!(s.active_descendant(owner), None);
    }

    #[test]
    fn zero_height_cell_keeps_semantics_without_paint_or_hit_area() {
        use crate::ui::taffy::prelude::*;
        let mut s = Scene::new(240, 100, 1.).unwrap();
        let row = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.control(row, "File", Role::Row(0)).unwrap();
        let style = Style {
            size: Size {
                width: length(44.),
                height: length(0.),
            },
            flex_shrink: 0.,
            ..Default::default()
        };
        let h = s.append(row, style.clone(), Visual::Empty).unwrap();
        s.control(
            h,
            "",
            Role::GridCell(crate::ui::GridRange {
                start: [0, 0],
                end: [1, 1],
            }),
        )
        .unwrap();
        s.set_aria_selected(h, Some(false)).unwrap();
        s.render().unwrap();
        assert!(!s.display_list().iter().any(|d| d.node == h));
        assert_ne!(s.hit_test(1, 0), Some(h));
        let ax = tree(&s, "Grid");
        let n = &ax
            .nodes
            .iter()
            .find(|(id, _)| *id == h.access_id())
            .unwrap()
            .1;
        assert_eq!(n.is_selected(), Some(false));
        let bounds = n.bounds().unwrap();
        assert_eq!((bounds.width(), bounds.height()), (44., 0.));
        s.apply(vec![crate::ui::Change::Layout(
            h,
            Box::new(Style {
                display: Display::None,
                ..style
            }),
        )])
        .unwrap();
        s.render().unwrap();
        assert!(!s.semantic_order().any(|v| v == h));
    }

    #[test]
    fn nested_tree_pointer_focus_and_accessibility_are_independent_of_selection() {
        use crate::ui::{AriaChecked, KeyInput};
        let mut s = Scene::new(220, 100, 1.).unwrap();
        let root = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let branch = s.append(root, box_style(), Visual::Empty).unwrap();
        let group = s.append(branch, box_style(), Visual::Empty).unwrap();
        let leaf = s.append(group, box_style(), Visual::Empty).unwrap();
        let _label = s
            .append(
                leaf,
                box_style(),
                Visual::Text("Finance".into(), 14., 400, crate::ui::Ink::Rgb(0)),
            )
            .unwrap();
        s.control(root, "Workspace", Role::Tree).unwrap();
        s.control(branch, "Projects", Role::TreeItem).unwrap();
        s.control(group, "", Role::Group).unwrap();
        s.control(leaf, "Finance", Role::TreeItem).unwrap();
        s.set_expanded(branch, Some(true)).unwrap();
        for (h, level) in [(branch, 1), (leaf, 2)] {
            s.set_focusable(h, Some(true)).unwrap();
            s.set_tab_stop(h, h == branch).unwrap();
            s.set_pointer_click(h, true).unwrap();
            s.set_tree_position(h, Some(level), Some(1), Some(1))
                .unwrap();
        }
        s.render().unwrap();
        assert_eq!(s.semantic_parent(group), Some(branch));
        assert_eq!(s.semantic_parent(leaf), Some(group));
        let initial = tree(&s, "Tree");
        assert_eq!(
            initial
                .nodes
                .iter()
                .find(|(id, _)| *id == leaf.access_id())
                .unwrap()
                .1
                .is_selected(),
            Some(false)
        );
        s.dispatch(Input::Down(5, 5));
        assert_eq!(s.focused(), Some(leaf));
        assert_eq!(s.dispatch(Input::Up(5, 5)), Some(leaf));
        assert_eq!(s.aria_selected(leaf), None);
        for key in ["Enter", "Space", "ArrowRight"] {
            assert_ne!(
                s.button_key(&KeyInput {
                    key: key.into(),
                    pressed: true,
                    ..Default::default()
                }),
                Some(true)
            );
        }
        assert_eq!(s.dispatch(Input::Activate), None);
        let ax = tree(&s, "Tree");
        let get = |h: crate::ui::Handle| {
            &ax.nodes
                .iter()
                .find(|(id, _)| *id == h.access_id())
                .unwrap()
                .1
        };
        assert_eq!(get(root).role(), accesskit::Role::Tree);
        assert_eq!(get(group).size_of_set(), Some(1));
        assert_eq!(get(branch).label(), Some("Projects"));
        assert_eq!(get(branch).is_expanded(), Some(true));
        assert_eq!(get(leaf).role(), accesskit::Role::TreeItem);
        assert_eq!(get(leaf).level(), Some(1));
        assert_eq!(get(leaf).position_in_set(), Some(0));
        assert_eq!(get(leaf).is_selected(), Some(true));
        assert_eq!(get(leaf).is_expanded(), None);
        s.set_aria_selected(leaf, Some(false)).unwrap();
        assert_eq!(
            tree(&s, "Tree")
                .nodes
                .iter()
                .find(|(id, _)| *id == leaf.access_id())
                .unwrap()
                .1
                .is_selected(),
            Some(false)
        );
        s.set_aria_selected(leaf, None).unwrap();
        s.set_aria_multiselectable(root, Some(true)).unwrap();
        s.set_aria_checked(leaf, Some(AriaChecked::Mixed)).unwrap();
        s.set_accessible_disabled(leaf, Some(true)).unwrap();
        let ax = tree(&s, "Tree");
        let item = &ax
            .nodes
            .iter()
            .find(|(id, _)| *id == leaf.access_id())
            .unwrap()
            .1;
        assert_eq!(item.toggled(), Some(accesskit::Toggled::Mixed));
        assert_eq!(item.is_selected(), None);
        assert!(item.is_disabled());
        assert!(s.set_tree_position(leaf, Some(0), None, None).is_err());
        assert!(s.set_tree_position(leaf, None, Some(2), Some(1)).is_err());
        assert!(s.set_aria_checked(root, Some(AriaChecked::False)).is_err());
        s.set_tree_position(leaf, Some(2), Some(2), Some(-1))
            .unwrap();
        assert_eq!(s.tree_position(leaf), (Some(2), Some(2), Some(-1)));
        s.control(leaf, "Finance", Role::ListItem).unwrap();
        assert_eq!(s.tree_position(leaf), (None, None, None));
        assert_eq!(s.aria_checked(leaf), None);
        s.remove(root).unwrap();
        assert_eq!(s.tree_position(branch), (None, None, None));
    }

    #[test]
    fn grid_selection_preserves_absence_and_nested_input() {
        let mut s = Scene::new(240, 100, 1.).unwrap();
        let grid = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let row = s.append(grid, box_style(), Visual::Empty).unwrap();
        let cell = s.append(row, box_style(), Visual::Empty).unwrap();
        let child = s.append(cell, box_style(), Visual::Empty).unwrap();
        s.control(grid, "Files", Role::Grid([2, 1])).unwrap();
        s.set_focusable(grid, Some(false)).unwrap();
        s.control(row, "Select", Role::Row(0)).unwrap();
        let range = crate::ui::GridRange {
            start: [0, 0],
            end: [1, 1],
        };
        s.control(cell, "Select", Role::GridCell(range)).unwrap();
        s.set_pointer_click(cell, true).unwrap();
        s.control(child, "Select", Role::Checkbox(false)).unwrap();
        assert!(s.set_aria_selected(grid, Some(true)).is_err());
        for value in [None, Some(false), Some(true), None, Some(true)] {
            for h in [row, cell] {
                s.set_aria_selected(h, value).unwrap();
            }
            s.render().unwrap();
            let t = tree(&s, "Grid");
            for h in [row, cell] {
                assert_eq!(
                    s.snapshot()
                        .unwrap()
                        .views
                        .iter()
                        .find(|v| v.draw.node == h)
                        .unwrap()
                        .aria_selected,
                    value
                );
                assert_eq!(
                    t.nodes
                        .iter()
                        .find(|(id, _)| *id == h.access_id())
                        .unwrap()
                        .1
                        .is_selected(),
                    value
                );
            }
            s.dispatch(Input::Down(5, 5));
            assert_eq!(s.focused(), Some(child));
            assert_eq!(s.dispatch(Input::Up(5, 5)), Some(child));
        }
        for (index, value) in [(0, false), (1, true)] {
            let mut style = box_style();
            style.display = taffy::Display::None;
            s.apply(vec![crate::ui::Change::Layout(grid, Box::new(style))])
                .unwrap();
            assert!(s.set_aria_selected(grid, Some(value)).is_err());
            for h in [row, cell] {
                s.set_aria_selected(h, Some(value)).unwrap();
                assert!(s.semantics(h).is_none());
            }
            s.control(row, "Select", Role::Row(index)).unwrap();
            s.render().unwrap();
            let hidden = tree(&s, "Grid");
            assert!(
                !hidden
                    .nodes
                    .iter()
                    .any(|(id, _)| *id == row.access_id() || *id == cell.access_id())
            );
            s.apply(vec![crate::ui::Change::Layout(grid, Box::new(box_style()))])
                .unwrap();
            s.render().unwrap();
            let shown = tree(&s, "Grid");
            for h in [row, cell] {
                assert_eq!(
                    shown
                        .nodes
                        .iter()
                        .find(|(id, _)| *id == h.access_id())
                        .unwrap()
                        .1
                        .is_selected(),
                    Some(value)
                );
            }
        }
        s.control(row, "Select", Role::Row(1)).unwrap();
        assert_eq!(s.aria_selected(row), Some(true));
        s.control(cell, "Select", Role::GridColumnHeader(range))
            .unwrap();
        assert_eq!(s.aria_selected(cell), None);
        s.remove(row).unwrap();
        assert_eq!(s.aria_selected(row), None);
        assert!(s.set_aria_selected(cell, Some(true)).is_err());
    }

    #[test]
    fn grid_column_sort_with_nested_button() {
        use crate::ui::{GridRange, KeyInput};
        let mut s = Scene::new(240, 100, 1.).unwrap();
        let grid = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let row = s.append(grid, box_style(), Visual::Empty).unwrap();
        let h = s.append(row, box_style(), Visual::Empty).unwrap();
        let b = s.append(h, box_style(), Visual::Empty).unwrap();
        let range = GridRange {
            start: [0, 0],
            end: [1, 1],
        };
        s.control(grid, "Files", Role::Grid([1, 1])).unwrap();
        s.set_focusable(grid, Some(false)).unwrap();
        s.control(row, "Name", Role::Row(0)).unwrap();
        s.control(h, "Name", Role::GridColumnHeader(range)).unwrap();
        s.control(b, "Sort", Role::Button).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(b));
        for (sort, expected) in [
            (
                Some(AriaSort::Ascending),
                Some(accesskit::SortDirection::Ascending),
            ),
            (
                Some(AriaSort::Descending),
                Some(accesskit::SortDirection::Descending),
            ),
            (Some(AriaSort::Other), Some(accesskit::SortDirection::Other)),
            (Some(AriaSort::None), None),
            (None, None),
        ] {
            s.set_aria_sort(h, sort).unwrap();
            s.control(h, "Name", Role::GridColumnHeader(range)).unwrap();
            assert_eq!(s.aria_sort(h), sort);
            let t = tree(&s, "Grid");
            let node = |id| &t.nodes.iter().find(|e| e.0 == id).unwrap().1;
            let n = node(h.access_id());
            assert_eq!(n.role(), accesskit::Role::ColumnHeader);
            assert_eq!(n.sort_direction(), expected);
            assert_eq!((n.row_index(), n.column_index()), (Some(0), Some(0)));
            assert_eq!(n.is_selected(), None);
            assert!(!n.supports_action(Action::Focus));
            assert!(n.children().contains(&b.access_id()));
            assert_eq!(node(b.access_id()).sort_direction(), None);
            assert!(node(b.access_id()).supports_action(Action::Click));
            assert_eq!(s.focused(), Some(b));
        }
        let edge = |key: &str, pressed| KeyInput {
            key: key.into(),
            pressed,
            ..Default::default()
        };
        assert_eq!(s.button_key(&edge("Enter", true)), Some(true));
        assert_eq!(s.dispatch(Input::Activate), Some(b));
        assert_eq!(s.button_key(&edge("Enter", false)), Some(false));
        assert_eq!(s.button_key(&edge("Space", true)), Some(false));
        assert_eq!(s.button_key(&edge("Space", false)), Some(true));
        assert_eq!(s.dispatch(Input::Activate), Some(b));
        s.dispatch(Input::Down(5, 5));
        assert_eq!(s.dispatch(Input::Up(5, 5)), Some(b));
        s.set_aria_sort(h, Some(AriaSort::Ascending)).unwrap();
        s.control(h, "Name", Role::GridCell(range)).unwrap();
        assert_eq!(s.aria_sort(h), None);
        for target in [h, b] {
            assert!(s.set_aria_sort(target, Some(AriaSort::Ascending)).is_err());
        }
    }

    #[test]
    fn grid_column_sort_with_nested_button_renumbered() {
        use crate::ui::{GridRange, KeyInput};
        let mut s = Scene::new(240, 100, 1.).unwrap();
        let grid = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let row = s.append(grid, box_style(), Visual::Empty).unwrap();
        let h = s.append(row, box_style(), Visual::Empty).unwrap();
        let b = s.append(h, box_style(), Visual::Empty).unwrap();
        let range = GridRange {
            start: [0, 0],
            end: [1, 1],
        };
        s.control(grid, "Files", Role::Grid([1, 2])).unwrap();
        s.set_focusable(grid, Some(false)).unwrap();
        s.control(row, "Name", Role::Row(0)).unwrap();
        s.control(h, "Name", Role::GridColumnHeader(range)).unwrap();
        s.control(b, "Sort", Role::Button).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(b));
        for (sort, expected) in [
            (
                Some(AriaSort::Ascending),
                Some(accesskit::SortDirection::Ascending),
            ),
            (
                Some(AriaSort::Descending),
                Some(accesskit::SortDirection::Descending),
            ),
            (Some(AriaSort::Other), Some(accesskit::SortDirection::Other)),
            (Some(AriaSort::None), None),
            (None, None),
        ] {
            s.control(h, "Name", Role::GridColumnHeader(range)).unwrap();
            s.set_aria_sort(h, sort).unwrap();
            let range = GridRange {
                start: [0, 1],
                end: [1, 2],
            };
            s.control(h, "Name", Role::GridColumnHeader(range)).unwrap();
            assert_eq!(s.aria_sort(h), sort);
            let t = tree(&s, "Grid");
            let node = |id| &t.nodes.iter().find(|e| e.0 == id).unwrap().1;
            let n = node(h.access_id());
            assert_eq!(n.role(), accesskit::Role::ColumnHeader);
            assert_eq!(n.sort_direction(), expected);
            assert_eq!((n.row_index(), n.column_index()), (Some(0), Some(1)));
            assert_eq!(n.is_selected(), None);
            assert!(!n.supports_action(Action::Focus));
            assert!(n.children().contains(&b.access_id()));
            assert_eq!(node(b.access_id()).sort_direction(), None);
            assert!(node(b.access_id()).supports_action(Action::Click));
            assert_eq!(s.focused(), Some(b));
        }
        let edge = |key: &str, pressed| KeyInput {
            key: key.into(),
            pressed,
            ..Default::default()
        };
        assert_eq!(s.button_key(&edge("Enter", true)), Some(true));
        assert_eq!(s.dispatch(Input::Activate), Some(b));
        assert_eq!(s.button_key(&edge("Enter", false)), Some(false));
        assert_eq!(s.button_key(&edge("Space", true)), Some(false));
        assert_eq!(s.button_key(&edge("Space", false)), Some(true));
        assert_eq!(s.dispatch(Input::Activate), Some(b));
        s.dispatch(Input::Down(5, 5));
        assert_eq!(s.dispatch(Input::Up(5, 5)), Some(b));
        s.set_aria_sort(h, Some(AriaSort::Ascending)).unwrap();
        s.control(h, "Name", Role::GridCell(range)).unwrap();
        assert_eq!(s.aria_sort(h), None);
        for target in [h, b] {
            assert!(s.set_aria_sort(target, Some(AriaSort::Ascending)).is_err());
        }
    }

    #[test]
    fn structural_grid_pointer_focus_without_button_or_selection() {
        use crate::ui::{GridRange, KeyInput};
        let range = GridRange {
            start: [0, 0],
            end: [1, 1],
        };
        for (role, ax) in [
            (Role::GridCell(range), accesskit::Role::GridCell),
            (Role::GridColumnHeader(range), accesskit::Role::ColumnHeader),
        ] {
            let mut s = Scene::new(240, 100, 1.).unwrap();
            let grid = s.append(s.root(), box_style(), Visual::Empty).unwrap();
            let group = s.append(grid, box_style(), Visual::Empty).unwrap();
            let row = s.append(group, box_style(), Visual::Empty).unwrap();
            let cell = s.append(row, box_style(), Visual::Empty).unwrap();
            s.control(grid, "Files", Role::Grid([1, 1])).unwrap();
            s.set_focusable(grid, Some(false)).unwrap();
            s.control(group, "", Role::RowGroup).unwrap();
            s.control(row, "File", Role::Row(0)).unwrap();
            s.control(cell, "File", role).unwrap();
            s.set_focusable(cell, Some(true)).unwrap();
            s.set_pointer_click(cell, true).unwrap();
            s.render().unwrap();
            s.dispatch(Input::Down(5, 5));
            assert_eq!(s.focused(), Some(cell));
            assert_eq!(s.dispatch(Input::Up(5, 5)), Some(cell));
            // Preview listeners run before the native default. Structural
            // controls suppress activation keys and leave arrows unhandled.
            for (key, expected) in [
                ("Enter", Some(false)),
                ("Space", Some(false)),
                ("ArrowRight", None),
            ] {
                for pressed in [true, false] {
                    assert_eq!(
                        s.button_key(&KeyInput {
                            key: key.into(),
                            pressed,
                            ..Default::default()
                        }),
                        expected
                    );
                }
            }
            assert_eq!(s.dispatch(Input::Activate), None);
            let t = tree(&s, "Grid");
            let node = |h: crate::ui::Handle| {
                &t.nodes
                    .iter()
                    .find(|(id, _)| *id == h.access_id())
                    .unwrap()
                    .1
            };
            assert_eq!(node(group).role(), accesskit::Role::RowGroup);
            let n = node(cell);
            assert_eq!(n.role(), ax);
            assert_eq!((n.row_index(), n.column_index()), (Some(0), Some(0)));
            assert_eq!(n.is_selected(), None);
            assert!(n.supports_action(Action::Focus));
            assert!(!n.supports_action(Action::Click));
        }
    }
    #[test]
    fn grid_cell_button_has_own_focus_activation_and_selection() {
        use crate::ui::{GridCell, GridRange, KeyInput};
        let mut s = Scene::new(240, 100, 1.).unwrap();
        let grid = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let row = s.append(grid, box_style(), Visual::Empty).unwrap();
        let button = s.append(row, box_style(), Visual::Empty).unwrap();
        s.control(grid, "Colors", Role::Grid([2, 3])).unwrap();
        s.set_focusable(grid, Some(false)).unwrap();
        s.control(row, "", Role::Row(1)).unwrap();
        let cell = |selected| {
            Role::GridCellButton(GridCell {
                range: GridRange {
                    start: [1, 2],
                    end: [2, 3],
                },
                selected,
            })
        };
        s.control(button, "Red", cell(false)).unwrap();
        s.render().unwrap();
        assert_eq!(s.dispatch(Input::Click(grid)), None);
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(button));
        let edge = |key: &str, pressed| KeyInput {
            key: key.into(),
            pressed,
            ..Default::default()
        };
        for key in ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"] {
            assert_eq!(s.button_key(&edge(key, true)), None);
        }
        assert_eq!(s.button_key(&edge("Enter", true)), Some(true));
        assert_eq!(s.dispatch(Input::Activate), Some(button));
        assert_eq!(s.button_key(&edge("Enter", false)), Some(false));
        assert_eq!(s.button_key(&edge("Space", true)), Some(false));
        assert_eq!(s.button_key(&edge("Space", false)), Some(true));
        assert_eq!(s.dispatch(Input::Activate), Some(button));
        s.dispatch(Input::Down(5, 5));
        assert_eq!(s.dispatch(Input::Up(5, 5)), Some(button));
        assert_eq!(s.semantics(button).unwrap().1, &cell(false));
        for selected in [false, true] {
            s.control(button, "Red", cell(selected)).unwrap();
            s.render().unwrap();
            let t = tree(&s, "Test");
            let node = |h: crate::ui::Handle| {
                &t.nodes
                    .iter()
                    .find(|(id, _)| *id == h.access_id())
                    .unwrap()
                    .1
            };
            assert_eq!(t.focus, button.access_id());
            assert_eq!(node(grid).role(), accesskit::Role::Grid);
            assert_eq!(
                (node(grid).row_count(), node(grid).column_count()),
                (Some(2), Some(3))
            );
            assert!(!node(grid).supports_action(Action::Focus));
            assert!(!node(grid).supports_action(Action::Click));
            assert_eq!(node(row).row_index(), Some(1));
            let n = node(button);
            assert_eq!(n.role(), accesskit::Role::GridCell);
            assert_eq!((n.row_index(), n.column_index()), (Some(1), Some(2)));
            assert_eq!(n.is_selected(), Some(selected));
            assert!(n.supports_action(Action::Click));
            assert!(n.supports_action(Action::Focus));
        }
        s.set_disabled(button, true).unwrap();
        s.render().unwrap();
        assert_eq!(s.hit_test(5, 5), None);
        assert_eq!(s.dispatch(Input::Click(button)), None);
    }

    #[test]
    fn composite_items_keep_pointer_capture_and_parent_focus_independent_of_active_item() {
        for (container, row) in [
            (Role::ListBox, Role::Option(false)),
            (Role::Menu, Role::MenuItemCheckbox(false)),
        ] {
            let mut s = Scene::new(180, 64, 1.).unwrap();
            let owner = s.append(s.root(), box_style(), Visual::Empty).unwrap();
            let group = s.append(owner, box_style(), Visual::Empty).unwrap();
            let item = s.append(group, box_style(), Visual::Empty).unwrap();
            s.control(owner, "Choices", container).unwrap();
            s.set_focusable(owner, Some(true)).unwrap();
            s.control(group, "Colors", Role::Group).unwrap();
            s.control(item, "Blue", row).unwrap();
            s.set_focusable(item, Some(false)).unwrap();
            s.set_accessible_disabled(item, Some(true)).unwrap();
            s.set_active_descendant(owner, Some(item)).unwrap();
            assert!(s.set_active_descendant(owner, Some(owner)).is_err());
            assert!(s.set_active_descendant(owner, Some(s.root())).is_err());
            s.render().unwrap();
            let ax = |s: &Scene| {
                tree(s, "Test")
                    .nodes
                    .iter()
                    .find(|(id, _)| *id == owner.access_id())
                    .unwrap()
                    .1
                    .active_descendant()
            };
            assert_eq!(ax(&s), Some(item.access_id()));
            assert_eq!(s.focused(), None);
            assert_eq!(s.hit_test(5, 5), Some(item));
            s.dispatch(Input::Down(5, 5));
            assert_eq!(s.focused(), Some(owner));
            assert_eq!(s.captured(), Some(item));
            assert_eq!(s.dispatch(Input::Up(5, 5)), Some(item));
            assert_eq!(s.focused(), Some(owner));
            s.set_active_descendant(owner, None).unwrap();
            assert_eq!(ax(&s), None);
            s.dispatch(Input::Down(5, 5));
            assert_eq!(s.dispatch(Input::Up(5, 5)), Some(item));
            assert_eq!(s.active_descendant(owner), None);
            assert_eq!(s.focused(), Some(owner));
            s.set_active_descendant(owner, Some(item)).unwrap();
            s.set_accessibility_hidden(item, true).unwrap();
            assert_eq!(ax(&s), None);
            s.set_accessibility_hidden(item, false).unwrap();
            assert_eq!(ax(&s), Some(item.access_id()));
            s.remove(item).unwrap();
            assert_eq!(s.active_descendant(owner), None);
        }
    }

    #[test]
    fn leaving_list_box_clears_selection_mode_until_explicitly_reset() {
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let list = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        for value in [true, false] {
            s.control(list, "Items", Role::ListBox).unwrap();
            s.set_aria_multiselectable(list, Some(value)).unwrap();
            s.control(list, "Renamed", Role::ListBox).unwrap();
            assert_eq!(s.aria_multiselectable(list), Some(value));
            for role in [Role::List, Role::ListBox] {
                s.control(list, "Items", role).unwrap();
                s.render().unwrap();
                assert_eq!(s.aria_multiselectable(list), None);
                let snapshot = s.snapshot().unwrap();
                let view = snapshot.views.iter().find(|v| v.draw.node == list).unwrap();
                assert_eq!(view.aria_multiselectable, None);
                let t = tree(&s, "Test");
                let node = &t
                    .nodes
                    .iter()
                    .find(|(id, _)| *id == list.access_id())
                    .unwrap()
                    .1;
                assert!(!node.is_multiselectable());
            }
        }
    }

    #[test]
    fn unnamed_option_checkbox_keeps_its_state_and_skips_tab() {
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let option = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let wrap = s.append(option, box_style(), Visual::Empty).unwrap();
        let check = s.append(wrap, box_style(), Visual::Empty).unwrap();
        let after = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.control(after, "After", Role::Button).unwrap();
        assert!(s.control(check, "", Role::Checkbox(false)).is_err());
        s.control(option, "Row", Role::Option(false)).unwrap();
        assert!(s.control(check, "", Role::Button).is_err());
        for (role, state) in [
            (Role::Checkbox(false), false.into()),
            (Role::Checkbox(true), true.into()),
            (Role::CheckboxMixed, accesskit::Toggled::Mixed),
        ] {
            s.control(check, "", role).unwrap();
            s.set_tab_stop(check, false).unwrap();
            s.render().unwrap();
            let t = tree(&s, "Test");
            let n = &t
                .nodes
                .iter()
                .find(|(id, _)| *id == check.access_id())
                .unwrap()
                .1;
            assert_eq!(n.role(), accesskit::Role::CheckBox);
            assert_eq!(n.label(), None);
            assert_eq!(n.toggled(), Some(state));
        }
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(option));
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(after));
    }

    #[test]
    fn navigation_preserves_list_children_and_current_state() {
        use crate::ui::AriaCurrent as Current;
        use accesskit::AriaCurrent as Native;
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let nav = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let list = s.append(nav, box_style(), Visual::Empty).unwrap();
        let item = s.append(list, box_style(), Visual::Empty).unwrap();
        let link = s.append(item, box_style(), Visual::Empty).unwrap();
        let leaf = s.append(item, box_style(), text("Section")).unwrap();
        s.control(nav, "Contents", Role::Navigation).unwrap();
        s.control(list, "", Role::List).unwrap();
        s.control(item, "", Role::ListItem).unwrap();
        assert!(s.control(link, "", Role::Link).is_err());
        s.control(link, "Index", Role::Link).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(link));
        let t = tree(&s, "Test");
        let find = |h: crate::ui::Handle| {
            &t.nodes
                .iter()
                .find(|(id, _)| *id == h.access_id())
                .unwrap()
                .1
        };
        for (h, role, child) in [
            (nav, accesskit::Role::Navigation, list),
            (list, accesskit::Role::List, item),
            (item, accesskit::Role::ListItem, link),
        ] {
            let node = find(h);
            assert_eq!(node.role(), role);
            assert!(node.children().contains(&child.access_id()));
            assert!(!node.supports_action(Action::Focus));
            assert!(!node.supports_action(Action::Click));
        }
        assert_eq!(find(nav).label(), Some("Contents"));
        assert_eq!(find(list).label(), None);
        assert_eq!(find(item).label(), None);
        assert!(find(item).children().contains(&leaf.access_id()));
        assert_eq!(find(leaf).value(), Some("Section"));
        assert_eq!(find(link).aria_current(), None);
        for (v, expected) in [
            (Current::Page, Native::Page),
            (Current::Step, Native::Step),
            (Current::Location, Native::Location),
            (Current::Date, Native::Date),
            (Current::Time, Native::Time),
            (Current::True, Native::True),
            (Current::False, Native::False),
        ] {
            s.set_aria_current(link, Some(v)).unwrap();
            s.render().unwrap();
            let t = tree(&s, "Test");
            let node = &t
                .nodes
                .iter()
                .find(|(id, _)| *id == link.access_id())
                .unwrap()
                .1;
            assert_eq!(node.aria_current(), Some(expected));
            assert_eq!(node.is_selected(), None);
            assert_eq!(t.focus, link.access_id());
            let snap = s.snapshot().unwrap();
            assert_eq!(
                snap.views
                    .iter()
                    .find(|v| v.draw.node == link)
                    .unwrap()
                    .aria_current,
                Some(v)
            );
        }
        s.set_aria_current(link, None).unwrap();
        assert_eq!(
            tree(&s, "Test")
                .nodes
                .iter()
                .find(|(id, _)| *id == link.access_id())
                .unwrap()
                .1
                .aria_current(),
            None
        );
        s.set_aria_current(item, Some(Current::Page)).unwrap();
        s.remove(item).unwrap();
        assert_eq!(s.aria_current(item), None);
        assert!(s.set_aria_current(item, None).is_err());
    }

    #[test]
    fn tab_selection_can_be_omitted_without_changing_activation() {
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        for (role, selected) in [
            (Role::TabUnspecified, None),
            (Role::Tab(false), Some(false)),
            (Role::Tab(true), Some(true)),
            (Role::TabUnspecified, None),
        ] {
            s.control(h, "Details", role).unwrap();
            s.render().unwrap();
            if s.focused().is_none() {
                s.dispatch(Input::Tab(false));
            }
            let t = tree(&s, "Test");
            let tab = &t
                .nodes
                .iter()
                .find(|(id, _)| *id == h.access_id())
                .unwrap()
                .1;
            assert_eq!(t.focus, h.access_id());
            assert_eq!(tab.role(), accesskit::Role::Tab);
            assert_eq!(tab.is_selected(), selected);
            assert!(tab.supports_action(Action::Focus));
            assert!(tab.supports_action(Action::Click));
            for (key, pressed, activate) in [
                ("Enter", true, true),
                ("Enter", false, false),
                ("Space", true, false),
                ("Space", false, true),
            ] {
                assert_eq!(
                    s.button_key(&crate::ui::KeyInput {
                        key: key.into(),
                        pressed,
                        ..Default::default()
                    }),
                    Some(activate)
                );
                if activate {
                    assert_eq!(s.dispatch(Input::Activate), Some(h));
                }
            }
        }
        s.set_tab_stop(h, false).unwrap();
        s.dispatch(Input::Blur);
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), None);
        s.dispatch(Input::Focus(h));
        assert_eq!(s.focused(), Some(h));
    }

    #[test]
    fn note_only_exposes_focus_when_requested() {
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.control(h, "", Role::Note).unwrap();
        for enabled in [false, true, false] {
            s.set_focusable(h, enabled.then_some(true)).unwrap();
            s.set_tab_stop(h, false).unwrap();
            s.render().unwrap();
            let t = tree(&s, "Test");
            let node = &t
                .nodes
                .iter()
                .find(|(id, _)| *id == h.access_id())
                .unwrap()
                .1;
            assert_eq!(node.role(), accesskit::Role::Note);
            assert!(node.label().is_none());
            assert_eq!(node.supports_action(Action::Focus), enabled);
            assert!(!node.supports_action(Action::Click));
        }
    }

    #[test]
    #[cfg(feature = "text-input")]
    fn editable_combo_retains_selection_and_ime_through_popup_interaction() {
        use crate::ui::{AriaAutoComplete as Mode, Edit, OverlayOptions};
        let mut s = Scene::new(400, 240, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        assert!(s.control(h, "Colors", Role::EditableComboBox).is_err());
        s.text_area(h, "Colors", "").unwrap();
        assert!(s.control(h, "Colors", Role::EditableComboBox).is_err());
        s.text_field(h, "Colors", "Blue").unwrap();
        s.set_password(h, true).unwrap();
        assert!(s.control(h, "Colors", Role::EditableComboBox).is_err());
        s.set_password(h, false).unwrap();
        s.control(h, "Colors", Role::EditableComboBox).unwrap();
        assert!(s.set_password(h, true).is_err());
        s.set_expanded(h, Some(true)).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Focus(h));
        s.set_editor_selection(h, 1, 3).unwrap();
        let panel = s
            .anchored_overlay_with(
                h,
                Visual::Empty,
                OverlayOptions {
                    width: Some(160.),
                    height: Some(60.),
                    ..Default::default()
                },
            )
            .unwrap();
        s.set_overlay_manual(panel, true).unwrap();
        let list = s.append(panel, box_style(), Visual::Empty).unwrap();
        let item = s.append(list, box_style(), Visual::Empty).unwrap();
        s.control(list, "", Role::ListBox).unwrap();
        s.control(item, "Blue", Role::Option(true)).unwrap();
        s.set_focusable(item, Some(false)).unwrap();
        s.set_controls(h, Some(list)).unwrap();
        s.set_active_descendant(h, Some(item)).unwrap();
        s.render().unwrap();
        let [x, y, _, _] = s.bounds(item).unwrap().unwrap().edges();
        s.dispatch(Input::Down(x + 2, y + 2));
        assert_eq!(s.dispatch(Input::Up(x + 2, y + 2)), Some(item));
        assert_eq!(s.focused(), Some(h));
        assert_eq!(s.editor(h).unwrap().selection_offsets(), [1, 3]);
        use accesskit::AutoComplete as Ax;
        for (mode, expected) in [
            (None, None),
            (Some(Mode::Inline), Some(Ax::Inline)),
            (Some(Mode::Both), Some(Ax::Both)),
            (Some(Mode::None), None),
            (Some(Mode::List), Some(Ax::List)),
        ] {
            s.set_aria_autocomplete(h, mode).unwrap();
            s.render().unwrap();
            let t = tree(&s, "Test");
            let n = &t
                .nodes
                .iter()
                .find(|(id, _)| *id == h.access_id())
                .unwrap()
                .1;
            assert_eq!(n.role(), accesskit::Role::EditableComboBox);
            assert_eq!(n.auto_complete(), expected);
            assert_eq!(n.value(), Some("Blue"));
            assert!(n.supports_action(Action::SetValue));
            assert!(n.supports_action(Action::SetTextSelection));
            assert_eq!(n.active_descendant(), Some(item.access_id()));
            assert_eq!(
                s.snapshot()
                    .unwrap()
                    .views
                    .iter()
                    .find(|v| v.draw.node == h)
                    .unwrap()
                    .aria_autocomplete,
                mode
            );
        }
        s.edit(Edit::Preedit("候".into(), None));
        s.control(h, "Colors", Role::EditableComboBox).unwrap();
        assert!(s.editor(h).unwrap().composing());
        s.edit(Edit::Commit("候".into()));
        assert_eq!(s.accessible_value(h), Some("B候e"));
        s.dismiss();
        s.control(h, "Colors", Role::TextInput).unwrap();
        assert_eq!(s.aria_autocomplete(h), None);
        assert_eq!(s.accessible_value(h), Some("B候e"));
    }

    #[test]
    #[cfg(feature = "text-input")]
    fn search_box_preserves_editor_and_composition() {
        use crate::ui::Edit;
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        assert!(s.control(h, "Query", Role::SearchBox).is_err());
        s.text_area(h, "Query", "").unwrap();
        assert!(s.control(h, "Query", Role::SearchBox).is_err());
        assert!(s.editor(h).unwrap().is_multiline());
        s.text_field(h, "Query", "").unwrap();
        s.set_password(h, true).unwrap();
        assert!(s.control(h, "Query", Role::SearchBox).is_err());
        s.set_password(h, false).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Focus(h));
        s.edit(Edit::Preedit("候".into(), None));
        s.control(h, "Query", Role::SearchBox).unwrap();
        assert!(s.editor(h).unwrap().composing());
        assert!(s.set_password(h, true).is_err());
        s.edit(Edit::Commit("候选".into()));
        s.render().unwrap();
        let t = tree(&s, "Test");
        assert_eq!(t.focus, h.access_id());
        let node = &t
            .nodes
            .iter()
            .find(|(id, _)| *id == h.access_id())
            .unwrap()
            .1;
        assert_eq!(node.role(), accesskit::Role::SearchInput);
        assert_eq!(node.value(), Some("候选"));
        assert!(node.supports_action(Action::Focus));
        s.control(h, "Query", Role::TextInput).unwrap();
        assert_eq!(s.focused(), Some(h));
        assert_eq!(s.editor(h).unwrap().text(), "候选");
        s.edit(Edit::Undo);
        assert_eq!(s.editor(h).unwrap().text(), "");
    }

    #[test]
    #[cfg(feature = "text-input")]
    fn spin_range_request_edits_once_without_committing_the_model() {
        use crate::ui::Edit;
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.text_field(h, "Amount", "4 kg").unwrap();
        s.control(h, "Amount", Role::SpinButton).unwrap();
        s.set_spin_value(h, Some(3.), Some(7.), Some(4.), Some("4 kg".into()))
            .unwrap();
        s.render().unwrap();
        let request = |value| ActionRequest {
            target_tree: TreeId::ROOT,
            target_node: h.access_id(),
            action: Action::SetValue,
            data: Some(accesskit::ActionData::NumericValue(value)),
        };
        let tree = tree(&s, "App");
        let node = &tree
            .nodes
            .iter()
            .find(|(id, _)| *id == h.access_id())
            .unwrap()
            .1;
        assert_eq!(node.numeric_value(), Some(4.));
        assert!(node.supports_action(Action::SetValue));
        let value = 4.000000000000001_f64;
        assert!(range_action(&mut s, &request(value)));
        assert_eq!(
            s.editor(h)
                .unwrap()
                .text()
                .parse::<f64>()
                .unwrap()
                .to_bits(),
            value.to_bits()
        );
        assert_eq!(s.focused(), None);
        assert_eq!(s.spin_value(h).unwrap().now, Some(4.));
        assert_eq!(s.spin_value(h).unwrap().value_text.as_deref(), Some("4 kg"));
        s.dispatch(Input::Focus(h));
        assert!(range_action(&mut s, &request(value)));
        s.edit(Edit::Undo);
        assert_eq!(s.editor(h).unwrap().text(), "4 kg");
        s.edit(Edit::Redo);
        assert_eq!(s.editor(h).unwrap().text(), value.to_string());
        assert_eq!(s.focused(), Some(h));
    }

    #[test]
    #[cfg(feature = "text-input")]
    fn spin_range_rechecks_eligibility_and_preserves_controlled_selection() {
        use crate::ui::Edit;
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.text_field(h, "Amount", "").unwrap();
        s.control(h, "Amount", Role::SpinButton).unwrap();
        s.set_spin_value(h, Some(3.), Some(7.), None, Some("Pending".into()))
            .unwrap();
        s.render().unwrap();
        let request = |value| ActionRequest {
            target_tree: TreeId::ROOT,
            target_node: h.access_id(),
            action: Action::SetValue,
            data: Some(accesskit::ActionData::NumericValue(value)),
        };
        assert!(!range_action(&mut s, &request(4.)));
        assert_eq!(s.accessible_value(h), Some(""));
        assert_eq!(s.spin_value(h).unwrap().now, None);
        let mut string = request(4.);
        string.data = Some(accesskit::ActionData::Value("4 kg".into()));
        assert!(range_action(&mut s, &string));
        s.set_spin_value(h, Some(3.), Some(7.), Some(4.), None)
            .unwrap();
        s.set_editor_controlled(h, true).unwrap();
        s.dispatch(Input::Focus(h));
        s.set_editor_selection(h, 4, 1).unwrap();
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 2.99, 7.01] {
            assert!(!range_action(&mut s, &request(invalid)));
        }
        s.on_edit_preview(move |_, _, cmd| matches!(cmd, Edit::Commit(text) if text == "5"));
        assert!(!range_action(&mut s, &request(5.)));
        assert_eq!(s.editor(h).unwrap().selection_offsets(), [4, 1]);
        assert!(range_action(&mut s, &request(3.)));
        assert_eq!(s.accessible_value(h), Some("3"));
        assert!(s.reconcile_editor(h, "4 kg").unwrap());
        assert_eq!(s.editor(h).unwrap().selection_offsets(), [4, 1]);
        assert!(range_action(&mut s, &request(7.)));
        assert!(!s.reconcile_editor(h, "7").unwrap());
        s.edit(Edit::Preedit("文".into(), None));
        assert!(!range_action(&mut s, &request(6.)));
        assert!(!range_action(&mut s, &string));
        assert!(s.editor(h).unwrap().composing());
        s.edit(Edit::Cancel);
        s.set_editor_read_only(h, true).unwrap();
        assert!(!range_action(&mut s, &request(6.)));
        assert!(!range_action(&mut s, &string));
        s.set_editor_read_only(h, false).unwrap();
        s.set_accessible_disabled(h, Some(true)).unwrap();
        assert!(!range_action(&mut s, &request(6.)));
        assert!(!range_action(&mut s, &string));
        s.set_accessible_disabled(h, None).unwrap();
        s.set_disabled(h, true).unwrap();
        assert!(!range_action(&mut s, &request(6.)));
        assert!(!range_action(&mut s, &string));
        s.set_disabled(h, false).unwrap();
        s.control(h, "Amount", Role::TextInput).unwrap();
        assert!(!range_action(&mut s, &request(6.)));
        assert_eq!(s.accessible_value(h), Some("7"));
    }

    #[test]
    #[cfg(feature = "text-input")]
    fn spin_range_same_node_tracks_optional_number_independently_of_editor_value() {
        use accesskit::ActionData;
        let mut s = Scene::new(200, 64, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.text_field(h, "Amount", "").unwrap();
        s.control(h, "Amount", Role::SpinButton).unwrap();
        s.render().unwrap();
        let id = h.access_id();
        let request = |data| ActionRequest {
            target_tree: TreeId::ROOT,
            target_node: id,
            action: Action::SetValue,
            data: Some(data),
        };
        let precise = 4.000000000000001_f64;
        let old_request = request(ActionData::NumericValue(precise));
        for (now, display) in [
            (None, ""),
            (Some(precise), "4 kg"),
            (None, "Pending"),
            (Some(6.), "6"),
        ] {
            s.set_spin_value(h, Some(3.), Some(7.), now, Some("Pending".into()))
                .unwrap();
            assert!(range_action(
                &mut s,
                &request(ActionData::Value(display.into()))
            ));
            s.render().unwrap();
            let t = tree(&s, "App");
            let n = &t.nodes.iter().find(|(k, _)| *k == id).unwrap().1;
            assert_eq!(n.role(), accesskit::Role::SpinButton);
            assert_eq!(n.numeric_value().map(f64::to_bits), now.map(f64::to_bits));
            assert_eq!(
                (n.min_numeric_value(), n.max_numeric_value()),
                (Some(3.), Some(7.))
            );
            assert_eq!(n.value(), Some(display));
            assert!(n.supports_action(Action::SetValue));
            if now.is_none() {
                assert!(!range_action(&mut s, &old_request));
                assert_eq!(s.accessible_value(h), Some(display));
            }
            assert_eq!(s.focused(), None);
        }
        assert!(range_action(&mut s, &old_request));
        assert_eq!(s.spin_value(h).unwrap().now, Some(6.));
        assert_eq!(s.editor(h).unwrap().text(), precise.to_string());
    }

    #[test]
    #[cfg(feature = "text-input")]
    fn spin_range_role_alone_does_not_authorize_numeric_writes() {
        let mut s = Scene::new(200, 64, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.text_field(h, "Amount", "4").unwrap();
        s.control(h, "Amount", Role::SpinButton).unwrap();
        s.render().unwrap();
        let send = |s: &mut Scene, data| {
            range_action(
                s,
                &ActionRequest {
                    target_node: h.access_id(),
                    target_tree: TreeId::ROOT,
                    action: Action::SetValue,
                    data: Some(data),
                },
            )
        };
        let numeric = accesskit::ActionData::NumericValue;
        let precise = 4.000000000000001_f64;
        assert!(!send(&mut s, numeric(precise)));
        assert_eq!(s.accessible_value(h), Some("4"));
        s.set_spin_value(h, None, None, Some(4.), None).unwrap();
        for value in [-precise, precise] {
            assert!(send(&mut s, numeric(value)));
            assert_eq!(
                s.accessible_value(h)
                    .unwrap()
                    .parse::<f64>()
                    .unwrap()
                    .to_bits(),
                value.to_bits()
            );
        }
        s.set_spin_value(h, None, None, None, None).unwrap();
        assert!(!send(&mut s, numeric(-precise)));
        assert!(send(&mut s, accesskit::ActionData::Value("Pending".into())));
        assert_eq!(s.accessible_value(h), Some("Pending"));
        assert_eq!(s.spin_value(h).unwrap().now, None);
    }

    #[test]
    #[cfg(feature = "text-input")]
    fn spin_range_and_string_share_edit_outcomes_without_synthetic_submission() {
        use crate::ui::{Edit, EditOutcome};
        use accesskit::ActionData;
        use std::{cell::RefCell, rc::Rc};
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.text_field(h, "Amount", "4").unwrap();
        s.control(h, "Amount", Role::SpinButton).unwrap();
        s.set_spin_value(h, Some(3.), Some(7.), Some(4.), None)
            .unwrap();
        s.render().unwrap();
        let send = |s: &mut Scene, data| {
            range_action(
                s,
                &ActionRequest {
                    target_tree: TreeId::ROOT,
                    target_node: h.access_id(),
                    action: Action::SetValue,
                    data: Some(data),
                },
            )
        };
        let log = Rc::new(RefCell::new(std::vec::Vec::new()));
        let out = log.clone();
        s.on_edit_preview(|_, _, cmd| matches!(cmd,Edit::Commit(v) if v=="5"));
        s.on_edit_result(move |_, target, cmd, result| {
            assert_eq!(target, h);
            if let Edit::Commit(v) = cmd {
                out.borrow_mut().push((v.clone(), result));
            }
        });
        for v in [ActionData::NumericValue(5.), ActionData::Value("5".into())] {
            assert!(!send(&mut s, v));
        }
        assert!(send(&mut s, ActionData::NumericValue(6.)));
        assert!(send(&mut s, ActionData::Value("6".into())));
        assert!(send(&mut s, ActionData::Value("6 kg".into())));
        assert_eq!(
            log.borrow().as_slice(),
            &[
                ("5".into(), EditOutcome::Prevented),
                ("5".into(), EditOutcome::Prevented),
                ("6".into(), EditOutcome::Changed),
                ("6 kg".into(), EditOutcome::Changed),
            ]
        );
        assert_eq!(s.focused(), None);
        assert_eq!(s.spin_value(h).unwrap().now, Some(4.));
        s.dispatch(Input::Focus(h));
        s.edit(Edit::Undo);
        assert_eq!(s.accessible_value(h), Some("6"));
        s.edit(Edit::Undo);
        assert_eq!(s.accessible_value(h), Some("4"));
    }

    #[test]
    #[cfg(feature = "text-input")]
    fn spin_button_reports_editor_text_even_when_range_text_is_stale() {
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.text_field(h, "Count", "").unwrap();
        s.control(h, "Count", Role::SpinButton).unwrap();
        s.render().unwrap();
        for (text, now) in [
            ("", None),
            ("Pending", None),
            ("4 kg", Some(4.)),
            ("4 kg", Some(5.)),
            ("6", Some(6.)),
            ("5", None),
            ("", Some(6.)),
            ("Invalid", None),
        ] {
            s.set_spin_value(h, Some(3.), Some(7.), now, Some("Pending".into()))
                .unwrap();
            assert!(s.set_accessible_editor_value(h, text));
            for focused in [false, true] {
                s.dispatch(if focused {
                    Input::Focus(h)
                } else {
                    Input::Blur
                });
                s.render().unwrap();
                let t = tree(&s, "Test");
                assert_eq!(t.focus == h.access_id(), focused);
                let node = &t
                    .nodes
                    .iter()
                    .find(|(id, _)| *id == h.access_id())
                    .unwrap()
                    .1;
                assert_eq!(node.value(), Some(text));
                assert_eq!(node.numeric_value(), now);
                assert_eq!(node.min_numeric_value(), Some(3.));
                assert_eq!(node.max_numeric_value(), Some(7.));
                assert_eq!(
                    s.spin_value(h).unwrap().value_text.as_deref(),
                    Some("Pending")
                );
                assert_eq!(s.accessible_value(h), Some(text));
                let snapshot = s.snapshot().unwrap();
                let view = snapshot.views.iter().find(|v| v.draw.node == h).unwrap();
                assert_eq!(view.value.as_deref(), Some(text));
                assert_eq!(view.spin_value.as_ref(), s.spin_value(h));
            }
        }
    }

    #[test]
    #[cfg(feature = "text-input")]
    fn spin_button_preserves_editor_and_exposes_optional_range() {
        use crate::ui::{Edit, KeyInput};
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        assert!(s.control(h, "Count", Role::SpinButton).is_err());
        s.text_field(h, "Count", "1").unwrap();
        s.render().unwrap();
        s.dispatch(Input::Focus(h));
        s.edit(Edit::Type("2".into()));
        s.control(h, "Count", Role::SpinButton).unwrap();
        s.set_spin_value(h, Some(-0.5), Some(20.), Some(12.), Some("12 units".into()))
            .unwrap();
        assert!(
            s.set_spin_value(h, None, None, Some(f64::NAN), None)
                .is_err()
        );
        assert!(s.set_spin_value(h, Some(2.), Some(1.), None, None).is_err());
        assert!(s.set_password(h, true).is_err());
        s.render().unwrap();
        let t = tree(&s, "Test");
        assert_eq!(t.focus, h.access_id());
        let node = &t
            .nodes
            .iter()
            .find(|(id, _)| *id == h.access_id())
            .unwrap()
            .1;
        assert_eq!(node.role(), accesskit::Role::SpinButton);
        assert_eq!(node.min_numeric_value(), Some(-0.5));
        assert_eq!(node.max_numeric_value(), Some(20.));
        assert_eq!(node.numeric_value(), Some(12.));
        assert_eq!(node.value(), Some("12"));
        assert_eq!(
            s.spin_value(h).unwrap().value_text.as_deref(),
            Some("12 units")
        );
        assert!(node.supports_action(Action::Focus));
        assert_eq!(s.editor(h).unwrap().text(), "12");
        let snap = s.snapshot().unwrap();
        let view = snap.views.iter().find(|v| v.draw.node == h).unwrap();
        assert_eq!(view.spin_value.as_ref(), s.spin_value(h));
        assert_eq!(view.value.as_deref(), Some("12"));
        assert_eq!(
            view.spin_value.as_ref().unwrap().value_text.as_deref(),
            Some("12 units")
        );
        s.on_key(h, |_, key| key.pressed && key.key == "ArrowUp")
            .unwrap();
        let up = KeyInput {
            key: "ArrowUp".into(),
            pressed: true,
            ..Default::default()
        };
        assert!(s.route_key(&up));
        s.edit(Edit::Preedit("3".into(), None));
        assert!(!s.route_key(&up));
        s.edit(Edit::Cancel);
        s.edit(Edit::Undo);
        assert_eq!(s.editor(h).unwrap().text(), "1");
        s.set_spin_value(h, None, None, None, None).unwrap();
        let t = tree(&s, "Test");
        let node = &t
            .nodes
            .iter()
            .find(|(id, _)| *id == h.access_id())
            .unwrap()
            .1;
        assert_eq!(node.value(), Some("1"));
        assert_eq!(
            (
                node.min_numeric_value(),
                node.max_numeric_value(),
                node.numeric_value()
            ),
            (None, None, None)
        );
        s.control(h, "Count", Role::TextInput).unwrap();
        assert!(s.spin_value(h).is_none());
        assert_eq!(s.focused(), Some(h));
        s.edit(Edit::Redo);
        assert_eq!(s.editor(h).unwrap().text(), "12");
        s.set_password(h, true).unwrap();
        assert!(s.control(h, "Count", Role::SpinButton).is_err());
        assert_eq!(s.accessible_value(h), None);
        s.text_area(h, "Notes", "A").unwrap();
        assert!(s.control(h, "Count", Role::SpinButton).is_err());
    }

    #[test]
    fn toggle_button_state_is_owned_by_the_host() {
        let mut s = Scene::new(120, 48, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        assert!(s.set_aria_pressed(h, Some(true)).is_err());
        s.control(h, "Pin", Role::Button).unwrap();
        s.render().unwrap();
        let check = |s: &Scene, expected: Option<bool>| {
            let t = tree(s, "Test");
            let n = &t
                .nodes
                .iter()
                .find(|(id, _)| *id == h.access_id())
                .unwrap()
                .1;
            assert_eq!(n.role(), accesskit::Role::Button);
            assert_eq!(n.toggled(), expected.map(Into::into));
            assert_eq!(s.aria_pressed(h), expected);
            assert!(n.supports_action(Action::Focus));
            assert!(n.supports_action(Action::Click));
        };
        check(&s, None);
        for value in [false, true] {
            s.set_aria_pressed(h, Some(value)).unwrap();
            s.control(h, "Updated", Role::Button).unwrap();
            s.dispatch(Input::Down(5, 5));
            assert!(s.control_state(h).unwrap().pressed);
            check(&s, Some(value));
            s.dispatch(Input::Up(5, 5));
            assert!(!s.control_state(h).unwrap().pressed);
            check(&s, Some(value));
            s.dispatch(Input::Activate);
            check(&s, Some(value));
        }
        s.set_accessibility_hidden(h, true).unwrap();
        assert!(
            tree(&s, "Test")
                .nodes
                .iter()
                .all(|(id, _)| *id != h.access_id())
        );
        s.set_accessibility_hidden(h, false).unwrap();
        check(&s, Some(true));
        s.set_aria_pressed(h, None).unwrap();
        check(&s, None);
        s.set_aria_pressed(h, Some(false)).unwrap();
        s.control(h, "Title", Role::Label).unwrap();
        assert_eq!(s.aria_pressed(h), None);
        assert!(s.set_aria_pressed(h, Some(true)).is_err());
        s.control(h, "Pin", Role::Button).unwrap();
        check(&s, None);
        s.set_aria_pressed(h, Some(true)).unwrap();
        s.remove(h).unwrap();
        assert_eq!(s.aria_pressed(h), None);
        assert!(s.set_aria_pressed(h, None).is_err());
    }

    #[test]
    fn unnamed_separator_preserves_orientation_without_actions() {
        let mut s = Scene::new(120, 48, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        assert!(s.control(h, "", Role::Button).is_err());
        s.control(h, "", Role::Separator).unwrap();
        s.set_orientation_vertical(h, true).unwrap();
        for label in ["", "Named", "  "] {
            s.control(h, label, Role::Separator).unwrap();
            s.render().unwrap();
            let t = tree(&s, "Test");
            let n = &t
                .nodes
                .iter()
                .find(|(id, _)| *id == h.access_id())
                .unwrap()
                .1;
            assert_eq!(n.label(), (!label.trim().is_empty()).then_some(label));
            assert_eq!(n.role(), accesskit::Role::Splitter);
            assert_eq!(n.orientation(), Some(accesskit::Orientation::Vertical));
            assert!(!n.supports_action(Action::Focus));
            assert!(!n.supports_action(Action::Click));
        }
    }

    #[test]
    fn orientation_is_semantic_and_resets_on_role_change() {
        use accesskit::Orientation::{Horizontal, Vertical};
        let mut s = Scene::new(120, 48, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        assert!(s.set_orientation_vertical(h, true).is_err());
        s.render().unwrap();
        let bounds = s.layout_bounds(h).unwrap();
        for (role, expected, default) in [
            (Role::Separator, accesskit::Role::Splitter, Some(Horizontal)),
            (Role::TabList, accesskit::Role::TabList, None),
            (Role::RadioGroup, accesskit::Role::RadioGroup, None),
        ] {
            s.control(h, "Items", role.clone()).unwrap();
            for (setting, axis) in [
                (None, default),
                (Some(false), Some(Horizontal)),
                (Some(true), Some(Vertical)),
            ] {
                if let Some(vertical) = setting {
                    s.set_orientation_vertical(h, vertical).unwrap();
                    s.control(h, "Updated", role.clone()).unwrap();
                }
                s.render().unwrap();
                assert_eq!(s.orientation_vertical(h), axis.map(|v| v == Vertical));
                let t = tree(&s, "Test");
                let n = &t
                    .nodes
                    .iter()
                    .find(|(id, _)| *id == h.access_id())
                    .unwrap()
                    .1;
                assert_eq!(n.role(), expected);
                assert_eq!(n.orientation(), axis);
                assert!(!n.supports_action(Action::Focus));
                assert!(!n.supports_action(Action::Click));
                assert_eq!(t.focus, s.root().access_id());
                assert_eq!(s.layout_bounds(h).unwrap(), bounds);
            }
        }
        s.control(h, "Text", Role::Label).unwrap();
        assert_eq!(s.orientation_vertical(h), None);
        assert!(s.set_orientation_vertical(h, true).is_err());
        s.remove(h).unwrap();
        assert!(s.set_orientation_vertical(h, true).is_err());
    }

    #[test]
    fn dialog_preserves_optional_modality_in_the_snapshot() {
        let mut s = Scene::new(320, 200, 1.).unwrap();
        let h = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        for (role, expected) in [
            (Role::Dialog, accesskit::Role::Dialog),
            (Role::AlertDialog, accesskit::Role::AlertDialog),
            (Role::Dialog, accesskit::Role::Dialog),
        ] {
            s.control(h, "Settings", role).unwrap();
            for value in [Some(true), Some(false), None] {
                s.set_aria_modal(h, value).unwrap();
                s.render().unwrap();
                let snapshot = s.snapshot().unwrap();
                assert_eq!(
                    snapshot
                        .views
                        .iter()
                        .find(|v| v.draw.node == h)
                        .unwrap()
                        .aria_modal,
                    value
                );
                let t = tree(&s, "Test");
                let n = &t
                    .nodes
                    .iter()
                    .find(|(id, _)| *id == h.access_id())
                    .unwrap()
                    .1;
                assert_eq!(n.role(), expected);
                assert_eq!(n.is_modal(), value == Some(true));
                assert!(!n.supports_action(Action::Focus));
            }
            s.set_aria_modal(h, Some(true)).unwrap();
        }
        s.control(h, "", Role::Group).unwrap();
        assert_eq!(s.aria_modal(h), None);
    }

    #[test]
    fn tooltip_has_no_focus_or_click_actions() {
        let mut s = Scene::new(180, 100, 1.).unwrap();
        let owner = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.control(owner, "Open", Role::Button).unwrap();
        s.render().unwrap();
        let h = s
            .anchored_hint(
                owner,
                Visual::Empty,
                crate::ui::HintOptions {
                    width: Some(80.),
                    height: Some(24.),
                    ..Default::default()
                },
            )
            .unwrap();
        s.control(h, "Description", Role::Tooltip).unwrap();
        s.render().unwrap();
        let t = tree(&s, "Test");
        let n = &t
            .nodes
            .iter()
            .find(|(id, _)| *id == h.access_id())
            .unwrap()
            .1;
        assert_eq!(n.role(), accesskit::Role::Tooltip);
        assert_eq!(n.label(), Some("Description"));
        assert!(!n.supports_action(Action::Focus));
        assert!(!n.supports_action(Action::Click));
    }

    #[test]
    #[cfg(feature = "text-input")]
    fn alert_is_a_single_assertive_message_without_actions() {
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let alert = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        let leaf = s.append(alert, box_style(), text("Required")).unwrap();
        let field = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.text_field(field, "Name", "").unwrap();
        for message in ["Required", "Invalid value"] {
            s.apply(vec![crate::ui::Change::Visual(leaf, text(message))])
                .unwrap();
            s.control(alert, message, Role::Alert).unwrap();
            s.set_accessible_description(field, Some(message.into()))
                .unwrap();
            s.render().unwrap();
            s.dispatch(Input::Tab(false));
            s.dispatch(Input::Focus(alert));
            assert_eq!(s.focused(), Some(field));
            let t = tree(&s, "Test");
            let node = &t
                .nodes
                .iter()
                .find(|(id, _)| *id == alert.access_id())
                .unwrap()
                .1;
            assert_eq!(node.role(), accesskit::Role::Alert);
            assert_eq!(node.live(), Some(accesskit::Live::Assertive));
            assert_eq!(node.label(), Some(message));
            assert!(node.children().is_empty());
            assert!(!t.nodes.iter().any(|(id, _)| *id == leaf.access_id()));
            assert_eq!(
                t.nodes
                    .iter()
                    .find(|(id, _)| *id == field.access_id())
                    .unwrap()
                    .1
                    .description(),
                Some(message)
            );
            for action in [Action::Focus, Action::Click] {
                assert!(!node.supports_action(action));
                assert!(
                    input(
                        &s,
                        ActionRequest {
                            action,
                            target_tree: TreeId::ROOT,
                            target_node: alert.access_id(),
                            data: None
                        }
                    )
                    .is_none()
                );
            }
        }
        s.set_accessibility_hidden(alert, true).unwrap();
        assert!(
            tree(&s, "Test")
                .nodes
                .iter()
                .all(|(id, _)| *id != alert.access_id() && *id != leaf.access_id())
        );
    }

    #[test]
    fn static_text_is_readable_but_not_a_control() {
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let button = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.control(button, "Next", Role::Button).unwrap();
        let group = s.append(s.root(), box_style(), Visual::Empty).unwrap();
        s.control(group, "Details", Role::Group).unwrap();
        let leaf = s.append(group, box_style(), text("Pending")).unwrap();
        let explicit = s.append(s.root(), box_style(), text("Caption")).unwrap();
        s.control(explicit, "Title", Role::Label).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Focus(button));
        s.render().unwrap();
        let t = tree(&s, "Test");
        let find = |h: crate::ui::Handle| {
            &t.nodes
                .iter()
                .find(|(id, _)| *id == h.access_id())
                .unwrap()
                .1
        };
        let label = find(leaf);
        assert_eq!(label.role(), accesskit::Role::Label);
        assert_eq!(label.value(), Some("Pending"));
        assert_eq!(label.label(), None);
        assert!(label.bounds().is_some());
        assert_eq!(find(group).children(), &[leaf.access_id()]);
        assert_eq!(find(explicit).label(), Some("Title"));
        assert_eq!(find(explicit).value(), None);
        assert!(s.semantics(leaf).is_none());
        assert_eq!(t.focus, button.access_id());
        for action in [Action::Focus, Action::Click] {
            assert!(!label.supports_action(action));
            assert!(
                input(
                    &s,
                    ActionRequest {
                        action,
                        target_tree: TreeId::ROOT,
                        target_node: leaf.access_id(),
                        data: None
                    }
                )
                .is_none()
            );
        }
        s.set_accessibility_hidden(group, true).unwrap();
        assert!(
            tree(&s, "Test")
                .nodes
                .iter()
                .all(|(id, _)| *id != leaf.access_id())
        );
        s.set_accessibility_hidden(group, false).unwrap();
        s.apply(vec![crate::ui::Change::Visual(leaf, text("Done"))])
            .unwrap();
        s.render().unwrap();
        let t = tree(&s, "Test");
        assert!(
            t.nodes
                .iter()
                .any(|(id, n)| *id == leaf.access_id() && n.value() == Some("Done"))
        );
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(button));
    }

    #[test]
    fn static_text_does_not_duplicate_semantic_ancestors() {
        let mut s = Scene::new(180, 64, 1.).unwrap();
        let mut omitted = vec![s.append(s.root(), box_style(), text("  ")).unwrap()];
        for role in [
            Role::Button,
            Role::Label,
            Role::Heading(2),
            Role::Image,
            Role::Link,
            Role::Group,
            Role::Form,
        ] {
            let parent = s.append(s.root(), box_style(), Visual::Empty).unwrap();
            s.control(parent, "Named", role).unwrap();
            let wrapper = s.append(parent, box_style(), Visual::Empty).unwrap();
            s.control(wrapper, "Container", Role::Group).unwrap();
            omitted.push(s.append(wrapper, box_style(), text("Named")).unwrap());
        }
        s.render().unwrap();
        let t = tree(&s, "Test");
        for h in omitted {
            assert!(t.nodes.iter().all(|(id, _)| *id != h.access_id()));
        }
    }
    #[test]
    fn hidden_subtrees_keep_scene_state_without_exposing_actions_or_references() {
        let mut s = Scene::new(240, 100, 1.).unwrap();
        let style = Style {
            size: Size {
                width: length(80.),
                height: length(40.),
            },
            ..Default::default()
        };
        let trigger = s.append(s.root(), style.clone(), Visual::Empty).unwrap();
        let group = s.append(s.root(), style.clone(), Visual::Empty).unwrap();
        let child = s
            .append(
                group,
                style,
                Visual::Panel(crate::ui::Ink::Rgb(0x204060), 0.),
            )
            .unwrap();
        s.control(trigger, "Toggle", Role::Button).unwrap();
        s.control(group, "Group", Role::Group).unwrap();
        s.control(child, "Action", Role::Button).unwrap();
        s.set_controls(trigger, Some(child)).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Focus(child));
        s.render().unwrap();
        let before = s.snapshot().unwrap();
        let pixels = s.pixels().to_vec();
        let request = |action| ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node: child.access_id(),
            data: None,
        };
        assert!(input(&s, request(Action::Click)).is_some());
        s.set_accessibility_hidden(group, true).unwrap();
        s.set_accessibility_hidden(child, false).unwrap();
        assert!(s.accessibility_hidden(child));
        assert_eq!(s.semantic_parent(child), None);
        assert_eq!(s.snapshot().unwrap(), before);
        assert_eq!(s.focused(), Some(child));
        let t = tree(&s, "Test");
        assert_eq!(t.nodes.len(), 2);
        assert_eq!(t.focus, s.root().access_id());
        assert!(
            t.nodes
                .iter()
                .find(|e| e.0 == trigger.access_id())
                .unwrap()
                .1
                .controls()
                .is_empty()
        );
        for a in [Action::Click, Action::Focus] {
            assert!(input(&s, request(a)).is_none());
        }
        s.render().unwrap();
        assert_eq!(s.pixels(), pixels);
        s.set_accessibility_hidden(child, true).unwrap();
        s.set_accessibility_hidden(group, false).unwrap();
        assert!(s.accessibility_hidden(child));
        s.set_accessibility_hidden(child, false).unwrap();
        let t = tree(&s, "Test");
        assert_eq!(t.focus, child.access_id());
        assert_eq!(
            t.nodes
                .iter()
                .find(|e| e.0 == trigger.access_id())
                .unwrap()
                .1
                .controls(),
            &[child.access_id()]
        );
        assert!(input(&s, request(Action::Focus)).is_some());
        s.remove(group).unwrap();
        assert!(s.set_accessibility_hidden(child, false).is_err());
        assert!(input(&s, request(Action::Click)).is_none());
    }
    #[test]
    #[cfg(feature = "text-input")]
    fn password_accessibility_has_protected_role_without_value() {
        let mut s = Scene::new(200, 32, 1.).unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(180.),
                        height: length(32.),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        s.text_field(h, "Credential", "secret").unwrap();
        s.set_password(h, true).unwrap();
        s.set_accessible_value(h, Some("secret".into())).unwrap();
        s.render().unwrap();
        let t = tree(&s, "Input");
        let n = &t.nodes.iter().find(|v| v.0 == h.access_id()).unwrap().1;
        assert_eq!(n.role(), accesskit::Role::PasswordInput);
        assert!(n.value().is_none());
    }
    #[test]
    #[cfg(feature = "text-input")]
    fn text_input_accessibility_and_ime_share_client_pixels() {
        for scale in [1., 1.25, 2.] {
            let mut s = Scene::new(800, 600, scale).unwrap();
            let field = s
                .append(
                    s.root(),
                    Style {
                        position: Position::Absolute,
                        inset: crate::ui::taffy::prelude::Rect {
                            left: length(80.),
                            top: length(40.),
                            right: auto(),
                            bottom: auto(),
                        },
                        size: Size {
                            width: length(200.),
                            height: length(32.),
                        },
                        ..Default::default()
                    },
                    Visual::Empty,
                )
                .unwrap();
            s.text_field(field, "Search", "Query").unwrap();
            s.render().unwrap();
            s.dispatch(Input::Focus(field));
            s.render().unwrap();
            let t = tree(&s, "Input");
            let rect = t
                .nodes
                .iter()
                .find(|entry| entry.0 == field.access_id())
                .unwrap()
                .1
                .bounds()
                .unwrap();
            let edges = s.bounds(field).unwrap().unwrap().edges();
            assert_eq!(edges, [80., 40., 280., 72.].map(|v| (v * scale) as i32));
            assert_eq!([rect.x0, rect.y0, rect.x1, rect.y1], edges.map(f64::from));
            let [x, y, h] = s.caret_area().unwrap();
            let [l, t, r, b] = edges;
            assert!((l..r).contains(&x) && y >= t && h > 0 && y + h <= b);
        }
    }

    #[cfg(feature = "text-input")]
    #[test]
    fn popup_projection_distinguishes_scene_flag_from_accesskit_kind() {
        use accesskit::HasPopup;
        for role in [Role::Select(false), Role::EditableComboBox, Role::Button] {
            let mut s = Scene::new(600, 400, 1.).unwrap();
            let owner = s.append(s.root(), box_style(), Visual::Empty).unwrap();
            if role == Role::EditableComboBox {
                s.text_field(owner, "People", "").unwrap();
            }
            let combo = role != Role::Button;
            s.control(owner, "People", role).unwrap();
            let target = s.append(s.root(), box_style(), Visual::Empty).unwrap();
            for kind in [Role::ListBox, Role::Menu] {
                s.control(target, "Choices", kind).unwrap();
                for (flag, open, hidden, linked) in [
                    (false, false, false, false),
                    (false, true, false, true),
                    (true, true, false, true),
                    (true, false, true, true),
                    (false, false, false, false),
                ] {
                    s.set_has_popup(owner, flag).unwrap();
                    s.set_expanded(owner, Some(open)).unwrap();
                    s.set_controls(owner, linked.then_some(target)).unwrap();
                    s.set_accessibility_hidden(target, hidden).unwrap();
                    s.render().unwrap();
                    assert_eq!(s.has_popup(owner), flag);
                    let snapshot = s.snapshot().unwrap();
                    let view = snapshot
                        .views
                        .iter()
                        .find(|v| v.draw.node == owner)
                        .unwrap();
                    assert_eq!(view.has_popup, flag);
                    assert_eq!(view.controls, linked.then_some(target));
                    let t = tree(&s, "Test");
                    let n = &t.nodes.iter().find(|n| n.0 == owner.access_id()).unwrap().1;
                    // An explicit aria-haspopup="menu" overrides the implicit
                    // combobox popup even while the target is hidden. The
                    // controls relationship alone never changes the type.
                    let expected = if flag {
                        Some(HasPopup::Menu)
                    } else if combo {
                        Some(HasPopup::Listbox)
                    } else {
                        None
                    };
                    assert_eq!(n.has_popup(), expected);
                    assert_eq!(n.is_expanded(), Some(open));
                    assert_eq!(
                        n.controls(),
                        (linked && !hidden).then_some(target.access_id()).as_slice()
                    );
                }
            }
        }
    }

    #[test]
    fn menu_relationships_and_disabled_actions() {
        let mut s = Scene::new(360, 90, 1.).unwrap();
        let mut nodes = Vec::new();
        for role in [
            Role::Button,
            Role::Menu,
            Role::MenuItem,
            Role::MenuItemCheckbox(true),
            Role::MenuItemRadio(false),
            Role::Separator,
        ] {
            let h = s
                .append(
                    s.root(),
                    Style {
                        size: Size {
                            width: length(50.),
                            height: length(40.),
                        },
                        ..Default::default()
                    },
                    Visual::Empty,
                )
                .unwrap();
            s.control(h, "Action", role).unwrap();
            nodes.push(h);
        }
        s.set_required(nodes[0], true).unwrap();
        s.set_accessible_description(nodes[0], Some("Help".into()))
            .unwrap();
        s.set_has_popup(nodes[0], true).unwrap();
        s.set_expanded(nodes[0], Some(true)).unwrap();
        s.set_controls(nodes[0], Some(nodes[1])).unwrap();
        s.set_focusable_disabled(nodes[2], true).unwrap();
        s.set_disabled(nodes[2], true).unwrap();
        s.render().unwrap();
        let t = tree(&s, "Commands");
        let get = |i: usize| {
            &t.nodes
                .iter()
                .find(|n| n.0 == nodes[i].access_id())
                .unwrap()
                .1
        };
        assert!(get(0).is_required());
        assert_eq!(get(0).description(), Some("Help"));
        assert_eq!(get(0).has_popup(), Some(accesskit::HasPopup::Menu));
        assert_eq!(get(0).is_expanded(), Some(true));
        assert_eq!(get(0).controls(), &[nodes[1].access_id()]);
        assert_eq!(get(1).role(), accesskit::Role::Menu);
        assert!(get(2).is_disabled() && get(2).supports_action(Action::Focus));
        assert!(!get(2).supports_action(Action::Click));
        assert_eq!(get(3).role(), accesskit::Role::MenuItemCheckBox);
        assert_eq!(get(3).toggled(), Some(accesskit::Toggled::True));
        assert_eq!(get(4).role(), accesskit::Role::MenuItemRadio);
        assert_eq!(get(4).toggled(), Some(accesskit::Toggled::False));
        assert!(!get(5).supports_action(Action::Focus));
        s.remove(nodes[1]).unwrap();
        assert_eq!(s.controls(nodes[0]), None);
    }
    #[test]
    fn inherited_disabled_semantics_do_not_disable_buttons() {
        let mut s = Scene::new(200, 80, 1.).unwrap();
        let style = Style {
            size: Size {
                width: length(100.),
                height: length(40.),
            },
            ..Default::default()
        };
        let bar = s.append(s.root(), style.clone(), Visual::Empty).unwrap();
        let child = s.append(bar, style, Visual::Empty).unwrap();
        s.control(bar, "Tags", Role::Toolbar).unwrap();
        s.control(child, "Ada Remove", Role::Button).unwrap();
        s.set_accessible_disabled(bar, Some(true)).unwrap();
        s.render().unwrap();
        let t = tree(&s, "Tags");
        for h in [bar, child] {
            let n = &t.nodes.iter().find(|v| v.0 == h.access_id()).unwrap().1;
            assert!(n.is_disabled());
            assert_eq!(n.supports_action(Action::Focus), h == child);
            assert!(!s.control_state(h).unwrap().disabled);
        }
        use crate::ui::Input;
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(child));
        s.dispatch(Input::Down(5, 5));
        assert_eq!(s.dispatch(Input::Up(5, 5)), Some(child));
        s.set_accessible_disabled(child, Some(false)).unwrap();
        assert!(!s.accessible_disabled(child));
        s.set_disabled(child, true).unwrap();
        assert!(s.accessible_disabled(child));
        s.set_disabled(child, false).unwrap();
        s.set_accessible_disabled(child, None).unwrap();
        assert!(s.accessible_disabled(child));
        s.set_accessible_disabled(bar, None).unwrap();
        assert!(!s.accessible_disabled(child));
        s.remove(child).unwrap();
        assert!(!s.accessible_disabled(child));
        assert!(s.set_accessible_disabled(child, Some(true)).is_err());
    }
    #[test]
    fn toolbar_exposes_children_without_own_focus() {
        let mut s = Scene::new(200, 80, 1.).unwrap();
        let style = Style {
            size: Size {
                width: length(100.),
                height: length(40.),
            },
            ..Default::default()
        };
        let bar = s.append(s.root(), style.clone(), Visual::Empty).unwrap();
        s.control(bar, "", Role::Toolbar).unwrap();
        let mut buttons = Vec::new();
        for name in ["Copy", "Paste"] {
            let h = s.append(bar, style.clone(), Visual::Empty).unwrap();
            s.control(h, name, Role::Button).unwrap();
            buttons.push(h);
        }
        for (label, vertical) in [(None, false), (Some("Edit"), true), (None, false)] {
            s.control(bar, label.unwrap_or(""), Role::Toolbar).unwrap();
            if vertical || s.orientation_vertical(bar) == Some(true) {
                s.set_orientation_vertical(bar, vertical).unwrap();
            }
            s.render().unwrap();
            let t = tree(&s, "Panel");
            let n = &t.nodes.iter().find(|v| v.0 == bar.access_id()).unwrap().1;
            assert_eq!(n.role(), accesskit::Role::Toolbar);
            assert_eq!(n.label(), label);
            assert_eq!(
                n.orientation(),
                Some(if vertical {
                    accesskit::Orientation::Vertical
                } else {
                    accesskit::Orientation::Horizontal
                })
            );
            assert!(!n.supports_action(Action::Focus));
            assert!(!n.supports_action(Action::Click));
            assert_eq!(
                n.children(),
                &[buttons[0].access_id(), buttons[1].access_id()]
            );
        }
        for (reverse, index) in [(false, 0), (false, 1), (true, 0)] {
            s.dispatch(crate::ui::Input::Tab(reverse));
            assert_eq!(s.focused(), Some(buttons[index]));
        }
    }
    #[test]
    fn composite_and_mixed_states() {
        let mut s = Scene::new(300, 100, 1.).unwrap();
        let mut nodes = Vec::new();
        for role in [
            Role::TabList,
            Role::Tab(true),
            Role::RadioGroup,
            Role::CheckboxMixed,
            Role::ProgressBar,
        ] {
            let h = s
                .append(
                    s.root(),
                    Style {
                        size: Size {
                            width: length(50.),
                            height: length(40.),
                        },
                        ..Default::default()
                    },
                    Visual::Empty,
                )
                .unwrap();
            s.control(h, "Item", role).unwrap();
            nodes.push(h);
        }
        s.set_accessible_value(nodes[4], Some("75%".into()))
            .unwrap();
        s.set_tab_stop(nodes[1], false).unwrap();
        s.render().unwrap();
        let t = tree(&s, "Panel");
        let get = |i: usize| {
            &t.nodes
                .iter()
                .find(|n| n.0 == nodes[i].access_id())
                .unwrap()
                .1
        };
        assert_eq!(get(0).role(), accesskit::Role::TabList);
        assert_eq!(get(1).role(), accesskit::Role::Tab);
        assert_eq!(get(1).is_selected(), Some(true));
        assert!(get(1).supports_action(Action::Focus));
        assert_eq!(get(2).role(), accesskit::Role::RadioGroup);
        assert_eq!(get(3).toggled(), Some(accesskit::Toggled::Mixed));
        assert_eq!(get(4).role(), accesskit::Role::ProgressIndicator);
        assert_eq!(get(4).value(), Some("75%"));
        assert!(!get(4).is_busy());
        for value in [Some(true), Some(false), Some(true), None] {
            s.set_busy(nodes[4], value).unwrap();
            let update = tree(&s, "Panel");
            let progress = &update
                .nodes
                .iter()
                .find(|n| n.0 == nodes[4].access_id())
                .unwrap()
                .1;
            assert_eq!(progress.is_busy(), value.unwrap_or(false));
            assert_eq!(progress.role(), accesskit::Role::ProgressIndicator);
            assert_eq!(progress.value(), Some("75%"));
            assert!(!progress.supports_action(Action::Click));
        }
        for i in [0, 2, 4] {
            assert!(!get(i).supports_action(Action::Focus));
            assert!(!get(i).supports_action(Action::Click));
        }
    }
    #[test]
    fn focus_and_invocation_are_independent() {
        let mut s = Scene::new(240, 100, 1.).unwrap();
        let mut controls = Vec::new();
        for (role, focus) in [(Role::Button, false), (Role::Group, true)] {
            let h = s
                .append(
                    s.root(),
                    Style {
                        size: Size {
                            width: length(80.),
                            height: length(40.),
                        },
                        ..Default::default()
                    },
                    Visual::Empty,
                )
                .unwrap();
            s.control(h, "element", role).unwrap();
            s.set_focusable(h, Some(focus)).unwrap();
            s.set_keyboard_activation(h, false).unwrap();
            controls.push((h, focus));
        }
        s.render().unwrap();
        let t = tree(&s, "access");
        for (h, focus) in controls {
            let n = &t.nodes.iter().find(|x| x.0 == h.access_id()).unwrap().1;
            for (action, allowed) in [(Action::Focus, focus), (Action::Click, !focus)] {
                assert_eq!(n.supports_action(action), allowed);
                let command = input(
                    &s,
                    ActionRequest {
                        action,
                        target_tree: TreeId::ROOT,
                        target_node: h.access_id(),
                        data: None,
                    },
                );
                assert_eq!(command.is_some(), allowed);
                if let Some(edge) = command {
                    assert_eq!(s.dispatch(edge), (!focus).then_some(h));
                    assert_eq!(s.focused(), focus.then_some(h));
                }
            }
        }
    }
    #[test]
    #[cfg(feature = "text-input")]
    fn hierarchy_focus_actions_and_native_roles() {
        let mut s = Scene::new(380, 200, 1.).unwrap();
        let fixed = |w| Style {
            size: Size {
                width: length(w),
                height: length(60.),
            },
            ..Default::default()
        };
        let group = s.append(s.root(), fixed(360.), Visual::Empty).unwrap();
        s.control(group, "Form", Role::Group).unwrap();
        let mut children = vec![];
        for (label, role) in [
            ("Apply", Role::Button),
            ("Name", Role::TextInput),
            ("Choose", Role::Select(false)),
            ("Option", Role::Option(true)),
            ("Hint", Role::Label),
        ] {
            let h = s.append(group, fixed(68.), Visual::Empty).unwrap();
            if role == Role::TextInput {
                s.text_field(h, label, "Example").unwrap()
            } else {
                s.control(h, label, role).unwrap()
            }
            children.push(h)
        }
        s.render().unwrap();
        s.set_disabled(children[0], true).unwrap();
        s.set_editor_placeholder(children[1], Some("Hint".into()), crate::ui::Ink::Accent)
            .unwrap();
        s.set_editor_read_only(children[1], true).unwrap();
        s.set_invalid(children[1], true).unwrap();
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(children[1]));
        let t = tree(&s, "Form");
        let node = |h: crate::ui::Handle| {
            &t.nodes
                .iter()
                .find(|entry| entry.0 == h.access_id())
                .unwrap()
                .1
        };
        assert_eq!(t.focus, children[1].access_id());
        assert_eq!(node(group).children().len(), 5);
        assert!(node(children[0]).is_disabled());
        assert!(!node(children[0]).supports_action(Action::Click));
        assert_eq!(node(children[1]).value(), Some("Example"));
        assert_eq!(node(children[1]).placeholder(), Some("Hint"));
        assert!(node(children[1]).is_read_only());
        assert_eq!(node(children[1]).invalid(), Some(accesskit::Invalid::True));
        assert_eq!(node(children[2]).role(), accesskit::Role::ComboBox);
        assert_eq!(node(children[2]).is_expanded(), Some(false));
        assert_eq!(node(children[3]).is_selected(), Some(true));
        assert!(!node(children[4]).supports_action(Action::Focus));
    }
}
