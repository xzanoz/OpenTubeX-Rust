//! Pure decisions of `src/renderer/views/Stats/StatsBreakdown.vue`.
//!
//! Caller boundary: Vue reactivity, i18n/duration formatting, store getters,
//! channel summaries, avatar fetching, routing and DOM focus stay with the
//! caller. It hands in summary numbers and flags.

pub const VIEWS: [&str; 2] = ["channels", "groups"];
pub const SORTS: [&str; 3] = ["time", "videos", "completion"];
pub const COLLAPSED_ROWS: usize = 8;
pub const UNATTRIBUTED_NOTE_MIN_SECONDS: f64 = 60.0;

/// Without groups that have watch time, channels are all there is to show.
pub fn shown_view(selected: &str, group_count: usize) -> &str {
    if group_count > 0 {
        selected
    } else {
        "channels"
    }
}
pub fn show_sort_select(row_count: usize) -> bool {
    row_count > 1
}
pub fn show_tabs(group_count: usize) -> bool {
    group_count > 0
}
pub fn show_show_all(row_count: usize) -> bool {
    row_count > COLLAPSED_ROWS
}
pub fn visible_row_count(row_count: usize, show_all: bool) -> usize {
    if show_all {
        row_count
    } else {
        row_count.min(COLLAPSED_ROWS)
    }
}
/// Tab icon name for a view.
pub fn view_icon(view: &str) -> &'static str {
    if view == "channels" {
        "users"
    } else {
        "layer-group"
    }
}
/// Arrow keys move to the other view (only two views exist).
pub fn other_view(view: &str) -> Option<&'static str> {
    VIEWS.into_iter().find(|other| *other != view)
}
/// `Math.max(0, total - sum(channel seconds))`.
pub fn unattributed_seconds(total: f64, channel_seconds: &[f64]) -> f64 {
    (total - channel_seconds.iter().sum::<f64>()).max(0.0)
}
pub fn show_unattributed_note(seconds: f64) -> bool {
    seconds >= UNATTRIBUTED_NOTE_MIN_SECONDS
}
pub fn show_group_overlap_note(view: &str, row_count: usize) -> bool {
    view == "groups" && row_count > 0
}
pub fn completion_rate(videos: f64, completed: f64) -> f64 {
    if videos > 0.0 {
        completed / videos
    } else {
        0.0
    }
}
pub fn average_seconds_per_video(seconds: f64, videos: f64) -> f64 {
    if videos > 0.0 {
        seconds / videos
    } else {
        0.0
    }
}
/// Bar maximum starts at 1, so shares never divide by zero.
pub fn maximum_seconds(seconds: &[f64]) -> f64 {
    seconds.iter().fold(1.0_f64, |max, s| max.max(*s))
}
pub fn share_percent(seconds: f64, maximum: f64) -> f64 {
    seconds / maximum * 100.0
}

/// One summary row's sort keys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    pub seconds: f64,
    pub videos: f64,
    pub completed: f64,
}
/// Descending compare for a sort, ties broken by seconds (except `time`
/// itself). Returns negative when `a` comes first, like the JS comparator;
/// unknown sorts fall back to `time` ordering by the caller contract.
pub fn compare(sort: &str, a: Summary, b: Summary) -> f64 {
    let primary = match sort {
        "videos" => b.videos - a.videos,
        "completion" => {
            completion_rate(b.videos, b.completed) - completion_rate(a.videos, a.completed)
        }
        _ => b.seconds - a.seconds,
    };
    if primary != 0.0 {
        primary
    } else {
        b.seconds - a.seconds
    }
}
/// `thumbnailUrl`: empty/non-string is none, protocol-relative gets https.
/// Invidious rewriting stays with the caller.
pub fn absolute_thumbnail_url(url: Option<&str>) -> Option<String> {
    match url {
        None | Some("") => None,
        Some(url) if url.starts_with("//") => Some(format!("https:{url}")),
        Some(url) => Some(url.to_string()),
    }
}
/// Row name: summary, then known, then loaded; empty strings fall through
/// (JS `||`). `None` means the caller shows "Unknown channel".
pub fn row_name<'a>(
    summary: Option<&'a str>,
    known: Option<&'a str>,
    loaded: Option<&'a str>,
) -> Option<&'a str> {
    [summary, known, loaded]
        .into_iter()
        .flatten()
        .find(|name| !name.is_empty())
}
/// Avatar loading is skipped when a thumbnail exists or the platform has
/// heavy channel pages.
pub fn should_load_avatar(has_thumbnail: bool, heavy_channels: bool) -> bool {
    !has_thumbnail && !heavy_channels
}
/// Missing-avatar lookups only run for the channels view with avatars on.
pub fn missing_avatar_lookups(show_avatars: bool, view: &str) -> bool {
    show_avatars && view == "channels"
}
/// Row element kind: link beats group button beats plain div.
pub fn row_element(has_link: bool, has_group: bool) -> &'static str {
    if has_link {
        "router-link"
    } else if has_group {
        "button"
    } else {
        "div"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn views_and_collapse() {
        assert_eq!(shown_view("groups", 0), "channels");
        assert_eq!(shown_view("groups", 2), "groups");
        assert_eq!(other_view("channels"), Some("groups"));
        assert_eq!(visible_row_count(20, false), 8);
        assert_eq!(visible_row_count(20, true), 20);
        assert!(show_show_all(9) && !show_show_all(8));
        assert_eq!(view_icon("groups"), "layer-group");
    }
    #[test]
    fn numbers() {
        assert_eq!(unattributed_seconds(100.0, &[30.0, 20.0]), 50.0);
        assert_eq!(unattributed_seconds(10.0, &[30.0]), 0.0);
        assert!(show_unattributed_note(60.0) && !show_unattributed_note(59.0));
        assert_eq!(completion_rate(0.0, 0.0), 0.0);
        assert_eq!(completion_rate(4.0, 1.0), 0.25);
        assert_eq!(maximum_seconds(&[]), 1.0);
        assert_eq!(share_percent(50.0, 200.0), 25.0);
    }
    #[test]
    fn sorting_and_rows() {
        let a = Summary {
            seconds: 10.0,
            videos: 5.0,
            completed: 5.0,
        };
        let b = Summary {
            seconds: 99.0,
            videos: 5.0,
            completed: 0.0,
        };
        assert!(compare("videos", a, b) > 0.0); // tie -> more seconds first
        assert!(compare("completion", a, b) < 0.0);
        assert!(compare("time", a, b) > 0.0);
        assert_eq!(
            absolute_thumbnail_url(Some("//x/y")),
            Some("https://x/y".into())
        );
        assert_eq!(absolute_thumbnail_url(Some("")), None);
        assert_eq!(row_name(Some(""), None, Some("Loaded")), Some("Loaded"));
        assert_eq!(row_element(false, true), "button");
        assert!(!should_load_avatar(false, true));
    }
}
