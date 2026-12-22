//! Port of
//! `src/renderer/components/Settings/Appearance/IconPackSelect.vue`
//! (pure logic).
//!
//! Caller boundary: rendering `FtSelect`/`FtIcon`, the store's
//! `getIconPack` value, i18n lookup, `registerMappedIcons` (which
//! loads a pack's glyph bundle), and logging a failed preview load
//! stay with the caller. This module owns the option list shape, when
//! a pack's sample glyphs may render, and which packs still need
//! loading when the list opens. There is no JS unit test for this
//! component; the tests below follow the source branches.

/// Setting key the select writes.
pub const SETTING_KEY: &str = "iconPack";

/// i18n key of the select placeholder.
pub const PLACEHOLDER_KEY: &str = "Settings.Theme Settings.Icon Pack.Icon Pack";

/// Icon shown beside the select.
pub const SELECT_ICON: [&str; 2] = ["fas", "icons"];

/// Sample glyphs showing how the packs differ beside their names.
pub const SAMPLE_ICONS: [&str; 5] = ["house", "magnifying-glass", "play", "bell", "gear"];

/// The select values, in `ICON_PACKS` order from
/// `src/renderer/icons/iconPackState.js`.
pub const PACK_VALUES: [&str; 2] = ["material", "remix"];

/// The i18n keys of the select names, aligned with [`PACK_VALUES`].
pub const PACK_NAME_KEYS: [&str; 2] = [
    "Settings.Theme Settings.Icon Pack.Material Symbols",
    "Settings.Theme Settings.Icon Pack.Remix Icon",
];

/// A pack's preview glyphs render only once its glyphs are registered:
/// the current pack is registered at startup, the others after their
/// preview load finishes. Iconify draws only glyphs registered before
/// it renders.
pub fn preview_visible(value: &str, current_pack: &str, loaded_packs: &[&str]) -> bool {
    value == current_pack || loaded_packs.contains(&value)
}

/// The preview span's key, `` `${value}:${loadedPacks.has(value)}` ``,
/// so it re-renders once the pack loads.
pub fn preview_key(value: &str, loaded_packs: &[&str]) -> String {
    format!("{}:{}", value, loaded_packs.contains(&value))
}

/// `loadPreviews`: only the selected pack loads at startup, so opening
/// the list loads every pack not loaded yet, in `ICON_PACKS` order.
pub fn packs_to_load<'a>(packs: &[&'a str], loaded_packs: &[&str]) -> Vec<&'a str> {
    packs
        .iter()
        .copied()
        .filter(|pack| !loaded_packs.contains(pack))
        .collect()
}

/// A finished preview load replaces the loaded set with a copy plus the
/// pack (`new Set(loadedPacks).add(pack)`), so the caller's reactive
/// state sees a new value. Adding an already loaded pack changes
/// nothing, as with a JS `Set`.
pub fn mark_loaded<'a>(loaded_packs: &[&'a str], pack: &'a str) -> Vec<&'a str> {
    let mut next = loaded_packs.to_vec();
    if !next.contains(&pack) {
        next.push(pack);
    }
    next
}

/// The console error logged when a pack's preview fails to load.
pub fn load_error_message(pack: &str) -> String {
    format!("[icon-pack] failed to load the {pack} preview")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_names_align_with_values() {
        assert_eq!(PACK_VALUES.len(), PACK_NAME_KEYS.len());
        assert_eq!(PACK_VALUES, ["material", "remix"]);
    }

    #[test]
    fn preview_renders_for_current_or_loaded_pack() {
        assert!(preview_visible("material", "material", &[]));
        assert!(preview_visible("remix", "material", &["remix"]));
        assert!(!preview_visible("remix", "material", &[]));
        assert!(!preview_visible("remix", "material", &["material"]));
    }

    #[test]
    fn preview_key_tracks_loaded_state() {
        assert_eq!(preview_key("remix", &[]), "remix:false");
        assert_eq!(preview_key("remix", &["remix"]), "remix:true");
    }

    #[test]
    fn opening_list_loads_only_missing_packs() {
        assert_eq!(packs_to_load(&PACK_VALUES, &[]), ["material", "remix"]);
        assert_eq!(packs_to_load(&PACK_VALUES, &["material"]), ["remix"]);
        assert!(packs_to_load(&PACK_VALUES, &["material", "remix"]).is_empty());
    }

    #[test]
    fn mark_loaded_adds_once_without_mutating_input() {
        let loaded = ["material"];
        assert_eq!(mark_loaded(&loaded, "remix"), ["material", "remix"]);
        assert_eq!(loaded, ["material"]);
        assert_eq!(mark_loaded(&loaded, "material"), ["material"]);
    }

    #[test]
    fn load_error_message_names_the_pack() {
        assert_eq!(
            load_error_message("remix"),
            "[icon-pack] failed to load the remix preview"
        );
    }
}
