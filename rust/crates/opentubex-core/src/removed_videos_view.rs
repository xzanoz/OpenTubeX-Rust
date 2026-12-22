//! Pure decisions of `src/renderer/views/RemovedVideos/RemovedVideos.vue`.
//!
//! Caller boundary: Vue reactivity, i18n/date formatting, store getters,
//! Electron IPC (`list`/`getHistory`/`setKept`/`dismiss`), timers, routing
//! and DOM scrolling stay with the caller. It hands in plain row fields.

pub const STATUS_VALUES: [&str; 6] = [
    "",
    "deleted",
    "private",
    "unlisted",
    "unavailable",
    "unverified",
];
pub const DETECTED_VALUES: [&str; 4] = ["", "7", "30", "365"];
pub const DAY_MS: i64 = 86_400_000;
pub const CLOCK_TICK_MS: u64 = 60_000;
pub const CHANNEL_AVATAR_SIZE: u32 = 48;

/// Status icon; unknown statuses have none (`STATUS_ICONS[status]`).
pub fn status_icon(status: &str) -> Option<&'static str> {
    match status {
        "deleted" => Some("trash"),
        "private" => Some("lock"),
        "unlisted" => Some("link"),
        "unavailable" => Some("ban"),
        "unverified" => Some("circle-question"),
        _ => None,
    }
}
/// i18n key suffix of `statusName`; anything unknown is Unverified.
pub fn status_name_key(status: &str) -> &'static str {
    match status {
        "deleted" => "Deleted",
        "private" => "Private",
        "unlisted" => "Unlisted",
        "unavailable" => "Unavailable",
        _ => "Unverified",
    }
}
/// Detected-filter cutoff: `now - days * DAY_MS`, or 0 for "any time"
/// (empty or unparsable filter, matching `Number('')` falsiness via caller
/// passing `None`).
pub fn detected_after(now_ms: i64, filter_days: Option<i64>) -> i64 {
    match filter_days {
        Some(days) if days != 0 => now_ms - days * DAY_MS,
        _ => 0,
    }
}
/// One row passes the three filters; empty filter matches everything.
pub fn video_matches(
    channel_id: &str,
    status: &str,
    detected_at: i64,
    channel_filter: &str,
    status_filter: &str,
    detected_after_ms: i64,
) -> bool {
    (channel_filter.is_empty() || channel_id == channel_filter)
        && (status_filter.is_empty() || status == status_filter)
        && detected_at >= detected_after_ms
}
/// Channel display name falls back to the id when empty/missing.
pub fn channel_display_name<'a>(name: Option<&'a str>, id: &'a str) -> &'a str {
    name.filter(|name| !name.is_empty()).unwrap_or(id)
}
/// First occurrence per channel wins; caller sorts by locale afterwards.
pub fn dedupe_channels<'a>(rows: &[(&'a str, Option<&'a str>)]) -> Vec<(&'a str, &'a str)> {
    let mut out: Vec<(&str, &str)> = Vec::new();
    for (id, name) in rows {
        if !id.is_empty() && !out.iter().any(|(seen, _)| seen == id) {
            out.push((id, channel_display_name(*name, id)));
        }
    }
    out
}
/// Avatar URL resized to the row size: first `=s<digits>` becomes `=s48`.
pub fn resized_channel_avatar(url: &str) -> String {
    if let Some(pos) = url.find("=s") {
        let rest = &url[pos + 2..];
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 {
            return format!(
                "{}=s{}{}",
                &url[..pos],
                CHANNEL_AVATAR_SIZE,
                &rest[digits..]
            );
        }
    }
    url.to_string()
}
/// Thumbnail shown: hidden preference wins; saved thumbnail beats the
/// video's own (caller builds that URL when this returns `None` marker
/// via `use_own_thumbnail`).
pub fn saved_thumbnail(preference_hidden: bool, saved: Option<&str>) -> Option<&str> {
    if preference_hidden {
        None
    } else {
        saved
    }
}
pub fn use_own_thumbnail(preference_hidden: bool, saved: Option<&str>) -> bool {
    !preference_hidden && saved.is_none()
}
/// Highlight request applies only to a string id present in the list.
pub fn should_highlight(requested: Option<&str>, video_ids: &[&str]) -> bool {
    requested.is_some_and(|id| video_ids.contains(&id))
}
/// Optimistic kept toggle: only the matching entry changes.
pub fn with_kept<'a>(
    entries: &[(&'a str, bool)],
    video_id: &str,
    kept: bool,
) -> Vec<(&'a str, bool)> {
    entries
        .iter()
        .map(|(id, old)| (*id, if *id == video_id { kept } else { *old }))
        .collect()
}
/// Optimistic dismiss removes the entry.
pub fn without_video<'a>(entries: &[&'a str], video_id: &str) -> Vec<&'a str> {
    entries
        .iter()
        .copied()
        .filter(|id| *id != video_id)
        .collect()
}
/// A load response counts only if no newer load started.
pub fn load_is_current(request: u64, latest: u64) -> bool {
    request == latest
}
/// Bookmark icon style: solid when kept, regular otherwise.
pub fn bookmark_style(kept: bool) -> &'static str {
    if kept {
        "fas"
    } else {
        "far"
    }
}
/// Empty-state icon depends on whether any videos exist at all.
pub fn empty_icon(total_videos: usize) -> &'static str {
    if total_videos > 0 {
        "magnifying-glass"
    } else {
        "video-slash"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn statuses() {
        assert_eq!(status_icon("private"), Some("lock"));
        assert_eq!(status_icon("pending"), None);
        assert_eq!(status_name_key("whatever"), "Unverified");
        assert_eq!(STATUS_VALUES.len(), 6);
    }
    #[test]
    fn filtering() {
        assert_eq!(detected_after(100 * DAY_MS, Some(7)), 93 * DAY_MS);
        assert_eq!(detected_after(5, None), 0);
        assert!(video_matches("c1", "deleted", 10, "", "", 0));
        assert!(!video_matches("c1", "deleted", 10, "c2", "", 0));
        assert!(!video_matches("c1", "deleted", 10, "", "", 11));
    }
    #[test]
    fn channels_and_rows() {
        let rows = [
            ("c1", Some("One")),
            ("c1", Some("Dup")),
            ("c2", None),
            ("", Some("X")),
        ];
        assert_eq!(dedupe_channels(&rows), vec![("c1", "One"), ("c2", "c2")]);
        assert_eq!(
            resized_channel_avatar("https://x=s176-c"),
            "https://x=s48-c"
        );
        assert_eq!(resized_channel_avatar("https://x"), "https://x");
        assert_eq!(saved_thumbnail(true, Some("t")), None);
        assert!(use_own_thumbnail(false, None));
        assert!(should_highlight(Some("v1"), &["v1", "v2"]));
        assert_eq!(
            with_kept(&[("a", false), ("b", true)], "a", true),
            vec![("a", true), ("b", true)]
        );
        assert_eq!(without_video(&["a", "b"], "a"), vec!["b"]);
        assert!(!load_is_current(1, 2));
    }
}
