//! Port of the pure decisions in
//! `src/renderer/components/Settings/Appearance/ThemeSettings.vue`:
//! the theme settings section, its app font list, and which icon
//! settings a platform shows.
//!
//! Caller boundary: Vue rendering, the store, normalizing the stored
//! font and resolving its family, loading bundled and system fonts,
//! locale collation, toasts, and the platform flags stay with the
//! caller. There is no JavaScript unit test for this component, so the
//! tests below follow its rules. Preserved quirks: the current font
//! joins the system list off Capacitor so it stays selectable before
//! installed fonts load, the system default always sits between the
//! bundled and other fonts, and the field width is sized by the
//! always-listed names only.

/// Bundled default font value, shown as Geist.
pub const DEFAULT_APP_FONT: &str = "Geist Variable";
/// Value of the system default font entry.
pub const SYSTEM_APP_FONT: &str = "system";
/// Font size slider bounds and step, in percent.
pub const MIN_FONT_SIZE: u32 = 75;
pub const MAX_FONT_SIZE: u32 = 150;
pub const FONT_SIZE_STEP: u32 = 5;
/// Store dispatches for the rows.
pub const ICON_PACK_DISPATCH: &str = "updateIconPack";
pub const APP_FONT_DISPATCH: &str = "updateAppFont";
pub const FONT_SIZE_DISPATCH: &str = "updateFontSize";

/// One bundled font: display name and stored value. The variable
/// families carry a ` Variable` suffix in their value only.
pub const BUNDLED_FONTS: [(&str, &str); 10] = [
    ("Geist", DEFAULT_APP_FONT),
    ("Roboto", "Roboto"),
    ("Figtree", "Figtree Variable"),
    ("Source Sans 3", "Source Sans 3 Variable"),
    ("IBM Plex Sans", "IBM Plex Sans Variable"),
    ("Inter", "Inter Variable"),
    ("Manrope", "Manrope Variable"),
    ("Plus Jakarta Sans", "Plus Jakarta Sans Variable"),
    ("Google Sans", "Google Sans Variable"),
    ("Libron", "Libron"),
];

/// The fonts beyond the bundled ones and the system default: the
/// current font first off Capacitor, then the installed families,
/// deduplicated, bundled and system values removed, sorted
/// case-insensitively as the locale collator's base sensitivity does.
pub fn other_fonts(is_capacitor: bool, app_font: &str, system_fonts: &[String]) -> Vec<String> {
    let mut fonts: Vec<String> = Vec::new();
    let candidates = (!is_capacitor)
        .then_some(app_font)
        .into_iter()
        .chain(system_fonts.iter().map(String::as_str));
    for font in candidates {
        if font != SYSTEM_APP_FONT
            && !BUNDLED_FONTS.iter().any(|(_, value)| *value == font)
            && !fonts.iter().any(|known| known == font)
        {
            fonts.push(font.to_string());
        }
    }
    fonts.sort_by_key(|font| font.to_lowercase());
    fonts
}

/// Every selectable font value: bundled, then the system default,
/// then the others.
pub fn font_values(other: &[String]) -> Vec<String> {
    BUNDLED_FONTS
        .iter()
        .map(|(_, value)| value.to_string())
        .chain([SYSTEM_APP_FONT.to_string()])
        .chain(other.iter().cloned())
        .collect()
}

/// The names the field width is sized by: the bundled names and the
/// system default label, never the installed fonts.
pub fn fixed_font_names(system_default_label: &str) -> Vec<String> {
    BUNDLED_FONTS
        .iter()
        .map(|(name, _)| name.to_string())
        .chain([system_default_label.to_string()])
        .collect()
}

/// Every selectable font name: the fixed names, then the others under
/// their own names.
pub fn font_names(system_default_label: &str, other: &[String]) -> Vec<String> {
    fixed_font_names(system_default_label)
        .into_iter()
        .chain(other.iter().cloned())
        .collect()
}

/// The option group of the font at an index: bundled for the bundled
/// fonts, system for the system default and everything after it.
pub fn font_group(index: usize) -> &'static str {
    if index < BUNDLED_FONTS.len() {
        "bundled"
    } else {
        "system"
    }
}

/// Where installed font families come from when the list opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemFontSource {
    Electron,
    QueryLocalFonts,
    None,
}

/// Whether opening the list loads installed fonts, and from where:
/// never on Capacitor, and only once per component. Bundled fonts are
/// ensured loaded either way; that call stays with the caller.
pub fn system_font_load(
    is_capacitor: bool,
    already_started: bool,
    is_electron: bool,
    has_query_local_fonts: bool,
) -> Option<SystemFontSource> {
    if is_capacitor || already_started {
        return None;
    }
    Some(if is_electron {
        SystemFontSource::Electron
    } else if has_query_local_fonts {
        SystemFontSource::QueryLocalFonts
    } else {
        SystemFontSource::None
    })
}

