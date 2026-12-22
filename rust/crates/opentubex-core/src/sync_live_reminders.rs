//! Port of `src/renderer/helpers/sync-live-reminders.js`: merging
//! live-stream reminders between this device and the sync server,
//! so a cancellation or reschedule on either side wins correctly.
//!
//! Caller boundary: the reminder service (listing, scheduling,
//! cancelling notifications), the sync client (download, upload),
//! and the clock stay with the caller, which passes `now` in and
//! sequences the effects through [`sync_live_reminders_plan`]. Raw
//! records arrive mapped by type: a non-string `videoId`,
//! `notificationTitle`, or `notificationBody`, or a non-number
//! `startTimestamp`, is `None`; a non-array list arrives as no
//! records. Title and body lengths count UTF-16 code units, as the
//! JavaScript `length` does. The merged order follows the source's
//! `localeCompare` for the alphanumeric IDs in practice; ordering
//! of IDs that differ only by case, `-`, or `_` can differ from a
//! given locale's collation. The merge and planning cases in
//! `tests/unit/sync-live-reminders.test.mjs` are mirrored below.

/// One raw reminder record, fields already mapped by type by the
/// caller. Device-specific extra fields have nowhere to go.
#[derive(Debug, Clone, PartialEq)]
pub struct RawLiveReminder {
    pub video_id: Option<String>,
    pub start_timestamp: Option<f64>,
    pub notification_title: Option<String>,
    pub notification_body: Option<String>,
}

/// A valid reminder, with only the fields that sync.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveReminder {
    pub video_id: String,
    pub start_timestamp: f64,
    pub notification_title: String,
    pub notification_body: String,
}

/// `isVideoId` from `src/sharedUtils.js`: exactly eleven word or
/// hyphen characters.
fn is_video_id(value: &str) -> bool {
    value.chars().count() == 11
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

fn utf16_len(value: &str) -> usize {
    value.chars().map(char::len_utf16).sum()
}

fn valid_reminder(record: &RawLiveReminder, now: f64) -> Option<LiveReminder> {
    let video_id = record.video_id.as_ref().filter(|id| is_video_id(id))?;
    let start_timestamp = record
        .start_timestamp
        .filter(|start| start.is_finite() && *start > now)?;
    let notification_title = record
        .notification_title
        .as_ref()
        .filter(|title| (1..=200).contains(&utf16_len(title)))?;
    let notification_body = record
        .notification_body
        .as_ref()
        .filter(|body| (1..=500).contains(&utf16_len(body)))?;
    Some(LiveReminder {
        video_id: video_id.clone(),
        start_timestamp,
        notification_title: notification_title.clone(),
        notification_body: notification_body.clone(),
    })
}

/// `byVideoId`: the valid reminders by video, a repeated video
/// keeping its first position with its last record, as the
/// source's `Map` does.
fn by_video_id(records: &[RawLiveReminder], now: f64) -> Vec<LiveReminder> {
    let mut by_id: Vec<LiveReminder> = Vec::new();
    for record in records
        .iter()
        .filter_map(|record| valid_reminder(record, now))
    {
        match by_id
            .iter_mut()
            .find(|known| known.video_id == record.video_id)
        {
            Some(known) => *known = record,
            None => by_id.push(record),
        }
    }
    by_id
}

fn get<'a>(records: &'a [LiveReminder], video_id: &str) -> Option<&'a LiveReminder> {
    records.iter().find(|record| record.video_id == video_id)
}

fn sorted(mut records: Vec<LiveReminder>) -> Vec<LiveReminder> {
    records.sort_by(|a, b| a.video_id.cmp(&b.video_id));
    records
}

