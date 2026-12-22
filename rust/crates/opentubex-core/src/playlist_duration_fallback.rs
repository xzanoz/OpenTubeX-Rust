//! Port of the sort-order and duration-fallback logic of
//! `src/renderer/helpers/playlists.js`, as exercised by
//! `tests/unit/playlist-duration-fallback.test.mjs`.
//!
//! The caller owns the playlist/history data and the locale: JavaScript
//! sorts titles and authors with `Intl.Collator([locale, 'en'])`, which has
//! no dependency-free Rust equivalent, so text comparison here is
//! case-insensitive Unicode order. That matches the collator for the
//! tested inputs but can differ for locale-specific ordering. Loosely
//! typed JavaScript fields arrive as `Option`s: a non-number
//! `lengthSeconds` (such as `''`) is `None`.

use std::cmp::Ordering;
use std::collections::HashMap;

pub mod sort_by_values {
    pub const DATE_ADDED_NEWEST: &str = "date_added_descending";
    pub const DATE_ADDED_OLDEST: &str = "date_added_ascending";
    pub const PUBLISHED_NEWEST: &str = "published_descending";
    pub const PUBLISHED_OLDEST: &str = "published_ascending";
    pub const AUTHOR_ASCENDING: &str = "author_ascending";
    pub const AUTHOR_DESCENDING: &str = "author_descending";
    pub const VIDEO_TITLE_ASCENDING: &str = "video_title_ascending";
    pub const VIDEO_TITLE_DESCENDING: &str = "video_title_descending";
    pub const VIDEO_DURATION_ASCENDING: &str = "video_duration_ascending";
    pub const VIDEO_DURATION_DESCENDING: &str = "video_duration_descending";
    pub const CUSTOM: &str = "custom";
}

use sort_by_values as sort;

/// The sort orders YouTube also has, as its `playlistVideoOrder` values.
pub fn youtube_playlist_order(sort_order: &str) -> Option<u32> {
    match sort_order {
        sort::CUSTOM => Some(0),
        sort::DATE_ADDED_NEWEST => Some(1),
        sort::DATE_ADDED_OLDEST => Some(2),
        sort::PUBLISHED_NEWEST => Some(4),
        sort::PUBLISHED_OLDEST => Some(5),
        _ => None,
    }
}

/// Values written by a newer version are not sort orders this one knows.
pub fn is_playlist_sort_order(value: &str) -> bool {
    matches!(
        value,
        sort::DATE_ADDED_NEWEST
            | sort::DATE_ADDED_OLDEST
            | sort::PUBLISHED_NEWEST
            | sort::PUBLISHED_OLDEST
            | sort::AUTHOR_ASCENDING
            | sort::AUTHOR_DESCENDING
            | sort::VIDEO_TITLE_ASCENDING
            | sort::VIDEO_TITLE_DESCENDING
            | sort::VIDEO_DURATION_ASCENDING
            | sort::VIDEO_DURATION_DESCENDING
            | sort::CUSTOM
    )
}

pub fn is_duration_sort_order(sort_order: &str) -> bool {
    sort_order == sort::VIDEO_DURATION_ASCENDING || sort_order == sort::VIDEO_DURATION_DESCENDING
}

