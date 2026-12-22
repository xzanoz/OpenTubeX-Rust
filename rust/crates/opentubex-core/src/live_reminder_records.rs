//! Stored live-reminder records, ported from the record-keeping part of
//! `src/renderer/helpers/liveReminders.js` (`readStoredReminders`' filter,
//! the pending/fired split in `readCapacitorReminders`,
//! `hasNotificationText`, and `notificationIdForVideo`).
//!
//! Caller boundary: `localStorage`, the Capacitor local-notifications
//! plugin, timers, and the notification history stay with the caller, which
//! parses the stored JSON, feeds the records and the current time in, and
//! acts on the split. A stored field of the wrong JavaScript type is `None`
//! in [`RawLiveReminderRecord`]. No JavaScript unit test covers these
//! helpers directly (the Capacitor tests drive the whole module through a
//! transformed source), so the tests below follow the branches of the
//! source.

/// Where the stored reminders live, as in the original.
pub const LIVE_REMINDER_STORAGE_KEY: &str = "opentubex-capacitor-live-reminders";
/// Whether the system schedule is paused because notifications are off or
/// show only in the app.
pub const LIVE_REMINDER_PAUSED_STORAGE_KEY: &str = "opentubex-capacitor-live-reminders-paused";
/// The Android notification channel reminders schedule on.
pub const LIVE_REMINDER_CHANNEL_ID: &str = "live-reminders";
/// Lets iOS report dismissed reminders, like Android does.
pub const LIVE_REMINDER_ACTION_TYPE_ID: &str = "live-reminder";
/// How long before the start the visible app shows a reminder itself.
pub const LIVE_REMINDER_FOREGROUND_LEAD_MS: i64 = 3_000;
/// The largest delay a JavaScript timer takes.
pub const LIVE_REMINDER_MAX_TIMER_DELAY_MS: i64 = 2_147_483_647;

/// One stored reminder, after validation. The text fields are optional
/// because a record can be stored before its notification text is known.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveReminderRecord {
    pub video_id: String,
    pub notification_id: i64,
    pub start_timestamp: f64,
    pub notification_title: Option<String>,
    pub notification_body: Option<String>,
    pub thumbnail: Option<String>,
}

/// One stored reminder as parsed from JSON, before validation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawLiveReminderRecord {
    pub video_id: Option<String>,
    pub notification_id: Option<f64>,
    pub start_timestamp: Option<f64>,
    pub notification_title: Option<String>,
    pub notification_body: Option<String>,
    pub thumbnail: Option<String>,
}

/// The filter in `readStoredReminders`: a string video ID, an integer
/// notification ID, and a finite start timestamp. The caller passes an
/// empty slice for unparseable or non-array storage, as the original
/// returns `[]` for both.
pub fn valid_live_reminder_records(records: &[RawLiveReminderRecord]) -> Vec<LiveReminderRecord> {
    records
        .iter()
        .filter_map(|record| {
            let notification_id = record.notification_id?;
            // Number.isInteger, with the safe range the i64 field holds.
            if !notification_id.is_finite()
                || notification_id.fract() != 0.0
                || notification_id.abs() > 9_007_199_254_740_991.0
            {
                return None;
            }
            let start_timestamp = record.start_timestamp.filter(|value| value.is_finite())?;
            Some(LiveReminderRecord {
                video_id: record.video_id.clone()?,
                notification_id: notification_id as i64,
                start_timestamp,
                notification_title: record.notification_title.clone(),
                notification_body: record.notification_body.clone(),
                thumbnail: record.thumbnail.clone(),
            })
        })
        .collect()
}

/// The split in `readCapacitorReminders`: reminders that have yet to fire
/// stay pending, the rest have fired and move to the notification history.
/// A reminder starting exactly now has fired, as the original compares
/// with `>`.
pub fn split_live_reminders(
    records: &[LiveReminderRecord],
    now: f64,
) -> (Vec<LiveReminderRecord>, Vec<LiveReminderRecord>) {
    let pending = records
        .iter()
        .filter(|record| record.start_timestamp > now)
        .cloned()
        .collect();
    let fired = records
        .iter()
        .filter(|record| record.start_timestamp <= now)
        .cloned()
        .collect();
    (pending, fired)
}

