//! Pure rules of
//! `src/renderer/components/PlatformFollowButton/PlatformFollowButton.vue`,
//! the follow/unfollow button for platform channels, with a
//! Twitch live-autoplay options dropdown on desktop.
//!
//! Caller boundary: Vue rendering and reactivity, the store,
//! follow/unfollow requests, the confirmation prompt, toasts,
//! popup placement measurement, and focus handling stay with the
//! caller. This module decides the button's face, the toggle
//! flow's guards, the autoplay list update, and the dropdown's
//! initial geometry.

/// The followed state's icon.
pub const FOLLOWING_ICON: [&str; 2] = ["fas", "check"];
/// The not-followed state's icon.
pub const FOLLOW_ICON: [&str; 2] = ["fas", "user-plus"];
/// The autoplay option's icon.
pub const AUTOPLAY_ICON: [&str; 2] = ["fas", "circle-play"];
/// Store action updating the Twitch autoplay-live channel IDs.
pub const AUTOPLAY_ACTION: &str = "updateTwitchAutoplayLiveChannels";
/// The only platform with follow options.
pub const OPTIONS_PLATFORM: &str = "twitch";
/// Margin kept between the dropdown and the viewport edge, also
/// its initial left/top before placement.
pub const DROPDOWN_MARGIN_PX: f64 = 8.0;
/// Widest the dropdown is prepared at.
pub const DROPDOWN_MAX_WIDTH_PX: f64 = 340.0;
/// Gap between the button and the prepared dropdown top.
pub const DROPDOWN_TOP_GAP_PX: f64 = 4.0;

/// Whether the button has the options dropdown: only the desktop
/// app plays followed Twitch channels' live streams on its own,
/// as the mobile apps do not run in the background, and only
/// while followed. Unfollowing leaves no options.
pub fn has_options(is_electron: bool, platform: &str, followed: bool) -> bool {
    is_electron && platform == OPTIONS_PLATFORM && followed
}

/// The plain button's face: filled until followed, then tonal,
/// like the subscribe button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonFace {
    pub label_key: &'static str,
    pub icon: &'static str,
    pub variant: &'static str,
}

/// Picks the face from the followed state.
pub fn button_face(followed: bool) -> ButtonFace {
    if followed {
        ButtonFace {
            label_key: "Subscriptions.Platforms.Following",
            icon: "check",
            variant: "tonal",
        }
    } else {
        ButtonFace {
            label_key: "Subscriptions.Platforms.Follow",
            icon: "user-plus",
            variant: "filled",
        }
    }
}

/// Whether a toggle click starts: never while busy. The guard is
/// checked again after the unfollow confirmation, since another
/// toggle may have started meanwhile.
pub fn toggle_starts(busy: bool) -> bool {
    !busy
}

/// Whether unfollowing asks for confirmation first: only when
/// currently followed, naming the channel.
pub fn confirms_unfollow(followed: bool) -> bool {
    followed
}

/// What the toggle does once confirmed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleAction {
    /// Unfollow the named channel, unless it was unfollowed
    /// elsewhere meanwhile.
    Unfollow,
    /// Follow; a `null` result toasts "Channel Not Found".
    Follow,
    /// Already unfollowed elsewhere: do nothing.
    Nothing,
}

/// Picks the action from the state at confirmation time and
/// whether the channel is still followed when the work starts.
pub fn toggle_action(was_followed: bool, still_followed: bool) -> ToggleAction {
    if was_followed {
        if still_followed {
            ToggleAction::Unfollow
        } else {
            ToggleAction::Nothing
        }
    } else {
        ToggleAction::Follow
    }
}

/// The toast key for a toggle outcome: a follow that found no
/// channel, or any failure to load. `None` toasts nothing.
pub fn toggle_toast_key(follow_found_nothing: bool, failed: bool) -> Option<&'static str> {
    if failed {
        Some("Subscriptions.Platforms.Channel Could Not Be Loaded")
    } else if follow_found_nothing {
        Some("Subscriptions.Platforms.Channel Not Found")
    } else {
        None
    }
}