/// A channel's uploads list (`UU…`) or one of its variants, such as `UULF…`
/// for its videos or `UUPS…` for its popular Shorts, which hold only its
/// own videos.
pub fn is_channel_uploads_playlist(playlist_id: &str) -> bool {
    let Some(rest) = playlist_id.strip_prefix("UU") else {
        return false;
    };
    let id_part = if rest.len() == 24 && rest[..2].chars().all(|c| c.is_ascii_uppercase()) {
        &rest[2..]
    } else {
        rest
    };
    id_part.len() == 22
        && id_part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// A channel's uploads list that YouTube sorts newest first: all uploads,
/// or its videos, live streams or Shorts.
fn is_newest_first_uploads_playlist(playlist_id: &str) -> bool {
    let Some(rest) = playlist_id.strip_prefix("UU") else {
        return false;
    };
    let id_part = ["LF", "LV", "SH"]
        .iter()
        .find_map(|prefix| rest.strip_prefix(prefix))
        .unwrap_or(rest);
    id_part.len() == 22
        && id_part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Sort orders available for remote YouTube playlists, which have no
/// date-added metadata and only have publish timestamps on some backends. A
/// channel's uploads list has a single author, so it leaves out sorting by
/// author, and a newest-first one is already sorted by date, so it only
/// adds oldest first.
pub fn get_remote_playlist_sort_order_values(
    has_published_dates: bool,
    playlist_id: &str,
) -> Vec<&'static str> {
    let mut values = vec![sort::CUSTOM];
    if is_newest_first_uploads_playlist(playlist_id) {
        values.push(sort::PUBLISHED_OLDEST);
    } else if has_published_dates {
        values.push(sort::PUBLISHED_NEWEST);
        values.push(sort::PUBLISHED_OLDEST);
    }
    if !is_channel_uploads_playlist(playlist_id) {
        values.push(sort::AUTHOR_ASCENDING);
        values.push(sort::AUTHOR_DESCENDING);
    }
    values.push(sort::VIDEO_TITLE_ASCENDING);
    values.push(sort::VIDEO_TITLE_DESCENDING);
    values.push(sort::VIDEO_DURATION_ASCENDING);
    values.push(sort::VIDEO_DURATION_DESCENDING);
    values
}

/// The sort order a user playlist shows: its own, or the setting.
pub fn get_playlist_sort_order<'a>(
    playlist_sort_order: Option<&'a str>,
    default_sort_order: &'a str,
) -> &'a str {
    match playlist_sort_order {
        Some(value) if is_playlist_sort_order(value) => value,
        _ => default_sort_order,
    }
}

