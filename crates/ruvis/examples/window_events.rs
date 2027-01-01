//! Desktop smoke check. Pass --native-close and close the first window once
//! to test the OS request path instead of the initial queued request.
use ruvis::{
    desktop::{CloseDecision, DesktopEvent, WindowCommand, WindowSpec, run_windows_with_events},
    ui::Scene,
};
use std::{cell::Cell, rc::Rc};

fn window(name: &str) -> WindowSpec {
    WindowSpec::new(name, Scene::new(360, 200, 1.).unwrap())
}
fn main() {
    use CloseDecision::*;
    use DesktopEvent::*;
    let native = std::env::args().any(|a| a == "--native-close");
    let opened = Rc::new(Cell::new(false));
    let ready = opened.clone();
    let mut main = window("Window events");
    let hidden = std::env::args().any(|a| a == "--hidden");
    main.initially_visible = !hidden;
    let mut started = false;
    main.presented = Box::new(move |_, _, w| {
        assert!(ready.get());
        if !started {
            started = true;
            if hidden {
                assert!(w.command(WindowCommand::Visible(true)));
            }
            if native {
                println!("awaiting native close");
            } else {
                assert!(w.request_close());
            }
        }
    });
    let mut owner = None;
    let mut peer = None;
    let mut requests = 0;
    let mut old = 0;
    let mut step = 0;
    let mut closed = Vec::new();
    let done = Rc::new(Cell::new(false));
    let success = done.clone();
    run_windows_with_events(vec![main], move |w, event| {
        let i = w.window_index().unwrap();
        match event {
            Opened(s) => {
                assert_eq!(i, s.index);
                if hidden && i == 0 {
                    assert_eq!(s.visible, Some(false));
                }
                println!("opened {s:?}");
                assert!(s.scale > 0.);
                if let Some(k) = s.current_monitor {
                    assert!(s.monitors[k].scale > 0.);
                }
                #[cfg(windows)]
                assert!(!s.monitors.is_empty() && s.current_monitor.is_some());
                match i {
                    0 => {
                        opened.set(true);
                        owner = Some(w.clone());
                    }
                    1 => {
                        assert_eq!(s.owner, Some(0));
                        assert!(s.modal);
                        assert!(owner.as_ref().unwrap().request_close());
                        assert!(owner.as_ref().unwrap().query_window());
                        assert!(w.close());
                    }
                    2 => {
                        assert!(s.owner.is_none() && !s.modal);
                        peer = Some(w.clone());
                        assert!(
                            owner
                                .as_ref()
                                .unwrap()
                                .open_window(true, false, || window("Owned"))
                        );
                    }
                    3 => {
                        assert_eq!(s.owner, Some(0));
                        assert!(owner.as_ref().unwrap().request_close());
                    }
                    _ => unreachable!(),
                }
            }
            CloseRequested(id) => {
                if i == 2 {
                    assert_eq!(step, 7);
                    return Allow;
                }
                assert_eq!(i, 0);
                requests += 1;
                println!("request {id}");
                match requests {
                    1 => {
                        assert!(w.request_close());
                        return Cancel;
                    }
                    2 => {
                        old = id;
                        assert!(w.request_close());
                        assert!(w.resolve_close(id, false));
                        assert!(w.command(WindowCommand::Visible(false)));
                        assert!(w.query_window());
                        return Defer;
                    }
                    3 => {
                        assert!(w.resolve_close(old, true));
                        assert!(peer.as_ref().unwrap().resolve_close(id, true));
                        assert!(w.query_window());
                        assert!(w.resolve_close(id, true));
                        return Defer;
                    }
                    _ => unreachable!(),
                }
            }
            Snapshot(s) => {
                println!("snapshot {step} {s:?}");
                match step {
                    0 => {
                        #[cfg(windows)]
                        assert_eq!(s.visible, Some(false));
                        assert!(w.command(WindowCommand::Visible(true)));
                        assert!(w.command(WindowCommand::Minimize(true)));
                        assert!(w.query_window());
                    }
                    1 => {
                        #[cfg(windows)]
                        assert_eq!(s.minimized, Some(true));
                        assert!(w.command(WindowCommand::Minimize(false)));
                        assert!(w.command(WindowCommand::Maximize(true)));
                        assert!(w.query_window());
                    }
                    2 => {
                        #[cfg(windows)]
                        assert!(s.maximized);
                        assert!(w.command(WindowCommand::Maximize(false)));
                        assert!(w.open_window(true, true, || window("Modal")));
                    }
                    3 => assert!(s.blocked),
                    4 => {
                        assert!(!s.blocked);
                        assert!(w.open_window(false, false, || window("Independent")));
                    }
                    5 => {
                        assert_eq!(i, 0);
                        assert_eq!(requests, 3);
                    }
                    6 => {
                        assert_eq!(i, 2);
                        assert!(w.request_close());
                    }
                    _ => unreachable!(),
                }
                step += 1;
            }
            Shell(_) => {}
            Closed => {
                println!("closed {i}");
                closed.push(i);
                match i {
                    1 => assert!(owner.as_ref().unwrap().query_window()),
                    0 => assert!(peer.as_ref().unwrap().query_window()),
                    2 => {
                        assert_eq!(closed, [1, 3, 0, 2]);
                        assert_eq!(step, 7);
                        success.set(true);
                    }
                    _ => {}
                }
            }
            Changed(s) => assert_eq!(s.index, i),
        }
        Allow
    })
    .unwrap();
    assert!(done.get());
}
