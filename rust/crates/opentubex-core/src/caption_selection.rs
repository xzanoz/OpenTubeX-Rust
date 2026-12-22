//! Port of `src/renderer/components/FtShakaVideoPlayer/player-components/CaptionSelection.js`.
//! Shaka/DOM construction, focus, scrollbars, and selection callbacks stay
//! with the caller; this module holds the pure visibility/signature rules.

pub const STYLE_MENU_CLASS: &str = "ft-caption-style-menu";
pub const CHOICES_CLASS: &str = "ft-caption-list-options";
pub const ACTIONS_CLASS: &str = "ft-caption-actions";
pub const ACTIONS_SIZE_PROPERTY: &str = "--ft-caption-actions-size";
pub const OPTIONS_BUTTON_CLASS: &str = "ft-caption-options-button";
pub const LOAD_FILE_BUTTON_CLASS: &str = "ft-caption-load-file-button";
pub const TRANSLATION_BUTTON_CLASS: &str = "ft-caption-auto-translate-button";
pub const SECONDARY_BUTTON_CLASS: &str = "ft-caption-secondary-button";
pub const CHOSEN_ITEM_CLASS: &str = "shaka-chosen-item";
pub const HIDDEN_CLASS: &str = "shaka-hidden";
/// Player events that refresh the captions button display.
pub const BUTTON_DISPLAY_EVENTS: [&str; 5] = [
    "loading",
    "loaded",
    "unloading",
    "textchanged",
    "trackschanged",
];

/// The style group's own overflow button is always hidden; it is opened
/// from the captions menu instead.
pub fn style_group_button_hidden() -> bool {
    true
}

/// A submenu event is handled only for submenus in our own container;
/// `same_container` is `None` when the event has no container.
pub fn handles_submenu_event(same_container: Option<bool>) -> bool {
    same_container.is_none_or(|same| same)
}

/// Rebuild signature of an options submenu: `key\0label` per choice,
/// joined with newlines. A changed signature rebuilds the buttons.
pub fn choices_signature(choices: &[(&str, &str)]) -> String {
    choices
        .iter()
        .map(|(key, label)| format!("{key}\0{label}"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn needs_rebuild(previous_signature: &str, choices: &[(&str, &str)]) -> bool {
    choices_signature(choices) != previous_signature
}

/// Key of an auto-translate choice.
pub fn translation_choice_key(id: &str, url: &str) -> String {
    format!("{id}\0{url}")
}

/// Keys of the secondary-caption choices: Off first (empty key), then URLs.
pub fn secondary_choice_keys(urls: &[&str]) -> Vec<String> {
    let mut keys = vec![String::new()];
    keys.extend(urls.iter().map(|url| url.to_string()));
    keys
}

pub fn aria_selected(selected: bool) -> &'static str {
    if selected {
        "true"
    } else {
        "false"
    }
}

/// `shaka-hidden` is toggled on when the menu is not visible.
pub fn menu_hidden(visible: bool) -> bool {
    !visible
}

/// A rebuilt menu child is moved into the choices list when it is a button
/// other than the back and options buttons.
pub fn is_rebuilt_choice(is_button: bool, is_back_button: bool, is_options_button: bool) -> bool {
    is_button && !is_back_button && !is_options_button
}

pub fn translation_menu_available(translation_count: usize) -> bool {
    translation_count > 0
}

/// The captions button hides while its submenu is open, or when there are
/// no tracks and no local subtitle file can be loaded either.
pub fn captions_button_hidden(
    submenu_opened: bool,
    has_tracks: bool,
    local_file_available: bool,
) -> bool {
    submenu_opened || (!has_tracks && !local_file_available)
}

/// The style options button hides without tracks or caption styles.
pub fn options_button_hidden(has_tracks: bool, captions_styles: bool) -> bool {
    !has_tracks || !captions_styles
}

/// The choices scroll range is clamped only while the menu is shown.
pub fn should_clamp_choices_scroll(menu_hidden: bool) -> bool {
    !menu_hidden
}

/// The actions size property is only set from a positive measurement.
pub fn actions_size_px(measured_block_size: f64) -> Option<String> {
    if measured_block_size > 0.0 {
        Some(format!("{measured_block_size}px"))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_and_keys() {
        let choices = [("a", "English"), ("b", "Dutch")];
        assert_eq!(choices_signature(&choices), "a\0English\nb\0Dutch");
        assert!(!needs_rebuild("a\0English\nb\0Dutch", &choices));
        assert!(needs_rebuild("", &choices));
        assert!(needs_rebuild("a\0English", &choices));
        assert_eq!(translation_choice_key("id1", "http://x"), "id1\0http://x");
        assert_eq!(
            secondary_choice_keys(&["http://a", "http://b"]),
            vec!["", "http://a", "http://b"]
        );
    }

    #[test]
    fn visibility_rules() {
        assert!(style_group_button_hidden());
        assert!(handles_submenu_event(None));
        assert!(handles_submenu_event(Some(true)));
        assert!(!handles_submenu_event(Some(false)));
        assert!(menu_hidden(false));
        assert!(!menu_hidden(true));
        assert!(captions_button_hidden(true, true, true));
        assert!(captions_button_hidden(false, false, false));
        assert!(!captions_button_hidden(false, false, true));
        assert!(!captions_button_hidden(false, true, false));
        assert!(options_button_hidden(false, true));
        assert!(options_button_hidden(true, false));
        assert!(!options_button_hidden(true, true));
        assert!(should_clamp_choices_scroll(false));
        assert!(!should_clamp_choices_scroll(true));
    }

    #[test]
    fn choice_and_selection_rules() {
        assert!(is_rebuilt_choice(true, false, false));
        assert!(!is_rebuilt_choice(true, true, false));
        assert!(!is_rebuilt_choice(true, false, true));
        assert!(!is_rebuilt_choice(false, false, false));
        assert!(translation_menu_available(1));
        assert!(!translation_menu_available(0));
        assert_eq!(aria_selected(true), "true");
        assert_eq!(aria_selected(false), "false");
        assert_eq!(actions_size_px(42.0).as_deref(), Some("42px"));
        assert_eq!(actions_size_px(0.0), None);
    }
}
