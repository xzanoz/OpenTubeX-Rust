//! Port of the pure decisions in
//! `src/renderer/components/FtCommunityPost/FtCommunityPost.vue`.
//!
//! Caller boundary: Vue rendering, the store, translation, Swiper, rating
//! calls, clipboard, relative-time and number formatting, and image URL
//! conversion for Invidious stay with the caller. This module holds the prop
//! defaults, the parsed post fields, the hiding and menu decisions, and the
//! best-quality image choice.

/// Translation key for a members-only video hidden by preferences.
pub const MEMBERS_ONLY_HIDDEN_KEY: &str = "Channel.Posts.Members-only video hidden by OpenTubeX";
/// Translation key for a video hidden because of its title.
pub const TITLE_HIDDEN_KEY: &str = "Channel.Posts.Video hidden by OpenTubeX because of its title";
/// Translation key shown when a shared post's original is unavailable.
pub const ORIGINAL_UNAVAILABLE_KEY: &str = "Channel.Posts.Original post unavailable";
/// Translation key of the comment link when there is no comment count.
pub const VIEW_FULL_POST_KEY: &str = "Channel.Posts.View Full Post";

/// The component props, with the Vue defaults applied by [`Default`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FtCommunityPostProps {
    pub appearance: String,
    pub hide_forbidden_titles: bool,
    pub single_post: bool,
    pub embedded: bool,
}

impl Default for FtCommunityPostProps {
    fn default() -> Self {
        FtCommunityPostProps {
            appearance: String::new(),
            hide_forbidden_titles: true,
            single_post: false,
            embedded: false,
        }
    }
}

/// The root classes: an embedded post is a shared-post card, otherwise a
/// list or grid item depending on the list type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootClass {
    SharedPostCard,
    ListItem { list: bool },
}

pub fn root_class(embedded: bool, list_type: &str) -> RootClass {
    if embedded {
        RootClass::SharedPostCard
    } else {
        RootClass::ListItem {
            list: list_type == "list",
        }
    }
}

/// The active forbidden titles, or none when hiding them is off.
pub fn forbidden_titles(hide: bool, active: &[String]) -> &[String] {
    if hide {
        active
    } else {
        &[]
    }
}

/// Whether the attached video's title is blocked: its lowercase form
/// contains a forbidden text. A missing title never blocks; an empty
/// forbidden text matches every title, as `String.includes('')` does.
pub fn video_title_blocked(title: Option<&str>, forbidden: &[String]) -> bool {
    match title {
        Some(title) => {
            let lowered = title.to_lowercase();
            forbidden.iter().any(|text| lowered.contains(text.as_str()))
        }
        None => false,
    }
}

/// Why the attached video is hidden, as a translation key. The
/// members-only reason wins; the title reason only applies while blocked
/// items are not merely blurred.
pub fn hidden_video_reason(
    hidden_by_preferences: bool,
    blur_blocked_items_active: bool,
    title_blocked: bool,
) -> Option<&'static str> {
    if hidden_by_preferences {
        Some(MEMBERS_ONLY_HIDDEN_KEY)
    } else if !blur_blocked_items_active && title_blocked {
        Some(TITLE_HIDDEN_KEY)
    } else {
        None
    }
}

/// Whether the new-in-subscription-feed dot shows.
pub fn show_new_indicator(show_indicators: bool, is_new: bool, hide_indicator: bool) -> bool {
    show_indicators && is_new && !hide_indicator
}

/// Whether "mark as seen" is offered: the post is new and either in the New
/// feed or showing its indicator.
pub fn show_mark_as_seen(is_new: bool, in_new_feed: bool, indicator_shown: bool) -> bool {
    is_new && (in_new_feed || indicator_shown)
}

/// One dropdown option, by its `value`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropdownOption {
    CopyYouTubeLink,
    MarkAsSeen,
    /// The caller-supplied hide-feed-type option, kept as its value.
    HideSubscriptionFeedType(String),
}

