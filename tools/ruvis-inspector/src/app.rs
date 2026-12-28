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
    Menu,
    Tool(&'static str),
    Patch(&'static str, u32),
    Range(usize),
    Frame(u64),
    Layer(usize),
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
    pub lab: Lab,
    pub editable: bool,
    pub feedback: String,
    pub preview: Option<ruvis::ui::Image>,
    preview_id: Option<u64>,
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
            lab: Lab::default(),
            editable: false,
            feedback: String::new(),
            preview: None,
            preview_id: None,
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
            Some("render") => 4,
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
        let menu = self.lab.menu.take();
        self.lab.status.clear();
        if action != Action::Panel("Source".into()) {
            self.lab.source.clear();
        }
        match action {
            Action::Menu => {
                if menu.is_none() {
                    self.lab.menu = Some([self.size[0] - 218., 60.]);
                }
            }
            Action::Tool(op) => {
                if let Err(e) = self.tool(op, &m, &data) {
                    self.lab.status = e;
                }
            }
            Action::Patch(k, value) => {
                let number = if k == "opacity" {
                    value as f64 / 100.
                } else {
                    value as f64
                };
                self.command(
                    json!({"op":"override","node":self.nav.native,"property":k,"value":number}),
                );
            }
            Action::Range(count) => {
                self.lab.range = count;
                self.lab.frame = None;
                self.nav.scroll = 0;
            }
            Action::Frame(id) => {
                self.lab.frame = Some(id);
                self.nav.scroll = 0;
            }
            Action::Layer(n) => self.lab.layer = n,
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
                self.preview_id = None;
                self.preview = None;
                self.lab.pin.clear();
                self.lab.baseline = None;
                self.lab.frame = None;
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
                self.nav.follow = false;
                self.command(json!({"op":"clear"}));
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
        if !self.input_mode {
            match raw {
                RawInput::Key { event, .. }
                    if event.pressed
                        && !event.repeat
                        && !self.editor.is_some_and(|h| s.focused() == Some(h)) =>
                {
                    let cmd = match (event.ctrl, event.key.as_str()) {
                        (true, "s" | "S") => Action::Tool("Save workspace"),
                        (true, "c" | "C") => Action::Tool("Copy properties"),
                        (true, "z" | "Z") => Action::Tool("Undo"),
                        (false, "F2") => Action::Follow,
                        (false, "Escape") => Action::Clear,
                        (false, "Enter") if self.nav.follow => Action::Tool("Lock"),
                        (false, "ArrowUp") => Action::Tool("Parent"),
                        (false, "ArrowDown") => Action::Tool("Child"),
                        _ => return RawReply::default(),
                    };
                    return self.defer(cmd);
                }
                RawInput::Pointer {
                    contact,
                    button: 2,
                    hit,
                    ..
                } if contact.phase == PointerPhase::Start => {
                    self.lab.menu = Some([
                        (contact.position[0] / scale) as f32,
                        (contact.position[1] / scale) as f32,
                    ]);
                    if let Some(Action::Row(id)) = hit.and_then(|h| self.actions.get(&h)) {
                        let data = self.data();
                        let m = Model::new(&data, self.nav.provider);
                        self.nav.choose(&m, id);
                        self.nav.follow = false;
                    }
                    self.dirty = true;
                    if let Some(w) = &self.wake {
                        w.request_redraw();
                    }
                    return RawReply {
                        prevent_default: true,
                        ..Default::default()
                    };
                }
                _ => {}
            }
        }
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
        if let Some(a) = self.lab.pending.take() {
            self.act(s, a);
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
        self.lab.flash = data["flash"] == true;
        self.editable = data["edits"] == true && self.status == "Live";
        self.feedback = text(&data["feedback"]).into();
        let id = data["preview"]["serial"].as_u64();
        if id != self.preview_id {
            self.preview_id = id;
            self.preview = crate::view::image(&data["preview"]);
        }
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
#[derive(Default)]
pub struct Lab {
    pub flash: bool,
    pub menu: Option<[f32; 2]>,
    pub pin: String,
    pub baseline: Option<Arc<V>>,
    pub status: String,
    pub range: usize,
    pub frame: Option<u64>,
    pub layer: usize,
    pub source: String,
    workspace: Option<std::path::PathBuf>,
    root: Option<std::path::PathBuf>,
    pending: Option<Action>,
}
impl App {
    pub fn choose_report_row(&mut self, key: Option<&str>) -> Result<(), String> {
        let data = self.data();
        if data.is_null() {
            if key.is_some() {
                return Err("--node requires an offline report".into());
            }
            return Ok(());
        }
        let m = Model::new(&data, self.nav.provider);
        if let Some(key) = key {
            m.get(self.nav.tree, key).ok_or("No matching node")?;
            self.nav.choose(&m, key);
            self.nav.reveal = true;
        }
        self.nav.sync(&m);
        if self.nav.panel.eq_ignore_ascii_case("source") && self.lab.root.is_some() {
            self.source(
                m.get(self.nav.tree, &self.nav.selected)
                    .ok_or("No source node")?,
            )?;
        }
        Ok(())
    }
    pub fn settings(&mut self, workspace: Option<&str>, root: Option<&str>) -> Result<(), String> {
        if let Some(dir) = root {
            self.lab.root = Some(std::fs::canonicalize(dir).map_err(|_| "Invalid source root")?);
        }
        if let Some(path) = workspace {
            let path = std::path::PathBuf::from(path);
            if path.exists() {
                let data: V = serde_json::from_slice(
                    &std::fs::read(&path).map_err(|_| "Workspace read failed")?,
                )
                .map_err(|_| "Invalid workspace")?;
                if data["ruvisWorkspace"] != 1 {
                    return Err("Not an Inspector workspace".into());
                }
                self.dark = data["dark"] == true;
                self.split = data["split"].as_f64().unwrap_or(368.) as f32;
                self.nav.page = data["page"].as_u64().unwrap_or(0).min(4) as usize;
                self.nav.tree = match text(&data["tree"]) {
                    "elements" => Tree::Elements,
                    "components" => Tree::Components,
                    _ => Tree::Native,
                };
                self.nav.panel = text(&data["panel"]).into();
            }
            self.lab.workspace = Some(path);
        }
        Ok(())
    }
    fn save_workspace(&self) -> Result<(), String> {
        let path = self
            .lab
            .workspace
            .as_ref()
            .ok_or("Specify --workspace PATH")?;
        let v = json!({"ruvisWorkspace":1,"dark":self.dark,"split":self.split,"page":self.nav.page,"tree":self.nav.tree.key(),"panel":self.nav.panel});
        std::fs::write(path, v.to_string()).map_err(|_| "Save failed".into())
    }
    fn source(&mut self, row: &V) -> Result<(), String> {
        let src = &row["source"];
        let name = text(&src["file"]);
        let root = self.lab.root.as_ref().ok_or("Specify --source-root DIR")?;
        let path = std::path::Path::new(name);
        if name.is_empty()
            || name.contains(['\\', ':'])
            || !path
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return Err("Invalid relative path".into());
        }
        let file = root
            .join(path)
            .canonicalize()
            .map_err(|_| "Missing source")?;
        if !file.starts_with(root)
            || !file.is_file()
            || std::fs::metadata(&file)
                .map_err(|_| "Missing source")?
                .len()
                > 2_097_152
        {
            return Err("Outside source scope".into());
        }
        let body = std::fs::read_to_string(file).map_err(|_| "Not UTF-8")?;
        let line = src["line"].as_u64().unwrap_or(1).max(1) as usize;
        self.lab.source = body;
        self.nav.panel = "Source".into();
        self.nav.scroll = line.saturating_sub(4);
        Ok(())
    }
    fn tool(&mut self, op: &str, m: &Model, data: &Arc<V>) -> Result<(), String> {
        use ruvis::ui::{Clipboard, Transfer};
        let row = m.get(self.nav.tree, &self.nav.selected).unwrap_or(&V::Null);
        match op {
            "Save workspace" => {
                self.save_workspace()?;
                self.lab.status = "Saved".into();
            }
            "Copy properties" => {
                desktop::SystemClipboard::open()?.write(Transfer::Text(row.to_string()))?;
                self.lab.status = "Copied".into();
            }
            "Source" => self.source(row)?,
            "Pin" => self.lab.pin = self.nav.native.clone(),
            "Parent" | "Child" => {
                let key = if op == "Parent" {
                    text(&row["parent"])
                } else {
                    m.rows(self.nav.tree)
                        .iter()
                        .find(|e| e["parent"] == row["id"])
                        .map_or("", |e| text(&e["id"]))
                };
                if !key.is_empty() {
                    self.nav.choose(m, key);
                    self.nav.closed.clear();
                    self.nav.reveal = true;
                    self.nav.follow = false;
                    self.highlight(m);
                }
            }
            "Baseline" => {
                self.lab.baseline = Some(data.clone());
                self.nav.scroll = 0;
            }
            "Reset baseline" => self.lab.baseline = None,
            "Capture" => {
                self.lab.layer = 5;
                self.command(json!({"op":"capture"}));
            }
            "Undo" | "Restore" => self.command(json!({"op":op.to_lowercase()})),
            "Lock" => {
                self.nav.follow = false;
                self.highlight(m);
            }
            _ => {}
        }
        Ok(())
    }
    fn defer(&mut self, a: Action) -> RawReply {
        self.lab.pending = Some(a);
        self.dirty = true;
        if let Some(w) = &self.wake {
            w.request_redraw();
        }
        RawReply {
            prevent_default: true,
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_and_source_scope() {
        let dir = std::env::temp_dir().join(format!("inspector-workspace-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("options.json");
        std::fs::write(dir.join("App.rv"), "source").unwrap();
        let mut a = App::new(vec![("test".into(), "secret".into())], None, true);
        let row = json!({"source":{"file":"App.rv","line":2}});
        assert!(a.source(&row).is_err());
        a.settings(path.to_str(), dir.to_str()).unwrap();
        assert!(a.source(&json!({"source":{"file":"../App.rv"}})).is_err());
        a.source(&row).unwrap();
        assert_eq!(a.lab.source, "source");
        a.save_workspace().unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("secret"));
        let mut b = App::new(vec![], None, false);
        b.settings(path.to_str(), None).unwrap();
        assert!(b.dark);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(dir.join("App.rv")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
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
