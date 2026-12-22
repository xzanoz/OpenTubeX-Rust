//! Pure decisions of `src/renderer/views/Settings/Settings.vue`.
//!
//! Caller boundary: Vue rendering, store access, DOM measurement, drag and
//! resize handling, storage and timers stay with the caller. It hands in
//! viewport sizes, bounds, view names and flags.

pub const SETTINGS_SEARCH_RESULT_PAGE_SIZE: usize = 50;
pub const SETTINGS_DESKTOP_WIDTH_THRESHOLD: f64 = 760.0;
pub const SETTINGS_BOUNDS_STORAGE_KEY: &str = "opentubex-settings-window-bounds";
pub const WINDOW_MARGIN: f64 = 12.0;
pub const MINIMUM_WIDTH: f64 = 360.0;
pub const MINIMUM_HEIGHT: f64 = 360.0;
pub const DEFAULT_WIDTH: f64 = 1440.0;
pub const DEFAULT_HEIGHT: f64 = 820.0;
pub const RESIZE_DIRECTIONS: [&str; 8] = ["n", "ne", "e", "se", "s", "sw", "w", "nw"];
pub const BOUNDS_SAVE_DELAY_MS: u64 = 150;
/// Section types in menu order, each with its component name.
pub const SETTINGS_SECTIONS: [(&str, &str); 11] = [
    ("general", "GeneralSection"),
    ("appearance", "AppearanceSection"),
    ("playback", "PlaybackSection"),
    ("add-ons", "AddOnsSection"),
    ("subscriptions", "SubscriptionsSection"),
    ("download", "DownloadsSection"),
    ("focus", "FocusSection"),
    ("privacy", "PrivacySection"),
    ("data", "DataSection"),
    ("sync", "AccountsSection"),
    ("advanced", "AdvancedSection"),
];
/// Sections whose kept-alive category re-renders under a different key.
pub const SETTINGS_SECTION_RENDER_KEYS: [(&str, &str); 3] = [
    ("general", "general-without-navigation-history"),
    ("add-ons", "add-ons-standalone-voice-over"),
    ("privacy", "privacy-with-navigation-history"),
];

pub fn section_component(section: &str) -> Option<&'static str> {
    SETTINGS_SECTIONS
        .iter()
        .find(|(name, _)| *name == section)
        .map(|(_, component)| *component)
}
pub fn section_render_key(section: &str) -> &str {
    SETTINGS_SECTION_RENDER_KEYS
        .iter()
        .find(|(name, _)| *name == section)
        .map_or(section, |(_, key)| *key)
}

/// Keyboard-shortcut action shows on Electron, or Capacitor with a
/// hardware keyboard attached.
pub fn show_keyboard_shortcut_action(
    using_electron: bool,
    is_capacitor: bool,
    hardware_keyboard_attached: bool,
) -> bool {
    using_electron || (is_capacitor && hardware_keyboard_attached)
}

