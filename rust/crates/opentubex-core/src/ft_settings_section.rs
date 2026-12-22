//! Port of `src/renderer/components/FtSettingsSection/FtSettingsSection.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the section, the title icon, the synced
//! setting indicator, and the default slot stay with the caller. There
//! is no JS unit test for this component; the tests below follow the
//! source branches.

/// The root element's class.
pub const ROOT_CLASS: &str = "settingsSection";

/// The title heading's class.
pub const TITLE_CLASS: &str = "sectionTitle";

/// The body wrapper's class; the body and its slot always render, even
/// when the title is hidden.
pub const BODY_CLASS: &str = "sectionBody";

/// What the title heading shows besides the title text itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleState {
    /// Whether the icon span renders (`v-if="icon"`).
    pub shows_icon: bool,
    /// The `:setting-keys="[syncSettingKey]"` for the synced setting
    /// indicator, present only when the indicator renders.
    pub sync_setting_keys: Option<Vec<String>>,
}

/// The heading decision. `hide_title` removes the whole heading, icon
/// and sync indicator included. The `icon` prop defaults to `null`; an
/// empty array is truthy in JavaScript, so it still shows the icon span.
/// `sync_setting_key` defaults to `''`, which is falsy and hides the
/// indicator; any non-empty key shows it.
pub fn title_state(
    hide_title: bool,
    icon: Option<&[&str]>,
    sync_setting_key: &str,
) -> Option<TitleState> {
    if hide_title {
        return None;
    }
    Some(TitleState {
        shows_icon: icon.is_some(),
        sync_setting_keys: if sync_setting_key.is_empty() {
            None
        } else {
            Some(vec![sync_setting_key.to_string()])
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_title_removes_icon_and_indicator_too() {
        assert_eq!(title_state(true, Some(&["fas", "gear"]), "autoplay"), None);
        assert_eq!(title_state(true, None, ""), None);
    }

    #[test]
    fn icon_shows_for_any_non_null_prop() {
        let state = title_state(false, Some(&["fas", "gear"]), "").expect("title shown");
        assert!(state.shows_icon);
        // [] is truthy in JavaScript, unlike the null default.
        let state = title_state(false, Some(&[]), "").expect("title shown");
        assert!(state.shows_icon);
        let state = title_state(false, None, "").expect("title shown");
        assert!(!state.shows_icon);
    }

    #[test]
    fn sync_indicator_needs_a_non_empty_key() {
        let state = title_state(false, None, "autoplayVideos").expect("title shown");
        assert_eq!(
            state.sync_setting_keys,
            Some(vec!["autoplayVideos".to_string()])
        );
        let state = title_state(false, None, "").expect("title shown");
        assert_eq!(state.sync_setting_keys, None);
    }

    #[test]
    fn template_constants() {
        assert_eq!(std::hint::black_box(ROOT_CLASS), "settingsSection");
        assert_eq!(std::hint::black_box(TITLE_CLASS), "sectionTitle");
        assert_eq!(std::hint::black_box(BODY_CLASS), "sectionBody");
    }
}
