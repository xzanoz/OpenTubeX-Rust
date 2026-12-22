//! Port of the pure decisions in
//! `src/renderer/components/Settings/Appearance/DesktopIconSettings.vue`.
//!
//! Caller boundary: rendering, the store getters and dispatch, the
//! preset list itself (see `app_icon_presets`), the bundled default
//! icon and mask assets, the scroll clamp, and resolving translation
//! keys stay with the caller. The `kind` prop stays a string here, so
//! values other than `tray` and `app` keep their JavaScript behavior:
//! every `kind === 'tray'` test fails and the hint paragraph, gated on
//! `kind === 'app'`, stays hidden.

/// The monochrome tray preset ID, from `helpers/desktopIcons`.
pub const MONOCHROME_TRAY_ICON_PRESET: &str = "monochrome";
/// Button and subpage icon.
pub const ICON: [&str; 2] = ["fas", "icons"];
/// Preset preview size in pixels, width and height.
pub const PREVIEW_SIZE: u32 = 64;

/// Whether this is the tray variant; anything else takes the app path.
pub fn is_tray(kind: &str) -> bool {
    kind == "tray"
}

/// The button class, `` `${kind}IconSettingsButton` ``.
pub fn button_class(kind: &str) -> String {
    format!("{kind}IconSettingsButton")
}

/// The radio group name, `` `${kind}IconPreset` ``.
pub fn radio_name(kind: &str) -> String {
    format!("{kind}IconPreset")
}

/// Button and subpage title key.
pub fn title_key(kind: &str) -> &'static str {
    if is_tray(kind) {
        "Tray Icon.Title"
    } else {
        "App Icon.Title"
    }
}

/// Whether the hint paragraph renders, `v-if="kind === 'app'"`.
pub fn shows_hint(kind: &str) -> bool {
    kind == "app"
}

/// The hint key: Windows first, then whether picking an icon also
/// updates the desktop entry.
pub fn hint_key(is_windows: bool, updates_desktop_entry_icon: bool) -> &'static str {
    if is_windows {
        "App Icon.Windows Hint"
    } else if updates_desktop_entry_icon {
        "App Icon.App Menu Hint"
    } else {
        "App Icon.Running Only Hint"
    }
}

/// The store getter holding the selected preset for this kind.
pub fn selected_getter(kind: &str) -> &'static str {
    if is_tray(kind) {
        "getTrayIconPreset"
    } else {
        "getAppIconPreset"
    }
}

/// The store action a pick dispatches for this kind.
pub fn update_action(kind: &str) -> &'static str {
    if is_tray(kind) {
        "updateTrayIconPreset"
    } else {
        "updateAppIconPreset"
    }
}

/// The preset IDs offered, in order: follow-theme first, then the
/// default preset, the monochrome glyph for the tray only, then the
/// theme presets. `preset_ids` is `APP_ICON_PRESETS`' IDs, whose first
/// entry is the default; an empty list leaves that slot `None`, like
/// destructuring an empty array in JavaScript.
pub fn offered_presets(kind: &str, preset_ids: &[&str]) -> Vec<Option<String>> {
    let mut offered = vec![Some("theme".to_string())];
    offered.push(preset_ids.first().map(|id| id.to_string()));
    if is_tray(kind) {
        offered.push(Some(MONOCHROME_TRAY_ICON_PRESET.to_string()));
    }
    offered.extend(preset_ids.iter().skip(1).map(|id| Some(id.to_string())));
    offered
}

/// How a preset's label resolves. `ThemeName` carries the translation
/// key the caller looks up in the base-theme names, falling back to the
/// key itself (`?? preset.translationKey`); a missing key stays
/// missing, so the label is absent rather than empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetLabel<'a> {
    Key(&'static str),
    ThemeName(Option<&'a str>),
}

pub fn preset_label<'a>(preset_id: &str, translation_key: Option<&'a str>) -> PresetLabel<'a> {
    match preset_id {
        "theme" => PresetLabel::Key("Tray Icon.Follow App Theme"),
        "default" => PresetLabel::Key("Settings.General Settings.Thumbnail Preference.Default"),
        MONOCHROME_TRAY_ICON_PRESET => PresetLabel::Key("Tray Icon.Monochrome"),
        _ => PresetLabel::ThemeName(translation_key),
    }
}