/// `hasNotificationText`.
pub fn has_notification_text(record: &LiveReminderRecord) -> bool {
    record.notification_title.is_some() && record.notification_body.is_some()
}

/// `notificationIdForVideo`: the existing record's ID, or a stable
/// FNV-1a hash of the video ID, bumped past IDs already in use. The
/// original iterates the string by code point, as Rust iterates `char`s,
/// and keeps the ID a non-negative 31-bit value.
pub fn notification_id_for_video(video_id: &str, records: &[LiveReminderRecord]) -> i64 {
    if let Some(existing) = records.iter().find(|record| record.video_id == video_id) {
        return existing.notification_id;
    }
    let mut id: i32 = 0x811c_9dc5_u32 as i32;
    for character in video_id.chars() {
        id ^= character as i32;
        id = id.wrapping_mul(0x0100_0193);
    }
    let mut id = (id as u32 >> 1) as i64;
    while records.iter().any(|record| record.notification_id == id) {
        id = (id + 1) & 0x7fff_ffff;
    }
    id
}

/// Whether the stored paused flag pauses the schedule: only the exact
/// string `"true"` does, as in the original's `isPaused`.
pub fn live_reminders_paused(stored: Option<&str>) -> bool {
    stored == Some("true")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(video_id: &str, notification_id: f64, start_timestamp: f64) -> RawLiveReminderRecord {
        RawLiveReminderRecord {
            video_id: Some(video_id.to_string()),
            notification_id: Some(notification_id),
            start_timestamp: Some(start_timestamp),
            ..RawLiveReminderRecord::default()
        }
    }

    fn record(video_id: &str, notification_id: i64, start_timestamp: f64) -> LiveReminderRecord {
        LiveReminderRecord {
            video_id: video_id.to_string(),
            notification_id,
            start_timestamp,
            notification_title: None,
            notification_body: None,
            thumbnail: None,
        }
    }

    #[test]
    fn keeps_only_well_formed_stored_records() {
        let records = vec![
            raw("a", 1.0, 100.0),
            raw("b", 1.5, 100.0),
            raw("c", 2.0, f64::NAN),
            RawLiveReminderRecord {
                notification_id: Some(3.0),
                start_timestamp: Some(100.0),
                ..RawLiveReminderRecord::default()
            },
            raw("d", 4.0, f64::INFINITY),
        ];
        let valid = valid_live_reminder_records(&records);
        assert_eq!(valid.len(), 1);
        assert_eq!(valid[0].video_id, "a");
        assert_eq!(valid[0].notification_id, 1);
    }

    #[test]
    fn splits_pending_from_fired_at_now() {
        let records = vec![
            record("past", 1, 99.0),
            record("now", 2, 100.0),
            record("future", 3, 101.0),
        ];
        let (pending, fired) = split_live_reminders(&records, 100.0);
        assert_eq!(pending, [record("future", 3, 101.0)]);
        assert_eq!(fired.len(), 2);
    }

    #[test]
    fn notification_text_needs_title_and_body() {
        let mut with_text = record("a", 1, 0.0);
        assert!(!has_notification_text(&with_text));
        with_text.notification_title = Some("Live soon".to_string());
        assert!(!has_notification_text(&with_text));
        with_text.notification_body = Some("Starts now".to_string());
        assert!(has_notification_text(&with_text));
    }

    #[test]
    fn notification_id_is_stable_and_avoids_collisions() {
        // FNV-1a of "a" as the original computes it, shifted right by one.
        let id = notification_id_for_video("a", &[]);
        assert_eq!(id, 1_913_001_110);
        assert!((0..=0x7fff_ffff).contains(&id));
        let taken = vec![record("other", id, 0.0)];
        assert_eq!(
            notification_id_for_video("a", &taken),
            (id + 1) & 0x7fff_ffff
        );
        let existing = vec![record("a", 42, 0.0)];
        assert_eq!(notification_id_for_video("a", &existing), 42);
    }

    #[test]
    fn only_the_exact_true_string_pauses() {
        assert!(live_reminders_paused(Some("true")));
        assert!(!live_reminders_paused(Some("false")));
        assert!(!live_reminders_paused(None));
    }
}
