//! Port of `src/renderer/views/Downloads/Downloads.vue`.
//! Vue reactivity, store commits, yt-dlp calls, and toasts stay with the
//! caller; this module holds the pure list classification rules.

/// More finished rows than fit in a tall window mount with the page.
pub const FIRST_SCREEN_ROWS: usize = 20;
pub const DATE_FILTER_VALUES: [&str; 4] = ["", "week", "month", "year"];
pub const SORT_VALUES: [&str; 4] = ["date-desc", "date-asc", "size-desc", "size-asc"];
pub const DEFAULT_SORT: &str = "date-desc";

// Interrupted was running when the app stopped, so it stays active
// (not queued or finished) until resumed or canceled.
const LIVE_STATUSES: [&str; 5] = [
    "preparing",
    "downloading",
    "processing",
    "pausing",
    "interrupted",
];
const UNFINISHED_STATUSES: [&str; 8] = [
    "queued",
    "preparing",
    "downloading",
    "processing",
    "pausing",
    "paused",
    "interrupted",
    "cancelled",
];

pub fn is_active(status: &str, started: bool) -> bool {
    LIVE_STATUSES.contains(&status) || (status == "paused" && started)
}

pub fn is_queued(status: &str, started: bool) -> bool {
    status == "queued" || (status == "paused" && !started)
}

/// Queued order key: queue position, falling back to the download id.
pub fn queue_sort_key(queue_position: Option<i64>, id: i64) -> i64 {
    queue_position.unwrap_or(id)
}

pub fn is_cancelled(status: &str) -> bool {
    status == "cancelled"
}

pub fn is_finished(status: &str) -> bool {
    !UNFINISHED_STATUSES.contains(&status)
}

pub fn is_completed(status: &str) -> bool {
    status == "completed"
}

pub fn is_other_finished(status: &str) -> bool {
    is_finished(status) && !is_completed(status)
}

pub fn is_failed(status: &str) -> bool {
    status == "failed"
}

/// Pausing all leaves live recordings running.
pub fn is_pausable(status: &str, live: bool) -> bool {
    ["queued", "preparing", "downloading", "processing"].contains(&status) && !live
}

pub fn is_resumable(status: &str) -> bool {
    ["paused", "pausing", "interrupted"].contains(&status)
}

pub fn is_clearable(status: &str, availability: &str) -> bool {
    ["failed", "cancelled", "skipped"].contains(&status)
        || (status == "completed" && availability == "missing")
}

/// Download keys newest first: numeric ids in descending order.
pub fn sorted_download_keys(mut ids: Vec<i64>) -> Vec<i64> {
    ids.sort_unstable_by(|a, b| b.cmp(a));
    ids
}

/// A rebuilt list keeps the previous one when it holds the same items, so
/// lists and filters built from it stay as they are.
pub fn keep_unchanged_list<'a, T: PartialEq>(previous: Option<&'a [T]>, next: &'a [T]) -> &'a [T] {
    match previous {
        Some(previous) if previous == next => previous,
        _ => next,
    }
}

/// Format filter values: All first, then each format once, sorted.
pub fn format_filter_values(formats: &[&str]) -> Vec<String> {
    let mut unique: Vec<&str> = Vec::new();
    for format in formats {
        if !unique.contains(format) {
            unique.push(format);
        }
    }
    unique.sort_unstable();
    let mut values = vec![String::new()];
    values.extend(unique.iter().map(|f| f.to_string()));
    values
}

pub fn format_filter_label(format: &str) -> String {
    if format.is_empty() {
        "Downloads.All Formats".to_string()
    } else {
        format.to_uppercase()
    }
}

/// Visible finished downloads: filtered completed, then other finished.
pub fn visible_finished<T: Clone>(completed: &[T], other_finished: &[T]) -> Vec<T> {
    completed.iter().chain(other_finished).cloned().collect()
}

/// Filters reset when no completed downloads remain.
pub fn should_reset_filters(completed_count: usize) -> bool {
    completed_count == 0
}

/// Bulk actions offered in the narrow-page menu, in menu order.
pub fn bulk_actions(
    pausable: usize,
    resumable: usize,
    failed: usize,
    clearable: usize,
) -> Vec<&'static str> {
    let mut actions = Vec::new();
    if pausable > 0 {
        actions.push("pause-all");
    }
    if resumable > 0 {
        actions.push("resume-all");
    }
    if failed > 0 {
        actions.push("retry-all");
    }
    if clearable > 0 {
        actions.push("clear-failed-and-missing");
    }
    actions
}

