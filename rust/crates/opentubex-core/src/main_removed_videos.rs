//! Pure decisions of `src/main/removedVideos.js`.
//!
//! Caller boundary: Electron IPC, datastores, settings reads, timers,
//! notifications and UUID generation stay with the caller. It hands in
//! timestamps, counts and classified statuses. Classification itself lives
//! in `src/removedVideos.js` and is not ported here.

pub const TYPE: &str = "removed-video";
pub const CHANNEL_TYPE: &str = "removed-video-channel";
pub const SCAN_ID: &str = "removed-video-scan";
/// Statuses a check may report besides `available`/`uncertain`:
/// `REMOVED_VIDEO_STATUSES` minus `unverified`.
pub const REMOVAL_STATUSES: [&str; 4] = ["deleted", "private", "unlisted", "unavailable"];
pub const CLAIM_LEASE_MS: i64 = 5 * 60_000;
pub const SCAN_TICK_MS: i64 = 15 * 60_000;
pub const SCAN_VIDEO_LIMIT: usize = 30;
pub const SCAN_CHANNEL_LIMIT: usize = 10;
pub const VIEW_DROP_VIDEO_LIMIT: usize = 100;
pub const CHECK_SPACING_MS: i64 = 30_000;
pub const CONFIRMATION_DELAY_MS: i64 = 30 * 60_000;
pub const RETRY_DELAYS_MS: [i64; 3] = [60 * 60_000, 3 * 60 * 60_000, 12 * 60 * 60_000];
pub const CLEANUP_INTERVAL_MS: i64 = 60 * 60_000;
pub const MAX_TEXT_LENGTH: usize = 1000;
/// Timer overflow cap: `2 ** 31 - 1`.
pub const MAX_TIMER_MS: i64 = 2_147_483_647;

pub fn removed_video_id(video_id: &str) -> String {
    format!("{TYPE}:{video_id}")
}
pub fn channel_doc_id(channel_id: &str) -> String {
    format!("{CHANNEL_TYPE}:{channel_id}")
}
/// Id part of a doc id built by [`removed_video_id`]; JS slices blindly.
pub fn video_id_of(doc_id: &str) -> &str {
    doc_id.get(TYPE.len() + 1..).unwrap_or("")
}
/// `text`: strings truncated to 1000 chars (JS UTF-16 units; caller
/// boundary note: astral chars count once here), anything else empty.
pub fn truncated_text(value: Option<&str>) -> String {
    value
        .map(|text| text.chars().take(MAX_TEXT_LENGTH).collect())
        .unwrap_or_default()
}
/// `Number(value) || 0` for already-parsed numbers: NaN becomes 0.
pub fn number_or_zero(value: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value
    }
}
/// Notification title key per status; unknown falls to Unavailable.
pub fn notification_title_key(status: &str) -> &'static str {
    match status {
        "deleted" => "Removed Videos.Notifications.Deleted",
        "private" => "Removed Videos.Notifications.Private",
        "unlisted" => "Removed Videos.Notifications.Unlisted",
        _ => "Removed Videos.Notifications.Unavailable",
    }
}
/// A reported status is accepted only from the check-result set.
pub fn is_check_result(status: &str) -> bool {
    status == "available" || status == "uncertain" || REMOVAL_STATUSES.contains(&status)
}
/// Tracking needs both settings strictly true.
pub fn tracking_enabled(metadata_cache: bool, track_removed: bool) -> bool {
    metadata_cache && track_removed
}
/// Latest feed title: saved original, else pending feed title, else the
/// stored feed title; empty strings fall through (JS `||`).
pub fn latest_feed_title<'a>(
    saved: Option<&'a str>,
    pending: Option<&'a str>,
    stored: Option<&'a str>,
) -> Option<&'a str> {
    [saved, pending, stored]
        .into_iter()
        .flatten()
        .find(|title| !title.is_empty())
}
/// Due time of the `index`-th queued check.
pub fn queued_due_at(start_ms: i64, index: usize) -> i64 {
    start_ms + index as i64 * CHECK_SPACING_MS
}
/// Scan due check: a future last scan (clock set back) does not hold off
/// the next one; a cleared cache does.
pub fn scan_due(now_ms: i64, last_scan_ms: i64, interval_hours: f64, cleared_at_ms: i64) -> bool {
    if !interval_hours.is_finite() || interval_hours <= 0.0 {
        return false;
    }
    if now_ms < cleared_at_ms {
        return false;
    }
    !(last_scan_ms <= now_ms && ((now_ms - last_scan_ms) as f64) < interval_hours * 3_600_000.0)
}
/// Cleanup runs at most hourly and needs a positive retention.
pub fn cleanup_due(now_ms: i64, last_cleanup_ms: i64, retention_days: f64) -> bool {
    now_ms - last_cleanup_ms >= CLEANUP_INTERVAL_MS
        && retention_days.is_finite()
        && retention_days > 0.0
}
/// Entries detected before this are expired.
pub fn expiry_cutoff(now_ms: i64, retention_days: f64) -> f64 {
    now_ms as f64 - retention_days * 86_400_000.0
}
/// Next-check timer delay, capped against overflow; `None` = fire now.
pub fn schedule_delay_ms(next_due_ms: i64, now_ms: i64) -> Option<i64> {
    let delay = next_due_ms - now_ms;
    if delay <= 0 {
        None
    } else {
        Some(delay.min(MAX_TIMER_MS))
    }
}
/// Claim floor: first check starts spacing after the previous claim,
/// unless that claim is in the future (clock set back).
pub fn claim_floor_ms(last_claim_ms: Option<i64>, now_ms: i64) -> Option<i64> {
    last_claim_ms
        .filter(|last| *last <= now_ms)
        .map(|last| last + CHECK_SPACING_MS)
}
/// A queued doc is claimable when tracked, scheduled, and not held by a
/// live claim (`claim && nextCheckAt > now` waits).
pub fn claimable(tracked: bool, next_check_at: Option<i64>, has_claim: bool, now_ms: i64) -> bool {
    tracked && next_check_at.is_some_and(|due| !(has_claim && due > now_ms))
}
/// Lease end written for the claimed doc.
pub fn claim_lease_end_ms(now_ms: i64) -> i64 {
    now_ms + CLAIM_LEASE_MS
}

