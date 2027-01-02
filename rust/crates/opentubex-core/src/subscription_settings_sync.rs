//! Port of `src/renderer/helpers/subscription-settings-sync.js`.
//!
//! Caller boundary: normalizing channel settings, JSON equality, the
//! scope key of a profile and dispatching the store update stay with the
//! caller, which reports their outcomes here. Collecting the changed
//! channels into one batch dispatch is decided here, so a bad entry
//! anywhere fails the whole apply before anything is written.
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

/// `Number.MAX_SAFE_INTEGER`: synced edit times must stay below it so
/// the next integer is still exact.
pub const MAX_SUBSCRIPTION_SETTINGS_TIMESTAMP: i64 = (1 << 53) - 1;

/// A synced edit time is a nonnegative millisecond timestamp whose next
/// integer is still safe. Anything else (missing, negative, at or past
/// the safe bound) rejects the whole apply.
pub fn is_valid_subscription_settings_timestamp(timestamp: Option<i64>) -> bool {
    timestamp.is_some_and(|timestamp| (0..MAX_SUBSCRIPTION_SETTINGS_TIMESTAMP).contains(&timestamp))
}

/// One channel of a batch write, as `batchUpdateChannelSettings`
/// receives it. `settings` is already normalized by the caller;
/// `updated_at` is the edit time the write records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelSettingsUpdate<S> {
    pub channel_id: String,
    pub settings: S,
    pub updated_at: i64,
    /// Synced updates replace the saved settings as they are, edit time
    /// included; local ones preserve fields edited at or after them.
    pub from_sync: bool,
}

/// One subscription considered for a synced batch, in profile order.
/// `normalized_settings` is the remote entry after the caller applied
/// [`remote_fallbacks`] and normalized it; it is only read when the
/// channel actually changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedChannelInput<S> {
    pub channel_id: String,
    pub has_entry: bool,
    pub updated_at: Option<i64>,
    pub same_timestamp_and_settings: bool,
    pub entry_matches_merged: bool,
    pub normalized_settings: S,
}

/// Why a synced batch was not dispatched at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchApplyError {
    InvalidTimestamp,
    ChangedDuringMerge,
}

/// Collect every changed channel into the single
/// `batchUpdateChannelSettings` dispatch, in subscription order, each
/// keeping its synced `updated_at` exactly. Validation runs over all
/// channels before the batch exists: one invalid timestamp or one
/// edit made after the merge read the settings fails the whole apply
/// with no dispatch, however many channels before it were fine.
/// `Ok(None)` means nothing changed and nothing is written.
pub fn synced_batch_updates<S>(
    channels: Vec<SyncedChannelInput<S>>,
) -> Result<Option<Vec<ChannelSettingsUpdate<S>>>, BatchApplyError> {
    let mut updates = Vec::new();
    for channel in channels {
        match apply_decision(
            channel.has_entry,
            is_valid_subscription_settings_timestamp(channel.updated_at),
            channel.same_timestamp_and_settings,
            channel.entry_matches_merged,
        ) {
            ApplyDecision::SkipNoEntry | ApplyDecision::SkipUnchanged => {}
            ApplyDecision::InvalidTimestamp => {
                return Err(BatchApplyError::InvalidTimestamp);
            }
            ApplyDecision::ChangedDuringMerge => {
                return Err(BatchApplyError::ChangedDuringMerge);
            }
            ApplyDecision::Dispatch => updates.push(ChannelSettingsUpdate {
                channel_id: channel.channel_id,
                settings: channel.normalized_settings,
                // Dispatch is only reached with a valid timestamp.
                updated_at: channel.updated_at.unwrap_or_default(),
                from_sync: true,
            }),
        }
    }
    Ok((!updates.is_empty()).then_some(updates))
}

/// Whether applying an update keeps saved fields edited at or after
/// the update's edit time. Synced updates replace whole settings, so
/// they do not; local edits do.
pub fn preserve_newer_settings(from_sync: bool) -> bool {
    !from_sync
}

/// Whether one field of an update overwrites the saved field.
pub fn should_apply_settings_field(
    from_sync: bool,
    field_updated_at: i64,
    update_updated_at: i64,
) -> bool {
    !preserve_newer_settings(from_sync) || field_updated_at < update_updated_at
}

