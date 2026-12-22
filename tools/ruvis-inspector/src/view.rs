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
        ]
        .iter()
        .enumerate()
        {
            self.tab([x, 15., *w, 34.], t, app.nav.page == i, Action::Page(i));
            x += w + 3.;
        }
        if self.w >= 852. {
            let b = [self.w - 239., 15., 102., 34.];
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
                [self.w - 132., 15., 64., 34.],
                "Clear",
                false,
                Action::Clear,
            );
        }
        if self.w >= 660. {
            self.icon(
                self.w - 43.,
                23.,
                c.dim,
                "M9 2A8 8 0 1 0 18 11A7 7 0 0 1 9 2Z",
            );
            self.hit([self.w - 53., 14., 38., 36.], "Toggle theme", Action::Theme);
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
        if active == "Layout" {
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
        let keys = if mem {
            ["pixelBytes", "imageBytes", "gpuBytes"]
        } else {
            ["layout", "paint", "present"]
        };
        self.strong(
            [32., 80., w, 39.],
            &format!(
                "{}    ·    {} samples",
                if mem {
                    "Resource usage"
                } else {
                    "Frame timing"
                },
                m.frames.len()
            ),
            22.,
            c.ink,
        );
        for (i, key) in keys.iter().enumerate() {
            let width = (w - 28.) / 3.;
            let x = 32. + i as f32 * (width + 14.);
            self.rect([x, 137., width, 204.], c.base, 10.);
            self.strong([x + 18., 148., width - 36., 24.], key, 14., c.dim);
            let vals: Vec<_> = m.frames.iter().map(|f| f[key].as_f64()).collect();
            let max = vals.iter().flatten().copied().fold(1., f64::max);
            let color = [c.accent, c.teal, c.ink][i];
            let step = (width - 36.) / vals.len().max(1) as f32;
            for (j, v) in vals.iter().enumerate() {
                if let Some(v) = v {
                    let h = 80. * (v / max) as f32;
                    if h > 0. {
                        self.rect(
                            [x + 18. + j as f32 * step, 321. - h, step.max(1.), h],
                            color,
                            0.,
                        );
                    }
                }
            }
            let t = vals
                .last()
                .copied()
                .flatten()
                .map_or("Unavailable".into(), |v| {
                    if mem {
                        format!("{:.2} MiB", v / 1048576.)
                    } else {
                        format!("{:.3} ms", v / 1000.)
                    }
                });
            self.strong([x + 18., 176., width - 36., 38.], &t, 22., color);
        }
        if m.frames.is_empty() {
            fields("resources", &m.snapshot["resources"], &mut rows);
            fields("frame", &m.snapshot["frame"], &mut rows);
        }
        if let Some(f) = m.frames.last() {
            fields("", f, &mut rows);
        }
        self.strong([32., 356., w, 32.], "Latest frame", 17., c.ink);
        self.table(app, 32., 399., w, &rows);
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
            p.s.set_visibility(h, Some(app.nav.page == 0)).unwrap();
        }
        if app.nav.page == 0 {
            p.tree(app, m);
            p.details(app, m)
        } else {
            p.monitor(app, m)
        }
    }
    app.actions = p.actions;
    root
}
