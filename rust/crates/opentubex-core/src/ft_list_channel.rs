//! Port of the pure decisions in
//! `src/renderer/components/FtListChannel/FtListChannel.vue`.
//!
//! Caller boundary: Vue rendering, the store, `ResizeObserver` and layout
//! measurement, number formatting, the Invidious thumbnail conversion, the
//! AI-slop list lookup, and fetching the original channel name stay with the
//! caller. This module holds the parsed channel fields for both data
//! sources and the visibility, separator, and layout decisions.

/// Translation key of the subscriber count line.
pub const SUBSCRIBER_COUNT_KEY: &str = "Global.Counts.Subscriber Count";
/// Translation key of the video count line.
pub const VIDEO_COUNT_KEY: &str = "Global.Counts.Video Count";
/// Translation key of the AI-generated warning tag.
pub const AI_SLOP_TAG_KEY: &str = "Search Listing.Label.Possibly AI-generated";

/// The parsed channel fields. Counts and the handle keep JavaScript's
/// `null` as `None`; `is_game` keeps an absent flag as `None`, which the
/// template treats as falsy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedChannel {
    pub id: String,
    pub name: String,
    pub thumbnail: String,
    pub subscriber_count: Option<i64>,
    pub video_count: Option<i64>,
    pub handle: Option<String>,
    pub description: String,
    pub is_game: Option<bool>,
}

/// Local data fields, as read by `parseLocalData`. A handle is kept only
/// when truthy, so an empty string becomes `None` here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalChannelData {
    pub id: String,
    pub name: String,
    pub thumbnail: String,
    pub subscribers: Option<i64>,
    pub videos: Option<i64>,
    pub handle: Option<String>,
    pub description_short: String,
    pub is_game: Option<bool>,
}

pub fn parse_local_data(data: LocalChannelData) -> ParsedChannel {
    ParsedChannel {
        id: data.id,
        name: data.name,
        thumbnail: data.thumbnail,
        subscriber_count: data.subscribers,
        video_count: data.videos,
        handle: data.handle.filter(|handle| !handle.is_empty()),
        description: data.description_short,
        is_game: data.is_game,
    }
}

/// Invidious data fields, as read by `parseInvidiousData`. The thumbnail is
/// the caller's converted URL of the last author thumbnail.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InvidiousChannelData {
    pub author_id: String,
    pub author: String,
    pub thumbnail: String,
    pub sub_count: Option<i64>,
    pub channel_handle: Option<String>,
    pub video_count: Option<i64>,
    pub description: String,
}

/// A present handle (even an empty string, which is not `null`) replaces
/// the video count instead of accompanying it.
pub fn parse_invidious_data(data: InvidiousChannelData) -> ParsedChannel {
    let (handle, video_count) = match data.channel_handle {
        Some(handle) => (Some(handle), None),
        None => (None, data.video_count),
    };
    ParsedChannel {
        id: data.author_id,
        name: data.author,
        thumbnail: data.thumbnail,
        subscriber_count: data.sub_count,
        video_count,
        handle,
        description: data.description,
        is_game: None,
    }
}

/// Whether local parsing is used: local API support and a `local` source.
pub fn uses_local_data(supports_local_api: bool, data_source: Option<&str>) -> bool {
    supports_local_api && data_source == Some("local")
}

/// The ID checked against the AI-slop warnlist: `data.id ?? data.authorId`,
/// so an empty-string `id` is kept rather than falling through.
pub fn ai_slop_author_id<'a>(id: Option<&'a str>, author_id: Option<&'a str>) -> Option<&'a str> {
    id.or(author_id)
}

/// The root layout class: `list` only for the list type, grid otherwise.
pub fn layout_class(list_type: &str) -> &'static str {
    if list_type == "list" {
        "list"
    } else {
        "grid"
    }
}

/// The thumbnail link element: a router link when channel links are
/// enabled, a plain `div` otherwise. The title uses `span` instead.
pub fn thumbnail_link_tag(enable_channel_links: bool) -> &'static str {
    if enable_channel_links {
        "router-link"
    } else {
        "div"
    }
}

