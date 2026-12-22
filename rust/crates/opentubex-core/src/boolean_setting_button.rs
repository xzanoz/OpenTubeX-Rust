//! Port of the pure state decisions in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/BooleanSettingButton.js`.
//!
//! The caller owns Shaka, Vue reactivity/watchers, the DOM, icon
//! rendering, and localization; it passes the current boolean value and
//! resolved labels in and applies the text/aria/icon choices returned
//! here. Empty icon names are treated as absent, matching JS truthiness.
//! There is no JS unit test for this component; the tests below follow
//! the source branches.

/// Classes on the button, after the caller's own class name.
pub const BUTTON_CLASSES: [&str; 2] = ["shaka-no-propagation", "shaka-tooltip"];
pub const LABEL_CLASSES: [&str; 3] = [
    "shaka-overflow-button-label",
    "shaka-overflow-menu-only",
    "shaka-simple-overflow-button-label-inline",
];
pub const CURRENT_STATE_CLASSES: [&str; 2] = ["shaka-current-selection-span", "ft-toggle-state"];
pub const SIZER_CLASS: &str = "ft-toggle-state-sizer";
/// The mapped icon is rendered at this size in a `0 0 24 24` viewBox.
pub const MAPPED_ICON_SIZE: u32 = 24;
pub const MAPPED_ICON_VIEW_BOX: &str = "0 0 24 24";
/// Localization keys for the two states.
pub const ON_KEY: &str = "ON";
pub const OFF_KEY: &str = "OFF";

fn present(name: Option<&str>) -> Option<&str> {
    name.filter(|name| !name.is_empty())
}

/// Which mapped icon to render, or `None` when no icon is mapped (the
/// plain Shaka icon the caller created stays). The active icon replaces
/// the mapped one only while the value is on; the caller resolves the
/// returned name through its icon pack.
pub fn mapped_icon<'a>(
    value: bool,
    mapped_icon: Option<&'a str>,
    active_mapped_icon: Option<&'a str>,
) -> Option<&'a str> {
    let mapped = present(mapped_icon)?;
    match present(active_mapped_icon) {
        Some(active) if value => Some(active),
        _ => Some(mapped),
    }
}

/// Whether an icon watcher exists at all: only a mapped icon is watched
/// (for icon-pack and value changes), and only then is the rendered icon
/// cleared on release.
pub fn watches_icon(mapped_icon: Option<&str>) -> bool {
    present(mapped_icon).is_some()
}

/// The value a click writes: the negation of the current value. The
/// button does not change its own state; the watcher re-renders when
/// the setting actually changes.
pub fn click_value(value: bool) -> bool {
    !value
}

/// The localized strings for one render.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalizedStrings {
    pub name: String,
    /// The current state's label (`ON` when on, `OFF` when off).
    pub current_state: String,
    /// The other state's label, in the hidden sizer that keeps the
    /// toggle width stable across states.
    pub sizer: String,
    pub aria_label: String,
    pub aria_pressed: &'static str,
}

pub fn localized_strings(
    value: bool,
    label: &str,
    on_label: &str,
    off_label: &str,
) -> LocalizedStrings {
    let (current, sizer) = if value {
        (on_label, off_label)
    } else {
        (off_label, on_label)
    };
    LocalizedStrings {
        name: label.to_string(),
        current_state: current.to_string(),
        sizer: sizer.to_string(),
        aria_label: label.to_string(),
        aria_pressed: if value { "true" } else { "false" },
    }
}

/// The button hides (`shaka-hidden`) while a submenu is open.
pub fn hidden(is_sub_menu_opened: bool) -> bool {
    is_sub_menu_opened
}

/// What release must tear down: the value watcher always, the icon
/// watcher and its rendered icon only when an icon was mapped. The menu
/// switch and the Shaka element itself are always released too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReleasePlan {
    pub stop_value_watch: bool,
    pub stop_icon_watch: bool,
    pub clear_rendered_icon: bool,
}

pub fn release_plan(mapped_icon: Option<&str>) -> ReleasePlan {
    let icon = watches_icon(mapped_icon);
    ReleasePlan {
        stop_value_watch: true,
        stop_icon_watch: icon,
        clear_rendered_icon: icon,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_icon_replaces_mapped_only_while_on() {
        assert_eq!(mapped_icon(true, Some("moon"), Some("sun")), Some("sun"));
        assert_eq!(mapped_icon(false, Some("moon"), Some("sun")), Some("moon"));
        assert_eq!(mapped_icon(true, Some("moon"), None), Some("moon"));
        assert_eq!(mapped_icon(true, None, Some("sun")), None);
        assert_eq!(mapped_icon(true, Some(""), Some("sun")), None);
        assert_eq!(mapped_icon(true, Some("moon"), Some("")), Some("moon"));
    }

    #[test]
    fn localized_strings_swap_current_and_sizer() {
        let on = localized_strings(true, "Ambient mode", "On", "Off");
        assert_eq!(on.name, "Ambient mode");
        assert_eq!(on.current_state, "On");
        assert_eq!(on.sizer, "Off");
        assert_eq!(on.aria_label, "Ambient mode");
        assert_eq!(on.aria_pressed, "true");
        let off = localized_strings(false, "Ambient mode", "On", "Off");
        assert_eq!(off.current_state, "Off");
        assert_eq!(off.sizer, "On");
        assert_eq!(off.aria_pressed, "false");
    }

    #[test]
    fn click_visibility_and_release() {
        assert!(click_value(false));
        assert!(!click_value(true));
        assert!(hidden(true));
        assert!(!hidden(false));
        assert_eq!(
            release_plan(Some("moon")),
            ReleasePlan {
                stop_value_watch: true,
                stop_icon_watch: true,
                clear_rendered_icon: true,
            }
        );
        assert_eq!(
            release_plan(None),
            ReleasePlan {
                stop_value_watch: true,
                stop_icon_watch: false,
                clear_rendered_icon: false,
            }
        );
        assert!(!watches_icon(Some("")));
    }
}
