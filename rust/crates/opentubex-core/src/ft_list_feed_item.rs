//! Pure decisions of `src/renderer/components/FtListFeedItem/FtListFeedItem.vue`.
//!
//! Caller boundary: Vue props/reactivity, the store, routing, i18n and
//! number/date formatting, menus, swipe and hover timers, image loading,
//! history writes, toasts and external-player/download calls stay with the
//! caller. It hands in plain flags, counts and timestamps.

pub const DEFAULT_LAYOUT: &str = "grid";
pub const DEFAULT_APPEARANCE: &str = "result";
pub const WATCH_PLAYLIST_ITEM_APPEARANCE: &str = "watchPlaylistItem";
pub const EMITS: [&str; 6] = [
    "move-video-down",
    "move-video-to-the-bottom",
    "move-video-to-the-top",
    "move-video-up",
    "pause-player",
    "remove-from-playlist",
];
pub const EXTERNAL_MEDIA_PATH: &str = "/external-media";
pub const EXPIRY_NOTICE_MS: i64 = 7 * 24 * 60 * 60 * 1000;
pub const PREVIEW_DELAY_MS: u64 = 250;
pub const COLLABORATOR_AVATAR_LIMIT: usize = 2;
pub const FULLY_WATCHED_TAIL_SECONDS: f64 = 2.0;
pub const SWIPE_SETTLE_MS: f64 = 200.0;

/// The Hidden thumbnail preference shows the placeholder, never fetching it.
pub fn thumbnail_shown<'a>(preference: &str, thumbnail: Option<&'a str>) -> &'a str {
    if preference == "hidden" {
        ""
    } else {
        thumbnail.unwrap_or("")
    }
}

pub fn thumbnail_progress_radius(ui_roundness: f64) -> f64 {
    8.0 * ui_roundness / 100.0
}

/// Live streams share the channel address, so they show no saved position.
pub fn position_shown(has_entry: bool, is_live: bool) -> bool {
    has_entry && !is_live
}

pub fn progress_shown(is_live: bool, entry_progress: f64) -> f64 {
    if is_live {
        0.0
    } else {
        entry_progress
    }
}

pub fn in_user_playlist(playlist_type: Option<&str>, playlist_id: Option<&str>) -> bool {
    playlist_type == Some("user") && playlist_id.is_some_and(|id| !id.is_empty())
}

/// Whether the route query carries the playlist item id as well.
pub fn route_carries_playlist_item(in_user_playlist: bool, playlist_item_id: Option<&str>) -> bool {
    in_user_playlist && playlist_item_id.is_some_and(|id| !id.is_empty())
}

pub fn subscribed_badge_shown(injected: bool, follows_channel: bool) -> bool {
    injected && follows_channel
}

pub fn channel_links_enabled(disable_channel_links: bool) -> bool {
    !disable_channel_links
}

/// Feed links only apply to items without a platform.
pub fn feed_link_used(has_platform: bool, feed_url: Option<&str>) -> bool {
    !has_platform && feed_url.is_some_and(|url| !url.is_empty())
}

/// A live stream's category shows only when allowed, live and named; its
/// route additionally needs an enabled platform and a category id.
pub fn stream_category_shown(show_category: bool, is_live: bool, category: Option<&str>) -> bool {
    show_category && is_live && category.is_some_and(|name| !name.is_empty())
}

pub fn stream_category_linked(
    has_platform: bool,
    category_id: Option<&str>,
    platform_enabled: bool,
) -> bool {
    has_platform && category_id.is_some_and(|id| !id.is_empty()) && platform_enabled
}

pub fn channel_avatar_shown(hide_avatars: bool, has_avatar: bool, has_channel_route: bool) -> bool {
    !hide_avatars && (has_avatar || has_channel_route)
}

/// Live streams show viewers instead of their start.
pub fn published_shown(published: Option<i64>, is_live: bool) -> bool {
    published.is_some() && !is_live
}

pub fn duration_shown(duration_seconds: f64) -> bool {
    duration_seconds > 0.0
}

/// Scheduled streams say so until they start.
pub fn is_upcoming(flag: bool, is_live: bool, published: Option<i64>, now: i64) -> bool {
    flag && !is_live && published.is_none_or(|at| at > now)
}

