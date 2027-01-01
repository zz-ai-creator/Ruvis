//! Window-thread shell resources. No application code runs inside a Win32 callback.
use super::*;
use std::{cell::RefCell, collections::HashMap, sync::Arc};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::{
    Foundation::POINT,
    UI::Shell::{
        DefSubclassProc, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
        NOTIFYICONDATAW, RemoveWindowSubclass, SetWindowSubclass, Shell_NotifyIconW,
    },
};

/// Command ID, literal label and enabled state. ID zero is a separator.
pub type Items = Arc<[(u32, String, bool)]>;
/// Commands are scoped to one native owner.
pub enum Command {
    /// Track a context menu at the pointer.
    Popup(Items),
    /// Install a 32 by 32 RGBA icon.
    Install(u32, Vec<u8>),
    /// Change the hover text.
    Tip(u32, String),
    /// Replace or clear the right-click menu.
    Context(u32, Option<Items>),
    /// Withdraw a particular icon.
    Remove(u32),
}
/// Native outcomes, delivered asynchronously.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Optional tray ID and optional selection (None for cancellation).
    Closed(Option<u32>, Option<u32>),
    /// Menu could not be opened.
    PopupFailed(Option<u32>),
    /// Installed or restored by Explorer.
    Installed(u32),
    /// Left button released.
    Click(u32),
    /// Shell rejected a request.
    Failed(u32),
    /// Icon was retired.
    Removed(u32),
}
type Post = Arc<dyn Fn(Event) + Send + Sync>;
struct Icon {
    data: NOTIFYICONDATAW,
    items: Option<Items>,
    post: Post,
    taskbar: u32,
}
impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: owns the HICON and registration until withdrawn.
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data);
            DestroyIcon(self.data.hIcon);
        }
    }
}
thread_local! {static ICONS:RefCell<HashMap<HWND,Icon>>=RefCell::new(HashMap::new());}
const CALLBACK: u32 = WM_APP + 0x317;
const SUBCLASS: usize = 0x5256;