/// The dropdown options in order. An embedded post has none.
pub fn dropdown_options(
    embedded: bool,
    mark_as_seen: bool,
    hide_feed_type_value: Option<&str>,
) -> Vec<DropdownOption> {
    if embedded {
        return Vec::new();
    }
    let mut options = vec![DropdownOption::CopyYouTubeLink];
    if mark_as_seen {
        options.push(DropdownOption::MarkAsSeen);
    }
    if let Some(value) = hide_feed_type_value {
        options.push(DropdownOption::HideSubscriptionFeedType(value.to_string()));
    }
    options
}

/// Whether the tile mark shortcut applies to this post.
pub fn tile_mark_applies(
    embedded: bool,
    tile_shortcuts: bool,
    mark_as_seen: bool,
    is_mark_shortcut: bool,
) -> bool {
    !embedded && tile_shortcuts && mark_as_seen && is_mark_shortcut
}

/// What choosing a dropdown option does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionAction {
    CopyYouTubeLink,
    MarkAsSeen,
    HideSubscriptionFeedType,
    Nothing,
}

/// `markAsSeen` only acts while it is shown and the post has an ID; unknown
/// values do nothing.
pub fn option_action(value: &str, mark_as_seen_shown: bool, post_id: &str) -> OptionAction {
    match value {
        "copyYoutubeLink" => OptionAction::CopyYouTubeLink,
        "markAsSeen" if mark_as_seen_shown && !post_id.is_empty() => OptionAction::MarkAsSeen,
        "hideSubscriptionFeedType" => OptionAction::HideSubscriptionFeedType,
        _ => OptionAction::Nothing,
    }
}

/// The YouTube link copied for the post.
pub fn youtube_post_url(post_id: &str) -> String {
    format!("https://www.youtube.com/post/{post_id}")
}

/// How a count is formatted; the caller formats the number itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountFormat {
    /// No count: the formatted text is the empty string.
    Empty,
    Plain,
    Compact,
}

/// Comment counts are plain on the single-post page, compact elsewhere only
/// when the count is a rounded number.
pub fn comment_count_format(
    comment_count: Option<i64>,
    single_post: bool,
    is_rounded: bool,
) -> CountFormat {
    match comment_count {
        None => CountFormat::Empty,
        Some(_) if single_post || !is_rounded => CountFormat::Plain,
        Some(_) => CountFormat::Compact,
    }
}

/// Whether the comment link shows at all: not on the single-post page and
/// not while comments are hidden.
pub fn shows_comments_link(single_post: bool, hide_comments: bool) -> bool {
    !single_post && !hide_comments
}

/// The comment link target: `/post/<id>`, with the author query only when
/// an author ID is present (an empty string is falsy and omitted).
pub fn comments_link(post_id: &str, author_id: Option<&str>) -> String {
    match author_id {
        Some(author) if !author.is_empty() => format!("/post/{post_id}?authorId={author}"),
        _ => format!("/post/{post_id}"),
    }
}

/// Whether the post can be rated: it needs both IDs and a signed-in
/// account. Empty IDs are falsy in JavaScript and cannot rate.
pub fn can_rate(post_id: &str, author_id: &str, signed_in: bool) -> bool {
    !post_id.is_empty() && !author_id.is_empty() && signed_in
}

/// Vote counts are compact only when present and rounded. Unlike comments,
/// a missing vote count still formats (the caller passes it through), so
/// this never returns [`CountFormat::Empty`].
pub fn vote_count_format(vote_count: Option<i64>, is_rounded: bool) -> CountFormat {
    if vote_count.is_some() && is_rounded {
        CountFormat::Compact
    } else {
        CountFormat::Plain
    }
}

/// The fields `parseCommunityData` extracts. Counts keep JavaScript's
/// `null` as `None`; the vote count starts at zero in the component but is
/// overwritten by the data, which may itself be `null`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedPost {
    pub post_type: String,
    pub post_id: String,
    pub author: String,
    pub author_id: String,
    pub vote_count: Option<i64>,
    pub comment_count: Option<i64>,
}

/// Builds the parsed fields; a missing content type defaults to `text`.
pub fn parse_post(
    content_type: Option<&str>,
    post_id: &str,
    author: &str,
    author_id: &str,
    vote_count: Option<i64>,
    comment_count: Option<i64>,
) -> ParsedPost {
    ParsedPost {
        post_type: content_type.unwrap_or("text").to_string(),
        post_id: post_id.to_string(),
        author: author.to_string(),
        author_id: author_id.to_string(),
        vote_count,
        comment_count,
    }
}

