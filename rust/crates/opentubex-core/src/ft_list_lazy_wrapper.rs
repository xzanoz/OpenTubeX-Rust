//! Port of the pure decisions in
//! `src/renderer/components/FtListLazyWrapper/FtListLazyWrapper.vue`.
//!
//! Caller boundary: Vue rendering, the store, observers and windowing,
//! and the preference helpers (`isVideoHiddenByPreferences`,
//! `isOnAiSlopList`, `externalMediaHistoryItem`) stay with the caller,
//! which passes their verdicts in. This module decides which filters
//! apply and with what, whether a row shows or is blurred as blocked,
//! which child renders, and the drag, height, and reveal bookkeeping.
//! There is no JS unit test for this component; the tests below follow
//! the source branches.

/// The events the component emits.
pub const EMITS: [&str; 5] = [
    "move-video-down",
    "move-video-up",
    "move-video-to-the-top",
    "move-video-to-the-bottom",
    "remove-from-playlist",
];

/// The `layout` prop default.
pub const DEFAULT_LAYOUT: &str = "grid";

/// The `searchQueryText` prop default.
pub const DEFAULT_SEARCH_QUERY_TEXT: &str = "";

/// Rows revealed on each side of a focused row on a television: enough
/// for the row above and below in a grid, where a remote moves up and
/// down.
pub const REVEALED_REMOTE_NEIGHBORS: usize = 8;

/// `finalDataType`: the data's own type wins over the prop, and an
/// empty string is kept, as `??` only replaces nullish values.
pub fn final_data_type<'a>(data_type: Option<&'a str>, prop: Option<&'a str>) -> Option<&'a str> {
    data_type.or(prop)
}

/// Whether the row sits in a user playlist (`inUserPlaylist`).
pub fn in_user_playlist(playlist_type: Option<&str>) -> bool {
    playlist_type == Some("user")
}

/// Whether the row is a playlist card (`isPlaylistCard`).
pub fn is_playlist_card(data_type: Option<&str>, prop: Option<&str>) -> bool {
    final_data_type(data_type, prop) == Some("playlist")
}

/// Whether the grab bar shows (`showGrabBar`).
pub fn show_grab_bar(
    in_user_playlist: bool,
    is_playlist_card: bool,
    video_dragging_possible: bool,
) -> bool {
    (in_user_playlist || is_playlist_card) && video_dragging_possible
}

/// Whether the row can be dragged (`isDraggable`).
pub fn is_draggable(show_grab_bar: bool, can_move_up: bool, can_move_down: bool) -> bool {
    show_grab_bar && (can_move_up || can_move_down)
}

/// `hideUpcomingPremieres`: the setting only applies where the
/// preference is in use.
pub fn hide_upcoming_premieres(use_preference: bool, setting: bool) -> bool {
    use_preference && setting
}

/// Whether the hidden-channel, hidden-video, and AI-slop sets apply at
/// all: some users of the component, like the channel view, disable
/// the preference and get empty sets.
pub fn hidden_sets_apply(use_channels_hidden_preference: bool) -> bool {
    use_channels_hidden_preference
}

/// The forbidden titles in force: none when the prop turns them off.
pub fn forbidden_titles(hide_forbidden_titles: bool, titles: &[String]) -> &[String] {
    if hide_forbidden_titles {
        titles
    } else {
        &[]
    }
}

/// The fields of `data` the hiding checks read, across the local and
/// Invidious shapes. `None` mirrors a missing or null field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemData<'a> {
    pub id: Option<&'a str>,
    pub name: Option<&'a str>,
    pub author: Option<&'a str>,
    pub author_id: Option<&'a str>,
    pub title: Option<&'a str>,
    pub channel_id: Option<&'a str>,
    pub channel_name: Option<&'a str>,
}

/// The filter sets one `isHidden` call runs with. `other_filters` adds
/// the filters that always remove items, as opposed to the block-list
/// filters that only blur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HiddenFilters<'a> {
    pub hidden_channel_names: &'a [String],
    pub hidden_video_ids: &'a [String],
    pub forbidden_titles: &'a [String],
    pub other_filters: bool,
}

/// The options the component builds for `isVideoHiddenByPreferences`
/// on a video row. The caller runs that helper with these; the sets
/// named here are the caller's to pass along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoFilterOptions {
    pub hide_live_streams: bool,
    pub hide_upcoming_premieres: bool,
    /// Whether the AI-slop channel set is passed, or an empty set.
    pub ai_slop_channels_apply: bool,
    /// Whether the members-only channel set is passed, or `null`.
    pub members_only_channels_apply: bool,
}