pub fn title_link_tag(enable_channel_links: bool) -> &'static str {
    if enable_channel_links {
        "router-link"
    } else {
        "span"
    }
}

/// Channel links are enabled unless the disable setting is on.
pub fn enable_channel_links(disable_channel_links: bool) -> bool {
    !disable_channel_links
}

/// The channel path both links point at.
pub fn channel_path(id: &str) -> String {
    format!("/channel/{id}")
}

/// The fallback icon and image class for the thumbnail: games get the
/// gamepad and the game image class.
pub fn fallback_icon(is_game: Option<bool>) -> &'static str {
    if is_game == Some(true) {
        "gamepad"
    } else {
        "circle-user"
    }
}

pub fn thumbnail_class(is_game: Option<bool>) -> &'static str {
    if is_game == Some(true) {
        "gameImage"
    } else {
        "channelImage"
    }
}

/// Which metadata items render, and which carry the separator class.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MetadataLine {
    pub handle: bool,
    pub subscriber_count: bool,
    pub subscriber_separator: bool,
    pub video_count: bool,
    pub video_separator: bool,
}

/// The handle renders when present; the subscriber count when present and
/// not hidden; the video count only without a handle. Each count carries a
/// separator when the item before it renders.
pub fn metadata_line(
    handle: Option<&str>,
    subscriber_count: Option<i64>,
    hide_channel_subscriptions: bool,
    video_count: Option<i64>,
) -> MetadataLine {
    let subscribers_shown = subscriber_count.is_some() && !hide_channel_subscriptions;
    MetadataLine {
        handle: handle.is_some(),
        subscriber_count: subscribers_shown,
        subscriber_separator: handle.is_some(),
        video_count: handle.is_none() && video_count.is_some(),
        video_separator: subscribers_shown,
    }
}

/// The description paragraph only renders in list layout.
pub fn shows_description(list_type: &str) -> bool {
    list_type == "list"
}

/// The subscribe button renders unless unsubscribing is hidden.
pub fn shows_subscribe_button(hide_unsubscribe_button: bool) -> bool {
    !hide_unsubscribe_button
}

/// Whether the formatted count text exists; the caller formats the number.
/// A missing count formats as the empty string.
pub fn has_formatted_count(count: Option<i64>) -> bool {
    count.is_some()
}

/// Whether the metadata line wrapped: both items exist and their tops
/// differ by more than one pixel.
pub fn metadata_wrapped(first_top: Option<f64>, second_top: Option<f64>) -> bool {
    match (first_top, second_top) {
        (Some(first), Some(second)) => (first - second).abs() > 1.0,
        _ => false,
    }
}

/// JavaScript `Number.parseFloat(value) || 0` for style margins: a leading
/// numeric prefix, with unparsable text and `NaN` becoming zero.
pub fn parse_float_or_zero(value: &str) -> f64 {
    let text = value.trim_start();
    let bytes = text.as_bytes();
    let mut end = 0;
    if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
        end += 1;
    }
    let mut digits = false;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
        digits = true;
    }
    if end < bytes.len() && bytes[end] == b'.' {
        end += 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
            digits = true;
        }
    }
    if !digits {
        return 0.0;
    }
    if end < bytes.len() && (bytes[end] == b'e' || bytes[end] == b'E') {
        let mut exp_end = end + 1;
        if exp_end < bytes.len() && (bytes[exp_end] == b'+' || bytes[exp_end] == b'-') {
            exp_end += 1;
        }
        let start = exp_end;
        while exp_end < bytes.len() && bytes[exp_end].is_ascii_digit() {
            exp_end += 1;
        }
        if exp_end > start {
            end = exp_end;
        }
    }
    text[..end].parse::<f64>().unwrap_or(0.0)
}

/// Inputs to the compact-subscribe decision, measured by the caller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SubscribeLayout {
    pub available_width: f64,
    pub button_list_width: f64,
    pub margin_inline_start: f64,
    pub margin_inline_end: f64,
    pub labeled_button_width: f64,
    pub button_width: f64,
}

