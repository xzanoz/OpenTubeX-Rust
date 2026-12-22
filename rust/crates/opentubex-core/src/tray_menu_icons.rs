//! Port of `src/main/trayMenuIcons.js`.
//!
//! Caller boundary: Electron's `nativeImage`, the generated glyph data
//! (`trayMenuIcons.json`), base64 decoding, and PNG encoding stay with
//! the caller. This module owns the pack selection, the cache key, the
//! bitmap tint, the representation scale factors, and the cache itself,
//! generic over the caller's image type. The JavaScript cache is
//! module-global; here the caller owns the cache instance. A name the
//! glyph data does not have throws in the JavaScript; the builder
//! closure decides that case here.

use std::collections::HashMap;

/// The icon pack actually used: only `remix` selects the Remix glyphs,
/// everything else falls back to Material.
pub fn selected_pack(pack: &str) -> &'static str {
    if pack == "remix" {
        "remix"
    } else {
        "material"
    }
}

/// The cache key for an icon: the selected pack and the name.
pub fn tray_menu_icon_key(name: &str, pack: &str) -> String {
    format!("{}:{name}", selected_pack(pack))
}

/// Tints a premultiplied-alpha RGBA bitmap in place, four bytes per
/// pixel. Linux tray menus follow the desktop's theme independently of
/// the app, so mid-gray keeps contrast on both backgrounds; macOS uses
/// template images, which only need black with the alpha kept.
pub fn tint_tray_bitmap(bitmap: &mut [u8], is_darwin: bool) {
    for pixel in bitmap.chunks_exact_mut(4) {
        let color = if is_darwin {
            0
        } else {
            (f64::from(pixel[3]) * 128.0 / 255.0).round() as u8
        };
        pixel[0] = color;
        pixel[1] = color;
        pixel[2] = color;
    }
}

/// The scale factor of the representation at `index`: the glyph data
/// lists one PNG per scale, starting at 1x.
pub fn tray_representation_scale_factor(index: usize) -> usize {
    index + 1
}

/// Whether the built image is marked as a macOS template image.
pub fn is_template_image(is_darwin: bool) -> bool {
    is_darwin
}

/// The built tray menu icons, by [`tray_menu_icon_key`].
#[derive(Debug, Default)]
pub struct TrayMenuIconCache<T> {
    icons: HashMap<String, T>,
}

impl<T> TrayMenuIconCache<T> {
    pub fn new() -> Self {
        Self {
            icons: HashMap::new(),
        }
    }

    /// The icon for `name` in `pack`, built once per selected pack and
    /// name. `build` receives the selected pack and the name, and does
    /// the caller's decoding, tinting and image assembly.
    pub fn get_or_build(
        &mut self,
        name: &str,
        pack: &str,
        build: impl FnOnce(&str, &str) -> T,
    ) -> &T {
        let key = tray_menu_icon_key(name, pack);
        self.icons
            .entry(key)
            .or_insert_with(|| build(selected_pack(pack), name))
    }

    pub fn len(&self) -> usize {
        self.icons.len()
    }

    pub fn is_empty(&self) -> bool {
        self.icons.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn only_remix_selects_the_remix_pack() {
        assert_eq!(selected_pack("remix"), "remix");
        assert_eq!(selected_pack("material"), "material");
        assert_eq!(selected_pack("anything-else"), "material");
        assert_eq!(tray_menu_icon_key("play", "remix"), "remix:play");
        assert_eq!(tray_menu_icon_key("play", "unknown"), "material:play");
    }

    #[test]
    fn linux_tint_is_mid_gray_scaled_by_alpha() {
        // Alpha 255 tints to 128, alpha 0 stays 0, and the alpha byte
        // itself is kept.
        let mut bitmap = [10, 20, 30, 255, 200, 100, 50, 0, 1, 2, 3, 128];
        tint_tray_bitmap(&mut bitmap, false);
        assert_eq!(bitmap, [128, 128, 128, 255, 0, 0, 0, 0, 64, 64, 64, 128]);
    }

    #[test]
    fn darwin_tint_is_black_with_alpha_kept() {
        let mut bitmap = [10, 20, 30, 255, 200, 100, 50, 128];
        tint_tray_bitmap(&mut bitmap, true);
        assert_eq!(bitmap, [0, 0, 0, 255, 0, 0, 0, 128]);
        assert!(is_template_image(true));
        assert!(!is_template_image(false));
    }

    #[test]
    fn representations_start_at_1x() {
        assert_eq!(tray_representation_scale_factor(0), 1);
        assert_eq!(tray_representation_scale_factor(1), 2);
        assert_eq!(tray_representation_scale_factor(2), 3);
    }

    #[test]
    fn cache_builds_once_per_selected_pack_and_name() {
        let builds = Cell::new(0);
        let mut cache = TrayMenuIconCache::new();
        assert!(cache.is_empty());

        let first = cache
            .get_or_build("play", "remix", |pack, name| {
                builds.set(builds.get() + 1);
                format!("{pack}:{name}")
            })
            .clone();
        // A pack that falls back to material is a different entry, and
        // asking for it again under another unknown name reuses it.
        let material = cache
            .get_or_build("play", "unknown", |pack, name| {
                builds.set(builds.get() + 1);
                format!("{pack}:{name}")
            })
            .clone();
        let again = cache
            .get_or_build("play", "material", |_, _| {
                builds.set(builds.get() + 1);
                "rebuilt".to_string()
            })
            .clone();

        assert_eq!(first, "remix:play");
        assert_eq!(material, "material:play");
        assert_eq!(again, "material:play");
        assert_eq!(builds.get(), 2);
        assert_eq!(cache.len(), 2);
    }
}
