//! Pure display rules from
//! `src/renderer/components/WatchVideoInfo/WatchVideoInfo.vue`:
//! toolbar action visibility, overflow order, skeleton conditions,
//! and date and title text decisions.
//!
//! Caller boundary: Vue props, the store, i18n formatting, menus,
//! toasts, and emits stay with the caller; this module only decides
//! what shows, given the flags the caller already resolved.

/// The order in which toolbar actions move to the More menu.
pub const OVERFLOW_ORDER: [&str; 9] = [
    "saveThumbnail",
    "metadataHistory",
    "saveProgress",
    "externalPlayer",
    "formats",
    "sponsorBlock",
    "transcript",
    "liveChat",
    "quickBookmark",
];

/// Flags behind the toolbar actions, already resolved by the caller.
#[derive(Debug, Clone, Copy, Default)]
pub struct ToolbarFlags {
    pub quick_bookmark_enabled: bool,
    pub hide_playlist_actions: bool,
    pub can_save_watched_progress: bool,
    pub watched_progress_semi_auto: bool,
    pub use_sponsor_block: bool,
    pub is_upcoming: bool,
    pub hide_fullscreen_dock_actions: bool,
    pub live_chat_available: bool,
    pub transcript_available: bool,
    pub is_live: bool,
    pub has_metadata_history: bool,
    pub offline: bool,
    pub using_electron: bool,
    pub has_external_player: bool,
    pub has_local_playback_downloads: bool,
    pub thumbnail_saving_supported: bool,
    pub thumbnail_saving_enabled: bool,
}

/// Whether one named toolbar action is visible. Unknown names hide.
pub fn toolbar_action_visible(action: &str, flags: &ToolbarFlags) -> bool {
    match action {
        "quickBookmark" => flags.quick_bookmark_enabled && !flags.hide_playlist_actions,
        "saveProgress" => flags.can_save_watched_progress && flags.watched_progress_semi_auto,
        "sponsorBlock" => {
            flags.use_sponsor_block && !flags.is_upcoming && !flags.hide_fullscreen_dock_actions
        }
        "liveChat" => flags.live_chat_available && !flags.hide_fullscreen_dock_actions,
        "transcript" => {
            flags.transcript_available
                && !flags.is_live
                && !flags.is_upcoming
                && !flags.hide_fullscreen_dock_actions
        }
        "metadataHistory" => flags.has_metadata_history,
        "externalPlayer" => !flags.offline && flags.using_electron && flags.has_external_player,
        "formats" => !flags.is_upcoming && (!flags.offline || flags.has_local_playback_downloads),
        "saveThumbnail" => {
            !flags.offline && flags.thumbnail_saving_supported && flags.thumbnail_saving_enabled
        }
        _ => false,
    }
}

/// Visible actions in overflow order: the sequence the More menu
/// absorbs from when the even layout cannot fit every button.
pub fn overflow_candidates(flags: &ToolbarFlags) -> Vec<&'static str> {
    OVERFLOW_ORDER
        .iter()
        .copied()
        .filter(|action| toolbar_action_visible(action, flags))
        .collect()
}

/// SponsorBlock counts only online, or offline when its data is saved.
pub fn use_sponsor_block(enabled: bool, offline: bool, available_offline: bool) -> bool {
    enabled && (!offline || available_offline)
}

/// The shown thumbnail is saved as-is only for http(s) URLs;
/// placeholders fall back to the best thumbnail (`None` here).
pub fn shown_thumbnail_url(url: &str) -> Option<&str> {
    if url.starts_with("http://") || url.starts_with("https://") {
        Some(url)
    } else {
        None
    }
}

/// Channel preference types keep playback speed only when the rate is
/// adjustable for this video.
pub fn channel_preference_types<'a>(
    types: &[&'a str],
    playback_rate_adjustable: bool,
) -> Vec<&'a str> {
    types
        .iter()
        .copied()
        .filter(|kind| *kind != "playbackSpeed" || playback_rate_adjustable)
        .collect()
}

pub fn has_multiple_collaborators(count: usize) -> bool {
    count > 1
}

/// The collaborator summary falls back to the channel name when no
/// collaborator has a name.
pub fn collaborator_names<'a>(names: &[Option<&'a str>]) -> Vec<&'a str> {
    names
        .iter()
        .copied()
        .flatten()
        .filter(|name| !name.is_empty())
        .collect()
}

/// Rating needs an online, identified video and a signed-in account.
pub fn can_rate_likes(offline: bool, video_id: &str, signed_in: bool) -> bool {
    !offline && !video_id.is_empty() && signed_in
}

pub fn show_channel_skeleton(
    metadata_pending: bool,
    multiple_collaborators: bool,
    has_channel_thumbnail: bool,
) -> bool {
    metadata_pending && !multiple_collaborators && !has_channel_thumbnail
}