/// Whether the subscribe label drops: the labeled group would overflow the
/// card by more than half a pixel. A non-positive available width leaves
/// the current state alone, reported as `None`.
pub fn compact_subscribe(layout: SubscribeLayout) -> Option<bool> {
    if layout.available_width <= 0.0 {
        return None;
    }
    let width = layout.button_list_width
        + layout.margin_inline_start
        + layout.margin_inline_end
        + layout.labeled_button_width
        - layout.button_width;
    Some(width > layout.available_width + 0.5)
}

/// What the name watcher does when the data or the translation preference
/// changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameWatch {
    /// Not local data: leave the name alone.
    Ignore,
    /// Reset the name to the data's name and stop there.
    ResetOnly,
    /// Reset, then fetch the original name.
    FetchOriginal,
}

/// The original name is fetched only for local data under the `entire_app`
/// avoid-translation preference, and never for games.
pub fn name_watch(
    supports_local_api: bool,
    data_source: Option<&str>,
    avoid_translation: &str,
    is_game: Option<bool>,
) -> NameWatch {
    if !uses_local_data(supports_local_api, data_source) {
        NameWatch::Ignore
    } else if avoid_translation != "entire_app" || is_game == Some(true) {
        NameWatch::ResetOnly
    } else {
        NameWatch::FetchOriginal
    }
}

/// Whether a fetched original name replaces the shown name: the watcher is
/// still active and the name is non-empty.
pub fn applies_original_name(active: bool, original_name: Option<&str>) -> bool {
    active && original_name.is_some_and(|name| !name.is_empty())
}

/// The shared resize-observer bookkeeping: whether observing an element
/// needs a new `observe` call (its first handler) and whether unobserving
/// removes it (its last handler).
pub fn observe_needs_registration(existing_handlers: usize) -> bool {
    existing_handlers == 0
}

