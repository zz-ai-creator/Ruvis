use std::boxed::Box;
/// Primary pointing device accuracy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerPrecision {
    /// No pointing device.
    None,
    /// Touch-like input.
    Coarse,
    /// Precision pointing.
    Fine,
}
/// Device capabilities independent of the latest event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointerCapabilities {
    /// Unknown when the primary device cannot be established.
    pub primary: Option<PointerPrecision>,
    /// Primary device hover capability.
    pub hover: Option<bool>,
    /// Any coarse pointer.
    pub any_coarse: bool,
    /// Any fine pointer.
    pub any_fine: bool,
    /// Any hovering pointer.
    pub any_hover: bool,
}
/// System colors in 0xRRGGBB order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemPalette {
    /// Window background.
    pub canvas: u32,
    /// Window foreground.
    pub canvas_text: u32,
    /// Button surface.
    pub button_face: u32,
    /// Button label.
    pub button_text: u32,
    /// Frame color.
    pub button_border: u32,
    /// Selected background.
    pub highlight: u32,
    /// Selected foreground.
    pub highlight_text: u32,
    /// Disabled text.
    pub gray_text: u32,
    /// Link text.
    pub link_text: u32,
    /// Input background.
    pub field: u32,
    /// Input text.
    pub field_text: u32,
}
/// Unknown values must not be interpreted as false.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct SystemEnvironment {
    /// Whether the platform forces system colors.
    pub forced_colors: Option<bool>,
    /// Current colors, even outside forced mode.
    pub palette: Option<SystemPalette>,
    /// Attached devices.
    pub pointers: Option<PointerCapabilities>,
}
/// Read Windows desktop settings when available.
pub fn system_environment() -> SystemEnvironment {
    #[cfg(all(windows, feature = "window"))]
    {
        let (
            forced_colors,
            [
                canvas,
                canvas_text,
                button_face,
                button_text,
                button_border,
                highlight,
                highlight_text,
                gray_text,
                link_text,
            ],
            devices,
        ) = ruvis_surface_win::environment();
        let palette = Some(SystemPalette {
            canvas,
            canvas_text,
            button_face,
            button_text,
            button_border,
            highlight,
            highlight_text,
            gray_text,
            link_text,
            field: canvas,
            field_text: canvas_text,
        });
        let pointers = devices.map(|[mouse, touch]| PointerCapabilities {
            primary: match (mouse, touch) {
                (true, true) => None,
                (true, false) => Some(PointerPrecision::Fine),
                (false, true) => Some(PointerPrecision::Coarse),
                _ => Some(PointerPrecision::None),
            },
            hover: (!(touch && mouse)).then_some(mouse),
            any_coarse: touch,
            any_fine: mouse,
            any_hover: mouse,
        });
        SystemEnvironment {
            forced_colors,
            palette,
            pointers,
        }
    }
    #[cfg(not(all(windows, feature = "window")))]
    SystemEnvironment::default()
}
#[derive(Default)]
pub(super) struct State {
    value: SystemEnvironment,
    listener: Option<Box<dyn FnMut(SystemEnvironment)>>,
    #[cfg(all(windows, feature = "window"))]
    generation: usize,
}
impl super::Scene {
    /// Last published snapshot. Offscreen hosts may inject their own.
    pub fn system_environment(&self) -> SystemEnvironment {
        self.environment.value
    }
    /// Notify only on change. The host resolves media and colors.
    pub fn set_system_environment(&mut self, value: SystemEnvironment) -> bool {
        if self.environment.value == value {
            return false;
        }
        self.environment.value = value;
        if let Some(f) = &mut self.environment.listener {
            f(value);
        }
        true
    }
    /// Replace the environment change listener.
    pub fn on_system_environment(&mut self, f: impl FnMut(SystemEnvironment) + 'static) {
        self.environment.listener = Some(Box::new(f));
    }
    /// Stop listening for environment changes.
    pub fn clear_system_environment(&mut self) {
        self.environment.listener = None;
    }
    #[cfg(all(windows, feature = "window"))]
    pub(crate) fn refresh_environment(&mut self, force: bool) {
        let generation = ruvis_surface_win::environment_revision();
        if force || generation != self.environment.generation {
            self.environment.generation = generation;
            self.set_system_environment(system_environment());
        }
    }
}
