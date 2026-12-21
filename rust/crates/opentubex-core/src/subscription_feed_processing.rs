//! Subscription feed processing dispatch, ported from
//! `src/subscriptionFeedProcessing.js`.
//!
//! The JavaScript original parses subscription feed responses off the UI
//! thread by delegating to the RSS parser, the local (youtubei.js) feed
//! parsers, and the Invidious feed parsers. None of those parsers are ported
//! yet, so this module ports the pure decision logic around them: which
//! parser a request goes to, the resolved defaults and effective text
//! language, which channel tab a feed type needs, and how parser errors are
//! classified. The caller runs the parser the plan names and shapes its
//! result as the JavaScript original does (`entries`, `videos`, `posts`,
//! channel header fields, or `alert`).
//!
//! An absent JavaScript field is `None` here. The destructuring defaults
//! apply only to `undefined`, so an explicit JavaScript `null` for a
//! defaulted field has no representation and arrives as `None`.

/// The parts of a subscription feed request the dispatch reads. The payload
/// itself, the response text or data, the channel ID and name, and the
/// timestamp pass straight to the parser and are not represented.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubscriptionFeedInput<'a> {
    /// `rss`, `backgroundPayload`, `localContinuation`, `localPlaylist`, or
    /// anything else for a channel page.
    pub format: Option<&'a str>,
    /// The YouTube `hl` code the response's text is in. Default `en`.
    pub language: Option<&'a str>,
    /// The background payload's `backgroundFormat`, when there is a payload.
    pub background_format: Option<&'a str>,
    /// The background payload's own language, used by the local parser.
    pub payload_language: Option<&'a str>,
    /// Whether `data` is a serialized JSON string the caller must parse
    /// before handing it to a local parser.
    pub data_is_string: bool,
    /// Invidious instance URL. Default empty.
    pub instance_url: Option<&'a str>,
    /// Default `true`.
    pub proxy_images: Option<bool>,
    /// Default `true`.
    pub hide_members_only: Option<bool>,
    /// Default `false`.
    pub prefer_original_channel_names: Option<bool>,
}

/// Which parser handles a subscription feed request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionFeedKind {
    /// `parseSubscriptionRss(text, channelId)`, returned as-is.
    Rss,
    /// The background payload is RSS; its `videos` become the entries.
    BackgroundRss,
    /// The background payload goes to the local parser's
    /// `normalizeLocalSubscriptionFeed`.
    BackgroundLocal,
    /// The background payload goes to the Invidious parser's
    /// `normalizeInvidiousSubscriptionFeed`. This is also where a missing
    /// payload or an unrecognized background format lands.
    BackgroundInvidious,
    /// `parseLocalChannelVideos` over a feed continuation, plus the empty
    /// live continuation.
    LocalContinuation,
    /// `parseLocalPlaylistVideos` over a playlist's items.
    LocalPlaylist,
    /// A channel page: collaborations, posts, or the selected tab's videos
    /// with the channel header.
    LocalChannel,
}

/// A resolved subscription feed request: the parser to run and the settings
/// it runs with. Settings a kind does not use still carry their defaults:
/// `instance_url` and `proxy_images` only reach the Invidious parser,
/// `hide_members_only` and `prefer_original_channel_names` only the local
/// parsers, and `parse_json_data` only the local non-background kinds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionFeedPlan {
    pub kind: SubscriptionFeedKind,
    /// The effective YouTube text language. A background local payload
    /// carries its own, falling back to `en` rather than the request
    /// language when it has none.
    pub language: String,
    pub instance_url: String,
    pub proxy_images: bool,
    pub hide_members_only: bool,
    pub prefer_original_channel_names: bool,
    /// Whether the caller must JSON-parse `data` first.
    pub parse_json_data: bool,
}

pub fn plan_subscription_feed(input: &SubscriptionFeedInput) -> SubscriptionFeedPlan {
    use SubscriptionFeedKind::*;
    let language = input.language.unwrap_or("en");
    let (kind, language) = match input.format {
        Some("rss") => (Rss, language),
        Some("backgroundPayload") => match input.background_format {
            Some("rss") => (BackgroundRss, language),
            Some(format) if format.starts_with("local") => {
                (BackgroundLocal, input.payload_language.unwrap_or("en"))
            }
            _ => (BackgroundInvidious, language),
        },
        Some("localContinuation") => (LocalContinuation, language),
        Some("localPlaylist") => (LocalPlaylist, language),
        _ => (LocalChannel, language),
    };
    SubscriptionFeedPlan {
        kind,
        language: language.to_string(),
        instance_url: input.instance_url.unwrap_or_default().to_string(),
        proxy_images: input.proxy_images.unwrap_or(true),
        hide_members_only: input.hide_members_only.unwrap_or(true),
        prefer_original_channel_names: input.prefer_original_channel_names.unwrap_or(false),
        parse_json_data: input.data_is_string
            && matches!(kind, LocalContinuation | LocalPlaylist | LocalChannel),
    }
}