pub fn collaborators_shown(is_live: bool, has_collaborators: bool) -> bool {
    is_live && has_collaborators
}

/// Avatars beside the channel's own: at most two collaborators.
pub fn collaborator_avatars_shown(collaborator_count: usize) -> usize {
    collaborator_count.min(COLLABORATOR_AVATAR_LIMIT)
}

/// With collaborators the byline is a button, not a link.
pub fn channel_name_is_button(collaborator_count: usize) -> bool {
    collaborator_count > 0
}

pub fn view_count_shown(count: Option<f64>, hide_views: bool) -> bool {
    count.is_some_and(f64::is_finite) && !hide_views
}

pub fn view_count_label_key(is_live: bool) -> &'static str {
    if is_live {
        "Global.Counts.Watching Count"
    } else {
        "Global.Counts.View Count"
    }
}

pub fn new_indicator_shown(setting: bool, is_new: bool, in_new_feed: bool, watched: bool) -> bool {
    setting && is_new && !in_new_feed && !watched
}

pub fn mark_as_seen_shown(
    seen_actions: bool,
    is_new: bool,
    in_new_feed: bool,
    new_indicator: bool,
) -> bool {
    seen_actions && is_new && (in_new_feed || new_indicator)
}

/// Items that are not new can return to the New feed, and so can watched
/// new items that the feed leaves out.
pub fn mark_as_unseen_shown(
    seen_actions: bool,
    in_new_feed: bool,
    is_new: bool,
    watched: bool,
) -> bool {
    seen_actions && !in_new_feed && (!is_new || watched)
}

/// Opening from or into an incognito tab leaves the item new.
pub fn mark_as_opened(incognito: bool) -> bool {
    !incognito
}

pub fn can_open_in_external_player(
    is_electron: bool,
    external_player: &str,
    has_history_id: bool,
) -> bool {
    is_electron && !external_player.is_empty() && has_history_id
}

pub fn external_player_is_default(can_open: bool, default_viewing_mode: &str) -> bool {
    can_open && default_viewing_mode == "external_player"
}

/// Start time for the external player: a chapter start wins, then the saved
/// position when progress saving is on and the item is not live.
pub fn external_player_start(
    chapter_start: Option<f64>,
    saving_mode: &str,
    is_live: bool,
    saved_progress: Option<f64>,
) -> f64 {
    if let Some(start) = chapter_start {
        return start;
    }
    if matches!(saving_mode, "auto" | "semi-auto") && !is_live {
        saved_progress.unwrap_or(0.0)
    } else {
        0.0
    }
}

pub fn external_player_rate(is_live: bool, default_rate: f64) -> Option<f64> {
    if is_live {
        None
    } else {
        Some(default_rate)
    }
}

/// After the external player opens: remember history marks watched, else
/// the item is only marked seen. Nothing happens when it did not open or
/// the tab is incognito.
pub fn external_player_after_open(
    opened: bool,
    incognito: bool,
    remember_history: bool,
    is_live: bool,
) -> &'static str {
    if !opened || incognito {
        "none"
    } else if remember_history && !is_live {
        "watched"
    } else {
        "seen"
    }
}

/// Expiry is only worth a notice inside the last week before it passes.
pub fn expiry_shown(expires: Option<f64>, is_live: bool, now: f64) -> bool {
    expires.is_some_and(|at| {
        at.is_finite() && !is_live && at > now && at - now <= EXPIRY_NOTICE_MS as f64
    })
}

/// Muted length unit: minutes (rounded up) under an hour, else hours.
pub fn muted_unit(seconds: f64) -> Option<(&'static str, f64)> {
    if seconds <= 0.0 || seconds.is_nan() {
        None
    } else if seconds < 3600.0 {
        Some(("minute", (seconds / 60.0).ceil()))
    } else {
        Some(("hour", seconds / 3600.0))
    }
}

pub fn preview_shown(mode: &str, thumbnail: &str, is_live: bool, strip: Option<&str>) -> bool {
    mode != "off" && !thumbnail.is_empty() && !is_live && strip.is_some_and(|url| !url.is_empty())
}

/// Touches open the item, and the slideshow is motion.
pub fn preview_starts(has_strip: bool, pointer_is_touch: bool, reduced_motion: bool) -> bool {
    has_strip && !pointer_is_touch && !reduced_motion
}

