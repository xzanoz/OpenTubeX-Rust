//! Port of the pure decisions in
//! `src/renderer/composables/useTitleBarOverlay.js`.
//!
//! Caller boundary: the DOM, canvas and Electron stay with the caller. It
//! parses CSS colors (the canvas did that in the source, so layers arrive
//! here as RGBA), finds the elements under the window controls and
//! classifies them, watches mutations/animations, and sends the overlay
//! this module returns. The symbol color mirrors `calculateColorLuminance`
//! from `src/renderer/helpers/colors.js`, which the source imports. No
//! JavaScript unit test covers this file, so the tests below follow the
//! source branches.

/// The overlay color that hides the controls over a full window player.
pub const TRANSPARENT: &str = "#00000000";
/// The height the controls keep over bars taller than a title bar, and the
/// height remembered before any bar is measured.
pub const DEFAULT_BAR_HEIGHT: f64 = 32.0;

/// One color layer, bottom-most first, as the canvas would composite it.
/// Alpha runs 0.0 to 1.0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: f64,
}

impl Rgba {
    pub fn opaque(red: u8, green: u8, blue: u8) -> Self {
        Rgba {
            red,
            green,
            blue,
            alpha: 1.0,
        }
    }
}

/// Flattens color layers onto black into the opaque hex color Electron
/// accepts, as `flattenColors` does by painting them on a 1x1 canvas:
/// source-over compositing, each channel rounded to the nearest byte,
/// lowercase hex padded to two digits.
pub fn flatten_colors(colors: &[Rgba]) -> String {
    let mut rgb = [0.0_f64; 3];
    for color in colors {
        let alpha = color.alpha.clamp(0.0, 1.0);
        let source = [color.red, color.green, color.blue];
        for (channel, value) in rgb.iter_mut().zip(source) {
            *channel = value as f64 * alpha + *channel * (1.0 - alpha);
        }
    }
    let [red, green, blue] = rgb.map(|value| value.round() as u8);
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// Black or white symbols for a flattened color, by the luminance rule of
/// `calculateColorLuminance`: strictly above half luminance is black.
pub fn symbol_color(red: u8, green: u8, blue: u8) -> &'static str {
    let luminance = (0.299 * red as f64 + 0.587 * green as f64 + 0.114 * blue as f64) / 255.0;
    if luminance > 0.5 {
        "#000000"
    } else {
        "#FFFFFF"
    }
}

/// The platform strings the source distinguishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Darwin,
    Other,
}

/// Whether the composable runs at all: Electron only, never on Linux
/// (which draws its own controls), and only with a custom title bar.
pub fn overlay_enabled(is_electron: bool, platform: Platform, custom_title_bar: bool) -> bool {
    is_electron && platform != Platform::Linux && custom_title_bar
}

/// The x coordinate probed for the bar under the controls: the middle of
/// the title bar area beside them, on whichever side that area lies.
pub fn probe_x(title_bar_left: f64, title_bar_right: f64, inner_width: f64) -> f64 {
    if title_bar_left > 0.0 {
        title_bar_left / 2.0
    } else {
        (title_bar_right + inner_width) / 2.0
    }
}

/// What an element under the controls is, as the caller classifies the
/// `elementsFromPoint` results against
/// `.tabBar, .topNav, .ftVideoPlayer.fullWindow`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BarCandidate {
    TabBar { top: bool, height: f64 },
    TopNav,
    FullWindowPlayer,
    Other,
}

/// The bar under the controls: the first matching candidate, or `None`
/// when the overlay is hidden or has no height.
pub fn find_bar(
    controls_visible: bool,
    title_bar_height: f64,
    candidates: &[BarCandidate],
) -> Option<BarCandidate> {
    if !controls_visible || title_bar_height == 0.0 {
        return None;
    }
    candidates
        .iter()
        .copied()
        .find(|candidate| *candidate != BarCandidate::Other)
}

/// The overlay sent to Electron.
#[derive(Clone, Debug, PartialEq)]
pub struct TitleBarOverlay {
    pub color: String,
    pub symbol_color: String,
    pub height: f64,
}

