//! Browser Settings host. Build with ui or webgl2 for wasm32-unknown-unknown.
#[cfg(target_arch = "wasm32")]
mod browser {
    use ruvis::ui::{Change, Handle, Image, Ink, Role, Scene, Visual, taffy::prelude::*};
    use std::time::Duration;
    const DARK: u32 = 0x202139;
    const MUTED: u32 = 0x636780;
    const VIOLET: u32 = 0x6244ce;
    fn block(w: f32, h: f32) -> Style {
        Style {
            size: Size {
                width: if w == 0. { percent(1.) } else { length(w) },
                height: if h == 0. { percent(1.) } else { length(h) },
            },
            flex_shrink: 0.,
            align_items: AlignItems::CENTER,
            ..Default::default()
        }
    }
    fn column(p: f32) -> Style {
        Style {
            flex_direction: FlexDirection::Column,
            padding: Rect::length(p),
            ..block(0., 0.)
        }
    }
    fn add(s: &mut Scene, p: Handle, style: Style, v: Visual) -> Handle {
        s.append(p, style, v).unwrap()
    }
    fn label(s: &mut Scene, p: Handle, t: &str, size: f32, bold: bool, c: u32) -> Handle {
        add(
            s,
            p,
            Style {
                align_self: Some(AlignSelf::START),
                ..Default::default()
            },
            Visual::Text(t.into(), size, if bold { 700 } else { 400 }, Ink::Rgb(c)),
        )
    }
    fn gap(s: &mut Scene, p: Handle, h: f32) {
        add(s, p, block(0., h), Visual::Empty);
    }
    fn art(svg: &str) -> Visual {
        Visual::Picture(Image::svg(svg.as_bytes()).unwrap())
    }
    const COLORS: [(u32, &str); 4] = [
        (VIOLET, "Violet"),
        (0x3273d6, "Blue"),
        (0x159684, "Teal"),
        (0xe26553, "Coral"),
    ];
    #[derive(Default)]
    struct Settings {
        pages: Vec<(Handle, Handle, Handle, String)>,
        fields: Vec<Handle>,
        switches: Vec<Handle>,
        colors: Vec<(Handle, Handle)>,
        rows: Vec<Handle>,
        history: Option<(Handle, Handle, Handle)>,
        notice: std::cell::Cell<Option<ruvis::ui::ClockId>>,
    }
    fn set_style(s: &mut Scene, h: Handle, modify: impl FnOnce(&mut Style)) {
        let mut style = s.properties(h).unwrap().1.clone();
        modify(&mut style);
        s.apply(vec![Change::Layout(h, Box::new(style))]).unwrap();
    }
    const RECORDS: usize = 100_000;
    fn record(index: usize, newest: bool) -> Visual {
        let id = if newest { RECORDS - index } else { index + 1 };
        let message = [
            "Workspace synced",
            "Backup saved",
            "Export complete",
            "Update available",
        ][id % 4];
        Visual::Text(
            format!("   #{id:06}       {message}"),
            15.,
            400,
            Ink::Rgb(DARK),
        )
    }
    impl Settings {
        fn activate(&self, s: &mut Scene, h: Handle) {
            if let Some((sort, list, caption)) = self.history {
                if h == list {
                    return;
                }
                if h == sort {
                    let menu = s
                        .popup(sort, 168., 84., Visual::Panel(Ink::Rgb(0xeceaf9), 10.))
                        .unwrap();
                    for title in ["Newest first", "Oldest first"] {
                        let item = add(
                            s,
                            menu,
                            Style {
                                padding: Rect::length(10.),
                                ..block(0., 42.)
                            },
                            Visual::Empty,
                        );
                        label(s, item, title, 15., true, DARK);
                        s.control(item, title, Role::Button).unwrap();
                    }
                    if matches!(
                        s.semantics(self.switches[1]),
                        Some((_, Role::Switch(false)))
                    ) {
                        s.animate(menu, Duration::from_millis(160), |s, h, t| {
                            let v = (220. + t * 22.) as u32;
                            s.apply(vec![Change::Visual(
                                h,
                                Visual::Panel(Ink::Rgb(v * 0x010100 + 254), 10.),
                            )])
                            .unwrap();
                        })
                        .unwrap();
                    }
                    return;
                }
                if s.active_popup().is_some() {
                    let newest = s.semantics(h).unwrap().0 == "Newest first";
                    s.dismiss();
                    s.control(sort, "Sorting history", Role::Button).unwrap();
                    s.scroll_to(list, 0.).unwrap();
                    s.update_rows(list, move |i| record(i, newest)).unwrap();
                    s.apply(vec![Change::Visual(
                        caption,
                        Visual::Text("Sorted".into(), 15., 700, Ink::Accent),
                    )])
                    .unwrap();
                    if let Some(id) = self.notice.take() {
                        s.stop(id);
                    }
                    let id = s
                        .timer(caption, Duration::from_millis(750), false, move |s, h| {
                            s.control(sort, "Sort history", Role::Button).unwrap();
                            let text = if newest {
                                "Newest first  ↓"
                            } else {
                                "Oldest first  ↓"
                            };
                            s.apply(vec![Change::Visual(
                                h,
                                Visual::Text(text.into(), 15., 700, Ink::Accent),
                            )])
                            .unwrap();
                        })
                        .unwrap();
                    self.notice.set(Some(id));
                    return;
                }
            }
            if self.pages.iter().any(|(button, ..)| *button == h) {
                for (button, page, text, name) in &self.pages {
                    let selected = *button == h;
                    s.control(*button, name, Role::Radio(selected)).unwrap();
                    set_style(s, *page, |style| {
                        style.display = if selected {
                            Display::Flex
                        } else {
                            Display::None
                        }
                    });
                    s.apply(vec![
                        Change::Visual(
                            *button,
                            if selected {
                                Visual::Panel(Ink::Rgb(0xe6e2ff), 10.)
                            } else {
                                Visual::Empty
                            },
                        ),
                        Change::Visual(
                            *text,
                            Visual::Text(
                                name.clone(),
                                15.,
                                if selected { 700 } else { 400 },
                                Ink::Rgb(if selected { VIOLET } else { MUTED }),
                            ),
                        ),
                    ])
                    .unwrap();
                }
            } else if self.switches.contains(&h) {
                let (name, Role::Switch(old)) = s.semantics(h).unwrap() else {
                    return;
                };
                let enabled = !*old;
                let name = name.to_owned();
                if name == "Compact mode" {
                    for row in &self.rows {
                        set_style(s, *row, |style| {
                            style.size.height = length(if enabled { 62. } else { 76. })
                        });
                    }
                }
                s.control(h, name.to_owned(), Role::Switch(enabled))
                    .unwrap();
                set_style(s, h, |style| {
                    style.justify_content = if enabled {
                        JustifyContent::END
                    } else {
                        JustifyContent::START
                    }
                });
                s.apply(vec![Change::Visual(
                    h,
                    Visual::Panel(
                        if enabled {
                            Ink::Accent
                        } else {
                            Ink::Rgb(0xc5cad9)
                        },
                        12.,
                    ),
                )])
                .unwrap();
            } else {
                for ((dot, mark), (color, label)) in self.colors.iter().zip(COLORS) {
                    let selected = *dot == h;
                    s.control(*dot, label, Role::Radio(selected)).unwrap();
                    if selected {
                        s.apply(vec![Change::Accent(color)]).unwrap();
                    }
                    s.apply(vec![Change::Visual(
                        *mark,
                        if selected {
                            Visual::Panel(Ink::Rgb(0xffffff), 5.)
                        } else {
                            Visual::Empty
                        },
                    )])
                    .unwrap();
                }
            }
        }
    }
    fn settings(
        w: u32,
        h: u32,
        font: Vec<u8>,
        extra: Option<(String, Vec<u8>)>,
    ) -> (Scene, Settings) {
        let mut model = Settings::default();
        let mut scene = Scene::new(w, h, 1.).unwrap();
        scene.register_web_font("Inter Variable", font).unwrap();
        if let Some((name, data)) = extra {
            scene.register_web_font(&name, data).unwrap();
        }
        let s = &mut scene;
        let root = s.root();
        let grid = Style {
            display: Display::Grid,
            grid_template_columns: vec![length(212.), fr(1.)],
            grid_template_rows: vec![fr(1.)],
            ..Default::default()
        };
        s.apply(vec![
            Change::Layout(root, Box::new(grid)),
            Change::Accent(VIOLET),
        ])
        .unwrap();
        let side = add(s, root, column(20.), Visual::Panel(Ink::Rgb(0xf4f5fa), 0.));
        let head = add(
            s,
            side,
            Style {
                gap: Size::length(12.),
                padding: Rect::length(8.),
                ..block(0., 54.)
            },
            Visual::Empty,
        );
        add(
            s,
            head,
            block(36., 36.),
            art(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="36" height="36"><rect width="36" height="36" rx="11" fill="#6244ce"/><path fill="white" d="M8 26V9h11a7 7 0 0 1 4 13l5 5h-7l-8-9h6a2 2 0 0 0 0-4h-6v12z"/></svg>"##,
            ),
        );
        label(s, head, "Ruvis", 24., true, DARK);
        gap(s, side, 32.);
        for (i, (t, d)) in [
            (
                "General",
                "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
            ),
            ("Appearance", "M3 18L16 5a3 3 0 0 1 4 4L7 22H3z M13 8l4 4"),
            (
                "Notifications",
                "M4 17h16l-2-4V9a6 6 0 0 0-12 0v4z M10 20q2 3 4 0",
            ),
            ("Privacy", "M12 2l8 3v7q0 6-8 10-8-4-8-10V5z M9 12l2 2 4-5"),
        ]
        .iter()
        .enumerate()
        {
            let row = add(
                s,
                side,
                Style {
                    padding: Rect::length(12.),
                    gap: Size::length(12.),
                    ..block(0., 44.)
                },
                if i == 1 {
                    Visual::Panel(Ink::Rgb(0xe6e2ff), 10.)
                } else {
                    Visual::Empty
                },
            );
            let c = if i == 1 { VIOLET } else { MUTED };
            add(
                s,
                row,
                block(19., 19.),
                art(&format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{d}" fill="none" stroke="#{c:06x}" stroke-width="1.8" stroke-linejoin="round" stroke-linecap="round"/></svg>"##
                )),
            );
            let text = label(s, row, t, 15., i == 1, c);
            s.control(row, *t, Role::Radio(i == 1)).unwrap();
            let page = add(
                s,
                root,
                Style {
                    display: if i == 1 { Display::Flex } else { Display::None },
                    ..column(36.)
                },
                Visual::Empty,
            );
            model.pages.push((row, page, text, t.to_string()));
            gap(s, side, 5.);
        }
        let main = model.pages[1].1;
        label(s, main, "Appearance", 30., true, DARK);
        gap(s, main, 4.);
        label(s, main, "Personalize your workspace.", 16., false, MUTED);
        gap(s, main, 24.);
        add(s, main, block(0., 156.), art(include_str!("landscape.svg")));
        gap(s, main, 14.);

