//! Pure template decisions of
//! `src/renderer/components/SubscriptionChannelErrors/SubscriptionChannelErrors.vue`.
//! Row building/sorting lives in `subscription_channel_errors`;
//! this module covers the header, per-row action, and lifecycle
//! predicates the template and watchers use.
//!
//! Caller boundary: Vue rendering, i18n, the store, clipboard,
//! toasts, focus movement, tab presentation, and shown-box
//! registration stay with the caller.

/// Summary text is announced only when rows exist; the element
/// itself stays mounted for screen readers either way.
pub fn summary_shown(row_count: usize) -> bool {
    row_count > 0
}

/// Root gets the `hasErrors` class under the same condition.
pub fn has_errors_class(row_count: usize) -> bool {
    row_count > 0
}

/// Which primary action a row offers: unavailable channels get the
/// subscribe/unsubscribe decision, others a retry button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowAction {
    SubscribeDecision,
    Retry,
}

pub fn row_action(unavailable: bool) -> RowAction {
    if unavailable {
        RowAction::SubscribeDecision
    } else {
        RowAction::Retry
    }
}

/// Reason line: unavailable channels show the fixed "does not
/// exist" message (technical reasons stay in copied details),
/// others join their reasons with newlines.
pub fn reason_text(unavailable: bool, reasons: &[&str], unavailable_message: &str) -> String {
    if unavailable {
        unavailable_message.to_string()
    } else {
        reasons.join("\n")
    }
}

/// Toggle label/icon keys for the expanded state.
pub fn toggle_label_key(expanded: bool) -> &'static str {
    if expanded {
        "Subscriptions.Channel Errors.Show Fewer"
    } else {
        "Subscriptions.Channel Errors.Show All"
    }
}

pub fn toggle_icon(expanded: bool) -> &'static str {
    if expanded {
        "angle-up"
    } else {
        "angle-down"
    }
}

/// Aria ids for a row: name, retry, and hide share the prefix and
/// index so actions are named by label followed by channel name.
pub fn row_name_id(prefix: &str, index: usize) -> String {
    format!("{prefix}-name-{index}")
}

pub fn row_retry_id(prefix: &str, index: usize) -> String {
    format!("{prefix}-retry-{index}")
}

pub fn row_hide_id(prefix: &str, index: usize) -> String {
    format!("{prefix}-hide-{index}")
}

pub fn labelled_by(action_id: &str, name_id: &str) -> String {
    format!("{action_id} {name_id}")
}

/// After hiding a channel's errors: a failed save toasts the
/// failure; a successful hide toasts with an undo action; a
/// successful un-hide (the undo itself) stays silent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HideOutcome {
    SaveFailed,
    HiddenWithUndo,
    Silent,
}

pub fn hide_outcome(saved: bool, show: bool) -> HideOutcome {
    if !saved {
        HideOutcome::SaveFailed
    } else if !show {
        HideOutcome::HiddenWithUndo
    } else {
        HideOutcome::Silent
    }
}

/// Focus keeper: refocus the box only when focus was inside it
/// and has since fallen back to the body / nowhere.
pub fn should_refocus_box(focus_was_inside: bool, active_is_body_or_none: bool) -> bool {
    focus_was_inside && active_is_body_or_none
}

/// The box counts as shown for refresh pointing only while the
/// component is active and its tab is presented (`None` tab state
/// counts as presented, matching `!== false`).
pub fn box_is_shown(is_active: bool, tab_presented: Option<bool>) -> bool {
    is_active && tab_presented != Some(false)
}

/// A shown box covers an error when the feed is one it lists and
/// the channel is among the shown subscriptions.
pub fn box_covers(feeds: &[&str], feed: &str, channel_shown: bool) -> bool {
    feeds.contains(&feed) && channel_shown
}

/// Dismiss clears every row's errors for the listed feeds; this
/// is the (channel, feeds) work list, order preserved.
pub fn dismiss_targets<'a>(row_ids: &[&'a str], feeds: &[&'a str]) -> Vec<(&'a str, Vec<&'a str>)> {
    row_ids.iter().map(|id| (*id, feeds.to_vec())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_actions() {
        assert!(!summary_shown(0));
        assert!(summary_shown(2));
        assert!(has_errors_class(1));
        assert_eq!(row_action(true), RowAction::SubscribeDecision);
        assert_eq!(row_action(false), RowAction::Retry);
        assert_eq!(reason_text(true, &["500"], "gone"), "gone");
        assert_eq!(reason_text(false, &["a", "b"], "gone"), "a\nb");
    }

    #[test]
    fn toggle_and_ids() {
        assert!(toggle_label_key(true).ends_with("Show Fewer"));
        assert!(toggle_label_key(false).ends_with("Show All"));
        assert_eq!(toggle_icon(true), "angle-up");
        assert_eq!(toggle_icon(false), "angle-down");
        assert_eq!(
            row_name_id("channel-errors-r0", 2),
            "channel-errors-r0-name-2"
        );
        assert_eq!(row_retry_id("p", 0), "p-retry-0");
        assert_eq!(row_hide_id("p", 1), "p-hide-1");
        assert_eq!(labelled_by("p-retry-0", "p-name-0"), "p-retry-0 p-name-0");
    }

    #[test]
    fn outcomes_and_lifecycle() {
        assert_eq!(hide_outcome(false, false), HideOutcome::SaveFailed);
        assert_eq!(hide_outcome(false, true), HideOutcome::SaveFailed);
        assert_eq!(hide_outcome(true, false), HideOutcome::HiddenWithUndo);
        assert_eq!(hide_outcome(true, true), HideOutcome::Silent);
        assert!(should_refocus_box(true, true));
        assert!(!should_refocus_box(true, false));
        assert!(!should_refocus_box(false, true));
        assert!(box_is_shown(true, None));
        assert!(box_is_shown(true, Some(true)));
        assert!(!box_is_shown(true, Some(false)));
        assert!(!box_is_shown(false, None));
        assert!(box_covers(&["videos", "live"], "live", true));
        assert!(!box_covers(&["videos"], "live", true));
        assert!(!box_covers(&["videos"], "videos", false));
        assert_eq!(
            dismiss_targets(&["a", "b"], &["videos"]),
            vec![("a", vec!["videos"]), ("b", vec!["videos"])]
        );
    }
}
