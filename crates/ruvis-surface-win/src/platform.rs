/// First language in the user's display preference list. Independent of
/// number/date formatting and shared by offscreen and windowed text layout.
pub fn ui_language() -> Option<&'static str> {
    use std::sync::OnceLock;
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};

    static TAG: OnceLock<Option<String>> = OnceLock::new();
    TAG.get_or_init(|| {
        let (mut count, mut len) = (0, 0);
        // SAFETY: the null-buffer call only writes the two output lengths.
        let ok = unsafe {
            GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &mut count,
                std::ptr::null_mut(),
                &mut len,
            )
        };
        if ok == 0 || len == 0 {
            return None;
        }
        let mut names = vec![0; len as usize];
        // SAFETY: len is the exact capacity in UTF-16 units. A preferences
        // change that requires more space returns failure.
        let ok = unsafe {
            GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, names.as_mut_ptr(), &mut len)
        };
        if ok == 0 || count == 0 {
            return None;
        }
        let first = names.split(|&c| c == 0).next()?;
        String::from_utf16(first).ok().filter(|s| !s.is_empty())
    })
    .as_deref()
}

#[cfg(feature = "native")]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(feature = "native")]
use std::{io, ptr::null_mut};
#[cfg(feature = "native")]
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{CreateRectRgn, DeleteObject, SetWindowRgn},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::*,
};

/// Physical work area for a monitor containing this desktop point.
#[cfg(feature = "native")]
pub fn monitor_work_area(point: [i32; 2]) -> Option<[i32; 4]> {
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint},
    };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: both calls use value inputs and a correctly sized output record.
    unsafe {
        let m = MonitorFromPoint(
            POINT {
                x: point[0],
                y: point[1],
            },
            MONITOR_DEFAULTTONULL,
        );
        if m.is_null() || GetMonitorInfoW(m, &mut info) == 0 {
            return None;
        }
    }
    let r = info.rcWork;
    Some([r.left, r.top, r.right, r.bottom])
}

/// Current physical pointer position on the input desktop.
#[cfg(feature = "native")]
pub fn cursor_position() -> Option<[i32; 2]> {
    let mut point = windows_sys::Win32::Foundation::POINT::default();
    // SAFETY: point is writable for the duration of the call.
    (unsafe { GetPhysicalCursorPos(&mut point) } != 0).then_some([point.x, point.y])
}

/// Non-client pixels for a normal window, including while minimized.
/// Match winit's WM_GETMINMAXINFO adjustment for undecorated windows.
#[cfg(feature = "native")]
pub fn frame_insets(window: &impl HasWindowHandle, decorated: bool) -> Option<[u32; 2]> {
    use windows_sys::Win32::{
        Foundation::RECT,
        UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
    };
    let RawWindowHandle::Win32(native) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    let hwnd = native.hwnd.get() as _;
    let mut r = RECT::default();
    // SAFETY: the window is borrowed and r is a writable stack rectangle.
    unsafe {
        let mut style = GetWindowLongW(hwnd, GWL_STYLE) as u32 & !(WS_MINIMIZE | WS_MAXIMIZE);
        if !decorated {
            style &= !(WS_CAPTION | WS_SIZEBOX);
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let dpi = GetDpiForWindow(hwnd);
        if dpi == 0
            || AdjustWindowRectExForDpi(&mut r, style, i32::from(!GetMenu(hwnd).is_null()), ex, dpi)
                == 0
        {
            return None;
        }
    }
    Some([r.right.abs_diff(r.left), r.bottom.abs_diff(r.top)])
}

/// Observe the actual extended window style, independent of the requested level.
#[cfg(feature = "native")]
pub fn is_topmost(window: &impl HasWindowHandle) -> Option<bool> {
    let RawWindowHandle::Win32(native) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: the borrowed window remains alive for this synchronous query.
    unsafe {
        use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
        SetLastError(0);
        let style = GetWindowLongW(native.hwnd.get() as _, GWL_EXSTYLE);
        (style != 0 || GetLastError() == 0).then_some(style as u32 & WS_EX_TOPMOST != 0)
    }
}

/// Apply the outer frame in physical desktop coordinates, without activation.
#[cfg(feature = "native")]
pub fn set_frame(
    window: &impl HasWindowHandle,
    position: Option<[i32; 2]>,
    size: Option<[u32; 2]>,
) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(native) = handle.as_raw() else {
        return;
    };
    let mut flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER;
    if size.is_none() {
        flags |= SWP_NOSIZE;
    }
    if position.is_none() {
        flags |= SWP_NOMOVE;
    }
    let [x, y] = position.unwrap_or_default();
    let [w, h] = size.unwrap_or_default();
    if size.is_some() && (w == 0 || h == 0 || w > i32::MAX as u32 || h > i32::MAX as u32) {
        return;
    }
    // SAFETY: handle is borrowed from the live window on its event thread.
    unsafe {
        SetWindowPos(
            native.hwnd.get() as HWND,
            null_mut(),
            x,
            y,
            w as i32,
            h as i32,
            flags,
        );
    }
}

