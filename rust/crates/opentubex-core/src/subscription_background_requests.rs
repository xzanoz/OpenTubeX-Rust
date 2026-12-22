//! The ordered request plans and response rules shared by background
//! subscription refresh (`src/subscriptionBackgroundRequests.js`), the
//! same for Electron and Android native jobs.
//!
//! Caller boundary: fetching, JSON parsing, and normalizing payloads
//! stay with the caller, which hands this module the parsed facts it
//! decides on. There is no JavaScript unit test for this module
//! itself, so the tests below follow its rules. Preserved quirks:
//! Shorts always try RSS first whatever the setting (other sources
//! omit dates, so each Short would need a watch page), a channel
//! without Shorts last time asks its Shorts tab first with RSS and
//! playlist kept as fallbacks per backend, and a 429 stays the
//! reported reason so the scheduler does not retry the channel.

/// The four feeds, in the order plans are built for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feed {
    Videos,
    Shorts,
    Live,
    Posts,
}

pub const FEEDS: [Feed; 4] = [Feed::Videos, Feed::Shorts, Feed::Live, Feed::Posts];

impl Feed {
    pub fn name(self) -> &'static str {
        match self {
            Feed::Videos => "videos",
            Feed::Shorts => "shorts",
            Feed::Live => "live",
            Feed::Posts => "posts",
        }
    }

    /// YouTube tab parameter for the browse request.
    fn tab_params(self) -> &'static str {
        match self {
            Feed::Videos => "EgZ2aWRlb3PyBgQKAjoA",
            Feed::Shorts => "EgZzaG9ydHPyBgUKA5oBAA%3D%3D",
            Feed::Live => "EgdzdHJlYW1z8gYECgJ6AA%3D%3D",
            Feed::Posts => "EgVwb3N0c_IGBAoCSgA%3D",
        }
    }

    /// Invidious channel resource for the feed.
    fn resource(self) -> &'static str {
        match self {
            Feed::Videos => "videos",
            Feed::Shorts => "shorts",
            Feed::Live => "streams",
            Feed::Posts => "community",
        }
    }

    /// Uploads-playlist prefix replacing `UC` in a channel id. Posts
    /// has none; JavaScript stringifies the missing prefix, so a
    /// `%PLAYLIST%` in a posts plan (none is built) would resolve with
    /// the literal text `undefined`.
    fn playlist_prefix(self) -> &'static str {
        match self {
            Feed::Videos => "UULF",
            Feed::Shorts => "UUSH",
            Feed::Live => "UULV",
            Feed::Posts => "undefined",
        }
    }

    /// Tab path a channel may simply not have.
    pub fn optional_tab_path(self) -> Option<&'static str> {
        match self {
            Feed::Shorts => Some("/shorts"),
            Feed::Live => Some("/streams"),
            Feed::Posts => Some("/posts"),
            Feed::Videos => None,
        }
    }
}

