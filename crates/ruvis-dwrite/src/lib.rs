//! DirectWrite mask generation for file-backed font faces.
#![cfg(windows)]
use std::{mem::ManuallyDrop, path::Path};
use windows::{
    Win32::Graphics::DirectWrite::*,
    core::{HSTRING, Interface},
};

/// Installed font preferences reported by Windows, in priority order.
#[derive(Default)]
pub struct SystemFamilies {
    /// Message font followed by the language-specific UI family.
    pub ui: Vec<String>,
    /// Language-specific modern document family.
    pub sans: Option<String>,
}

fn message_family() -> Option<String> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let mut metrics = NONCLIENTMETRICSW {
        cbSize: std::mem::size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    // SAFETY: Both sizes describe the initialized writable metrics structure.
    unsafe {
        SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            Some(std::ptr::from_mut(&mut metrics).cast()),
            Default::default(),
        )
        .ok()?;
    }
    let name = &metrics.lfMessageFont.lfFaceName;
    let end = name.iter().position(|&u| u == 0).unwrap_or(name.len());
    String::from_utf16(&name[..end])
        .ok()
        .filter(|s| !s.is_empty())
}

fn language_fonts() -> Option<windows::Globalization::Fonts::LanguageFontGroup> {
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut buf = [0u16; 85];
    // SAFETY: The default sort identifier is zero. The slice bounds the output.
    let len = unsafe { LCIDToLocaleName(u32::from(GetUserDefaultUILanguage()), Some(&mut buf), 0) };
    if len <= 1 {
        return None;
    }
    let locale = HSTRING::from_wide(&buf[..len as usize - 1]);
    windows::Globalization::Fonts::LanguageFontGroup::CreateLanguageFontGroup(&locale).ok()
}

/// Resolve the process font preferences once, without retaining apartment-bound objects.
pub fn system_families() -> &'static SystemFamilies {
    static FAMILIES: std::sync::OnceLock<SystemFamilies> = std::sync::OnceLock::new();
    FAMILIES.get_or_init(|| {
        let mut ui: Vec<_> = message_family().into_iter().collect();
        let mut sans = None;
        if let Some(group) = language_fonts() {
            let family =
                |font: windows::core::Result<windows::Globalization::Fonts::LanguageFont>| {
                    font.ok()?
                        .FontFamily()
                        .ok()
                        .map(|s| s.to_string())
                        .filter(|s| !s.is_empty())
                };
            ui.extend(family(group.UITextFont()));
            ui.dedup();
            sans = family(group.ModernDocumentFont());
        }
        SystemFamilies { ui, sans }
    })
}

/// Default document family for the Windows UI language.
pub fn default_family() -> &'static str {
    system_families().sans.as_deref().unwrap_or("sans-serif")
}