/// The edit time recorded after applying an update. A synced update
/// keeps its own time even when the saved one is later, so applying
/// sync never raises the timestamp; a local update never lowers it.
pub fn applied_settings_updated_at(
    from_sync: bool,
    update_updated_at: i64,
    saved_updated_at: Option<i64>,
) -> i64 {
    if preserve_newer_settings(from_sync) {
        update_updated_at.max(saved_updated_at.unwrap_or_default())
    } else {
        update_updated_at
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

    fn synced(channel_id: &str, updated_at: Option<i64>) -> SyncedChannelInput<&'static str> {
        SyncedChannelInput {
            channel_id: channel_id.to_string(),
            has_entry: true,
            updated_at,
            same_timestamp_and_settings: false,
            entry_matches_merged: true,
            normalized_settings: "normalized",
        }
    }

    #[test]
    fn changed_channels_collect_into_one_batch_keeping_sync_times() {
        let mut unchanged = synced("same", Some(300));
        unchanged.same_timestamp_and_settings = true;
        let mut absent = synced("absent", None);
        absent.has_entry = false;
        let updates = synced_batch_updates(vec![
            synced("first", Some(400)),
            unchanged,
            absent,
            synced("second", Some(200)),
        ])
        .expect("valid batch")
        .expect("two channels changed");
        // One dispatch carrying both, in subscription order, each with
        // its synced edit time untouched and marked from sync.
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].channel_id, "first");
        assert_eq!(updates[0].updated_at, 400);
        assert_eq!(updates[1].channel_id, "second");
        assert_eq!(updates[1].updated_at, 200);
        assert!(updates.iter().all(|update| update.from_sync));
        assert!(updates.iter().all(|update| update.settings == "normalized"));
    }

    #[test]
    fn nothing_changed_dispatches_nothing() {
        let mut unchanged = synced("same", Some(300));
        unchanged.same_timestamp_and_settings = true;
        assert_eq!(synced_batch_updates(vec![unchanged]), Ok(None));
        assert_eq!(
            synced_batch_updates(Vec::<SyncedChannelInput<()>>::new()),
            Ok(None)
        );
    }

    #[test]
    fn one_bad_channel_fails_the_whole_batch() {
        // A fine channel before the bad one does not get dispatched:
        // the error replaces the batch entirely.
        for bad in [None, Some(-1), Some(MAX_SUBSCRIPTION_SETTINGS_TIMESTAMP)] {
            assert_eq!(
                synced_batch_updates(vec![synced("first", Some(400)), synced("bad", bad)]),
                Err(BatchApplyError::InvalidTimestamp)
            );
        }
        let mut edited = synced("edited", Some(400));
        edited.entry_matches_merged = false;
        assert_eq!(
            synced_batch_updates(vec![synced("first", Some(400)), edited]),
            Err(BatchApplyError::ChangedDuringMerge)
        );
        assert!(is_valid_subscription_settings_timestamp(Some(0)));
        assert!(is_valid_subscription_settings_timestamp(Some(
            MAX_SUBSCRIPTION_SETTINGS_TIMESTAMP - 1
        )));
        assert!(!is_valid_subscription_settings_timestamp(None));
    }

    #[test]
    fn synced_updates_replace_newer_saved_settings_without_raising_time() {
        // Saved at 500 with a field edited at 900, synced entry at 400
        // still wins whole and records 400.
        assert!(!preserve_newer_settings(true));
        assert!(should_apply_settings_field(true, 900, 400));
        assert_eq!(applied_settings_updated_at(true, 400, Some(500)), 400);
        // Local edits preserve newer fields and never lower the time.
        assert!(preserve_newer_settings(false));
        assert!(!should_apply_settings_field(false, 900, 400));
        assert!(should_apply_settings_field(false, 399, 400));
        assert_eq!(applied_settings_updated_at(false, 400, Some(500)), 500);
        assert_eq!(applied_settings_updated_at(false, 600, Some(500)), 600);
        assert_eq!(applied_settings_updated_at(false, 600, None), 600);
    }
}