/// Whether live streams of the followed channel autoplay: the
/// channel must be followed and listed.
pub fn autoplays_live(followed_id: Option<&str>, autoplay_ids: &[&str]) -> bool {
    match followed_id {
        Some(id) => autoplay_ids.contains(&id),
        None => false,
    }
}

/// The autoplay ID list after toggling one channel: enabling
/// moves it to the end without duplicates, disabling removes it.
/// `None` when there is no followed channel to toggle.
pub fn update_autoplay_ids<'a>(
    ids: &[&'a str],
    followed_id: Option<&'a str>,
    enabled: bool,
) -> Option<Vec<&'a str>> {
    let id = followed_id?;
    let mut next: Vec<&str> = ids.iter().copied().filter(|item| *item != id).collect();
    if enabled {
        next.push(id);
    }
    Some(next)
}

/// The dropdown anchor name for a component instance ID.
pub fn anchor_name(id: &str) -> String {
    format!("--platform-follow-{id}")
}

/// Whether the options use the phone bottom sheet: decided from
/// the layout at the moment they open. Phones show the options
/// in a bottom sheet; elsewhere the sheet is only a wrapper.
pub fn opens_as_sheet(phone_layout: bool) -> bool {
    phone_layout
}

/// Whether losing options or tab presentation closes the options:
/// the dropdown renders outside the page, so it would stay open
/// over the tab switched to.
pub fn closes_options(has_options_now: bool, tab_presented: Option<bool>) -> bool {
    !has_options_now || tab_presented == Some(false)
}

/// How closing behaves: the sheet closes with its animation and
/// restores focus itself; the dropdown closes at once and focus
/// returns to its toggle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseMode {
    Sheet,
    Dropdown,
}

/// Picks the close mode.
pub fn close_mode(options_sheet: bool) -> CloseMode {
    if options_sheet {
        CloseMode::Sheet
    } else {
        CloseMode::Dropdown
    }
}

/// Whether focus leaving closes the dropdown: only when focus
/// lands outside both the button and the dropdown, and never in
/// sheet mode.
pub fn focus_out_closes(options_sheet: bool, next_inside: bool) -> bool {
    !options_sheet && !next_inside
}

/// The prepared dropdown position below the button, before it
/// measures itself. Returns `(left, top)` in CSS pixels, before
/// the caller's device-pixel snapping.
pub fn prepare_position(
    viewport_width: f64,
    trigger_left: f64,
    trigger_right: f64,
    trigger_bottom: f64,
    rtl: bool,
) -> (f64, f64) {
    let margin = DROPDOWN_MARGIN_PX;
    let width = DROPDOWN_MAX_WIDTH_PX.min(viewport_width - 2.0 * margin);
    let left = if rtl {
        trigger_left
    } else {
        trigger_right - width
    };
    let left = margin.max(left.min(viewport_width - width - margin));
    let top = margin.max(trigger_bottom + DROPDOWN_TOP_GAP_PX);
    (left, top)
}

/// Whether a placement result may still apply: only the latest
/// request while the options remain open.
pub fn accepts_placement(request: u64, current_request: u64, options_open: bool) -> bool {
    request == current_request && options_open
}

/// Whether the placed dropdown opens above the button.
pub fn opens_above(side: &str) -> bool {
    side == "top"
}