/// What a preset preview renders: the bundled icon image for the
/// default, otherwise a masked glyph on the preset's tile, monochrome
/// without a tile for the monochrome preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preview {
    DefaultImage,
    Glyph { monochrome: bool },
}

pub fn preview(preset_id: &str) -> Preview {
    if preset_id == "default" {
        Preview::DefaultImage
    } else {
        Preview::Glyph {
            monochrome: preset_id == MONOCHROME_TRAY_ICON_PRESET,
        }
    }
}

/// The open watcher: opening restores the subpage scroll top after the
/// next tick, when the scroller exists; closing does nothing.
pub fn should_restore_scroll(is_open: bool, has_scroller: bool) -> bool {
    is_open && has_scroller
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_and_app_take_their_own_paths() {
        assert_eq!(title_key("tray"), "Tray Icon.Title");
        assert_eq!(title_key("app"), "App Icon.Title");
        assert_eq!(selected_getter("tray"), "getTrayIconPreset");
        assert_eq!(selected_getter("app"), "getAppIconPreset");
        assert_eq!(update_action("tray"), "updateTrayIconPreset");
        assert_eq!(update_action("app"), "updateAppIconPreset");
        assert_eq!(button_class("tray"), "trayIconSettingsButton");
        assert_eq!(radio_name("app"), "appIconPreset");
        assert!(shows_hint("app"));
        assert!(!shows_hint("tray"));
    }

    #[test]
    fn unknown_kind_falls_to_the_app_path_without_a_hint() {
        assert_eq!(title_key("other"), "App Icon.Title");
        assert_eq!(update_action(""), "updateAppIconPreset");
        assert!(!shows_hint("other"));
        assert_eq!(button_class("other"), "otherIconSettingsButton");
    }

    #[test]
    fn hint_prefers_windows() {
        assert_eq!(hint_key(true, true), "App Icon.Windows Hint");
        assert_eq!(hint_key(true, false), "App Icon.Windows Hint");
        assert_eq!(hint_key(false, true), "App Icon.App Menu Hint");
        assert_eq!(hint_key(false, false), "App Icon.Running Only Hint");
    }

    #[test]
    fn offered_presets_insert_monochrome_for_the_tray_only() {
        let ids = ["default", "light", "dark"];
        let some = |values: &[&str]| -> Vec<Option<String>> {
            values.iter().map(|id| Some(id.to_string())).collect()
        };
        assert_eq!(
            offered_presets("tray", &ids),
            some(&["theme", "default", "monochrome", "light", "dark"])
        );
        assert_eq!(
            offered_presets("app", &ids),
            some(&["theme", "default", "light", "dark"])
        );
        // Destructuring an empty preset list leaves the default slot empty.
        assert_eq!(
            offered_presets("app", &[]),
            vec![Some("theme".to_string()), None]
        );
        assert_eq!(
            offered_presets("tray", &[]),
            vec![
                Some("theme".to_string()),
                None,
                Some("monochrome".to_string())
            ]
        );
    }

    #[test]
    fn labels_and_previews_by_preset() {
        assert_eq!(
            preset_label("theme", None),
            PresetLabel::Key("Tray Icon.Follow App Theme")
        );
        assert_eq!(
            preset_label("monochrome", Some("ignored")),
            PresetLabel::Key("Tray Icon.Monochrome")
        );
        assert_eq!(
            preset_label("dark", Some("Dark")),
            PresetLabel::ThemeName(Some("Dark"))
        );
        // `themeNames[undefined] ?? undefined` stays absent.
        assert_eq!(preset_label("dark", None), PresetLabel::ThemeName(None));
        // An empty key is kept: `??` does not fall back on "".
        assert_eq!(
            preset_label("dark", Some("")),
            PresetLabel::ThemeName(Some(""))
        );

        assert_eq!(preview("default"), Preview::DefaultImage);
        assert_eq!(preview("monochrome"), Preview::Glyph { monochrome: true });
        assert_eq!(preview("theme"), Preview::Glyph { monochrome: false });
    }

    #[test]
    fn scroll_restores_only_on_open_with_a_scroller() {
        assert!(should_restore_scroll(true, true));
        assert!(!should_restore_scroll(true, false));
        assert!(!should_restore_scroll(false, true));
    }
}
