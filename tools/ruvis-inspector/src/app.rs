use crate::{
    model::{Model, Tree, list, text},
    view,
    wire::Target,
};
use ruvis::{
    desktop::{self, Wake},
    ui::{Handle, PointerPhase, RawInput, RawReply, Scene},
};
use serde_json::{Value as V, json};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    Page(usize),
    Tree(Tree),
    Panel(String),
    Row(String),
    Fold(String),
    Theme,
    Follow,
    Clear,
    Target,
    Provider,
    Connect,
    NextNative,
    Split,
}
#[derive(Default)]
pub struct Navigation {
    pub page: usize,
    pub tree: Tree,
    pub panel: String,
    pub selected: String,
    pub native: String,
    pub closed: HashSet<String>,
    pub skip: usize,
    pub scroll: usize,
    pub follow: bool,
    pub provider: usize,
    pub reveal: bool,
}
impl Navigation {
    fn choose(&mut self, m: &Model, id: &str) {
        self.selected = id.to_owned();
        self.scroll = 0;
        let Some(row) = m.get(self.tree, id) else {
            return;
        };
        let ids = m.natives(self.tree, row);
        if !ids.contains(&self.native.as_str()) {
            self.native = ids
                .iter()
                .find(|k| m.draw(k).is_some())
                .or(ids.first())
                .copied()
                .unwrap_or_default()
                .to_owned();
        }
    }
    fn sync(&mut self, m: &Model) {
        if !m.has(self.tree) {
            self.tree = Tree::Native;
            self.closed.clear();
        }
        if !self.native.is_empty() && m.get(Tree::Native, &self.native).is_none() {
            self.native.clear();
        }
        if self.follow {
            let hit = text(&m.snapshot["selection"]);
            if !hit.is_empty() && hit != self.native {
                self.native = hit.to_owned();
                self.reveal = true;
                self.selected.clear();
            }
        }
        if let Some(row) = m.get(self.tree, &self.selected) {
            let ids = m.natives(self.tree, row);
            if !ids.contains(&self.native.as_str()) {
                self.native = ids
                    .iter()
                    .find(|k| m.draw(k).is_some())
                    .or(ids.first())
                    .copied()
                    .unwrap_or_default()
                    .to_owned();
            }
        } else {
            let row = m
                .logical(self.tree, &self.native)
                .or_else(|| m.rows(self.tree).iter().find(|n| n["role"].is_string()))
                .or_else(|| m.rows(self.tree).first());
            if let Some(row) = row {
                self.choose(m, text(&row["id"]));
            } else {
                self.selected.clear();
            }
        }
    }
    fn switch(&mut self, m: &Model, to: Tree) {
        let previous = m.get(self.tree, &self.selected);
        let linked = match (self.tree, to) {
            (Tree::Elements, Tree::Components) => {
                previous.and_then(|e| m.get(to, text(&e["component"])))
            }
            (Tree::Components, Tree::Elements) => m
                .rows(to)
                .iter()
                .find(|e| {
                    e["component"] == self.selected
                        && list(&e["nativeNodes"]).iter().any(|k| k == &self.native)
                })
                .or_else(|| m.rows(to).iter().find(|e| e["component"] == self.selected)),
            _ => None,
        };
        self.tree = to;
        self.panel.clear();
        self.closed.clear();
        self.selected.clear();
        self.skip = 0;
        self.scroll = 0;
        self.reveal = true;
        if let Some(row) = linked {
            self.choose(m, text(&row["id"]))
        }
        self.sync(m);
    }
}

pub struct App {
    keys: Vec<(String, String)>,
    targets: Vec<Target>,
    index: usize,
    pub nav: Navigation,
    pub split: f32,
    pub dark: bool,
    pub query: String,
    pub actions: HashMap<Handle, Action>,
    pub editor: Option<Handle>,
    layer: Option<Handle>,
    size: [f32; 2],
    dirty: bool,
    dragging: bool,
    wake: Option<Wake>,
    pub status: String,
    pub alias: String,
    pub count: usize,
    pub input_mode: bool,
}

