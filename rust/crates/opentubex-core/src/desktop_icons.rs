//! Port of the pure decisions in `src/renderer/helpers/desktopIcons.js`.
//! There is no JavaScript unit test for this module, so the tests below
//! follow the branches of the source instead.
//!
//! Caller boundary: loading the mask image, canvas drawing, resolving CSS
//! variables through computed colors, the favicon link element, and the
//! Electron `setTrayIcon`/`setAppIcon` calls stay with the caller, which
//! passes the found preset (from `app_icon_presets`) and platform in.

/// The preset that draws a tile-less monochrome tray glyph.
pub const MONOCHROME_TRAY_ICON_PRESET: &str = "monochrome";

pub const TRAY_ICON_SIZE: f64 = 64.0;
pub const APP_ICON_SIZE: f64 = 512.0;

// The mask centers the glyph in 573.5 of its 1024 units to leave room for
// the tile. The monochrome icon has no tile, so it fills all but a 2px
// margin.
pub const MONOCHROME_MASK_SCALE: f64 = (TRAY_ICON_SIZE - 4.0) / TRAY_ICON_SIZE * 1024.0 / 573.5;
// macOS app icons draw their tile in 824 of 1024 units, leaving room
// around it.
pub const MAC_APP_ICON_TILE_SCALE: f64 = 824.0 / 1024.0;

/// Whether the preset uses the bundled icon instead of a drawn one.
/// `found_preset_id` is the id of the preset the caller found for
/// `preset_id`, or `None` when there is no such preset.
pub fn uses_bundled_icon(preset_id: &str, found_preset_id: Option<&str>) -> bool {
    if preset_id == "theme" || preset_id == MONOCHROME_TRAY_ICON_PRESET {
        return false;
    }
    match found_preset_id {
        None => true,
        Some(id) => id == "default",
    }
}

/// The canvas colors before CSS variables are resolved. The main process
/// turns the black monochrome glyph white for dark taskbars and panels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasColors<'a> {
    pub foreground: &'a str,
    pub background: &'a str,
}

pub fn canvas_colors<'a>(
    preset_id: &str,
    preset_foreground: Option<&'a str>,
    preset_background: Option<&'a str>,
) -> CanvasColors<'a> {
    CanvasColors {
        foreground: if preset_id == MONOCHROME_TRAY_ICON_PRESET {
            "#000000"
        } else {
            preset_foreground.unwrap_or("var(--logo-primary-color)")
        },
        background: preset_background.unwrap_or("var(--bg-color)"),
    }
}

/// The drawing geometry of one icon at `size` with the tile scaled by
/// `tile_scale`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconGeometry {
    pub tile_size: f64,
    pub tile_offset: f64,
    pub mask_size: f64,
    pub mask_offset: f64,
    /// Corner radius of the tile's rounded rect.
    pub tile_radius: f64,
    /// The monochrome icon has no tile behind the glyph.
    pub draw_tile: bool,
}

pub fn icon_geometry(preset_id: &str, size: f64, tile_scale: f64) -> IconGeometry {
    let monochrome = preset_id == MONOCHROME_TRAY_ICON_PRESET;
    let tile_size = size * tile_scale;
    let mask_size = if monochrome {
        tile_size * MONOCHROME_MASK_SCALE
    } else {
        tile_size
    };
    IconGeometry {
        tile_size,
        tile_offset: (size - tile_size) / 2.0,
        mask_size,
        mask_offset: (size - mask_size) / 2.0,
        tile_radius: tile_size * 0.225,
        draw_tile: !monochrome,
    }
}

/// What updating the tray icon does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrayIconPlan {
    /// Hand the main process `null`: the bundled icon.
    Bundled,
    /// Draw at tray size and hand over the PNG; `monochrome` tells the
    /// main process it may recolor the glyph.
    Draw { size: f64, monochrome: bool },
}

pub fn tray_icon_plan(preset_id: &str, found_preset_id: Option<&str>) -> TrayIconPlan {
    if uses_bundled_icon(preset_id, found_preset_id) {
        TrayIconPlan::Bundled
    } else {
        TrayIconPlan::Draw {
            size: TRAY_ICON_SIZE,
            monochrome: preset_id == MONOCHROME_TRAY_ICON_PRESET,
        }
    }
}

/// What updating the app icon does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AppIconPlan {
    /// The bundled icon: reset the favicon and hand over `null`. A
    /// monochrome glyph without a tile disappears on taskbars that match
    /// its color, so it takes this path too.
    Bundled,
    /// Draw at app size with this tile scale (smaller on macOS).
    Draw { size: f64, tile_scale: f64 },
}

