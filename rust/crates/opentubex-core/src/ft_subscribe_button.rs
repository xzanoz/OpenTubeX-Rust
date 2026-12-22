//! The subscribe button's pure rules, ported from
//! `src/renderer/components/FtSubscribeButton/FtSubscribeButton.vue`:
//! which toggles are enabled, the profile display order, the
//! subscribed-elsewhere list, and the dropdown geometry.
//!
//! Caller boundary: the caller owns the store, the DOM, i18n, and
//! popup placement. It passes profile ids, subscription membership,
//! and measured widths in, and renders with the decisions returned
//! here. Channel settings normalization and feed types stay with
//! their own helpers.

/// Prop defaults from the component definition.
pub const DEFAULT_HIDE_PROFILE_DROPDOWN_TOGGLE: bool = false;
pub const DEFAULT_OPEN_DROPDOWN_ON_SUBSCRIBE: bool = true;
pub const DEFAULT_COMPACT: bool = false;
/// How long the just-toggled state lasts after subscribing changes.
pub const JUST_TOGGLED_MS: u64 = 400;
/// The options dropdown keeps this margin from the viewport edges and
/// is at most this wide.
pub const DROPDOWN_VIEWPORT_MARGIN: f64 = 8.0;
pub const DROPDOWN_MAX_WIDTH: f64 = 340.0;
/// The dropdown sits this far below its trigger.
pub const DROPDOWN_TRIGGER_GAP: f64 = 4.0;

/// The CSS anchor name tying the dropdown to its button instance.
pub fn profile_dropdown_anchor(id: &str) -> String {
    format!("--subscription-{id}")
}

/// The button label: the subscribe or unsubscribe text, with the
/// subscription count appended unless counts are hidden or absent.
pub fn subscribed_text(
    is_subscribed: bool,
    subscribe_label: &str,
    unsubscribe_label: &str,
    subscription_count_text: &str,
    hide_channel_subscriptions: bool,
) -> String {
    let mut text = if is_subscribed {
        unsubscribe_label
    } else {
        subscribe_label
    }
    .to_string();
    if !subscription_count_text.is_empty() && !hide_channel_subscriptions {
        text.push(' ');
        text.push_str(subscription_count_text);
    }
    text
}

/// The profile dropdown toggle shows only with more than one profile
/// in the data scope and the toggle not hidden.
pub fn is_profile_dropdown_enabled(
    hide_profile_dropdown_toggle: bool,
    profile_count: usize,
) -> bool {
    !hide_profile_dropdown_toggle && profile_count > 1
}

/// The group list is always listed (so the first group can be
/// created from here) unless the toggle is hidden.
pub fn is_group_list_enabled(hide_profile_dropdown_toggle: bool) -> bool {
    !hide_profile_dropdown_toggle
}

/// Subscription options need a subscription and a visible toggle.
pub fn is_subscription_options_enabled(
    hide_profile_dropdown_toggle: bool,
    is_subscribed: bool,
) -> bool {
    !hide_profile_dropdown_toggle && is_subscribed
}

/// Unsubscribed channels keep the toggle when there are other
/// profiles, which shows where the channel is subscribed.
pub fn is_options_toggle_enabled(
    subscription_options_enabled: bool,
    profile_dropdown_enabled: bool,
) -> bool {
    subscription_options_enabled || profile_dropdown_enabled
}

/// The notification bell needs upload-notification support, a
/// notification mode other than off, and subscription options.
pub fn is_notification_bell_enabled(
    supports_upload_notifications: bool,
    notification_mode: &str,
    subscription_options_enabled: bool,
) -> bool {
    supports_upload_notifications && notification_mode != "off" && subscription_options_enabled
}

/// Removed videos are tracked on desktop, with the metadata history.
pub fn removed_video_tracking_enabled(
    is_electron: bool,
    track_removed_videos: bool,
    enable_video_metadata_cache: bool,
) -> bool {
    is_electron && track_removed_videos && enable_video_metadata_cache
}

/// `profileDisplayList`: the root profile first, then the active
/// profile when it is not the root, then the other profiles that
/// were subscribed when the menu opened, then the rest. Capturing
/// the subscribed set at open keeps toggling from moving a chip.
pub fn profile_display_order<'a>(
    profile_ids: &[&'a str],
    active_profile_id: &str,
    root_profile_id: &str,
    subscribed_at_open: &[&str],
) -> Vec<&'a str> {
    let mut order = Vec::new();
    if let Some(first) = profile_ids.first() {
        order.push(*first);
    }
    if active_profile_id != root_profile_id {
        if let Some(active) = profile_ids.iter().find(|id| **id == active_profile_id) {
            order.push(*active);
        }
    }
    for subscribed in [true, false] {
        order.extend(
            profile_ids
                .iter()
                .enumerate()
                .filter(|(index, id)| {
                    *index != 0
                        && **id != active_profile_id
                        && subscribed_at_open.contains(id) == subscribed
                })
                .map(|(_, id)| *id),
        );
    }
    order
}