/// The author thumbnail after the backend adjustment the component itself
/// makes: on the local backend a protocol-relative URL gains `https:`. The
/// Invidious conversion is the caller's; pass its result through unchanged
/// by setting `uses_invidious`.
pub fn author_thumbnail(url: &str, supports_local_api: bool, uses_invidious: bool) -> String {
    if supports_local_api && !uses_invidious {
        match url.strip_prefix("//") {
            Some(rest) => format!("https://{rest}"),
            None => url.to_string(),
        }
    } else {
        url.to_string()
    }
}

/// JavaScript `Number.parseInt(text)` with no radix: leading whitespace, an
/// optional sign, a `0x` hex prefix, then digits; trailing text is ignored
/// and no digits means `NaN`, returned here as `None`.
pub fn parse_int_js(text: &str) -> Option<i64> {
    let trimmed = text.trim_start();
    let (sign, rest) = match trimmed.strip_prefix('-') {
        Some(rest) => (-1i64, rest),
        None => (1i64, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    if let Some(hex) = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")) {
        let digits: String = hex.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        if digits.is_empty() {
            return None;
        }
        return i64::from_str_radix(&digits, 16)
            .ok()
            .map(|value| sign * value);
    }
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<i64>().ok().map(|value| sign * value)
    }
}

/// One candidate image; `width` is the JavaScript `String(width)` the
/// component feeds to `parseInt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostImage {
    pub width: String,
    pub url: String,
}

/// The best-quality image URL: widest by `parseInt(width)` first, keeping
/// the original order among equals (the JavaScript sort is stable, and a
/// `NaN` width compares equal to everything). An empty list gives the empty
/// string. Unless the YouTube crop is preserved, the first
/// `-c-fcrop64=<value>` crop parameter is stripped, case-insensitively.
pub fn best_quality_image(images: &[PostImage], preserve_youtube_crop: bool) -> String {
    let mut sorted: Vec<&PostImage> = images.iter().collect();
    sorted.sort_by(|a, b| {
        let width_a = parse_int_js(&a.width);
        let width_b = parse_int_js(&b.width);
        match (width_a, width_b) {
            (Some(a), Some(b)) => b.cmp(&a),
            _ => std::cmp::Ordering::Equal,
        }
    });
    let url = sorted.first().map(|image| image.url.as_str()).unwrap_or("");
    if preserve_youtube_crop {
        url.to_string()
    } else {
        strip_fcrop(url)
    }
}

/// Removes the first `-c-fcrop64=` plus following non-dash run, matching the
/// regular expression `/-c-fcrop64=[^-]+/i` without the global flag.
fn strip_fcrop(url: &str) -> String {
    let lower = url.to_ascii_lowercase();
    let needle = "-c-fcrop64=";
    let mut search_from = 0;
    while let Some(found) = lower[search_from..].find(needle) {
        let start = search_from + found;
        let value_start = start + needle.len();
        let value_len = url[value_start..]
            .chars()
            .take_while(|c| *c != '-')
            .map(|c| c.len_utf8())
            .sum::<usize>();
        if value_len > 0 {
            let mut result = String::with_capacity(url.len());
            result.push_str(&url[..start]);
            result.push_str(&url[value_start + value_len..]);
            return result;
        }
        search_from = start + 1;
    }
    url.to_string()
}

/// Which content block the template renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentBlock {
    MultiImage,
    Image,
    Video,
    Poll,
    Playlist,
    SharedPost,
    None,
}

/// Multi-image and image posts need at least one image; quiz posts render
/// as polls; unknown and text types render no block.
pub fn content_block(post_type: &str, content_len: usize) -> ContentBlock {
    match post_type {
        "multiImage" if content_len > 0 => ContentBlock::MultiImage,
        "image" if content_len > 0 => ContentBlock::Image,
        "video" => ContentBlock::Video,
        "poll" | "quiz" => ContentBlock::Poll,
        "playlist" => ContentBlock::Playlist,
        "sharedPost" => ContentBlock::SharedPost,
        _ => ContentBlock::None,
    }
}