/// The store and prop verdicts `isHidden` combines for a video.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoFilterSettings {
    pub hide_live_streams_setting: bool,
    pub hide_upcoming_premieres: bool,
    pub hide_members_only: bool,
}

/// The video filter options for one `isHidden` call: the removing
/// filters only apply under `other_filters`.
pub fn video_filter_options(
    other_filters: bool,
    settings: VideoFilterSettings,
) -> VideoFilterOptions {
    VideoFilterOptions {
        hide_live_streams: other_filters && settings.hide_live_streams_setting,
        hide_upcoming_premieres: other_filters && settings.hide_upcoming_premieres,
        ai_slop_channels_apply: other_filters,
        members_only_channels_apply: other_filters && settings.hide_members_only,
    }
}

fn any_in_set(values: [Option<&str>; 4], set: &[String]) -> bool {
    values
        .into_iter()
        .flatten()
        .any(|value| set.iter().any(|entry| entry == value))
}

fn contains_forbidden(text: Option<&str>, forbidden_titles: &[String]) -> bool {
    match text {
        // The source lowercases the text and checks each forbidden
        // title as stored.
        Some(text) => {
            let lower = text.to_lowercase();
            forbidden_titles.iter().any(|title| lower.contains(title))
        }
        None => false,
    }
}

/// `isHidden` for one row. For videos and short videos the caller
/// supplies `video_hidden`, the verdict of
/// `isVideoHiddenByPreferences` run with [`video_filter_options`] and
/// the filter sets; for channels, `on_ai_slop_list` is the caller's
/// `isOnAiSlopList` verdict for the channel id (`id ?? authorId`).
/// Types with no hiding rule (community, hashtag, unknown) are never
/// hidden here.
pub fn is_hidden(
    data_type: Option<&str>,
    data: ItemData<'_>,
    filters: HiddenFilters<'_>,
    video_hidden: bool,
    on_ai_slop_list: bool,
) -> bool {
    match data_type {
        Some("video" | "shortVideo") => video_hidden,
        Some("channel") => {
            any_in_set(
                [data.id, data.name, data.author, data.author_id],
                filters.hidden_channel_names,
            ) || (filters.other_filters && on_ai_slop_list)
                || contains_forbidden(data.name, filters.forbidden_titles)
        }
        Some("playlist") => {
            contains_forbidden(data.title, filters.forbidden_titles)
                || contains_forbidden(data.channel_name, filters.forbidden_titles)
                || any_in_set(
                    [
                        data.channel_id,
                        data.channel_name,
                        data.author,
                        data.author_id,
                    ],
                    filters.hidden_channel_names,
                )
        }
        _ => false,
    }
}

/// The filters `showResult` runs with: while blocked items are
/// blurred, the block-list filters are emptied so rows stay, and the
/// removing filters always apply.
pub fn show_result_filters<'a>(
    blur_blocked_items: bool,
    hidden_channel_names: &'a [String],
    hidden_video_ids: &'a [String],
    forbidden_titles: &'a [String],
) -> HiddenFilters<'a> {
    if blur_blocked_items {
        HiddenFilters {
            hidden_channel_names: &[],
            hidden_video_ids: &[],
            forbidden_titles: &[],
            other_filters: true,
        }
    } else {
        HiddenFilters {
            hidden_channel_names,
            hidden_video_ids,
            forbidden_titles,
            other_filters: true,
        }
    }
}

/// `showResult`: a row with no type never shows; otherwise it shows
/// unless hidden under [`show_result_filters`]. `hidden` is the
/// caller's [`is_hidden`] verdict under those filters.
pub fn show_result(data_type: Option<&str>, hidden: bool) -> bool {
    data_type.is_some_and(|value| !value.is_empty()) && !hidden
}

/// `blocked`: whether a shown row is blurred as blocked. Only while
/// blurring is on. Community posts are checked by forbidden author
/// here (feeds remove blocked authors themselves when blocked items
/// are hidden); other types use `hidden`, the [`is_hidden`] verdict
/// with the block-list filters and `other_filters` off.
pub fn blocked(
    blur_blocked_items: bool,
    data_type: Option<&str>,
    author: Option<&str>,
    forbidden_titles: &[String],
    hidden: bool,
) -> bool {
    if !blur_blocked_items {
        return false;
    }
    if data_type == Some("community") {
        return contains_forbidden(author, forbidden_titles);
    }
    hidden
}