pub fn unobserve_removes_element(remaining_handlers: usize) -> bool {
    remaining_handlers == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_parse_drops_empty_handle() {
        let parsed = parse_local_data(LocalChannelData {
            id: "c1".into(),
            name: "Chan".into(),
            thumbnail: "t".into(),
            subscribers: Some(10),
            videos: None,
            handle: Some(String::new()),
            description_short: "d".into(),
            is_game: Some(true),
        });
        assert_eq!(parsed.handle, None);
        assert_eq!(parsed.subscriber_count, Some(10));
        assert_eq!(parsed.video_count, None);
        assert_eq!(parsed.is_game, Some(true));
        let with_handle = parse_local_data(LocalChannelData {
            handle: Some("@chan".into()),
            ..LocalChannelData::default()
        });
        assert_eq!(with_handle.handle.as_deref(), Some("@chan"));
    }

    #[test]
    fn invidious_handle_replaces_video_count() {
        let parsed = parse_invidious_data(InvidiousChannelData {
            author_id: "c1".into(),
            channel_handle: Some(String::new()),
            video_count: Some(7),
            ..InvidiousChannelData::default()
        });
        assert_eq!(parsed.handle.as_deref(), Some(""));
        assert_eq!(parsed.video_count, None);
        assert_eq!(parsed.is_game, None);
        let no_handle = parse_invidious_data(InvidiousChannelData {
            video_count: Some(7),
            ..InvidiousChannelData::default()
        });
        assert_eq!(no_handle.video_count, Some(7));
    }

    #[test]
    fn source_and_id_fallbacks() {
        assert!(uses_local_data(true, Some("local")));
        assert!(!uses_local_data(false, Some("local")));
        assert!(!uses_local_data(true, Some("invidious")));
        assert!(!uses_local_data(true, None));
        assert_eq!(ai_slop_author_id(Some(""), Some("c1")), Some(""));
        assert_eq!(ai_slop_author_id(None, Some("c1")), Some("c1"));
        assert_eq!(ai_slop_author_id(None, None), None);
    }

    #[test]
    fn layout_link_and_icon_choices() {
        assert_eq!(layout_class("list"), "list");
        assert_eq!(layout_class("grid"), "grid");
        assert_eq!(layout_class(""), "grid");
        assert_eq!(thumbnail_link_tag(true), "router-link");
        assert_eq!(thumbnail_link_tag(false), "div");
        assert_eq!(title_link_tag(false), "span");
        assert!(enable_channel_links(false));
        assert_eq!(channel_path("c1"), "/channel/c1");
        assert_eq!(fallback_icon(Some(true)), "gamepad");
        assert_eq!(fallback_icon(None), "circle-user");
        assert_eq!(thumbnail_class(Some(false)), "channelImage");
        assert_eq!(thumbnail_class(Some(true)), "gameImage");
    }

    #[test]
    fn metadata_visibility_and_separators() {
        let line = metadata_line(Some("@c"), Some(5), false, Some(9));
        assert!(line.handle && line.subscriber_count && line.subscriber_separator);
        assert!(!line.video_count);
        let hidden_subs = metadata_line(None, Some(5), true, Some(9));
        assert!(!hidden_subs.subscriber_count);
        assert!(hidden_subs.video_count && !hidden_subs.video_separator);
        let both = metadata_line(None, Some(5), false, Some(9));
        assert!(both.video_count && both.video_separator);
        let empty = metadata_line(None, None, false, None);
        assert_eq!(empty, MetadataLine::default());
        assert!(shows_description("list"));
        assert!(!shows_description("grid"));
        assert!(shows_subscribe_button(false));
        assert!(has_formatted_count(Some(0)));
        assert!(!has_formatted_count(None));
    }

    #[test]
    fn metadata_wrapping_threshold() {
        assert!(metadata_wrapped(Some(10.0), Some(11.5)));
        assert!(!metadata_wrapped(Some(10.0), Some(11.0)));
        assert!(!metadata_wrapped(Some(10.0), None));
        assert!(!metadata_wrapped(None, None));
    }

    #[test]
    fn compact_subscribe_overflow() {
        let layout = SubscribeLayout {
            available_width: 200.0,
            button_list_width: 150.0,
            margin_inline_start: 8.0,
            margin_inline_end: 0.0,
            labeled_button_width: 100.0,
            button_width: 60.0,
        };
        assert_eq!(compact_subscribe(layout), Some(false));
        let narrow = SubscribeLayout {
            available_width: 190.0,
            ..layout
        };
        assert_eq!(compact_subscribe(narrow), Some(true));
        let exact = SubscribeLayout {
            available_width: 197.5,
            ..layout
        };
        assert_eq!(compact_subscribe(exact), Some(false));
        let unmeasured = SubscribeLayout {
            available_width: 0.0,
            ..layout
        };
        assert_eq!(compact_subscribe(unmeasured), None);
    }

    #[test]
    fn parse_float_margins() {
        assert_eq!(parse_float_or_zero("8px"), 8.0);
        assert_eq!(parse_float_or_zero("auto"), 0.0);
        assert_eq!(parse_float_or_zero(""), 0.0);
        assert_eq!(parse_float_or_zero("-2.5px"), -2.5);
    }

    #[test]
    fn name_watch_decisions() {
        assert_eq!(
            name_watch(false, Some("local"), "entire_app", None),
            NameWatch::Ignore
        );
        assert_eq!(
            name_watch(true, Some("invidious"), "entire_app", None),
            NameWatch::Ignore
        );
        assert_eq!(
            name_watch(true, Some("local"), "titles", None),
            NameWatch::ResetOnly
        );
        assert_eq!(
            name_watch(true, Some("local"), "entire_app", Some(true)),
            NameWatch::ResetOnly
        );
        assert_eq!(
            name_watch(true, Some("local"), "entire_app", None),
            NameWatch::FetchOriginal
        );
        assert!(applies_original_name(true, Some("Orig")));
        assert!(!applies_original_name(true, Some("")));
        assert!(!applies_original_name(false, Some("Orig")));
    }

    #[test]
    fn resize_observer_bookkeeping() {
        assert!(observe_needs_registration(0));
        assert!(!observe_needs_registration(1));
        assert!(unobserve_removes_element(0));
        assert!(!unobserve_removes_element(2));
    }
}