/// A shared system factory with display rendering parameters.
pub struct Rasterizer(IDWriteFactory, IDWriteRenderingParams);
/// One face from a font file or collection.
pub struct Face(IDWriteFontFace);
/// Interleaved RGB stripe coverage relative to a glyph origin.
pub struct Mask {
    pub left: i32,
    pub top: i32,
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}
impl Rasterizer {
    pub fn new() -> Option<Self> {
        // SAFETY: the requested interface owns the reference returned by DirectWrite.
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
            let params = factory.CreateRenderingParams().ok()?;
            Some(Self(factory, params))
        }
    }
    /// Resolve a missing static weight using the system family and style.
    pub fn matching_weight(&self, family: &str, weight: u16, italic: bool) -> Option<u16> {
        let name = HSTRING::from(family);
        // SAFETY: all COM interfaces and out parameters remain live through each call.
        unsafe {
            let mut collection = None;
            self.0
                .GetSystemFontCollection(&mut collection, false)
                .ok()?;
            let collection = collection?;
            let mut index = 0;
            let mut found = Default::default();
            collection
                .FindFamilyName(&name, &mut index, &mut found)
                .ok()?;
            if !found.as_bool() {
                return None;
            }
            let style = if italic {
                DWRITE_FONT_STYLE_ITALIC
            } else {
                DWRITE_FONT_STYLE_NORMAL
            };
            let font = collection
                .GetFontFamily(index)
                .ok()?
                .GetFirstMatchingFont(
                    DWRITE_FONT_WEIGHT(i32::from(weight)),
                    DWRITE_FONT_STRETCH_NORMAL,
                    style,
                )
                .ok()?;
            if font.GetSimulations() != DWRITE_FONT_SIMULATIONS_NONE {
                return None;
            }
            u16::try_from(font.GetWeight().0).ok()
        }
    }
    pub fn face(&self, path: &Path, index: u32) -> Option<Face> {
        let path = HSTRING::from(path.as_os_str());
        // SAFETY: the filename and output parameters outlive the synchronous calls.
        unsafe {
            let file = self.0.CreateFontFileReference(&path, None).ok()?;
            let mut supported = Default::default();
            let mut file_type = Default::default();
            let mut kind = Default::default();
            let mut count = 0;
            file.Analyze(&mut supported, &mut file_type, Some(&mut kind), &mut count)
                .ok()?;
            if !supported.as_bool() || index >= count {
                return None;
            }
            let face = self
                .0
                .CreateFontFace(kind, &[Some(file)], index, DWRITE_FONT_SIMULATIONS_NONE)
                .ok()?;
            if face
                .cast::<IDWriteFontFace2>()
                .is_ok_and(|f| f.IsColorFont().as_bool())
            {
                return None;
            }
            Some(Face(face))
        }
    }
    pub fn mask(&self, face: &Face, id: u16, size: f32, x: f32) -> Option<Mask> {
        self.mask_with_mode(face, id, size, x, false)
    }
    /// Match integer-grid fonts at their monochrome strike sizes, including
    /// outline glyphs sharing a run with embedded bitmaps.
    pub fn mask_with_mode(
        &self,
        face: &Face,
        id: u16,
        size: f32,
        x: f32,
        mono: bool,
    ) -> Option<Mask> {
        if !size.is_finite() || size <= 0. || !x.is_finite() {
            return None;
        }
        // SAFETY: one glyph index and an owned COM reference stay alive throughout
        // analysis. The raw run has no destructor, so release its clone exactly once.
        unsafe {
            if id >= face.0.GetGlyphCount() {
                return None;
            }
            let mode = face
                .0
                .GetRecommendedRenderingMode(size, 1., DWRITE_MEASURING_MODE_NATURAL, &self.1)
                .ok()?;
            // Outline mode has no alpha texture. Keep large glyphs on the
            // bitmap path with symmetric horizontal and vertical smoothing.
            let mode = if mono {
                DWRITE_RENDERING_MODE_ALIASED
            } else if mode == DWRITE_RENDERING_MODE_OUTLINE {
                DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC
            } else {
                mode
            };
            let mut run = DWRITE_GLYPH_RUN {
                fontFace: ManuallyDrop::new(Some(face.0.clone())),
                fontEmSize: size,
                glyphCount: 1,
                glyphIndices: &id,
                ..Default::default()
            };
            let result = self.0.CreateGlyphRunAnalysis(
                &run,
                1.,
                None,
                mode,
                DWRITE_MEASURING_MODE_NATURAL,
                x,
                0.,
            );
            ManuallyDrop::drop(&mut run.fontFace);
            let analysis = result.ok()?;
            let texture = if mono {
                DWRITE_TEXTURE_ALIASED_1x1
            } else {
                DWRITE_TEXTURE_CLEARTYPE_3x1
            };
            let r = analysis.GetAlphaTextureBounds(texture).ok()?;
            let width = usize::try_from(r.right.checked_sub(r.left)?).ok()?;
            let height = usize::try_from(r.bottom.checked_sub(r.top)?).ok()?;
            let len = width.checked_mul(height)?.checked_mul(3)?;
            if len > 16 * 1024 * 1024 {
                return None;
            }
            let mut pixels = vec![0; if mono { len / 3 } else { len }];
            if len != 0 {
                analysis.CreateAlphaTexture(texture, &r, &mut pixels).ok()?;
            }
            if mono {
                pixels = pixels.into_iter().flat_map(|v| [v; 3]).collect();
            }
            Some(Mask {
                left: r.left,
                top: r.top,
                width,
                height,
                pixels,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_outline_glyphs_still_produce_coverage() {
        let rasterizer = Rasterizer::new().unwrap();
        let root = std::env::var_os("WINDIR").unwrap();
        let face = rasterizer
            .face(&Path::new(&root).join("Fonts/segoeui.ttf"), 0)
            .unwrap();
        let mut glyph = 0;
        // SAFETY: both single-element buffers live through the lookup.
        unsafe {
            face.0
                .GetGlyphIndices(&u32::from('D'), 1, &mut glyph)
                .unwrap();
        }
        assert_ne!(glyph, 0);
        let mono = rasterizer
            .mask_with_mode(&face, glyph, 13., 0., true)
            .unwrap();
        assert_eq!(mono.pixels.len(), mono.width * mono.height * 3);
        assert!(mono.pixels.contains(&255));
        assert!(
            mono.pixels
                .chunks_exact(3)
                .all(|p| p == [0; 3] || p == [255; 3])
        );
        for size in [68., 136., 256.] {
            let mask = rasterizer.mask(&face, glyph, size, 0.25).unwrap();
            assert_eq!(mask.pixels.len(), mask.width * mask.height * 3);
            assert!(mask.pixels.iter().any(|&v| v > 0 && v < 255));
        }
    }
}