/// `mergeLiveReminders`: local and remote reminders merged against
/// the baseline both sides last agreed on, so a cancellation since
/// then propagates and a concurrent reschedule survives it.
pub fn merge_live_reminders(
    local_records: &[RawLiveReminder],
    remote_records: &[RawLiveReminder],
    previous_records: &[RawLiveReminder],
    now: f64,
) -> Vec<LiveReminder> {
    let local = by_video_id(local_records, now);
    let remote = by_video_id(remote_records, now);
    let previous = by_video_id(previous_records, now);
    let mut ids: Vec<&str> = Vec::new();
    for record in local.iter().chain(&remote) {
        if !ids.contains(&record.video_id.as_str()) {
            ids.push(&record.video_id);
        }
    }
    let mut merged = Vec::new();
    for id in ids {
        let local_record = get(&local, id);
        let remote_record = get(&remote, id);
        let prior = get(&previous, id);
        match (local_record, remote_record) {
            (None, None) => {}
            (Some(survivor), None) | (None, Some(survivor)) => {
                // Preserve a reschedule made concurrently with a cancellation.
                if prior != Some(survivor) {
                    merged.push(survivor.clone());
                }
            }
            (Some(local_record), Some(remote_record)) => {
                let local_changed = Some(local_record) != prior;
                merged.push(if local_changed {
                    local_record.clone()
                } else {
                    remote_record.clone()
                });
            }
        }
    }
    sorted(merged)
}

/// The baseline to merge against if the upload conflicts: the
/// previous records with the downloaded ones over them, so a
/// downloaded reminder cancelled on the server is not restored.
pub fn live_reminders_retry_baseline(
    previous_records: &[RawLiveReminder],
    remote_records: &[RawLiveReminder],
    now: f64,
) -> Vec<LiveReminder> {
    let mut baseline = by_video_id(previous_records, now);
    for record in by_video_id(remote_records, now) {
        match baseline
            .iter_mut()
            .find(|known| known.video_id == record.video_id)
        {
            Some(known) => *known = record,
            None => baseline.push(record),
        }
    }
    baseline
}

/// What `syncLiveReminders` does with the downloaded reminders.
/// The caller, in order: hands `retry_baseline` to its conflict
/// retry, schedules each of `schedule` (re-checking with
/// [`live_reminder_unchanged_locally`] right before, as the user
/// may change a reminder while earlier ones are applied, and
/// stopping with the collection still pending, uploading nothing,
/// when scheduling is refused), cancels each of `cancel_ids` that
/// is still unchanged locally, then uploads `upload` when present.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncLiveRemindersPlan {
    pub merged: Vec<LiveReminder>,
    pub retry_baseline: Vec<LiveReminder>,
    pub schedule: Vec<LiveReminder>,
    pub cancel_ids: Vec<String>,
    pub upload: Option<Vec<LiveReminder>>,
}

pub fn sync_live_reminders_plan(
    local_records: &[RawLiveReminder],
    remote_records: &[RawLiveReminder],
    previous_records: &[RawLiveReminder],
    now: f64,
) -> SyncLiveRemindersPlan {
    let merged = merge_live_reminders(local_records, remote_records, previous_records, now);
    let local = by_video_id(local_records, now);
    let schedule = merged
        .iter()
        .filter(|reminder| get(&local, &reminder.video_id) != Some(reminder))
        .cloned()
        .collect();
    let cancel_ids = local
        .iter()
        .filter(|record| get(&merged, &record.video_id).is_none())
        .map(|record| record.video_id.clone())
        .collect();
    let normalized_remote = sorted(by_video_id(remote_records, now));
    let upload = (normalized_remote != merged).then(|| merged.clone());
    SyncLiveRemindersPlan {
        retry_baseline: live_reminders_retry_baseline(previous_records, remote_records, now),
        merged,
        schedule,
        cancel_ids,
        upload,
    }
}

