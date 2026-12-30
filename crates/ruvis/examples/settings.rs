use ruvis::{
    desktop,
    ui::{Change, Handle, Image, Ink, Role, Scene, Visual, taffy::prelude::*},
};
use std::{thread, time::Duration};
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
                            "Newest first  ▾"
                        } else {
                            "Oldest first  ▾"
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
fn settings() -> (Scene, Settings) {
    let mut model = Settings::default();
    let mut scene = Scene::new(880, 566, 1.).unwrap();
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
    let caption = label(s, sort, "Newest first  ▾", 15., true, VIOLET);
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
#[path = "settings/measure.rs"]
mod measure;

const SMOKE_COLOR: u32 = 0x8990a8;

fn smoke_update(track: Handle) -> Vec<Change> {
    vec![Change::Visual(
        track,
        Visual::Panel(Ink::Rgb(SMOKE_COLOR), 12.),
    )]
}

fn track_repainted(s: &Scene, track: Handle, stats: &ruvis::ui::Stats) -> bool {
    let Some(bounds) = s.bounds(track).unwrap() else {
        return false;
    };
    // Direct fills can repaint without a raster cache miss. Check the actual
    // presentation region and sample the exposed track away from the thumb.
    let Some(damage) = stats.damage else {
        return false;
    };
    let [l, t, r, b] = bounds.edges();
    let [dl, dt, dr, db] = damage.edges();
    // Fractional edges can add one partially covered device pixel.
    let fringe = [l - dl, t - dt, dr - r, db - b];
    if stats.regions != [damage] || fringe.iter().any(|v| !(0..=1).contains(v)) {
        return false;
    }
    let [left, top, right, bottom] = bounds.edges();
    let x = right - (right - left) / 4;
    let y = top + (bottom - top) / 2;
    let stride = s.physical_size()[0] as usize;
    s.pixels()[y as usize * stride + x as usize] & 0xffffff == SMOKE_COLOR
}

fn main() {
    let start = std::time::Instant::now();
    match std::env::args().nth(1).as_deref() {
        #[cfg(all(windows, feature = "skia-gpu"))]
        Some("--application") => return measure::application(start),
        Some("--measure") => return measure::window(start, false),
        Some("--empty") => return measure::window(start, true),
        Some("--scroll") => return measure::scroll(),
        _ => {}
    }

    let (mut scene, model) = settings();
    let track = model.switches[1];
    if std::env::args().any(|a| a == "--history") {
        model.activate(&mut scene, model.pages[2].0);
    }
    let smoke = std::env::args().any(|a| a == "--smoke");
    if smoke || std::env::args().any(|a| a == "--snapshot") {
        std::fs::create_dir_all("target").unwrap();
        if !smoke {
            scene.render().unwrap();
            scene.save("target/settings.png").unwrap();
            return;
        }
        scene.set_direct_present(false);
    }
    let mut started = false;
    let mut done = false;
    let mut resized = false;
    desktop::run_interactive(
        "Ruvis Settings",
        scene,
        |s, h| model.activate(s, h),
        |s, stats, w| {
            if !smoke {
                return;
            }
            println!("{stats:?}");
            if !started {
                started = true;
                s.save("target/settings.png").unwrap();
                let wake = w.clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(350));
                    wake.update(move || smoke_update(track));
                    thread::sleep(Duration::from_secs(4));
                    wake.close();
                });
            } else if !resized && track_repainted(s, track, stats) {
                resized = true;
                w.resize(960, 600);
            } else if resized
                && (s.logical_size()[0] - 960.).abs() < 1.
                && (s.logical_size()[1] - 600.).abs() < 1.
            {
                done = true;
                w.close();
            }
        },
    )
    .unwrap();
    assert!(!smoke || resized, "No partial presentation after wake");
    assert!(
        !smoke || done,
        "No presentation at the requested window size"
    );
}