/// The likes skeleton waits for whichever counts will actually show.
#[derive(Debug, Clone, Copy)]
pub struct LikesSkeleton {
    pub metadata_pending: bool,
    pub hide_likes_and_dislikes: bool,
    pub can_rate: bool,
    pub like_count_known: bool,
    pub use_return_youtube_dislikes: bool,
    pub dislike_count_known: bool,
}

pub fn show_likes_skeleton(state: &LikesSkeleton) -> bool {
    state.metadata_pending
        && !state.hide_likes_and_dislikes
        && !state.can_rate
        && !state.like_count_known
        && (!state.use_return_youtube_dislikes || !state.dislike_count_known)
}

/// A view count shows only when views are not hidden and known.
pub fn view_count_shown(hide_views: bool, view_count: Option<i64>) -> Option<i64> {
    if hide_views {
        None
    } else {
        view_count
    }
}

/// A published timestamp is usable only when finite and positive;
/// the caller formats the date itself.
pub fn valid_published(published_ms: f64) -> Option<f64> {
    if published_ms.is_finite() && published_ms > 0.0 {
        Some(published_ms)
    } else {
        None
    }
}

/// Relative time hides without a locale, without a valid date, or for
/// future timestamps.
pub fn show_published_time_ago(has_locale: bool, published_ms: f64, now_ms: f64) -> bool {
    has_locale && valid_published(published_ms).is_some() && published_ms <= now_ms
}

/// Spaces in the formatted date become no-break spaces so the date
/// wraps as a single entity.
pub fn date_with_no_break_spaces(formatted: &str) -> String {
    formatted.replace(' ', "\u{00a0}")
}

/// A premiere in progress is live but not live content.
pub fn is_premiere_in_progress(is_live: bool, is_live_content: bool) -> bool {
    is_live && !is_live_content
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublishedLabel {
    StartedStreaming,
    Streamed,
    Published,
}

pub fn published_label(is_live: bool, is_live_content: bool) -> PublishedLabel {
    if is_live && is_live_content {
        PublishedLabel::StartedStreaming
    } else if is_live_content {
        PublishedLabel::Streamed
    } else {
        PublishedLabel::Published
    }
}

pub fn show_metadata_skeleton(
    metadata_pending: bool,
    premiere_in_progress: bool,
    has_published_date_text: bool,
) -> bool {
    metadata_pending && !premiere_in_progress && !has_published_date_text
}

/// Going offline closes the format prompt unless local downloads keep
/// it useful; losing the history closes its prompt.
pub fn close_format_prompt_on_offline(local_downloads: usize) -> bool {
    local_downloads == 0
}

pub fn close_metadata_history_prompt(has_history: bool) -> bool {
    !has_history
}

/// The displayed title prefers the DeArrow display title.
pub fn shown_title<'a>(display_title: &'a str, title: &'a str) -> &'a str {
    if display_title.is_empty() {
        title
    } else {
        display_title
    }
}

/// Quick bookmark needs playlists shown and a quick-bookmark playlist.
pub fn quick_bookmark_enabled(show_playlists: bool, has_playlist: bool) -> bool {
    show_playlists && has_playlist
}

/// Channel link clicks open a new tab or window only for middle or
/// modified clicks in Electron with links enabled; shift chooses a
/// window, and middle clicks never make the tab active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelLinkOpen {
    pub new_window: bool,
    pub make_active: bool,
}

