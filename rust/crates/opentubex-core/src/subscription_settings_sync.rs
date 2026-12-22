//! Port of `src/renderer/helpers/subscription-settings-sync.js`.
//!
//! Caller boundary: normalizing channel settings, JSON equality,
//! timestamp validation, the scope key of a profile and dispatching the
//! store update stay with the caller, which reports their outcomes here.
//! Channel settings live in the existing encrypted settings collection;
//! channel records remain the local source of truth.

/// The settings entry holding the shared (All Channels) profile's
/// channel settings.
pub const SUBSCRIPTION_CHANNEL_SETTINGS_SYNC_KEY: &str = "subscriptionChannelSettings";

/// The entry for a separate profile, which keeps its own channels.
/// `scope_key` is the caller's `syncScopeKey(profileId)`.
pub fn scoped_subscription_settings_sync_key(scope_key: &str) -> String {
    format!("{SUBSCRIPTION_CHANNEL_SETTINGS_SYNC_KEY}.{scope_key}")
}

/// Whether a settings entry's key, which comes from the server, is a
/// scoped channel-settings entry. The bare shared key is not scoped.
pub fn is_scoped_subscription_settings_sync_key(key: Option<&str>) -> bool {
    key.is_some_and(|key| {
        key.strip_prefix(SUBSCRIPTION_CHANNEL_SETTINGS_SYNC_KEY)
            .is_some_and(|rest| rest.starts_with('.'))
    })
}

/// One channel's settings, reduced to what decides its sync entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelSettingsEntryInput {
    /// `subscriptionSettingsUpdatedAt` is present.
    pub has_updated_at: bool,
    /// The normalized settings equal the normalized defaults.
    pub equals_defaults: bool,
    /// `dailyVideoLimit` is set; unset means "use the global limit".
    pub has_daily_video_limit: bool,
}

/// The sync entry to store for a channel, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelSettingsEntry {
    /// Drop `dailyVideoLimit` from the stored value, as JSON has no
    /// `undefined` and omission means the global limit.
    pub omit_daily_video_limit: bool,
}

/// Untouched subscriptions inherit defaults without needing a sync
/// record, but an explicit reset (timestamp present, values back to
/// defaults) is kept so it can overwrite older custom values elsewhere.
pub fn channel_settings_entry(input: ChannelSettingsEntryInput) -> Option<ChannelSettingsEntry> {
    if !input.has_updated_at && input.equals_defaults {
        None
    } else {
        Some(ChannelSettingsEntry {
            omit_daily_video_limit: !input.has_daily_video_limit,
        })
    }
}

/// The channel ids that get a sync entry, in subscription order.
pub fn sync_entry_channel_ids<'a>(
    channels: &[(&'a str, ChannelSettingsEntryInput)],
) -> Vec<&'a str> {
    channels
        .iter()
        .filter(|(_, input)| channel_settings_entry(*input).is_some())
        .map(|(id, _)| *id)
        .collect()
}

/// The shape of a synced value arriving from the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncValueKind {
    Null,
    NonObject,
    Array,
    Object,
}

/// Only a plain object is applied; anything else is ignored silently.
pub fn should_apply_sync_value(kind: SyncValueKind) -> bool {
    kind == SyncValueKind::Object
}

/// Which of this device's choices a remote entry keeps. Older clients
/// omit the notification, refresh-error and removed-video choices, so a
/// missing or wrongly typed field keeps the local one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteFallbacks {
    pub keep_local_notification_feed_types: bool,
    pub keep_local_show_refresh_errors: bool,
    pub keep_local_track_removed_videos: bool,
}

pub fn remote_fallbacks(
    notification_feed_types_is_array: bool,
    show_refresh_errors_is_boolean: bool,
    track_removed_videos_is_boolean: bool,
) -> RemoteFallbacks {
    RemoteFallbacks {
        keep_local_notification_feed_types: !notification_feed_types_is_array,
        keep_local_show_refresh_errors: !show_refresh_errors_is_boolean,
        keep_local_track_removed_videos: !track_removed_videos_is_boolean,
    }
}

/// What applying one channel's remote entry does, decided in JS order:
/// absence skips, a bad timestamp throws before anything else, an
/// unchanged entry skips, and an edit made after the merge read the
/// settings throws instead of being overwritten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyDecision {
    SkipNoEntry,
    InvalidTimestamp,
    SkipUnchanged,
    ChangedDuringMerge,
    Dispatch,
}