/// The ids a blocked row can be revealed by, in `blockedRevealKey`
/// order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RevealIds<'a> {
    pub video_id: Option<&'a str>,
    pub playlist_id: Option<&'a str>,
    pub post_id: Option<&'a str>,
    pub id: Option<&'a str>,
    pub author_id: Option<&'a str>,
}

/// `blockedRevealKey`: the first id the data carries. An empty string
/// is kept, as `??` only replaces nullish values.
pub fn blocked_reveal_key(ids: RevealIds<'_>) -> Option<&str> {
    ids.video_id
        .or(ids.playlist_id)
        .or(ids.post_id)
        .or(ids.id)
        .or(ids.author_id)
}

/// Whether the row is an external-media history item: a video whose id
/// the caller recognises as one.
pub fn is_external_media_item(data_type: Option<&str>, is_external_media_history_id: bool) -> bool {
    data_type == Some("video") && is_external_media_history_id
}

/// Whether the row is windowed (`windowed`): native builds only, and
/// community cards keep their local state across scrolling.
pub fn windowed(is_native: bool, data_type: Option<&str>) -> bool {
    is_native && data_type != Some("community")
}

/// Whether windowing waits for the row to become visible first
/// (`deferWindowing`, Electron).
pub fn defer_windowing(is_electron: bool) -> bool {
    is_electron
}

/// Whether the first-visible directive watches the row, rather than
/// windowing or visibility already covering it.
pub fn first_visible_watches(
    windowed: bool,
    defer_windowing: bool,
    window_item_observed: bool,
    visible: bool,
) -> bool {
    !((windowed && !defer_windowing) || window_item_observed || visible)
}

/// The key a row's remembered height is stored under (`heightKey`), or
/// `None` for an unkeyed row.
pub fn height_key(layout: &str, appearance: &str, item_key: Option<&str>) -> Option<String> {
    item_key.map(|key| format!("{layout}:{appearance}:{key}"))
}

/// A JS number in a template string.
fn js_number(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else if value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// The shell's `blockSize` style while the row is unmounted and a
/// height is remembered (`!visible && shellHeight`). A zero or `NaN`
/// height is falsy and leaves the shell unsized.
pub fn shell_block_size(visible: bool, shell_height: f64) -> Option<String> {
    (!visible && shell_height != 0.0 && !shell_height.is_nan())
        .then(|| format!("{}px", js_number(shell_height)))
}

/// The shell height after the height key changes: a row that has not
/// rendered yet takes the height remembered for the new key; a
/// rendered row keeps its own.
pub fn shell_height_on_key_change(visible: bool, current: f64, remembered_for_new_key: f64) -> f64 {
    if visible {
        current
    } else {
        remembered_for_new_key
    }
}

/// The height to remember when the row unmounts, or `None` to remember
/// nothing. Rows that never rendered, whose shell only has its minimum
/// height, are skipped, as are unkeyed rows. A measured height wins
/// over reading the box; a falsy measurement (zero or `NaN`) falls
/// through, as `||` does in the source.
pub fn height_to_remember(
    has_height_key: bool,
    visible: bool,
    shell_height: f64,
    measured_height: Option<f64>,
    box_height: f64,
) -> Option<f64> {
    if !has_height_key || (!visible && shell_height == 0.0) {
        return None;
    }
    let height = match measured_height {
        Some(measured) if measured != 0.0 && !measured.is_nan() => measured,
        _ if visible => box_height,
        _ => shell_height,
    };
    (height > 0.0).then_some(height)
}

/// Whether a windowed row is protected from unmounting
/// (`isProtected`): near the viewport on Electron, being dragged,
/// holding focus, or containing an open or editable element. The
/// caller measures the bounds; a detached element is always kept.
pub fn window_item_protected(
    defer_windowing: bool,
    is_connected: bool,
    near_viewport: bool,
    is_video_dragging: bool,
    contains_active_element: bool,
    contains_open_or_editable: bool,
) -> bool {
    if defer_windowing && !is_connected {
        return true;
    }
    (defer_windowing && near_viewport)
        || is_video_dragging
        || contains_active_element
        || contains_open_or_editable
}

/// Whether a row's bounds are near the viewport, within the overscan
/// on either side.
pub fn near_viewport(
    bounds_top: f64,
    bounds_bottom: f64,
    viewport_height: f64,
    overscan_px: f64,
) -> bool {
    bounds_bottom > -overscan_px && bounds_top < viewport_height + overscan_px
}

/// Whether windowing starts for a shell element now: it exists, and
/// either windowing is not deferred or the row is already visible.
pub fn starts_windowing(has_element: bool, defer_windowing: bool, visible: bool) -> bool {
    has_element && (!defer_windowing || visible)
}

/// How many neighbours on each side a focus reveal mounts
/// (`revealNeighbors`).
pub fn reveal_neighbor_count(television: bool) -> usize {
    if television {
        REVEALED_REMOTE_NEIGHBORS
    } else {
        1
    }
}

/// The shell's classes, by the template's bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShellClasses {
    pub grid: bool,
    pub list: bool,
    pub thumbnail_row: bool,
    pub channel_row: bool,
    pub draggable: bool,
}