pub fn channel_link_open(
    using_electron: bool,
    links_enabled: bool,
    middle_click: bool,
    modified_click: bool,
    shift_key: bool,
    open_new_tabs_in_background: bool,
) -> Option<ChannelLinkOpen> {
    if !using_electron || !links_enabled || (!middle_click && !modified_click) {
        return None;
    }
    Some(ChannelLinkOpen {
        new_window: shift_key,
        make_active: !middle_click && !open_new_tabs_in_background,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags() -> ToolbarFlags {
        ToolbarFlags {
            quick_bookmark_enabled: true,
            can_save_watched_progress: true,
            watched_progress_semi_auto: true,
            use_sponsor_block: true,
            live_chat_available: true,
            transcript_available: true,
            has_metadata_history: true,
            using_electron: true,
            has_external_player: true,
            thumbnail_saving_supported: true,
            thumbnail_saving_enabled: true,
            ..ToolbarFlags::default()
        }
    }

    #[test]
    fn toolbar_visibility_follows_flags() {
        let all = flags();
        assert_eq!(overflow_candidates(&all), OVERFLOW_ORDER);
        let upcoming = ToolbarFlags {
            is_upcoming: true,
            ..all
        };
        assert!(!toolbar_action_visible("sponsorBlock", &upcoming));
        assert!(!toolbar_action_visible("transcript", &upcoming));
        assert!(!toolbar_action_visible("formats", &upcoming));
        assert!(toolbar_action_visible("liveChat", &upcoming));
        let offline = ToolbarFlags {
            offline: true,
            ..all
        };
        assert!(!toolbar_action_visible("externalPlayer", &offline));
        assert!(!toolbar_action_visible("saveThumbnail", &offline));
        assert!(!toolbar_action_visible("formats", &offline));
        let offline_with_downloads = ToolbarFlags {
            has_local_playback_downloads: true,
            ..offline
        };
        assert!(toolbar_action_visible("formats", &offline_with_downloads));
        assert!(!toolbar_action_visible("unknown", &all));
    }

    #[test]
    fn sponsor_block_and_thumbnail_rules() {
        assert!(use_sponsor_block(true, false, false));
        assert!(!use_sponsor_block(true, true, false));
        assert!(use_sponsor_block(true, true, true));
        assert_eq!(
            shown_thumbnail_url("https://i.ytimg.com/x.jpg"),
            Some("https://i.ytimg.com/x.jpg")
        );
        assert_eq!(shown_thumbnail_url("data:image/png;base64,x"), None);
        assert_eq!(shown_thumbnail_url(""), None);
    }

    #[test]
    fn preference_types_and_collaborators() {
        let types = ["playbackSpeed", "quality"];
        assert_eq!(channel_preference_types(&types, false), ["quality"]);
        assert_eq!(channel_preference_types(&types, true), types);
        assert!(has_multiple_collaborators(2));
        assert!(!has_multiple_collaborators(1));
        assert_eq!(
            collaborator_names(&[Some("A"), None, Some(""), Some("B")]),
            ["A", "B"]
        );
    }

    #[test]
    fn skeletons_and_counts() {
        assert!(can_rate_likes(false, "abc", true));
        assert!(!can_rate_likes(true, "abc", true));
        assert!(!can_rate_likes(false, "", true));
        assert!(show_channel_skeleton(true, false, false));
        assert!(!show_channel_skeleton(true, true, false));
        let likes = LikesSkeleton {
            metadata_pending: true,
            hide_likes_and_dislikes: false,
            can_rate: false,
            like_count_known: false,
            use_return_youtube_dislikes: true,
            dislike_count_known: false,
        };
        assert!(show_likes_skeleton(&likes));
        assert!(!show_likes_skeleton(&LikesSkeleton {
            dislike_count_known: true,
            ..likes
        }));
        assert_eq!(view_count_shown(false, Some(42)), Some(42));
        assert_eq!(view_count_shown(true, Some(42)), None);
        assert_eq!(view_count_shown(false, None), None);
    }

    #[test]
    fn published_date_rules() {
        assert_eq!(
            valid_published(1_700_000_000_000.0),
            Some(1_700_000_000_000.0)
        );
        assert_eq!(valid_published(0.0), None);
        assert_eq!(valid_published(f64::NAN), None);
        assert!(show_published_time_ago(true, 100.0, 200.0));
        assert!(!show_published_time_ago(true, 300.0, 200.0));
        assert!(!show_published_time_ago(false, 100.0, 200.0));
        assert_eq!(
            date_with_no_break_spaces("Jan 5, 2026"),
            "Jan\u{00a0}5,\u{00a0}2026"
        );
        assert!(is_premiere_in_progress(true, false));
        assert!(!is_premiere_in_progress(true, true));
        assert_eq!(
            published_label(true, true),
            PublishedLabel::StartedStreaming
        );
        assert_eq!(published_label(false, true), PublishedLabel::Streamed);
        assert_eq!(published_label(true, false), PublishedLabel::Published);
        assert!(show_metadata_skeleton(true, false, false));
        assert!(!show_metadata_skeleton(true, true, false));
    }

    #[test]
    fn prompts_titles_and_channel_links() {
        assert!(close_format_prompt_on_offline(0));
        assert!(!close_format_prompt_on_offline(2));
        assert!(close_metadata_history_prompt(false));
        assert_eq!(shown_title("", "Original"), "Original");
        assert_eq!(shown_title("Shown", "Original"), "Shown");
        assert!(quick_bookmark_enabled(true, true));
        assert!(!quick_bookmark_enabled(true, false));
        assert_eq!(
            channel_link_open(true, true, true, false, false, false),
            Some(ChannelLinkOpen {
                new_window: false,
                make_active: false
            })
        );
        assert_eq!(
            channel_link_open(true, true, false, true, true, false),
            Some(ChannelLinkOpen {
                new_window: true,
                make_active: true
            })
        );
        assert_eq!(
            channel_link_open(true, true, false, false, false, false),
            None
        );
        assert_eq!(
            channel_link_open(false, true, true, false, false, false),
            None
        );
    }
}