/// The overlay for a bar, plus the bar height to remember for a later
/// full window player. A top tab bar lends its own height; the top
/// navigation and vertical tabs are taller than a title bar, so the
/// controls keep the default height there. Over a full window player the
/// controls turn transparent (Windows cannot remove them) at the
/// remembered height, which does not change.
pub fn overlay_for_bar(
    bar: BarCandidate,
    body_color: Rgba,
    bar_color: Rgba,
    remembered_bar_height: f64,
) -> (TitleBarOverlay, f64) {
    match bar {
        BarCandidate::FullWindowPlayer => (
            TitleBarOverlay {
                color: TRANSPARENT.to_string(),
                symbol_color: TRANSPARENT.to_string(),
                height: remembered_bar_height,
            },
            remembered_bar_height,
        ),
        BarCandidate::TabBar { .. } | BarCandidate::TopNav => {
            let color = flatten_colors(&[body_color, bar_color]);
            let symbol = symbol_color(
                u8::from_str_radix(&color[1..3], 16).unwrap_or(0),
                u8::from_str_radix(&color[3..5], 16).unwrap_or(0),
                u8::from_str_radix(&color[5..7], 16).unwrap_or(0),
            );
            let height = match bar {
                BarCandidate::TabBar { top: true, height } => height,
                _ => DEFAULT_BAR_HEIGHT,
            };
            (
                TitleBarOverlay {
                    color,
                    symbol_color: symbol.to_string(),
                    height,
                },
                height,
            )
        }
        // `find_bar` never returns this; keep the remembered height.
        BarCandidate::Other => (
            TitleBarOverlay {
                color: TRANSPARENT.to_string(),
                symbol_color: TRANSPARENT.to_string(),
                height: remembered_bar_height,
            },
            remembered_bar_height,
        ),
    }
}

/// Whether the overlay must be sent: the source serializes the overlay
/// with the device pixel ratio (the UI scale changes its size in device
/// pixels) and skips an unchanged pair.
pub fn should_send_overlay(
    last: Option<(&TitleBarOverlay, f64)>,
    overlay: &TitleBarOverlay,
    device_pixel_ratio: f64,
) -> bool {
    match last {
        Some((last_overlay, last_ratio)) => {
            last_overlay != overlay || last_ratio != device_pixel_ratio
        }
        None => true,
    }
}

