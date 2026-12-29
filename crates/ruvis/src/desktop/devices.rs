use super::*;
use crate::ui::{Cursor, Transfer};
#[cfg(all(feature = "clipboard", windows))]
mod win_clipboard;
#[cfg(all(feature = "clipboard", not(windows)))]
pub use system::SystemClipboard;
#[cfg(all(feature = "clipboard", windows))]
pub use win_clipboard::SystemClipboard;
#[cfg(all(feature = "clipboard", not(windows)))]
mod system {
    use super::*;
    use crate::ui::Clipboard;
    /// A persistent native clipboard. Keep alive for the lifetime of the window on Linux.
    /// Private formats need a host adapter on this platform.
    pub struct SystemClipboard(arboard::Clipboard);
    impl SystemClipboard {
        /// Open the current desktop clipboard.
        pub fn open() -> Result<Self, String> {
            arboard::Clipboard::new()
                .map(Self)
                .map_err(|e| e.to_string())
        }
    }
    impl Clipboard for SystemClipboard {
        fn write(&mut self, data: Transfer) -> Result<(), String> {
            data.validate()
                .map_err(|_| String::from("invalid clipboard data"))?;
            match data {
                Transfer::Text(t) => self.0.set_text(t),
                #[cfg(not(feature = "clipboard-image"))]
                Transfer::Image(..) => return Err("image clipboard support disabled".into()),
                #[cfg(feature = "clipboard-image")]
                Transfer::Image(w, h, b) => self.0.set_image(arboard::ImageData {
                    width: w as usize,
                    height: h as usize,
                    bytes: std::borrow::Cow::Borrowed(&b),
                }),
                #[cfg(not(feature = "clipboard-files"))]
                Transfer::Files(..) => return Err("file clipboard support disabled".into()),
                #[cfg(feature = "clipboard-files")]
                Transfer::Files(paths) => self.0.set().file_list(&paths),
                Transfer::Custom(..) => return Err("unsupported native clipboard format".into()),
            }
            .map_err(|e| e.to_string())
        }
        fn read(&mut self, f: &str) -> Result<Transfer, String> {
            match f {
                "text/plain" => self.0.get_text().map(Transfer::Text),
                #[cfg(not(feature = "clipboard-image"))]
                "image/rgba8" => return Err("image clipboard support disabled".into()),
                #[cfg(feature = "clipboard-image")]
                "image/rgba8" => self.0.get_image().map(|d| {
                    Transfer::Image(d.width as u32, d.height as u32, d.bytes.into_owned().into())
                }),
                #[cfg(not(feature = "clipboard-files"))]
                "application/x-file-list" => return Err("file clipboard support disabled".into()),
                #[cfg(feature = "clipboard-files")]
                "application/x-file-list" => self.0.get().file_list().map(Transfer::Files),
                _ => return Err("unsupported native clipboard format".into()),
            }
            .map_err(|e| e.to_string())
        }
    }
}
impl<F: FnMut(&Scene, &Stats, &Wake), G: FnMut(&mut Scene, Handle)> Host<F, G> {
    pub(super) fn update_cursor(&mut self, e: &ActiveEventLoop) {
        use winit::window::{CursorIcon as Icon, CustomCursor};
        let Some(w) = self.window.as_ref() else {
            return;
        };
        let mut c = self.scene.cursor();
        if let Some(Transfer::Image(x, y, bytes)) =
            self.scene.drag_offer().and_then(|o| o.preview.as_deref())
            && *x <= 256
            && *y <= 256
        {
            c = Cursor::Custom {
                width: *x as u16,
                height: *y as u16,
                rgba: bytes.clone(),
                hotspot: [0, 0],
            };
        }
        if self.last_cursor.as_ref() == Some(&c) {
            return;
        }
        self.last_cursor = Some(c.clone());
        w.set_cursor_visible(c != Cursor::Hidden);
        let icon = match c {
            Cursor::Hidden => return,
            Cursor::Default => Icon::Default,
            Cursor::Text => Icon::Text,
            Cursor::Pointer => Icon::Pointer,
            Cursor::Grab => Icon::Grab,
            Cursor::Grabbing => Icon::Grabbing,
            Cursor::Move => Icon::Move,
            Cursor::Horizontal => Icon::EwResize,
            Cursor::Vertical => Icon::NsResize,
            Cursor::Forbidden => Icon::NotAllowed,
            Cursor::Crosshair => Icon::Crosshair,
            Cursor::Custom {
                width,
                height,
                rgba,
                hotspot: [x, y],
            } => {
                if let Ok(src) = CustomCursor::from_rgba(rgba.to_vec(), width, height, x, y) {
                    w.set_cursor(e.create_custom_cursor(src));
                    return;
                }
                Icon::Default
            }
        };
        w.set_cursor(icon)
    }
}

#[cfg(feature = "clipboard")]
impl crate::ui::Clipboard for Option<SystemClipboard> {
    fn write(&mut self, data: Transfer) -> Result<(), String> {
        if self.is_none() {
            *self = Some(SystemClipboard::open()?);
        }
        self.as_mut().unwrap().write(data)
    }
    fn read(&mut self, format: &str) -> Result<Transfer, String> {
        if self.is_none() {
            *self = Some(SystemClipboard::open()?);
        }
        self.as_mut().unwrap().read(format)
    }
}