/// Which backend's requests come first; the other is the fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Local,
    Invidious,
    Yattee,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestPlan {
    pub format: &'static str,
    pub url: String,
    pub method: Option<&'static str>,
    pub body: Option<String>,
    pub authorization: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RequestOptions {
    pub backend: Backend,
    pub use_rss: bool,
    pub fallback: bool,
    pub instance_url: String,
    pub authorization: Option<String>,
    pub client_version: String,
    pub region: String,
    pub language: String,
    /// Without a time zone, YouTube writes upcoming stream and
    /// premiere times in its own.
    pub time_zone: String,
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn browse_body(options: &RequestOptions, browse_id: &str, params: Option<&str>) -> String {
    let params = params.map_or_else(String::new, |params| {
        format!(",\"params\":{}", json_string(params))
    });
    format!(
        "{{\"context\":{{\"client\":{{\"clientName\":\"WEB\",\"clientVersion\":{},\"hl\":{},\"gl\":{},\"timeZone\":{}}}}},\"browseId\":{}{}}}",
        json_string(&options.client_version),
        json_string(&options.language),
        json_string(&options.region),
        json_string(&options.time_zone),
        json_string(browse_id),
        params,
    )
}

/// The ordered requests for one feed. Local and Invidious each order
/// RSS by the setting (Shorts always RSS first, then playlist, then
/// tab); Yattee servers have neither RSS feeds nor posts.
pub fn create_requests(options: &RequestOptions, feed: Feed) -> Vec<RequestPlan> {
    let instance = options.instance_url.trim_end_matches('/');
    let local_api = RequestPlan {
        format: "local",
        url: "https://www.youtube.com/youtubei/v1/browse?prettyPrint=false".to_string(),
        method: Some("POST"),
        body: Some(browse_body(options, "%CHANNEL%", Some(feed.tab_params()))),
        authorization: None,
    };
    let local_playlist = RequestPlan {
        format: "localPlaylist",
        body: Some(browse_body(options, "VL%PLAYLIST%", None)),
        ..local_api.clone()
    };
    let invidious_api = RequestPlan {
        format: "invidious",
        url: format!("{instance}/api/v1/channels/%CHANNEL%/{}", feed.resource()),
        method: None,
        body: None,
        authorization: options.authorization.clone(),
    };
    let local_rss = RequestPlan {
        format: "rss",
        url: "https://www.youtube.com/feeds/videos.xml?playlist_id=%PLAYLIST%".to_string(),
        method: None,
        body: None,
        authorization: None,
    };
    let invidious_rss = RequestPlan {
        format: "rss",
        url: format!("{instance}/feed/playlist/%PLAYLIST%"),
        authorization: options.authorization.clone(),
        ..local_rss.clone()
    };

    let rss_first = options.use_rss || feed == Feed::Shorts;
    let local = match feed {
        Feed::Posts => vec![local_api],
        Feed::Shorts => vec![local_rss, local_playlist, local_api],
        Feed::Videos | Feed::Live => {
            let mut plans = if rss_first {
                vec![local_rss, local_api]
            } else {
                vec![local_api, local_rss]
            };
            if feed == Feed::Videos {
                plans.push(local_playlist);
            }
            plans
        }
    };
    let invidious = match feed {
        Feed::Posts => vec![invidious_api.clone()],
        _ if rss_first => vec![invidious_rss, invidious_api.clone()],
        _ => vec![invidious_api.clone(), invidious_rss],
    };
    // Yattee servers have neither RSS feeds nor posts.
    let yattee = match feed {
        Feed::Posts => Vec::new(),
        _ => vec![invidious_api],
    };

    match options.backend {
        Backend::Yattee => {
            let mut plans = yattee;
            if options.fallback {
                plans.extend(local);
            }
            plans
        }
        Backend::Invidious => {
            let mut plans = invidious;
            if options.fallback {
                plans.extend(local);
            }
            plans
        }
        Backend::Local => {
            let mut plans = local;
            if options.fallback {
                plans.extend(invidious);
            }
            plans
        }
    }
}

/// A channel id is only word characters and dashes.
pub fn valid_channel_id(channel_id: &str) -> bool {
    !channel_id.is_empty()
        && channel_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

/// Fills a plan's `%CHANNEL%` and `%PLAYLIST%` placeholders; the
/// playlist id swaps the channel's `UC` prefix for the feed's.
pub fn resolve_request(
    plan: &RequestPlan,
    feed: Feed,
    channel_id: &str,
) -> Result<RequestPlan, &'static str> {
    if !valid_channel_id(channel_id) {
        return Err("Invalid subscription channel ID");
    }
    let playlist = channel_id.strip_prefix("UC").map_or_else(
        || channel_id.to_string(),
        |rest| format!("{}{rest}", feed.playlist_prefix()),
    );
    let replace = |value: &str| {
        value
            .replace("%CHANNEL%", channel_id)
            .replace("%PLAYLIST%", &playlist)
    };
    Ok(RequestPlan {
        url: replace(&plan.url),
        body: plan.body.as_deref().map(replace),
        ..plan.clone()
    })
}

/// An RSS reply must actually be a feed document.
pub fn valid_rss(text: &str) -> bool {
    let opens = text.match_indices("<feed").any(|(index, _)| {
        text[index + 5..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_whitespace() || ch == '>')
    });
    opens && text.contains("</feed>")
}

/// Facts about a parsed response the caller extracts for the decision.
#[derive(Debug, Clone, Default)]
pub struct ResponseFacts {
    /// The `error` field, when present and a string.
    pub error: Option<String>,
    /// An alert of type ERROR is present (YouTube explaining why a
    /// channel is gone).
    pub has_error_alert: bool,
    /// That alert's text, simple or joined from runs.
    pub error_alert_text: Option<String>,
    /// The channel metadata names this same channel.
    pub metadata_matches_channel: bool,
    pub has_music_artist_name: bool,
    /// The selected tab has object content.
    pub selected_content_is_object: bool,
    /// The selected tab's endpoint URL.
    pub selected_url: Option<String>,
    /// Tab endpoint URLs that are strings.
    pub tab_urls: Vec<String>,
    pub tabs_is_array: bool,
    /// A selected tab showing the channel-owner empty state.
    pub empty_channel: bool,
    /// The feed's array (`videos`, or `comments` for posts) is present.
    pub feed_array_present: bool,
}

/// Whether the channel simply has no such feed: its tabs list other
/// content tabs but not this one, or it is an empty channel.
pub fn channel_has_no_feed(facts: &ResponseFacts, feed: Feed, channel_id: &str) -> bool {
    let Some(path) = feed.optional_tab_path() else {
        return false;
    };
    if channel_id.is_empty()
        || facts.error.is_some()
        || facts.has_error_alert
        || !facts.metadata_matches_channel
        || !facts.tabs_is_array
    {
        return false;
    }
    let known_tab = facts.tab_urls.iter().any(|url| {
        [
            "/featured",
            "/videos",
            "/shorts",
            "/streams",
            "/posts",
            "/playlists",
        ]
        .iter()
        .any(|suffix| url.ends_with(suffix))
    });
    (facts.empty_channel || known_tab) && !facts.tab_urls.iter().any(|url| url.ends_with(path))
}

/// What parsing a response yields, or the error it fails with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseOutcome {
    /// The payload as fetched (RSS text, local data, or API data).
    Payload,
    /// An empty feed: no videos, or no comments for posts.
    EmptyFeed,
    Error(String),
    /// The channel is gone; YouTube's reason is kept, and no other
    /// source is tried for it.
    ChannelUnavailable(String),
    /// A Topic channel without a Videos tab; only its uploads
    /// playlist can answer, verified against the channel id.
    TopicChannelWithoutVideosTab {
        verified: bool,
    },
}

pub fn parse_response(
    format: &str,
    feed: Feed,
    channel_id: &str,
    rss_text: Option<&str>,
    facts: &ResponseFacts,
) -> ParseOutcome {
    if format == "rss" {
        return if rss_text.is_some_and(valid_rss) {
            ParseOutcome::Payload
        } else {
            ParseOutcome::Error("Invalid subscription RSS response".to_string())
        };
    }
    if let Some(error) = &facts.error {
        if feed == Feed::Posts && error == "This channel hasn't posted yet" {
            return ParseOutcome::EmptyFeed;
        }
        return ParseOutcome::Error("Subscription API returned an error".to_string());
    }
    if format == "local" || format == "localPlaylist" {
        // A request for a missing tab can redirect to Videos or Home.
        if format == "local" && channel_has_no_feed(facts, feed, channel_id) {
            return ParseOutcome::EmptyFeed;
        }
        if format == "local" && facts.has_error_alert {
            return ParseOutcome::ChannelUnavailable(
                facts
                    .error_alert_text
                    .clone()
                    .filter(|text| !text.is_empty())
                    .unwrap_or_else(|| "Channel unavailable".to_string()),
            );
        }
        let path_ok = match (format, feed.optional_tab_path()) {
            ("local", Some(path)) => facts
                .selected_url
                .as_deref()
                .is_some_and(|url| url.ends_with(path)),
            _ => true,
        };
        if !facts.selected_content_is_object || !path_ok || facts.has_error_alert {
            return ParseOutcome::Error("Channel unavailable".to_string());
        }
        if format == "local" && feed == Feed::Videos && facts.has_music_artist_name {
            let on_videos = facts
                .selected_url
                .as_deref()
                .is_some_and(|url| url.ends_with("/videos"));
            if !on_videos {
                return ParseOutcome::TopicChannelWithoutVideosTab {
                    verified: facts.metadata_matches_channel,
                };
            }
        }
        return ParseOutcome::Payload;
    }
    if !facts.feed_array_present {
        return ParseOutcome::Error("Invalid subscription API response".to_string());
    }
    ParseOutcome::Payload
}

/// For a channel that had no Shorts last time, its Shorts tab is asked
/// first; RSS and playlist stay as fallbacks. Each backend's requests
/// are reordered on their own, so the preferred backend is still
/// asked first.
pub fn order_requests(
    plans: Vec<RequestPlan>,
    feed: Feed,
    without_shorts: bool,
) -> Vec<RequestPlan> {
    if feed != Feed::Shorts || !without_shorts {
        return plans;
    }
    let is_youtube = |plan: &RequestPlan| plan.url.starts_with("https://www.youtube.com/");
    let missing_without_shorts =
        |plan: &RequestPlan| plan.format == "rss" || plan.format == "localPlaylist";
    let mut groups: Vec<bool> = Vec::new();
    for plan in &plans {
        if !groups.contains(&is_youtube(plan)) {
            groups.push(is_youtube(plan));
        }
    }
    let mut ordered = Vec::with_capacity(plans.len());
    for youtube in groups {
        let backend: Vec<&RequestPlan> = plans
            .iter()
            .filter(|plan| is_youtube(plan) == youtube)
            .collect();
        ordered.extend(
            backend
                .iter()
                .filter(|plan| !missing_without_shorts(plan))
                .map(|plan| (*plan).clone()),
        );
        ordered.extend(
            backend
                .iter()
                .filter(|plan| missing_without_shorts(plan))
                .map(|plan| (*plan).clone()),
        );
    }
    ordered
}

/// How a failed plan affects the rest of the fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchFailure {
    /// A channel YouTube reports as gone is not tried elsewhere.
    pub channel_unavailable: bool,
    pub status: Option<u16>,
    pub verified_topic_channel: bool,
}