/// The shell element's classes.
pub fn shell_classes(layout: &str, data_type: Option<&str>, is_draggable: bool) -> ShellClasses {
    ShellClasses {
        grid: layout == "grid",
        list: layout == "list",
        thumbnail_row: matches!(data_type, Some("video" | "shortVideo" | "playlist")),
        channel_row: data_type == Some("channel"),
        draggable: is_draggable,
    }
}

/// The shell's `data-playlist-drag-item`: present (empty) only while
/// draggable.
pub fn playlist_drag_item(is_draggable: bool) -> Option<&'static str> {
    is_draggable.then_some("")
}

/// Which child component a visible row renders, in template order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChildComponent {
    /// External-media history plays on the external media page.
    ExternalMediaFeedItem,
    ListVideo,
    ListChannel,
    ListPlaylist,
    CommunityPost,
    ListHashtag,
    /// No child matches; the shell renders empty.
    None,
}

/// The child for a row. The hashtag branch reads the data's own type,
/// not the final type, as the template does.
pub fn child_component(
    is_external_media_item: bool,
    data_type: Option<&str>,
    data_own_type: Option<&str>,
) -> ChildComponent {
    if is_external_media_item {
        ChildComponent::ExternalMediaFeedItem
    } else if matches!(data_type, Some("video" | "shortVideo")) {
        ChildComponent::ListVideo
    } else if data_type == Some("channel") {
        ChildComponent::ListChannel
    } else if data_type == Some("playlist") {
        ChildComponent::ListPlaylist
    } else if data_type == Some("community") {
        ChildComponent::CommunityPost
    } else if data_own_type == Some("hashtag") {
        ChildComponent::ListHashtag
    } else {
        ChildComponent::None
    }
}

/// The external-media child's watched style: always in a playlist,
/// else the history prop. A playlist id is truthy only when non-empty.
pub fn external_show_watched_style(
    playlist_id: Option<&str>,
    show_watched_style_in_history: bool,
) -> bool {
    playlist_id.is_some_and(|id| !id.is_empty()) || show_watched_style_in_history
}

/// The external-media child's exact dates: off inside a playlist.
pub fn external_exact_dates(playlist_id: Option<&str>) -> bool {
    playlist_id.is_none_or(|id| id.is_empty())
}

/// The external-media child's playlist item id: the prop, else the
/// data's own.
pub fn external_playlist_item_id<'a>(
    prop: Option<&'a str>,
    data_playlist_item_id: Option<&'a str>,
) -> Option<&'a str> {
    prop.or(data_playlist_item_id)
}

/// The grab bar on feed and video children: grid layout only.
pub fn child_show_grab_bar(show_grab_bar: bool, layout: &str) -> bool {
    show_grab_bar && layout == "grid"
}

/// The grab bar's enabled state on feed and video children.
pub fn child_grab_bar_enabled(is_draggable: bool, layout: &str) -> bool {
    is_draggable && layout == "grid"
}

/// The playlist child's grab bar follows draggability in any layout.
pub fn playlist_child_show_grab_bar(is_draggable: bool) -> bool {
    is_draggable
}

/// Whether a video child can hide its video: where the hidden-channels
/// preference applies.
pub fn can_hide_video(use_channels_hidden_preference: bool) -> bool {
    use_channels_hidden_preference
}

/// The drag identity of a row (`videoData`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoData<'a> {
    pub video_id: Option<&'a str>,
    pub playlist_item_id: Option<&'a str>,
}

/// `videoData`: playlist cards reorder keyed by their playlist id
/// (`_id ?? playlistId` for both fields); other rows by video id and
/// the playlist item prop.
pub fn video_data<'a>(
    is_playlist_card: bool,
    data_id: Option<&'a str>,
    data_playlist_id: Option<&'a str>,
    data_video_id: Option<&'a str>,
    playlist_item_id: Option<&'a str>,
) -> VideoData<'a> {
    if is_playlist_card {
        let id = data_id.or(data_playlist_id);
        VideoData {
            video_id: id,
            playlist_item_id: id,
        }
    } else {
        VideoData {
            video_id: data_video_id,
            playlist_item_id,
        }
    }
}