pub fn apply_decision(
    has_entry: bool,
    timestamp_valid: bool,
    same_timestamp_and_settings: bool,
    entry_matches_merged: bool,
) -> ApplyDecision {
    if !has_entry {
        ApplyDecision::SkipNoEntry
    } else if !timestamp_valid {
        ApplyDecision::InvalidTimestamp
    } else if same_timestamp_and_settings {
        ApplyDecision::SkipUnchanged
    } else if !entry_matches_merged {
        ApplyDecision::ChangedDuringMerge
    } else {
        ApplyDecision::Dispatch
    }
}

/// A dispatched update that did not save fails the whole apply.
pub fn dispatch_result(saved: bool) -> Result<(), &'static str> {
    if saved {
        Ok(())
    } else {
        Err("Failed to apply synced subscription settings")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(
        has_updated_at: bool,
        equals_defaults: bool,
        has_daily_video_limit: bool,
    ) -> ChannelSettingsEntryInput {
        ChannelSettingsEntryInput {
            has_updated_at,
            equals_defaults,
            has_daily_video_limit,
        }
    }

    #[test]
    fn scoped_keys_extend_the_shared_key() {
        assert_eq!(
            scoped_subscription_settings_sync_key("abc"),
            "subscriptionChannelSettings.abc"
        );
        assert!(is_scoped_subscription_settings_sync_key(Some(
            "subscriptionChannelSettings.abc"
        )));
        assert!(is_scoped_subscription_settings_sync_key(Some(
            "subscriptionChannelSettings."
        )));
        assert!(!is_scoped_subscription_settings_sync_key(Some(
            "subscriptionChannelSettings"
        )));
        assert!(!is_scoped_subscription_settings_sync_key(Some(
            "subscriptionChannelSettingsX.abc"
        )));
        assert!(!is_scoped_subscription_settings_sync_key(None));
    }

    #[test]
    fn untouched_defaults_need_no_entry_but_resets_do() {
        assert_eq!(channel_settings_entry(input(false, true, false)), None);
        assert_eq!(
            channel_settings_entry(input(true, true, false)),
            Some(ChannelSettingsEntry {
                omit_daily_video_limit: true
            })
        );
        assert_eq!(
            channel_settings_entry(input(false, false, true)),
            Some(ChannelSettingsEntry {
                omit_daily_video_limit: false
            })
        );
    }

    #[test]
    fn entry_ids_keep_subscription_order() {
        let channels = [
            ("a", input(false, true, false)),
            ("b", input(true, true, false)),
            ("c", input(false, false, true)),
        ];
        assert_eq!(sync_entry_channel_ids(&channels), vec!["b", "c"]);
    }

    #[test]
    fn only_plain_objects_apply() {
        assert!(should_apply_sync_value(SyncValueKind::Object));
        assert!(!should_apply_sync_value(SyncValueKind::Null));
        assert!(!should_apply_sync_value(SyncValueKind::Array));
        assert!(!should_apply_sync_value(SyncValueKind::NonObject));
    }

    #[test]
    fn older_clients_keep_local_choices() {
        assert_eq!(
            remote_fallbacks(false, false, false),
            RemoteFallbacks {
                keep_local_notification_feed_types: true,
                keep_local_show_refresh_errors: true,
                keep_local_track_removed_videos: true,
            }
        );
        assert_eq!(
            remote_fallbacks(true, true, false),
            RemoteFallbacks {
                keep_local_notification_feed_types: false,
                keep_local_show_refresh_errors: false,
                keep_local_track_removed_videos: true,
            }
        );
    }

    #[test]
    fn apply_decisions_follow_js_order() {
        assert_eq!(
            apply_decision(false, false, false, false),
            ApplyDecision::SkipNoEntry
        );
        assert_eq!(
            apply_decision(true, false, true, true),
            ApplyDecision::InvalidTimestamp
        );
        assert_eq!(
            apply_decision(true, true, true, false),
            ApplyDecision::SkipUnchanged
        );
        assert_eq!(
            apply_decision(true, true, false, false),
            ApplyDecision::ChangedDuringMerge
        );
        assert_eq!(
            apply_decision(true, true, false, true),
            ApplyDecision::Dispatch
        );
        assert_eq!(dispatch_result(true), Ok(()));
        assert!(dispatch_result(false).is_err());
    }
}