/// The error kept as the fetch's reason: a rate limit stays, so the
/// scheduler doesn't retry the channel.
pub fn kept_error_status(previous: Option<u16>, failure: &FetchFailure) -> Option<u16> {
    if previous == Some(429) {
        previous
    } else {
        failure.status
    }
}

/// A local optional-tab request failing with HTTP 404 is verified
/// against the channel page (params dropped) before giving up.
pub fn should_verify_missing_tab(format: &str, feed: Feed, message: &str) -> bool {
    format == "local" && feed.optional_tab_path().is_some() && message == "HTTP 404"
}

/// Empty Live pages are followed through continuations, at most this
/// many, before failing.
pub const MAX_EMPTY_LIVE_PAGES: u32 = 20;

pub fn live_continuation_allowed(empty_pages_so_far: u32) -> bool {
    empty_pages_so_far < MAX_EMPTY_LIVE_PAGES
}

/// A node of a Live tab response, as the continuation search sees it.
#[derive(Debug, Default)]
pub struct LiveNode {
    pub has_video: bool,
    pub continuation_token: Option<String>,
    pub children: Vec<LiveNode>,
}

/// YouTube sometimes returns only a continuation on the Live tab: the
/// token is used only when no video renderer appears anywhere; the
/// last token found wins.
pub fn empty_live_continuation(root: Option<&LiveNode>) -> Option<String> {
    fn visit(node: &LiveNode, has_videos: &mut bool, token: &mut Option<String>) {
        if node.has_video {
            *has_videos = true;
        }
        if node.continuation_token.is_some() {
            *token = node.continuation_token.clone();
        }
        for child in &node.children {
            visit(child, has_videos, token);
        }
    }
    let mut has_videos = false;
    let mut token = None;
    if let Some(root) = root {
        visit(root, &mut has_videos, &mut token);
    }
    if has_videos {
        None
    } else {
        token
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(backend: Backend) -> RequestOptions {
        RequestOptions {
            backend,
            use_rss: true,
            fallback: false,
            instance_url: "https://inv.example/".to_string(),
            authorization: None,
            client_version: "2.0".to_string(),
            region: "US".to_string(),
            language: "en".to_string(),
            time_zone: "UTC".to_string(),
        }
    }

    fn formats(plans: &[RequestPlan]) -> Vec<&str> {
        plans.iter().map(|plan| plan.format).collect()
    }

    #[test]
    fn local_ordering_puts_shorts_rss_first_always() {
        let mut opts = options(Backend::Local);
        assert_eq!(
            formats(&create_requests(&opts, Feed::Videos)),
            ["rss", "local", "localPlaylist"]
        );
        assert_eq!(
            formats(&create_requests(&opts, Feed::Shorts)),
            ["rss", "localPlaylist", "local"]
        );
        assert_eq!(formats(&create_requests(&opts, Feed::Posts)), ["local"]);
        opts.use_rss = false;
        assert_eq!(
            formats(&create_requests(&opts, Feed::Videos)),
            ["local", "rss", "localPlaylist"]
        );
        assert_eq!(
            formats(&create_requests(&opts, Feed::Live)),
            ["local", "rss"]
        );
        // Shorts ignore the setting.
        assert_eq!(
            formats(&create_requests(&opts, Feed::Shorts)),
            ["rss", "localPlaylist", "local"]
        );
    }

    #[test]
    fn invidious_yattee_and_fallback_ordering() {
        let mut opts = options(Backend::Invidious);
        opts.fallback = true;
        let plans = create_requests(&opts, Feed::Videos);
        assert_eq!(
            formats(&plans),
            ["rss", "invidious", "rss", "local", "localPlaylist"]
        );
        assert_eq!(
            plans[1].url,
            "https://inv.example/api/v1/channels/%CHANNEL%/videos"
        );
        let opts = options(Backend::Yattee);
        assert_eq!(
            formats(&create_requests(&opts, Feed::Videos)),
            ["invidious"]
        );
        assert!(create_requests(&opts, Feed::Posts).is_empty());
    }

    #[test]
    fn browse_body_and_resolution() {
        let opts = options(Backend::Local);
        let plans = create_requests(&opts, Feed::Videos);
        let resolved = resolve_request(&plans[0], Feed::Videos, "UCabc-1_2").unwrap();
        assert_eq!(
            resolved.url,
            "https://www.youtube.com/feeds/videos.xml?playlist_id=UULFabc-1_2"
        );
        let resolved = resolve_request(&plans[1], Feed::Videos, "UCabc").unwrap();
        assert!(resolved.body.unwrap().contains("\"browseId\":\"UCabc\""));
        let playlist = resolve_request(&plans[2], Feed::Videos, "UCabc").unwrap();
        let body = playlist.body.unwrap();
        assert!(body.contains("\"browseId\":\"VLUULFabc\""));
        assert!(!body.contains("params"));
        assert_eq!(
            resolve_request(&plans[0], Feed::Videos, "bad id!"),
            Err("Invalid subscription channel ID")
        );
        assert!(!valid_channel_id(""));
    }

    #[test]
    fn rss_and_api_response_rules() {
        let facts = ResponseFacts::default();
        assert_eq!(
            parse_response(
                "rss",
                Feed::Videos,
                "UCa",
                Some("<feed xmlns=\"x\"></feed>"),
                &facts
            ),
            ParseOutcome::Payload
        );
        assert_eq!(
            parse_response("rss", Feed::Videos, "UCa", Some("<html></html>"), &facts),
            ParseOutcome::Error("Invalid subscription RSS response".to_string())
        );
        let unposted = ResponseFacts {
            error: Some("This channel hasn't posted yet".to_string()),
            ..Default::default()
        };
        assert_eq!(
            parse_response("invidious", Feed::Posts, "UCa", None, &unposted),
            ParseOutcome::EmptyFeed
        );
        assert_eq!(
            parse_response("invidious", Feed::Videos, "UCa", None, &facts),
            ParseOutcome::Error("Invalid subscription API response".to_string())
        );
    }

    #[test]
    fn missing_tab_and_gone_channel() {
        let facts = ResponseFacts {
            metadata_matches_channel: true,
            tabs_is_array: true,
            tab_urls: vec!["/@chan/videos".to_string()],
            ..Default::default()
        };
        assert!(channel_has_no_feed(&facts, Feed::Shorts, "UCa"));
        assert_eq!(
            parse_response("local", Feed::Shorts, "UCa", None, &facts),
            ParseOutcome::EmptyFeed
        );
        let gone = ResponseFacts {
            has_error_alert: true,
            error_alert_text: Some("terminated".to_string()),
            ..Default::default()
        };
        assert_eq!(
            parse_response("local", Feed::Videos, "UCa", None, &gone),
            ParseOutcome::ChannelUnavailable("terminated".to_string())
        );
        let topic = ResponseFacts {
            metadata_matches_channel: true,
            has_music_artist_name: true,
            selected_content_is_object: true,
            selected_url: Some("/channel/UCa/featured".to_string()),
            ..Default::default()
        };
        assert_eq!(
            parse_response("local", Feed::Videos, "UCa", None, &topic),
            ParseOutcome::TopicChannelWithoutVideosTab { verified: true }
        );
    }

    #[test]
    fn without_shorts_reorders_each_backend() {
        let mut opts = options(Backend::Local);
        opts.fallback = true;
        let plans = create_requests(&opts, Feed::Shorts);
        let ordered = order_requests(plans.clone(), Feed::Shorts, true);
        assert_eq!(
            formats(&ordered),
            ["local", "rss", "localPlaylist", "invidious", "rss"]
        );
        assert_eq!(order_requests(plans.clone(), Feed::Shorts, false), plans);
        assert_eq!(order_requests(plans.clone(), Feed::Videos, true), plans);
    }

    #[test]
    fn failure_and_continuation_rules() {
        let failure = FetchFailure {
            channel_unavailable: false,
            status: Some(500),
            verified_topic_channel: false,
        };
        assert_eq!(kept_error_status(Some(429), &failure), Some(429));
        assert_eq!(kept_error_status(Some(404), &failure), Some(500));
        assert!(should_verify_missing_tab("local", Feed::Shorts, "HTTP 404"));
        assert!(!should_verify_missing_tab(
            "local",
            Feed::Videos,
            "HTTP 404"
        ));
        assert!(live_continuation_allowed(19));
        assert!(!live_continuation_allowed(20));
        let empty = LiveNode {
            continuation_token: Some("tok".to_string()),
            ..Default::default()
        };
        assert_eq!(
            empty_live_continuation(Some(&empty)).as_deref(),
            Some("tok")
        );
        let with_video = LiveNode {
            has_video: true,
            continuation_token: Some("tok".to_string()),
            ..Default::default()
        };
        assert_eq!(empty_live_continuation(Some(&with_video)), None);
        assert_eq!(empty_live_continuation(None), None);
    }
}
