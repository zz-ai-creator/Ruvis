use crate::ui::{Input, Role, Scene};
use accesskit::{Action, ActionRequest, Node, Rect, TreeId, TreeInfo, TreeUpdate};
use std::prelude::rust_2021::*;
pub(super) fn tree(scene: &Scene, title: &str) -> TreeUpdate {
    let id = scene.root().access_id();
    let mut root = Node::new(accesskit::Role::Window);
    root.set_label(title);
    let mut nodes = Vec::new();
    for d in scene.display_list() {
        if !scene.in_scope(d.node) {
            continue;
        }
        let Some((label, role)) = scene.semantics(d.node) else {
            continue;
        };
        let mut n = Node::new(match role {
            Role::TextInput => accesskit::Role::TextInput,
            Role::ScrollArea => accesskit::Role::ScrollView,
            Role::Button => accesskit::Role::Button,
            Role::Radio(_) => accesskit::Role::RadioButton,
            Role::Switch(_) => accesskit::Role::Switch,
        });
        if let Role::Radio(v) | Role::Switch(v) = role {
            n.set_toggled((*v).into())
        }
        n.set_label(label);
        if let Some(e) = scene.editor(d.node) {
            n.set_value(e.text());
        }
        let [x0, y0, x1, y1] = d.clip.edges().map(f64::from);
        n.set_bounds(Rect { x0, y0, x1, y1 });
        if scene.control_state(d.node).is_ok_and(|s| s.disabled) {
            n.set_disabled();
        } else {
            n.add_action(Action::Focus);
            n.add_action(Action::Click);
        }
        let key = d.node.access_id();
        root.push_child(key);
        nodes.push((key, n));
    }
    nodes.push((id, root));
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(id)),
        tree_id: TreeId::ROOT,
        focus: scene.focused().unwrap_or(scene.root()).access_id(),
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
    match req.action {
        Action::Click => Some(Input::Click(h)),
        Action::Focus => Some(Input::Focus(h)),
        _ => None,
    }
}