pub fn app_icon_plan(
    preset_id: &str,
    found_preset_id: Option<&str>,
    is_macos: bool,
) -> AppIconPlan {
    if uses_bundled_icon(preset_id, found_preset_id) || preset_id == MONOCHROME_TRAY_ICON_PRESET {
        AppIconPlan::Bundled
    } else {
        AppIconPlan::Draw {
            size: APP_ICON_SIZE,
            tile_scale: if is_macos {
                MAC_APP_ICON_TILE_SCALE
            } else {
                1.0
            },
        }
    }
}

/// The favicon link's `type` and `href` for a drawn PNG data URL, or
/// `None` for the bundled icon. Chromium shows the page's icon in the
/// title bar of the Picture-in-Picture window.
pub fn favicon(image: Option<&str>) -> (&'static str, &str) {
    match image {
        Some(image) => ("image/png", image),
        None => ("image/svg+xml", "icon.svg"),
    }
}

/// A revision counter guarding an async icon update: only the latest
/// update may apply its result, so a slow draw cannot overwrite a newer
/// preset. The tray and app icons each keep their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IconRevision {
    current: u64,
}

impl IconRevision {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts an update and returns its revision.
    pub fn next_revision(&mut self) -> u64 {
        self.current += 1;
        self.current
    }

    /// Whether `revision` is still the latest update.
    pub fn is_current(&self, revision: u64) -> bool {
        revision == self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_icon_decision() {
        // Theme and monochrome are always drawn.
        assert!(!uses_bundled_icon("theme", None));
        assert!(!uses_bundled_icon("monochrome", None));
        // Unknown and default presets use the bundled icon.
        assert!(uses_bundled_icon("bogus", None));
        assert!(uses_bundled_icon("default", Some("default")));
        assert!(!uses_bundled_icon("dark", Some("dark")));
    }

    #[test]
    fn tray_and_app_plans() {
        assert_eq!(
            tray_icon_plan("default", Some("default")),
            TrayIconPlan::Bundled
        );
        assert_eq!(
            tray_icon_plan("monochrome", None),
            TrayIconPlan::Draw {
                size: 64.0,
                monochrome: true
            }
        );
        assert_eq!(
            tray_icon_plan("theme", None),
            TrayIconPlan::Draw {
                size: 64.0,
                monochrome: false
            }
        );
        // Monochrome never becomes the app icon.
        assert_eq!(
            app_icon_plan("monochrome", None, false),
            AppIconPlan::Bundled
        );
        assert_eq!(
            app_icon_plan("dark", Some("dark"), true),
            AppIconPlan::Draw {
                size: 512.0,
                tile_scale: 824.0 / 1024.0
            }
        );
        assert_eq!(
            app_icon_plan("dark", Some("dark"), false),
            AppIconPlan::Draw {
                size: 512.0,
                tile_scale: 1.0
            }
        );
    }

    #[test]
    fn geometry_scales_the_monochrome_glyph() {
        let plain = icon_geometry("dark", 512.0, 1.0);
        assert_eq!(plain.tile_size, 512.0);
        assert_eq!(plain.mask_size, 512.0);
        assert_eq!(plain.mask_offset, 0.0);
        assert_eq!(plain.tile_radius, 512.0 * 0.225);
        assert!(plain.draw_tile);

        let mono = icon_geometry("monochrome", TRAY_ICON_SIZE, 1.0);
        assert_eq!(mono.mask_size, 64.0 * MONOCHROME_MASK_SCALE);
        assert_eq!(mono.mask_offset, (64.0 - mono.mask_size) / 2.0);
        assert!(!mono.draw_tile);

        let mac = icon_geometry("dark", APP_ICON_SIZE, MAC_APP_ICON_TILE_SCALE);
        assert_eq!(mac.tile_size, 412.0);
        assert_eq!(mac.tile_offset, 50.0);
    }

    #[test]
    fn canvas_colors_and_favicon() {
        assert_eq!(
            canvas_colors("monochrome", Some("#fff"), Some("#000")),
            CanvasColors {
                foreground: "#000000",
                background: "#000"
            }
        );
        assert_eq!(
            canvas_colors("theme", None, None),
            CanvasColors {
                foreground: "var(--logo-primary-color)",
                background: "var(--bg-color)"
            }
        );
        assert_eq!(
            canvas_colors("dark", Some("#ffffff"), Some("#0f0f0f")),
            CanvasColors {
                foreground: "#ffffff",
                background: "#0f0f0f"
            }
        );
        assert_eq!(favicon(None), ("image/svg+xml", "icon.svg"));
        assert_eq!(
            favicon(Some("data:image/png;base64,x")),
            ("image/png", "data:image/png;base64,x")
        );
    }

    #[test]
    fn only_the_latest_revision_applies() {
        let mut revision = IconRevision::new();
        let first = revision.next_revision();
        assert!(revision.is_current(first));
        let second = revision.next_revision();
        assert!(!revision.is_current(first));
        assert!(revision.is_current(second));
    }
}