/// Total size excludes missing files; unknown sizes count as zero.
pub fn total_size_bytes(downloads: &[(&str, Option<u64>)]) -> u64 {
    downloads
        .iter()
        .filter(|(availability, _)| *availability != "missing")
        .map(|(_, size)| size.unwrap_or(0))
        .sum()
}

/// Watch-queue insertion order: play-next inserts reversed so the first
/// video ends up next.
pub fn queue_insertion_order<T: Clone>(videos: &[T], play_next: bool) -> Vec<T> {
    if play_next {
        videos.iter().rev().cloned().collect()
    } else {
        videos.to_vec()
    }
}

/// A retry payload built from the record is a playlist when it has one.
pub fn retry_is_playlist(playlist_id: Option<&str>) -> bool {
    playlist_id.is_some_and(|id| !id.is_empty())
}

/// A retry that started under a new id clears the old record; a result
/// without an id is a failure.
pub fn retry_clears_old(result_id: Option<i64>, download_id: i64) -> bool {
    result_id.is_some_and(|id| id != download_id)
}

pub fn retry_failed(result_id: Option<i64>) -> bool {
    result_id.is_none()
}

/// Completed downloads without a recorded size trigger a refresh.
pub fn needs_size_refresh(completed_without_size_ids: &[i64]) -> bool {
    !completed_without_size_ids.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_classification() {
        assert!(is_active("downloading", false));
        assert!(is_active("paused", true));
        assert!(!is_active("paused", false));
        // Interrupted stays active and unfinished, never queued.
        assert!(is_active("interrupted", false));
        assert!(is_active("interrupted", true));
        assert!(!is_queued("interrupted", false));
        assert!(!is_finished("interrupted"));
        assert!(!is_other_finished("interrupted"));
        assert!(!is_failed("interrupted"));
        assert!(is_queued("queued", true));
        assert!(is_queued("paused", false));
        assert_eq!(queue_sort_key(None, 7), 7);
        assert_eq!(queue_sort_key(Some(2), 7), 2);
        assert!(is_cancelled("cancelled"));
        assert!(is_finished("completed"));
        assert!(is_finished("failed"));
        assert!(!is_finished("paused"));
        assert!(is_other_finished("skipped"));
        assert!(!is_other_finished("completed"));
        assert!(is_failed("failed"));
    }

    #[test]
    fn bulk_and_clearable_rules() {
        assert!(is_pausable("queued", false));
        assert!(!is_pausable("downloading", true));
        assert!(!is_pausable("paused", false));
        assert!(is_resumable("pausing"));
        assert!(is_resumable("interrupted"));
        assert!(!is_pausable("interrupted", false));
        assert!(!is_clearable("interrupted", "available"));
        assert!(is_clearable("failed", "available"));
        assert!(is_clearable("completed", "missing"));
        assert!(!is_clearable("completed", "available"));
        assert_eq!(bulk_actions(1, 0, 2, 0), vec!["pause-all", "retry-all"]);
        assert!(bulk_actions(0, 0, 0, 0).is_empty());
    }

    #[test]
    fn lists_and_totals() {
        assert_eq!(sorted_download_keys(vec![3, 10, 1]), vec![10, 3, 1]);
        let previous = [1, 2];
        let same = [1, 2];
        let changed = [1, 3];
        assert!(std::ptr::eq(
            keep_unchanged_list(Some(&previous), &same),
            &previous
        ));
        assert!(std::ptr::eq(
            keep_unchanged_list(Some(&previous), &changed),
            &changed
        ));
        assert_eq!(
            format_filter_values(&["mp4", "mp3", "mp4"]),
            vec!["", "mp3", "mp4"]
        );
        assert_eq!(format_filter_label("mp4"), "MP4");
        assert_eq!(format_filter_label(""), "Downloads.All Formats");
        assert_eq!(visible_finished(&[1, 2], &[3]), vec![1, 2, 3]);
        assert!(should_reset_filters(0));
        assert!(!should_reset_filters(1));
        assert_eq!(
            total_size_bytes(&[
                ("available", Some(10)),
                ("missing", Some(5)),
                ("available", None)
            ]),
            10
        );
    }

    #[test]
    fn queue_and_retry_rules() {
        assert_eq!(queue_insertion_order(&[1, 2, 3], true), vec![3, 2, 1]);
        assert_eq!(queue_insertion_order(&[1, 2, 3], false), vec![1, 2, 3]);
        assert!(retry_is_playlist(Some("PL1")));
        assert!(!retry_is_playlist(Some("")));
        assert!(!retry_is_playlist(None));
        assert!(retry_clears_old(Some(9), 7));
        assert!(!retry_clears_old(Some(7), 7));
        assert!(retry_failed(None));
        assert!(needs_size_refresh(&[1]));
        assert!(!needs_size_refresh(&[]));
    }
}