/// Frames are 16:9 and stacked top to bottom; fewer than two is no strip.
pub fn preview_frames(natural_height: f64, natural_width: f64) -> usize {
    let frames = (natural_height / (natural_width * 9.0 / 16.0)).round();
    if frames.is_finite() && frames > 1.0 {
        frames as usize
    } else {
        0
    }
}

pub fn chapters_shown(hide_chapters: bool, is_live: bool) -> bool {
    !hide_chapters && !is_live
}

/// Twitch chapters name games, podcast chapters name topics.
pub fn chapter_fallback_icon(has_platform: bool) -> &'static str {
    if has_platform {
        "gamepad"
    } else {
        "list-ol"
    }
}

/// Chapter box art is skipped under the Hidden thumbnail preference.
pub fn chapter_image_used(has_image: bool, thumbnail_preference: &str) -> bool {
    has_image && thumbnail_preference != "hidden"
}

/// A chapter detail spans to the next chapter (or the duration) only when
/// that end is after its start.
pub fn chapter_detail_is_range(start: f64, end: f64) -> bool {
    end > start
}

pub fn description_shown(description: Option<&str>, mode: &str) -> bool {
    description.is_some_and(|text| !text.is_empty()) && mode != "hide"
}

pub fn description_popover_mounts(pointer_is_touch: bool, shown: bool) -> bool {
    !pointer_is_touch && shown
}

pub fn can_download(supports_yt_dlp: bool, downloads_enabled: bool) -> bool {
    supports_yt_dlp && downloads_enabled
}

/// The media page only exists where yt-dlp plays the item.
pub fn can_queue(supports_yt_dlp: bool, has_history_id: bool) -> bool {
    supports_yt_dlp && has_history_id
}

/// A playlist entry keeps its avatar only as a web address.
pub fn playlist_entry_avatar_kept(avatar: Option<&str>) -> bool {
    avatar.is_some_and(|url| url.starts_with("http://") || url.starts_with("https://"))
}

pub fn quick_bookmark_shown(saving_enabled: bool, prop_enabled: bool) -> bool {
    saving_enabled && prop_enabled
}

pub fn quick_remove_shown(row_menu: bool, in_user_playlist: bool, can_remove: bool) -> bool {
    row_menu && in_user_playlist && can_remove
}

pub fn mobile_thumbnail_actions(is_capacitor: bool, phone_layout: bool) -> bool {
    is_capacitor || phone_layout
}

pub fn vertical_move_controls(layout: &str) -> bool {
    layout == "list"
}

pub fn playlist_icon_padding(appearance: &str) -> u32 {
    if appearance == WATCH_PLAYLIST_ITEM_APPEARANCE {
        5
    } else {
        6
    }
}

pub fn playlist_icon_size(appearance: &str) -> u32 {
    if appearance == WATCH_PLAYLIST_ITEM_APPEARANCE {
        14
    } else {
        18
    }
}

/// Without a saved position, marking watched already starts it over.
pub fn can_mark_as_fully_watched(
    position_seconds: Option<f64>,
    length_seconds: Option<f64>,
) -> bool {
    position_seconds.is_some_and(|seconds| {
        seconds > 0.0
            && seconds
                < length_seconds
                    .filter(|len| *len > 0.0)
                    .unwrap_or(f64::INFINITY)
                    - FULLY_WATCHED_TAIL_SECONDS
    })
}

/// Unmarking removes the record outright only at a zero watched threshold.
pub fn unmark_removes_record(watched_percentage_threshold: f64) -> bool {
    watched_percentage_threshold == 0.0
}

/// Length kept when marking watched: the stored one wins over the item's.
pub fn watched_length_seconds(stored: Option<f64>, item_duration: Option<f64>) -> f64 {
    stored
        .filter(|len| *len > 0.0)
        .unwrap_or_else(|| item_duration.unwrap_or(0.0))
}

pub fn watched_progress(fully: bool, length_seconds: f64, saved_progress: Option<f64>) -> f64 {
    if fully {
        length_seconds
    } else {
        saved_progress.unwrap_or(0.0)
    }
}