/// Whether Swiper initialization is hooked up: only a multi-image post with
/// images.
pub fn initializes_swiper(post_type: &str, content_len: usize) -> bool {
    post_type == "multiImage" && content_len > 0
}

/// Whether the author thumbnail links to the channel: links enabled and an
/// author ID present.
pub fn author_thumbnail_links(enable_channel_links: bool, author_id: &str) -> bool {
    enable_channel_links && !author_id.is_empty()
}

/// The hidden-video line: the reason in square brackets.
pub fn hidden_video_line(reason: &str) -> String {
    format!("[{reason}]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prop_defaults_and_root_class() {
        let props = FtCommunityPostProps::default();
        assert!(props.hide_forbidden_titles);
        assert!(!props.single_post && !props.embedded);
        assert_eq!(root_class(true, "list"), RootClass::SharedPostCard);
        assert_eq!(
            root_class(false, "list"),
            RootClass::ListItem { list: true }
        );
        assert_eq!(
            root_class(false, "grid"),
            RootClass::ListItem { list: false }
        );
        assert_eq!(root_class(false, ""), RootClass::ListItem { list: false });
    }

    #[test]
    fn forbidden_title_matching() {
        let forbidden = vec!["spam".to_string()];
        assert!(video_title_blocked(Some("Big SPAM here"), &forbidden));
        assert!(!video_title_blocked(Some("clean"), &forbidden));
        assert!(!video_title_blocked(None, &forbidden));
        assert!(video_title_blocked(Some("anything"), &["".to_string()]));
        assert_eq!(forbidden_titles(false, &forbidden).len(), 0);
        assert_eq!(forbidden_titles(true, &forbidden).len(), 1);
    }

    #[test]
    fn hidden_reason_precedence() {
        assert_eq!(
            hidden_video_reason(true, true, true),
            Some(MEMBERS_ONLY_HIDDEN_KEY)
        );
        assert_eq!(
            hidden_video_reason(false, false, true),
            Some(TITLE_HIDDEN_KEY)
        );
        assert_eq!(hidden_video_reason(false, true, true), None);
        assert_eq!(hidden_video_reason(false, false, false), None);
        assert_eq!(hidden_video_line("why"), "[why]");
    }

    #[test]
    fn new_indicator_and_mark_seen() {
        assert!(show_new_indicator(true, true, false));
        assert!(!show_new_indicator(true, true, true));
        assert!(show_mark_as_seen(true, true, false));
        assert!(show_mark_as_seen(true, false, true));
        assert!(!show_mark_as_seen(false, true, true));
    }

    #[test]
    fn dropdown_and_actions() {
        assert!(dropdown_options(true, true, Some("hide")).is_empty());
        assert_eq!(
            dropdown_options(false, true, Some("hideSubscriptionFeedType")),
            vec![
                DropdownOption::CopyYouTubeLink,
                DropdownOption::MarkAsSeen,
                DropdownOption::HideSubscriptionFeedType("hideSubscriptionFeedType".into()),
            ]
        );
        assert_eq!(dropdown_options(false, false, None).len(), 1);
        assert_eq!(
            option_action("copyYoutubeLink", false, ""),
            OptionAction::CopyYouTubeLink
        );
        assert_eq!(
            option_action("markAsSeen", true, "p1"),
            OptionAction::MarkAsSeen
        );
        assert_eq!(option_action("markAsSeen", true, ""), OptionAction::Nothing);
        assert_eq!(
            option_action("markAsSeen", false, "p1"),
            OptionAction::Nothing
        );
        assert_eq!(option_action("bogus", true, "p1"), OptionAction::Nothing);
        assert_eq!(youtube_post_url("abc"), "https://www.youtube.com/post/abc");
        assert!(tile_mark_applies(false, true, true, true));
        assert!(!tile_mark_applies(true, true, true, true));
    }

    #[test]
    fn count_formats() {
        assert_eq!(comment_count_format(None, false, true), CountFormat::Empty);
        assert_eq!(
            comment_count_format(Some(5), true, true),
            CountFormat::Plain
        );
        assert_eq!(
            comment_count_format(Some(5), false, true),
            CountFormat::Compact
        );
        assert_eq!(
            comment_count_format(Some(5), false, false),
            CountFormat::Plain
        );
        assert_eq!(vote_count_format(None, true), CountFormat::Plain);
        assert_eq!(vote_count_format(Some(5), true), CountFormat::Compact);
        assert!(shows_comments_link(false, false));
        assert!(!shows_comments_link(true, false));
        assert_eq!(comments_link("p1", Some("c1")), "/post/p1?authorId=c1");
        assert_eq!(comments_link("p1", Some("")), "/post/p1");
        assert_eq!(comments_link("p1", None), "/post/p1");
    }

    #[test]
    fn rating_gate_and_parse_defaults() {
        assert!(can_rate("p", "c", true));
        assert!(!can_rate("", "c", true));
        assert!(!can_rate("p", "", true));
        assert!(!can_rate("p", "c", false));
        let parsed = parse_post(None, "p", "a", "c", None, Some(3));
        assert_eq!(parsed.post_type, "text");
        assert_eq!(parsed.vote_count, None);
        assert_eq!(
            parse_post(Some("poll"), "p", "a", "c", Some(1), None).post_type,
            "poll"
        );
    }

    #[test]
    fn author_thumbnail_prefix() {
        assert_eq!(
            author_thumbnail("//i/x.jpg", true, false),
            "https://i/x.jpg"
        );
        assert_eq!(author_thumbnail("//i/x.jpg", true, true), "//i/x.jpg");
        assert_eq!(author_thumbnail("//i/x.jpg", false, false), "//i/x.jpg");
        assert_eq!(
            author_thumbnail("https://i/x.jpg", true, false),
            "https://i/x.jpg"
        );
        assert!(author_thumbnail_links(true, "c1"));
        assert!(!author_thumbnail_links(true, ""));
    }

    #[test]
    fn parse_int_js_edges() {
        assert_eq!(parse_int_js("  -42px"), Some(-42));
        assert_eq!(parse_int_js("+7"), Some(7));
        assert_eq!(parse_int_js("0x1F"), Some(31));
        assert_eq!(parse_int_js("0x"), None);
        assert_eq!(parse_int_js(""), None);
        assert_eq!(parse_int_js("12.9"), Some(12));
        assert_eq!(parse_int_js("08"), Some(8));
    }

    #[test]
    fn best_quality_image_choice() {
        let images = vec![
            PostImage {
                width: "100".into(),
                url: "small".into(),
            },
            PostImage {
                width: "800".into(),
                url: "big-c-fcrop64=1,0000-foo".into(),
            },
            PostImage {
                width: "800".into(),
                url: "big2".into(),
            },
        ];
        assert_eq!(best_quality_image(&images, false), "big-foo");
        assert_eq!(
            best_quality_image(&images, true),
            "big-c-fcrop64=1,0000-foo"
        );
        assert_eq!(best_quality_image(&[], false), "");
        let nan_first = vec![
            PostImage {
                width: "NaN".into(),
                url: "nan".into(),
            },
            PostImage {
                width: "10".into(),
                url: "ten".into(),
            },
        ];
        assert_eq!(best_quality_image(&nan_first, false), "nan");
        let upper = vec![PostImage {
            width: "1".into(),
            url: "a-C-FCROP64=xy-b".into(),
        }];
        assert_eq!(best_quality_image(&upper, false), "a-b");
        let empty_value = vec![PostImage {
            width: "1".into(),
            url: "a-c-fcrop64=-b".into(),
        }];
        assert_eq!(best_quality_image(&empty_value, false), "a-c-fcrop64=-b");
    }

    #[test]
    fn content_blocks() {
        assert_eq!(content_block("multiImage", 2), ContentBlock::MultiImage);
        assert_eq!(content_block("multiImage", 0), ContentBlock::None);
        assert_eq!(content_block("image", 0), ContentBlock::None);
        assert_eq!(content_block("quiz", 0), ContentBlock::Poll);
        assert_eq!(content_block("text", 3), ContentBlock::None);
        assert!(initializes_swiper("multiImage", 1));
        assert!(!initializes_swiper("image", 1));
    }
}