/// The keyboard-move handler is bound only while draggable.
pub fn keyboard_move_bound(is_draggable: bool) -> bool {
    is_draggable
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn filters<'a>(
        hidden_channel_names: &'a [String],
        hidden_video_ids: &'a [String],
        forbidden_titles: &'a [String],
        other_filters: bool,
    ) -> HiddenFilters<'a> {
        HiddenFilters {
            hidden_channel_names,
            hidden_video_ids,
            forbidden_titles,
            other_filters,
        }
    }

    #[test]
    fn final_type_prefers_the_data_and_keeps_empty_strings() {
        assert_eq!(
            final_data_type(Some("video"), Some("channel")),
            Some("video")
        );
        assert_eq!(final_data_type(None, Some("channel")), Some("channel"));
        assert_eq!(final_data_type(Some(""), Some("channel")), Some(""));
        assert_eq!(final_data_type(None, None), None);
        assert!(in_user_playlist(Some("user")));
        assert!(!in_user_playlist(Some("channel")));
        assert!(!in_user_playlist(None));
        assert!(is_playlist_card(None, Some("playlist")));
        assert!(!is_playlist_card(Some("video"), Some("playlist")));
    }

    #[test]
    fn grab_bar_and_draggability() {
        assert!(show_grab_bar(true, false, true));
        assert!(show_grab_bar(false, true, true));
        assert!(!show_grab_bar(true, true, false));
        assert!(!show_grab_bar(false, false, true));
        assert!(is_draggable(true, true, false));
        assert!(is_draggable(true, false, true));
        assert!(!is_draggable(true, false, false));
        assert!(!is_draggable(false, true, true));
        assert!(keyboard_move_bound(true));
        assert!(!keyboard_move_bound(false));
    }

    #[test]
    fn preference_gates() {
        assert!(hide_upcoming_premieres(true, true));
        assert!(!hide_upcoming_premieres(false, true));
        assert!(!hide_upcoming_premieres(true, false));
        assert!(hidden_sets_apply(true));
        assert!(!hidden_sets_apply(false));
        let titles = strings(&["spam"]);
        assert_eq!(forbidden_titles(true, &titles), titles.as_slice());
        assert!(forbidden_titles(false, &titles).is_empty());
        assert!(can_hide_video(true));
        assert!(!can_hide_video(false));
    }

    #[test]
    fn video_filter_options_only_remove_under_other_filters() {
        let settings = VideoFilterSettings {
            hide_live_streams_setting: true,
            hide_upcoming_premieres: true,
            hide_members_only: true,
        };
        assert_eq!(
            video_filter_options(true, settings),
            VideoFilterOptions {
                hide_live_streams: true,
                hide_upcoming_premieres: true,
                ai_slop_channels_apply: true,
                members_only_channels_apply: true,
            }
        );
        assert_eq!(
            video_filter_options(false, settings),
            VideoFilterOptions {
                hide_live_streams: false,
                hide_upcoming_premieres: false,
                ai_slop_channels_apply: false,
                members_only_channels_apply: false,
            }
        );
        // Members-only also needs its prop.
        let no_members = VideoFilterSettings {
            hide_members_only: false,
            ..settings
        };
        assert!(!video_filter_options(true, no_members).members_only_channels_apply);
    }

    #[test]
    fn channel_hiding_checks_every_id_shape() {
        let hidden = strings(&["chan-1", "Hidden Name"]);
        let none: Vec<String> = Vec::new();
        let run = |data: ItemData<'_>, other: bool, slop: bool| {
            is_hidden(
                Some("channel"),
                data,
                filters(&hidden, &none, &none, other),
                false,
                slop,
            )
        };
        assert!(run(
            ItemData {
                id: Some("chan-1"),
                ..ItemData::default()
            },
            false,
            false
        ));
        assert!(run(
            ItemData {
                author_id: Some("chan-1"),
                ..ItemData::default()
            },
            false,
            false
        ));
        assert!(run(
            ItemData {
                author: Some("Hidden Name"),
                ..ItemData::default()
            },
            false,
            false
        ));
        assert!(!run(
            ItemData {
                id: Some("chan-2"),
                name: Some("Fine"),
                ..ItemData::default()
            },
            false,
            false
        ));
        // The AI-slop list only removes, never blurs.
        assert!(run(ItemData::default(), true, true));
        assert!(!run(ItemData::default(), false, true));
    }

    #[test]
    fn forbidden_titles_match_lowercased_text() {
        let titles = strings(&["spam"]);
        let none: Vec<String> = Vec::new();
        let channel = ItemData {
            name: Some("SPAM Channel"),
            ..ItemData::default()
        };
        assert!(is_hidden(
            Some("channel"),
            channel,
            filters(&none, &none, &titles, false),
            false,
            false
        ));
        // A missing name cannot match, and titles are checked as stored:
        // an uppercase stored title does not match the lowercased text.
        assert!(!is_hidden(
            Some("channel"),
            ItemData::default(),
            filters(&none, &none, &titles, false),
            false,
            false
        ));
        let upper = strings(&["SPAM"]);
        assert!(!is_hidden(
            Some("channel"),
            channel,
            filters(&none, &none, &upper, false),
            false,
            false
        ));
        // An empty forbidden title matches any present text, as
        // `includes('')` does.
        let empty = strings(&[""]);
        assert!(is_hidden(
            Some("channel"),
            channel,
            filters(&none, &none, &empty, false),
            false,
            false
        ));
    }

    #[test]
    fn playlist_hiding_checks_title_channel_and_author() {
        let hidden = strings(&["chan-1"]);
        let titles = strings(&["spam"]);
        let none: Vec<String> = Vec::new();
        let run = |data: ItemData<'_>| {
            is_hidden(
                Some("playlist"),
                data,
                filters(&hidden, &none, &titles, false),
                false,
                false,
            )
        };
        assert!(run(ItemData {
            title: Some("Spam mix"),
            ..ItemData::default()
        }));
        assert!(run(ItemData {
            channel_name: Some("spammy"),
            ..ItemData::default()
        }));
        assert!(run(ItemData {
            channel_id: Some("chan-1"),
            ..ItemData::default()
        }));
        assert!(run(ItemData {
            author_id: Some("chan-1"),
            ..ItemData::default()
        }));
        assert!(!run(ItemData {
            title: Some("Fine"),
            channel_name: Some("Fine"),
            channel_id: Some("chan-2"),
            ..ItemData::default()
        }));
    }

    #[test]
    fn video_and_other_types_follow_their_verdicts() {
        let none: Vec<String> = Vec::new();
        let f = filters(&none, &none, &none, true);
        assert!(is_hidden(
            Some("video"),
            ItemData::default(),
            f,
            true,
            false
        ));
        assert!(is_hidden(
            Some("shortVideo"),
            ItemData::default(),
            f,
            true,
            false
        ));
        assert!(!is_hidden(
            Some("video"),
            ItemData::default(),
            f,
            false,
            false
        ));
        for kind in [Some("community"), Some("hashtag"), Some("bogus"), None] {
            assert!(!is_hidden(kind, ItemData::default(), f, true, true));
        }
    }

    #[test]
    fn show_result_empties_block_filters_while_blurring() {
        let hidden = strings(&["chan-1"]);
        let ids = strings(&["vid-1"]);
        let titles = strings(&["spam"]);
        let blurred = show_result_filters(true, &hidden, &ids, &titles);
        assert!(blurred.hidden_channel_names.is_empty());
        assert!(blurred.hidden_video_ids.is_empty());
        assert!(blurred.forbidden_titles.is_empty());
        assert!(blurred.other_filters);
        let plain = show_result_filters(false, &hidden, &ids, &titles);
        assert_eq!(plain.hidden_channel_names, hidden.as_slice());
        assert!(plain.other_filters);

        assert!(show_result(Some("video"), false));
        assert!(!show_result(Some("video"), true));
        assert!(!show_result(None, false));
        // An empty type is falsy in the source and never shows.
        assert!(!show_result(Some(""), false));
    }

    #[test]
    fn blocked_blurs_only_while_blurring() {
        let titles = strings(&["spam"]);
        assert!(blocked(true, Some("video"), None, &titles, true));
        assert!(!blocked(true, Some("video"), None, &titles, false));
        assert!(!blocked(false, Some("video"), None, &titles, true));
        // Community posts check the author against forbidden titles,
        // whatever the general verdict says.
        assert!(blocked(
            true,
            Some("community"),
            Some("Spam Author"),
            &titles,
            false
        ));
        assert!(!blocked(
            true,
            Some("community"),
            Some("Fine Author"),
            &titles,
            true
        ));
        assert!(!blocked(true, Some("community"), None, &titles, true));
    }

    #[test]
    fn reveal_key_takes_the_first_id_present() {
        assert_eq!(
            blocked_reveal_key(RevealIds {
                video_id: Some("v"),
                playlist_id: Some("p"),
                ..RevealIds::default()
            }),
            Some("v")
        );
        assert_eq!(
            blocked_reveal_key(RevealIds {
                post_id: Some("post"),
                id: Some("i"),
                author_id: Some("a"),
                ..RevealIds::default()
            }),
            Some("post")
        );
        assert_eq!(
            blocked_reveal_key(RevealIds {
                author_id: Some("a"),
                ..RevealIds::default()
            }),
            Some("a")
        );
        assert_eq!(blocked_reveal_key(RevealIds::default()), None);
        // An empty id is kept, as `??` does.
        assert_eq!(
            blocked_reveal_key(RevealIds {
                video_id: Some(""),
                playlist_id: Some("p"),
                ..RevealIds::default()
            }),
            Some("")
        );
    }

    #[test]
    fn external_media_and_windowing_verdicts() {
        assert!(is_external_media_item(Some("video"), true));
        assert!(!is_external_media_item(Some("shortVideo"), true));
        assert!(!is_external_media_item(Some("video"), false));
        assert!(windowed(true, Some("video")));
        assert!(!windowed(true, Some("community")));
        assert!(!windowed(false, Some("video")));
        assert!(defer_windowing(true));
        assert!(!defer_windowing(false));
        assert!(first_visible_watches(false, false, false, false));
        assert!(!first_visible_watches(true, false, false, false));
        // Deferred windowing still needs the first-visible watch.
        assert!(first_visible_watches(true, true, false, false));
        assert!(!first_visible_watches(true, true, true, false));
        assert!(!first_visible_watches(false, false, false, true));
    }

    #[test]
    fn height_key_and_shell_size() {
        assert_eq!(
            height_key("grid", "watch", Some("k1")).as_deref(),
            Some("grid:watch:k1")
        );
        assert_eq!(height_key("grid", "watch", None), None);
        assert_eq!(shell_block_size(false, 120.0).as_deref(), Some("120px"));
        assert_eq!(shell_block_size(false, 120.5).as_deref(), Some("120.5px"));
        assert_eq!(shell_block_size(true, 120.0), None);
        assert_eq!(shell_block_size(false, 0.0), None);
        assert_eq!(shell_block_size(false, f64::NAN), None);
        assert_eq!(shell_height_on_key_change(false, 90.0, 120.0), 120.0);
        assert_eq!(shell_height_on_key_change(true, 90.0, 120.0), 90.0);
    }

    #[test]
    fn height_to_remember_skips_unrendered_and_unkeyed_rows() {
        // A measured height wins.
        assert_eq!(
            height_to_remember(true, true, 90.0, Some(120.0), 110.0),
            Some(120.0)
        );
        // A falsy measurement falls through to the box while visible.
        assert_eq!(
            height_to_remember(true, true, 90.0, Some(0.0), 110.0),
            Some(110.0)
        );
        assert_eq!(
            height_to_remember(true, true, 90.0, Some(f64::NAN), 110.0),
            Some(110.0)
        );
        // Unmounted rows keep the remembered shell height.
        assert_eq!(
            height_to_remember(true, false, 90.0, None, 110.0),
            Some(90.0)
        );
        // Never rendered and nothing remembered: skipped.
        assert_eq!(
            height_to_remember(true, false, 0.0, Some(120.0), 110.0),
            None
        );
        assert_eq!(
            height_to_remember(false, true, 90.0, Some(120.0), 110.0),
            None
        );
        // A non-positive height is not remembered.
        assert_eq!(height_to_remember(true, true, 90.0, None, 0.0), None);
    }

    #[test]
    fn window_protection_and_reveal_counts() {
        assert!(window_item_protected(
            true, false, false, false, false, false
        ));
        assert!(window_item_protected(true, true, true, false, false, false));
        assert!(!window_item_protected(
            true, true, false, false, false, false
        ));
        // Without deferral, nearness alone does not protect.
        assert!(!window_item_protected(
            false, true, true, false, false, false
        ));
        assert!(window_item_protected(
            false, true, false, true, false, false
        ));
        assert!(window_item_protected(
            false, true, false, false, true, false
        ));
        assert!(window_item_protected(
            false, true, false, false, false, true
        ));

        assert!(near_viewport(-100.0, 50.0, 800.0, 200.0));
        assert!(!near_viewport(-300.0, -200.0, 800.0, 200.0));
        assert!(!near_viewport(1000.0, 1100.0, 800.0, 200.0));
        assert!(near_viewport(999.0, 1100.0, 800.0, 200.0));

        assert!(starts_windowing(true, false, false));
        assert!(!starts_windowing(true, true, false));
        assert!(starts_windowing(true, true, true));
        assert!(!starts_windowing(false, false, true));

        assert_eq!(reveal_neighbor_count(true), 8);
        assert_eq!(reveal_neighbor_count(false), 1);
    }

    #[test]
    fn shell_classes_and_drag_item() {
        let grid = shell_classes("grid", Some("video"), true);
        assert!(grid.grid && !grid.list && grid.thumbnail_row && grid.draggable);
        let list = shell_classes("list", Some("channel"), false);
        assert!(list.list && list.channel_row && !list.thumbnail_row);
        assert!(shell_classes("grid", Some("playlist"), false).thumbnail_row);
        assert!(shell_classes("grid", Some("shortVideo"), false).thumbnail_row);
        let other = shell_classes("bogus", Some("community"), false);
        assert!(!other.grid && !other.list && !other.thumbnail_row && !other.channel_row);
        assert_eq!(playlist_drag_item(true), Some(""));
        assert_eq!(playlist_drag_item(false), None);
        assert_eq!(DEFAULT_LAYOUT, "grid");
    }

    #[test]
    fn child_choice_follows_template_order() {
        assert_eq!(
            child_component(true, Some("video"), Some("video")),
            ChildComponent::ExternalMediaFeedItem
        );
        assert_eq!(
            child_component(false, Some("shortVideo"), None),
            ChildComponent::ListVideo
        );
        assert_eq!(
            child_component(false, Some("channel"), None),
            ChildComponent::ListChannel
        );
        assert_eq!(
            child_component(false, Some("playlist"), None),
            ChildComponent::ListPlaylist
        );
        assert_eq!(
            child_component(false, Some("community"), None),
            ChildComponent::CommunityPost
        );
        assert_eq!(
            child_component(false, Some("hashtag"), Some("hashtag")),
            ChildComponent::ListHashtag
        );
        // The hashtag branch reads the data's own type: a prop-only
        // hashtag renders nothing.
        assert_eq!(
            child_component(false, Some("hashtag"), None),
            ChildComponent::None
        );
        assert_eq!(child_component(false, None, None), ChildComponent::None);
    }

    #[test]
    fn external_child_props() {
        assert!(external_show_watched_style(Some("pl"), false));
        assert!(external_show_watched_style(None, true));
        assert!(!external_show_watched_style(None, false));
        // An empty playlist id is falsy.
        assert!(!external_show_watched_style(Some(""), false));
        assert!(!external_exact_dates(Some("pl")));
        assert!(external_exact_dates(None));
        assert!(external_exact_dates(Some("")));
        assert_eq!(external_playlist_item_id(Some("a"), Some("b")), Some("a"));
        assert_eq!(external_playlist_item_id(None, Some("b")), Some("b"));
        assert_eq!(external_playlist_item_id(Some(""), Some("b")), Some(""));
    }

    #[test]
    fn grab_bar_props_per_child() {
        assert!(child_show_grab_bar(true, "grid"));
        assert!(!child_show_grab_bar(true, "list"));
        assert!(child_grab_bar_enabled(true, "grid"));
        assert!(!child_grab_bar_enabled(true, "list"));
        // The playlist child shows its grab bar in any layout.
        assert!(playlist_child_show_grab_bar(true));
        assert!(!playlist_child_show_grab_bar(false));
    }

    #[test]
    fn video_data_keys_playlist_cards_by_playlist() {
        assert_eq!(
            video_data(true, Some("id1"), Some("pl1"), Some("v1"), Some("item1")),
            VideoData {
                video_id: Some("id1"),
                playlist_item_id: Some("id1"),
            }
        );
        assert_eq!(
            video_data(true, None, Some("pl1"), Some("v1"), Some("item1")),
            VideoData {
                video_id: Some("pl1"),
                playlist_item_id: Some("pl1"),
            }
        );
        assert_eq!(
            video_data(false, Some("id1"), Some("pl1"), Some("v1"), Some("item1")),
            VideoData {
                video_id: Some("v1"),
                playlist_item_id: Some("item1"),
            }
        );
        assert_eq!(EMITS.len(), 5);
        assert_eq!(DEFAULT_SEARCH_QUERY_TEXT, "");
    }
}