const FINISH: u32 = WM_APP + 0x318;
struct Active {
    owner: HWND,
    menu: HMENU,
    items: Items,
    tray: Option<u32>,
    post: Post,
    selection: Option<u32>,
    highlighted: Option<usize>,
}
thread_local! {static ACTIVE:RefCell<Option<Active>>=const{RefCell::new(None)};}
fn retire(hwnd: HWND, tray: Option<u32>, notify: bool) {
    let old = ACTIVE.with_borrow_mut(|a| {
        if a.as_ref()
            .is_some_and(|v| v.owner == hwnd && (tray.is_none() || v.tray == tray))
        {
            a.take()
        } else {
            None
        }
    });
    if let Some(old) = old {
        // SAFETY: the event thread owns the menu. Release the registry borrow
        // before EndMenu, which can synchronously notify the owner.
        unsafe {
            RemoveWindowSubclass(hwnd, Some(menu_proc), SUBCLASS);
            EndMenu();
            DestroyMenu(old.menu);
        }
        if notify {
            (old.post)(Event::Closed(old.tray, old.selection));
        }
    }
}
fn cancel(hwnd: HWND, tray: Option<u32>) {
    retire(hwnd, tray, false)
}
fn dismiss(hwnd: HWND) {
    let active = ACTIVE.with_borrow(|a| a.as_ref().filter(|v| v.owner == hwnd).map(|v| v.menu));
    if let Some(menu) = active {
        // SAFETY: only an active owner can schedule teardown on this UI thread.
        unsafe {
            PostMessageW(hwnd, FINISH, menu as usize, 0);
        }
    }
}
unsafe extern "system" fn menu_proc(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _id: usize,
    _: usize,
) -> isize {
    let handled = std::panic::catch_unwind(|| {
        match msg {
            WM_NCDESTROY => cancel(hwnd, None),
            WM_CANCELMODE | WM_ACTIVATEAPP if msg == WM_CANCELMODE || w == 0 => {
                dismiss(hwnd);
            }
            WM_KEYDOWN if matches!(w, 0x1b | 0x26 | 0x28 | 0x0d) => {
                let action = ACTIVE.with_borrow_mut(|a| {
                    let active = a.as_mut().filter(|v| v.owner == hwnd)?;
                    let count = active.items.len();
                    if w == 0x26 || w == 0x28 {
                        let down = w == 0x28;
                        let start = active
                            .highlighted
                            .unwrap_or(if down { count - 1 } else { 0 });
                        let index = (1..=count)
                            .map(|i| {
                                if down {
                                    (start + i) % count
                                } else {
                                    (start + count - i) % count
                                }
                            })
                            .find(|i| active.items[*i].2 && active.items[*i].0 != 0)?;
                        active.highlighted = Some(index);
                        return Some((active.menu, Some(index)));
                    }
                    if w == 0x0d {
                        active.selection = Some(active.items[active.highlighted?].0);
                    }
                    Some((active.menu, None))
                });
                if let Some((menu, index)) = action {
                    if let Some(index) = index {
                        // SAFETY: the active menu owns this position.
                        unsafe {
                            HiliteMenuItem(hwnd, menu, index as u32, MF_BYPOSITION | MF_HILITE);
                        }
                    } else {
                        dismiss(hwnd);
                    }
                    return true;
                }
            }
            WM_MENUCOMMAND => {
                let matched = ACTIVE.with_borrow_mut(|a| {
                    let Some(active) = a
                        .as_mut()
                        .filter(|v| v.owner == hwnd && v.menu as isize == l)
                    else {
                        return false;
                    };
                    if let Some((id, _, true)) = active.items.get(w)
                        && *id != 0
                    {
                        active.selection = Some(*id);
                    }
                    true
                });
                if matched {
                    dismiss(hwnd);
                }
                return matched;
            }
            WM_UNINITMENUPOPUP => {
                // The selection may be dispatched during teardown. Defer release
                // and identify the menu so a stale completion cannot close a replacement.
                if ACTIVE.with_borrow(|a| {
                    a.as_ref()
                        .is_some_and(|v| v.owner == hwnd && v.menu as usize == w)
                }) {
                    // SAFETY: scalar token only. FINISH never dereferences the supplied value.
                    unsafe {
                        PostMessageW(hwnd, FINISH, w, 0);
                    }
                }
            }
            FINISH => {
                if ACTIVE.with_borrow(|a| {
                    a.as_ref()
                        .is_some_and(|v| v.owner == hwnd && v.menu as usize == w)
                }) {
                    retire(hwnd, None, true);
                }
                return true;
            }
            _ => {}
        }
        false
    })
    .unwrap_or(false);
    if handled {
        return 0;
    }
    // SAFETY: unhandled messages continue on the owner subclass chain.
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}
fn schedule(hwnd: HWND, items: Items, tray: Option<u32>, post: Post) {
    let failed = Event::PopupFailed(tray);
    if ACTIVE.with_borrow(Option::is_some) {
        return post(failed);
    }
    // SAFETY: all handles are owned by this UI thread. TrackPopupMenu returns
    // immediately in modeless mode; the menu remains owned until uninitialization.
    unsafe {
        let mut pt = POINT::default();
        if items.is_empty() || IsWindowEnabled(hwnd) == 0 || GetCursorPos(&mut pt) == 0 {
            return post(failed);
        }
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return post(failed);
        }
        for (id, label, enabled) in items.iter() {
            let flags = if *id == 0 {
                MF_SEPARATOR
            } else if *enabled {
                MF_STRING
            } else {
                MF_STRING | MF_GRAYED
            };
            let text: Vec<u16> = label.replace('&', "&&").encode_utf16().chain([0]).collect();
            if AppendMenuW(menu, flags, *id as usize, text.as_ptr()) == 0 {
                DestroyMenu(menu);
                return post(failed);
            }
        }
        let info = MENUINFO {
            cbSize: size_of::<MENUINFO>() as u32,
            fMask: MIM_STYLE,
            dwStyle: MNS_MODELESS | MNS_NOTIFYBYPOS,
            ..Default::default()
        };
        if SetMenuInfo(menu, &info) == 0
            || SetWindowSubclass(hwnd, Some(menu_proc), SUBCLASS, 0) == 0
        {
            DestroyMenu(menu);
            return post(failed);
        }
        ACTIVE.with_borrow_mut(|a| {
            *a = Some(Active {
                owner: hwnd,
                menu,
                items,
                tray,
                post: post.clone(),
                selection: None,
                highlighted: None,
            })
        });
        SetForegroundWindow(hwnd);
        if TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, std::ptr::null()) == 0 {
            cancel(hwnd, tray);
            post(failed)
        }
    }
}