pub fn is_narrow_layout(viewport_width: f64) -> bool {
    viewport_width < SETTINGS_DESKTOP_WIDTH_THRESHOLD
}
pub fn is_desktop_view(width: f64) -> bool {
    width >= SETTINGS_DESKTOP_WIDTH_THRESHOLD
}
pub fn maximization_forced(is_capacitor: bool, narrow: bool, tv_layout: bool) -> bool {
    is_capacitor || narrow || tv_layout
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Bounds clamped inside the viewport with the window margin kept.
pub fn clamp_bounds(
    bounds: WindowBounds,
    viewport_width: f64,
    viewport_height: f64,
) -> WindowBounds {
    let maximum_width = (viewport_width - WINDOW_MARGIN * 2.0).max(0.0);
    let maximum_height = (viewport_height - WINDOW_MARGIN * 2.0).max(0.0);
    let width = bounds.width.max(MINIMUM_WIDTH).min(maximum_width);
    let height = bounds.height.max(MINIMUM_HEIGHT).min(maximum_height);
    WindowBounds {
        x: bounds
            .x
            .max(WINDOW_MARGIN)
            .min(viewport_width - width - WINDOW_MARGIN),
        y: bounds
            .y
            .max(WINDOW_MARGIN)
            .min(viewport_height - height - WINDOW_MARGIN),
        width,
        height,
    }
}

/// Centered default bounds, wide enough for the desktop layout when the
/// viewport has room for it.
pub fn centered_bounds(viewport_width: f64, viewport_height: f64) -> WindowBounds {
    let width = DEFAULT_WIDTH.min(
        MINIMUM_WIDTH
            .max(viewport_width - 48.0)
            .max(SETTINGS_DESKTOP_WIDTH_THRESHOLD + 2.0),
    );
    let height = DEFAULT_HEIGHT.min(MINIMUM_HEIGHT.max(viewport_height - 80.0));
    clamp_bounds(
        WindowBounds {
            x: ((viewport_width - width) / 2.0).round(),
            y: ((viewport_height - height) / 2.0).round(),
            width,
            height,
        },
        viewport_width,
        viewport_height,
    )
}

/// Saved bounds count only when every field is a finite number.
pub fn saved_bounds_usable(values: [Option<f64>; 4]) -> bool {
    values.iter().all(|value| value.is_some_and(f64::is_finite))
}

/// Translate snapped to device pixels so borders do not blur.
pub fn window_translate(x: f64, y: f64, device_pixel_ratio: f64) -> String {
    let ratio = if device_pixel_ratio == 0.0 {
        1.0
    } else {
        device_pixel_ratio
    };
    format!(
        "{}px {}px",
        (x * ratio).round() / ratio,
        (y * ratio).round() / ratio
    )
}

/// Search results shown so far, one page at a time.
pub fn search_results_shown(total_matches: usize, shown_count: usize) -> usize {
    total_matches.min(shown_count)
}
pub fn next_search_result_count(shown_count: usize) -> usize {
    shown_count + SETTINGS_SEARCH_RESULT_PAGE_SIZE
}

/// Depths closed when closing subpages from `depth`; empty when the depth
/// is already past the stack. Closing runs newest first.
pub fn subpage_close_depths(stack_len: usize, depth: usize, closed_self: bool) -> Vec<usize> {
    if depth >= stack_len {
        return Vec::new();
    }
    let first = depth + usize::from(closed_self);
    (first..stack_len).rev().collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsView {
    Settings,
    Profile,
    About,
    Downloads,
}
pub fn settings_view(name: &str) -> SettingsView {
    match name {
        "profile" => SettingsView::Profile,
        "about" => SettingsView::About,
        "downloads" => SettingsView::Downloads,
        _ => SettingsView::Settings,
    }
}
pub fn is_standalone_view(view: SettingsView) -> bool {
    matches!(view, SettingsView::About | SettingsView::Downloads)
}
/// Downloads can return to the section that opened them.
pub fn can_return_from_downloads(view: SettingsView, return_view: &str) -> bool {
    view == SettingsView::Downloads && return_view == "settings"
}

/// Minimize button visibility per view and header placement.
pub fn show_minimize_button(
    maximization_forced: bool,
    view: SettingsView,
    move_downloads_to_app_header: bool,
    move_settings_to_app_header: bool,
) -> bool {
    if maximization_forced {
        return false;
    }
    match view {
        SettingsView::Downloads => !move_downloads_to_app_header,
        SettingsView::About => true,
        _ => !move_settings_to_app_header,
    }
}

/// Translation key of the window title for a view.
pub fn window_title_key(view: SettingsView) -> &'static str {
    match view {
        SettingsView::About => "About.About",
        SettingsView::Downloads => "Settings.Download Settings.Download Settings",
        _ => "Settings.Settings",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_and_flags() {
        assert_eq!(section_component("sync"), Some("AccountsSection"));
        assert_eq!(section_component("nope"), None);
        assert_eq!(
            section_render_key("privacy"),
            "privacy-with-navigation-history"
        );
        assert_eq!(section_render_key("data"), "data");
        assert!(show_keyboard_shortcut_action(true, false, false));
        assert!(show_keyboard_shortcut_action(false, true, true));
        assert!(!show_keyboard_shortcut_action(false, true, false));
        assert!(is_narrow_layout(700.0));
        assert!(is_desktop_view(760.0));
        assert!(maximization_forced(false, false, true));
    }

    #[test]
    fn bounds_math() {
        let clamped = clamp_bounds(
            WindowBounds {
                x: -50.0,
                y: 900.0,
                width: 200.0,
                height: 2000.0,
            },
            1000.0,
            800.0,
        );
        assert_eq!(clamped.width, MINIMUM_WIDTH);
        assert_eq!(clamped.height, 776.0);
        assert_eq!(clamped.x, WINDOW_MARGIN);
        assert_eq!(clamped.y, 12.0);
        let centered = centered_bounds(1920.0, 1080.0);
        assert_eq!(centered.width, DEFAULT_WIDTH);
        assert_eq!(centered.height, DEFAULT_HEIGHT);
        assert_eq!(centered.x, 240.0);
        let small = centered_bounds(800.0, 600.0);
        assert_eq!(small.width, 762.0);
        assert!(saved_bounds_usable([
            Some(1.0),
            Some(2.0),
            Some(3.0),
            Some(4.0)
        ]));
        assert!(!saved_bounds_usable([
            Some(1.0),
            None,
            Some(3.0),
            Some(4.0)
        ]));
        assert_eq!(window_translate(10.3, 20.6, 2.0), "10.5px 20.5px");
    }

    #[test]
    fn search_subpages_views() {
        assert_eq!(
            search_results_shown(120, SETTINGS_SEARCH_RESULT_PAGE_SIZE),
            50
        );
        assert_eq!(next_search_result_count(50), 100);
        assert_eq!(subpage_close_depths(4, 1, false), [3, 2, 1]);
        assert_eq!(subpage_close_depths(4, 1, true), [3, 2]);
        assert!(subpage_close_depths(2, 2, false).is_empty());
        assert!(is_standalone_view(settings_view("about")));
        assert!(can_return_from_downloads(
            SettingsView::Downloads,
            "settings"
        ));
        assert!(!show_minimize_button(
            true,
            SettingsView::About,
            false,
            false
        ));
        assert!(show_minimize_button(false, SettingsView::About, true, true));
        assert!(!show_minimize_button(
            false,
            SettingsView::Downloads,
            true,
            false
        ));
        assert_eq!(
            window_title_key(SettingsView::Downloads),
            "Settings.Download Settings.Download Settings"
        );
    }
}