/// What applying one video result does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultAction {
    /// Available again: drop the record.
    Drop,
    /// Uncertain: retry after this delay (attempts already incremented).
    Retry { attempts: usize, delay_ms: i64 },
    /// Uncertain past the last retry: counts as unverified.
    Unverified { attempts: usize },
    /// First sighting, or confirmation contradicted: wait for a match.
    AwaitConfirmation,
    /// Second matching check: removal confirmed.
    Confirm,
}
pub fn result_action(status: &str, first_result: Option<&str>, attempts: usize) -> ResultAction {
    match status {
        "available" => ResultAction::Drop,
        "uncertain" => {
            let attempts = attempts + 1;
            if attempts > RETRY_DELAYS_MS.len() {
                ResultAction::Unverified { attempts }
            } else {
                ResultAction::Retry {
                    attempts,
                    delay_ms: RETRY_DELAYS_MS[attempts - 1],
                }
            }
        }
        _ if first_result == Some(status) => ResultAction::Confirm,
        _ => ResultAction::AwaitConfirmation,
    }
}
/// A report counts only for a pending doc whose claim is still live.
pub fn report_accepted(
    pending: bool,
    claim_matches: bool,
    next_check_at: i64,
    now_ms: i64,
) -> bool {
    pending && claim_matches && next_check_at > now_ms
}
/// Channel result validity: string id, count null or a valid view count
/// (caller classifies the count).
pub fn channel_result_valid(has_channel_id: bool, view_count_ok: bool) -> bool {
    has_channel_id && view_count_ok
}
/// List row history flag: any saved revision, or more than one feed title.
pub fn has_history(revision_count: usize, feed_title_count: usize) -> bool {
    revision_count > 0 || feed_title_count > 1
}
/// Kept flag is strictly `=== true`.
pub fn kept_flag(kept: Option<bool>) -> bool {
    kept == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_and_text() {
        assert_eq!(removed_video_id("abc"), "removed-video:abc");
        assert_eq!(video_id_of("removed-video:abc"), "abc");
        assert_eq!(channel_doc_id("c1"), "removed-video-channel:c1");
        assert_eq!(truncated_text(None), "");
        assert_eq!(truncated_text(Some(&"x".repeat(1001))).len(), 1000);
        assert_eq!(number_or_zero(f64::NAN), 0.0);
    }
    #[test]
    fn scheduling() {
        assert_eq!(queued_due_at(1_000, 2), 61_000);
        assert!(scan_due(10 * 3_600_000, 0, 1.0, 0));
        assert!(!scan_due(1_000, 0, 1.0, 0));
        assert!(scan_due(1_000, 999_999, 1.0, 0)); // future last scan
        assert!(!scan_due(10_000_000, 0, 0.0, 0));
        assert!(!cleanup_due(1_000, 0, 30.0));
        assert!(cleanup_due(CLEANUP_INTERVAL_MS, 0, 30.0));
        assert_eq!(schedule_delay_ms(500, 1_000), None);
        assert_eq!(schedule_delay_ms(i64::MAX / 2, 0), Some(MAX_TIMER_MS));
        assert_eq!(claim_floor_ms(Some(1_000), 2_000), Some(31_000));
        assert_eq!(claim_floor_ms(Some(5_000), 2_000), None);
    }
    #[test]
    fn results() {
        assert!(is_check_result("uncertain") && is_check_result("deleted"));
        assert!(!is_check_result("unverified"));
        assert_eq!(result_action("available", None, 0), ResultAction::Drop);
        assert_eq!(
            result_action("uncertain", None, 0),
            ResultAction::Retry {
                attempts: 1,
                delay_ms: RETRY_DELAYS_MS[0]
            }
        );
        assert_eq!(
            result_action("uncertain", None, 3),
            ResultAction::Unverified { attempts: 4 }
        );
        assert_eq!(
            result_action("deleted", Some("private"), 0),
            ResultAction::AwaitConfirmation
        );
        assert_eq!(
            result_action("deleted", Some("deleted"), 0),
            ResultAction::Confirm
        );
        assert!(report_accepted(true, true, 2_000, 1_000));
        assert!(!report_accepted(true, true, 1_000, 1_000));
        assert!(has_history(0, 2) && !has_history(0, 1));
        assert_eq!(
            latest_feed_title(Some(""), Some("Pending"), None),
            Some("Pending")
        );
    }
}