impl App {
    pub fn new(keys: Vec<(String, String)>, report: Option<V>, dark: bool) -> Self {
        let targets = report
            .into_iter()
            .map(|v| Target::offline("Report".into(), v))
            .collect();
        Self {
            keys,
            targets,
            index: 0,
            nav: Navigation::default(),
            split: 368.,
            dark,
            query: String::new(),
            actions: HashMap::new(),
            editor: None,
            layer: None,
            size: [0.; 2],
            dirty: true,
            dragging: false,
            wake: None,
            status: String::new(),
            alias: String::new(),
            count: 0,
            input_mode: false,
        }
    }
    pub fn select_view(&mut self, tree: Option<&str>, page: Option<&str>, panel: Option<&str>) {
        self.nav.tree = match tree {
            Some("elements") => Tree::Elements,
            Some("components") => Tree::Components,
            _ => Tree::Native,
        };
        self.nav.page = match page {
            Some("performance") => 1,
            Some("memory") => 2,
            Some("events") => 3,
            _ => 0,
        };
        self.nav.panel = panel.unwrap_or_default().into();
    }
    fn data(&self) -> Arc<V> {
        self.targets
            .get(self.index)
            .map(|t| t.report.clone())
            .unwrap_or_default()
    }
    fn command(&self, v: V) {
        if let Some(t) = self.targets.get(self.index) {
            t.send(v)
        }
    }
    fn highlight(&self, m: &Model) {
        if m.draw(&self.nav.native).is_some() {
            self.command(json!({"op":"highlight","node":self.nav.native}))
        } else {
            self.command(json!({"op":"clear"}))
        }
    }
    fn act(&mut self, s: &mut Scene, action: Action) {
        self.dirty = true;
        let data = self.data();
        let m = Model::new(&data, self.nav.provider);
        match action {
            Action::Connect => {
                if let Some(h) = self.editor
                    && let Some(w) = self.wake.clone()
                {
                    let key = s.editor(h).unwrap().text().to_owned();
                    if key.trim().is_empty() {
                        return;
                    }
                    self.targets = vec![Target::start("Local".into(), key, w)];
                    self.index = 0;
                    self.nav = Navigation::default();
                    s.remove(h).unwrap();
                    self.editor = None;
                }
            }
            Action::Target => {
                self.command(json!({"op":"clear"}));
                self.index = (self.index + 1) % self.targets.len();
                self.nav = Navigation::default();
                self.reset_search(s);
            }
            Action::Provider => {
                self.nav.provider = (self.nav.provider + 1) % m.providers.len();
                self.nav.selected.clear();
                self.nav.panel.clear();
                self.nav.closed.clear();
                self.nav.skip = 0;
                self.nav.scroll = 0;
            }
            Action::Theme => self.dark = !self.dark,
            Action::Follow => {
                self.nav.follow = !self.nav.follow;
                self.command(json!({"op":if self.nav.follow{"follow"}else{"clear"}}));
            }
            Action::Clear => {
                self.nav.follow = false;
                self.command(json!({"op":"clear"}));
            }
            Action::Page(n) => {
                self.nav.page = n;
                self.nav.scroll = 0;
            }
            Action::Panel(name) => {
                self.nav.panel = name;
                self.nav.scroll = 0;
            }
            Action::Tree(tree) => {
                self.reset_search(s);
                self.nav.switch(&m, tree);
            }
            Action::Fold(id) => {
                if !self.nav.closed.remove(&id) {
                    self.nav.closed.insert(id);
                }
            }
            Action::Row(id) => {
                self.nav.follow = false;
                self.nav.choose(&m, &id);
                self.highlight(&m);
            }
            Action::NextNative => {
                if let Some(row) = m.get(self.nav.tree, &self.nav.selected) {
                    let keys = m.natives(self.nav.tree, row);
                    if !keys.is_empty() {
                        let pos = keys
                            .iter()
                            .position(|k| *k == self.nav.native)
                            .map_or(0, |i| (i + 1) % keys.len());
                        self.nav.native = keys[pos].into();
                        self.nav.follow = false;
                        self.highlight(&m);
                    }
                }
            }
            Action::Split => {}
        }
    }
    fn reset_search(&mut self, s: &mut Scene) {
        if let Some(h) = self.editor.take() {
            s.remove(h).unwrap();
        }
        self.query.clear();
    }
    fn input(&mut self, s: &Scene, raw: &RawInput) -> RawReply {
        let scale = f64::from(s.scale_factor());
        match raw {
            RawInput::Wheel {
                position,
                delta,
                lines,
                ..
            } => {
                let left = self.nav.page == 0 && position[0] / scale < f64::from(self.split);
                let steps = if *lines {
                    delta[1]
                } else {
                    delta[1] / scale / 28.
                };
                let target = if left {
                    &mut self.nav.skip
                } else {
                    &mut self.nav.scroll
                };
                *target =
                    target.saturating_add_signed((steps.abs().ceil() * steps.signum()) as isize);
                self.dirty = true;
                if let Some(w) = &self.wake {
                    w.request_redraw();
                }
            }
            RawInput::Pointer {
                contact,
                button,
                hit,
                ..
            } => match contact.phase {
                PointerPhase::Start
                    if *button == 0
                        && hit.is_some_and(|h| self.actions.get(&h) == Some(&Action::Split)) =>
                {
                    self.dragging = true;
                    return RawReply {
                        prevent_default: true,
                        capture: Some(Some(s.root())),
                    };
                }
                PointerPhase::Move if self.dragging => {
                    self.split = (contact.position[0] / scale) as f32;
                    if let Some(w) = &self.wake {
                        w.request_redraw();
                    }
                    self.dirty = true;
                }
                PointerPhase::End | PointerPhase::Cancel if self.dragging => {
                    self.dragging = false;
                    self.dirty = true;
                    return RawReply {
                        prevent_default: true,
                        capture: Some(None),
                    };
                }
                _ => {}
            },
            _ => {}
        }
        RawReply::default()
    }
    fn frame(&mut self, s: &mut Scene) {
        for (i, t) in self.targets.iter_mut().enumerate() {
            if t.poll() && i == self.index {
                self.dirty = true;
            }
        }
        let size = s.logical_size();
        let data = self.data();
        let target = self.targets.get(self.index);
        self.count = self.targets.len();
        self.status = target.map_or("Disconnected", |t| &t.status).to_owned();
        self.alias = target.map_or("Local", |t| &t.name).to_owned();
        let connect = data.is_null() && self.status != "Connecting" && self.keys.is_empty();
        if connect != self.input_mode {
            self.reset_search(s);
            self.input_mode = connect;
            self.dirty = true;
        }
        if !connect && let Some(h) = self.editor {
            let value = s.editor(h).unwrap().text();
            if value != self.query {
                self.query = value.into();
                self.nav.skip = 0;
                self.dirty = true;
            }
        }
        if !self.dirty && size == self.size {
            return;
        }
        if s.captured().is_some_and(|h| self.actions.contains_key(&h)) && !self.dragging {
            return;
        }
        self.size = size;
        self.dirty = false;
        let providers = data["providers"].as_object().map_or(0, |p| p.len());
        if self.nav.provider >= providers {
            self.nav.provider = 0;
        }
        let m = Model::new(&data, self.nav.provider);
        if !data.is_null() {
            self.nav.sync(&m);
        }
        self.split = self.split.clamp(270., (size[0] - 455.).max(270.));
        let previous = s.focused().and_then(|h| self.actions.get(&h)).cloned();
        if let Some(h) = self.layer.take() {
            s.remove(h).unwrap();
        }
        self.actions.clear();
        self.layer = Some(view::draw(self, s, &m));
        if let Some(old) = previous
            && let Some((&h, _)) = self.actions.iter().find(|(_, a)| **a == old)
        {
            let _ = s.focus_preserving_modality(h);
        }
    }
    pub fn run(mut self, save: Option<&str>) -> Result<(), String> {
        let mut s = Scene::new(1160, 740, 1.).map_err(|e| format!("{e:?}"))?;
        if let Some(path) = save {
            self.frame(&mut s);
            s.render().map_err(|e| format!("{e:?}"))?;
            if std::path::Path::new(path).exists() {
                return Err("Output already exists".into());
            }
            return s.save(path).map_err(|e| format!("{e:?}"));
        }
        let shared = Rc::new(RefCell::new(self));
        let input = shared.clone();
        s.on_raw_input(move |s, raw| {
            input
                .try_borrow_mut()
                .map_or_else(|_| RawReply::default(), |mut a| a.input(s, raw))
        });
        let click = shared.clone();
        let draw = shared.clone();
        desktop::run_with_frame(
            "Ruvis Inspector",
            s,
            move |s, h| {
                let mut app = click.borrow_mut();
                if let Some(a) = app.actions.get(&h).cloned() {
                    app.act(s, a);
                }
            },
            move |s| draw.borrow_mut().frame(s),
            move |_, _, wake| {
                let mut app = shared.borrow_mut();
                if app.wake.is_none() {
                    app.wake = Some(wake.clone());
                    for (name, key) in std::mem::take(&mut app.keys) {
                        app.targets.push(Target::start(name, key, wake.clone()));
                    }
                }
            },
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_pages_and_linked_selection_survive_rebuilds() {
        let report = json!({"snapshot":{"nodes":[{"id":"h","kind":"panel","depth":0}],"draw":[{"id":"h"}]},
            "frames":[{"layout":34,"pixelBytes":400,"gpuBytes":null}],
            "providers":{"demo":{"capabilities":["elements","components"],"components":[{"id":"a","name":"App","nativeNodes":["h"],"state":{"on":false}}],
            "elements":[{"id":"b","name":"Button","nativeNodes":["h"],"component":"a","computed":{"color":"blue"}}]}}});
        let mut app = App::new(vec![], Some(report), false);
        let mut scene = Scene::new(1160, 740, 1.).unwrap();
        for action in [
            Action::Tree(Tree::Elements),
            Action::Panel("Computed".into()),
            Action::Tree(Tree::Components),
            Action::Panel("State".into()),
            Action::Theme,
            Action::Page(1),
            Action::Page(2),
            Action::Page(3),
            Action::Page(0),
        ] {
            app.act(&mut scene, action);
            app.frame(&mut scene);
            scene.render().unwrap();
            assert_eq!(app.nav.native, "h");
        }
        assert_eq!(app.nav.selected, "a");
        assert!(
            app.actions
                .values()
                .any(|a| *a == Action::Panel("State".into()))
        );
    }
}
