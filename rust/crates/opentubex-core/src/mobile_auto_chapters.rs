//! Port of the `autoOpenChapters` row in
//! `src/renderer/components/Settings/Playback/PlayerSettings.vue`, reduced
//! to its `v-if="!IS_CAPACITOR"` condition. The unit test below mirrors
//! `tests/unit/mobile-auto-chapters.test.mjs`.

pub const SETTING: &str = "autoOpenChapters";
pub const TITLE_KEY: &str = "Settings.Player Settings.Automatically Open Chapters";

/// Whether the "Automatically Open Chapters" switch row is shown.
pub fn auto_open_chapters_visible(is_capacitor: bool) -> bool {
    !is_capacitor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatically_open_chapters_is_hidden_on_android() {
        assert!(!auto_open_chapters_visible(true));
        assert!(auto_open_chapters_visible(false));
    }
}