/// The dropdown's max block size style value from a placement:
/// `None` leaves it unset.
pub fn max_block_size(max_height: Option<f64>) -> Option<String> {
    max_height.map(|height| format!("{height}px"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_only_for_desktop_twitch_followed() {
        assert!(has_options(true, "twitch", true));
        assert!(!has_options(false, "twitch", true));
        assert!(!has_options(true, "peertube", true));
        assert!(!has_options(true, "twitch", false));
    }

    #[test]
    fn button_faces() {
        assert_eq!(button_face(false).variant, "filled");
        assert_eq!(button_face(false).icon, "user-plus");
        assert_eq!(button_face(true).variant, "tonal");
        assert_eq!(button_face(true).icon, "check");
    }

    #[test]
    fn toggle_guards_and_actions() {
        assert!(toggle_starts(false));
        assert!(!toggle_starts(true));
        assert!(confirms_unfollow(true));
        assert!(!confirms_unfollow(false));
        assert_eq!(toggle_action(true, true), ToggleAction::Unfollow);
        assert_eq!(toggle_action(true, false), ToggleAction::Nothing);
        assert_eq!(toggle_action(false, false), ToggleAction::Follow);
        assert_eq!(
            toggle_toast_key(true, false),
            Some("Subscriptions.Platforms.Channel Not Found")
        );
        assert_eq!(
            toggle_toast_key(false, true),
            Some("Subscriptions.Platforms.Channel Could Not Be Loaded")
        );
        assert_eq!(toggle_toast_key(false, false), None);
    }

    #[test]
    fn autoplay_list_updates() {
        assert!(autoplays_live(Some("a"), &["a", "b"]));
        assert!(!autoplays_live(Some("c"), &["a", "b"]));
        assert!(!autoplays_live(None, &["a"]));
        // Enabling appends once, at the end.
        assert_eq!(
            update_autoplay_ids(&["a", "b"], Some("a"), true),
            Some(vec!["b", "a"])
        );
        assert_eq!(
            update_autoplay_ids(&["a"], Some("b"), true),
            Some(vec!["a", "b"])
        );
        assert_eq!(
            update_autoplay_ids(&["a", "b"], Some("a"), false),
            Some(vec!["b"])
        );
        assert_eq!(update_autoplay_ids(&["a"], None, true), None);
    }

    #[test]
    fn sheet_close_and_focus_rules() {
        assert_eq!(anchor_name("r1"), "--platform-follow-r1");
        assert!(opens_as_sheet(true));
        assert!(!opens_as_sheet(false));
        assert!(closes_options(false, Some(true)));
        assert!(closes_options(true, Some(false)));
        assert!(!closes_options(true, Some(true)));
        assert!(!closes_options(true, None));
        assert_eq!(close_mode(true), CloseMode::Sheet);
        assert_eq!(close_mode(false), CloseMode::Dropdown);
        assert!(focus_out_closes(false, false));
        assert!(!focus_out_closes(false, true));
        assert!(!focus_out_closes(true, false));
    }

    #[test]
    fn prepared_position_geometry() {
        // Wide viewport, LTR: right-aligned under the button.
        assert_eq!(
            prepare_position(1200.0, 800.0, 1000.0, 100.0, false),
            (660.0, 104.0)
        );
        // RTL anchors at the trigger's left edge.
        assert_eq!(
            prepare_position(1200.0, 800.0, 1000.0, 100.0, true),
            (800.0, 104.0)
        );
        // Narrow viewport clamps inside the margins.
        assert_eq!(
            prepare_position(360.0, 300.0, 352.0, 40.0, false),
            (12.0, 44.0)
        );
        assert_eq!(
            prepare_position(320.0, 260.0, 312.0, 40.0, false),
            (8.0, 44.0)
        );
        // A trigger near the top still respects the margin.
        assert_eq!(
            prepare_position(1200.0, 100.0, 300.0, 0.0, false),
            (8.0, 8.0)
        );
    }

    #[test]
    fn placement_acceptance() {
        assert!(accepts_placement(2, 2, true));
        assert!(!accepts_placement(1, 2, true));
        assert!(!accepts_placement(2, 2, false));
        assert!(opens_above("top"));
        assert!(!opens_above("bottom"));
        assert_eq!(max_block_size(Some(480.0)), Some("480px".to_string()));
        assert_eq!(max_block_size(None), None);
    }
}