/// Whether the local reminder for `video_id` is still what it was
/// when the sync read it. A change the user made meanwhile wins
/// and schedules another sync, which merges it against this result.
pub fn live_reminder_unchanged_locally(
    current_local_records: &[RawLiveReminder],
    original_local_records: &[RawLiveReminder],
    video_id: &str,
    now: f64,
) -> bool {
    let current = by_video_id(current_local_records, now);
    let original = by_video_id(original_local_records, now);
    get(&current, video_id) == get(&original, video_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1000.0;

    fn raw(video_id: &str, start_timestamp: f64) -> RawLiveReminder {
        RawLiveReminder {
            video_id: Some(video_id.to_string()),
            start_timestamp: Some(start_timestamp),
            notification_title: Some("Starting soon".to_string()),
            notification_body: Some("Open stream".to_string()),
        }
    }

    fn first() -> RawLiveReminder {
        raw("abcdefghijk", 5000.0)
    }

    fn second() -> RawLiveReminder {
        raw("lmnopqrstuv", 6000.0)
    }

    fn valid(record: &RawLiveReminder) -> LiveReminder {
        valid_reminder(record, NOW).unwrap()
    }

    #[test]
    fn merges_independent_reminders_and_strips_extra_fields() {
        // Extra fields such as `_id` or `notificationId` have
        // nowhere to go in the raw record.
        assert_eq!(
            merge_live_reminders(&[first()], &[second()], &[], NOW),
            [valid(&first()), valid(&second())]
        );
    }

    #[test]
    fn cancellation_since_last_sync_propagates() {
        assert!(merge_live_reminders(&[], &[first()], &[first()], NOW).is_empty());
        assert!(merge_live_reminders(&[first()], &[], &[first()], NOW).is_empty());
    }

    #[test]
    fn concurrent_reschedule_beats_cancellation() {
        let rescheduled = raw("abcdefghijk", 8000.0);
        assert_eq!(
            merge_live_reminders(&[], &[rescheduled.clone()], &[first()], NOW),
            [valid(&rescheduled)]
        );
        assert_eq!(
            merge_live_reminders(&[rescheduled.clone()], &[], &[first()], NOW),
            [valid(&rescheduled)]
        );
    }

    #[test]
    fn expired_or_malformed_reminders_are_not_restored() {
        assert!(merge_live_reminders(
            &[raw("abcdefghijk", NOW), raw("../bad", 6000.0)],
            &[first()],
            &[first()],
            5000.0,
        )
        .is_empty());
        let mut long_title = first();
        long_title.notification_title = Some("x".repeat(201));
        assert!(merge_live_reminders(&[long_title], &[], &[], NOW).is_empty());
    }

    #[test]
    fn plan_applies_remote_additions_and_cancellations() {
        let plan = sync_live_reminders_plan(&[first()], &[second()], &[first()], NOW);
        assert_eq!(plan.merged, [valid(&second())]);
        assert_eq!(plan.schedule, [valid(&second())]);
        assert_eq!(plan.cancel_ids, ["abcdefghijk"]);
        assert_eq!(plan.upload, None);
    }

    #[test]
    fn plan_uploads_local_reminder_without_rescheduling_it() {
        let plan = sync_live_reminders_plan(&[first()], &[], &[], NOW);
        assert_eq!(plan.merged, [valid(&first())]);
        assert!(plan.schedule.is_empty());
        assert!(plan.cancel_ids.is_empty());
        assert_eq!(plan.upload, Some(vec![valid(&first())]));
    }

    #[test]
    fn local_change_during_sync_is_detected() {
        // The second reminder was cancelled locally while the
        // first one was being scheduled.
        let original = [second()];
        assert!(!live_reminder_unchanged_locally(
            &[],
            &original,
            "lmnopqrstuv",
            NOW
        ));
        assert!(live_reminder_unchanged_locally(
            &original,
            &original,
            "lmnopqrstuv",
            NOW
        ));
    }

    #[test]
    fn retry_baseline_keeps_server_cancellation_cancelled() {
        let plan = sync_live_reminders_plan(&[first()], &[second()], &[], NOW);
        // The upload conflicts: another device cancelled the
        // downloaded reminder, so the retry merges against the
        // baseline that includes it.
        let baseline: Vec<RawLiveReminder> = plan
            .retry_baseline
            .iter()
            .map(|record| RawLiveReminder {
                video_id: Some(record.video_id.clone()),
                start_timestamp: Some(record.start_timestamp),
                notification_title: Some(record.notification_title.clone()),
                notification_body: Some(record.notification_body.clone()),
            })
            .collect();
        let retried = sync_live_reminders_plan(&[first()], &[], &baseline, NOW);
        assert_eq!(retried.merged, [valid(&first())]);
        assert_eq!(retried.upload, Some(vec![valid(&first())]));
        assert!(retried.schedule.is_empty());
        assert!(retried.cancel_ids.is_empty());
    }
}