pub fn swipe_settle_ms(reduced_motion: bool, animation_speed_multiplier: f64) -> f64 {
    if reduced_motion {
        0.0
    } else {
        SWIPE_SETTLE_MS / animation_speed_multiplier
    }
}

/// Move icons point along the list: vertical in list layout, else sideways.
pub fn move_icon(vertical: bool, up: bool) -> &'static str {
    match (vertical, up) {
        (true, true) => "arrow-up",
        (true, false) => "arrow-down",
        (false, true) => "arrow-left",
        (false, false) => "arrow-right",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnail_and_avatar_rules() {
        assert_eq!(thumbnail_shown("hidden", Some("x.jpg")), "");
        assert_eq!(thumbnail_shown("start", Some("x.jpg")), "x.jpg");
        assert_eq!(thumbnail_shown("start", None), "");
        assert_eq!(thumbnail_progress_radius(50.0), 4.0);
        assert!(channel_avatar_shown(false, false, true));
        assert!(!channel_avatar_shown(true, true, true));
    }

    #[test]
    fn live_and_upcoming_rules() {
        assert!(!position_shown(true, true));
        assert_eq!(progress_shown(true, 0.5), 0.0);
        assert!(is_upcoming(true, false, None, 10));
        assert!(is_upcoming(true, false, Some(11), 10));
        assert!(!is_upcoming(true, false, Some(10), 10));
        assert!(!published_shown(Some(1), true));
        assert_eq!(collaborator_avatars_shown(5), 2);
    }

    #[test]
    fn seen_marks() {
        assert!(new_indicator_shown(true, true, false, false));
        assert!(!new_indicator_shown(true, true, true, false));
        assert!(mark_as_seen_shown(true, true, true, false));
        assert!(mark_as_unseen_shown(true, false, true, true));
        assert!(mark_as_unseen_shown(true, false, false, false));
        assert!(!mark_as_unseen_shown(true, true, false, false));
        assert!(!mark_as_opened(true));
    }

    #[test]
    fn external_player_rules() {
        assert!(can_open_in_external_player(true, "mpv", true));
        assert!(!can_open_in_external_player(true, "", true));
        assert_eq!(
            external_player_start(Some(30.0), "off", false, Some(9.0)),
            30.0
        );
        assert_eq!(
            external_player_start(None, "semi-auto", false, Some(9.0)),
            9.0
        );
        assert_eq!(external_player_start(None, "auto", true, Some(9.0)), 0.0);
        assert_eq!(
            external_player_after_open(true, false, true, false),
            "watched"
        );
        assert_eq!(external_player_after_open(true, false, true, true), "seen");
        assert_eq!(
            external_player_after_open(false, false, true, false),
            "none"
        );
    }

    #[test]
    fn expiry_muted_and_preview() {
        assert!(expiry_shown(Some(1000.0), false, 0.0));
        assert!(!expiry_shown(Some(1000.0), false, 1000.0));
        assert!(!expiry_shown(
            Some(EXPIRY_NOTICE_MS as f64 + 1.0),
            false,
            0.0
        ));
        assert_eq!(muted_unit(90.0), Some(("minute", 2.0)));
        assert_eq!(muted_unit(5400.0), Some(("hour", 1.5)));
        assert_eq!(muted_unit(0.0), None);
        assert_eq!(preview_frames(900.0, 160.0), 10);
        assert_eq!(preview_frames(90.0, 160.0), 0);
        assert!(!preview_starts(true, true, false));
    }

    #[test]
    fn playlist_and_watched_rules() {
        assert!(in_user_playlist(Some("user"), Some("pl")));
        assert!(!in_user_playlist(Some("user"), Some("")));
        assert_eq!(playlist_icon_size(WATCH_PLAYLIST_ITEM_APPEARANCE), 14);
        assert_eq!(playlist_icon_padding(DEFAULT_APPEARANCE), 6);
        assert!(can_mark_as_fully_watched(Some(10.0), Some(100.0)));
        assert!(!can_mark_as_fully_watched(Some(99.0), Some(100.0)));
        assert!(can_mark_as_fully_watched(Some(10.0), None));
        assert_eq!(watched_length_seconds(Some(0.0), Some(42.0)), 42.0);
        assert_eq!(move_icon(false, true), "arrow-left");
        assert_eq!(swipe_settle_ms(false, 2.0), 100.0);
    }
}