/// Whether a playlist synced from YouTube shows its videos as saved for
/// this sort order. They are saved in the order YouTube lists them, which
/// follows the playlist's sort order there, also after videos were moved on
/// YouTube. Sorting by the dates here would hide those moves. YouTube sorts
/// Liked videos itself, so that one sorts here.
pub fn is_sorted_by_youtube(youtube_playlist_id: Option<&str>, sort_order: &str) -> bool {
    matches!(youtube_playlist_id, Some(id) if id != "LL")
        && youtube_playlist_order(sort_order).is_some()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaylistItem {
    pub video_id: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub length_seconds: Option<f64>,
    pub published: Option<f64>,
    pub time_added: f64,
    pub is_upcoming: bool,
    pub live_now: bool,
}

pub fn video_duration_present(item: &PlaylistItem) -> bool {
    matches!(item.length_seconds, Some(seconds) if !seconds.is_nan() && seconds != 0.0)
}

pub fn video_duration_with_fallback(item: &PlaylistItem) -> f64 {
    if video_duration_present(item) {
        item.length_seconds.expect("present duration")
    } else {
        0.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FilledDurations {
    pub items: Vec<PlaylistItem>,
    pub any_video_missing_duration: bool,
}

/// Returns the playlist items with missing durations filled from matching
/// history entries (`history_cache_by_id` maps video ID to its history
/// `lengthSeconds`). Only the items that need a duration are changed.
/// Upcoming and live videos have no duration yet, so they do not count as
/// missing one.
pub fn fill_missing_playlist_video_durations(
    playlist_items: &[PlaylistItem],
    history_cache_by_id: &HashMap<String, Option<f64>>,
) -> FilledDurations {
    let mut any_video_missing_duration = false;
    let items = playlist_items
        .iter()
        .map(|video| {
            if video_duration_present(video) {
                return video.clone();
            }
            let fetched = match history_cache_by_id.get(&video.video_id) {
                Some(Some(seconds)) if !seconds.is_nan() && *seconds != 0.0 => *seconds,
                _ => 0.0,
            };
            if fetched == 0.0 && !video.is_upcoming && !video.live_now {
                any_video_missing_duration = true;
            }
            PlaylistItem {
                length_seconds: Some(fetched),
                ..video.clone()
            }
        })
        .collect();
    FilledDurations {
        items,
        any_video_missing_duration,
    }
}

fn published_with_fallback(item: &PlaylistItem) -> f64 {
    match item.published {
        Some(published) if !published.is_nan() && published != 0.0 => published,
        _ => 0.0,
    }
}

fn compare_text(a: Option<&str>, b: Option<&str>) -> Ordering {
    let a = a.unwrap_or("");
    let b = b.unwrap_or("");
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

fn compare_numbers(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

fn compare_two_playlist_items(a: &PlaylistItem, b: &PlaylistItem, sort_order: &str) -> Ordering {
    match sort_order {
        sort::DATE_ADDED_NEWEST => compare_numbers(b.time_added, a.time_added),
        sort::DATE_ADDED_OLDEST => compare_numbers(a.time_added, b.time_added),
        sort::PUBLISHED_NEWEST => {
            compare_numbers(published_with_fallback(b), published_with_fallback(a))
        }
        sort::PUBLISHED_OLDEST => {
            compare_numbers(published_with_fallback(a), published_with_fallback(b))
        }
        sort::VIDEO_TITLE_ASCENDING => compare_text(a.title.as_deref(), b.title.as_deref()),
        sort::VIDEO_TITLE_DESCENDING => compare_text(b.title.as_deref(), a.title.as_deref()),
        sort::AUTHOR_ASCENDING => compare_text(a.author.as_deref(), b.author.as_deref()),
        sort::AUTHOR_DESCENDING => compare_text(b.author.as_deref(), a.author.as_deref()),
        sort::VIDEO_DURATION_ASCENDING => compare_numbers(
            video_duration_with_fallback(a),
            video_duration_with_fallback(b),
        ),
        sort::VIDEO_DURATION_DESCENDING => compare_numbers(
            video_duration_with_fallback(b),
            video_duration_with_fallback(a),
        ),
        // Unknown sort order: JavaScript logs an error and keeps the order.
        _ => Ordering::Equal,
    }
}

pub fn get_sorted_playlist_items(
    playlist_items: &[PlaylistItem],
    sort_order: &str,
    reversed: bool,
) -> Vec<PlaylistItem> {
    if sort_order == sort::CUSTOM {
        let mut items = playlist_items.to_vec();
        if reversed {
            items.reverse();
        }
        return items;
    }
    let mut items = playlist_items.to_vec();
    items.sort_by(|a, b| {
        let (first, second) = if reversed { (b, a) } else { (a, b) };
        compare_two_playlist_items(first, second, sort_order)
    });
    items
}

/// Sorts the videos of a remote playlist. A newest-first uploads list shows
/// oldest first as its own order reversed, which keeps the order of videos
/// whose relative upload dates, such as "1 year ago", are the same.
pub fn get_sorted_remote_playlist_items(
    playlist_id: &str,
    playlist_items: &[PlaylistItem],
    sort_order: &str,
    reversed: bool,
) -> Vec<PlaylistItem> {
    if sort_order == sort::PUBLISHED_OLDEST && is_newest_first_uploads_playlist(playlist_id) {
        let mut items = playlist_items.to_vec();
        if !reversed {
            items.reverse();
        }
        return items;
    }
    get_sorted_playlist_items(playlist_items, sort_order, reversed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(video_id: &str) -> PlaylistItem {
        PlaylistItem {
            video_id: video_id.to_string(),
            ..PlaylistItem::default()
        }
    }

    fn ids(items: &[PlaylistItem]) -> Vec<&str> {
        items.iter().map(|item| item.video_id.as_str()).collect()
    }

    // Mirrors tests/unit/playlist-duration-fallback.test.mjs.
    #[test]
    fn fills_missing_duration_from_matching_history_entry() {
        let mut known = item("known-duration");
        known.length_seconds = Some(90.0);
        let playlist_items = vec![item("missing-duration"), known];
        let history = HashMap::from([
            ("missing-duration".to_string(), Some(125.0)),
            ("known-duration".to_string(), Some(200.0)),
        ]);
        let filled = fill_missing_playlist_video_durations(&playlist_items, &history);
        assert!(!filled.any_video_missing_duration);
        assert_eq!(filled.items[0].length_seconds, Some(125.0));
        assert_eq!(filled.items[1].length_seconds, Some(90.0));
        assert_eq!(playlist_items[0].length_seconds, None);
    }

    #[test]
    fn missing_duration_without_history_counts_unless_upcoming_or_live() {
        let mut upcoming = item("upcoming");
        upcoming.is_upcoming = true;
        let mut live = item("live");
        live.live_now = true;
        let filled =
            fill_missing_playlist_video_durations(&[item("gone"), upcoming, live], &HashMap::new());
        assert!(filled.any_video_missing_duration);
        assert!(filled
            .items
            .iter()
            .all(|item| item.length_seconds == Some(0.0)));
    }

    // Mirrors tests/unit/playlist-duration-fallback.test.mjs.
    #[test]
    fn sorts_by_duration_and_tolerates_missing_text_metadata() {
        let mut v1 = item("v1");
        v1.title = Some("Beta".to_string());
        v1.author = Some("Zed".to_string());
        v1.length_seconds = Some(180.0);
        let mut v2 = item("v2");
        v2.title = Some("Alpha".to_string());
        v2.length_seconds = None; // `''` in JavaScript
        let mut v3 = item("v3");
        v3.title = Some("Gamma".to_string());
        v3.author = Some("Abe".to_string());
        v3.length_seconds = Some(45.0);
        let videos = vec![v1, v2, v3];
        assert_eq!(
            ids(&get_sorted_playlist_items(
                &videos,
                sort::VIDEO_DURATION_ASCENDING,
                false
            )),
            vec!["v2", "v3", "v1"]
        );
        assert_eq!(
            ids(&get_sorted_playlist_items(
                &videos,
                sort::VIDEO_DURATION_DESCENDING,
                false
            )),
            vec!["v1", "v3", "v2"]
        );
        assert_eq!(
            ids(&get_sorted_playlist_items(
                &videos,
                sort::AUTHOR_ASCENDING,
                false
            )),
            vec!["v2", "v3", "v1"]
        );
    }

    // Mirrors tests/unit/playlist-duration-fallback.test.mjs.
    #[test]
    fn remote_sort_options_omit_date_added_and_gate_publish_dates() {
        let with_dates = get_remote_playlist_sort_order_values(true, "");
        assert_eq!(with_dates[0], sort::CUSTOM);
        assert!(!with_dates.contains(&sort::DATE_ADDED_NEWEST));
        assert!(!with_dates.contains(&sort::DATE_ADDED_OLDEST));
        assert!(with_dates.contains(&sort::PUBLISHED_NEWEST));
        assert!(with_dates.contains(&sort::PUBLISHED_OLDEST));
        assert!(with_dates.contains(&sort::VIDEO_DURATION_ASCENDING));
        assert!(with_dates.contains(&sort::VIDEO_DURATION_DESCENDING));

        let without_dates = get_remote_playlist_sort_order_values(false, "");
        assert!(!without_dates.contains(&sort::PUBLISHED_NEWEST));
        assert!(!without_dates.contains(&sort::PUBLISHED_OLDEST));
        assert!(without_dates.contains(&sort::VIDEO_DURATION_ASCENDING));
        assert!(without_dates.contains(&sort::VIDEO_DURATION_DESCENDING));
    }

    // Mirrors tests/unit/playlist-duration-fallback.test.mjs.
    #[test]
    fn newest_first_uploads_sort_oldest_first_as_own_order_reversed() {
        let channel_part = "abcdefghijklmnopqrstuv";
        // Relative dates parsed on later pages come out newer than equal
        // ones parsed earlier.
        let uploads: Vec<PlaylistItem> =
            [("newer", 1_000.0), ("older", 1_005.0), ("oldest", 500.0)]
                .into_iter()
                .map(|(video_id, published)| PlaylistItem {
                    published: Some(published),
                    ..item(video_id)
                })
                .collect();
        for prefix in ["UU", "UULF", "UULV", "UUSH"] {
            let playlist_id = format!("{prefix}{channel_part}");
            assert_eq!(
                ids(&get_sorted_remote_playlist_items(
                    &playlist_id,
                    &uploads,
                    sort::PUBLISHED_OLDEST,
                    false
                )),
                vec!["oldest", "older", "newer"]
            );
            let sort_orders = get_remote_playlist_sort_order_values(false, &playlist_id);
            assert!(sort_orders.contains(&sort::PUBLISHED_OLDEST));
            assert!(!sort_orders.contains(&sort::PUBLISHED_NEWEST));
            assert!(!sort_orders.contains(&sort::AUTHOR_ASCENDING));
        }
        // Popular uploads and other playlists sort by their dates.
        for playlist_id in [format!("UULP{channel_part}"), format!("PL{channel_part}")] {
            assert_eq!(
                ids(&get_sorted_remote_playlist_items(
                    &playlist_id,
                    &uploads,
                    sort::PUBLISHED_OLDEST,
                    false
                )),
                vec!["oldest", "newer", "older"]
            );
        }
        assert!(
            get_remote_playlist_sort_order_values(true, &format!("PL{channel_part}"))
                .contains(&sort::AUTHOR_ASCENDING)
        );
    }
}
