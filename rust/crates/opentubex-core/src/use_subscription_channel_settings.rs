//! Pure decisions of `useSubscriptionChannelSettings`
//! (`src/renderer/composables/useSubscriptionChannelSettings.js`),
//! editing subscription settings of one or all selected channels.
//!
//! Caller boundary: Vue computed values, the store and its save queue,
//! optimistic settings storage, i18n, and toasts stay with the caller;
//! feed type options, normalization, and limit parsing live in the
//! `subscription-channels` helper. There is no JavaScript unit test
//! for this composable, so the tests below follow its rules. Preserved
//! quirks: optimistic settings are keyed by profile and channel so a
//! profile switch does not move a pending save, notifications only
//! apply to channels that show the feed type, and one failure toast
//! covers a whole burst of queued saves.

/// Key of a channel's optimistic settings: profile and channel joined
/// by a NUL separator, so profiles keeping data separate stay apart.
pub fn settings_key(profile_id: &str, channel_id: &str) -> String {
    format!("{profile_id}\0{channel_id}")
}

/// Tri-state of a setting across the selected channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectedState {
    Off,
    On,
    Mixed,
}

/// `false` when none are enabled, `true` when all are, else mixed. An
/// empty selection reads as off.
pub fn selected_state(enabled: &[bool]) -> SelectedState {
    let count = enabled.iter().filter(|&&value| value).count();
    if count == 0 {
        SelectedState::Off
    } else if count == enabled.len() {
        SelectedState::On
    } else {
        SelectedState::Mixed
    }
}

/// Whether a feed type notifies for a channel: only fetched feed types
/// can notify, so both lists must include it.
pub fn is_notifying(feed_type_shown: bool, notification_enabled: bool) -> bool {
    feed_type_shown && notification_enabled
}

/// Which selected channels a feed type edit applies to: notification
/// edits only reach channels showing the feed type, feed edits reach
/// all. Returns indexes into the selection.
pub fn channels_for_feed_type_edit(notification_key: bool, shows_feed_type: &[bool]) -> Vec<usize> {
    shows_feed_type
        .iter()
        .enumerate()
        .filter(|(_, shows)| !notification_key || **shows)
        .map(|(index, _)| index)
        .collect()
}

/// Daily video limit across the selection: the shared value, or `None`
/// for mixed. An empty selection has no first value and reads mixed
/// in the source (`undefined`); here it is also `None`, and callers
/// distinguish by selection length.
pub fn selected_daily_limit(limits: &[Option<u32>]) -> Option<Option<u32>> {
    let (first, others) = limits.split_first()?;
    others.iter().all(|limit| limit == first).then_some(*first)
}

/// Value a feed type toggle applies: enabled unless already fully on,
/// so a mixed selection turns everything on first.
pub fn toggle_target(state: SelectedState) -> bool {
    state != SelectedState::On
}

/// Indexes of channels whose current value differs from the target, so
/// only they are saved.
pub fn changed_indexes<T: PartialEq>(current: &[T], target: &T) -> Vec<usize> {
    current
        .iter()
        .enumerate()
        .filter(|(_, value)| *value != target)
        .map(|(index, _)| index)
        .collect()
}

/// Whether a save batch uses the single-channel dispatch instead of
/// the batch one.
pub fn uses_single_dispatch(updates: usize) -> bool {
    updates == 1
}

/// Whether settling a save clears a channel's optimistic settings:
/// only when it is still the latest update for that channel.
pub fn clears_optimistic(latest_sequence: Option<u64>, sequence: u64) -> bool {
    latest_sequence == Some(sequence)
}

/// Whether the failure toast shows: the queue drained and at least one
/// save in the burst failed.
pub fn shows_failure_toast(pending: usize, has_failed: bool) -> bool {
    pending == 0 && has_failed
}

/// Whether upload notifications are available: supported and the
/// notification mode is not off.
pub fn upload_notifications_available(supported: bool, notification_mode: &str) -> bool {
    supported && notification_mode != "off"
}

/// Whether removed videos are tracked: desktop only, with the
/// metadata history enabled.
pub fn removed_video_tracking_enabled(
    is_electron: bool,
    track_removed: bool,
    metadata_cache: bool,
) -> bool {
    is_electron && track_removed && metadata_cache
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_key_separates_profiles() {
        assert_eq!(settings_key("p1", "c1"), "p1\0c1");
        assert_ne!(settings_key("p1", "c1"), settings_key("p2", "c1"));
    }

    #[test]
    fn selected_state_is_tri_state() {
        assert_eq!(selected_state(&[]), SelectedState::Off);
        assert_eq!(selected_state(&[false, false]), SelectedState::Off);
        assert_eq!(selected_state(&[true, true]), SelectedState::On);
        assert_eq!(selected_state(&[true, false]), SelectedState::Mixed);
        assert!(toggle_target(SelectedState::Mixed));
        assert!(toggle_target(SelectedState::Off));
        assert!(!toggle_target(SelectedState::On));
    }

    #[test]
    fn notifications_need_the_feed_type_shown() {
        assert!(is_notifying(true, true));
        assert!(!is_notifying(false, true));
        assert_eq!(
            channels_for_feed_type_edit(true, &[true, false, true]),
            [0, 2]
        );
        assert_eq!(channels_for_feed_type_edit(false, &[true, false]), [0, 1]);
    }

    #[test]
    fn daily_limit_and_changed_channels() {
        assert_eq!(selected_daily_limit(&[Some(3), Some(3)]), Some(Some(3)));
        assert_eq!(selected_daily_limit(&[None, None]), Some(None));
        assert_eq!(selected_daily_limit(&[Some(3), None]), None);
        assert_eq!(selected_daily_limit(&[]), None);
        assert_eq!(changed_indexes(&[true, false, true], &true), [1]);
        assert_eq!(changed_indexes(&["a", "b"], &"a"), [1]);
    }

    #[test]
    fn save_queue_rules() {
        assert!(uses_single_dispatch(1));
        assert!(!uses_single_dispatch(2));
        assert!(clears_optimistic(Some(4), 4));
        assert!(!clears_optimistic(Some(5), 4));
        assert!(!clears_optimistic(None, 4));
        assert!(shows_failure_toast(0, true));
        assert!(!shows_failure_toast(1, true));
        assert!(!shows_failure_toast(0, false));
    }

    #[test]
    fn availability_gates() {
        assert!(upload_notifications_available(true, "all"));
        assert!(!upload_notifications_available(true, "off"));
        assert!(!upload_notifications_available(false, "all"));
        assert!(removed_video_tracking_enabled(true, true, true));
        assert!(!removed_video_tracking_enabled(false, true, true));
        assert!(!removed_video_tracking_enabled(true, true, false));
    }
}