/// `otherSubscribedProfiles`: the other profiles that have the
/// channel while the active one does not. The root profile, which
/// has every channel of the others, is only listed alone, as the
/// fallback when no other profile matches. `channel_profile_ids`
/// holds the profiles whose subscription set contains the channel.
pub fn other_subscribed_profiles<'a>(
    profile_ids: &[&'a str],
    active_profile_id: &str,
    root_profile_id: &str,
    channel_profile_ids: &[&str],
    profile_dropdown_enabled: bool,
    is_subscribed: bool,
) -> Vec<&'a str> {
    if !profile_dropdown_enabled || is_subscribed || channel_profile_ids.is_empty() {
        return Vec::new();
    }
    let profiles: Vec<&str> = profile_ids
        .iter()
        .filter(|id| {
            **id != root_profile_id && **id != active_profile_id && channel_profile_ids.contains(id)
        })
        .copied()
        .collect();
    if profiles.is_empty() {
        profile_ids.first().copied().into_iter().collect()
    } else {
        profiles
    }
}

/// The pre-placement dropdown width: capped, and never wider than
/// the viewport minus both margins.
pub fn dropdown_width(viewport_width: f64) -> f64 {
    DROPDOWN_MAX_WIDTH.min(viewport_width - 2.0 * DROPDOWN_VIEWPORT_MARGIN)
}

/// The pre-placement dropdown left edge: right-aligned to the
/// trigger (left-aligned in RTL), clamped inside the viewport
/// margins. The caller snaps the result to device pixels.
pub fn dropdown_left(
    anchored_left_edge: bool,
    trigger_left: f64,
    trigger_right: f64,
    dropdown_width: f64,
    viewport_width: f64,
) -> f64 {
    let left = if anchored_left_edge {
        trigger_left
    } else {
        trigger_right - dropdown_width
    };
    DROPDOWN_VIEWPORT_MARGIN
        .max(left.min(viewport_width - dropdown_width - DROPDOWN_VIEWPORT_MARGIN))
}

/// The pre-placement dropdown top edge, below the trigger.
pub fn dropdown_top(trigger_bottom: f64) -> f64 {
    DROPDOWN_VIEWPORT_MARGIN.max(trigger_bottom + DROPDOWN_TRIGGER_GAP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_and_label() {
        assert_eq!(profile_dropdown_anchor("v1"), "--subscription-v1");
        assert_eq!(
            subscribed_text(false, "Subscribe", "Unsubscribe", "1.2K", false),
            "Subscribe 1.2K"
        );
        assert_eq!(
            subscribed_text(true, "Subscribe", "Unsubscribe", "1.2K", true),
            "Unsubscribe"
        );
        assert_eq!(
            subscribed_text(true, "Subscribe", "Unsubscribe", "", false),
            "Unsubscribe"
        );
    }

    #[test]
    fn toggle_enablement() {
        assert!(!is_profile_dropdown_enabled(false, 1));
        assert!(is_profile_dropdown_enabled(false, 2));
        assert!(!is_profile_dropdown_enabled(true, 2));
        assert!(is_group_list_enabled(false));
        assert!(!is_group_list_enabled(true));
        assert!(is_subscription_options_enabled(false, true));
        assert!(!is_subscription_options_enabled(false, false));
        assert!(is_options_toggle_enabled(false, true));
        assert!(!is_options_toggle_enabled(false, false));
        assert!(is_notification_bell_enabled(true, "push", true));
        assert!(!is_notification_bell_enabled(true, "off", true));
        assert!(!is_notification_bell_enabled(false, "push", true));
        assert!(removed_video_tracking_enabled(true, true, true));
        assert!(!removed_video_tracking_enabled(false, true, true));
    }

    #[test]
    fn display_order_puts_root_active_then_subscribed() {
        let profiles = ["root", "a", "b", "c"];
        assert_eq!(
            profile_display_order(&profiles, "b", "root", &["c"]),
            ["root", "b", "c", "a"]
        );
        // Active root: no separate active entry.
        assert_eq!(
            profile_display_order(&profiles, "root", "root", &["a"]),
            ["root", "a", "b", "c"]
        );
    }

    #[test]
    fn other_subscribed_profiles_rules() {
        let profiles = ["root", "a", "b"];
        assert_eq!(
            other_subscribed_profiles(&profiles, "a", "root", &["root", "b"], true, false),
            ["b"]
        );
        // Only the root has it: listed alone as the fallback.
        assert_eq!(
            other_subscribed_profiles(&profiles, "a", "root", &["root"], true, false),
            ["root"]
        );
        assert!(other_subscribed_profiles(&profiles, "a", "root", &["b"], true, true).is_empty());
        assert!(other_subscribed_profiles(&profiles, "a", "root", &[], true, false).is_empty());
        assert!(other_subscribed_profiles(&profiles, "a", "root", &["b"], false, false).is_empty());
    }

    #[test]
    fn dropdown_geometry() {
        assert_eq!(dropdown_width(1000.0), 340.0);
        assert_eq!(dropdown_width(300.0), 284.0);
        assert_eq!(dropdown_left(false, 600.0, 700.0, 340.0, 1000.0), 360.0);
        assert_eq!(dropdown_left(true, 4.0, 104.0, 340.0, 1000.0), 8.0);
        assert_eq!(dropdown_left(false, 900.0, 1000.0, 340.0, 1000.0), 652.0);
        assert_eq!(dropdown_top(50.0), 54.0);
        assert_eq!(dropdown_top(0.0), 8.0);
    }
}
