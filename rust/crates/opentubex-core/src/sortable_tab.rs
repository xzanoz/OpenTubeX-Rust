//! Pure decisions of `src/renderer/components/TabBar/SortableTab.vue`.
//!
//! Caller boundary: Vue props/reactivity, store getters, accent-color and
//! avatar/icon lookup, media-coordinator calls, i18n and event emission stay
//! with the caller. It hands in tab flags and event facts.

pub const TAB_BAR_POSITIONS: [&str; 4] = ["top", "bottom", "left", "right"];
pub const EMITS: [&str; 4] = ["activate", "press", "close", "middleClick"];
pub const DEFAULT_CLOSE_LABEL: &str = "Close Tab";
pub const DEFAULT_TAB_BAR_POSITION: &str = "top";
pub const GROUP_COLOR_FALLBACK: &str = "var(--secondary-text-color)";
pub const ACCENT_MIX_PERCENT: u32 = 18;
pub const ACCENT_BORDER_MIX_PERCENT: u32 = 55;
pub const TAB_HEIGHT_PX: u32 = 30;
pub const MIN_TAB_WIDTH_PX: u32 = 100;
pub const MAX_TAB_WIDTH_PX: u32 = 200;

pub fn valid_tab_bar_position(value: &str) -> bool {
    TAB_BAR_POSITIONS.contains(&value)
}

/// Loading shows everywhere except the home/subscriptions routes, which
/// render their own state: `/^\/(?:subscriptions\/?)?$/i`.
pub fn show_loading_indicator(is_loading: bool, route_path: Option<&str>) -> bool {
    if !is_loading {
        return false;
    }
    let path = route_path.unwrap_or("").to_ascii_lowercase();
    !matches!(path.as_str(), "/" | "/subscriptions" | "/subscriptions/")
}
pub fn show_loading_dot(show_loading: bool, indicator_setting: &str) -> bool {
    show_loading && indicator_setting == "dot"
}

#[derive(Debug, Default, Clone, Copy)]
pub struct TabClassInput {
    pub is_active: bool,
    pub show_loading: bool,
    pub is_unloaded: bool,
    pub is_playing: bool,
    pub is_pinned: bool,
    pub has_tab_color: bool,
    pub has_group: bool,
    pub is_group_end: bool,
    pub is_selected: bool,
    pub is_dragging: bool,
    pub is_settling: bool,
    pub suppress_transition: bool,
    pub vertical: bool,
    pub bottom: bool,
}

/// Class names in the source's object order.
pub fn tab_classes(input: TabClassInput) -> Vec<&'static str> {
    let flags = [
        ("active", input.is_active),
        ("loading", input.show_loading),
        ("unloaded", input.is_unloaded),
        ("playing", input.is_playing),
        ("pinned", input.is_pinned),
        ("colored", input.has_tab_color),
        ("grouped", input.has_group),
        ("groupEnd", input.is_group_end),
        ("selected", input.is_selected),
        ("dragging", input.is_dragging),
        ("settling", input.is_settling),
        ("noTransition", input.suppress_transition),
        ("vertical", input.vertical),
        ("bottom", input.bottom),
    ];
    flags
        .into_iter()
        .filter(|(_, on)| *on)
        .map(|(name, _)| name)
        .collect()
}

/// Empty or missing group colors fall back to the secondary text color.
pub fn group_color(color: Option<&str>) -> &str {
    color
        .filter(|c| !c.is_empty())
        .unwrap_or(GROUP_COLOR_FALLBACK)
}

/// Dragged tabs are moved by the tab bar itself, so no transform is set;
/// a zero offset also clears it.
pub fn tab_transform(offset: f64, vertical: bool, is_dragging: bool) -> Option<String> {
    if is_dragging || offset == 0.0 {
        return None;
    }
    let translation = if vertical {
        format!("0, {offset}px")
    } else {
        format!("{offset}px, 0")
    };
    Some(format!("translate3d({translation}, 0)"))
}

/// Title plus incognito / auto-unloaded notes, joined with an em dash.
/// The note texts are localized by the caller.
pub fn accessible_title(
    title: &str,
    incognito_note: Option<&str>,
    unloaded_note: Option<&str>,
) -> String {
    let mut parts = vec![title];
    if let Some(note) = incognito_note {
        parts.push(note);
    }
    if let Some(note) = unloaded_note {
        parts.push(note);
    }
    parts.join(" \u{2014} ")
}

pub fn show_icon_container(
    show_loading_dot: bool,
    show_icon: bool,
    has_avatar_or_page_icon: bool,
) -> bool {
    !show_loading_dot && show_icon && has_avatar_or_page_icon
}