/// Installed families as kept: trimmed, empties dropped, deduplicated
/// in first-seen order.
pub fn clean_system_families(families: &[&str]) -> Vec<String> {
    let mut cleaned: Vec<String> = Vec::new();
    for family in families {
        let family = family.trim();
        if !family.is_empty() && !cleaned.iter().any(|known| known == family) {
            cleaned.push(family.to_string());
        }
    }
    cleaned
}

/// Whether the app icon actions row shows at all.
pub fn shows_icon_actions(is_capacitor: bool, is_electron: bool) -> bool {
    is_capacitor || is_electron
}

/// Whether the mobile app icon settings show: Capacitor, not iOS.
pub fn shows_app_icon_settings(is_capacitor: bool, is_ios: bool) -> bool {
    is_capacitor && !is_ios
}

/// Whether the desktop app icon settings show: Electron, and either
/// not Linux Wayland or the desktop entry icon updates there.
pub fn shows_desktop_app_icon(
    is_electron: bool,
    is_linux_wayland: bool,
    updates_desktop_entry_icon: bool,
) -> bool {
    is_electron && (!is_linux_wayland || updates_desktop_entry_icon)
}

/// Whether the tray icon settings show: any Electron build.
pub fn shows_tray_icon(is_electron: bool) -> bool {
    is_electron
}

/// Inline-end padding of the theme gallery entry: room for its sync
/// and reset icons outside the button, `20px + 4px + 22px + 22px`.
pub const GALLERY_PADDING_INLINE_END_PX: f64 = 20.0 + 4.0 + 22.0 + 22.0;
/// Block-start margin of the icon actions row.
pub const ICON_ACTIONS_MARGIN_BLOCK_START_PX: f64 = 8.0;
/// Estimated block size of an offscreen font preview row.
pub const FONT_PREVIEW_INTRINSIC_BLOCK_PX: f64 = 24.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn other_fonts_dedupe_filter_and_sort() {
        let system = strings(&["Verdana", "arial", "Inter Variable", "system", "Verdana"]);
        assert_eq!(
            other_fonts(false, "Custom", &system),
            strings(&["arial", "Custom", "Verdana"])
        );
        assert_eq!(
            other_fonts(true, "Custom", &system),
            strings(&["arial", "Verdana"])
        );
        // The current font is not duplicated when it is installed too.
        assert_eq!(other_fonts(false, "Verdana", &system).len(), 2);
    }

    #[test]
    fn values_names_and_groups_line_up() {
        let other = strings(&["Verdana"]);
        let values = font_values(&other);
        assert_eq!(values.len(), 12);
        assert_eq!(values[0], "Geist Variable");
        assert_eq!(values[10], "system");
        assert_eq!(values[11], "Verdana");
        let names = font_names("System Default", &other);
        assert_eq!(names.len(), values.len());
        assert_eq!(names[0], "Geist");
        assert_eq!(names[10], "System Default");
        assert_eq!(fixed_font_names("System Default").len(), 11);
        assert_eq!(font_group(9), "bundled");
        assert_eq!(font_group(10), "system");
        assert_eq!(font_group(11), "system");
    }

    #[test]
    fn system_fonts_load_once_off_capacitor() {
        assert_eq!(system_font_load(true, false, false, true), None);
        assert_eq!(system_font_load(false, true, true, false), None);
        assert_eq!(
            system_font_load(false, false, true, false),
            Some(SystemFontSource::Electron)
        );
        assert_eq!(
            system_font_load(false, false, false, true),
            Some(SystemFontSource::QueryLocalFonts)
        );
        assert_eq!(
            system_font_load(false, false, false, false),
            Some(SystemFontSource::None)
        );
        assert_eq!(
            clean_system_families(&[" Arial ", "", "Arial", "Verdana"]),
            strings(&["Arial", "Verdana"])
        );
    }

    #[test]
    fn icon_settings_follow_the_platform() {
        assert!(shows_icon_actions(true, false));
        assert!(shows_icon_actions(false, true));
        assert!(!shows_icon_actions(false, false));
        assert!(shows_app_icon_settings(true, false));
        assert!(!shows_app_icon_settings(true, true));
        assert!(shows_desktop_app_icon(true, false, false));
        assert!(!shows_desktop_app_icon(true, true, false));
        assert!(shows_desktop_app_icon(true, true, true));
        assert!(!shows_desktop_app_icon(false, false, true));
        assert!(shows_tray_icon(true));
        assert!(!shows_tray_icon(false));
    }
}