#[test]
fn settings_interaction() {
    use ruvis::ui::Input;
    let (mut scene, model) = settings();
    scene.render().unwrap();
    let click = |scene: &mut Scene, h| {
        let [x, y, _, _] = scene.bounds(h).unwrap().unwrap().edges();
        scene.dispatch(Input::Down(x + 1, y + 1));
        let target = scene.dispatch(Input::Up(x + 1, y + 1)).unwrap();
        assert_eq!(target, h);
        model.activate(scene, target);
        scene.render().unwrap();
    };
    click(&mut scene, model.colors[2].0);
    assert_eq!(scene.accent(), COLORS[2].0);
    click(&mut scene, model.switches[0]);
    assert_eq!(
        scene.semantics(model.switches[0]).unwrap().1,
        &Role::Switch(false)
    );
    click(&mut scene, model.pages[3].0);
    assert!(scene.bounds(model.switches[0]).unwrap().is_none());
    scene.dispatch(Input::Tab(false));
    assert_eq!(scene.focused(), Some(model.switches[6]));
    click(&mut scene, model.pages[1].0);
    assert_eq!(
        scene.semantics(model.switches[0]).unwrap().1,
        &Role::Switch(false)
    );
}

#[test]
fn sort_and_dismiss() {
    let (mut scene, model) = settings();
    scene.render().unwrap();
    model.activate(&mut scene, model.pages[2].0);
    scene.render().unwrap();
    let (sort, list, caption) = model.history.unwrap();
    assert_eq!(scene.virtual_rows(list).unwrap().1.len(), 7);
    scene.scroll_to(list, 123456.).unwrap();
    scene.render().unwrap();
    scene.dispatch(ruvis::ui::Input::Focus(sort));
    model.activate(&mut scene, sort);
    scene.render().unwrap();
    scene.dispatch(ruvis::ui::Input::Tab(false));
    let item = scene.dispatch(ruvis::ui::Input::Activate).unwrap();
    model.activate(&mut scene, item);
    scene.render().unwrap();
    assert_eq!(scene.focused(), Some(sort));
    assert_eq!(scene.virtual_rows(list).unwrap().0, 0);
    assert_eq!(
        scene.tick(std::time::Instant::now() + Duration::from_secs(2)),
        1
    );
    assert!(scene.deadline().is_none());
    assert!(
        matches!(scene.properties(caption).unwrap().0,Visual::Text(name,..) if name.starts_with("Oldest"))
    );
}

#[test]
fn smoke_checks_partial_track_repaint() {
    for scale in [1.0_f32, 1.25, 2.] {
        let (mut scene, model) = settings();
        let track = model.switches[1];
        scene
            .resize((880. * scale) as u32, (566. * scale).round() as u32, scale)
            .unwrap();
        let initial = scene.render().unwrap();
        assert!(!track_repainted(&scene, track, &initial));
        let before = scene.pixels().to_vec();
        scene.apply(smoke_update(track)).unwrap();
        let frame = scene.render().unwrap();
        assert!(
            track_repainted(&scene, track, &frame),
            "scale={scale} bounds={:?} damage={:?} regions={:?}",
            scene.bounds(track),
            frame.damage,
            frame.regions
        );
        let (mut cold, other) = settings();
        let [w, h] = scene.physical_size();
        cold.resize(w, h, scale).unwrap();
        cold.apply(smoke_update(other.switches[1])).unwrap();
        cold.render().unwrap();
        assert!(
            scene.pixels() == cold.pixels(),
            "partial redraw differs from cold frame at {scale}"
        );
        let [l, t, r, b] = frame.damage.unwrap().edges();
        let width = scene.physical_size()[0] as usize;
        assert!(scene.pixels() != before);
        for (i, (old, new)) in before.iter().zip(scene.pixels()).enumerate() {
            if old != new {
                assert!((l..r).contains(&((i % width) as i32)));
                assert!((t..b).contains(&((i / width) as i32)));
            }
        }
        let idle = scene.render().unwrap();
        assert!(!track_repainted(&scene, track, &idle));
    }
}