/// The predicate the local parsers get for hiding members-only videos.
pub fn should_hide_members_only(is_members_only: bool, hide_members_only: bool) -> bool {
    is_members_only && hide_members_only
}

/// The channel tab URL suffix a feed type reads. Collaborations read the
/// channel's videos directly and have no suffix; neither does an unknown
/// feed type, whose tab is therefore never selected. (JavaScript would
/// check the URL against the string `"undefined"` there.)
pub fn feed_tab_suffix(feed_type: Option<&str>) -> Option<&'static str> {
    match feed_type {
        Some("videos") => Some("/videos"),
        Some("live") => Some("/streams"),
        Some("posts") => Some("/posts"),
        _ => None,
    }
}

/// Whether the channel page's current tab is the one the feed type needs.
/// Only then are its videos or posts read; otherwise they come back empty.
pub fn is_selected_feed_tab(current_tab_url: Option<&str>, feed_type: Option<&str>) -> bool {
    match (current_tab_url, feed_tab_suffix(feed_type)) {
        (Some(url), Some(suffix)) => url.ends_with(suffix),
        _ => false,
    }
}

/// Whether the caller must fall back to the uploads playlist: a music
/// artist channel whose videos tab was not the current one.
pub fn needs_uploads_playlist(
    feed_type: Option<&str>,
    selected: bool,
    music_artist_name: Option<&str>,
) -> bool {
    feed_type == Some("videos")
        && !selected
        && music_artist_name.is_some_and(|name| !name.is_empty())
}

/// Whether the channel result carries the empty live continuation instead
/// of `null`.
pub fn has_live_continuation(feed_type: Option<&str>, selected: bool) -> bool {
    feed_type == Some("live") && selected
}

/// How a parser error reaches the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubscriptionFeedError {
    /// A playlist alert, returned as
    /// `{ message, type: 'Alert', alert_type: 'ERROR' }`.
    PlaylistAlert { message: String },
    /// A channel error, returned as the bare alert message. This keeps
    /// YouTube's reason, such as a termination for violating its guidelines.
    ChannelAlert { message: String },
    /// Anything else is rethrown.
    Rethrow,
}

/// Classify an error thrown while reading a local playlist, from its
/// `error.info.type` and `error.info.alert_type`.
pub fn classify_playlist_error(
    info_type: Option<&str>,
    alert_type: Option<&str>,
    message: &str,
) -> SubscriptionFeedError {
    if info_type == Some("Alert") && alert_type == Some("ERROR") {
        SubscriptionFeedError::PlaylistAlert {
            message: message.to_string(),
        }
    } else {
        SubscriptionFeedError::Rethrow
    }
}

/// Classify an error thrown while reading a local channel page, from
/// whether it is a youtubei.js `ChannelError`.
pub fn classify_channel_error(is_channel_error: bool, message: &str) -> SubscriptionFeedError {
    if is_channel_error {
        SubscriptionFeedError::ChannelAlert {
            message: message.to_string(),
        }
    } else {
        SubscriptionFeedError::Rethrow
    }
}

#[cfg(test)]
mod tests {
    use super::SubscriptionFeedKind::*;
    use super::*;

    #[test]
    fn routes_each_format_to_its_parser() {
        let kind = |input: SubscriptionFeedInput| plan_subscription_feed(&input).kind;
        assert_eq!(
            kind(SubscriptionFeedInput {
                format: Some("rss"),
                ..Default::default()
            }),
            Rss
        );
        assert_eq!(
            kind(SubscriptionFeedInput {
                format: Some("backgroundPayload"),
                background_format: Some("rss"),
                ..Default::default()
            }),
            BackgroundRss
        );
        assert_eq!(
            kind(SubscriptionFeedInput {
                format: Some("backgroundPayload"),
                background_format: Some("local"),
                ..Default::default()
            }),
            BackgroundLocal
        );
        assert_eq!(
            kind(SubscriptionFeedInput {
                format: Some("backgroundPayload"),
                background_format: Some("localContinuation"),
                ..Default::default()
            }),
            BackgroundLocal
        );
        // An unrecognized or missing background format is Invidious.
        for background_format in [Some("invidious"), None] {
            assert_eq!(
                kind(SubscriptionFeedInput {
                    format: Some("backgroundPayload"),
                    background_format,
                    ..Default::default()
                }),
                BackgroundInvidious
            );
        }
        assert_eq!(
            kind(SubscriptionFeedInput {
                format: Some("localContinuation"),
                ..Default::default()
            }),
            LocalContinuation
        );
        assert_eq!(
            kind(SubscriptionFeedInput {
                format: Some("localPlaylist"),
                ..Default::default()
            }),
            LocalPlaylist
        );
        for format in [Some("local"), None] {
            assert_eq!(
                kind(SubscriptionFeedInput {
                    format,
                    ..Default::default()
                }),
                LocalChannel
            );
        }
    }

