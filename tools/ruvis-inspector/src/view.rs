//! Native Ruvis scene. All dimensions here are logical units.
use crate::{
    app::{Action, App},
    model::{Model, Tree, label, list, text},
};
use ruvis::ui::{
    Change, Cursor, Handle, Image, Ink, Role, Scene, TextAlign, TextStyle, Visual,
    taffy::prelude::*,
};
use serde_json::Value as V;
use std::collections::HashMap;

type Box4 = [f32; 4];
fn style([x, y, w, h]: Box4) -> Style {
    Style {
        position: Position::Absolute,
        inset: Rect {
            left: length(x),
            top: length(y),
            right: auto(),
            bottom: auto(),
        },
        size: Size {
            width: length(w.max(0.)),
            height: length(h.max(0.)),
        },
        ..Default::default()
    }
}
#[derive(Clone, Copy)]
struct Colors {
    base: u32,
    paper: u32,
    ink: u32,
    dim: u32,
    border: u32,
    accent: u32,
    selected: u32,
    teal: u32,
    sky: u32,
    warm: u32,
}
fn colors(dark: bool) -> Colors {
    if dark {
        Colors {
            base: 0x171827,
            paper: 0x212236,
            ink: 0xf4f3ff,
            dim: 0xb1b4cf,
            border: 0x393b53,
            accent: 0xbba8ff,
            selected: 0x38305d,
            teal: 0x59decc,
            sky: 0x193e4d,
            warm: 0x4b3740,
        }
    } else {
        Colors {
            base: 0xf5f6fb,
            paper: 0xffffff,
            ink: 0x202139,
            dim: 0x636780,
            border: 0xe2e4ef,
            accent: 0x5a32db,
            selected: 0xefebff,
            teal: 0x007970,
            sky: 0xdaf7f5,
            warm: 0xffeddc,
        }
    }
}
struct Paint<'a> {
    s: &'a mut Scene,
    root: Handle,
    c: Colors,
    actions: HashMap<Handle, Action>,
    w: f32,
    h: f32,
}
impl Paint<'_> {
    fn node(&mut self, b: Box4, v: Visual) -> Handle {
        self.s.append(self.root, style(b), v).unwrap()
    }
    fn rect(&mut self, b: Box4, color: u32, r: f32) {
        self.node(b, Visual::Panel(Ink::Rgb(color), r));
    }
    fn string(
        &mut self,
        [x, y, w, h]: Box4,
        t: &str,
        size: f32,
        color: u32,
        bold: bool,
        align: TextAlign,
    ) {
        if w < 4. || t.is_empty() || y > self.h || y + h <= 0. {
            return;
        }
        let line = (size * 1.48).ceil();
        let n = self.node(
            [x, (y + (h - line) / 2.).round(), w, line + 1.],
            Visual::Text(
                t.chars().take(1024).collect(),
                size,
                if bold { 600 } else { 400 },
                Ink::Rgb(color),
            ),
        );
        self.s
            .set_text_style(
                n,
                TextStyle {
                    families: if size == 12.5 {
                        vec!["Consolas".into(), "monospace".into()]
                    } else {
                        vec!["system-ui".into()]
                    },
                    align,
                    line_height: Some(line),
                    ellipsis: true,
                    ..Default::default()
                },
            )
            .unwrap();
    }
    fn txt(&mut self, b: Box4, t: &str, size: f32, color: u32) {
        self.string(b, t, size, color, false, TextAlign::Left)
    }
    fn strong(&mut self, b: Box4, t: &str, size: f32, color: u32) {
        self.string(b, t, size, color, true, TextAlign::Left)
    }
    fn center(&mut self, b: Box4, t: &str, size: f32, color: u32) {
        self.string(b, t, size, color, true, TextAlign::Center)
    }
    fn art(&mut self, b: Box4, svg: &str) {
        if let Ok(img) = Image::svg(svg.as_bytes()) {
            self.node(b, Visual::Picture(img));
        }
    }
    fn icon(&mut self, x: f32, y: f32, color: u32, path: &str) {
        self.art([x,y,18.,18.],&format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" width="36" height="36"><path d="{path}" stroke="#{color:06x}" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" fill="none"/></svg>"##))
    }
    fn hit(&mut self, b: Box4, t: &str, a: Action) {
        let h = self.node(b, Visual::Empty);
        self.s.control(h, t, Role::Button).unwrap();
        self.s
            .set_cursor(
                h,
                if a == Action::Split {
                    Some(Cursor::Horizontal)
                } else {
                    Some(Cursor::Pointer)
                },
            )
            .unwrap();
        self.actions.insert(h, a);
    }
    fn tab(&mut self, b: Box4, t: &str, on: bool, a: Action) {
        if on {
            self.rect(b, self.c.selected, 7.);
        }
        self.center(b, t, 13., if on { self.c.accent } else { self.c.dim });
        self.hit(b, t, a);
    }
    fn bar(&mut self, x: f32, y: f32, h: f32, offset: usize, n: usize, visible: usize) {
        if n > visible && visible > 0 {
            let len = (h * visible as f32 / n as f32).max(16.);
            self.rect(
                [
                    x,
                    y + (h - len) * offset as f32 / (n - visible) as f32,
                    4.,
                    len,
                ],
                self.c.border,
                2.,
            );
        }
    }
    fn editor(&mut self, app: &mut App, b: Box4, hint: &str) {
        let c = self.c;
        let v = Visual::Panel(Ink::Rgb(c.base), 7.);
        let h = if let Some(h) = app.editor {
            self.s
                .apply(vec![
                    Change::Layout(h, Box::new(style(b))),
                    Change::Visual(h, v),
                ])
                .unwrap();
            h
        } else {
            let h = self.s.append(self.s.root(), style(b), v).unwrap();
            self.s.text_field(h, hint, "").unwrap();
            self.s.set_z_index(h, 10).unwrap();
            if app.input_mode {
                self.s.set_password(h, true).unwrap();
            }
            app.editor = Some(h);
            h
        };
        self.s.set_editor_font(h, 13., 400).unwrap();
        self.s.set_editor_color(h, Ink::Rgb(c.ink)).unwrap();
        self.s
            .set_editor_placeholder(h, Some(hint.into()), Ink::Rgb(c.dim))
            .unwrap();
    }
    fn login(&mut self, app: &mut App) {
        let c = self.c;
        let x = (self.w - 442.) / 2.;
        let y = ((self.h - 368.) / 2.).max(12.);
        self.rect([x - 1., y - 1., 444., 370.], c.border, 20.);
        self.rect([x, y, 442., 368.], c.paper, 19.);
        self.art(
            [x + 194., y + 30., 54., 54.],
            include_str!("../../../assets/branding/icon.svg"),
        );
        self.center([x, y + 97., 442., 36.], "Ruvis Inspector", 25., c.ink);
        self.center(
            [x, y + 137., 442., 26.],
            "Connect to a local Ruvis window",
            14.,
            c.dim,
        );
        if app.input_mode {
            self.editor(app, [x + 40., y + 191., 362., 42.], "Paste PORT:TOKEN");
            let b = [x + 40., y + 248., 362., 42.];
            self.rect(b, 0x5a32db, 8.);
            self.center(b, "Connect", 15., 0xffffff);
            self.hit(b, "Connect", Action::Connect);
            let note = if app.status == "Disconnected" {
                "Local only   /   Read-only access"
            } else {
                &app.status
            };
            self.center([x + 20., y + 307., 402., 24.], note, 13., c.dim);
        } else {
            self.center([x, y + 216., 442., 32.], "Connecting…", 16., c.accent);
        }
    }
    fn header(&mut self, app: &App, m: &Model) {
        let c = self.c;
        self.rect([0., 0., self.w, 64.], c.paper, 0.);
        self.art(
            [19., 14., 36., 36.],
            include_str!("../../../assets/branding/icon.svg"),
        );
        self.strong([62., 13., 166., 38.], "Ruvis Inspector", 18., c.ink);
        let mut x = 236.;
        for (i, (t, w)) in [
            ("Inspect", 82.),
            ("Performance", 114.),
            ("Memory", 84.),
            ("Events", 74.),
            ("Render", 74.),
        ]
        .iter()
        .enumerate()
        {
            self.tab([x, 15., *w, 34.], t, app.nav.page == i, Action::Page(i));
            x += w + 3.;
        }
        self.tab(
            [self.w - 59., 15., 53., 34.],
            "•••",
            app.lab.menu.is_some(),
            Action::Menu,
        );
        if self.w >= 970. {
            let b = [self.w - 284., 15., 102., 34.];
            self.rect(b, if app.nav.follow { c.selected } else { c.base }, 7.);
            self.icon(
                b[0] + 10.,
                23.,
                c.accent,
                "M3 7V3H7 M13 3H17V7 M17 13V17H13 M7 17H3V13 M8 8L16 11L12 12L11 16Z",
            );
            self.strong(
                [b[0] + 35., 15., 66., 34.],
                if app.nav.follow { "Picking" } else { "Pick" },
                13.,
                c.accent,
            );
            self.hit(b, "Pick", Action::Follow);
            self.tab(
                [self.w - 177., 15., 64., 34.],
                "Clear",
                false,
                Action::Clear,
            );
        }
        if self.w >= 780. {
            self.icon(
                self.w - 94.,
                23.,
                c.dim,
                "M9 2A8 8 0 1 0 18 11A7 7 0 0 1 9 2Z",
            );
            self.hit(
                [self.w - 104., 14., 38., 36.],
                "Toggle theme",
                Action::Theme,
            );
        }
        self.rect([0., 63., self.w, 1.], c.border, 0.);
        let y = self.h - 32.;
        self.rect([0., y, self.w, 32.], c.paper, 0.);
        self.rect([0., y, self.w, 1.], c.border, 0.);
        self.rect(
            [20., y + 12., 8., 8.],
            if app.status == "Live" { c.teal } else { c.dim },
            4.,
        );
        let target = format!(
            "{}   /   {}{}",
            app.status,
            app.alias,
            if app.count > 1 { "   ›" } else { "" }
        );
        self.strong([36., y, 220., 32.], &target, 12., c.ink);
        if app.count > 1 {
            self.hit([16., y, 240., 32.], "Next window", Action::Target);
        }
        let s = m.snapshot;
        let backend = text(&s["frame"]["gpu"]["renderer"]);
        self.txt(
            [255., y, self.w - 480., 32.],
            if backend.is_empty() {
                "Software"
            } else {
                backend
            },
            12.,
            c.dim,
        );
        let size = format!(
            "{} × {} px     {}%",
            s["size"][0],
            s["size"][1],
            (s["scale"].as_f64().unwrap_or(1.) * 100.).round()
        );
        self.string(
            [self.w - 220., y, 198., 32.],
            &size,
            12.,
            c.dim,
            false,
            TextAlign::Right,
        );
    }
    fn tree(&mut self, app: &mut App, m: &Model) {
        let c = self.c;
        let w = app.split;
        self.rect([0., 64., w, self.h - 96.], c.paper, 0.);
        self.rect([w - 1., 64., 1., self.h - 96.], c.border, 0.);
        self.hit(
            [w - 5., 65., 10., self.h - 99.],
            "Resize panes",
            Action::Split,
        );
        let mut x = 14.;
        for (tree, width) in [
            (Tree::Components, 112.),
            (Tree::Elements, 90.),
            (Tree::Native, 72.),
        ] {
            if m.has(tree) {
                self.tab(
                    [x, 78., width, 32.],
                    tree.title(),
                    app.nav.tree == tree,
                    Action::Tree(tree),
                );
                x += width + 2.;
            }
        }
        let provider = m
            .providers
            .get(app.nav.provider)
            .copied()
            .unwrap_or("ruvis");
        self.strong(
            [18., 169., w - 140., 25.],
            &format!(
                "{}{}",
                provider,
                if m.providers.len() > 1 { "   ›" } else { "" }
            ),
            13.,
            c.accent,
        );
        if m.providers.len() > 1 {
            self.hit(
                [14., 165., w - 140., 29.],
                "Next provider",
                Action::Provider,
            );
        }
        self.editor(
            app,
            [16., 122., w - 32., 34.],
            "Filter by name, ID or source",
        );
        let rows = m.tree(app.nav.tree, &app.nav.closed, &app.query);
        let nav = &mut app.nav;
        self.string(
            [w - 132., 169., 112., 25.],
            &format!("{} nodes", rows.len()),
            12.,
            c.dim,
            false,
            TextAlign::Right,
        );
        let n = ((self.h - 240.) / 32.) as usize;
        if nav.reveal {
            if let Some(i) = rows.iter().position(|r| r.id == nav.selected) {
                nav.skip = i.saturating_sub(n / 2);
            }
            nav.reveal = false;
        }
        nav.skip = nav.skip.min(rows.len().saturating_sub(n));
        self.bar(w - 8., 201., n as f32 * 32., nav.skip, rows.len(), n);
        let mut counts = HashMap::new();
        for f in list(&m.snapshot["diagnostics"]) {
            *counts.entry(text(&f["node"])).or_insert(0) += 1;
        }
        for (i, r) in rows.iter().skip(nav.skip).take(n).enumerate() {
            let y = 202. + 32. * i as f32;
            let x = (15. + r.depth as f32 * 16.).min(w - 134.);
            let on = r.id == nav.selected;
            if on {
                self.rect([9., y, w - 21., 31.], c.selected, 6.);
                self.rect([9., y + 5., 3., 21.], c.accent, 1.);
            }
            if r.branch {
                self.icon(
                    x,
                    y + 7.,
                    c.dim,
                    if nav.closed.contains(r.id) {
                        "M8 5L13 10L8 15"
                    } else {
                        "M5 8L10 13L15 8"
                    },
                );
                self.hit(
                    [x - 2., y, 22., 31.],
                    "Toggle children",
                    Action::Fold(r.id.into()),
                );
            }
            let color = if on {
                c.accent
            } else if r.item["visible"] == false {
                c.dim
            } else {
                c.ink
            };
            let path = match text(&r.item["kind"]) {
                "text" => "M4 6V4H16V6 M10 4V16 M7 16H13",
                "panel" => "M3 4H17V16H3Z M3 8H17",
                _ if nav.tree == Tree::Elements => "M6 6L2 10L6 14 M14 6L18 10L14 14 M12 3L8 17",
                _ => "M10 3L17 7L10 11L3 7Z M3 11L10 15L17 11",
            };
            self.icon(x + 21., y + 7., if on { c.accent } else { c.teal }, path);
            self.string(
                [x + 46., y, w - x - 93., 31.],
                r.title,
                14.,
                color,
                on,
                TextAlign::Left,
            );
            if nav.tree == Tree::Native && counts.contains_key(r.id) {
                self.center([w - 41., y + 5., 22., 21.], "!", 13., 0xd87921);
            }
            self.hit(
                [x + 21., y, w - x - 33., 31.],
                r.title,
                Action::Row(r.id.into()),
            );
        }
        if rows.is_empty() {
            self.center([12., 218., w - 24., 38.], "No matching nodes", 14., c.dim);
        }
    }
    fn table(&mut self, app: &mut App, x: f32, y: f32, w: f32, rows: &[(String, String)]) {
        let c = self.c;
        let count = ((self.h - y - 42.) / 30.) as usize;
        app.nav.scroll = app.nav.scroll.min(rows.len().saturating_sub(count));
        self.bar(
            x + w + 7.,
            y,
            self.h - y - 42.,
            app.nav.scroll,
            rows.len(),
            count,
        );
        let key = (w * 0.36).min(230.);
        for (i, (k, v)) in rows.iter().skip(app.nav.scroll).take(count).enumerate() {
            let top = y + i as f32 * 30.;
            if i % 2 == 0 {
                self.rect([x, top, w, 30.], c.base, 5.);
            }
            self.txt([x + 12., top, key - 14., 30.], k, 13., c.dim);
            self.txt([x + key, top, w - key - 10., 30.], v, 13., c.ink);
        }
    }
    fn details(&mut self, app: &mut App, m: &Model) {
        let c = self.c;
        let x = app.split + 23.;
        let w = self.w - x - 23.;
        let n = &app.nav;
        let Some(row) = m.get(n.tree, &n.selected) else {
            self.center([x, 170., w, 60.], "Select a node to inspect", 16., c.dim);
            return;
        };
        let native = m.get(Tree::Native, &n.native).unwrap_or(&V::Null);
        let title = ["name", "role", "kind"]
            .into_iter()
            .find_map(|k| row[k].as_str())
            .unwrap_or("Node");
        self.strong([x, 77., w - 160., 33.], title, 22., c.ink);
        let ids = m.natives(n.tree, row);
        if ids.len() > 1 {
            let index = ids.iter().position(|v| **v == n.native).unwrap_or_default() + 1;
            self.tab(
                [x + w - 145., 79., 145., 31.],
                &format!("Native {index} / {}  ›", ids.len()),
                true,
                Action::NextNative,
            );
        }
        self.txt(
            [x, 109., w, 23.],
            &format!(
                "{}   ·   {}     {}",
                n.tree.title(),
                n.selected,
                row["source"]["file"].as_str().unwrap_or("")
            ),
            13.,
            c.dim,
        );
        let tabs = [
            ("Layout", !native.is_null()),
            ("Properties", true),
            ("Measure", !native.is_null()),
            ("Edit", app.editable && !native.is_null()),
            ("Updates", !row["updates"].is_null()),
            ("Source", !row["source"]["file"].is_null()),
            (
                "Styles",
                !row["styles"].is_null() || !row["inherited"].is_null(),
            ),
            ("Computed", !row["computed"].is_null()),
            ("State", !row["state"].is_null()),
            ("Dependencies", !row["dependencies"].is_null()),
        ];
        let active = tabs
            .iter()
            .find(|(t, on)| *on && n.panel.eq_ignore_ascii_case(t))
            .unwrap_or_else(|| tabs.iter().find(|(_, on)| *on).unwrap())
            .0;
        let mut left = x;
        let mut y = 144.;
        for (t, on) in tabs {
            if on {
                let tw = 26. + t.len() as f32 * 7.6;
                if left + tw > x + w {
                    left = x;
                    y += 35.;
                }
                self.tab([left, y, tw, 31.], t, t == active, Action::Panel(t.into()));
                left += tw + 3.;
            }
        }
        y += 47.;
        let mut rows = vec![];
        if active == "Measure" {
            self.measure(app, m, x, y, w);
            return;
        } else if active == "Edit" {
            self.edits(app, m, x, y, w);
            return;
        } else if active == "Source" {
            self.tab(
                [x, y, 150., 32.],
                "Open source",
                true,
                Action::Tool("Source"),
            );
            self.txt(
                [x + 158., y, w - 158., 32.],
                &label(&row["source"]),
                13.,
                c.dim,
            );
            y += 42.;
            for (i, line) in app.lab.source.lines().enumerate() {
                rows.push((
                    format!(
                        "{} {}",
                        if row["source"]["line"] == i + 1 {
                            "›"
                        } else {
                            ""
                        },
                        i + 1
                    ),
                    line.into(),
                ));
            }
        } else if active == "Layout" {
            let b = &native["box"];
            if !b.is_null() && self.h - y > 320. {
                for (i, (key, color)) in [
                    ("margin", c.warm),
                    ("border", c.selected),
                    ("padding", c.sky),
                ]
                .iter()
                .enumerate()
                {
                    let d = i as f32 * 27.;
                    let z = 42. * i as f32;
                    self.rect([x + z, y + d, w - 2. * z, 214. - 2. * d], *color, 9.);
                    self.txt([x + z + 10., y + d, 80., 26.], key, 12., c.ink);
                    for (j, r) in [
                        [x + z, y + 94., 42., 26.],
                        [x, y + d, w, 26.],
                        [x + w - z - 42., y + 94., 42., 26.],
                        [x, y + 188. - d, w, 26.],
                    ]
                    .iter()
                    .enumerate()
                    {
                        self.center(*r, &label(&b[*key][j]), 12., c.ink);
                    }
                }
                self.rect([x + 126., y + 81., w - 252., 52.], c.paper, 6.);
                self.center(
                    [x + 126., y + 81., w - 252., 52.],
                    &format!("{} × {}", label(&b["content"][2]), label(&b["content"][3])),
                    15.,
                    c.teal,
                );
                y += 230.;
            }
            for issue in list(&m.snapshot["diagnostics"])
                .iter()
                .filter(|v| v["node"] == n.native)
            {
                fields("diagnostic", issue, &mut rows);
            }
            fields("box", b, &mut rows);
            if let Some(d) = m.draw(&n.native) {
                fields("draw", d, &mut rows);
            }
            for k in [
                "scrollX",
                "scrollY",
                "transformed",
                "opacity",
                "pointer",
                "visible",
                "disabled",
                "effect",
                "z",
            ] {
                rows.push((k.into(), label(&native[k])));
            }
        } else if active == "Properties" {
            if let Some(map) = row.as_object() {
                for (k, v) in map {
                    if !matches!(
                        k.as_str(),
                        "computed" | "styles" | "state" | "dependencies" | "inherited" | "box"
                    ) {
                        fields(k, v, &mut rows);
                    }
                }
            }
        } else {
            fields("", &row[active.to_lowercase()], &mut rows);
            if active == "Styles" {
                fields("inherited", &row["inherited"], &mut rows);
            }
        }
        self.table(app, x, y, w, &rows);
    }
    fn monitor(&mut self, app: &mut App, m: &Model) {
        let c = self.c;
        let w = self.w - 64.;
        let page = app.nav.page;
        let mut rows = vec![];
        if page == 3 {
            self.strong([32., 86., w, 36.], "Input events", 22., c.ink);
            for k in ["focus", "hover", "capture", "pointerCaptures"] {
                rows.push((k.into(), label(&m.snapshot[k])));
            }
            for e in list(&m.snapshot["liveEvents"]).iter().rev() {
                rows.push((
                    format!("{} µs   {}", label(&e["us"]), text(&e["kind"])),
                    format!("{}    {}", label(&e["node"]), label(&e["detail"])),
                ));
            }
            let events = list(&m.snapshot["liveEvents"]);
            let start = events
                .first()
                .and_then(|e| e["us"].as_u64())
                .unwrap_or_default();
            let end = events
                .last()
                .and_then(|e| e["us"].as_u64())
                .unwrap_or_default();
            let mut bins = [0usize; 64];
            for e in events {
                let t = e["us"].as_u64().unwrap_or_default().saturating_sub(start);
                let idx = (t as f64 / end.saturating_sub(start).max(1) as f64 * 64.) as usize;
                bins[idx.min(63)] += 1;
            }
            self.txt(
                [32., 126., w, 22.],
                &format!(
                    "{} events over {:.2} ms",
                    events.len(),
                    end.saturating_sub(start) as f64 / 1000.
                ),
                13.,
                c.dim,
            );
            let peak = bins.iter().max().copied().unwrap_or_default().max(1);
            for (i, count) in bins.iter().enumerate() {
                let height = (*count as f32 / peak as f32 * 54.).max(2.);
                self.rect(
                    [
                        32. + i as f32 * w / 64.,
                        216. - height,
                        w / 64. - 2.,
                        height,
                    ],
                    if *count == 0 { c.border } else { c.teal },
                    1.,
                );
            }
            self.table(app, 32., 240., w, &rows);
            return;
        }
        let mem = page == 2;
        self.analysis(app, m, mem);
    }
}
fn fields(key: &str, v: &V, rows: &mut Vec<(String, String)>) {
    match v {
        V::Object(map) => {
            for (k, v) in map {
                fields(
                    &if key.is_empty() {
                        k.clone()
                    } else {
                        format!("{key}.{k}")
                    },
                    v,
                    rows,
                );
            }
        }
        V::Array(items) if items.iter().any(V::is_object) => {
            for (i, v) in items.iter().enumerate() {
                fields(&format!("{key}[{i}]"), v, rows);
            }
        }
        _ => rows.push((key.into(), label(v))),
    }
}
pub fn draw(app: &mut App, s: &mut Scene, m: &Model) -> Handle {
    let [w, h] = s.logical_size();
    let c = colors(app.dark);
    let root = s
        .append(
            s.root(),
            style([0., 0., w, h]),
            Visual::Panel(Ink::Rgb(c.base), 0.),
        )
        .unwrap();
    let mut p = Paint {
        s,
        root,
        c,
        actions: HashMap::new(),
        w,
        h,
    };
    if m.snapshot.is_null() {
        p.login(app)
    } else {
        p.header(app, m);
        if let Some(h) = app.editor {
            p.s.set_visibility(h, Some(app.nav.page == 0 && app.lab.menu.is_none()))
                .unwrap();
        }
        if app.nav.page == 0 {
            p.tree(app, m);
            p.details(app, m)
        } else if app.nav.page == 4 {
            p.render_map(app, m)
        } else {
            p.monitor(app, m)
        }
    }
    if !m.snapshot.is_null() {
        if app.lab.menu.is_some()
            && let Some(h) = app.editor
        {
            p.s.set_visibility(h, Some(false)).unwrap();
        }
        p.commands(app);
    }
    app.actions = p.actions;
    root
}
pub fn image(v: &V) -> Option<Image> {
    let w = v["rect"][2].as_u64()?;
    let h = v["rect"][3].as_u64()?;
    let hex = v["rgb"].as_str()?;
    if !hex.is_ascii() || w.checked_mul(h)?.checked_mul(6)? != hex.len() as u64 || w == 0 || h == 0
    {
        return None;
    }
    let mut bytes = Vec::with_capacity(hex.len() / 6 * 4);
    for px in hex.as_bytes().as_chunks::<6>().0 {
        let rgb = u32::from_str_radix(std::str::from_utf8(px).ok()?, 16).ok()?;
        bytes.extend_from_slice(&(rgb << 8 | 255).to_be_bytes());
    }
    Image::from_rgba8(w as u32, h as u32, &bytes).ok()
}
fn box4(v: &V) -> Option<Box4> {
    let [a, b, c, d] = list(v) else { return None };
    let x = a.as_f64()? as f32;
    let y = b.as_f64()? as f32;
    Some([x, y, c.as_f64()? as f32 - x, d.as_f64()? as f32 - y])
}
impl Paint<'_> {
    fn commands(&mut self, app: &App) {
        let c = self.c;
        let feedback = if app.lab.status.is_empty() {
            &app.feedback
        } else {
            &app.lab.status
        };
        if !feedback.is_empty() {
            self.rect([364., self.h - 30., self.w - 590., 28.], c.paper, 0.);
            self.txt(
                [372., self.h - 30., self.w - 600., 28.],
                feedback,
                13.,
                c.teal,
            );
        }
        if let Some([mx, my]) = app.lab.menu {
            let x = mx.min(self.w - 204.).max(0.);
            let y = my.min(self.h - 299.).max(0.);
            self.rect([x - 1., y - 1., 196., 291.], c.border, 10.);
            self.rect([x, y, 194., 289.], c.paper, 9.);
            for (i, (op, key)) in [
                ("Parent", "↑"),
                ("Child", "↓"),
                ("Lock", "Enter"),
                ("Pin", ""),
                ("Copy properties", "Ctrl C"),
                ("Source", ""),
                ("Save workspace", "Ctrl S"),
                ("Undo", "Ctrl Z"),
                ("Restore", ""),
            ]
            .iter()
            .enumerate()
            {
                let b = [x + 5., y + 5. + 31. * i as f32, 184., 30.];
                self.txt([x + 14., b[1], 126., 30.], op, 13., c.ink);
                self.string(
                    [x + 135., b[1], 48., 30.],
                    key,
                    12.,
                    c.dim,
                    false,
                    TextAlign::Right,
                );
                self.hit(b, op, Action::Tool(op));
            }
        }
    }
    fn measure(&mut self, app: &mut App, m: &Model, x: f32, y: f32, w: f32) {
        let c = self.c;
        self.tab(
            [x, y, 120., 32.],
            "Pin reference",
            true,
            Action::Tool("Pin"),
        );
        self.txt([x + 135., y, w - 140., 32.], &app.lab.pin, 13., c.dim);
        let mut rows = vec![];
        let bounds = |id: &str| box4(&m.draw(id)?["bounds"]);
        if let Some([a, b, r, s]) = bounds(&app.nav.native) {
            let scale = m.snapshot["scale"].as_f64().unwrap_or(1.) as f32;
            rows.push(("Physical size".into(), format!("{r} × {s} px")));
            rows.push((
                "Logical size".into(),
                format!("{} × {}", r / scale, s / scale),
            ));
            if let Some([l, t, u, v]) = bounds(&app.lab.pin) {
                rows.push((
                    "Origin difference".into(),
                    format!("{} , {} px", a - l, b - t),
                ));
                rows.push((
                    "Gap X / Y".into(),
                    format!(
                        "{} , {} px",
                        (a - l - u).max(l - a - r).max(0.),
                        (b - t - v).max(t - b - s).max(0.)
                    ),
                ));
            } else {
                rows.push(("Reference".into(), "No drawn reference".into()));
            }
        } else {
            rows.push(("Size".into(), "Not drawn".into()));
        }
        self.table(app, x, y + 50., w, &rows);
    }
    fn edits(&mut self, _: &App, m: &Model, x: f32, y: f32, w: f32) {
        let c = self.c;
        self.txt(
            [x, y, w, 28.],
            "Session preview   /   Restored on disconnect",
            14.,
            c.dim,
        );
        for (i, (k, values)) in [
            ("width", [80, 120, 180, 240]),
            ("height", [24, 32, 48, 64]),
            ("padding", [0, 4, 8, 16]),
            ("opacity", [25, 50, 75, 100]),
            ("color", [0x5933de, 0x008479, 0xf1764d, 0x202139]),
        ]
        .iter()
        .enumerate()
        {
            let t = y + 42. + i as f32 * 46.;
            self.strong([x, t, 83., 32.], k, 14., c.ink);
            let step = (w - 90.) / 4.;
            for (j, v) in values.iter().enumerate() {
                let b = [x + 86. + step * j as f32, t, step - 6., 32.];
                if *k == "color" {
                    self.rect(b, *v, 6.);
                    self.hit(b, &format!("#{v:06x}"), Action::Patch(k, *v));
                } else {
                    self.tab(
                        b,
                        &format!("{v}{}", if *k == "opacity" { "%" } else { " px" }),
                        true,
                        Action::Patch(k, *v),
                    );
                }
            }
        }
        for (i, k) in ["Undo", "Restore"].iter().enumerate() {
            self.tab(
                [x + i as f32 * 114., y + 281., 106., 32.],
                k,
                true,
                Action::Tool(k),
            );
        }
        self.txt(
            [x, y + 332., w, 28.],
            &format!("Snapshot  {}", label(&m.snapshot["serial"])),
            13.,
            c.dim,
        );
    }
    fn outline(&mut self, [x, y, w, h]: Box4, color: u32) {
        for b in [
            [x, y, w, 1.5],
            [x, y + h - 1.5, w, 1.5],
            [x, y, 1.5, h],
            [x + w - 1.5, y, 1.5, h],
        ] {
            self.rect(b, color, 0.)
        }
    }
    fn render_map(&mut self, app: &App, m: &Model) {
        let c = self.c;
        let mut x = 20.;
        for (i, name) in [
            "Damage",
            "Clip",
            "Overflow",
            "Effects",
            "GPU layers",
            "Preview",
        ]
        .iter()
        .enumerate()
        {
            self.tab(
                [x, 79., 94., 32.],
                name,
                app.lab.layer == i,
                Action::Layer(i),
            );
            x += 97.;
        }
        if app.status == "Live" {
            self.tab(
                [x + 10., 79., 124., 32.],
                "Capture once",
                true,
                Action::Tool("Capture"),
            );
        }
        let s = m.snapshot;
        let w = s["size"][0].as_f64().unwrap_or(1.).max(1.) as f32;
        let h = s["size"][1].as_f64().unwrap_or(1.).max(1.) as f32;
        let k = ((self.w - 86.) / w).min((self.h - 225.) / h).max(0.);
        let left = (self.w - w * k) / 2.;
        let top = 147.;
        let board = [left, top, w * k, h * k];
        self.rect(board, c.paper, 0.);
        let map = |[x, y, w, h]: Box4| [left + x * k, top + y * k, w * k, h * k];
        let mut marks = Vec::new();
        match app.lab.layer {
            0 => {
                for v in list(&s["regions"]) {
                    if let Some(b) = box4(v) {
                        marks.push(b);
                    }
                }
                if marks.is_empty()
                    && let Some(b) = box4(&s["damage"])
                {
                    marks.push(b);
                }
            }
            1 => {
                if let Some(d) = m.draw(&app.nav.native) {
                    if let Some(b) = box4(&d["bounds"]) {
                        self.outline(map(b), c.dim);
                    }
                    if let Some(b) = box4(&d["clip"]) {
                        marks.push(b);
                    }
                }
            }
            2 | 3 => {
                let keys: std::collections::HashSet<_> = if app.lab.layer == 2 {
                    list(&s["diagnostics"])
                        .iter()
                        .filter(|r| r["code"] == "overflowCandidate" || r["code"] == "clipped")
                        .map(|r| text(&r["node"]))
                        .collect()
                } else {
                    list(&s["nodes"])
                        .iter()
                        .filter(|r| {
                            r["effect"] == true || r["rasterBytes"].as_u64().unwrap_or_default() > 0
                        })
                        .map(|r| text(&r["id"]))
                        .collect()
                };
                for d in list(&s["draw"]) {
                    if keys.contains(text(&d["id"]))
                        && let Some(b) = box4(&d["bounds"])
                    {
                        marks.push(b);
                    }
                }
            }
            4 => {
                if let Some(frame) = m.frames.last() {
                    for layer in list(&frame["isolations"]) {
                        if let Some(rect) = box4(&layer["rect"]) {
                            marks.push(rect)
                        }
                    }
                }
            }
            _ => {
                if let Some(img) = &app.preview {
                    self.node(board, Visual::Picture(img.clone()));
                } else {
                    self.center(board, "No authorized preview", 16., c.dim);
                }
            }
        }
        for b in marks.iter().take(500) {
            let [x, y, w, h] = map(*b);
            let a = x.max(left);
            let t = y.max(top);
            let r = (x + w).min(left + board[2]);
            let bot = (y + h).min(top + board[3]);
            if r > a && bot > t {
                let area = [a, t, r - a, bot - t];
                if app.lab.layer == 0 {
                    self.node(
                        area,
                        Visual::Panel(
                            Ink::Rgba(if app.lab.flash {
                                0x6737e5a0
                            } else {
                                0x6737e538
                            }),
                            0.,
                        ),
                    );
                }
                self.outline(area, c.accent);
            }
        }
        self.txt([32.,self.h-74.,self.w-64.,30.],&format!("Frame {}    /    {} of {} regions    /    GPU batches {}    /    effect passes {}    /    fallback pixels {}",label(&s["serial"]),marks.len().min(500),marks.len(),label(&s["frame"]["gpu"]["batches"]),label(&s["frame"]["gpu"]["effects"]),label(&s["frame"]["gpu"]["fallbackPixels"])),14.,c.dim);
    }
    fn analysis(&mut self, app: &mut App, m: &Model, mem: bool) {
        let c = self.c;
        let w = self.w - 64.;
        let range = app.lab.range;
        let frames = &m.frames[if range == 0 {
            0
        } else {
            m.frames.len().saturating_sub(range)
        }..];
        let stats = crate::analysis::analyze(frames, 16667);
        self.strong(
            [32., 77., 300., 37.],
            if mem { "Resources" } else { "Frame waterfall" },
            21.,
            c.ink,
        );
        for (i, count) in [0, 30, 60, 120].iter().enumerate() {
            self.tab(
                [294. + i as f32 * 65., 81., 60., 31.],
                &if *count == 0 {
                    "All".into()
                } else {
                    count.to_string()
                },
                *count == range,
                Action::Range(*count),
            );
        }
        let mut rows = vec![];
        if mem {
            let has = app.lab.baseline.is_some();
            let k = if has { "Reset baseline" } else { "Baseline" };
            self.tab([self.w - 183., 81., 147., 31.], k, true, Action::Tool(k));
            if let Some(a) = &app.lab.baseline {
                let delta =
                    crate::analysis::compare(a, &serde_json::json!({"snapshot":m.snapshot}));
                fields("delta", &delta["resourceDelta"], &mut rows);
                for k in ["retained", "added", "removed", "retainedIds"] {
                    fields(k, &delta[k], &mut rows);
                }
            }
            fields("resources", &m.snapshot["resources"], &mut rows);
            fields("growth", &stats["growth"], &mut rows);
            fields("cache hit ratio", &stats["hitRatio"], &mut rows);
            let keys = ["pixelBytes", "gpuBytes", "imageBytes", "scratchBytes"];
            for (i, key) in keys.iter().enumerate() {
                let width = w / 4.;
                let x = 32. + width * i as f32;
                self.rect([x, 138., width - 10., 155.], c.base, 9.);
                self.strong([x + 13., 144., width - 32., 28.], key, 14., c.dim);
                let last = frames
                    .last()
                    .and_then(|f| f[key].as_f64())
                    .or_else(|| m.snapshot["resources"][key].as_f64());
                self.strong(
                    [x + 13., 173., width - 30., 29.],
                    &last.map_or("Unavailable".into(), |b| format!("{:.2} MiB", b / 1048576.)),
                    18.,
                    c.teal,
                );
                let peak = frames
                    .iter()
                    .filter_map(|f| f[key].as_f64())
                    .fold(1., f64::max);
                let step = (width - 38.) / frames.len().max(1) as f32;
                for (j, f) in frames.iter().enumerate() {
                    if let Some(v) = f[key].as_f64() {
                        let h = 58. * (v / peak) as f32;
                        self.rect(
                            [x + 13. + step * j as f32, 278. - h, step.max(1.), h],
                            c.accent,
                            0.,
                        );
                    }
                }
            }
            self.table(app, 32., 308., w, &rows);
            return;
        }
        let quant = |k: &str| {
            stats[k]
                .as_f64()
                .map_or("—".into(), |v| format!("{:.3}", v / 1000.))
        };
        self.strong([32.,127.,w,32.],&format!("Present (ms)     P50  {}      P95  {}      P99  {}      Max  {}      Over 16.667 ms  {}",quant("p50"),quant("p95"),quant("p99"),quant("peak"),list(&stats["slow"]).len()),15.,c.ink);
        let selected = app
            .lab
            .frame
            .and_then(|id| frames.iter().find(|f| f["serial"] == id))
            .or_else(|| frames.iter().max_by_key(|f| f["present"].as_u64()));
        let step = w / frames.len().max(1) as f32;
        let peak = stats["peak"].as_f64().unwrap_or(1.).max(1.);
        for (i, f) in frames.iter().enumerate() {
            let x = 32. + i as f32 * step;
            let width = (step - 1.).max(1.);
            if selected.is_some_and(|s| s["serial"] == f["serial"]) {
                self.rect([x, 169., width, 121.], c.selected, 0.);
            }
            let mut bottom = 289.;
            let mut remaining = f["present"].as_f64().unwrap_or_default();
            for (k, color) in [("layout", c.teal), ("paint", c.accent), ("other", c.dim)] {
                let v = if k == "other" {
                    remaining
                } else {
                    f[k].as_f64().unwrap_or_default().min(remaining)
                };
                let height = (v / peak) as f32 * 113.;
                bottom -= height;
                if height > 0. {
                    self.rect([x, bottom, width, height], color, 0.);
                }
                remaining -= v;
            }
            if let Some(id) = f["serial"].as_u64() {
                self.hit(
                    [x, 169., step, 122.],
                    &format!("Frame {id}"),
                    Action::Frame(id),
                );
            }
        }
        self.txt([32.,297.,w,25.],&format!("{} frames     /     Layout · teal     Paint · purple     Remaining · slate     /     Selected  {}",frames.len(),selected.map_or("—".into(),|f|label(&f["serial"]))),13.,c.dim);
        if let Some(f) = selected {
            for k in [
                "present", "layout", "paint", "swap", "phases", "causes", "cache", "effects",
                "atlas",
            ] {
                fields(k, &f[k], &mut rows);
            }
        } else {
            fields("snapshot", &m.snapshot["frame"], &mut rows);
        }
        self.table(app, 32., 332., w, &rows);
    }
}