/// Icon playback toggling is opt-in and only for playing/paused tabs.
pub fn toggle_playback_state(setting_enabled: bool, playback_state: Option<&str>) -> Option<&str> {
    if !setting_enabled {
        return None;
    }
    playback_state.filter(|state| matches!(*state, "playing" | "paused"))
}
pub fn playback_indicator_icon(
    toggle_state: Option<&str>,
    is_playing: bool,
) -> Option<(&'static str, &'static str)> {
    match toggle_state {
        Some("paused") => Some(("fas", "pause")),
        Some("playing") => Some(("fas", "play")),
        _ if is_playing => Some(("fas", "play")),
        _ => None,
    }
}
/// Aria label key of the playback toggle button.
pub fn playback_toggle_label_key(toggle_state: Option<&str>) -> &'static str {
    if toggle_state == Some("playing") {
        "Video.Player.Scroll Mini Player.Pause"
    } else {
        "Video.Player.Scroll Mini Player.Play"
    }
}

/// Space/Enter on the toggle must not reach the player's shortcuts.
pub fn stop_activation_key(key: &str) -> bool {
    key == " " || key == "Enter"
}

/// Mouse presses switch tabs on press, like browsers; touch/pen, modified
/// clicks and the switch-on-release preference keep switching on click.
pub fn press_on_pointer_down(
    switch_on_release: bool,
    pointer_type: &str,
    button: i32,
    shift: bool,
    ctrl: bool,
    meta: bool,
    alt: bool,
) -> bool {
    !switch_on_release && pointer_type == "mouse" && button == 0 && !shift && !ctrl && !meta && !alt
}
pub fn is_middle_click(button: i32) -> bool {
    button == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_indicator_routes() {
        assert!(valid_tab_bar_position("left"));
        assert!(!valid_tab_bar_position("middle"));
        assert!(!show_loading_indicator(true, Some("/")));
        assert!(!show_loading_indicator(true, Some("/Subscriptions/")));
        assert!(show_loading_indicator(true, Some("/watch")));
        assert!(show_loading_indicator(true, None));
        assert!(!show_loading_indicator(false, Some("/watch")));
        assert!(show_loading_dot(true, "dot"));
        assert!(!show_loading_dot(true, "bar"));
    }

    #[test]
    fn classes_and_style() {
        let input = TabClassInput {
            is_active: true,
            has_group: true,
            bottom: true,
            ..Default::default()
        };
        assert_eq!(tab_classes(input), ["active", "grouped", "bottom"]);
        assert_eq!(group_color(None), GROUP_COLOR_FALLBACK);
        assert_eq!(group_color(Some("")), GROUP_COLOR_FALLBACK);
        assert_eq!(group_color(Some("red")), "red");
        assert_eq!(
            tab_transform(12.0, false, false).as_deref(),
            Some("translate3d(12px, 0, 0)")
        );
        assert_eq!(
            tab_transform(-3.0, true, false).as_deref(),
            Some("translate3d(0, -3px, 0)")
        );
        assert_eq!(tab_transform(12.0, false, true), None);
        assert_eq!(tab_transform(0.0, false, false), None);
    }

    #[test]
    fn title_icon_and_playback() {
        assert_eq!(accessible_title("Video", None, None), "Video");
        assert_eq!(
            accessible_title("Video", Some("Incognito Tab"), Some("Unloaded")),
            "Video \u{2014} Incognito Tab \u{2014} Unloaded"
        );
        assert!(show_icon_container(false, true, true));
        assert!(!show_icon_container(true, true, true));
        assert_eq!(toggle_playback_state(false, Some("playing")), None);
        assert_eq!(toggle_playback_state(true, Some("paused")), Some("paused"));
        assert_eq!(toggle_playback_state(true, Some("ended")), None);
        assert_eq!(
            playback_indicator_icon(Some("paused"), true),
            Some(("fas", "pause"))
        );
        assert_eq!(playback_indicator_icon(None, true), Some(("fas", "play")));
        assert_eq!(playback_indicator_icon(None, false), None);
        assert!(playback_toggle_label_key(Some("playing")).ends_with("Pause"));
        assert!(playback_toggle_label_key(Some("paused")).ends_with("Play"));
    }

    #[test]
    fn pointer_rules() {
        assert!(stop_activation_key(" "));
        assert!(stop_activation_key("Enter"));
        assert!(!stop_activation_key("a"));
        assert!(press_on_pointer_down(
            false, "mouse", 0, false, false, false, false
        ));
        assert!(!press_on_pointer_down(
            true, "mouse", 0, false, false, false, false
        ));
        assert!(!press_on_pointer_down(
            false, "touch", 0, false, false, false, false
        ));
        assert!(!press_on_pointer_down(
            false, "mouse", 0, false, true, false, false
        ));
        assert!(is_middle_click(1));
        assert!(!is_middle_click(0));
    }
}