/// Native client surface. HWND is a raw pointer, keeping the owner thread-affine.
#[cfg(feature = "native")]
pub struct Child {
    raw: HWND,
    parent: HWND,
}
#[cfg(feature = "native")]
impl Child {
    /// Create a hidden child on the thread owning the supplied parent.
    pub fn new(owner: &impl HasWindowHandle) -> io::Result<Self> {
        let RawWindowHandle::Win32(handle) = owner
            .window_handle()
            .map_err(|_| io::ErrorKind::InvalidInput)?
            .as_raw()
        else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        let parent = handle.hwnd.get() as HWND;
        // SAFETY: the owner supplies a live Win32 handle and we require the same
        // event thread. The system class needs neither instance nor class registration.
        unsafe {
            if GetWindowThreadProcessId(parent, null_mut()) != GetCurrentThreadId() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let style = GetWindowLongW(parent, GWL_STYLE);
            if style as u32 & WS_CLIPCHILDREN == 0 {
                SetWindowLongW(parent, GWL_STYLE, style | WS_CLIPCHILDREN as i32);
                if GetWindowLongW(parent, GWL_STYLE) as u32 & WS_CLIPCHILDREN == 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            let raw = CreateWindowExW(
                WS_EX_NOACTIVATE,
                windows_sys::core::w!("STATIC"),
                std::ptr::null(),
                WS_CHILD | WS_CLIPSIBLINGS | WS_DISABLED,
                0,
                0,
                1,
                1,
                parent,
                null_mut(),
                null_mut(),
                std::ptr::null(),
            );
            if raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Self { raw, parent })
        }
    }
    /// Opaque child identifier for external presentation.
    pub fn hwnd(&self) -> isize {
        self.raw as isize
    }
    /// Query the actual parent instead of relying on foreground-window state.
    pub fn parent(&self) -> isize {
        // SAFETY: GetParent accepts an HWND and returns null for an invalid handle.
        unsafe { GetParent(self.raw) as isize }
    }
    /// Hide while retaining the presentation target.
    pub fn hide(&self) {
        // SAFETY: only operate while still attached to the original host.
        unsafe {
            if self.parent() == self.parent as isize {
                ShowWindow(self.raw, SW_HIDE);
            }
        }
    }
    /// Place the entire client buffer and clip it with a child-local region.
    pub fn place(&self, [x, y, w, h]: [i32; 4], [l, t, r, b]: [i32; 4]) -> io::Result<()> {
        if self.parent() != self.parent as isize
            || l < 0
            || t < 0
            || r > w
            || b > h
            || l >= r
            || t >= b
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: the child is owned here. On success SetWindowRgn takes ownership
        // of the region. A failed transfer leaves it with the caller.
        unsafe {
            let region = CreateRectRgn(l, t, r, b);
            if region.is_null() {
                return Err(io::Error::last_os_error());
            }
            if SetWindowRgn(self.raw, region, 0) == 0 {
                let e = io::Error::last_os_error();
                DeleteObject(region);
                return Err(e);
            }
            if SetWindowPos(
                self.raw,
                HWND_TOP,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOCOPYBITS,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
}
#[cfg(feature = "native")]
impl Drop for Child {
    fn drop(&mut self) {
        // SAFETY: the child is never moved off the creating event thread.
        unsafe {
            if self.parent() == self.parent as isize {
                DestroyWindow(self.raw);
            }
        }
    }
}

#[cfg(all(test, feature = "native"))]
mod tests {
    use super::*;
    use raw_window_handle::{HandleError, Win32WindowHandle, WindowHandle};
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{GetRgnBox, GetWindowRgn},
    };
    struct Owner(HWND);
    impl HasWindowHandle for Owner {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            // SAFETY: the parent is live for the lifetime of its owner.
            Ok(unsafe {
                WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(
                    std::num::NonZeroIsize::new(self.0 as isize).unwrap(),
                )))
            })
        }
    }
    impl Drop for Owner {
        fn drop(&mut self) {
            // SAFETY: this test creates and destroys its window on the same thread.
            unsafe {
                DestroyWindow(self.0);
            }
        }
    }
    #[test]
    fn actual_parent_client_region_and_destruction() {
        // SAFETY: the system class requires no user data. All HWNDs and GDI
        // regions belong to this test and are queried on the creating thread.
        unsafe {
            let owner = Owner(CreateWindowExW(
                0,
                windows_sys::core::w!("Static"),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                400,
                300,
                null_mut(),
                null_mut(),
                null_mut(),
                std::ptr::null(),
            ));
            assert!(!owner.0.is_null());
            let child = Child::new(&owner).unwrap();
            let hwnd = child.raw;
            assert_eq!(GetParent(hwnd), owner.0);
            assert_ne!(GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CHILD, 0);
            child.place([-20, 5, 180, 140], [20, 0, 160, 120]).unwrap();
            let mut rect: RECT = std::mem::zeroed();
            assert_ne!(GetClientRect(hwnd, &mut rect), 0);
            assert_eq!((rect.right, rect.bottom), (180, 140));
            let region = CreateRectRgn(0, 0, 0, 0);
            assert_ne!(GetWindowRgn(hwnd, region), 0);
            assert_ne!(GetRgnBox(region, &mut rect), 0);
            assert_eq!(
                [rect.left, rect.top, rect.right, rect.bottom],
                [20, 0, 160, 120]
            );
            DeleteObject(region);
            child.hide();
            assert_eq!(GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE, 0);
            drop(child);
            assert_eq!(IsWindow(hwnd), 0);
            assert_ne!(IsWindow(owner.0), 0);
        }
    }
}

