//! The event thread owns each child. Only the numeric identifier crosses threads.
#![cfg(windows)]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{io, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{CreateRectRgn, DeleteObject, SetWindowRgn},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::*,
};

/// Native client surface. HWND is a raw pointer, keeping the owner thread-affine.
pub struct Child {
    raw: HWND,
    parent: HWND,
}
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

#[cfg(test)]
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