    #[test]
    fn resolves_defaults_and_the_effective_language() {
        let plan = plan_subscription_feed(&SubscriptionFeedInput::default());
        assert_eq!(plan.language, "en");
        assert_eq!(plan.instance_url, "");
        assert!(plan.proxy_images);
        assert!(plan.hide_members_only);
        assert!(!plan.prefer_original_channel_names);
        assert!(!plan.parse_json_data);

        // A background local payload's language wins; without one it falls
        // back to English, not to the request language.
        let background_local = |payload_language| {
            plan_subscription_feed(&SubscriptionFeedInput {
                format: Some("backgroundPayload"),
                background_format: Some("local"),
                language: Some("id"),
                payload_language,
                ..Default::default()
            })
            .language
        };
        assert_eq!(background_local(Some("ms")), "ms");
        assert_eq!(background_local(None), "en");

        let plan = plan_subscription_feed(&SubscriptionFeedInput {
            format: Some("localPlaylist"),
            language: Some("id"),
            data_is_string: true,
            instance_url: Some("https://invidious.example.test"),
            proxy_images: Some(false),
            hide_members_only: Some(false),
            prefer_original_channel_names: Some(true),
            ..Default::default()
        });
        assert_eq!(plan.language, "id");
        assert_eq!(plan.instance_url, "https://invidious.example.test");
        assert!(!plan.proxy_images);
        assert!(!plan.hide_members_only);
        assert!(plan.prefer_original_channel_names);
        assert!(plan.parse_json_data);
        // Serialized data is only parsed for the local non-background kinds.
        assert!(
            !plan_subscription_feed(&SubscriptionFeedInput {
                format: Some("rss"),
                data_is_string: true,
                ..Default::default()
            })
            .parse_json_data
        );
    }

    #[test]
    fn channel_tab_selection_drives_videos_posts_and_fallbacks() {
        assert!(is_selected_feed_tab(
            Some("https://www.youtube.com/@channel/videos"),
            Some("videos")
        ));
        assert!(is_selected_feed_tab(
            Some("https://www.youtube.com/@channel/streams"),
            Some("live")
        ));
        assert!(!is_selected_feed_tab(
            Some("https://www.youtube.com/@channel/videos"),
            Some("posts")
        ));
        assert!(!is_selected_feed_tab(None, Some("videos")));
        assert!(!is_selected_feed_tab(
            Some("https://www.youtube.com/@channel/videos"),
            Some("collaborations")
        ));

        assert!(needs_uploads_playlist(
            Some("videos"),
            false,
            Some("Artist")
        ));
        assert!(!needs_uploads_playlist(
            Some("videos"),
            true,
            Some("Artist")
        ));
        assert!(!needs_uploads_playlist(Some("videos"), false, Some("")));
        assert!(!needs_uploads_playlist(Some("live"), false, Some("Artist")));

        assert!(has_live_continuation(Some("live"), true));
        assert!(!has_live_continuation(Some("live"), false));
        assert!(!has_live_continuation(Some("videos"), true));

        assert!(should_hide_members_only(true, true));
        assert!(!should_hide_members_only(true, false));
        assert!(!should_hide_members_only(false, true));
    }

    #[test]
    fn parser_errors_keep_their_alert_or_rethrow() {
        assert_eq!(
            classify_playlist_error(Some("Alert"), Some("ERROR"), "gone"),
            SubscriptionFeedError::PlaylistAlert {
                message: "gone".into()
            }
        );
        assert_eq!(
            classify_playlist_error(Some("Alert"), Some("INFO"), "gone"),
            SubscriptionFeedError::Rethrow
        );
        assert_eq!(
            classify_playlist_error(None, None, "gone"),
            SubscriptionFeedError::Rethrow
        );
        assert_eq!(
            classify_channel_error(true, "terminated"),
            SubscriptionFeedError::ChannelAlert {
                message: "terminated".into()
            }
        );
        assert_eq!(
            classify_channel_error(false, "terminated"),
            SubscriptionFeedError::Rethrow
        );
    }
}