/// Read the system setting for client-area animations.
#[cfg(feature = "native")]
pub fn prefers_reduced_motion() -> bool {
    let mut enabled = 1i32;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the supplied pointer.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        )
    };
    ok != 0 && enabled == 0
}

/// Current system double-click time and full rectangle dimensions in pixels.
#[cfg(feature = "native")]
pub fn double_click_metrics() -> (u32, [u32; 2]) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
    // SAFETY: All three queries take only scalar inputs and return values by copy.
    unsafe {
        (
            GetDoubleClickTime(),
            [
                GetSystemMetrics(SM_CXDOUBLECLK).max(0) as u32,
                GetSystemMetrics(SM_CYDOUBLECLK).max(0) as u32,
            ],
        )
    }
}

#[cfg(feature = "native")]
static ENV_REV: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
/// Generation shared by all window observers.
#[cfg(feature = "native")]
pub fn environment_revision() -> usize {
    ENV_REV.load(std::sync::atomic::Ordering::Relaxed)
}

/// Monitor broadcasts on the owning thread without storing a pointer to Rust state.
#[cfg(feature = "native")]
pub fn watch_environment(window: &impl HasWindowHandle) -> bool {
    use windows_sys::Win32::{
        Graphics::Gdi::InvalidateRect,
        UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
    };
    unsafe extern "system" fn receive(
        hwnd: HWND,
        msg: u32,
        w: usize,
        l: isize,
        id: usize,
        _: usize,
    ) -> isize {
        // SAFETY: comctl32 supplies live parameters on the window thread.
        unsafe {
            match msg {
                WM_NCDESTROY => {
                    RemoveWindowSubclass(hwnd, Some(receive), id);
                }
                WM_THEMECHANGED
                | WM_SETTINGCHANGE
                | WM_SYSCOLORCHANGE
                | WM_DEVICECHANGE
                | WM_INPUT_DEVICE_CHANGE => {
                    ENV_REV.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                _ => {}
            }
            DefSubclassProc(hwnd, msg, w, l)
        }
    }
    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(h) = handle.as_raw() else {
        return false;
    };
    // SAFETY: callback has static lifetime and stores no reference to the window.
    unsafe { SetWindowSubclass(h.hwnd.get() as HWND, Some(receive), 1, 0) != 0 }
}

/// High contrast, system RGB values, and optional mouse/touch pair.
#[cfg(feature = "native")]
pub fn environment() -> (Option<bool>, [u32; 9], Option<[bool; 2]>) {
    use windows_sys::Win32::{
        Graphics::Gdi::*,
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Input::{GetRawInputDeviceList, RAWINPUTDEVICELIST, RIM_TYPEMOUSE},
        },
    };
    let mut hc = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: SPI writes the sized local structure. We never dereference the scheme name.
    let active = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            (&mut hc as *mut HIGHCONTRASTW).cast(),
            0,
        ) != 0
    }
    .then_some(hc.dwFlags & HCF_HIGHCONTRASTON != 0);
    let colors = [
        COLOR_WINDOW,
        COLOR_WINDOWTEXT,
        COLOR_BTNFACE,
        COLOR_BTNTEXT,
        COLOR_WINDOWFRAME,
        COLOR_HIGHLIGHT,
        COLOR_HIGHLIGHTTEXT,
        COLOR_GRAYTEXT,
        COLOR_HOTLIGHT,
    ]
    .map(|i| {
        // SAFETY: valid constant color index.
        let [r, g, b, _] = unsafe { GetSysColor(i) }.to_le_bytes();
        u32::from_be_bytes([0, r, g, b])
    });
    let pointers = (|| {
        // SAFETY: query count first. A hotplug race returns an error instead of writing past capacity.
        unsafe {
            let d = GetSystemMetrics(SM_DIGITIZER) as u32;
            let touch = d & NID_READY != 0 && d & (NID_INTEGRATED_TOUCH | NID_EXTERNAL_TOUCH) != 0;
            let mut count = 0;
            let stride = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
            if GetRawInputDeviceList(null_mut(), &mut count, stride) != 0
                || GetSystemMetrics(SM_REMOTESESSION) != 0
            {
                return None;
            }
            let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
            let n = GetRawInputDeviceList(list.as_mut_ptr(), &mut count, stride);
            let mouse = list
                .get(..n as usize)?
                .iter()
                .any(|v| v.dwType == RIM_TYPEMOUSE);
            if !mouse && d & (NID_INTEGRATED_PEN | NID_EXTERNAL_PEN) != 0 {
                return None;
            }
            Some([mouse, touch])
        }
    })();
    (active, colors, pointers)
}