        for (i, (t, desc)) in [
            ("Accent color", "Choose a highlight for controls and links."),
            ("Compact mode", "Reduce the space between items."),
            ("Reduce motion", "Limit animations and transitions."),
        ]
        .iter()
        .enumerate()
        {
            if i > 0 {
                add(
                    s,
                    main,
                    block(0., 1.),
                    Visual::Panel(Ink::Rgb(0xe5e6ef), 0.),
                );
            }
            let row = add(
                s,
                main,
                Style {
                    justify_content: JustifyContent::SPACE_BETWEEN,
                    ..block(0., 76.)
                },
                Visual::Empty,
            );
            model.rows.push(row);
            let group = add(
                s,
                row,
                Style {
                    flex_direction: FlexDirection::Column,
                    gap: Size::length(4.),
                    ..Default::default()
                },
                Visual::Empty,
            );
            label(s, group, t, 16., true, DARK);
            label(s, group, desc, 14., false, MUTED);
            if i == 0 {
                let colors = add(
                    s,
                    row,
                    Style {
                        gap: Size::length(10.),
                        align_items: AlignItems::CENTER,
                        ..Default::default()
                    },
                    Visual::Empty,
                );
                for (color, name) in COLORS {
                    let dot = add(
                        s,
                        colors,
                        Style {
                            justify_content: JustifyContent::CENTER,
                            ..block(26., 26.)
                        },
                        Visual::Panel(Ink::Rgb(color), 13.),
                    );
                    s.control(dot, name, Role::Radio(color == VIOLET)).unwrap();
                    let mark = add(
                        s,
                        dot,
                        block(10., 10.),
                        if color == VIOLET {
                            Visual::Panel(Ink::Rgb(0xffffff), 5.)
                        } else {
                            Visual::Empty
                        },
                    );
                    model.colors.push((dot, mark));
                }
            } else {
                let track = add(
                    s,
                    row,
                    Style {
                        padding: Rect::length(3.),
                        justify_content: if i == 1 {
                            JustifyContent::END
                        } else {
                            JustifyContent::START
                        },
                        ..block(44., 24.)
                    },
                    Visual::Panel(
                        if i == 1 {
                            Ink::Accent
                        } else {
                            Ink::Rgb(0xc5cad9)
                        },
                        12.,
                    ),
                );
                add(
                    s,
                    track,
                    block(18., 18.),
                    Visual::Panel(Ink::Rgb(0xffffff), 9.),
                );
                s.control(track, *t, Role::Switch(i == 1)).unwrap();
                model.switches.push(track);
            }
        }
        for (idx, desc, options) in [
            (
                0,
                "Choose how your workspace starts.",
                ["Restore previous session", "Open at login"],
            ),
            (
                2,
                "Choose which alerts to receive.",
                ["Desktop alerts", "Notification sounds"],
            ),
            (
                3,
                "Manage local activity and history.",
                ["Remember recent files", "Save search history"],
            ),
        ] {
            let (_, page, _, title) = &model.pages[idx];
            label(s, *page, title, 30., true, DARK);
            gap(s, *page, 4.);
            label(s, *page, desc, 16., false, MUTED);
            gap(s, *page, 24.);
            if idx == 0 {
                label(s, *page, "Workspace name", 15., true, DARK);
                gap(s, *page, 8.);
                let field = add(
                    s,
                    *page,
                    block(0., 44.),
                    Visual::Panel(Ink::Rgb(0xf1f2fa), 8.),
                );
                s.text_field(field, "Workspace name", "Studio").unwrap();
                model.fields.push(field);
                gap(s, *page, 10.);
                label(s, *page, "Notes", 15., true, DARK);
                let notes = add(
                    s,
                    *page,
                    block(0., 78.),
                    Visual::Panel(Ink::Rgb(0xf1f2fa), 8.),
                );
                s.text_area(notes, "Notes", "").unwrap();
                model.fields.push(notes);
                gap(s, *page, 10.);
            }
            for name in options {
                let row = add(
                    s,
                    *page,
                    Style {
                        justify_content: JustifyContent::SPACE_BETWEEN,
                        ..block(0., 76.)
                    },
                    Visual::Empty,
                );
                model.rows.push(row);
                let title = label(s, row, name, 16., true, DARK);
                set_style(s, title, |st| st.align_self = None);
                let switch = add(
                    s,
                    row,
                    Style {
                        padding: Rect::length(3.),
                        justify_content: JustifyContent::START,
                        ..block(44., 24.)
                    },
                    Visual::Panel(Ink::Rgb(0xc5cad9), 12.),
                );
                add(
                    s,
                    switch,
                    block(18., 18.),
                    Visual::Panel(Ink::Rgb(0xffffff), 9.),
                );
                s.control(switch, name, Role::Switch(false)).unwrap();
                model.switches.push(switch);
            }
        }
        let page = model.pages[2].1;
        let bar = add(
            s,
            page,
            Style {
                justify_content: JustifyContent::SPACE_BETWEEN,
                ..block(0., 48.)
            },
            Visual::Empty,
        );
        let title = label(s, bar, "History    /    100,000 events", 16., true, DARK);
        set_style(s, title, |st| st.align_self = None);
        let sort = add(
            s,
            bar,
            Style {
                padding: Rect::length(7.),
                justify_content: JustifyContent::CENTER,
                ..block(152., 36.)
            },
            Visual::Panel(Ink::Rgb(0xf0effc), 8.),
        );
        s.control(sort, "Sort history", Role::Button).unwrap();
        let caption = label(s, sort, "Newest first  ↓", 15., true, VIOLET);
        gap(s, page, 8.);
        let list = add(
            s,
            page,
            block(0., 176.),
            Visual::Panel(Ink::Rgb(0xf5f6fc), 8.),
        );
        s.virtual_list(list, RECORDS, 32., |i| record(i, true))
            .unwrap();
        s.control(list, "Notification history", Role::ScrollArea)
            .unwrap();
        model.history = Some((sort, list, caption));
        (scene, model)
    }

    use ruvis::ui::{Edit, Input};
    struct App {
        scene: Scene,
        model: Settings,
        #[cfg(feature = "webgl2")]
        gpu: Option<ruvis::ui::WebGlRenderer>,
    }
    thread_local! {
        static APP:std::cell::RefCell<Option<App>>=const{std::cell::RefCell::new(None)};
        static BUFFER:std::cell::RefCell<Vec<u8>>=const{std::cell::RefCell::new(Vec::new())};
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn reserve(n: usize) -> *mut u8 {
        BUFFER.with_borrow_mut(|v| {
            v.resize(n, 0);
            v.as_mut_ptr()
        })
    }
    fn take() -> Vec<u8> {
        BUFFER.take()
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn start(w: u32, h: u32, gpu: bool, base: usize, name: usize) {
        let mut bytes = take();
        let extra = if name > 0 {
            let data = bytes.split_off(base + name);
            Some((String::from_utf8(bytes.split_off(base)).unwrap(), data))
        } else {
            None
        };
        let (scene, model) = settings(w, h, bytes, extra);
        APP.set(Some(App {
            scene,
            model,
            #[cfg(feature = "webgl2")]
            gpu: gpu.then(|| ruvis::ui::WebGlRenderer::new().unwrap()),
        }));
        let _ = gpu;
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn frame(ms: f64, k: i32, x: i32, y: i32, d: f64) -> i32 {
        APP.with_borrow_mut(|a| {
            let app = a.as_mut().unwrap();
            #[cfg(feature = "webgl2")]
            if k == 11
                && let Some(g) = app.gpu.take()
            {
                g.detach(&mut app.scene);
            }
            let s = &mut app.scene;
            let now = Duration::from_secs_f64(ms / 1000.);
            s.set_clock_time(Some(now));
            if s.tick(now) == 0 && k == 0 {
                return 0;
            }
            let ev = match k {
                2 => Some(Input::Down(x, y)),
                3 => Some(Input::Up(x, y)),
                4 => {
                    s.wheel(x, y, d);
                    None
                }
                5 => Some(Input::Tab(d != 0.)),
                6 => Some(Input::Activate),
                7 => Some(Input::Cancel),
                8 => {
                    s.pointer_move(x, y);
                    if d != 0. && s.captured().is_some() && s.captured() == s.focused() {
                        s.place_caret_at(x, y, true);
                    }
                    None
                }
                9 => Some(Input::Blur),
                10 => {
                    s.resize(x as _, y as _, 1.).unwrap();
                    None
                }
                _ => None,
            };
            if let Some(ev) = ev
                && let Some(h) = s.dispatch_at(ev, now)
            {
                app.model.activate(s, h);
            }
            #[cfg(feature = "webgl2")]
            if let Some(g) = &mut app.gpu {
                return g.render(s).map_or(-1, |st| i32::from(st.damage.is_some()));
            }
            i32::from(s.render().unwrap().damage.is_some())
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn pixels() -> *const u32 {
        APP.with_borrow(|a| a.as_ref().unwrap().scene.pixels().as_ptr())
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn edit(k: u32, extend: bool, caret: u32) {
        let text = String::from_utf8(take()).unwrap();
        let cmd = match k {
            0 => Edit::Type(text),
            1 => Edit::Commit(text),
            2 => {
                let mut used = 0;
                let mut end = 0;
                for c in text.chars() {
                    used += c.len_utf16();
                    if used > caret as usize {
                        break;
                    }
                    end += c.len_utf8();
                }
                Edit::Preedit(text, Some((end, end)))
            }
            3 => Edit::Cancel,
            4 => Edit::Left(extend),
            5 => Edit::Right(extend),
            6 => Edit::Up(extend),
            7 => Edit::Down(extend),
            8 => Edit::Home(extend),
            9 => Edit::End(extend),
            10 => Edit::All,
            11 => Edit::Backspace,
            12 => Edit::Delete,
            13 => Edit::Undo,
            14 => Edit::Redo,
            15 => Edit::Paste(text),
            16 => Edit::Cut,
            _ => return,
        };
        APP.with_borrow_mut(|a| {
            a.as_mut().unwrap().scene.edit(cmd);
        });
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn query(k: usize) -> f64 {
        APP.with_borrow(|a| {
            let app = a.as_ref().unwrap();
            let s = &app.scene;
            if k == 6 {
                return s
                    .scroll_range(app.model.history.unwrap().1)
                    .unwrap_or_default()
                    .0;
            }
            if k >= 10 {
                let index = (k - 10) / 4;
                let h = if index < 4 {
                    app.model.pages[index].0
                } else {
                    app.model.fields[index - 4]
                };
                return s.layout_bounds(h).unwrap().unwrap_or_default()[(k - 10) % 4] as f64;
            }
            let Some(e) = s.focused().and_then(|h| s.editor(h)) else {
                return 0.;
            };
            match k {
                0 => {
                    if e.is_multiline() {
                        2.
                    } else {
                        1.
                    }
                }
                1..=3 => s.caret_area().unwrap_or_default()[k - 1] as f64,
                4 | 5 => {
                    let data = if k == 4 {
                        e.clipboard_text().unwrap_or_default()
                    } else if e.is_password() {
                        ""
                    } else {
                        e.text()
                    };
                    BUFFER.set(data.as_bytes().to_vec());
                    data.len() as f64
                }
                7 => f64::from(e.composing()),
                _ => 0.,
            }
        })
    }
}
fn main() {}