/// The macOS traffic-light visibility to apply, if it changed: they hide
/// over a full window player. `buttons_hidden` is `None` before the first
/// sync, which always applies.
pub fn window_buttons_hidden(
    platform: Platform,
    full_window: bool,
    buttons_hidden: Option<bool>,
) -> Option<bool> {
    if platform == Platform::Darwin && buttons_hidden != Some(full_window) {
        Some(full_window)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flatten_starts_from_black() {
        assert_eq!(flatten_colors(&[]), "#000000");
        assert_eq!(flatten_colors(&[Rgba::opaque(255, 255, 255)]), "#ffffff");
        // A fully transparent layer changes nothing.
        let clear = Rgba {
            red: 255,
            green: 0,
            blue: 0,
            alpha: 0.0,
        };
        assert_eq!(flatten_colors(&[clear]), "#000000");
    }

    #[test]
    fn flatten_composites_translucent_layers() {
        // Half white over black, then half black over that: 127.5 -> 128,
        // then 64.
        let half_white = Rgba {
            red: 255,
            green: 255,
            blue: 255,
            alpha: 0.5,
        };
        assert_eq!(flatten_colors(&[half_white]), "#808080");
        let half_black = Rgba {
            red: 0,
            green: 0,
            blue: 0,
            alpha: 0.5,
        };
        assert_eq!(flatten_colors(&[half_white, half_black]), "#404040");
        // Small values pad to two hex digits.
        assert_eq!(flatten_colors(&[Rgba::opaque(1, 2, 15)]), "#01020f");
    }

    #[test]
    fn symbol_color_by_luminance() {
        assert_eq!(symbol_color(255, 255, 255), "#000000");
        assert_eq!(symbol_color(0, 0, 0), "#FFFFFF");
        // Exactly half luminance is not above half.
        assert_eq!(symbol_color(128, 128, 128), "#000000");
        assert_eq!(symbol_color(127, 127, 127), "#FFFFFF");
    }

    #[test]
    fn enabled_gate() {
        assert!(overlay_enabled(true, Platform::Other, true));
        assert!(overlay_enabled(true, Platform::Darwin, true));
        assert!(!overlay_enabled(false, Platform::Other, true));
        assert!(!overlay_enabled(true, Platform::Linux, true));
        assert!(!overlay_enabled(true, Platform::Other, false));
    }

    #[test]
    fn probe_x_picks_the_open_side() {
        // Controls on the right: title bar area starts at 0.
        assert_eq!(probe_x(0.0, 900.0, 1000.0), 950.0);
        // Controls on the left: the area starts after them.
        assert_eq!(probe_x(200.0, 1000.0, 1000.0), 100.0);
    }

    #[test]
    fn find_bar_skips_other_elements() {
        let candidates = [
            BarCandidate::Other,
            BarCandidate::TopNav,
            BarCandidate::TabBar {
                top: true,
                height: 40.0,
            },
        ];
        assert_eq!(
            find_bar(true, 32.0, &candidates),
            Some(BarCandidate::TopNav)
        );
        assert_eq!(find_bar(false, 32.0, &candidates), None);
        assert_eq!(find_bar(true, 0.0, &candidates), None);
        assert_eq!(find_bar(true, 32.0, &[BarCandidate::Other]), None);
        assert_eq!(find_bar(true, 32.0, &[]), None);
    }

    #[test]
    fn top_tab_bar_lends_its_height() {
        let (overlay, remembered) = overlay_for_bar(
            BarCandidate::TabBar {
                top: true,
                height: 44.0,
            },
            Rgba::opaque(0, 0, 0),
            Rgba::opaque(255, 255, 255),
            DEFAULT_BAR_HEIGHT,
        );
        assert_eq!(overlay.color, "#ffffff");
        assert_eq!(overlay.symbol_color, "#000000");
        assert_eq!(overlay.height, 44.0);
        assert_eq!(remembered, 44.0);
    }

    #[test]
    fn tall_bars_keep_the_default_height() {
        for bar in [
            BarCandidate::TopNav,
            BarCandidate::TabBar {
                top: false,
                height: 600.0,
            },
        ] {
            let (overlay, remembered) = overlay_for_bar(
                bar,
                Rgba::opaque(16, 16, 16),
                Rgba::opaque(16, 16, 16),
                44.0,
            );
            assert_eq!(overlay.height, DEFAULT_BAR_HEIGHT);
            assert_eq!(remembered, DEFAULT_BAR_HEIGHT);
            assert_eq!(overlay.symbol_color, "#FFFFFF");
        }
    }

    #[test]
    fn full_window_player_is_transparent_at_remembered_height() {
        let (overlay, remembered) = overlay_for_bar(
            BarCandidate::FullWindowPlayer,
            Rgba::opaque(255, 255, 255),
            Rgba::opaque(255, 255, 255),
            44.0,
        );
        assert_eq!(overlay.color, TRANSPARENT);
        assert_eq!(overlay.symbol_color, TRANSPARENT);
        assert_eq!(overlay.height, 44.0);
        assert_eq!(remembered, 44.0);
    }

    #[test]
    fn unchanged_overlay_and_ratio_are_not_resent() {
        let overlay = TitleBarOverlay {
            color: "#101010".to_string(),
            symbol_color: "#FFFFFF".to_string(),
            height: 32.0,
        };
        assert!(should_send_overlay(None, &overlay, 1.0));
        assert!(!should_send_overlay(Some((&overlay, 1.0)), &overlay, 1.0));
        assert!(should_send_overlay(Some((&overlay, 1.0)), &overlay, 2.0));
        let taller = TitleBarOverlay {
            height: 44.0,
            ..overlay.clone()
        };
        assert!(should_send_overlay(Some((&overlay, 1.0)), &taller, 1.0));
    }

    #[test]
    fn mac_buttons_hide_only_on_change() {
        assert_eq!(
            window_buttons_hidden(Platform::Darwin, true, None),
            Some(true)
        );
        assert_eq!(
            window_buttons_hidden(Platform::Darwin, true, Some(true)),
            None
        );
        assert_eq!(
            window_buttons_hidden(Platform::Darwin, false, Some(true)),
            Some(false)
        );
        assert_eq!(window_buttons_hidden(Platform::Other, true, None), None);
        assert_eq!(window_buttons_hidden(Platform::Linux, true, None), None);
    }
}