#[cfg(all(test, feature = "native"))]
#[test]
fn environment_broadcasts_reach_window() {
    use raw_window_handle::{Win32WindowHandle, WindowHandle};
    use std::num::NonZeroIsize;
    // SAFETY: this thread owns the hidden static window and all message sends are synchronous.
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            windows_sys::core::w!("STATIC"),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            10,
            10,
            null_mut(),
            null_mut(),
            null_mut(),
            std::ptr::null(),
        );
        let raw = Win32WindowHandle::new(NonZeroIsize::new(hwnd as isize).unwrap());
        {
            let window = WindowHandle::borrow_raw(RawWindowHandle::Win32(raw));
            assert!(watch_environment(&window));
            for msg in [WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_DEVICECHANGE] {
                let rev = environment_revision();
                SendMessageW(hwnd, msg, 0, 0);
                assert_ne!(environment_revision(), rev);
            }
        }
        assert_ne!(DestroyWindow(hwnd), 0);
    }
}

/// Retains the owner while an asynchronous dialog is active.
#[cfg(feature = "native")]
pub struct PickerOwner<W> {
    _window: std::sync::Arc<W>,
    hwnd: isize,
}
#[cfg(feature = "native")]
impl<W: HasWindowHandle> PickerOwner<W> {
    /// Obtain the window handle on its event thread.
    pub fn new(owner: std::sync::Arc<W>) -> io::Result<Self> {
        let RawWindowHandle::Win32(h) = owner
            .window_handle()
            .map_err(|_| io::ErrorKind::NotConnected)?
            .as_raw()
        else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        Ok(Self {
            hwnd: h.hwnd.get(),
            _window: owner,
        })
    }
    /// Run the modal dialog on a dedicated worker with its owner retained.
    pub fn pick_files(
        self,
        extensions: &[String],
        multiple: bool,
    ) -> io::Result<Option<Vec<std::path::PathBuf>>> {
        use windows_sys::Win32::UI::Controls::Dialogs::*;
        let filter = file_filter(extensions)?;
        let mut buf = vec![0u16; 65536];
        let mut ofn = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: self.hwnd as HWND,
            lpstrFilter: filter.as_ptr(),
            nFilterIndex: 1,
            lpstrFile: buf.as_mut_ptr(),
            nMaxFile: buf.len() as u32,
            Flags: OFN_EXPLORER
                | OFN_DONTADDTORECENT
                | OFN_FILEMUSTEXIST
                | OFN_PATHMUSTEXIST
                | OFN_NOCHANGEDIR
                | if multiple { OFN_ALLOWMULTISELECT } else { 0 },
            ..Default::default()
        };
        // SAFETY: all buffers and owner are alive until the modal call returns.
        unsafe {
            if GetOpenFileNameW(&mut ofn) == 0 {
                let code = CommDlgExtendedError();
                return if code == 0 {
                    Ok(None)
                } else {
                    Err(io::Error::other(format!("file dialog error {code:#x}")))
                };
            }
        }
        selected_files(&buf, multiple).map(Some)
    }
}
#[cfg(feature = "native")]
fn file_filter(ext: &[String]) -> io::Result<Vec<u16>> {
    if ext.len() > 256
        || ext.iter().any(|e| {
            !e.starts_with('.')
                || e.len() < 2
                || e.len() > 128
                || e.chars()
                    .any(|c| c.is_control() || r#"\/:*?"<>|;"#.contains(c))
        })
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut filter = String::new();
    if !ext.is_empty() {
        let patterns = ext
            .iter()
            .map(|e| format!("*{e}"))
            .collect::<Vec<_>>()
            .join(";");
        filter.push_str(&format!("{patterns}\0{patterns}\0"));
    }
    filter.push_str("*.*\0*.*\0\0");
    Ok(filter.encode_utf16().collect())
}

#[cfg(feature = "native")]
fn selected_files(buf: &[u16], multiple: bool) -> io::Result<Vec<std::path::PathBuf>> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
    let mut paths = buf
        .split(|&v| v == 0)
        .take_while(|s| !s.is_empty())
        .map(|s| PathBuf::from(OsString::from_wide(s)));
    let first = paths.next().ok_or(io::ErrorKind::InvalidData)?;
    let mut out = Vec::new();
    for name in paths {
        if !multiple || name.file_name() != Some(name.as_os_str()) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        out.push(first.join(name));
    }
    if out.is_empty() {
        out.push(first);
    }
    Ok(out)
}

#[cfg(all(test, feature = "native"))]
#[test]
fn picker_filter_and_unicode_selection() {
    assert!(file_filter(&[".txt\0*.exe".into()]).is_err());
    assert!(file_filter(&[".a;*.b".into()]).is_err());
    assert!(
        file_filter(&[".txt".into(), ".tar.gz".into()])
            .unwrap()
            .ends_with(&[0, 0])
    );
    let data: Vec<_> = "D:\\例\0a.txt\0文.txt\0\0".encode_utf16().collect();
    assert!(selected_files(&data, false).is_err());
    assert_eq!(
        selected_files(&data, true).unwrap(),
        [
            std::path::PathBuf::from(r"D:\例\a.txt"),
            std::path::PathBuf::from(r"D:\例\文.txt")
        ]
    );
    let single: Vec<_> = "D:\\a.txt\0\0".encode_utf16().collect();
    assert_eq!(
        selected_files(&single, true).unwrap(),
        [std::path::PathBuf::from(r"D:\a.txt")]
    );
}

#[cfg(feature = "native")]
#[path = "shell.rs"]
pub mod shell;