unsafe extern "system" fn receive(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    id: usize,
    _: usize,
) -> isize {
    // Never hold a registry borrow while posting events or running a nested menu loop.
    let handled = std::panic::catch_unwind(|| {
        if msg == WM_NCDESTROY {
            // SAFETY: comctl32 calls us on the owner thread while HWND is valid.
            unsafe {
                RemoveWindowSubclass(hwnd, Some(receive), id);
            }
            drop(ICONS.with_borrow_mut(|icons| icons.remove(&hwnd)));
            return false;
        }
        let action = ICONS.with_borrow(|icons| {
            let icon = icons.get(&hwnd)?;
            let key = icon.data.uID;
            if msg == CALLBACK && w == key as usize {
                Some((icon.post.clone(), key, icon.items.clone(), None))
            } else if msg != 0 && msg == icon.taskbar {
                Some((icon.post.clone(), key, None, Some(icon.data)))
            } else {
                None
            }
        });
        let Some((post, key, items, restore)) = action else {
            return false;
        };
        if let Some(data) = restore {
            // SAFETY: a value copy of the live registration.
            post(if unsafe { Shell_NotifyIconW(NIM_ADD, &data) } != 0 {
                Event::Installed(key)
            } else {
                Event::Failed(key)
            });
            return false;
        }
        match l as u32 {
            WM_LBUTTONUP => post(Event::Click(key)),
            WM_RBUTTONUP => {
                if let Some(menu) = items {
                    schedule(hwnd, menu, Some(key), post)
                }
            }
            _ => {}
        }
        true
    })
    .unwrap_or(false);
    if handled {
        return 0;
    }
    // SAFETY: unhandled messages are passed to the remaining subclass chain.
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

fn install(hwnd: HWND, key: u32, mut pixels: Vec<u8>, post: Post) -> bool {
    if key == 0 || pixels.len() != 4096 || ICONS.with_borrow(|m| m.contains_key(&hwnd)) {
        return false;
    }
    for p in pixels.chunks_exact_mut(4) {
        p.swap(0, 2);
        let alpha = u16::from(p[3]);
        for c in &mut p[..3] {
            *c = ((u16::from(*c) * alpha + 127) / 255) as u8;
        }
    }
    // SAFETY: exactly 32 scanlines of a one-bit mask and 32-bit color bitmap.
    unsafe {
        let handle = CreateIcon(
            null_mut(),
            32,
            32,
            1,
            32,
            [0u8; 128].as_ptr(),
            pixels.as_ptr(),
        );
        if handle.is_null() {
            return false;
        }
        let data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: key,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: CALLBACK,
            hIcon: handle,
            ..Default::default()
        };
        let taskbar = RegisterWindowMessageW(windows_sys::w!("TaskbarCreated"));
        if SetWindowSubclass(hwnd, Some(receive), SUBCLASS, 0) == 0 {
            DestroyIcon(handle);
            return false;
        }
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
            RemoveWindowSubclass(hwnd, Some(receive), SUBCLASS);
            DestroyIcon(handle);
            return false;
        }
        ICONS.with_borrow_mut(|m| {
            m.insert(
                hwnd,
                Icon {
                    data,
                    items: None,
                    post,
                    taskbar,
                },
            )
        });
    }
    true
}

/// Withdraw owner-bound resources before the event loop stops dispatching.
pub fn detach(window: &impl HasWindowHandle) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(native) = handle.as_raw() else {
        return;
    };
    let hwnd = native.hwnd.get() as HWND;
    cancel(hwnd, None);
    if let Some(icon) = ICONS.with_borrow_mut(|m| m.remove(&hwnd)) {
        // SAFETY: revoke the subclass while the owner is still live.
        unsafe {
            RemoveWindowSubclass(hwnd, Some(receive), SUBCLASS);
        }
        drop(icon);
    }
}

/// Execute on the owner thread. The callback only forwards events to the loop.
pub fn apply(window: &impl HasWindowHandle, cmd: Command, post: Post) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(native) = handle.as_raw() else {
        return;
    };
    let hwnd = native.hwnd.get() as HWND;
    match cmd {
        Command::Popup(items) => schedule(hwnd, items, None, post),
        Command::Install(key, pixels) => post(if install(hwnd, key, pixels, post.clone()) {
            Event::Installed(key)
        } else {
            Event::Failed(key)
        }),
        Command::Context(key, items) => {
            let ok = ICONS.with_borrow_mut(|m| {
                let icon = m.get_mut(&hwnd).filter(|i| i.data.uID == key)?;
                icon.items = items;
                Some(())
            });
            if ok.is_none() {
                post(Event::Failed(key))
            }
        }
        Command::Tip(key, text) => {
            let data = ICONS.with_borrow_mut(|m| {
                let icon = m.get_mut(&hwnd).filter(|i| i.data.uID == key)?;
                let mut tip = [0u16; 128];
                for (i, c) in text.encode_utf16().enumerate() {
                    if i >= 127 || c == 0 {
                        return None;
                    }
                    tip[i] = c;
                }
                icon.data.szTip = tip;
                Some(icon.data)
            });
            // SAFETY: a value copy of the registered icon and tooltip.
            if !data.is_some_and(|d| unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) != 0 }) {
                post(Event::Failed(key))
            }
        }
        Command::Remove(key) => {
            let old = ICONS.with_borrow_mut(|m| {
                if m.get(&hwnd)?.data.uID != key {
                    return None;
                }
                m.remove(&hwnd)
            });
            if let Some(icon) = old {
                cancel(hwnd, Some(key));
                // SAFETY: same callback and ID used at installation.
                unsafe {
                    RemoveWindowSubclass(hwnd, Some(receive), SUBCLASS);
                }
                drop(icon);
            }
            post(Event::Removed(key));
        }
    }
}
