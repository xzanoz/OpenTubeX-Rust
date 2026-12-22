//! Port of the pure decisions in
//! `src/renderer/components/Settings/Data/DataSection.vue`.
//!
//! Caller boundary: rendering `DataSettings` and `StorageSettings`
//! themselves stays with the caller. This module holds the `activeTab`
//! prop contract and which panel the template picks for a value. The
//! Vue validator only warns on a value outside the list; the prop
//! still arrives, and the template's `v-else` sends every value other
//! than `data` to the storage panel.

/// Class of the outer element.
pub const ROOT_CLASS: &str = "settingsCategory";
/// Class of the panel wrapper, whose `display: contents` lets the
/// tab's sections join the category grid.
pub const PANEL_CLASS: &str = "dataStoragePanel";
/// The panel wrapper's `display` value.
pub const PANEL_DISPLAY: &str = "contents";

/// Default `activeTab` when the caller passes none.
pub const DEFAULT_ACTIVE_TAB: &str = "data";
/// Values the prop validator accepts, in source order.
pub const VALID_ACTIVE_TABS: [&str; 2] = ["data", "storage"];

/// The panel the template renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Data,
    Storage,
}

/// Whether the prop validator accepts `active_tab`. Comparison is
/// exact, so case and surrounding whitespace matter.
pub fn is_valid_active_tab(active_tab: &str) -> bool {
    VALID_ACTIVE_TABS.contains(&active_tab)
}

/// Which panel shows: `DataSettings` only for exactly `data`, and
/// `StorageSettings` for `storage` and for any invalid value alike.
pub fn panel_for(active_tab: &str) -> Panel {
    if active_tab == "data" {
        Panel::Data
    } else {
        Panel::Storage
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_two_named_tabs_validate() {
        assert!(is_valid_active_tab("data"));
        assert!(is_valid_active_tab("storage"));
        for invalid in ["", "Data", "DATA", " data", "data ", "storages"] {
            assert!(!is_valid_active_tab(invalid), "{invalid:?}");
        }
    }

    #[test]
    fn invalid_tabs_fall_through_to_storage() {
        assert_eq!(panel_for(DEFAULT_ACTIVE_TAB), Panel::Data);
        assert_eq!(panel_for("storage"), Panel::Storage);
        for invalid in ["", "Data", " data", "other"] {
            assert_eq!(panel_for(invalid), Panel::Storage, "{invalid:?}");
        }
    }
}
